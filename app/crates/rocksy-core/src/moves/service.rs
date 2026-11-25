//! Lot G: what the commands `plan_move`, `apply_plan`, `file_op_journal`,
//! `undo_file_op` and `dismiss_file_op` decide (`docs/specs/link-update.md`,
//! "G: rename, cut and paste"). The shell holds the operation lock around
//! them, supplies the open vault and does what is left: re-keying its
//! watched files in [`Hooks::moved`], posting a refresh.
//!
//! [`MoveService`] keeps, for the open vault:
//!
//! * the latest plan (at most one), dropped when another plan is made, when
//!   it is applied (whatever the result), on undo and when the vault closes;
//! * the "synced" mark of "Index reconciled": set when a reconciliation of a
//!   listing ends with nothing pending, cleared when a listing or a
//!   reconciliation starts, after an apply or an undo, and when the vault
//!   closes;
//! * a gate that a plan, an apply and an undo hold for their whole run, and
//!   that the index worker takes before each reconciliation, so that no
//!   reconciliation starts while the vault is being changed (and none runs
//!   while a plan reads the index);
//! * a lock that an apply and an undo hold for writing during their disk
//!   work and that each `save_file` of the shell holds for reading
//!   ([`MoveService::save_guard`]), so that no save lands between the last
//!   check and the rename of a note the operation writes, nor between its
//!   tombstone check and a move (RN-19).
//!
//! Each plan, apply and undo builds its [`VaultGuard`] from a listing made
//! for it, never from the tree the shell knows: a change the watcher has not
//! reported yet is seen, and the engine refuses an index that does not list
//! the same files (`index_not_ready`).

use super::{apply, dismiss, journal_info, plan_move, undo, Hooks, JournalInfo, JournalState, MoveRequest, Outcome, Plan};
use crate::access::{AccessPolicy, PathOrigin};
use crate::error::{ApiError, ErrorCode, ErrorKind, Result};
use crate::fsops::VaultGuard;
use crate::own_writes::OwnWrites;
use crate::paths::{path_key, same_path};
use crate::tags::{ReconcileReport, TagIndex};
use crate::tree::{list_tree, Tree};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError};
use std::time::{Duration, Instant};

/// Most warnings a [`MovePlan`] carries.
pub const MAX_WARNINGS: usize = 200;
/// How long a plan, an apply or an undo waits for a reconciliation that is
/// running to end before answering `index_not_ready`.
pub const GATE_WAIT: Duration = Duration::from_secs(2);

/// `MoveWarning` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveWarningInfo {
    pub kind: String,
    /// Note or canvas concerned, absolute, before the move; `None` for
    /// `canvas_unchecked`.
    pub path: Option<String>,
    pub count: usize,
}

/// `MovePlan` of the contract: what the page learns about the plan the
/// backend keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovePlan {
    pub plan_id: String,
    pub source: String,
    pub dest: String,
    pub is_dir: bool,
    pub moved_files: usize,
    pub edited_notes: usize,
    pub rewritten_links: usize,
    /// Absolute paths, before the move, of every file moved or rewritten.
    pub touched: Vec<String>,
    /// At most [`MAX_WARNINGS`]; empty: no preview.
    pub warnings: Vec<MoveWarningInfo>,
}

/// `SkippedFile` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    pub path: String,
    pub reason: String,
}

/// `ApplyResult` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyResult {
    /// The item is now at `dest` (false: the move step did not happen).
    pub moved: bool,
    /// Where the item was (for an undo: the destination of the operation).
    pub source: String,
    /// Where the item is.
    pub dest: String,
    /// Absolute paths, after the run, of the notes rewritten or restored.
    pub edited: Vec<String>,
    pub skipped: Vec<SkippedFile>,
}

/// `FileOpJournal` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileOpJournal {
    pub id: String,
    pub state: String,
    pub phase: String,
    pub source: String,
    pub dest: String,
    pub created_ms: u64,
    pub edits: usize,
    pub can_undo: bool,
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl From<&Plan> for MovePlan {
    fn from(plan: &Plan) -> Self {
        MovePlan {
            plan_id: plan.id().to_string(),
            source: path_string(plan.source()),
            dest: path_string(plan.dest()),
            is_dir: plan.is_dir(),
            moved_files: plan.moved_files(),
            edited_notes: plan.edits().len(),
            rewritten_links: plan.rewritten_links(),
            touched: plan.touched().iter().map(|p| path_string(p)).collect(),
            warnings: plan
                .warnings()
                .iter()
                .take(MAX_WARNINGS)
                .map(|w| MoveWarningInfo {
                    kind: w.kind.as_str().to_string(),
                    path: w.path.as_deref().map(path_string),
                    count: w.count,
                })
                .collect(),
        }
    }
}

impl From<&Outcome> for ApplyResult {
    fn from(o: &Outcome) -> Self {
        ApplyResult {
            moved: o.moved,
            source: path_string(&o.source),
            dest: path_string(&o.dest),
            edited: o.edited.iter().map(|n| path_string(&n.path)).collect(),
            skipped: o
                .skipped
                .iter()
                .map(|s| SkippedFile { path: path_string(&s.path), reason: s.reason.as_str().to_string() })
                .collect(),
        }
    }
}

impl From<JournalInfo> for FileOpJournal {
    fn from(j: JournalInfo) -> Self {
        FileOpJournal {
            id: j.id,
            state: j.state.as_str().to_string(),
            phase: j.phase.as_str().to_string(),
            source: j.source,
            dest: j.dest,
            created_ms: j.created_ms,
            edits: j.edits,
            can_undo: j.can_undo,
        }
    }
}

/// The vault a move command applies to, as the shell holds it.
#[derive(Clone, Copy)]
pub struct MoveVault<'a> {
    pub policy: &'a AccessPolicy,
    /// Root of the vault open in the tree (same string as `Tree.root`).
    pub root: Option<&'a str>,
    pub index: &'a TagIndex,
    /// The `ops/` folder of the local data folder.
    pub ops_dir: &'a Path,
    /// Where the app records its own writes (rewritten and restored notes).
    pub own_writes: &'a OwnWrites,
}

/// What an apply or an undo ran.
#[derive(Debug)]
pub struct Ran {
    pub result: Result<ApplyResult>,
    /// The vault may have changed (the item moved, notes were written): the
    /// caller posts a refresh, whatever `result` says.
    pub changed: bool,
    /// Notes written by the run, after it, with their modification time:
    /// the caller updates its watched stamps.
    pub written: Vec<(String, u64)>,
}

impl Ran {
    fn refused(error: ApiError) -> Self {
        Ran { result: Err(error), changed: false, written: Vec::new() }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn protected(why: impl Into<String>) -> ApiError {
    ApiError::invalid(why).with_code(ErrorCode::Protected)
}

fn not_ready(why: impl Into<String>) -> ApiError {
    ApiError::conflict(why).with_code(ErrorCode::IndexNotReady)
}

fn stale(why: impl Into<String>) -> ApiError {
    ApiError::conflict(why).with_code(ErrorCode::PlanStale)
}

/// The access policy for a path the page sent: a refusal is `protected`, as
/// for every path outside the open vault.
fn allowed(policy: &AccessPolicy, path: &str) -> Result<()> {
    policy.check_write(path, PathOrigin::Page).map_err(|e| protected(e.message))
}

/// `busy` while the journal of `vault` is interrupted (or unreadable): every
/// mutating command waits for it to be undone or dismissed.
///
/// Errors: `conflict` (`busy`).
pub fn refuse_if_interrupted(ops_dir: &Path, vault: &str) -> Result<()> {
    match journal_info(ops_dir, vault) {
        Some(j) if j.state == JournalState::Interrupted => Err(ApiError::conflict(
            "the last rename or move was interrupted: undo it or dismiss it first",
        )
        .with_code(ErrorCode::Busy)),
        _ => Ok(()),
    }
}

/// A listing of the vault made for this command, and its guard.
fn fresh_guard(root: &str) -> Result<VaultGuard> {
    let tree = list_tree(Path::new(root))?;
    VaultGuard::new(root, &tree)
}

/// Brings the index in line with what a run wrote, without reading any
/// note: the moved notes leave their old path (the reconciliation that
/// follows reads them at the new one), the written notes are fed from the
/// text written, as `save_file` does, and are recorded as own writes.
pub fn settle_outcome(index: &TagIndex, own_writes: &OwnWrites, outcome: &Outcome) {
    for (from, to) in &outcome.moved_files {
        // A case-only rename keeps the same key on Windows: nothing leaves.
        if path_key(&path_string(from)) != path_key(&path_string(to)) {
            index.remove_file(from);
        }
    }
    for note in &outcome.edited {
        own_writes.record(&path_string(&note.path), note.size, note.mtime_ms, false);
        index.update_file_with_meta(&note.path, &note.text, note.size, note.mtime_ms);
    }
}

/// Re-keys the entries of `map` (keyed by absolute path, as the shell keeps
/// its watched files) whose path moved, comparing paths with their keys
/// (case folded on Windows). Returns the old paths that were in the map.
pub fn rekey_moved<V>(map: &mut HashMap<String, V>, files: &[(PathBuf, PathBuf)]) -> Vec<PathBuf> {
    let keys: HashMap<String, String> = map.keys().map(|k| (path_key(k), k.clone())).collect();
    let mut moved = Vec::new();
    let mut open = Vec::new();
    for (from, to) in files {
        if let Some(k) = keys.get(&path_key(&path_string(from))) {
            if let Some(value) = map.remove(k) {
                moved.push((path_string(to), value));
                open.push(from.clone());
            }
        }
    }
    // Inserted after every removal: a chain of moves cannot overwrite itself.
    for (to, value) in moved {
        map.insert(to, value);
    }
    open
}

/// The key under which `map` holds `path`, if it does (paths compared with
/// their keys).
pub fn key_in<V>(map: &HashMap<String, V>, path: &str) -> Option<String> {
    let wanted = path_key(path);
    map.keys().find(|k| path_key(k) == wanted).cloned()
}

/// See the module documentation.
#[derive(Debug, Default)]
pub struct MoveService {
    plan: Mutex<Option<Plan>>,
    synced: Mutex<Option<String>>,
    gate: Mutex<()>,
    writes: RwLock<()>,
}

impl MoveService {
    pub fn new() -> Self {
        Self::default()
    }

    // ---- the synced mark

    /// The refresh worker starts a listing (not for a batch of own saves).
    pub fn listing_started(&self) {
        *lock(&self.synced) = None;
    }

    /// A reconciliation of the index starts.
    pub fn reconcile_started(&self) {
        *lock(&self.synced) = None;
    }

    /// A reconciliation ended. The mark is set only for a listing (not a
    /// snapshot) whose pass ended with a result and nothing pending.
    pub fn reconcile_ended(&self, tree: &Tree, report: Option<&ReconcileReport>) {
        if !tree.from_snapshot && report.is_some_and(|r| r.pending == 0) {
            *lock(&self.synced) = Some(path_key(&tree.root));
        }
    }

    /// The vault is closed or switched: no mark, no plan.
    pub fn vault_closed(&self) {
        *lock(&self.synced) = None;
        drop(lock(&self.plan).take());
    }

    /// "Index reconciled": the mark is set for `root` and no reconciliation
    /// is running.
    pub fn is_synced(&self, root: &str, index: &TagIndex) -> bool {
        lock(&self.synced).as_deref() == Some(path_key(root).as_str()) && !index.is_reconciling()
    }

    fn check_synced(&self, root: &str, index: &TagIndex) -> Result<()> {
        if self.is_synced(root, index) {
            Ok(())
        } else {
            Err(not_ready("the index is not reconciled with the files of the vault yet"))
        }
    }

    // ---- the gate

    /// For the index worker: held during each reconciliation. Waits for a
    /// plan, an apply or an undo that is running.
    pub fn reconcile_gate(&self) -> MutexGuard<'_, ()> {
        lock(&self.gate)
    }

    /// For a plan, an apply or an undo: waits [`GATE_WAIT`] at most for a
    /// reconciliation to end.
    fn op_gate(&self) -> Result<MutexGuard<'_, ()>> {
        let deadline = Instant::now() + GATE_WAIT;
        loop {
            match self.gate.try_lock() {
                Ok(guard) => return Ok(guard),
                Err(TryLockError::Poisoned(e)) => return Ok(e.into_inner()),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(TryLockError::WouldBlock) => return Err(not_ready("the index is being reconciled")),
            }
        }
    }

    /// For `save_file`: held for the whole save, its tombstone check
    /// included. Waits for an apply or an undo that is running (RN-19).
    pub fn save_guard(&self) -> RwLockReadGuard<'_, ()> {
        self.writes.read().unwrap_or_else(|e| e.into_inner())
    }

    /// For an apply or an undo: no save runs while the vault is changed.
    fn write_guard(&self) -> RwLockWriteGuard<'_, ()> {
        self.writes.write().unwrap_or_else(|e| e.into_inner())
    }

    fn take_plan(&self) -> Option<Plan> {
        lock(&self.plan).take()
    }

    /// Drops the plan kept: an `apply_plan` refused before it reached the
    /// service (`busy`) still consumes it.
    pub fn drop_plan(&self) {
        drop(self.take_plan());
    }

    /// Id of the plan kept, if any (tests, diagnostics).
    pub fn kept_plan(&self) -> Option<String> {
        lock(&self.plan).as_ref().map(|p| p.id().to_string())
    }

    // ---- commands

    /// `plan_move`. The previous plan is dropped first, whatever happens.
    ///
    /// Errors: `invalid` (`protected`, `invalid_name`, `invalid_target`,
    /// `too_many`), `conflict` (`exists`, `busy`, `index_not_ready`),
    /// `not_found`, `io`.
    pub fn plan(&self, v: &MoveVault<'_>, req: &MoveRequest) -> Result<MovePlan> {
        drop(self.take_plan());
        let root = v.root.ok_or_else(|| protected(format!("no vault is open: {}", req.source)))?;
        allowed(v.policy, &req.source)?;
        allowed(v.policy, &req.dest_parent)?;
        refuse_if_interrupted(v.ops_dir, root)?;
        let _gate = self.op_gate()?;
        self.check_synced(root, v.index)?;
        let guard = fresh_guard(root)?;
        let plan = plan_move(v.index, &guard, req)?;
        let info = MovePlan::from(&plan);
        *lock(&self.plan) = Some(plan);
        Ok(info)
    }

    /// `apply_plan`: only the plan kept, which is dropped whatever the
    /// result. After a run, the index is fed with what moved and what was
    /// written, and the mark is cleared until the next reconciliation.
    pub fn apply(&self, v: &MoveVault<'_>, plan_id: &str, hooks: &mut dyn Hooks) -> Ran {
        let plan = self.take_plan();
        let Some(root) = v.root else { return Ran::refused(protected("no vault is open")) };
        let Some(plan) = plan.filter(|p| p.id() == plan_id) else {
            return Ran::refused(stale("no such plan: it expired, was replaced or was already applied"));
        };
        if !same_path(plan.vault(), root) {
            return Ran::refused(stale("the plan is for another vault"));
        }
        if let Err(e) = refuse_if_interrupted(v.ops_dir, root) {
            return Ran::refused(e);
        }
        let _gate = match self.op_gate() {
            Ok(g) => g,
            Err(e) => return Ran::refused(e),
        };
        if let Err(e) = self.check_synced(root, v.index) {
            return Ran::refused(e);
        }
        let guard = match fresh_guard(root) {
            Ok(g) => g,
            Err(e) => return Ran::refused(e),
        };
        let id = plan.id().to_string();
        let _writes = self.write_guard();
        match apply(plan, v.index, &guard, v.ops_dir, hooks) {
            Ok(outcome) => self.ran(v, &outcome, Ok(ApplyResult::from(&outcome))),
            Err(e) => {
                // Once the header is written the item may have moved: the
                // caller refreshes and the page reads the journal.
                let changed = journal_info(v.ops_dir, root).is_some_and(|j| j.id == id);
                if changed {
                    lock(&self.synced).take();
                }
                Ran { result: Err(e), changed, written: Vec::new() }
            }
        }
    }

    fn ran(&self, v: &MoveVault<'_>, outcome: &Outcome, result: Result<ApplyResult>) -> Ran {
        settle_outcome(v.index, v.own_writes, outcome);
        lock(&self.synced).take();
        let written = outcome.edited.iter().map(|n| (path_string(&n.path), n.mtime_ms)).collect();
        Ran { result, changed: true, written }
    }

    /// The root of the open vault when `vault` names it.
    fn open_root<'a>(v: &MoveVault<'a>, vault: &str, code: ErrorCode) -> Result<&'a str> {
        match v.root {
            Some(root) if same_path(root, vault) => Ok(root),
            _ => Err(ApiError::invalid(format!("not the open vault: {vault}")).with_code(code)),
        }
    }

    /// `file_op_journal`.
    ///
    /// Errors: `invalid` (`not_allowed`: not the open vault).
    pub fn journal(&self, v: &MoveVault<'_>, vault: &str) -> Result<Option<FileOpJournal>> {
        let root = Self::open_root(v, vault, ErrorCode::NotAllowed)?;
        Ok(journal_info(v.ops_dir, root).map(FileOpJournal::from))
    }

    /// `undo_file_op`. An undo that could not put the item back (its outcome
    /// carries an error, the journal stays interrupted) is an error for the
    /// page, after what it did restore is settled.
    pub fn undo(&self, v: &MoveVault<'_>, vault: &str, hooks: &mut dyn Hooks) -> Ran {
        let root = match Self::open_root(v, vault, ErrorCode::Protected) {
            Ok(root) => root,
            Err(e) => return Ran::refused(e),
        };
        drop(self.take_plan());
        let _gate = match self.op_gate() {
            Ok(g) => g,
            Err(e) => return Ran::refused(e),
        };
        let guard = match fresh_guard(root) {
            Ok(g) => g,
            Err(e) => return Ran::refused(e),
        };
        let _writes = self.write_guard();
        match undo(v.ops_dir, &guard, hooks) {
            Ok(outcome) => {
                let result = match outcome.error.clone() {
                    Some(e) => Err(e),
                    None => Ok(ApplyResult::from(&outcome)),
                };
                self.ran(v, &outcome, result)
            }
            Err(e) => {
                // Nothing to undo, or a journal that can only be dismissed:
                // nothing was touched. Anything else may have run part way.
                let changed = !matches!(e.kind, ErrorKind::NotFound | ErrorKind::Invalid);
                if changed {
                    lock(&self.synced).take();
                }
                Ran { result: Err(e), changed, written: Vec::new() }
            }
        }
    }

    /// `dismiss_file_op`: forgets the journal; the vault stays as it is.
    ///
    /// Errors: `invalid` (`protected`: not the open vault), `io`.
    pub fn dismiss(&self, v: &MoveVault<'_>, vault: &str) -> Result<()> {
        let root = Self::open_root(v, vault, ErrorCode::Protected)?;
        dismiss(v.ops_dir, root)
    }
}
