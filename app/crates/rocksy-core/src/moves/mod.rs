//! Move engine: rename and move a file or folder of the open vault, with the
//! rewrite of the links that point to what moved (`docs/specs/link-update.md`,
//! lots F and G). The commands of lot G reach it through [`MoveService`].
//!
//! * [`plan_move`] checks the request, simulates the resolution of every link
//!   of the index after the move, rereads the notes to rewrite and returns a
//!   [`Plan`]. It writes nothing anywhere.
//! * [`apply`] backs up the notes it will rewrite and writes a journal in the
//!   local data folder (never in the vault), moves the item with a rename
//!   that never replaces anything, then rewrites the notes whose content is
//!   still the one planned.
//! * [`undo`] restores the state before the operation from the journal, also
//!   after an interruption; [`dismiss`] forgets the journal. There is no
//!   resume: recovery is undo or dismiss.
//!
//! Nothing here overwrites what it does not expect: a note is written only
//! when its content hash is the one planned (or, for an undo, the one written)
//! and its modification time has not moved since it was read; the move never
//! replaces an entry; nothing in the vault is ever deleted.

mod apply;
mod journal;
mod plan;
mod rewrite;
mod service;
#[cfg(test)]
mod tests;

use crate::error::{ApiError, Result};
use crate::fsops::{ContentHash, Tombstones};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub use apply::{apply, undo};
pub use journal::{dismiss, journal_info, journal_paths, JournalInfo, JournalPhase, JournalState, OPS_DIR};
pub use plan::plan_move;
pub use service::{
    key_in, refuse_if_interrupted, rekey_moved, settle_outcome, ApplyResult, FileOpJournal, MovePlan, MoveService,
    MoveVault, MoveWarningInfo, Ran, SkippedFile, GATE_WAIT, MAX_WARNINGS,
};

/// How long a plan may wait before it is applied.
pub const PLAN_TTL: Duration = Duration::from_secs(120);
/// Most files one operation moves (every file under a moved folder).
pub const MAX_MOVED_FILES: usize = 10_000;
/// Most notes one operation rewrites.
pub const MAX_EDITED_NOTES: usize = 1_000;
/// Most links one operation rewrites.
pub const MAX_REWRITTEN_LINKS: usize = 20_000;
/// Largest canvas read for the `canvas` warning.
pub const MAX_CANVAS_BYTES: u64 = 5 * 1024 * 1024;
/// Most canvases read by one plan.
pub const MAX_CANVASES: usize = 200;

/// A rename (`dest_parent` is the folder of `source`) or a move. Absolute
/// paths, as the page sends them; `name` is the full name the item gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveRequest {
    pub source: String,
    pub dest_parent: String,
    pub name: String,
}

/// Kind of a [`MoveWarning`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WarningKind {
    /// Links whose target cannot be kept: no candidate text resolves to it,
    /// or a quoting rule of the frontmatter forbids it. Not rewritten.
    NotRewritable,
    /// Links that did not resolve and will resolve after the move. Left as
    /// written.
    NowResolved,
    /// A canvas whose file nodes reference a moved file. Never rewritten.
    Canvas,
    /// Canvases not checked (too large, unreadable, not JSON, or beyond the
    /// first [`MAX_CANVASES`]).
    CanvasUnchecked,
}

impl WarningKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WarningKind::NotRewritable => "not_rewritable",
            WarningKind::NowResolved => "now_resolved",
            WarningKind::Canvas => "canvas",
            WarningKind::CanvasUnchecked => "canvas_unchecked",
        }
    }
}

/// Something the user should see before applying a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveWarning {
    pub kind: WarningKind,
    /// Note or canvas concerned, absolute, before the move; `None` for
    /// [`WarningKind::CanvasUnchecked`].
    pub path: Option<PathBuf>,
    /// Links, canvas references, or unchecked canvases.
    pub count: usize,
}

/// The rewrite of one note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub path_before: PathBuf,
    pub path_after: PathBuf,
    /// Hash of the text read by the plan.
    pub before: ContentHash,
    /// Modification time of that text (equal to the index's).
    pub mtime_ms: u64,
    /// Byte ranges of the text read and their new content, in order, never
    /// overlapping: only the target of a link.
    pub replacements: Vec<(usize, usize, String)>,
}

/// A planned rename or move. Only [`plan_move`] makes one, and [`apply`]
/// consumes it: a plan is applied at most once.
#[derive(Debug)]
pub struct Plan {
    id: String,
    vault: String,
    source: PathBuf,
    dest: PathBuf,
    dest_parent: String,
    name: String,
    source_rel: String,
    dest_rel: String,
    is_dir: bool,
    case_only: bool,
    /// Absolute paths (before, after) of every file moved.
    moved: Vec<(PathBuf, PathBuf)>,
    edits: Vec<Edit>,
    warnings: Vec<MoveWarning>,
    links_generation: u64,
    created: Instant,
    created_ms: u64,
}

impl Plan {
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Root of the vault, as in `Tree.root`.
    pub fn vault(&self) -> &str {
        &self.vault
    }
    pub fn source(&self) -> &Path {
        &self.source
    }
    /// Where the item will be.
    pub fn dest(&self) -> &Path {
        &self.dest
    }
    pub fn is_dir(&self) -> bool {
        self.is_dir
    }
    /// Same folder, name changed by case only: no note is rewritten.
    pub fn case_only(&self) -> bool {
        self.case_only
    }
    /// Files under the moved item (1 for a file).
    pub fn moved_files(&self) -> usize {
        self.moved.len()
    }
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }
    pub fn rewritten_links(&self) -> usize {
        self.edits.iter().map(|e| e.replacements.len()).sum()
    }
    pub fn warnings(&self) -> &[MoveWarning] {
        &self.warnings
    }
    /// `TagIndex::links_generation` when the plan was made.
    pub fn links_generation(&self) -> u64 {
        self.links_generation
    }
    /// Milliseconds since the Unix epoch when the plan was made.
    pub fn created_ms(&self) -> u64 {
        self.created_ms
    }
    /// Absolute paths, before the move, of every file moved or rewritten.
    pub fn touched(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self.moved.iter().map(|(from, _)| from.clone()).collect();
        for edit in &self.edits {
            if !out.contains(&edit.path_before) {
                out.push(edit.path_before.clone());
            }
        }
        out
    }
}

/// Why a note was not rewritten or restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Its content is not the one expected (changed since the plan, or since
    /// the operation for an undo), or it is gone. Never written.
    Changed,
    /// The write failed, or a guard refused the note. Not written.
    Failed,
}

impl SkipReason {
    pub fn as_str(self) -> &'static str {
        match self {
            SkipReason::Changed => "changed",
            SkipReason::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// Where the note is after the run.
    pub path: PathBuf,
    pub reason: SkipReason,
}

/// A note written by the run (rewritten by an apply, restored by an undo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedNote {
    pub path: PathBuf,
    /// The text written, to feed the index without rereading the note.
    pub text: String,
    pub size: u64,
    pub mtime_ms: u64,
}

/// What an apply or an undo did.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// This run moved the item from `source` to `dest`.
    pub moved: bool,
    /// Where the item was (for an undo: the destination of the operation).
    pub source: PathBuf,
    /// Where the item goes (for an undo: the source of the operation).
    pub dest: PathBuf,
    pub edited: Vec<EditedNote>,
    pub skipped: Vec<Skipped>,
    /// Absolute paths (before, after) of the files this run moved.
    pub moved_files: Vec<(PathBuf, PathBuf)>,
    /// The journal got its end line (`end` for an apply, `undoEnd` for an
    /// undo). False: it stays interrupted and offers undo or dismiss.
    pub ended: bool,
    /// Why an undo could not put the item back (the journal stays
    /// interrupted). Always `None` for an apply, which returns its errors.
    pub error: Option<ApiError>,
}

/// The points of an apply or an undo where [`Hooks::before_step`] is called:
/// before each change on disk or in the journal, so that a test can stop the
/// run at any of them as a crash would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Before writing backup `i` (apply).
    Backup(usize),
    /// Before writing the journal header, the commit point.
    Header,
    /// Before the move.
    Move,
    /// After the move, before its journal line.
    MoveLine,
    /// Before reading and rewriting note `i` of the header.
    Edit(usize),
    /// Inside the atomic write of note `i`, before the rename that replaces
    /// it (before its modification time is compared).
    EditRename(usize),
    /// After note `i` was handled, before its journal line.
    EditLine(usize),
    /// Before the end line.
    End,
    /// Before the `undo` line.
    UndoStart,
    /// Before restoring note `i`.
    UndoEdit(usize),
    /// Inside the atomic write that restores note `i`, before its rename.
    UndoEditRename(usize),
    /// After note `i` was handled, before its journal line.
    UndoEditLine(usize),
    /// Before the move back.
    UndoMove,
    /// After the move back, before its journal line.
    UndoMoveLine,
    /// Before the `undoEnd` line.
    UndoEnd,
}

/// Callbacks of [`apply`] and [`undo`].
pub trait Hooks {
    /// Called at each [`Step`]. An error stops the run at once, without any
    /// cleanup, as a crash would: tests inject faults here. A no-op in the
    /// app.
    fn before_step(&mut self, _step: Step) -> Result<()> {
        Ok(())
    }
    /// Called right after a move step succeeded (apply or undo), with every
    /// file it moved: the shell re-keys its watched files and adds tombstones
    /// here ([`tombstone_moved`]).
    fn moved(&mut self, _from: &Path, _to: &Path, _files: &[(PathBuf, PathBuf)]) {}
}

/// Hooks that do nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoHooks;

impl Hooks for NoHooks {}

/// Adds the old path of every moved file to `tombstones`, the open documents
/// last, so that a batch larger than the capacity drops other paths before
/// an open document (only open documents can be saved by the page).
pub fn tombstone_moved(tombstones: &Tombstones, files: &[(PathBuf, PathBuf)], is_open: &dyn Fn(&Path) -> bool) {
    let (open, other): (Vec<&Path>, Vec<&Path>) = files.iter().map(|(from, _)| from.as_path()).partition(|p| is_open(p));
    let paths: Vec<String> = other.iter().chain(open.iter()).map(|p| p.to_string_lossy().into_owned()).collect();
    tombstones.add_batch(paths.iter().map(String::as_str));
}
