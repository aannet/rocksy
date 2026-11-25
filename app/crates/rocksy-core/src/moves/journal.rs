//! The journal of the last rename or move of a vault: JSON lines in the
//! local data folder (`ops/`), with the backups of the rewritten notes in a
//! folder of the same name. Never in the vault.
//!
//! The header is written whole (temporary file, sync, rename) after every
//! backup it names is synced: it is the commit point. Progress lines are
//! appended and synced one by one; they inform, undo never relies on them.

use crate::atomic::write_data_file;
use crate::error::{ApiError, ErrorCode, Result};
use crate::fsops::ContentHash;
use crate::paths::{fnv1a64, path_key};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Sub-folder of the local data folder that holds the journals.
pub const OPS_DIR: &str = "ops";

/// The journal file of `vault` (root as in `Tree.root`) in `ops_dir`, and
/// the folder of its backups.
pub fn journal_paths(ops_dir: &Path, vault: &str) -> (PathBuf, PathBuf) {
    let key = format!("{:016x}", fnv1a64(path_key(vault).as_bytes()));
    (ops_dir.join(format!("{key}.jsonl")), ops_dir.join(key))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HashJson {
    pub len: u64,
    pub fnv: u64,
}

impl From<ContentHash> for HashJson {
    fn from(h: ContentHash) -> Self {
        Self { len: h.len, fnv: h.fnv }
    }
}

impl From<HashJson> for ContentHash {
    fn from(h: HashJson) -> Self {
        Self { len: h.len, fnv: h.fnv }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HeaderEdit {
    pub i: usize,
    /// Absolute path of the note after the move.
    pub path: String,
    pub before: HashJson,
    pub after: HashJson,
    /// File name of the backup in the backup folder.
    pub backup: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Header {
    pub v: u32,
    pub id: String,
    pub vault: String,
    pub kind: String,
    pub created_ms: u64,
    pub source: String,
    pub dest: String,
    pub case_only: bool,
    pub edits: Vec<HeaderEdit>,
}

/// State of a journal ("States" in `docs/specs/link-update.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalState {
    /// An apply or an undo did not reach its end line.
    Interrupted,
    Done,
    DoneWithIssues,
    Undone,
}

impl JournalState {
    pub fn as_str(self) -> &'static str {
        match self {
            JournalState::Interrupted => "interrupted",
            JournalState::Done => "done",
            JournalState::DoneWithIssues => "done_with_issues",
            JournalState::Undone => "undone",
        }
    }
}

/// The last run recorded in a journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalPhase {
    Apply,
    Undo,
}

impl JournalPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            JournalPhase::Apply => "apply",
            JournalPhase::Undo => "undo",
        }
    }
}

/// What [`journal_info`] tells about the journal of a vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalInfo {
    pub id: String,
    pub state: JournalState,
    pub phase: JournalPhase,
    pub source: String,
    pub dest: String,
    pub created_ms: u64,
    /// Notes the operation rewrites.
    pub edits: usize,
    /// [`super::undo`] can run: not undone, and readable. An unreadable
    /// journal is reported interrupted with `can_undo` false and empty
    /// paths: it can only be dismissed.
    pub can_undo: bool,
}

/// A journal read from disk.
pub(super) enum Loaded {
    Missing,
    /// The file exists but its header cannot be read.
    Unreadable,
    Read(Journal),
}

pub(super) struct Journal {
    pub header: Header,
    pub lines: Vec<Value>,
}

impl Journal {
    fn has(&self, key: &str) -> bool {
        self.lines.iter().any(|l| l.get(key).is_some())
    }

    pub fn state(&self) -> (JournalState, JournalPhase) {
        if self.has("undoEnd") {
            (JournalState::Undone, JournalPhase::Undo)
        } else if self.has("undo") {
            (JournalState::Interrupted, JournalPhase::Undo)
        } else if let Some(end) = self.lines.iter().find_map(|l| l.get("end").and_then(Value::as_str)) {
            let state = if end == "done" { JournalState::Done } else { JournalState::DoneWithIssues };
            (state, JournalPhase::Apply)
        } else {
            (JournalState::Interrupted, JournalPhase::Apply)
        }
    }

    pub fn ended(&self) -> bool {
        !matches!(self.state().0, JournalState::Interrupted)
    }
}

/// Reads the journal of `vault`. Lines that are not valid JSON (one cut by
/// a crash) are ignored; the first line must be a header of this vault.
pub(super) fn load(ops_dir: &Path, vault: &str) -> Loaded {
    let (path, _) = journal_paths(ops_dir, vault);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
        Err(_) => return Loaded::Unreadable,
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.split('\n');
    let header = lines
        .next()
        .and_then(|first| serde_json::from_str::<Header>(first).ok())
        .filter(|h| h.v == 1 && h.kind == "move" && path_key(&h.vault) == path_key(vault));
    let Some(header) = header else { return Loaded::Unreadable };
    let lines = lines.filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(Value::is_object).collect();
    Loaded::Read(Journal { header, lines })
}

/// The journal of the last rename or move of `vault`, if any.
pub fn journal_info(ops_dir: &Path, vault: &str) -> Option<JournalInfo> {
    match load(ops_dir, vault) {
        Loaded::Missing => None,
        Loaded::Unreadable => Some(JournalInfo {
            id: String::new(),
            state: JournalState::Interrupted,
            phase: JournalPhase::Apply,
            source: String::new(),
            dest: String::new(),
            created_ms: 0,
            edits: 0,
            can_undo: false,
        }),
        Loaded::Read(journal) => {
            let (state, phase) = journal.state();
            let h = &journal.header;
            Some(JournalInfo {
                id: h.id.clone(),
                state,
                phase,
                source: h.source.clone(),
                dest: h.dest.clone(),
                created_ms: h.created_ms,
                edits: h.edits.len(),
                can_undo: state != JournalState::Undone,
            })
        }
    }
}

/// Deletes the journal of `vault`, then its backups. The vault is not
/// touched.
///
/// Errors: `io`.
pub fn dismiss(ops_dir: &Path, vault: &str) -> Result<()> {
    remove(ops_dir, vault)
}

pub(super) fn remove(ops_dir: &Path, vault: &str) -> Result<()> {
    let (journal, backups) = journal_paths(ops_dir, vault);
    let gone = |r: io::Result<()>, p: &Path| match r {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ApiError::from_io(&e, format!("cannot delete {}", p.display()))),
    };
    // The journal first: a header never names a backup that is gone.
    gone(fs::remove_file(&journal), &journal)?;
    gone(fs::remove_dir_all(&backups), &backups)
}

pub(super) fn busy() -> ApiError {
    ApiError::conflict("an interrupted rename or move waits to be undone or dismissed").with_code(ErrorCode::Busy)
}

fn sync_dir(dir: &Path) {
    // Makes the new entries of a folder durable (not possible, and not
    // needed, on Windows).
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Writes and syncs one backup; never replaces an existing file.
pub(super) fn write_backup(backups: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(backups).map_err(|e| ApiError::from_io(&e, format!("cannot create {}", backups.display())))?;
    let path = backups.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| ApiError::from_io(&e, format!("cannot create {}", path.display())))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| ApiError::from_io(&e, format!("cannot write {}", path.display())))?;
    sync_dir(backups);
    Ok(())
}

/// Writes the header as the whole content of a new journal (temporary file,
/// sync, rename, folder sync).
pub(super) fn write_header(journal: &Path, header: &Header) -> Result<()> {
    let mut line = serde_json::to_vec(header).map_err(|e| ApiError::io(format!("cannot encode the journal: {e}")))?;
    line.push(b'\n');
    write_data_file(journal, &line)
}

/// Appends one line and syncs it. The journal must exist (a line never
/// starts a journal without its header). A line cut by a crash is closed
/// first, so that the new one stands on its own.
pub(super) fn append(journal: &Path, value: &Value) -> Result<()> {
    let fail = |e: io::Error| ApiError::from_io(&e, format!("cannot write the journal {}", journal.display()));
    let mut file = OpenOptions::new().read(true).append(true).open(journal).map_err(fail)?;
    let len = file.metadata().map_err(fail)?.len();
    let mut line = Vec::with_capacity(64);
    if len > 0 {
        let mut last = [0u8; 1];
        file.seek(SeekFrom::End(-1)).and_then(|_| file.read_exact(&mut last)).map_err(fail)?;
        if last[0] != b'\n' {
            line.push(b'\n');
        }
    }
    line.extend(serde_json::to_vec(value).map_err(|e| ApiError::io(format!("cannot encode the journal: {e}")))?);
    line.push(b'\n');
    file.write_all(&line).and_then(|_| file.sync_all()).map_err(fail)
}
