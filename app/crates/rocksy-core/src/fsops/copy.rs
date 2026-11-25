//! Copy and duplicate ("I" in `docs/specs/tree-operations.md`). A duplicate is
//! a copy into the folder of the source under a numbered name.
//!
//! A copy only adds entries: every folder is made by [`create_dir_new`] and
//! every file by [`copy_file_new`], so nothing that exists is replaced, merged
//! into or changed. Everything that can refuse the whole operation (guards,
//! names, path lengths, caps) is checked before the first entry is created.
//! After that a failure stops the copy and what was made stays: nothing is
//! deleted to clean up, except the temporary file of the file being copied.
//!
//! The command of the shell is [`run_copy`], which holds the
//! [`super::OperationLock`] around [`copy_entry`].

use super::commands::{allowed, OpenVault};
use super::names::{name_error, split_extension, validate_carried_name, NameReason};
use super::ops::temporary_name_fits;
use super::{copy_file_new, create_dir_new, Checked, EntryKind, OperationLock, SourceUse, VaultGuard, MAX_PATH_UNITS};
use crate::error::{ApiError, ErrorCode, Result};
use crate::moves::refuse_if_interrupted;
use crate::paths::join_rel;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

/// Most entries one copy may create, the top one included.
pub const MAX_COPY_ENTRIES: usize = 10_000;

/// Most bytes one copy may write: 2 GiB.
pub const MAX_COPY_BYTES: u64 = 2 << 30;

/// `CopyResult` of the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    /// Absolute path of the copy.
    pub path: String,
    /// Files copied.
    pub files: u32,
    /// Folders created, the top one included.
    pub folders: u32,
    /// Dot entries not copied (a skipped folder counts once).
    pub skipped: u32,
    /// `false`: the copy stopped on an error, what was copied stays.
    pub complete: bool,
    /// Why it stopped, when `complete` is `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

#[derive(Debug, Clone, Copy)]
struct Limits {
    entries: usize,
    bytes: u64,
}

const LIMITS: Limits = Limits { entries: MAX_COPY_ENTRIES, bytes: MAX_COPY_BYTES };

/// Copies the visible file or folder `source` into `dest_parent` (the vault
/// root or a visible folder) as `name`, its full name (a file keeps its
/// extension). Files are copied byte for byte, whatever their type; notes are
/// not rewritten. Dot entries inside a folder are left behind. Nothing is ever
/// replaced.
///
/// An error means that nothing was created. Once something was, the result is
/// `Ok` and says in `complete` and `error` whether the copy went to its end.
///
/// Errors: `invalid` (`invalid_name`, `protected`: also a link or a junction
/// anywhere inside the source; `invalid_target`; `too_many`), `conflict`
/// (`exists`, `index_not_ready`), `not_found`, `io`.
pub fn copy_entry(vault: OpenVault<'_>, source: &str, dest_parent: &str, name: &str) -> Result<CopyResult> {
    copy_entry_with(vault, source, dest_parent, name, LIMITS, &mut |_| Ok(()))
}

/// What the command `copy_entry` runs: one file operation at a time, none
/// while a rename or move is interrupted, then [`copy_entry`]. Once something
/// was created (a partial copy included) `refresh` gets the vault root, with
/// the operation lock still held. It takes no other lock, so saves go on
/// during a long copy, and it must not wait for the main thread: the shutdown
/// waits for the operation lock there.
///
/// Errors: those of [`copy_entry`]; `conflict` (`busy`).
pub fn run_copy(
    ops: &OperationLock,
    ops_dir: &Path,
    vault: OpenVault<'_>,
    source: &str,
    dest_parent: &str,
    name: &str,
    refresh: &mut dyn FnMut(&str),
) -> Result<CopyResult> {
    let _operation = ops.begin()?;
    if let Some(root) = vault.root {
        refuse_if_interrupted(ops_dir, root)?;
    }
    let result = copy_entry(vault, source, dest_parent, name)?;
    if let Some(root) = vault.root {
        refresh(root);
    }
    Ok(result)
}

/// [`copy_entry`] with the caps and a hook tests set. `before_change` gets the
/// path about to be created, right before the guards that precede the change
/// (for a file: after its bytes were written to the temporary file).
fn copy_entry_with(
    vault: OpenVault<'_>,
    source: &str,
    dest_parent: &str,
    name: &str,
    limits: Limits,
    before_change: &mut dyn FnMut(&Path) -> Result<()>,
) -> Result<CopyResult> {
    let guard = vault.guard(dest_parent, true)?;
    allowed(vault.policy, source, false)?;
    // A folder is walked: no `.obsidian`, no link or junction at any depth.
    let source = guard.source(source, SourceUse::Copy)?;
    let parent = guard.folder(dest_parent)?;
    // Name rules, extension, not inside the source, longest descendant, free.
    let to = guard.destination(&source, &parent, name)?.path;
    let text = to
        .to_str()
        .ok_or_else(|| ApiError::invalid(format!("path is not valid Unicode: {}", to.display())))?
        .to_string();
    allowed(vault.policy, &text, true)?;

    let content = match source.kind() {
        EntryKind::File => {
            let size = inspect(source.path())?.len();
            if size > limits.bytes {
                return Err(too_many(limits));
            }
            check_temporary_name(&to)?;
            Content::default()
        }
        EntryKind::Folder => scan(source.path(), &text, limits)?,
    };
    let mut copy = Copying {
        guard: &guard,
        source: &source,
        parent: &parent,
        bytes_left: limits.bytes,
        limits,
        before_change,
    };
    let mut result =
        CopyResult { path: text.clone(), files: 0, folders: 0, skipped: content.skipped, complete: true, error: None };

    if source.kind() == EntryKind::File {
        copy.file(source.path(), &to, &mut |guard| {
            guard.recheck(&source)?;
            guard.recheck(&parent)
        })?;
        result.files = 1;
        return Ok(result);
    }

    // The top folder: the whole source is checked again, links included.
    (copy.before_change)(&to)?;
    guard.recheck(&source)?;
    guard.recheck(&parent)?;
    create_dir_new(&to)?;
    result.folders = 1;

    let top = if parent.is_root() { name.to_string() } else { format!("{}/{name}", parent.rel()) };
    for item in &content.items {
        match copy.item(item, &top, &text) {
            Ok(()) if item.kind == EntryKind::File => result.files += 1,
            Ok(()) => result.folders += 1,
            Err(e) => {
                result.complete = false;
                result.error = Some(e);
                break;
            }
        }
    }
    Ok(result)
}

/// An entry inside the source folder, to be copied.
#[derive(Debug)]
struct Item {
    /// Relative to the source folder, `/`-separated.
    rel: String,
    kind: EntryKind,
}

/// What a copy of a folder takes.
#[derive(Debug, Default)]
struct Content {
    /// A folder comes before what it holds.
    items: Vec<Item>,
    skipped: u32,
}

fn too_many(limits: Limits) -> ApiError {
    ApiError::invalid(format!(
        "too much to copy: at most {} entries and {} bytes",
        limits.entries, limits.bytes
    ))
    .with_code(ErrorCode::TooMany)
}

fn inspect(path: &Path) -> Result<Metadata> {
    fs::symlink_metadata(path).map_err(|e| ApiError::from_io(&e, format!("cannot inspect {}", path.display())))
}

/// The temporary file next to a new file must be creatable too, or the copy
/// would stop at it.
fn check_temporary_name(to: &Path) -> Result<()> {
    if temporary_name_fits(to) {
        Ok(())
    } else {
        Err(ApiError::invalid(format!(
            "invalid name (path_too_long): the folder is too deep to copy a file into it: {}",
            to.display()
        ))
        .with_code(ErrorCode::InvalidName))
    }
}

/// Lists everything a copy of `folder` to `to` takes, never following a link
/// or a junction, and checks the caps, the names and the new path lengths.
/// Nothing is created.
fn scan(folder: &Path, to: &str, limits: Limits) -> Result<Content> {
    let mut content = Content::default();
    // The top folder is an entry too.
    if limits.entries == 0 {
        return Err(too_many(limits));
    }
    let mut bytes = 0u64;
    // (folder to read, its path relative to the source)
    let mut pending: Vec<(PathBuf, String)> = vec![(folder.to_path_buf(), String::new())];
    let to_units = to.encode_utf16().count();
    while let Some((dir, prefix)) = pending.pop() {
        let cannot = |e: &io::Error| ApiError::from_io(e, format!("cannot list {}", dir.display()));
        let mut entries = fs::read_dir(&dir)
            .and_then(|entries| entries.collect::<io::Result<Vec<_>>>())
            .map_err(|e| cannot(&e))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let os_name = entry.file_name();
            let lossy = os_name.to_string_lossy();
            let shown = entry.path().display().to_string();
            let protected =
                |what: &str| ApiError::invalid(format!("{what}: {shown}")).with_code(ErrorCode::Protected);
            if lossy.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".obsidian") {
                return Err(protected("the folder holds a vault configuration (.obsidian)"));
            }
            // The type of the entry itself. On Windows a junction counts as a
            // link.
            let kind = entry.file_type().map_err(|e| cannot(&e))?;
            if kind.is_symlink() {
                return Err(protected("the folder holds a link or a junction"));
            }
            if lossy.starts_with('.') {
                content.skipped += 1;
                continue;
            }
            if !kind.is_dir() && !kind.is_file() {
                return Err(protected("neither a file nor a folder"));
            }
            let Some(name) = os_name.to_str() else {
                return Err(ApiError::invalid(format!("name is not valid Unicode: {shown}"))
                    .with_code(ErrorCode::InvalidName));
            };
            validate_carried_name(name).map_err(|reason: NameReason| name_error(name, reason))?;
            let rel = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
            if to_units + 1 + rel.encode_utf16().count() > MAX_PATH_UNITS {
                return Err(ApiError::invalid(format!(
                    "invalid name (path_too_long): more than {MAX_PATH_UNITS} characters under {to}: {rel}"
                ))
                .with_code(ErrorCode::InvalidName));
            }
            // This entry and the top folder.
            if content.items.len() + 2 > limits.entries {
                return Err(too_many(limits));
            }
            if kind.is_file() {
                check_temporary_name(Path::new(&join_rel(to, &rel)))?;
                bytes = bytes.saturating_add(inspect(&entry.path())?.len());
                if bytes > limits.bytes {
                    return Err(too_many(limits));
                }
                content.items.push(Item { rel, kind: EntryKind::File });
            } else {
                content.items.push(Item { rel: rel.clone(), kind: EntryKind::Folder });
                pending.push((entry.path(), rel));
            }
        }
    }
    Ok(content)
}

/// A copy under way.
struct Copying<'a> {
    guard: &'a VaultGuard,
    source: &'a Checked,
    parent: &'a Checked,
    bytes_left: u64,
    limits: Limits,
    before_change: &'a mut dyn FnMut(&Path) -> Result<()>,
}

impl Copying<'_> {
    /// Creates the copy of one entry of the source folder under `top` (relative
    /// to the vault root; `top_path` is its absolute path).
    fn item(&mut self, item: &Item, top: &str, top_path: &str) -> Result<()> {
        let from_rel = format!("{}/{}", self.source.rel(), item.rel);
        let new_rel = format!("{top}/{}", item.rel);
        // The folder that receives the entry: the top one or one made since.
        let into = new_rel.rsplit_once('/').map_or("", |(folder, _)| folder).to_string();
        let to = PathBuf::from(join_rel(top_path, &item.rel));
        let from = PathBuf::from(join_rel(
            self.source.path().to_str().unwrap_or_default(),
            &item.rel,
        ));
        let kind = item.kind;
        let parent = self.parent;
        // The guards again, for this entry: the destination folder chosen, the
        // way to the source entry and the way to the folder that receives it.
        let mut check = |guard: &VaultGuard| -> Result<()> {
            guard.recheck(parent)?;
            guard.recheck_below(&from_rel, kind)?;
            guard.recheck_below(&into, EntryKind::Folder).map(|_| ())
        };
        match kind {
            EntryKind::File => self.file(&from, &to, &mut check),
            EntryKind::Folder => {
                (self.before_change)(&to)?;
                check(self.guard)?;
                create_dir_new(&to)
            }
        }
    }

    /// Copies one file. `check` runs, with the rest, before every attempt of
    /// the final rename, so after the bytes were read.
    fn file(&mut self, from: &Path, to: &Path, check: &mut dyn FnMut(&VaultGuard) -> Result<()>) -> Result<()> {
        let before = inspect(from)?;
        // The files may have grown since they were counted.
        if before.len() > self.bytes_left {
            return Err(too_many(self.limits));
        }
        let guard = self.guard;
        let hook = &mut *self.before_change;
        let stamp = copy_file_new(from, to, &mut || {
            hook(to)?;
            check(guard)?;
            unchanged(from, &before)
        })?;
        self.bytes_left = self.bytes_left.saturating_sub(stamp.size);
        Ok(())
    }
}

/// The source still has the size and modification time it had before its bytes
/// were read: a copy of a file being written is not published.
fn unchanged(path: &Path, before: &Metadata) -> Result<()> {
    let now = inspect(path)?;
    if now.len() == before.len() && now.modified().ok() == before.modified().ok() {
        Ok(())
    } else {
        Err(ApiError::io(format!("the file changed while it was copied: {}", path.display())))
    }
}

/// The name a paste (`keep_if_free`) or a duplicate gives to the copy of the
/// entry `name` in a folder that holds `siblings`: the name itself if it may be
/// kept and is free, else the first free `<stem> 1`, `<stem> 2`… (extension
/// kept; a folder has none). Names are compared after lowercasing. The result
/// is not validated: [`copy_entry`] does that.
///
/// No command calls this: the interface chooses the name it sends, with the
/// same rule (`freeCopyName` in `app/ui/src/newname.ts`; both play
/// `app/testdata/copy_name_cases.json`).
pub fn free_copy_name<'a>(
    name: &str,
    kind: EntryKind,
    siblings: impl IntoIterator<Item = &'a str>,
    keep_if_free: bool,
) -> String {
    let taken: HashSet<String> = siblings.into_iter().map(str::to_lowercase).collect();
    if keep_if_free && !taken.contains(&name.to_lowercase()) {
        return name.to_string();
    }
    let (stem, extension) = match kind {
        EntryKind::File => split_extension(name),
        EntryKind::Folder => (name, None),
    };
    let extension = extension.unwrap_or("");
    let mut number = 1u64;
    loop {
        let candidate = format!("{stem} {number}{extension}");
        if !taken.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::AccessPolicy;
    use crate::testutil::{all_files, TempDir};
    use crate::tree::{list_tree, Tree};
    use crate::vaults::VaultRef;

    struct Vault {
        dir: TempDir,
        tree: Tree,
        policy: AccessPolicy,
    }

    impl Vault {
        /// A vault with the folder `src` (two files, one subfolder with one
        /// file) and the empty folder `dest`.
        fn new(label: &str) -> Self {
            let dir = TempDir::new(label);
            dir.write("vault/src/a.md", "aaaa");
            dir.write("vault/src/b.canvas", "{\"nodes\":[]}");
            dir.write("vault/src/sub/c.md", "cc");
            dir.write("vault/single.md", "single");
            dir.write("outside/secret.md", "secret");
            fs::create_dir(dir.path().join("vault/dest")).unwrap();
            let tree = list_tree(&dir.path().join("vault")).unwrap();
            let policy = AccessPolicy::new(&[VaultRef { path: tree.root.clone(), name: "vault".into() }]);
            Self { dir, tree, policy }
        }

        fn abs(&self, rel: &str) -> String {
            join_rel(&self.tree.root, rel)
        }

        fn copy(
            &self,
            source: &str,
            limits: Limits,
            before: &mut dyn FnMut(&Path) -> Result<()>,
        ) -> Result<CopyResult> {
            let open = OpenVault { policy: &self.policy, root: Some(&self.tree.root), tree: Some(&self.tree) };
            let name = source.rsplit('/').next().unwrap();
            copy_entry_with(open, &self.abs(source), &self.abs("dest"), name, limits, before)
        }

        fn files(&self) -> Vec<String> {
            all_files(self.dir.path())
        }
    }

    const BEFORE: [&str; 5] =
        ["outside/secret.md", "vault/single.md", "vault/src/a.md", "vault/src/b.canvas", "vault/src/sub/c.md"];

    fn stop() -> ApiError {
        ApiError::io("disk full")
    }

    #[test]
    fn the_caps_are_checked_before_anything_is_created() {
        let v = Vault::new("copy-caps");
        // `src` is 5 entries and 4 + 12 + 2 bytes.
        let enough = Limits { entries: 5, bytes: 18 };
        for limits in [
            Limits { entries: 4, ..enough },
            Limits { entries: 1, ..enough },
            Limits { entries: 0, ..enough },
            Limits { bytes: 17, ..enough },
        ] {
            let err = v.copy("src", limits, &mut |_| panic!("nothing may be created")).unwrap_err();
            assert_eq!(err.code, Some(ErrorCode::TooMany), "{limits:?}");
        }
        let err = v.copy("single.md", Limits { bytes: 5, ..enough }, &mut |_| panic!("nothing")).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::TooMany));
        assert_eq!(v.files(), BEFORE);
        assert_eq!(fs::read_dir(v.dir.path().join("vault/dest")).unwrap().count(), 0);

        assert!(v.copy("src", enough, &mut |_| Ok(())).unwrap().complete);
        assert!(v.copy("single.md", Limits { bytes: 6, ..enough }, &mut |_| Ok(())).unwrap().complete);
    }

    #[test]
    fn a_file_grown_after_the_count_stops_the_copy_at_the_cap() {
        let v = Vault::new("copy-grown");
        let late = v.dir.path().join("vault/src/sub/c.md");
        let result = v
            .copy("src", Limits { entries: 5, bytes: 18 }, &mut |to| {
                if to.ends_with("a.md") {
                    fs::write(&late, "now much longer").unwrap();
                }
                Ok(())
            })
            .unwrap();
        assert!(!result.complete);
        assert_eq!(result.error.unwrap().code, Some(ErrorCode::TooMany));
        assert!(!v.dir.path().join("vault/dest/src/sub/c.md").exists());
    }

    #[test]
    fn a_failure_stops_the_copy_and_deletes_nothing() {
        // Fail at each change in turn.
        for failing in 0..5 {
            let v = Vault::new(&format!("copy-fail{failing}"));
            let mut changes = Vec::new();
            let result = v.copy("src", LIMITS, &mut |to| {
                changes.push(to.to_path_buf());
                if changes.len() > failing {
                    Err(stop())
                } else {
                    Ok(())
                }
            });
            if failing == 0 {
                // Nothing was created: an error, not a partial result.
                assert_eq!(result.unwrap_err(), stop());
            } else {
                let result = result.unwrap();
                assert!(!result.complete);
                assert_eq!(result.error, Some(stop()));
                assert_eq!((result.files + result.folders) as usize, failing);
            }
            for made in &changes[..failing] {
                assert!(made.exists(), "kept: {}", made.display());
            }
            assert!(!changes[failing].exists());
            let files = v.files();
            assert!(files.iter().all(|f| !f.ends_with(".rocksy-tmp")), "{files:?}");
            assert!(BEFORE.iter().all(|f| files.iter().any(|g| g == f)));
        }
    }

    #[test]
    fn an_entry_that_appears_inside_the_copy_is_never_replaced_or_merged() {
        for taken in ["a.md", "b.canvas", "sub", "sub/c.md"] {
            let v = Vault::new("copy-taken");
            let target = v.dir.path().join("vault/dest/src").join(taken);
            let result = v
                .copy("src", LIMITS, &mut |to| {
                    if to == Path::new(&v.abs(&format!("dest/src/{taken}"))) {
                        // Another process takes the name just before.
                        if taken == "sub" {
                            fs::create_dir(&target).unwrap();
                        } else {
                            fs::write(&target, "theirs").unwrap();
                        }
                    }
                    Ok(())
                })
                .unwrap();
            assert!(!result.complete, "{taken}");
            assert_eq!(result.error.unwrap().code, Some(ErrorCode::Exists), "{taken}");
            if taken == "sub" {
                assert_eq!(fs::read_dir(&target).unwrap().count(), 0, "nothing merged into it");
            } else {
                assert_eq!(fs::read_to_string(&target).unwrap(), "theirs", "{taken}");
            }
            assert!(v.files().iter().all(|f| !f.ends_with(".rocksy-tmp")));
        }
    }

    #[test]
    fn a_top_name_taken_just_before_creates_nothing() {
        for source in ["src", "single.md"] {
            let v = Vault::new("copy-top-taken");
            let target = v.dir.path().join("vault/dest").join(source);
            let err = v
                .copy(source, LIMITS, &mut |_| {
                    fs::write(&target, "theirs").unwrap();
                    Ok(())
                })
                .unwrap_err();
            assert_eq!(err.code, Some(ErrorCode::Exists), "{source}");
            assert_eq!(fs::read_to_string(&target).unwrap(), "theirs");
            assert_eq!(v.files().len(), BEFORE.len() + 1);
        }
    }

    #[test]
    fn a_source_changed_during_its_copy_is_not_published() {
        let v = Vault::new("copy-changed");
        let source = v.dir.path().join("vault/single.md");
        let err = v
            .copy("single.md", LIMITS, &mut |_| {
                fs::write(&source, "rewritten while copying").unwrap();
                Ok(())
            })
            .unwrap_err();
        assert!(err.message.contains("changed while it was copied"), "{}", err.message);
        assert_eq!(v.files(), BEFORE);
    }

    #[cfg(unix)]
    fn link(target: &Path, at: &Path) {
        std::os::unix::fs::symlink(target, at).unwrap();
    }

    #[cfg(windows)]
    fn link(target: &Path, at: &Path) {
        // `mklink` reads a `/` as the start of an option.
        let native = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let done = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([native(at), native(target)])
            .output()
            .unwrap();
        assert!(done.status.success(), "mklink: {done:?}");
    }

    /// The guards of the callbacks: a folder swapped for a link, or removed,
    /// between the checks of the start and a change stops the copy before
    /// anything is written through it.
    #[test]
    fn the_guards_run_again_before_every_change() {
        // (change about to be made, folder swapped for a link then)
        for (at, swapped) in [
            ("dest/src", "dest"),
            ("dest/src/a.md", "dest"),
            ("dest/src/a.md", "dest/src"),
            ("dest/src/a.md", "src"),
            ("dest/src/sub", "dest/src"),
            ("dest/src/sub", "src/sub"),
            ("dest/src/sub/c.md", "dest/src/sub"),
            ("dest/src/sub/c.md", "src/sub"),
            ("dest/single.md", "dest"),
        ] {
            let v = Vault::new("copy-swap");
            let source = if at.ends_with("single.md") { "single.md" } else { "src" };
            let swapped_path = v.dir.path().join("vault").join(swapped);
            let aside = v.dir.path().join("aside");
            // What the link leads to: it must stay as it is.
            let trap = v.dir.path().join("trap");
            fs::create_dir(&trap).unwrap();
            let mut done = false;
            // Windows refuses to move a folder that holds an open file (the
            // source being read): no link can then take its place.
            let mut blocked = false;
            let result = v.copy(source, LIMITS, &mut |to| {
                if !done && to == Path::new(&v.abs(at)) {
                    done = true;
                    // The temporary file of a copy may be inside: it stays in
                    // the folder moved aside and cannot be renamed.
                    if let Err(e) = fs::rename(&swapped_path, &aside) {
                        if !cfg!(windows) {
                            panic!("{e}");
                        }
                        blocked = true;
                        return Err(stop());
                    }
                    link(&trap, &swapped_path);
                }
                Ok(())
            });
            assert!(done, "{at}");
            let error = match result {
                Ok(r) => {
                    assert!(!r.complete, "{at} {swapped}");
                    r.error.unwrap()
                }
                Err(e) => e,
            };
            if blocked {
                assert_eq!(error, stop(), "{at} {swapped}");
                continue;
            }
            assert_eq!(error.code, Some(ErrorCode::Protected), "{at} {swapped}: {error}");
            assert_eq!(fs::read_dir(&trap).unwrap().count(), 0, "nothing went through the link");
            assert!(!Path::new(&v.abs(at)).is_file(), "{at} {swapped}");
            #[cfg(unix)]
            fs::remove_file(&swapped_path).unwrap();
            #[cfg(windows)]
            fs::remove_dir(&swapped_path).unwrap();
        }
    }

    #[test]
    fn copy_names_are_the_first_free_number() {
        let siblings = ["Note.md", "note 1.MD", "Note 3.md", "Dossier", "v1.2", "README", "a.tar.gz"];
        let name = |name, kind, keep| free_copy_name(name, kind, siblings, keep);
        assert_eq!(name("Libre.md", EntryKind::File, true), "Libre.md");
        assert_eq!(name("Libre.md", EntryKind::File, false), "Libre 1.md", "a duplicate is always numbered");
        assert_eq!(name("Note.md", EntryKind::File, true), "Note 2.md", "case ignored, first gap");
        assert_eq!(name("NOTE.md", EntryKind::File, true), "NOTE 2.md");
        assert_eq!(name("Note 3.md", EntryKind::File, true), "Note 3 1.md");
        assert_eq!(name("Dossier", EntryKind::Folder, true), "Dossier 1");
        assert_eq!(name("v1.2", EntryKind::Folder, true), "v1.2 1", "a folder has no extension");
        assert_eq!(name("README", EntryKind::File, true), "README 1");
        assert_eq!(name("a.tar.gz", EntryKind::File, true), "a.tar 1.gz");
    }
}
