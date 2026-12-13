//! Rocksy core: everything the app does that is not user interface.
//!
//! The crate has no UI dependency (no tauri, no async runtime). Every function
//! that persists Rocksy's own data takes the application data directory
//! (`data_dir`) explicitly; nothing is ever derived from, or written next to,
//! a vault. The writes the app makes inside a vault are [`save_file`] and
//! the file operations of [`fsops`] (creation of an empty note or folder,
//! [`create_entry`]); the only deletion is that of its own orphaned
//! temporary files
//! ([`clean_vault_temp_files`]); a delete asked by the user moves the item to
//! the system trash ([`trash_entry`]). Small data that follows the user (vault
//! list, session) and large derived data (tree snapshots, indexes) can live
//! in two directories: see [`appdata`].
//! Beyond serialization the dependencies are `notify`, for [`watch_vault`],
//! the search engine, and the system bindings of the no-replace rename and of
//! the Recycle Bin.
//!
//! All public data types serialize to the camelCase JSON described in
//! `CONTRACT.md`.

pub mod access;
pub mod appdata;
mod atomic;
mod excerpt;
pub mod error;
pub mod files;
pub mod fsops;
pub mod moves;
pub mod own_writes;
pub mod paths;
pub mod refresh;
pub mod search;
pub mod session;
pub mod tags;
pub mod tree;
pub mod vaults;
pub mod watch;

#[cfg(test)]
pub(crate) mod testutil;

// A test build leaves out the Recycle Bin adapter, the only user of these.
#[cfg(all(windows, any(test, feature = "test-trash")))]
use {windows as _, windows_core as _};

pub use access::{load_opened, save_opened, AccessPolicy, PathOrigin, PathStyle, DOT_ENTRY_REFUSED};
pub use appdata::{
    clean_vault_temp_files, migrate_derived_data, purge_vault_data, remove_stale_temp_files, DerivedData,
};
pub use error::{ApiError, ErrorCode, ErrorKind, Result};
pub use files::{check_external_url, is_savable_name, read_file, save_file, save_file_guarded, FileContent, SaveResult};
pub use fsops::{
    check_extension_kept, content_hash, copy_file_new, create_dir_new, create_file_new, rename_case_only,
    rename_no_replace, validate_name, Checked, ContentHash, Destination, EntryKind, NameReason, SourceUse,
    Tombstones, VaultGuard,
};
pub use fsops::{clipboard_text, create_entry, reveal_target, Created, CreatedEntry, OpenVault, OperationLock};
pub use fsops::{copy_entry, free_copy_name, run_copy, CopyResult, MAX_COPY_BYTES, MAX_COPY_ENTRIES};
pub use fsops::{delete_info, system_trash, trash_entry, DeleteInfo, NoTrash, Trash, Trashed};
#[cfg(any(test, feature = "test-trash"))]
pub use fsops::FakeTrash;
#[cfg(all(windows, not(test), not(feature = "test-trash")))]
pub use fsops::WindowsTrash;
pub use own_writes::{ChangedPaths, FileStamp, OwnWrites};
pub use refresh::{refresh_pass, RefreshOutcome};
pub use search::{SearchHit, SearchMatch, SearchResult};
pub use session::{load_session, save_session, Session};
pub use tags::{
    file_tags, link_spans, percent_decode, tags_index_path, BuildOptions, CancelToken, Fragment, Housekeeping,
    IndexReady, LinkKind, LinkRef, LinkResolver, LinkSpan, OutLink, ReconcileOutcome, ReconcileReport, TagCount, TagIndex, TagSource, TagStats,
    TagsProgress, TagsReady, UnresolvedLink, VaultIndex, MAX_RESULTS, SEARCH_COMMIT_DELAY, TAGS_SAVE_DELAY,
};
pub use tree::{
    list_tree, list_tree_cancellable, load_tree_snapshot, open_tree, reconcile_tree, refresh_tree,
    save_tree_snapshot, tree_snapshot_path, update_snapshot_entry, IpcTree, Tree, TreeEntry, TreeRefresh,
};
pub use vaults::{
    add_vault, find_vault, list_vaults, remove_vault, vault_for_path, VaultRef,
};

pub use watch::{watch_vault, ChangeBatch, VaultWatcher, WatchOptions};

/// Crate version (the app version reported in `StartupInfo.version`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
