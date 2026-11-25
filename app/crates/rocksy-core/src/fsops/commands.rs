//! What the commands `create_note`, `create_folder`, `reveal_path` and
//! `copy_path` decide ("E2" in `docs/specs/tree-operations.md`). The shell
//! supplies the open vault, holds the [`super::OperationLock`] around the two
//! that write, and does what is left: telling the watcher, opening the file
//! explorer, filling the clipboard.
//!
//! Order of the checks: the open vault, the access policy, the vault guard
//! (a tree from a snapshot is refused first), the name.

use super::{create_dir_new, create_file_new, Checked, EntryKind, VaultGuard};
use crate::access::{AccessPolicy, PathOrigin};
use crate::error::{ApiError, ErrorCode, Result};
use crate::own_writes::FileStamp;
use crate::tree::Tree;
use serde::{Deserialize, Serialize};

/// `CreatedEntry` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedEntry {
    /// Absolute path of the new note or folder.
    pub path: String,
}

/// A creation that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub entry: CreatedEntry,
    /// What the shell records as an own write (zero for a folder).
    pub stamp: FileStamp,
}

/// The vault a file operation applies to, as the shell holds it.
#[derive(Debug, Clone, Copy)]
pub struct OpenVault<'a> {
    pub policy: &'a AccessPolicy,
    /// Root of the vault open in the tree (same string as `Tree.root`).
    pub root: Option<&'a str>,
    /// The tree the backend knows for it.
    pub tree: Option<&'a Tree>,
}

fn protected(message: impl Into<String>) -> ApiError {
    ApiError::invalid(message).with_code(ErrorCode::Protected)
}

impl OpenVault<'_> {
    /// A path the page sent: the access policy first, then the guard of the
    /// open vault. A refusal of the policy is `protected` like every other
    /// path outside the open vault.
    pub(super) fn guard(&self, path: &str, writes: bool) -> Result<VaultGuard> {
        let root = self.root.ok_or_else(|| protected(format!("no vault is open: {path}")))?;
        allowed(self.policy, path, writes)?;
        let tree = self.tree.ok_or_else(|| {
            ApiError::conflict(format!("the files of {root} are not listed yet")).with_code(ErrorCode::IndexNotReady)
        })?;
        VaultGuard::new(root, tree)
    }
}

pub(super) fn allowed(policy: &AccessPolicy, path: &str, writes: bool) -> Result<()> {
    let checked = if writes {
        policy.check_write(path, PathOrigin::Page)
    } else {
        policy.check_read(path, PathOrigin::Page)
    };
    checked.map_err(|e| protected(e.message))
}

/// Creates the empty note `<parent>/<name>.md` (`kind` file) or the folder
/// `<parent>/<name>` in the open vault. `name` is used exactly as received.
/// Nothing is ever replaced.
///
/// Errors: `invalid` (`invalid_name`, `protected`, `invalid_target`: the
/// parent is a file), `conflict` (`exists`, `index_not_ready`), `not_found`
/// (the parent is gone), `io`.
pub fn create_entry(vault: OpenVault<'_>, parent: &str, name: &str, kind: EntryKind) -> Result<Created> {
    let guard = vault.guard(parent, true)?;
    let parent = guard.folder(parent)?;
    // Runs the disk guards of the parent again, then the name rules, the path
    // length and the sibling names: the last look before the change. The
    // primitive below still refuses to replace.
    let path = guard.new_child(&parent, name, kind)?;
    let text = path
        .to_str()
        .ok_or_else(|| ApiError::invalid(format!("path is not valid Unicode: {}", path.display())))?
        .to_string();
    allowed(vault.policy, &text, true)?;
    let stamp = match kind {
        EntryKind::File => create_file_new(&path)?,
        EntryKind::Folder => {
            create_dir_new(&path)?;
            FileStamp { size: 0, mtime_ms: 0 }
        }
    };
    Ok(Created { entry: CreatedEntry { path: text }, stamp })
}

/// The vault root or a visible entry of the open vault, for what changes
/// nothing.
fn shown_entry(vault: OpenVault<'_>, path: &str) -> Result<Checked> {
    vault.guard(path, false)?.entry(path)
}

/// What `reveal_path` shows in the file explorer: the path the guard built
/// from the listed tree, not the caller's string.
///
/// Errors: `invalid` (`protected`), `conflict` (`index_not_ready`),
/// `not_found`, `io`.
pub fn reveal_target(vault: OpenVault<'_>, path: &str) -> Result<std::path::PathBuf> {
    Ok(shown_entry(vault, path)?.path().to_path_buf())
}

/// The text `copy_path` puts in the clipboard: the absolute path of the entry
/// with native separators, or (`relative`) its path in the vault with `/`.
///
/// Errors: as [`reveal_target`]; `invalid` (`invalid_target`: the vault root
/// has no relative path).
pub fn clipboard_text(vault: OpenVault<'_>, path: &str, relative: bool) -> Result<String> {
    let entry = shown_entry(vault, path)?;
    if !relative {
        return entry
            .path()
            .to_str()
            .map(str::to_string)
            .ok_or_else(|| ApiError::invalid("path is not valid Unicode"));
    }
    if entry.is_root() {
        return Err(ApiError::invalid("the vault root has no relative path").with_code(ErrorCode::InvalidTarget));
    }
    Ok(entry.rel().to_string())
}
