//! No-clobber primitives: exclusive create, no-replace rename, case-only
//! rename, copy to a new file.
//!
//! The paths given here must come from [`super::VaultGuard`]: these functions
//! protect what exists at a destination, they do not decide which paths an
//! operation may touch.

use crate::atomic::{is_transient_rename_error, retry_rename, tmp_path, RenameOps, RetryPolicy, TmpGuard};
use crate::error::{ApiError, ErrorCode, Result};
use crate::own_writes::FileStamp;
use crate::paths::mtime_ms;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

fn exists_error(path: &Path) -> ApiError {
    ApiError::conflict(format!("an entry already exists: {}", path.display())).with_code(ErrorCode::Exists)
}

fn require_absolute(path: &Path) -> Result<()> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(ApiError::invalid(format!("path must be absolute: {}", path.display())))
    }
}

/// A path something may be created at: absolute and, on Windows, not the name
/// of a data stream (`note.md:other` would change an existing file).
fn require_destination(path: &Path) -> Result<()> {
    require_absolute(path)?;
    if cfg!(windows) && path.file_name().is_some_and(|n| n.to_string_lossy().contains(':')) {
        return Err(ApiError::invalid(format!("not a file name: {}", path.display())));
    }
    Ok(())
}

/// Is there anything at `path`, a dangling link included?
fn occupied(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// A failed creation: `exists` when something is there, whatever the system
/// answered (Windows may say "access denied" for a folder).
fn creation_error(e: &io::Error, path: &Path) -> ApiError {
    if e.kind() == io::ErrorKind::AlreadyExists || occupied(path) {
        exists_error(path)
    } else {
        ApiError::from_io(e, format!("cannot create {}", path.display()))
    }
}

fn stamp(file: &File, path: &Path) -> Result<FileStamp> {
    let meta = file
        .metadata()
        .map_err(|e| ApiError::from_io(&e, format!("cannot inspect {}", path.display())))?;
    Ok(FileStamp { size: meta.len(), mtime_ms: mtime_ms(&meta) })
}

/// Creates an empty file. Never truncates or replaces anything.
///
/// Errors: `conflict` (`exists`), `not_found` (missing parent: it is not
/// created), `invalid` (relative path), `io`.
pub fn create_file_new(path: &Path) -> Result<FileStamp> {
    require_destination(path)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| creation_error(&e, path))?;
    stamp(&file, path)
}

/// Creates one folder, never its parents, and never merges into an existing
/// one.
///
/// Errors: as [`create_file_new`].
pub fn create_dir_new(path: &Path) -> Result<()> {
    require_destination(path)?;
    fs::create_dir(path).map_err(|e| creation_error(&e, path))
}

/// NUL-terminated UTF-16; a NUL inside would silently truncate the path.
#[cfg(windows)]
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path contains a NUL character"));
    }
    units.push(0);
    Ok(units)
}

/// `MoveFileExW` with no flag: no replacement, no copy to another volume.
#[cfg(windows)]
fn system_rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both buffers are NUL-terminated and live until the call returns.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `renameat2(RENAME_NOREPLACE)`. A file system that does not support the flag
/// answers `EINVAL`: the rename then fails.
#[cfg(target_os = "linux")]
fn system_rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a NUL character"))
    };
    let (from, to) = (c(from)?, c(to)?);
    // SAFETY: both strings are NUL-terminated and live until the call returns;
    // the arguments are those of renameat2(2).
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn system_rename_no_replace(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "no rename without replacement on this platform"))
}

/// Does this failure mean "the destination is taken"?
fn is_taken(e: &io::Error) -> bool {
    // ERROR_ALREADY_EXISTS (183) and ERROR_FILE_EXISTS (80) map to this kind
    // in the standard library; the raw codes are listed to not depend on it.
    e.kind() == io::ErrorKind::AlreadyExists || (cfg!(windows) && matches!(e.raw_os_error(), Some(80 | 183)))
}

/// Renames or moves `from` to `to` on the same volume, only if nothing is at
/// `to`. Never replaces, never copies; on failure the call has changed nothing
/// that it reports. `before_attempt` runs before every attempt, the first
/// included, and its error aborts the operation. Transient Windows errors
/// (sharing and lock violations, access denied) are retried for about two
/// seconds.
///
/// Errors: `conflict` (`exists`), `invalid` (`invalid_target`: `from` and `to`
/// are the same string; a relative path), `not_found`, `io` (other volume,
/// file system without the no-replace rename, locked file).
pub fn rename_no_replace(from: &Path, to: &Path, before_attempt: &mut dyn FnMut() -> Result<()>) -> Result<()> {
    let mut ops = RenameOps {
        rename: &mut system_rename_no_replace,
        is_transient: &is_transient_rename_error,
        sleep: &mut |pause| std::thread::sleep(pause),
    };
    rename_no_replace_with(from, to, before_attempt, &mut ops)
}

/// [`rename_no_replace`] with the operations tests replace. `ops.rename` must
/// never replace its destination.
fn rename_no_replace_with(
    from: &Path,
    to: &Path,
    before_attempt: &mut dyn FnMut() -> Result<()>,
    ops: &mut RenameOps<'_>,
) -> Result<()> {
    require_absolute(from)?;
    require_destination(to)?;
    // Compared as strings: `Path` equality would ignore a trailing separator.
    // `MoveFileExW` reports success when both are the same.
    if from.as_os_str() == to.as_os_str() {
        return Err(ApiError::invalid(format!("nothing to rename: {}", from.display()))
            .with_code(ErrorCode::InvalidTarget));
    }
    retry_rename(from, to, RetryPolicy::USER_FILE, before_attempt, ops, &|e| {
        if is_taken(e) {
            exists_error(to)
        } else {
            ApiError::from_io(e, format!("cannot rename {} to {}", from.display(), to.display()))
        }
    })
}

/// The names of the entries of a folder, as the file system spells them.
fn list_names(dir: &Path) -> io::Result<Vec<OsString>> {
    fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name())).collect()
}

fn lower(name: &OsStr) -> String {
    name.to_string_lossy().to_lowercase()
}

/// Changes the case of a name in one rename, then reads the folder to see what
/// the volume did. There is no second attempt and no intermediate name.
/// `before_attempt` runs before every attempt of the rename's retry loop, as
/// for [`rename_no_replace`]: the caller reruns the guards there.
///
/// Errors: `invalid` (`invalid_target`: not the same folder, or names that do
/// not differ by case only), `not_found`, `io` (the rename failed, or the
/// volume did not apply the new case; the message gives the name the item has),
/// and whatever `before_attempt` returns.
pub fn rename_case_only(from: &Path, to: &Path, before_attempt: &mut dyn FnMut() -> Result<()>) -> Result<()> {
    rename_case_only_with(
        from,
        to,
        &mut |from, to| rename_no_replace(from, to, &mut *before_attempt),
        &mut list_names,
    )
}

fn rename_case_only_with(
    from: &Path,
    to: &Path,
    rename: &mut dyn FnMut(&Path, &Path) -> Result<()>,
    list: &mut dyn FnMut(&Path) -> io::Result<Vec<OsString>>,
) -> Result<()> {
    let refused = || {
        ApiError::invalid(format!("not a case-only rename: {} to {}", from.display(), to.display()))
            .with_code(ErrorCode::InvalidTarget)
    };
    let (Some(parent), Some(old), Some(new)) = (from.parent(), from.file_name(), to.file_name()) else {
        return Err(refused());
    };
    let same_parent = to.parent().is_some_and(|p| p.as_os_str() == parent.as_os_str());
    let (Some(old_str), Some(new_str)) = (old.to_str(), new.to_str()) else {
        return Err(refused());
    };
    if !same_parent || old_str == new_str || old_str.to_lowercase() != new_str.to_lowercase() {
        return Err(refused());
    }

    match rename(from, to) {
        Ok(()) => {}
        // A volume that sees both spellings as one entry may answer "exists".
        Err(e) if e.code == Some(ErrorCode::Exists) => {}
        Err(e) => return Err(e),
    }

    let names = list(parent).map_err(|e| {
        ApiError::io(format!(
            "cannot check the result of the case-only rename of {}: {e}",
            from.display()
        ))
    })?;
    let wanted = new_str.to_lowercase();
    let found: Vec<&OsString> = names.iter().filter(|n| lower(n) == wanted).collect();
    if found.len() == 1 && found[0].as_os_str() == new {
        return Ok(());
    }
    let now: Vec<String> = found.iter().map(|n| n.to_string_lossy().into_owned()).collect();
    let now = if now.is_empty() { "not found in its folder".to_string() } else { now.join(", ") };
    Err(ApiError::io(format!(
        "this volume does not support a case-only rename (wanted {new_str}; name now: {now})"
    )))
}

/// Longest a temporary name is without any of the destination name:
/// `.` + `.<pid>-<n>.rocksy-tmp`.
const TMP_OVERHEAD: usize = 1 + 1 + 10 + 1 + 8 + 11;

/// Can [`copy_file_new`] create `to`? On Windows its final rename refuses a
/// temporary path over 259 units, which a deep folder leads to even when `to`
/// itself fits. Elsewhere there is no such limit.
pub(super) fn temporary_name_fits(to: &Path) -> bool {
    !cfg!(windows) || units_with_separator(to) + TMP_OVERHEAD <= super::MAX_PATH_UNITS
}

/// UTF-16 units of the folder of `to`, separator included.
fn units_with_separator(to: &Path) -> usize {
    to.parent().map_or(0, |p| p.to_string_lossy().encode_utf16().count() + 1)
}

/// Bytes of the destination name a temporary name next to `to` may keep, so
/// that the temporary path stays within what the raw rename accepts on
/// Windows when the folder leaves room for it.
fn tmp_name_room(to: &Path) -> usize {
    super::MAX_PATH_UNITS.saturating_sub(units_with_separator(to) + TMP_OVERHEAD)
}

/// Copies a regular file to a path where nothing exists: the bytes go to a
/// hidden temporary file of the destination folder, which is synced and then
/// renamed without replacement. The source is only read. Timestamps are not
/// copied. On failure the temporary file is removed. `before_rename` runs
/// before every attempt of the final rename, as for [`rename_no_replace`]: the
/// caller reruns the guards there (the copy itself may have taken long).
///
/// Errors: `conflict` (`exists`), `not_found`, `invalid` (`protected`: the
/// source is a link or not a regular file), `io`, and whatever
/// `before_rename` returns.
pub fn copy_file_new(from: &Path, to: &Path, before_rename: &mut dyn FnMut() -> Result<()>) -> Result<FileStamp> {
    copy_file_new_with(from, to, &mut |from, to| io::copy(from, to), before_rename)
}

fn copy_file_new_with(
    from: &Path,
    to: &Path,
    copy: &mut dyn FnMut(&mut File, &mut File) -> io::Result<u64>,
    before_rename: &mut dyn FnMut() -> Result<()>,
) -> Result<FileStamp> {
    require_absolute(from)?;
    require_destination(to)?;
    let read_error = |e: &io::Error| ApiError::from_io(e, format!("cannot read {}", from.display()));
    let not_a_file = || {
        ApiError::invalid(format!("not a regular file: {}", from.display())).with_code(ErrorCode::Protected)
    };
    // Before opening: a link is not followed, and opening a pipe would block.
    if !fs::symlink_metadata(from).map_err(|e| read_error(&e))?.is_file() {
        return Err(not_a_file());
    }
    let mut source = File::open(from).map_err(|e| read_error(&e))?;
    if !source.metadata().map_err(|e| read_error(&e))?.is_file() {
        return Err(not_a_file());
    }
    // Not the guarantee (the rename is), only a copy not made for nothing.
    if occupied(to) {
        return Err(exists_error(to));
    }

    let tmp = tmp_path(to, tmp_name_room(to))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| ApiError::from_io(&e, format!("cannot create temporary file for {}", to.display())))?;
    // Armed only now: the file removed on failure is the one created here.
    let mut guard = TmpGuard { path: tmp.clone(), armed: true };
    let written = copy(&mut source, &mut file).and_then(|_| file.sync_all());
    written.map_err(|e| {
        ApiError::from_io(&e, format!("cannot copy {} to {}", from.display(), to.display()))
    })?;
    let result = stamp(&file, to)?;
    drop(file);
    rename_no_replace(&tmp, to, before_rename)?;
    guard.armed = false;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::testutil::{all_files, TempDir};
    use std::cell::Cell;
    use std::time::Duration;

    fn locked() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }

    /// A no-replace rename that fails `failures` times with a transient error.
    fn with_failures(
        from: &Path,
        to: &Path,
        failures: usize,
        before: &mut dyn FnMut() -> Result<()>,
    ) -> (Result<()>, usize, Vec<Duration>) {
        let mut attempts = 0;
        let mut pauses = Vec::new();
        let mut rename = |from: &Path, to: &Path| {
            attempts += 1;
            if attempts <= failures {
                Err(locked())
            } else {
                system_rename_no_replace(from, to)
            }
        };
        let mut sleep = |pause: Duration| pauses.push(pause);
        let mut ops = RenameOps {
            rename: &mut rename,
            is_transient: &|e: &io::Error| e.kind() == io::ErrorKind::PermissionDenied,
            sleep: &mut sleep,
        };
        let result = rename_no_replace_with(from, to, before, &mut ops);
        (result, attempts, pauses)
    }

    #[test]
    fn transient_errors_are_retried_with_a_check_before_every_attempt() {
        let dir = TempDir::new("fsops-retry");
        let from = dir.write("a.md", "a");
        let to = dir.path().join("b.md");
        let checks = Cell::new(0);
        let (result, attempts, pauses) = with_failures(&from, &to, 3, &mut || {
            checks.set(checks.get() + 1);
            Ok(())
        });
        result.unwrap();
        assert_eq!((attempts, checks.get()), (4, 4));
        assert_eq!(pauses, [25, 50, 100].map(Duration::from_millis));
        assert_eq!(all_files(dir.path()), vec!["b.md"]);
    }

    #[test]
    fn retries_stop_after_the_user_file_budget() {
        let dir = TempDir::new("fsops-budget");
        let from = dir.write("a.md", "a");
        let to = dir.path().join("b.md");
        let (result, _, pauses) = with_failures(&from, &to, usize::MAX, &mut || Ok(()));
        assert_eq!(result.unwrap_err().kind, ErrorKind::Io);
        assert_eq!(pauses.iter().sum::<Duration>(), Duration::from_millis(2000));
        assert_eq!(all_files(dir.path()), vec!["a.md"]);
    }

    #[test]
    fn a_destination_created_during_a_pause_is_not_replaced() {
        let dir = TempDir::new("fsops-pause");
        let from = dir.write("a.md", "mine");
        let to = dir.path().join("b.md");
        let checks = Cell::new(0);
        // Another process creates the destination while the first attempt waits.
        let (result, attempts, _) = with_failures(&from, &to, 1, &mut || {
            checks.set(checks.get() + 1);
            if checks.get() == 2 {
                fs::write(&to, "theirs").unwrap();
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().code, Some(ErrorCode::Exists));
        assert_eq!(attempts, 2, "a taken destination is permanent");
        assert_eq!(fs::read_to_string(&from).unwrap(), "mine");
        assert_eq!(fs::read_to_string(&to).unwrap(), "theirs");
    }

    #[test]
    fn a_refusing_check_aborts_before_the_next_attempt() {
        let dir = TempDir::new("fsops-abort");
        let from = dir.write("a.md", "a");
        let to = dir.path().join("b.md");
        for allowed in [0usize, 2] {
            let checks = Cell::new(0);
            let (result, attempts, _) = with_failures(&from, &to, usize::MAX, &mut || {
                checks.set(checks.get() + 1);
                if checks.get() > allowed {
                    Err(ApiError::invalid("stop").with_code(ErrorCode::Protected))
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.unwrap_err().code, Some(ErrorCode::Protected));
            assert_eq!(attempts, allowed);
            assert_eq!(all_files(dir.path()), vec!["a.md"]);
        }
    }

    #[test]
    fn a_permanent_error_is_not_retried() {
        let dir = TempDir::new("fsops-permanent");
        let from = dir.write("a.md", "a");
        let to = dir.path().join("b.md");
        // Cross-device, as the file systems report it.
        let mut rename = |_: &Path, _: &Path| Err(io::Error::other("other volume"));
        let mut sleep = |_: Duration| panic!("no pause expected");
        let mut ops = RenameOps { rename: &mut rename, is_transient: &|_| false, sleep: &mut sleep };
        let err = rename_no_replace_with(&from, &to, &mut || Ok(()), &mut ops).unwrap_err();
        assert_eq!((err.kind, err.code), (ErrorKind::Io, None));
        assert_eq!(all_files(dir.path()), vec!["a.md"], "no copy, no delete");
    }

    #[test]
    fn identical_or_relative_paths_never_reach_the_system() {
        let dir = TempDir::new("fsops-same");
        let from = dir.write("a.md", "a");
        let mut rename = |_: &Path, _: &Path| -> io::Result<()> { panic!("must not be called") };
        let mut sleep = |_: Duration| ();
        let mut ops = RenameOps { rename: &mut rename, is_transient: &|_| false, sleep: &mut sleep };
        let err = rename_no_replace_with(&from, &from, &mut || Ok(()), &mut ops).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::InvalidTarget));
        for (a, b) in [(Path::new("a.md"), from.as_path()), (from.as_path(), Path::new("b.md"))] {
            let err = rename_no_replace_with(a, b, &mut || Ok(()), &mut ops).unwrap_err();
            assert_eq!(err.kind, ErrorKind::Invalid);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_retried_then_left_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = TempDir::new("fsops-locked");
        let from = dir.write("a.md", "a");
        let to = dir.path().join("b.md");
        // No sharing at all: the rename gets a sharing violation.
        let handle = OpenOptions::new().read(true).share_mode(0).open(&from).unwrap();
        let mut attempts = 0;
        let err = rename_no_replace(&from, &to, &mut || {
            attempts += 1;
            Ok(())
        })
        .unwrap_err();
        drop(handle);
        assert_eq!(err.kind, ErrorKind::Io);
        assert!(attempts > 1, "retried");
        assert_eq!(all_files(dir.path()), vec!["a.md"]);
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> =
            list_names(dir).unwrap().iter().map(|n| n.to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn case_only_rename_ends_with_one_entry_under_the_new_case() {
        let dir = TempDir::new("fsops-case");
        dir.write("note.md", "text");
        dir.write("folder/inner.md", "inner");
        let calls = Cell::new(0);
        for (old, new) in [("note.md", "Note.md"), ("folder", "Folder")] {
            rename_case_only_with(
                &dir.path().join(old),
                &dir.path().join(new),
                &mut |from, to| {
                    calls.set(calls.get() + 1);
                    assert_eq!(to.file_name().unwrap(), new, "no intermediate name");
                    rename_no_replace(from, to, &mut || Ok(()))
                },
                &mut list_names,
            )
            .unwrap();
        }
        assert_eq!(calls.get(), 2, "one rename each");
        assert_eq!(names(dir.path()), vec!["Folder", "Note.md"]);
        assert_eq!(fs::read_to_string(dir.path().join("Note.md")).unwrap(), "text");
        assert_eq!(fs::read_to_string(dir.path().join("Folder/inner.md")).unwrap(), "inner");
        // And through the public function, back again.
        rename_case_only(&dir.path().join("Note.md"), &dir.path().join("note.md"), &mut || Ok(())).unwrap();
        assert_eq!(names(dir.path()), vec!["Folder", "note.md"]);
    }

    #[test]
    fn case_only_rename_reports_a_volume_that_does_not_apply_it() {
        let dir = TempDir::new("fsops-case-ignored");
        let from = dir.write("note.md", "text");
        let to = dir.path().join("Note.md");
        type Fake = fn() -> Result<()>;
        let ignored: Fake = || Ok(());
        let refused: Fake = || Err(exists_error(Path::new("Note.md")));
        for fake in [ignored, refused] {
            let mut calls = 0;
            let err = rename_case_only_with(
                &from,
                &to,
                &mut |_, _| {
                    calls += 1;
                    fake()
                },
                &mut list_names,
            )
            .unwrap_err();
            assert_eq!((err.kind, err.code), (ErrorKind::Io, None));
            assert!(err.message.contains("name now: note.md"), "{}", err.message);
            assert_eq!(calls, 1, "no second attempt");
            assert_eq!(names(dir.path()), vec!["note.md"]);
            assert_eq!(fs::read_to_string(&from).unwrap(), "text");
        }
        // The volume spells it some other way.
        let err = rename_case_only_with(&from, &to, &mut |_, _| Ok(()), &mut |_| Ok(vec!["NOTE.MD".into()]))
            .unwrap_err();
        assert!(err.message.contains("name now: NOTE.MD"), "{}", err.message);
        // Two entries that differ by case only is not a success either.
        let err = rename_case_only_with(&from, &to, &mut |_, _| Ok(()), &mut |_| {
            Ok(vec!["Note.md".into(), "note.md".into()])
        })
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Io);
        // The folder cannot be read back: not a success.
        let err = rename_case_only_with(&from, &to, &mut |_, _| Ok(()), &mut |_| Err(locked())).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Io);
        // Another failure of the rename is passed on.
        let err = rename_case_only_with(&from, &to, &mut |_, _| Err(ApiError::not_found("gone")), &mut |_| {
            panic!("no listing")
        })
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotFound);
    }

    #[test]
    fn case_only_rename_refuses_anything_else() {
        let dir = TempDir::new("fsops-case-refused");
        let from = dir.write("a.md", "a");
        dir.write("sub/keep.md", "k");
        for to in ["b.md", "a.md", "sub/A.md", "A.markdown"] {
            let err = rename_case_only_with(
                &from,
                &dir.path().join(to),
                &mut |_, _| panic!("no rename for {to}"),
                &mut list_names,
            )
            .unwrap_err();
            assert_eq!(err.code, Some(ErrorCode::InvalidTarget), "{to}");
        }
        assert_eq!(all_files(dir.path()), vec!["a.md", "sub/keep.md"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn case_only_rename_does_not_replace_a_twin() {
        let dir = TempDir::new("fsops-case-twin");
        let from = dir.write("a.md", "lower");
        let to = dir.write("A.md", "upper");
        assert_eq!(rename_case_only(&from, &to, &mut || Ok(())).unwrap_err().kind, ErrorKind::Io);
        assert_eq!(fs::read_to_string(&from).unwrap(), "lower");
        assert_eq!(fs::read_to_string(&to).unwrap(), "upper");
    }

    #[test]
    fn failed_copy_leaves_no_temporary_file() {
        let dir = TempDir::new("fsops-copy-fail");
        let from = dir.write("a.md", "source bytes");
        let to = dir.path().join("b.md");
        // The copy fails half way, after bytes reached the temporary file.
        let err = copy_file_new_with(
            &from,
            &to,
            &mut |_, file| {
                io::Write::write_all(file, b"sour")?;
                Err(io::Error::other("disk full"))
            },
            &mut || Ok(()),
        )
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Io);
        assert_eq!(all_files(dir.path()), vec!["a.md"]);
        // Aborted before the rename.
        let err = copy_file_new_with(&from, &to, &mut |a, b| io::copy(a, b), &mut || {
            Err(ApiError::conflict("stop"))
        })
        .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Conflict);
        assert_eq!(all_files(dir.path()), vec!["a.md"]);
        assert_eq!(fs::read_to_string(&from).unwrap(), "source bytes");
    }

    #[test]
    fn a_destination_created_during_a_copy_is_not_replaced() {
        let dir = TempDir::new("fsops-copy-race");
        let from = dir.write("a.md", "source");
        let to = dir.path().join("b.md");
        let err = copy_file_new_with(&from, &to, &mut |a, b| io::copy(a, b), &mut || {
            fs::write(&to, "theirs").unwrap();
            Ok(())
        })
        .unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::Exists));
        assert_eq!(all_files(dir.path()), vec!["a.md", "b.md"]);
        assert_eq!(fs::read_to_string(&to).unwrap(), "theirs");
    }

    #[test]
    fn temporary_names_are_hidden_and_shortened_in_deep_folders() {
        let dir = TempDir::new("fsops-tmp-name");
        let name = format!("{}.md", "n".repeat(120));
        let room = tmp_name_room(&dir.path().join(&name));
        let tmp = tmp_path(&dir.path().join(&name), room).unwrap();
        let tmp_name = tmp.file_name().unwrap().to_str().unwrap();
        assert!(tmp_name.starts_with('.') && tmp_name.ends_with(".rocksy-tmp"));
        if room > 0 {
            assert!(tmp.to_str().unwrap().encode_utf16().count() <= super::super::MAX_PATH_UNITS);
        }
        let deep = dir.path().join("d".repeat(240)).join("x.md");
        assert_eq!(tmp_name_room(&deep), 0);
    }
}
