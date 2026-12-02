//! The system trash ("Trash interface" in `docs/specs/tree-operations.md`).
//!
//! Nothing here deletes anything. [`NoTrash`] refuses, `FakeTrash` renames
//! into a folder, and the Windows adapter asks the shell to recycle and vetoes
//! what the shell does not announce as recycled. A test build (unit tests, or
//! the `test-trash` feature the crate enables for its own tests) does not
//! compile the Windows adapter at all: no test executable can reach the shell.

#[cfg(any(test, feature = "test-trash"))]
mod fake;
mod outcome;
#[cfg(all(windows, not(test), not(feature = "test-trash")))]
mod windows;

use crate::error::{ApiError, ErrorCode, Result};
use std::path::Path;

#[cfg(any(test, feature = "test-trash"))]
pub use fake::FakeTrash;
pub use outcome::{
    check_shell_limits, outcome, shell_path, ItemState, Manifest, PostDelete, ShellReport, Verdict,
    DELETE_RECYCLE_IF_POSSIBLE,
};
#[cfg(all(windows, not(test), not(feature = "test-trash")))]
pub use windows::WindowsTrash;

/// The system trash.
pub trait Trash: Send + Sync {
    /// Moves `path` (file or folder) to the system trash. Never deletes
    /// permanently: when the item cannot be recycled, returns
    /// `trash_unavailable` and leaves it in place.
    ///
    /// `path` must come from [`super::VaultGuard`].
    ///
    /// Errors: `io` (`trash_unavailable`: the item is in place; without a code:
    /// part of it, or all of it, left its place and the message says where to
    /// look), `not_found`.
    fn trash(&self, path: &Path) -> Result<()>;
}

fn unavailable(why: impl std::fmt::Display, path: &Path) -> ApiError {
    ApiError::io(format!("trash unavailable ({why}), the item stays in place: {}", path.display()))
        .with_code(ErrorCode::TrashUnavailable)
}

/// For a caller whose trash said "done" while the item is still there.
pub(super) fn unavailable_after(path: &Path) -> ApiError {
    unavailable("the item is still there", path)
}

pub(super) use outcome::unproven;

/// A platform without a trash: always refuses.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTrash;

impl Trash for NoTrash {
    fn trash(&self, path: &Path) -> Result<()> {
        Err(unavailable("not supported on this platform", path))
    }
}

/// The trash of the running system: the Recycle Bin on Windows, [`NoTrash`]
/// elsewhere (and in test builds).
pub fn system_trash() -> Box<dyn Trash> {
    #[cfg(all(windows, not(test), not(feature = "test-trash")))]
    {
        Box::new(WindowsTrash)
    }
    #[cfg(not(all(windows, not(test), not(feature = "test-trash"))))]
    {
        Box::new(NoTrash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::testutil::{all_files, TempDir};

    #[test]
    fn no_trash_refuses_and_leaves_the_item() {
        let dir = TempDir::new("no-trash");
        let note = dir.write("a/note.md", "kept");
        for path in [note.clone(), dir.path().join("a"), dir.path().join("missing")] {
            let err = NoTrash.trash(&path).unwrap_err();
            assert_eq!((err.kind, err.code), (ErrorKind::Io, Some(ErrorCode::TrashUnavailable)));
        }
        assert_eq!(all_files(dir.path()), ["a/note.md"]);
        assert_eq!(std::fs::read(note).unwrap(), b"kept");
    }

    /// A test build never selects a real trash, whatever the system.
    #[test]
    fn the_system_trash_of_a_test_build_refuses() {
        let dir = TempDir::new("system-trash");
        let note = dir.write("note.md", "kept");
        let err = system_trash().trash(&note).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::TrashUnavailable));
        assert!(note.exists());
    }

    #[test]
    fn the_fake_moves_the_item_aside_or_refuses() {
        let dir = TempDir::new("fake-trash");
        let note = dir.write("vault/a.md", "one");
        let fake = FakeTrash::new(&dir.path().join("bin"));
        fake.trash(&note).unwrap();
        // A second item of the same name does not replace the first.
        dir.write("vault/a.md", "two");
        fake.trash(&note).unwrap();
        assert_eq!(all_files(dir.path()), ["bin/0/a.md", "bin/1/a.md"]);
        assert_eq!(std::fs::read(dir.path().join("bin/0/a.md")).unwrap(), b"one");

        let kept = dir.write("vault/b.md", "kept");
        fake.refuse(true);
        assert_eq!(fake.trash(&kept).unwrap_err().code, Some(ErrorCode::TrashUnavailable));
        assert!(kept.exists());
        fake.refuse(false);
        assert_eq!(fake.trash(&dir.path().join("vault/gone.md")).unwrap_err().kind, ErrorKind::NotFound);
        assert_eq!(fake.asked().len(), 4);
    }
}
