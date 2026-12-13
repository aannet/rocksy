//! Lot G (`docs/specs/link-update.md`, "G: rename, cut and paste"): what the
//! commands decide around the move engine. The plan kept by the backend, the
//! synced mark, the gate against reconciliations, a fresh listing per
//! command, the index fed after a run, the journal refusals. Synthetic
//! vaults in temporary folders only.

mod common;

use common::{fingerprint, TempDir};
use rocksy_core::moves::{
    key_in, refuse_if_interrupted, rekey_moved, Hooks, MoveRequest, MoveService, MoveVault, Step, OPS_DIR,
};
use rocksy_core::paths::join_rel;
use rocksy_core::{
    list_tree, run_copy, AccessPolicy, ApiError, BuildOptions, CancelToken, ErrorCode, OpenVault, OperationLock,
    OwnWrites, Result, TagIndex, VaultRef,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct V {
    _dir: TempDir,
    root: PathBuf,
    roots: String,
    ops: PathBuf,
    index: TagIndex,
    policy: AccessPolicy,
    own: OwnWrites,
    svc: MoveService,
}

fn vault(files: &[(&str, &str)]) -> V {
    let dir = TempDir::new("movecmd");
    let root = dir.path().join("vault");
    fs::create_dir_all(&root).unwrap();
    for (rel, text) in files {
        dir.write(&format!("vault/{rel}"), text);
    }
    let roots = list_tree(&root).unwrap().root;
    let ops = dir.path().join("local").join(OPS_DIR);
    let policy = AccessPolicy::new(&[VaultRef { path: roots.clone(), name: "vault".into() }]);
    let v = V { _dir: dir, root, roots, ops, index: TagIndex::new(), policy, own: OwnWrites::new(), svc: MoveService::new() };
    v.reconcile();
    v
}

impl V {
    /// A pass as the shell's index worker runs it: the gate, the mark.
    fn reconcile(&self) {
        let _gate = self.svc.reconcile_gate();
        self.svc.reconcile_started();
        let tree = list_tree(&self.root).unwrap();
        let report = self.index.reconcile_with_tree(self.ops.parent().unwrap(), &tree, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap();
        self.svc.reconcile_ended(&tree, report.as_ref());
    }
    fn mv(&self) -> MoveVault<'_> {
        MoveVault { policy: &self.policy, root: Some(&self.roots), index: &self.index, ops_dir: &self.ops, own_writes: &self.own }
    }
    fn abs(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.roots.clone()
        } else {
            join_rel(&self.roots, rel)
        }
    }
    fn rename(&self, rel: &str, name: &str) -> MoveRequest {
        let folder = rel.rfind('/').map_or("", |i| &rel[..i]);
        MoveRequest { source: self.abs(rel), dest_parent: self.abs(folder), name: name.into() }
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }
}

fn code(r: &Result<impl std::fmt::Debug>) -> Option<ErrorCode> {
    r.as_ref().err().and_then(|e: &ApiError| e.code)
}

struct Fail(Step);
impl Hooks for Fail {
    fn before_step(&mut self, step: Step) -> Result<()> {
        if step == self.0 {
            Err(ApiError::io("injected"))
        } else {
            Ok(())
        }
    }
}

#[derive(Default)]
struct Seen(Vec<(PathBuf, PathBuf)>);
impl Hooks for Seen {
    fn moved(&mut self, _from: &Path, _to: &Path, files: &[(PathBuf, PathBuf)]) {
        self.0.extend_from_slice(files);
    }
}

#[test]
fn a_plan_needs_the_synced_mark_and_no_reconciliation() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    v.svc.listing_started();
    assert_eq!(code(&v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md"))), Some(ErrorCode::IndexNotReady));
    v.reconcile();
    assert!(v.svc.is_synced(&v.roots, &v.index));
    v.svc.reconcile_started();
    assert_eq!(code(&v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md"))), Some(ErrorCode::IndexNotReady));
    v.reconcile();
    // A reconciliation that holds the gate: the plan waits, then gives up.
    let started = Instant::now();
    std::thread::scope(|s| {
        let gate = v.svc.reconcile_gate();
        let plan = s.spawn(|| v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).map(|p| p.plan_id));
        std::thread::sleep(Duration::from_millis(2500));
        drop(gate);
        assert_eq!(code(&plan.join().unwrap()), Some(ErrorCode::IndexNotReady));
    });
    assert!(started.elapsed() >= Duration::from_secs(2));
    // A plan of a closed vault, and of no vault.
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    assert_eq!(v.svc.kept_plan(), Some(plan.plan_id.clone()));
    v.svc.vault_closed();
    assert_eq!(v.svc.kept_plan(), None);
    let none = MoveVault { root: None, ..v.mv() };
    assert_eq!(code(&v.svc.plan(&none, &v.rename("a/Note.md", "New.md"))), Some(ErrorCode::Protected));
}

#[test]
fn a_plan_is_made_on_a_fresh_listing() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    // Created after the last pass: the index has not seen it, the listing has.
    fs::write(v.root.join("c.md"), "[[Note]]").unwrap();
    let before = fingerprint(&v.root);
    assert_eq!(code(&v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md"))), Some(ErrorCode::IndexNotReady));
    assert_eq!(fingerprint(&v.root), before);
    v.reconcile();
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    assert_eq!(plan.edited_notes, 2);
}

#[test]
fn only_the_kept_plan_is_applied_once_and_it_is_dropped_whatever_the_result() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    let first = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    let second = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "Other.md")).unwrap();
    assert_ne!(first.plan_id, second.plan_id);
    let before = fingerprint(&v.root);
    // The replaced plan is stale, and the kept one went with that call.
    let r = v.svc.apply(&v.mv(), &first.plan_id, &mut Seen::default());
    assert_eq!(code(&r.result), Some(ErrorCode::PlanStale));
    assert!(!r.changed);
    assert_eq!(v.svc.kept_plan(), None);
    let r = v.svc.apply(&v.mv(), &second.plan_id, &mut Seen::default());
    assert_eq!(code(&r.result), Some(ErrorCode::PlanStale));
    assert_eq!(fingerprint(&v.root), before);
    // A plan refused by the engine is dropped too.
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    fs::write(v.root.join("a/New.md"), "taken").unwrap();
    let r = v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default());
    assert!(r.result.is_err());
    assert_eq!(v.svc.kept_plan(), None);
    assert_eq!(code(&v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result), Some(ErrorCode::PlanStale));
}

#[test]
fn an_apply_feeds_the_index_records_own_writes_and_needs_a_new_pass() {
    let v = vault(&[("a/Note.md", "x"), ("a/Keep.md", "[[y]]"), ("b/x.md", "see [[Note]] and [[a/Note|n]]"), ("y.md", "")]);
    let plan = v.svc.plan(&v.mv(), &MoveRequest { source: v.abs("a"), dest_parent: v.abs("b"), name: "a".into() }).unwrap();
    assert!(plan.is_dir);
    assert_eq!(plan.moved_files, 2);
    assert_eq!(plan.rewritten_links, 1);
    assert!(plan.warnings.is_empty());
    assert_eq!(plan.touched.len(), 3);
    let mut seen = Seen::default();
    let r = v.svc.apply(&v.mv(), &plan.plan_id, &mut seen);
    let result = r.result.unwrap();
    assert!(r.changed && result.moved);
    assert_eq!(result.dest, v.abs("b/a"));
    assert_eq!(result.edited, vec![v.abs("b/x.md")]);
    assert_eq!(v.read("b/x.md"), "see [[Note]] and [[b/a/Note|n]]");
    assert_eq!(seen.0.len(), 2);
    assert_eq!(r.written.len(), 1);
    // Own write recorded with the stamp written; the index has the new text, not the moved notes' old paths.
    let changes = rocksy_core::ChangedPaths::from_paths(vec![v.abs("b/x.md")]);
    assert!(v.own.only_own_writes(&changes));
    assert!(v.index.outgoing_links(Path::new(&v.abs("b/x.md"))).iter().any(|l| l.target == "b/a/Note"));
    assert!(v.index.backlinks(Path::new(&v.abs("y.md"))).is_empty(), "moved note dropped until the next pass");
    // No plan before the next reconciliation.
    assert!(!v.svc.is_synced(&v.roots, &v.index));
    assert_eq!(code(&v.svc.plan(&v.mv(), &v.rename("y.md", "z.md"))), Some(ErrorCode::IndexNotReady));
    v.reconcile();
    assert_eq!(v.index.backlinks(Path::new(&v.abs("y.md"))).len(), 1);
    // Undo: the notes as they were.
    let r = v.svc.undo(&v.mv(), &v.roots, &mut Seen::default());
    let result = r.result.unwrap();
    assert!(result.moved);
    assert_eq!(result.dest, v.abs("a"));
    assert_eq!(v.read("b/x.md"), "see [[Note]] and [[a/Note|n]]");
    assert!(v.root.join("a/Note.md").exists());
    let j = v.svc.journal(&v.mv(), &v.roots).unwrap().unwrap();
    assert_eq!((j.state.as_str(), j.phase.as_str(), j.can_undo), ("undone", "undo", false));
    let again = v.svc.undo(&v.mv(), &v.roots, &mut Seen::default());
    assert_eq!(again.result.unwrap_err().kind, rocksy_core::ErrorKind::NotFound);
}

#[test]
fn an_interrupted_journal_makes_every_mutating_command_busy_until_undone_or_dismissed() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    let r = v.svc.apply(&v.mv(), &plan.plan_id, &mut Fail(Step::MoveLine));
    assert!(r.result.is_err());
    assert!(r.changed, "the item moved before the fault");
    let j = v.svc.journal(&v.mv(), &v.roots).unwrap().unwrap();
    assert_eq!(j.state, "interrupted");
    assert_eq!(code(&refuse_if_interrupted(&v.ops, &v.roots).map(|_| ())), Some(ErrorCode::Busy));
    v.reconcile();
    assert_eq!(code(&v.svc.plan(&v.mv(), &v.rename("b/x.md", "y.md"))), Some(ErrorCode::Busy));
    // Copy and duplicate too.
    let tree = list_tree(&v.root).unwrap();
    let open = OpenVault { policy: &v.policy, root: Some(&v.roots), tree: Some(&tree) };
    let ops = OperationLock::new();
    let before = fingerprint(&v.root);
    let copy = run_copy(&ops, &v.ops, open, &v.abs("b/x.md"), &v.abs("b"), "x 1.md", &mut |_| panic!("refused"));
    assert_eq!(code(&copy), Some(ErrorCode::Busy));
    assert_eq!(fingerprint(&v.root), before);
    drop(ops.begin().expect("the lock is released"));
    // Dismiss forgets it; the vault stays as it is.
    let before = fingerprint(&v.root);
    v.svc.dismiss(&v.mv(), &v.roots).unwrap();
    assert_eq!(fingerprint(&v.root), before);
    assert!(v.svc.journal(&v.mv(), &v.roots).unwrap().is_none());
    assert!(refuse_if_interrupted(&v.ops, &v.roots).is_ok());
}

#[test]
fn an_undo_that_cannot_put_the_item_back_is_an_error_and_changes_nothing() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result.unwrap();
    // Another note took the old name.
    fs::write(v.root.join("a/Note.md"), "someone else").unwrap();
    let before = fingerprint(&v.root);
    let r = v.svc.undo(&v.mv(), &v.roots, &mut Seen::default());
    assert!(r.result.is_err(), "Ok with an error set is an error for the page");
    assert_eq!(fingerprint(&v.root), before);
    let j = v.svc.journal(&v.mv(), &v.roots).unwrap().unwrap();
    assert!(j.can_undo);
}

/// Hook that lets the test in when the undo starts, then takes its time.
struct SlowUndo<'a>(&'a std::sync::Barrier);
impl Hooks for SlowUndo<'_> {
    fn before_step(&mut self, step: Step) -> Result<()> {
        if step == Step::UndoStart {
            self.0.wait();
            std::thread::sleep(Duration::from_millis(300));
        }
        Ok(())
    }
}

/// RN-19: an apply waits for a save in progress, a save waits for a running
/// undo (the same lock is held by both runs).
#[test]
fn a_save_waits_for_a_running_apply_or_undo() {
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[Note]]")]);
    let plan = v.svc.plan(&v.mv(), &v.rename("a/Note.md", "New.md")).unwrap();
    std::thread::scope(|s| {
        let save = v.svc.save_guard();
        let apply = s.spawn(|| v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result.map(|r| r.moved));
        std::thread::sleep(Duration::from_millis(300));
        assert!(v.root.join("a/Note.md").exists(), "nothing moves while a save runs");
        assert_eq!(v.read("b/x.md"), "[[Note]]");
        drop(save);
        assert!(apply.join().unwrap().unwrap());
    });
    assert_eq!(v.read("b/x.md"), "[[New]]");
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let undo = s.spawn(|| v.svc.undo(&v.mv(), &v.roots, &mut SlowUndo(&barrier)).result.map(|r| r.moved));
        barrier.wait();
        let started = Instant::now();
        let save = v.svc.save_guard();
        assert!(started.elapsed() >= Duration::from_millis(250), "the save waited for the undo");
        assert!(v.root.join("a/Note.md").exists() && !v.root.join("a/New.md").exists(), "the undo ended first");
        assert_eq!(v.read("b/x.md"), "[[Note]]");
        drop(save);
        assert!(undo.join().unwrap().unwrap());
    });
}

#[test]
fn journal_commands_act_only_on_the_open_vault() {
    let v = vault(&[("a.md", "")]);
    let other = "/elsewhere/vault";
    assert_eq!(code(&v.svc.journal(&v.mv(), other)), Some(ErrorCode::NotAllowed));
    assert_eq!(code(&v.svc.undo(&v.mv(), other, &mut Seen::default()).result), Some(ErrorCode::Protected));
    assert_eq!(code(&v.svc.dismiss(&v.mv(), other)), Some(ErrorCode::Protected));
    // Nothing to undo.
    let r = v.svc.undo(&v.mv(), &v.roots, &mut Seen::default());
    assert_eq!(r.result.unwrap_err().kind, rocksy_core::ErrorKind::NotFound);
    assert!(!r.changed);
    // A path the policy refuses.
    let req = MoveRequest { source: "/elsewhere/vault/a.md".into(), dest_parent: v.roots.clone(), name: "b.md".into() };
    assert_eq!(code(&v.svc.plan(&v.mv(), &req)), Some(ErrorCode::Protected));
}

#[test]
fn watched_paths_follow_a_move_by_key() {
    let mut map: HashMap<String, u32> = HashMap::new();
    map.insert("/v/a/One.md".into(), 1);
    map.insert("/v/b.md".into(), 2);
    let files = vec![
        (PathBuf::from("/v/a/One.md"), PathBuf::from("/v/z/a/One.md")),
        (PathBuf::from("/v/a/Two.md"), PathBuf::from("/v/z/a/Two.md")),
    ];
    let open = rekey_moved(&mut map, &files);
    assert_eq!(open, vec![PathBuf::from("/v/a/One.md")]);
    assert_eq!(map.get("/v/z/a/One.md"), Some(&1));
    assert!(!map.contains_key("/v/a/One.md"));
    assert_eq!(key_in(&map, "/v/b.md").as_deref(), Some("/v/b.md"));
    assert_eq!(key_in(&map, "/v/nothing.md"), None);
}

/// MV-18: a note inside the moved item, rewritten by the apply, is restored
/// by the undo and reported where it went back to. The index and the
/// `written` stamps follow that path, not the destination the note left.
#[test]
fn an_undo_leaves_no_note_of_the_item_at_its_old_place_in_the_index() {
    let v = vault(&[("a/Note.md", "to [[a/Other]]"), ("a/Other.md", "x"), ("y.md", "")]);
    let plan = v.svc.plan(&v.mv(), &MoveRequest { source: v.abs("a"), dest_parent: v.abs(""), name: "b".into() }).unwrap();
    let applied = v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result.unwrap();
    assert_eq!(applied.edited, vec![v.abs("b/Note.md")]);
    assert_eq!(v.read("b/Note.md"), "to [[b/Other]]");
    v.reconcile();

    let r = v.svc.undo(&v.mv(), &v.roots, &mut Seen::default());
    let result = r.result.unwrap();
    assert!(result.moved && result.skipped.is_empty());
    assert_eq!(result.edited, vec![v.abs("a/Note.md")]);
    assert_eq!(r.written.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), vec![v.abs("a/Note.md")]);
    assert_eq!(v.read("a/Note.md"), "to [[a/Other]]");
    assert!(!v.root.join("b").exists());
    // Before any new pass: the restored text is indexed at the path the
    // note has, and nothing is listed at the path it left.
    assert!(v.index.outgoing_links(Path::new(&v.abs("a/Note.md"))).iter().any(|l| l.target == "a/Other"));
    assert!(v.index.outgoing_links(Path::new(&v.abs("b/Note.md"))).is_empty());
    let changes = rocksy_core::ChangedPaths::from_paths(vec![v.abs("a/Note.md")]);
    assert!(v.own.only_own_writes(&changes));
}

/// After a case-only rename (same key on Windows) the index takes the
/// spelling of the listing at the next pass, without reading the note
/// again, so the next plan finds an index that lists the files of the tree.
/// Windows only: elsewhere two cases are two files.
#[cfg(windows)]
#[test]
fn a_case_only_rename_leaves_the_index_in_step_with_the_tree() {
    let v = vault(&[("a/note.md", "x"), ("a/other.md", "[[note]]"), ("b/x.md", "[[note]]"), ("y.md", "")]);
    // A note.
    let plan = v.svc.plan(&v.mv(), &v.rename("a/note.md", "Note.md")).unwrap();
    assert!(v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result.unwrap().moved);
    v.reconcile();
    assert!(v.svc.is_synced(&v.roots, &v.index));
    let next = v.svc.plan(&v.mv(), &v.rename("y.md", "z.md"));
    assert_eq!(code(&next), None, "{next:?}");
    // A folder: every note below changes spelling.
    let plan = v.svc.plan(&v.mv(), &v.rename("a", "A")).unwrap();
    assert!(v.svc.apply(&v.mv(), &plan.plan_id, &mut Seen::default()).result.unwrap().moved);
    v.reconcile();
    let next = v.svc.plan(&v.mv(), &v.rename("y.md", "z.md"));
    assert_eq!(code(&next), None, "{next:?}");
    // The links still reach the note under its new spelling.
    assert_eq!(v.index.backlinks(Path::new(&v.abs("A/Note.md"))).len(), 2);
    // A note deleted and created again with another case, by another tool.
    fs::remove_file(v.root.join("y.md")).unwrap();
    v.reconcile();
    fs::write(v.root.join("Y.md"), "").unwrap();
    v.reconcile();
    let next = v.svc.plan(&v.mv(), &v.rename("b/x.md", "w.md"));
    assert_eq!(code(&next), None, "{next:?}");
}
