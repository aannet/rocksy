//! [`apply`] and [`undo`]: the only functions of the move engine that change
//! the vault.

use super::journal::{self, busy, Header, HeaderEdit, Journal, Loaded};
use super::plan::{apply_replacements, check_same_files, not_ready};
use super::{EditedNote, Hooks, Outcome, Plan, SkipReason, Skipped, Step, PLAN_TTL};
use crate::atomic::{write_atomic, RetryPolicy};
use crate::error::{ApiError, ErrorCode, ErrorKind, Result};
use crate::files::{is_savable_name, MAX_READ_BYTES};
use crate::fsops::{content_hash, rename_case_only, rename_no_replace, ContentHash, SourceUse, VaultGuard};
use crate::paths::{key_is_inside, mtime_ms, path_key};
use crate::tags::TagIndex;
use serde_json::json;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn stale(why: impl Into<String>) -> ApiError {
    ApiError::conflict(why).with_code(ErrorCode::PlanStale)
}

fn protected(why: impl Into<String>) -> ApiError {
    ApiError::invalid(why).with_code(ErrorCode::Protected)
}

/// The journal folder must not be inside the vault.
fn check_journal_dir(ops_dir: &Path, vault: &str) -> Result<()> {
    let windows = cfg!(windows);
    let ops = crate::paths::absolute_string(ops_dir)?;
    if key_is_inside(&path_key(&ops), &path_key(vault), windows) {
        return Err(protected(format!("the journal folder is inside the vault: {ops}")));
    }
    Ok(())
}

fn path_string(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Where the item of an operation is ("Where the item is" in
/// `docs/specs/link-update.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Source,
    Dest,
    Unknown,
}

pub(super) fn locate(source: &Path, dest: &Path, case_only: bool) -> Place {
    if case_only {
        // Both spellings "exist" on a case-insensitive volume: the folder
        // says how the single entry is spelled.
        let (Some(parent), Some(src), Some(dst)) = (source.parent(), source.file_name(), dest.file_name()) else {
            return Place::Unknown;
        };
        let wanted = dst.to_string_lossy().to_lowercase();
        let Ok(entries) = fs::read_dir(parent) else { return Place::Unknown };
        let names: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .filter(|n| n.to_string_lossy().to_lowercase() == wanted)
            .collect();
        return match names.as_slice() {
            [one] if one == dst => Place::Dest,
            [one] if one == src => Place::Source,
            _ => Place::Unknown,
        };
    }
    let there = |p: &Path| fs::symlink_metadata(p).is_ok();
    match (there(source), there(dest)) {
        (true, false) => Place::Source,
        (false, true) => Place::Dest,
        _ => Place::Unknown,
    }
}

/// A note read with its hash and the size and time of the handle read.
struct NoteRead {
    bytes: Vec<u8>,
    hash: ContentHash,
    size: u64,
    mtime_ms: u64,
}

fn read_note(path: &Path) -> std::io::Result<NoteRead> {
    let mut file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_READ_BYTES {
        return Err(std::io::Error::other("not a note that can be read"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(MAX_READ_BYTES + 1).read_to_end(&mut bytes)?;
    let meta = file.metadata()?;
    Ok(NoteRead { hash: content_hash(&bytes), size: meta.len(), mtime_ms: mtime_ms(&meta), bytes })
}

/// Writes `bytes` over the note at `path` with the atomic write of
/// `atomic.rs`, only if, right before the rename, the guard still accepts
/// the note and its size and modification time are those of `read`. A hook
/// error is returned in `crash` (the run must stop as a crash would).
fn write_note(
    path: &Path,
    bytes: &[u8],
    read: &NoteRead,
    guard: &VaultGuard,
    step: Step,
    hooks: &mut dyn Hooks,
    crash: &mut Option<ApiError>,
) -> std::result::Result<EditedNote, SkipReason> {
    if !is_savable_name(path) {
        return Err(SkipReason::Failed);
    }
    let checked = guard.entry(&path_string(path)).map_err(|_| SkipReason::Failed)?;
    let result = write_atomic(path, bytes, RetryPolicy::USER_FILE, || {
        if let Err(e) = hooks.before_step(step) {
            *crash = Some(e.clone());
            return Err(e);
        }
        guard.recheck(&checked)?;
        let meta = fs::metadata(path).map_err(|e| ApiError::from_io(&e, "cannot inspect the note"))?;
        if (meta.len(), mtime_ms(&meta)) != (read.size, read.mtime_ms) {
            return Err(ApiError::conflict(format!("{} changed on disk", path.display())));
        }
        Ok(())
    });
    match result {
        Ok(()) => {
            let meta = fs::metadata(path).ok();
            Ok(EditedNote {
                path: path.to_path_buf(),
                text: String::from_utf8_lossy(bytes).into_owned(),
                size: meta.as_ref().map_or(bytes.len() as u64, |m| m.len()),
                mtime_ms: meta.as_ref().map_or(0, mtime_ms),
            })
        }
        Err(e) if e.kind == ErrorKind::Conflict => Err(SkipReason::Changed),
        Err(_) => Err(SkipReason::Failed),
    }
}

/// A note of the plan, ready to be backed up and rewritten.
struct Prepared {
    /// Index in the header.
    i: usize,
    path_after: PathBuf,
    before: ContentHash,
    new_bytes: Vec<u8>,
}

/// Applies a plan made by [`super::plan_move`] (steps of "Apply" in
/// `docs/specs/link-update.md`): checks it is still current, backs up the
/// notes it rewrites and writes the journal header in `ops_dir` (the local
/// data folder's `ops/`), moves the item without ever replacing anything,
/// then rewrites each note whose content is still the planned one. A failure
/// after the move never undoes it: the outcome lists what was not rewritten
/// and [`undo`] can be run.
///
/// The caller (the shell) checks that `plan` is the one it kept for the
/// current vault and that the index is reconciled; `guard` must come from a
/// listing made after the plan.
///
/// Errors: `conflict` (`plan_stale`, `index_not_ready`, `exists`, `busy`),
/// `invalid` (`protected`, `invalid_name`, `invalid_target`), `not_found`,
/// `io`, and whatever a hook returns.
pub fn apply(
    plan: Plan,
    index: &TagIndex,
    guard: &VaultGuard,
    ops_dir: &Path,
    hooks: &mut dyn Hooks,
) -> Result<Outcome> {
    apply_at(plan, index, guard, ops_dir, hooks, Instant::now())
}

pub(super) fn apply_at(
    plan: Plan,
    index: &TagIndex,
    guard: &VaultGuard,
    ops_dir: &Path,
    hooks: &mut dyn Hooks,
    now: Instant,
) -> Result<Outcome> {
    // 1. Still the plan of this vault, of this index.
    if now.saturating_duration_since(plan.created) >= PLAN_TTL {
        return Err(stale("the plan expired"));
    }
    if path_key(&plan.vault) != path_key(guard.root()) {
        return Err(stale("the plan is for another vault"));
    }
    if index.is_reconciling() {
        return Err(not_ready("the index is being reconciled"));
    }
    if index.root().is_none_or(|root| path_key(&root) != path_key(guard.root())) {
        return Err(not_ready("the index holds another vault"));
    }
    if index.links_generation() != plan.links_generation {
        return Err(stale("the links of the vault changed since the plan"));
    }
    if plan.case_only && !plan.edits.is_empty() {
        return Err(ApiError::invalid("a case-only rename rewrites no note"));
    }
    check_journal_dir(ops_dir, guard.root())?;
    let source = guard.source(&path_string(&plan.source), SourceUse::Move)?;
    let parent = guard.folder(&plan.dest_parent)?;
    let dest = guard.destination(&source, &parent, &plan.name)?;
    if dest.path != plan.dest || dest.case_only != plan.case_only || source.rel() != plan.source_rel {
        return Err(stale("the destination changed since the plan"));
    }
    // The simulation of the plan holds only for the files it was made on:
    // a file the index has not seen yet (created, moved or deleted since)
    // could change what a rewritten link resolves to.
    let snapshot = index.link_snapshot().ok_or_else(|| not_ready("no vault in the index"))?;
    if snapshot.generation != plan.links_generation {
        return Err(stale("the links of the vault changed since the plan"));
    }
    check_same_files(&snapshot, guard)?;
    drop(snapshot);

    // One journal per vault: an ended one goes, an interrupted one blocks.
    let (journal_path, backups) = journal::journal_paths(ops_dir, guard.root());
    match journal::load(ops_dir, guard.root()) {
        Loaded::Missing => {}
        Loaded::Read(j) if j.ended() => journal::remove(ops_dir, guard.root())?,
        _ => return Err(busy()),
    }
    // Backups left by a run stopped before its header: nothing names them.
    if let Err(e) = fs::remove_dir_all(&backups) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(ApiError::from_io(&e, format!("cannot clear {}", backups.display())));
        }
    }

    // 2. Each note as it is now: changed ones are left out.
    let mut prepared: Vec<(Prepared, Vec<u8>)> = Vec::new();
    let mut early_skips: Vec<(PathBuf, PathBuf, SkipReason)> = Vec::new();
    for edit in &plan.edits {
        let skip = |reason| (edit.path_before.clone(), edit.path_after.clone(), reason);
        if !is_savable_name(&edit.path_before) || !is_savable_name(&edit.path_after) {
            early_skips.push(skip(SkipReason::Failed));
            continue;
        }
        if guard.entry(&path_string(&edit.path_before)).is_err() {
            early_skips.push(skip(SkipReason::Changed));
            continue;
        }
        let Ok(read) = read_note(&edit.path_before) else {
            early_skips.push(skip(SkipReason::Changed));
            continue;
        };
        if read.hash != edit.before {
            early_skips.push(skip(SkipReason::Changed));
            continue;
        }
        let new_text = std::str::from_utf8(&read.bytes).ok().and_then(|t| apply_replacements(t, &edit.replacements));
        let Some(new_text) = new_text else {
            early_skips.push(skip(SkipReason::Failed));
            continue;
        };
        let i = prepared.len();
        prepared.push((
            Prepared { i, path_after: edit.path_after.clone(), before: read.hash, new_bytes: new_text.into_bytes() },
            read.bytes,
        ));
    }

    // 3. Backups, then the header: the commit point.
    let mut header_edits = Vec::with_capacity(prepared.len());
    for (p, backup) in &prepared {
        hooks.before_step(Step::Backup(p.i))?;
        let name = format!("{}.bak", p.i);
        journal::write_backup(&backups, &name, backup)?;
        header_edits.push(HeaderEdit {
            i: p.i,
            path: path_string(&p.path_after),
            before: p.before.into(),
            after: content_hash(&p.new_bytes).into(),
            backup: name,
        });
    }
    let header = Header {
        v: 1,
        id: plan.id.clone(),
        vault: guard.root().to_string(),
        kind: "move".into(),
        created_ms: plan.created_ms,
        source: path_string(&plan.source),
        dest: path_string(&plan.dest),
        case_only: plan.case_only,
        edits: header_edits,
    };
    hooks.before_step(Step::Header)?;
    journal::write_header(&journal_path, &header)?;

    // 4. The move.
    hooks.before_step(Step::Move)?;
    let mut recheck = || {
        guard.recheck(&source)?;
        guard.recheck(&parent)
    };
    let moved = if plan.case_only {
        rename_case_only(source.path(), &dest.path, &mut recheck)
    } else {
        rename_no_replace(source.path(), &dest.path, &mut recheck)
    };
    if let Err(e) = moved {
        match locate(&plan.source, &plan.dest, plan.case_only) {
            Place::Source => {
                // Nothing changed in the vault: no journal.
                let _ = journal::remove(ops_dir, guard.root());
                return Err(e);
            }
            // The call failed after doing its work.
            Place::Dest => {}
            Place::Unknown => return Err(e),
        }
    }
    hooks.moved(&plan.source, &plan.dest, &plan.moved);
    hooks.before_step(Step::MoveLine)?;
    journal::append(&journal_path, &json!({ "move": "done" }))?;

    // 5. The rewrites, at the paths after the move.
    let guard_after = guard.after_move(&plan.source_rel, &plan.dest_rel);
    let mut edited = Vec::new();
    let mut skipped: Vec<Skipped> =
        early_skips.into_iter().map(|(_, after, reason)| Skipped { path: after, reason }).collect();
    for (p, _) in &prepared {
        hooks.before_step(Step::Edit(p.i))?;
        let mut crash = None;
        let result = match read_note(&p.path_after) {
            Ok(read) if read.hash == p.before => {
                write_note(&p.path_after, &p.new_bytes, &read, &guard_after, Step::EditRename(p.i), hooks, &mut crash)
            }
            Ok(_) => Err(SkipReason::Changed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(SkipReason::Changed),
            Err(_) => Err(SkipReason::Failed),
        };
        if let Some(e) = crash {
            return Err(e);
        }
        let r = match result {
            Ok(note) => {
                edited.push(note);
                "done"
            }
            Err(reason) => {
                skipped.push(Skipped { path: p.path_after.clone(), reason });
                reason.as_str()
            }
        };
        hooks.before_step(Step::EditLine(p.i))?;
        journal::append(&journal_path, &json!({ "edit": p.i, "r": r }))?;
    }

    // 6. The end.
    hooks.before_step(Step::End)?;
    let end = if skipped.is_empty() { "done" } else { "done_with_issues" };
    journal::append(&journal_path, &json!({ "end": end }))?;
    Ok(Outcome {
        moved: true,
        source: plan.source,
        dest: plan.dest,
        edited,
        skipped,
        moved_files: plan.moved,
        ended: true,
        error: None,
    })
}

/// Every file at or below `item`, visible or not, links not followed.
fn files_at(item: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![item.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&path) {
                pending.extend(entries.filter_map(|e| e.ok().map(|e| e.path())));
            }
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// `path` with the prefix `from` replaced by `to`.
fn rebase(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// Undoes the last rename or move of the vault of `guard`, whether it ended
/// or was interrupted, and also an interrupted undo: the same rules each
/// time, so running it again is safe ("Undo" in `docs/specs/link-update.md`).
/// Each note of the journal is restored from its backup only when its hash
/// is the one written by the operation; then the item is moved back without
/// replacing anything. Needs no index and no plan; `guard` must come from a
/// listing of the vault as it is now.
///
/// When the item cannot be put back, the outcome says why (`error`) and the
/// journal stays interrupted.
///
/// Errors: `not_found` (no journal, or already undone), `invalid` (an
/// unreadable journal: only dismiss can clear it; `protected`: the journal
/// folder is in the vault), `io` (the journal cannot be written), and
/// whatever a hook returns.
pub fn undo(ops_dir: &Path, guard: &VaultGuard, hooks: &mut dyn Hooks) -> Result<Outcome> {
    check_journal_dir(ops_dir, guard.root())?;
    let (journal_path, backups) = journal::journal_paths(ops_dir, guard.root());
    let j: Journal = match journal::load(ops_dir, guard.root()) {
        Loaded::Missing => return Err(ApiError::not_found("no rename or move to undo")),
        Loaded::Unreadable => return Err(ApiError::invalid("the journal cannot be read; it can only be dismissed")),
        Loaded::Read(j) => j,
    };
    if j.state().0 == super::JournalState::Undone {
        return Err(ApiError::not_found("the last rename or move is already undone"));
    }
    let h = &j.header;
    let (source, dest) = (PathBuf::from(&h.source), PathBuf::from(&h.dest));

    // Where the item is, and whether it can go back, before anything is
    // changed: restoring the notes first would point their links at a source
    // path that another entry may have taken.
    let place = locate(&source, &dest, h.case_only);
    let refused = |error: ApiError| Outcome {
        moved: false,
        source: dest.clone(),
        dest: source.clone(),
        edited: Vec::new(),
        skipped: Vec::new(),
        moved_files: Vec::new(),
        ended: false,
        error: Some(error),
    };
    match place {
        Place::Source => {}
        Place::Unknown => return Ok(refused(unknown_place(&source, &dest))),
        Place::Dest => {
            if let Err(e) = move_back(&source, &dest, h.case_only, guard, false) {
                return Ok(refused(e));
            }
        }
    }

    hooks.before_step(Step::UndoStart)?;
    journal::append(&journal_path, &json!({ "undo": "start" }))?;

    // The notes, in reverse order.
    let windows = cfg!(windows);
    let dest_key = path_key(&h.dest);
    let mut edited = Vec::new();
    let mut skipped = Vec::new();
    for e in h.edits.iter().rev() {
        hooks.before_step(Step::UndoEdit(e.i))?;
        let path = PathBuf::from(&e.path);
        if place == Place::Source && key_is_inside(&path_key(&e.path), &dest_key, windows) {
            // Under the destination while the item is at the source: this
            // note was never written.
            continue;
        }
        let mut crash = None;
        let result = restore(&path, e, &backups, guard, hooks, &mut crash);
        if let Some(err) = crash {
            return Err(err);
        }
        let r = match result {
            Ok(Some(note)) => {
                edited.push(note);
                "done"
            }
            Ok(None) => "done",
            Err(reason) => {
                skipped.push(Skipped { path: path.clone(), reason });
                reason.as_str()
            }
        };
        hooks.before_step(Step::UndoEditLine(e.i))?;
        journal::append(&journal_path, &json!({ "undoEdit": e.i, "r": r }))?;
    }

    // The item.
    hooks.before_step(Step::UndoMove)?;
    let mut moved = false;
    let mut moved_files = Vec::new();
    let back: Result<()> = match locate(&source, &dest, h.case_only) {
        Place::Source => Ok(()),
        Place::Unknown => Err(unknown_place(&source, &dest)),
        Place::Dest => {
            let files: Vec<(PathBuf, PathBuf)> =
                files_at(&dest).into_iter().map(|f| (f.clone(), rebase(&f, &dest, &source))).collect();
            match move_back(&source, &dest, h.case_only, guard, true) {
                Ok(()) => {
                    moved = true;
                    hooks.moved(&dest, &source, &files);
                    moved_files = files;
                    Ok(())
                }
                Err(e) if locate(&source, &dest, h.case_only) == Place::Source => {
                    // The call failed after doing its work.
                    let _ = e;
                    moved = true;
                    hooks.moved(&dest, &source, &files);
                    moved_files = files;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
    };
    hooks.before_step(Step::UndoMoveLine)?;
    let r = if back.is_ok() { "done" } else { "failed" };
    journal::append(&journal_path, &json!({ "undoMove": r }))?;

    // The notes were restored where the item was; the outcome gives their
    // paths after the run. A note inside the item went back with it.
    if moved {
        for note in &mut edited {
            note.path = rebase(&note.path, &dest, &source);
        }
        for s in &mut skipped {
            s.path = rebase(&s.path, &dest, &source);
        }
    }

    let mut outcome = Outcome {
        moved,
        source: dest,
        dest: source,
        edited,
        skipped,
        moved_files,
        ended: false,
        error: None,
    };
    match back {
        Ok(()) => {
            hooks.before_step(Step::UndoEnd)?;
            let end = if outcome.skipped.is_empty() { "done" } else { "done_with_issues" };
            journal::append(&journal_path, &json!({ "undoEnd": end }))?;
            outcome.ended = true;
        }
        Err(e) => outcome.error = Some(e),
    }
    Ok(outcome)
}

/// Restores one note from its backup. `Ok(None)`: it already holds its
/// content before the operation.
fn restore(
    path: &Path,
    e: &HeaderEdit,
    backups: &Path,
    guard: &VaultGuard,
    hooks: &mut dyn Hooks,
    crash: &mut Option<ApiError>,
) -> std::result::Result<Option<EditedNote>, SkipReason> {
    let before: ContentHash = e.before.into();
    let after: ContentHash = e.after.into();
    let read = match read_note(path) {
        Ok(read) => read,
        // Missing: never recreated.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Err(SkipReason::Changed),
        Err(_) => return Err(SkipReason::Failed),
    };
    if read.hash == before {
        return Ok(None);
    }
    if read.hash != after {
        return Err(SkipReason::Changed);
    }
    // A backup is only a plain file name of the backup folder.
    if e.backup.contains(['/', '\\']) || e.backup.starts_with('.') {
        return Err(SkipReason::Failed);
    }
    let backup = fs::read(backups.join(&e.backup)).map_err(|_| SkipReason::Failed)?;
    if content_hash(&backup) != before {
        return Err(SkipReason::Failed);
    }
    write_note(path, &backup, &read, guard, Step::UndoEditRename(e.i), hooks, crash).map(Some)
}

fn unknown_place(source: &Path, dest: &Path) -> ApiError {
    ApiError::io(format!("cannot tell where the item is: {} or {}", source.display(), dest.display()))
}

/// Moves the item from `dest` back to `source`, through the guards and a
/// rename that never replaces anything. With `rename` false, only the guards
/// run: the way back is free and leads to the source.
fn move_back(source: &Path, dest: &Path, case_only: bool, guard: &VaultGuard, rename: bool) -> Result<()> {
    let item = guard.source(&path_string(dest), SourceUse::Move)?;
    let parent_path = source.parent().ok_or_else(|| protected("no parent folder"))?;
    let name = source.file_name().and_then(|n| n.to_str()).ok_or_else(|| protected("no name"))?;
    let parent = guard.folder(&path_string(parent_path))?;
    let back = guard.destination(&item, &parent, name)?;
    if path_key(&path_string(&back.path)) != path_key(&path_string(source)) || back.case_only != case_only {
        return Err(protected(format!("the way back leads elsewhere: {}", back.path.display())));
    }
    if !rename {
        return Ok(());
    }
    let mut recheck = || {
        guard.recheck(&item)?;
        guard.recheck(&parent)
    };
    if case_only {
        rename_case_only(dest, &back.path, &mut recheck)
    } else {
        rename_no_replace(dest, &back.path, &mut recheck)
    }
}
