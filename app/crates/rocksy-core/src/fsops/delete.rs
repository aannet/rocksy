//! What the commands `delete_info` and `trash_entry` will decide ("J" in
//! `docs/specs/tree-operations.md`). No command calls it yet. The shell
//! supplies the open vault, holds the [`super::OperationLock`] around
//! [`trash_entry`] and retargets what it watches.

use super::trash::{check_shell_limits, unavailable_after, unproven, ItemState, Manifest, Trash};
use super::{OpenVault, SourceUse, Tombstones};
use crate::error::{ErrorCode, Result};
use crate::tags::VaultIndex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the confirmation of a move to the trash shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteInfo {
    pub is_dir: bool,
    /// Files in the item (1 for a file).
    pub files: u64,
    /// Folders under a folder, itself excluded.
    pub folders: u64,
    /// Links from notes outside the item that resolve to it or under it;
    /// `None` while the index is not reconciled.
    pub backlinks: Option<u64>,
}

/// An item that went to the trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trashed {
    /// The path the guard built for it.
    pub path: PathBuf,
    pub is_dir: bool,
    /// Every file that left with it (itself, for a file), dot files included.
    pub files: Vec<PathBuf>,
}

/// Counts the item from the listed tree, and the links that will stop working.
/// Reads no file (a folder is walked, for the guards). Give `index` only when
/// the shell knows it matches the disk; one that is reconciling, or holds
/// another vault, answers `None` anyway.
///
/// Errors: `invalid` (`protected`), `conflict` (`index_not_ready`),
/// `not_found`, `io`.
pub fn delete_info(vault: OpenVault<'_>, path: &str, index: Option<&VaultIndex>) -> Result<DeleteInfo> {
    let guard = vault.guard(path, false)?;
    let item = guard.source(path, SourceUse::Trash)?;
    let is_dir = item.kind() == super::EntryKind::Folder;
    let (files, folders) = if is_dir { guard.count_below(item.rel()) } else { (1, 0) };
    let backlinks = index
        .filter(|index| !index.is_reconciling())
        .and_then(|index| index.links_into(guard.root(), item.rel()));
    Ok(DeleteInfo { is_dir, files, folders, backlinks })
}

/// Moves a visible file or folder of the open vault to the trash.
///
/// Whatever the answer, every file that is no longer at its place is added to
/// `tombstones`, those `is_open` answers for last (they are kept longest), so
/// that a late save does not recreate them. After an error the caller must
/// still list the vault again: something may have left.
///
/// Errors: `invalid` (`protected`), `conflict` (`index_not_ready`),
/// `not_found`, `io` (`trash_unavailable`: the item is in place; without a
/// code: it left, wholly or partly, and the message says where to look).
pub fn trash_entry(
    vault: OpenVault<'_>,
    path: &str,
    trash: &dyn Trash,
    tombstones: &Tombstones,
    is_open: &dyn Fn(&Path) -> bool,
) -> Result<Trashed> {
    let guard = vault.guard(path, true)?;
    let item = guard.source(path, SourceUse::Trash)?;
    let manifest = Manifest::of(item.path())?;
    check_shell_limits(&manifest)?;
    // The last look before the change.
    guard.recheck(&item)?;
    let answer = trash.trash(item.path());
    let state = manifest.state();

    let mut gone: Vec<&Path> = manifest
        .files()
        .filter(|file| {
            // "Cannot say" counts as gone: a save is only refused to a path
            // that does not exist anyway.
            state != ItemState::InPlace && std::fs::symlink_metadata(file).is_err()
        })
        .collect();
    gone.sort_by_key(|file| is_open(file));
    let texts: Vec<_> = gone.iter().map(|file| file.to_string_lossy()).collect();
    tombstones.add_batch(texts.iter().map(|t| t.as_ref()));

    // The disk contradicts an answer that says "gone" or "still there".
    match answer {
        Ok(()) if state == ItemState::Gone => Ok(Trashed {
            path: item.path().to_path_buf(),
            is_dir: manifest.is_dir(),
            files: manifest.files().map(Path::to_path_buf).collect(),
        }),
        Ok(()) if state == ItemState::InPlace => Err(unavailable_after(item.path())),
        Ok(()) => Err(unproven(item.path())),
        Err(e) if e.code == Some(ErrorCode::TrashUnavailable) && state != ItemState::InPlace => {
            Err(unproven(item.path()))
        }
        Err(e) => Err(e),
    }
}
