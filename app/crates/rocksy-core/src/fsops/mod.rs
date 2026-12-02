//! Primitives of the file operations of the tree (create, rename, move, copy,
//! trash): `docs/specs/tree-operations.md`. The commands reach them through
//! [`create_entry`], [`reveal_target`], [`clipboard_text`] and [`run_copy`]
//! (copy and duplicate, around [`copy_entry`]).
//!
//! Two rules hold everywhere here. Nothing that exists is ever replaced or
//! truncated: every primitive that creates or moves an entry refuses a taken
//! destination, and none has a fallback that could overwrite. Nothing is ever
//! deleted, except the temporary file [`copy_file_new`] has just created
//! itself: a delete asked by the user goes through [`Trash`] ([`trash_entry`]).

mod commands;
mod copy;
mod delete;
mod guard;
mod names;
mod oplock;
mod ops;
mod tombstones;
mod trash;

use crate::paths::fnv1a64;

pub use commands::{clipboard_text, create_entry, reveal_target, Created, CreatedEntry, OpenVault};
pub use copy::{copy_entry, free_copy_name, run_copy, CopyResult, MAX_COPY_BYTES, MAX_COPY_ENTRIES};
pub use delete::{delete_info, trash_entry, DeleteInfo, Trashed};
pub use guard::{Checked, Destination, SourceUse, VaultGuard, MAX_PATH_UNITS};
pub use names::{check_extension_kept, validate_name, EntryKind, NameReason, MAX_NAME_UNITS};
pub use oplock::{Operation, OperationLock};
pub use ops::{copy_file_new, create_dir_new, create_file_new, rename_case_only, rename_no_replace};
pub use tombstones::{Tombstones, TOMBSTONE_CAPACITY, TOMBSTONE_TTL};
#[cfg(any(test, feature = "test-trash"))]
pub use trash::FakeTrash;
pub use trash::{
    check_shell_limits, outcome, shell_path, system_trash, ItemState, Manifest, NoTrash, PostDelete, ShellReport,
    Trash, Verdict, DELETE_RECYCLE_IF_POSSIBLE,
};
#[cfg(all(windows, not(test), not(feature = "test-trash")))]
pub use trash::WindowsTrash;

/// Length and FNV-1a of a content. It detects changes, not attacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentHash {
    pub len: u64,
    pub fnv: u64,
}

/// [`ContentHash`] of `bytes`.
pub fn content_hash(bytes: &[u8]) -> ContentHash {
    ContentHash { len: bytes.len() as u64, fnv: fnv1a64(bytes) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_hash_is_the_length_and_fnv() {
        assert_eq!(content_hash(b""), ContentHash { len: 0, fnv: 0xcbf2_9ce4_8422_2325 });
        assert_eq!(content_hash(b"a"), ContentHash { len: 1, fnv: 0xaf63_dc4c_8601_ec8c });
        assert_ne!(content_hash(b"ab"), content_hash(b"ba"));
    }
}
