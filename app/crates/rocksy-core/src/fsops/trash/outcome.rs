//! What the Windows adapter decides, without the shell: the paths it accepts,
//! the veto, and the outcome from what the shell reported and what the disk
//! shows. Compiled on every platform so that it is tested on Linux.

use super::unavailable;
use crate::error::{ApiError, Result};
use crate::fsops::MAX_PATH_UNITS;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `TSF_DELETE_RECYCLE_IF_POSSIBLE`: the flag of `PreDeleteItem` without which
/// the deletion is refused. The adapter checks the value against the system
/// bindings at compile time.
pub const DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;

/// One `PostDeleteItem` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostDelete {
    /// `hrDelete` is a success.
    pub succeeded: bool,
    /// `psiNewlyCreated` is not null: the item now in the Recycle Bin.
    pub in_bin: bool,
}

impl PostDelete {
    fn destroyed(self) -> bool {
        self.succeeded && !self.in_bin
    }
}

/// What one shell operation reported. The default value proves nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShellReport {
    /// `PerformOperations` succeeded.
    pub performed: bool,
    /// `GetAnyOperationsAborted`; `None` when it could not be asked.
    pub aborted: Option<bool>,
    /// `PreDeleteItem` was called for the item of the operation.
    pub pre_for_item: bool,
    /// A `PreDeleteItem` was refused.
    pub vetoed: bool,
    /// Every `PostDeleteItem`.
    pub posts: Vec<PostDelete>,
}

impl ShellReport {
    /// Records a `PreDeleteItem` and says whether the deletion may go on: only
    /// when the shell announces a recycle, and nothing has been seen to be
    /// destroyed. `for_item`: the call is about the item of the operation (not
    /// something below it).
    #[must_use]
    pub fn pre_delete(&mut self, flags: u32, for_item: bool) -> bool {
        self.pre_for_item |= for_item;
        let allow = flags & DELETE_RECYCLE_IF_POSSIBLE != 0 && !self.posts.iter().any(|p| p.destroyed());
        self.vetoed |= !allow;
        allow
    }

    /// Records a `PostDeleteItem` and says whether what is pending may go on:
    /// not after something was deleted without reaching the Recycle Bin.
    #[must_use]
    pub fn post_delete(&mut self, succeeded: bool, in_bin: bool) -> bool {
        let post = PostDelete { succeeded, in_bin };
        self.posts.push(post);
        !post.destroyed()
    }

    /// The complete proof that the item went to the Recycle Bin (disk aside).
    fn proves_recycling(&self) -> bool {
        self.performed
            && self.aborted == Some(false)
            && self.pre_for_item
            && !self.vetoed
            && !self.posts.is_empty()
            && self.posts.iter().all(|p| p.succeeded && p.in_bin)
    }
}

/// What the disk shows of an item after the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    /// Nothing at its path.
    Gone,
    /// There, with everything it held.
    InPlace,
    /// A folder that is there and lost part of what it held.
    PartlyGone,
    /// The disk could not answer.
    Unknown,
}

/// The conclusion about one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// In the Recycle Bin: the only success.
    Recycled,
    /// Still at its path.
    LeftInPlace,
    /// Part of a folder is in the Recycle Bin, the rest in place.
    PartlyRecycled,
    /// Something left its place without proof that it is in the Recycle Bin.
    Unproven,
}

/// Success only with the complete proof and an item gone from its path; an item
/// still there is "left in place"; anything that is missing without proof is
/// never a success.
pub fn outcome(report: &ShellReport, state: ItemState) -> Verdict {
    match state {
        ItemState::InPlace => Verdict::LeftInPlace,
        ItemState::Gone if report.proves_recycling() => Verdict::Recycled,
        ItemState::PartlyGone if report.pre_for_item && !report.posts.iter().any(|p| p.destroyed()) => {
            Verdict::PartlyRecycled
        }
        ItemState::Gone | ItemState::PartlyGone | ItemState::Unknown => Verdict::Unproven,
    }
}

/// The error of something that left its place without proof.
pub(crate) fn unproven(path: &Path) -> ApiError {
    ApiError::io(format!(
        "may have been deleted permanently: look for it in the Recycle Bin: {}",
        path.display()
    ))
}

impl Verdict {
    /// The answer of [`super::Trash::trash`] for `path`.
    pub fn into_result(self, path: &Path) -> Result<()> {
        match self {
            Verdict::Recycled => Ok(()),
            Verdict::LeftInPlace => Err(unavailable("the item could not be recycled", path)),
            Verdict::PartlyRecycled => Err(ApiError::io(format!(
                "part of the folder went to the Recycle Bin and the rest is in place: {}",
                path.display()
            ))),
            Verdict::Unproven => Err(unproven(path)),
        }
    }
}

/// What an item held before the operation, to tell afterwards what is gone.
#[derive(Debug, Clone)]
pub struct Manifest {
    root: PathBuf,
    /// Everything below a folder, dot entries included, and whether it is a
    /// folder. Links are listed, never followed.
    below: Vec<(PathBuf, bool)>,
    is_dir: bool,
}

impl Manifest {
    /// Reads the names under `path` (no file content).
    ///
    /// Errors: `not_found`, `io` (a folder that cannot be read).
    pub fn of(path: &Path) -> Result<Self> {
        let cannot = |at: &Path, e: &io::Error| ApiError::from_io(e, format!("cannot check {}", at.display()));
        let is_dir = fs::symlink_metadata(path).map_err(|e| cannot(path, &e))?.is_dir();
        let mut below = Vec::new();
        let mut pending = if is_dir { vec![path.to_path_buf()] } else { Vec::new() };
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).map_err(|e| cannot(&dir, &e))? {
                let entry = entry.map_err(|e| cannot(&dir, &e))?;
                let kind = entry.file_type().map_err(|e| cannot(&dir, &e))?;
                if kind.is_dir() {
                    pending.push(entry.path());
                }
                below.push((entry.path(), kind.is_dir()));
            }
        }
        Ok(Self { root: path.to_path_buf(), below, is_dir })
    }

    pub fn is_dir(&self) -> bool {
        self.is_dir
    }

    /// The files of the item (itself, for a file); links count as files.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        let own = (!self.is_dir).then_some(self.root.as_path());
        own.into_iter().chain(self.below.iter().filter(|(_, dir)| !dir).map(|(p, _)| p.as_path()))
    }

    /// What the disk shows now.
    pub fn state(&self) -> ItemState {
        // `None`: the disk could not answer.
        let there = |path: &Path| match fs::symlink_metadata(path) {
            Ok(_) => Some(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
            Err(_) => None,
        };
        match there(&self.root) {
            Some(false) => return ItemState::Gone,
            None => return ItemState::Unknown,
            Some(true) => {}
        }
        let mut state = ItemState::InPlace;
        for (path, _) in &self.below {
            match there(path) {
                Some(true) => {}
                Some(false) => state = ItemState::PartlyGone,
                None => return ItemState::Unknown,
            }
        }
        state
    }
}

/// Refuses what is too long for the shell: the item or anything it holds past
/// [`MAX_PATH_UNITS`], where a recycle is not expected to work.
///
/// Errors: `io` (`trash_unavailable`).
pub fn check_shell_limits(manifest: &Manifest) -> Result<()> {
    let paths = std::iter::once(&manifest.root).chain(manifest.below.iter().map(|(p, _)| p));
    for path in paths {
        if path.as_os_str().to_string_lossy().encode_utf16().count() > MAX_PATH_UNITS {
            return Err(unavailable("a path is too long for the Recycle Bin", &manifest.root));
        }
    }
    Ok(())
}

/// The plain `X:\...` form `SHCreateItemFromParsingName` is given: no verbatim
/// or device prefix, no network share, no drive root, no component that could
/// designate something else than it says.
///
/// Errors: `io` (`trash_unavailable`).
pub fn shell_path(path: &str) -> Result<String> {
    let plain = path.replace('/', "\\");
    let refuse = || unavailable("not a local path the Recycle Bin accepts", Path::new(path));
    let bytes = plain.as_bytes();
    if bytes.len() < 4 || !bytes[0].is_ascii_alphabetic() || &bytes[1..3] != b":\\" {
        return Err(refuse());
    }
    let bad = |name: &str| {
        name.is_empty()
            || name.ends_with(['.', ' '])
            || name.contains(|c: char| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    };
    if plain[3..].split('\\').any(bad) || plain.encode_utf16().count() > MAX_PATH_UNITS {
        return Err(refuse());
    }
    Ok(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{ErrorCode, ErrorKind};
    use crate::testutil::TempDir;

    const OK: PostDelete = PostDelete { succeeded: true, in_bin: true };
    const DESTROYED: PostDelete = PostDelete { succeeded: true, in_bin: false };
    const FAILED: PostDelete = PostDelete { succeeded: false, in_bin: false };
    const FAILED_WITH_ITEM: PostDelete = PostDelete { succeeded: false, in_bin: true };
    const STATES: [ItemState; 4] = [ItemState::Gone, ItemState::InPlace, ItemState::PartlyGone, ItemState::Unknown];

    fn proven() -> ShellReport {
        ShellReport { performed: true, aborted: Some(false), pre_for_item: true, vetoed: false, posts: vec![OK] }
    }

    #[test]
    fn success_needs_the_complete_proof_and_an_item_gone() {
        assert_eq!(outcome(&proven(), ItemState::Gone), Verdict::Recycled);
        assert_eq!(outcome(&proven(), ItemState::InPlace), Verdict::LeftInPlace);
        assert_eq!(outcome(&proven(), ItemState::PartlyGone), Verdict::PartlyRecycled);
        assert_eq!(outcome(&proven(), ItemState::Unknown), Verdict::Unproven);
        assert_eq!(outcome(&ShellReport::default(), ItemState::Gone), Verdict::Unproven);
    }

    /// Every combination of the report: `Recycled` only for the one complete
    /// proof of a gone item, `LeftInPlace` exactly for an item in place.
    #[test]
    fn no_other_report_is_ever_a_success() {
        let posts: [&[PostDelete]; 8] = [
            &[],
            &[OK],
            &[OK, OK],
            &[DESTROYED],
            &[OK, DESTROYED],
            &[FAILED],
            &[OK, FAILED],
            &[FAILED_WITH_ITEM],
        ];
        let mut successes = 0;
        for performed in [false, true] {
            for aborted in [None, Some(false), Some(true)] {
                for pre_for_item in [false, true] {
                    for vetoed in [false, true] {
                        for posts in posts {
                            let report =
                                ShellReport { performed, aborted, pre_for_item, vetoed, posts: posts.to_vec() };
                            let complete = performed
                                && aborted == Some(false)
                                && pre_for_item
                                && !vetoed
                                && (posts == [OK] || posts == [OK, OK]);
                            for state in STATES {
                                let verdict = outcome(&report, state);
                                let success = complete && state == ItemState::Gone;
                                assert_eq!(verdict == Verdict::Recycled, success, "{report:?} {state:?}");
                                assert_eq!(
                                    verdict == Verdict::LeftInPlace,
                                    state == ItemState::InPlace,
                                    "{report:?} {state:?}"
                                );
                                if state == ItemState::PartlyGone {
                                    let honest = pre_for_item && !posts.contains(&DESTROYED);
                                    assert_eq!(verdict == Verdict::PartlyRecycled, honest, "{report:?}");
                                }
                                successes += usize::from(success);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(successes, 2);
    }

    #[test]
    fn each_verdict_has_its_error() {
        let path = Path::new("/v/a.md");
        assert!(Verdict::Recycled.into_result(path).is_ok());
        let kept = Verdict::LeftInPlace.into_result(path).unwrap_err();
        assert_eq!((kept.kind, kept.code), (ErrorKind::Io, Some(ErrorCode::TrashUnavailable)));
        let partly = Verdict::PartlyRecycled.into_result(path).unwrap_err();
        let unproven = Verdict::Unproven.into_result(path).unwrap_err();
        for e in [&partly, &unproven] {
            assert_eq!((e.kind, e.code), (ErrorKind::Io, None));
        }
        assert!(partly.message.contains("rest is in place"), "{}", partly.message);
        assert!(unproven.message.contains("may have been deleted permanently"), "{}", unproven.message);
    }

    #[test]
    fn only_a_deletion_announced_as_a_recycle_is_allowed() {
        assert_eq!(DELETE_RECYCLE_IF_POSSIBLE, 0x80);
        for flags in [0, 0x1, 0x40, 0x100, !0x80u32] {
            let mut report = ShellReport::default();
            assert!(!report.pre_delete(flags, true), "{flags:#x}");
            assert!(report.vetoed && report.pre_for_item);
        }
        for flags in [0x80, 0x81, u32::MAX] {
            let mut report = ShellReport::default();
            assert!(report.pre_delete(flags, true), "{flags:#x}");
            assert!(!report.vetoed);
        }
    }

    #[test]
    fn a_veto_stays_and_a_destruction_stops_what_follows() {
        let mut report = ShellReport::default();
        assert!(!report.pre_delete(0, false));
        assert!(report.pre_delete(0x80, true));
        assert!(report.vetoed, "a later call does not erase a veto");

        let mut report = ShellReport::default();
        assert!(report.pre_delete(0x80, false));
        assert!(!report.pre_for_item, "a call below the item is not a call for it");
        assert!(report.post_delete(true, true));
        assert!(report.post_delete(false, false), "a failure destroyed nothing");
        assert!(!report.post_delete(true, false));
        assert!(!report.pre_delete(0x80, true));
    }

    #[test]
    fn the_manifest_tells_what_is_gone() {
        let dir = TempDir::new("manifest");
        dir.write("f/a.md", "a");
        dir.write("f/sub/.hidden", "h");
        let folder = Manifest::of(&dir.path().join("f")).unwrap();
        assert!(folder.is_dir());
        let mut files: Vec<_> = folder.files().map(|p| p.strip_prefix(dir.path()).unwrap().to_path_buf()).collect();
        files.sort();
        assert_eq!(files, [PathBuf::from("f/a.md"), PathBuf::from("f/sub/.hidden")]);
        assert_eq!(folder.state(), ItemState::InPlace);
        dir.write("f/new.md", "added since");
        assert_eq!(folder.state(), ItemState::InPlace);
        fs::rename(dir.path().join("f/sub/.hidden"), dir.path().join("elsewhere")).unwrap();
        assert_eq!(folder.state(), ItemState::PartlyGone);
        fs::rename(dir.path().join("f"), dir.path().join("away")).unwrap();
        assert_eq!(folder.state(), ItemState::Gone);

        let note = dir.write("n.md", "n");
        let file = Manifest::of(&note).unwrap();
        assert!(!file.is_dir());
        assert_eq!(file.files().collect::<Vec<_>>(), [note.as_path()]);
        assert_eq!(file.state(), ItemState::InPlace);
        assert_eq!(Manifest::of(&dir.path().join("none")).unwrap_err().kind, ErrorKind::NotFound);
    }

    /// A parent that became a file: the disk cannot say "not found".
    #[cfg(unix)]
    #[test]
    fn a_disk_that_cannot_answer_is_unknown() {
        let dir = TempDir::new("unknown");
        let note = dir.write("d/n.md", "n");
        let manifest = Manifest::of(&note).unwrap();
        fs::rename(dir.path().join("d"), dir.path().join("away")).unwrap();
        dir.write("d", "now a file");
        assert_eq!(manifest.state(), ItemState::Unknown);
    }

    #[test]
    fn shell_limits_cover_what_a_folder_holds() {
        let dir = TempDir::new("limits");
        let base = dir.path().join("f");
        let room = MAX_PATH_UNITS - base.to_str().unwrap().encode_utf16().count() - 1;
        let long = "x".repeat(room.min(200));
        let rest = "y".repeat(200);
        dir.write(&format!("f/{long}"), "");
        check_shell_limits(&Manifest::of(&base).unwrap()).unwrap();
        dir.write(&format!("f/{long}d/{rest}"), "");
        let err = check_shell_limits(&Manifest::of(&base).unwrap()).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::TrashUnavailable));
    }

    #[test]
    fn the_shell_gets_a_plain_local_path_only() {
        assert_eq!(shell_path(r"C:\Vault\a b\n.md").unwrap(), r"C:\Vault\a b\n.md");
        assert_eq!(shell_path("g:/Mon Drive/MonVault/01__WORK").unwrap(), r"g:\Mon Drive\MonVault\01__WORK");
        let long = format!(r"C:\{}", "a".repeat(257));
        for path in [
            r"C:\",
            r"C:",
            r"C:a.md",
            r"\\?\C:\Vault\a.md",
            r"\\.\C:\Vault\a.md",
            r"\\server\share\a.md",
            r"\Vault\a.md",
            r"Vault\a.md",
            r"C:\Vault\",
            r"C:\Vault\\a.md",
            r"C:\Vault\.\a.md",
            r"C:\Vault\..\a.md",
            r"C:\Vault\a.",
            r"C:\Vault\a ",
            r"C:\Vault\*.md",
            r"C:\Vault\a?.md",
            r"C:\Vault\a.md:stream",
            "C:\\Vault\\a\0b",
            long.as_str(),
        ] {
            let err = shell_path(path).expect_err(path);
            assert_eq!(err.code, Some(ErrorCode::TrashUnavailable), "{path}");
        }
    }
}
