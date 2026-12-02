//! Which entries of the open vault a file operation may touch ("Guards" in
//! `docs/specs/tree-operations.md`).
//!
//! The guard answers for what is on disk at the time of the call. It must be
//! asked again right before each disk change ([`VaultGuard::recheck`]); what
//! another process changes between that check and the change itself is not
//! covered by it (the no-clobber primitives still refuse to replace).

use super::names::{name_error, validate_file_name, validate_name, EntryKind, NOTE_EXTENSION};
use super::check_extension_kept;
use crate::access::PathStyle;
use crate::error::{ApiError, ErrorCode, Result};
use crate::paths::{join_rel_for, path_key_for};
use crate::tree::Tree;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Longest absolute path an operation may create or move, in UTF-16 units.
pub const MAX_PATH_UNITS: usize = 259;

/// What an operation does with its source; it decides how a folder's content
/// is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceUse {
    /// Rename or move: the whole folder goes along, links and dot entries
    /// included.
    Move,
    /// Copy: dot entries are left behind; a link inside refuses the operation.
    Copy,
    /// Move to the system trash: a link inside refuses the operation.
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Shown or named, never changed.
    Entry,
    /// Destination folder.
    Folder,
    Source(SourceUse),
}

/// A path the guard has accepted. Its path is built from the vault root and the
/// listed tree, not copied from the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    path: PathBuf,
    /// Relative to the vault root, `/`-separated; empty for the root.
    rel: String,
    kind: EntryKind,
    role: Role,
    /// UTF-16 units the longest descendant that would follow adds to the path
    /// of this source, separator included.
    below: usize,
}

impl Checked {
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Relative to the vault root, `/`-separated; empty for the root.
    pub fn rel(&self) -> &str {
        &self.rel
    }
    pub fn kind(&self) -> EntryKind {
        self.kind
    }
    pub fn is_root(&self) -> bool {
        self.rel.is_empty()
    }
}

/// Where a rename, a move or a copy goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub path: PathBuf,
    /// Same folder, name differing by case only: use
    /// [`super::rename_case_only`].
    pub case_only: bool,
}

/// The guard of the vault open in the tree.
#[derive(Debug, Clone)]
pub struct VaultGuard {
    root: String,
    canonical_root: Option<String>,
    /// Relative path of every listed entry, and whether it is a folder.
    entries: HashMap<String, bool>,
    style: PathStyle,
}

fn protected(what: &str, path: &str) -> ApiError {
    ApiError::invalid(format!("{what}: {path}")).with_code(ErrorCode::Protected)
}

fn invalid_target(what: &str, path: &str) -> ApiError {
    ApiError::invalid(format!("{what}: {path}")).with_code(ErrorCode::InvalidTarget)
}

fn exists(path: &Path) -> ApiError {
    ApiError::conflict(format!("an entry already exists: {}", path.display())).with_code(ErrorCode::Exists)
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

fn same_char(a: char, b: char, windows: bool) -> bool {
    if !windows {
        return a == b;
    }
    let sep = |c| if c == '/' { '\\' } else { c };
    sep(a).to_lowercase().eq(sep(b).to_lowercase())
}

/// The `/`-separated path of `abs` below `root` (empty for the root itself).
/// Nothing is resolved: `.`, `..` and empty components are left for
/// [`check_components`] to refuse. `None` if `abs` is not below `root`.
fn relative_to(root: &str, abs: &str, windows: bool) -> Option<String> {
    let is_sep = |c: char| c == '/' || (windows && c == '\\');
    let mut rest = abs.chars();
    for expected in root.chars() {
        if !same_char(expected, rest.next()?, windows) {
            return None;
        }
    }
    let rest = rest.as_str();
    if rest.is_empty() {
        return Some(String::new());
    }
    let rest = if root.ends_with(is_sep) { rest } else { rest.strip_prefix(is_sep)? };
    // A trailing separator after the root leaves an empty component.
    if rest.is_empty() {
        return None;
    }
    Some(if windows { rest.replace('\\', "/") } else { rest.to_string() })
}

/// A name without the trailing dots and spaces Windows ignores.
fn trimmed(name: &str) -> &str {
    name.trim_end_matches(['.', ' '])
}

/// Rule 2: no dot entry, in any spelling, and no component that designates
/// something else than it says.
fn check_components(rel: &str, windows: bool, shown: &str) -> Result<()> {
    for name in rel.split('/') {
        let short = trimmed(name);
        if short.is_empty() || short.starts_with('.') {
            return Err(protected("hidden entry or malformed path", shown));
        }
        if name.contains('\0') || (windows && (short != name || name.contains([':', '\\']))) {
            return Err(protected("malformed path", shown));
        }
    }
    Ok(())
}

fn looks_like_short_name(name: &str) -> bool {
    name.as_bytes().windows(2).any(|w| w[0] == b'~' && w[1].is_ascii_digit())
}

/// Is `name` spelled so (case aside) by the listing of `dir`? An 8.3 alias
/// is not: a listing gives long names only.
fn listed_in(dir: &Path, name: &str) -> io::Result<bool> {
    let wanted = name.to_lowercase();
    for entry in fs::read_dir(dir)? {
        if entry?.file_name().to_string_lossy().to_lowercase() == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Rules 5 and the length of rule "Path length": walks a source folder on
/// disk, dot folders included, never following a link or a junction. Returns
/// what the longest descendant that follows the folder adds to its path.
fn scan_folder(folder: &Path, usage: SourceUse) -> Result<usize> {
    let mut longest = 0;
    // (folder to read, units added by its path, whether a copy takes it along)
    let mut pending = vec![(folder.to_path_buf(), 0usize, true)];
    while let Some((dir, added, taken)) = pending.pop() {
        // What cannot be read cannot be cleared: the operation is refused.
        let cannot = |e: &io::Error| ApiError::from_io(e, format!("cannot check {}", dir.display()));
        for entry in fs::read_dir(&dir).map_err(|e| cannot(&e))? {
            let entry = entry.map_err(|e| cannot(&e))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let shown = entry.path().display().to_string();
            if trimmed(&name).eq_ignore_ascii_case(".obsidian") {
                return Err(protected("the folder holds a vault configuration (.obsidian)", &shown));
            }
            // The type of the entry itself, links not followed. On Windows a
            // junction or a mount point counts as a link.
            let kind = entry.file_type().map_err(|e| cannot(&e))?;
            if kind.is_symlink() && usage != SourceUse::Move {
                return Err(protected("the folder holds a link or a junction", &shown));
            }
            let taken = taken && !(usage == SourceUse::Copy && name.starts_with('.'));
            let added = added + 1 + units(&name);
            if taken {
                longest = longest.max(added);
            }
            if kind.is_dir() {
                pending.push((entry.path(), added, taken));
            }
        }
    }
    Ok(longest)
}

impl VaultGuard {
    /// Guard of the vault at `root`, with the tree the backend listed for it.
    ///
    /// Errors: `conflict` (`index_not_ready`: the tree comes from a snapshot,
    /// or is that of another root), `invalid` (`protected`: relative or
    /// verbatim root).
    pub fn new(root: &str, tree: &Tree) -> Result<Self> {
        let style = PathStyle::native();
        let windows = style == PathStyle::Windows;
        if tree.from_snapshot || path_key_for(root, windows) != path_key_for(&tree.root, windows) {
            return Err(ApiError::conflict(format!("the files of {root} are not listed yet"))
                .with_code(ErrorCode::IndexNotReady));
        }
        let root = tree.root.clone();
        if !Path::new(&root).is_absolute() || root.starts_with(r"\\?\") {
            return Err(protected("unusable vault root", &root));
        }
        // May fail on some virtual drives: the link walk then stands alone.
        let canonical_root = fs::canonicalize(&root).ok().and_then(|p| p.to_str().map(str::to_string));
        let entries = tree.entries.iter().map(|e| (e.path.clone(), e.is_dir)).collect();
        Ok(Self { root, canonical_root, entries, style })
    }

    fn windows(&self) -> bool {
        self.style == PathStyle::Windows
    }

    /// The vault root, as given in `Tree.root`.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// Relative path of every listed file (folders aside), in no order.
    pub(crate) fn listed_files(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().filter(|(_, dir)| !**dir).map(|(rel, _)| rel.as_str())
    }

    /// Files and folders the tree lists below the folder `rel` (relative).
    pub(super) fn count_below(&self, rel: &str) -> (u64, u64) {
        let prefix = format!("{rel}/");
        self.entries.iter().filter(|(path, _)| path.starts_with(&prefix)).fold((0, 0), |(files, folders), (_, dir)| {
            if *dir {
                (files, folders + 1)
            } else {
                (files + 1, folders)
            }
        })
    }

    /// The absolute path of a relative one, as the guard builds it.
    pub(crate) fn abs(&self, rel: &str) -> PathBuf {
        if rel.is_empty() {
            PathBuf::from(&self.root)
        } else {
            PathBuf::from(join_rel_for(&self.root, rel, self.windows()))
        }
    }

    /// The guard of the same vault once the entry `from` (relative) has been
    /// moved to `to`: its entries and everything below them are listed under
    /// the new path. Used to check, right before each write, the notes an
    /// operation rewrites after its move; the disk is still checked by every
    /// method.
    pub(crate) fn after_move(&self, from: &str, to: &str) -> VaultGuard {
        let prefix = format!("{from}/");
        let entries = self
            .entries
            .iter()
            .map(|(rel, dir)| {
                let moved = if rel == from {
                    to.to_string()
                } else if let Some(rest) = rel.strip_prefix(&prefix) {
                    format!("{to}/{rest}")
                } else {
                    rel.clone()
                };
                (moved, *dir)
            })
            .collect();
        VaultGuard { root: self.root.clone(), canonical_root: self.canonical_root.clone(), entries, style: self.style }
    }

    /// Rules 1 and 2, and membership of the listed tree: the relative path and
    /// kind of a path sent by the caller. No file-system access.
    fn listed(&self, abs: &str) -> Result<(String, EntryKind)> {
        let windows = self.windows();
        let rel = relative_to(&self.root, abs, windows)
            .ok_or_else(|| protected("outside the open vault", abs))?;
        if rel.is_empty() {
            return Ok((rel, EntryKind::Folder));
        }
        check_components(&rel, windows, abs)?;
        match self.entries.get(&rel) {
            Some(true) => Ok((rel, EntryKind::Folder)),
            Some(false) => Ok((rel, EntryKind::File)),
            None => Err(protected("not an entry of the vault tree", abs)),
        }
    }

    /// Rules 3 and 4 on disk, then rule 5 for a source folder.
    fn verify(&self, rel: &str, kind: EntryKind, role: Role) -> Result<Checked> {
        let windows = self.windows();
        let mut path = PathBuf::from(&self.root);
        let gone = |p: &Path| ApiError::not_found(format!("no longer there: {}", p.display()));
        if rel.is_empty() {
            // The root is the folder the user chose: it may itself be a link.
            let meta = fs::metadata(&path)
                .map_err(|e| ApiError::from_io(&e, format!("cannot open {}", self.root)))?;
            if !meta.is_dir() {
                return Err(gone(&path));
            }
        }
        let mut parts = rel.split('/').filter(|p| !p.is_empty()).peekable();
        while let Some(name) = parts.next() {
            let parent = path.clone();
            path.push(name);
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| ApiError::from_io(&e, format!("cannot inspect {}", path.display())))?;
            if meta.file_type().is_symlink() {
                return Err(protected("link or junction", &path.display().to_string()));
            }
            let folder_expected = parts.peek().is_some() || kind == EntryKind::Folder;
            if folder_expected != meta.is_dir() || !(meta.is_dir() || meta.is_file()) {
                return Err(gone(&path));
            }
            if windows && looks_like_short_name(name) {
                let listed = listed_in(&parent, name)
                    .map_err(|e| ApiError::from_io(&e, format!("cannot list {}", parent.display())))?;
                if !listed {
                    return Err(protected("short (8.3) file name", &path.display().to_string()));
                }
            }
        }
        // The same string the tree and the page use (native separators).
        let path = if rel.is_empty() { path } else { PathBuf::from(join_rel_for(&self.root, rel, windows)) };
        self.check_canonical(&path, rel)?;
        let below = match role {
            Role::Source(usage) if kind == EntryKind::Folder => scan_folder(&path, usage)?,
            _ => 0,
        };
        Ok(Checked { path, rel: rel.to_string(), kind, role, below })
    }

    /// Rule 4: nothing on the way leads elsewhere than the names say.
    fn check_canonical(&self, path: &Path, rel: &str) -> Result<()> {
        let Some(root) = &self.canonical_root else { return Ok(()) };
        let real = match fs::canonicalize(path) {
            Ok(real) => real,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(ApiError::not_found(format!("no longer there: {}", path.display())));
            }
            // A file system without resolution: the link walk stands alone.
            Err(_) => return Ok(()),
        };
        let windows = self.windows();
        let expected = if rel.is_empty() { root.clone() } else { join_rel_for(root, rel, windows) };
        let same = real
            .to_str()
            .is_some_and(|real| path_key_for(real, windows) == path_key_for(&expected, windows));
        if same {
            Ok(())
        } else {
            Err(protected("the path leads elsewhere", &path.display().to_string()))
        }
    }

    /// The vault root or a visible entry, for what changes nothing (show in the
    /// file explorer, copy the path).
    ///
    /// Errors: `invalid` (`protected`), `not_found`, `io`.
    pub fn entry(&self, abs: &str) -> Result<Checked> {
        let (rel, kind) = self.listed(abs)?;
        self.verify(&rel, kind, Role::Entry)
    }

    /// A visible entry an operation takes: never the root. A folder is walked
    /// on disk (no `.obsidian` inside; for a copy or the trash, no link).
    ///
    /// Errors: `invalid` (`protected`), `not_found`, `io`.
    pub fn source(&self, abs: &str, usage: SourceUse) -> Result<Checked> {
        let (rel, kind) = self.listed(abs)?;
        if rel.is_empty() {
            return Err(protected("the vault root cannot be changed", abs));
        }
        self.verify(&rel, kind, Role::Source(usage))
    }

    /// A destination folder: the root or a visible folder.
    ///
    /// Errors: `invalid` (`protected`; `invalid_target`: a file), `not_found`,
    /// `io`.
    pub fn folder(&self, abs: &str) -> Result<Checked> {
        let (rel, kind) = self.listed(abs)?;
        if kind != EntryKind::Folder {
            return Err(invalid_target("not a folder", abs));
        }
        self.verify(&rel, kind, Role::Folder)
    }

    /// Runs the disk guards again, right before a disk change.
    ///
    /// Errors: as the method that gave `checked`.
    pub fn recheck(&self, checked: &Checked) -> Result<()> {
        self.fresh(checked).map(|_| ())
    }

    /// Rules 2 to 4 for a path below the root that the listed tree may not
    /// hold: an entry inside a folder being copied, or one the copy has just
    /// created. `rel` is `/`-separated, empty for the root. A folder is not
    /// walked (rule 5 is that of [`VaultGuard::source`]). Returns the path.
    ///
    /// Errors: `invalid` (`protected`), `not_found`, `io`.
    pub(super) fn recheck_below(&self, rel: &str, kind: EntryKind) -> Result<PathBuf> {
        if !rel.is_empty() {
            check_components(rel, self.windows(), rel)?;
        }
        self.verify(rel, kind, Role::Entry).map(|checked| checked.path)
    }

    /// `checked` verified again, with its current content.
    fn fresh(&self, checked: &Checked) -> Result<Checked> {
        // A value from the guard of another vault, or of an older tree, proves
        // nothing here.
        let listed = checked.rel.is_empty()
            || self.entries.get(&checked.rel) == Some(&(checked.kind == EntryKind::Folder));
        if !listed {
            return Err(protected("not an entry of the vault tree", &checked.path.display().to_string()));
        }
        let now = self.verify(&checked.rel, checked.kind, checked.role)?;
        if now.path != checked.path {
            return Err(protected("outside the open vault", &checked.path.display().to_string()));
        }
        Ok(now)
    }

    /// The path of a new entry in `parent`. `name` is what the user typed: the
    /// stem of a note (the path gets `.md`), or the name of a folder.
    ///
    /// Errors: `invalid` (`invalid_name`, `protected`, `invalid_target`),
    /// `conflict` (`exists`), `not_found`, `io`.
    pub fn new_child(&self, parent: &Checked, name: &str, kind: EntryKind) -> Result<PathBuf> {
        validate_name(name, kind).map_err(|reason| name_error(name, reason))?;
        let parent = self.destination_folder(parent)?;
        let full = match kind {
            EntryKind::File => format!("{name}{NOTE_EXTENSION}"),
            EntryKind::Folder => name.to_string(),
        };
        let path = self.child_path(&parent, &full, 0)?;
        check_free(&parent.path, &full, &path, None)?;
        Ok(path)
    }

    /// Where `source` goes when it is renamed, moved or copied into `parent`
    /// under `name`, its full name (extension included and unchanged).
    ///
    /// Errors: as [`VaultGuard::new_child`]; `invalid_target` also when the
    /// folder is the source or inside it, or a move would change nothing.
    pub fn destination(&self, source: &Checked, parent: &Checked, name: &str) -> Result<Destination> {
        let Role::Source(usage) = source.role else {
            return Err(protected("not a source", &source.path.display().to_string()));
        };
        if usage == SourceUse::Trash {
            return Err(invalid_target("the trash has no destination", &source.rel));
        }
        let source = self.fresh(source)?;
        let parent = self.destination_folder(parent)?;
        let windows = self.windows();
        let key = |rel: &str| if windows { rel.to_lowercase() } else { rel.to_string() };
        let (from, into) = (key(&source.rel), key(&parent.rel));
        if into == from || into.starts_with(&format!("{from}/")) {
            return Err(invalid_target("the destination is the source or inside it", &parent.rel));
        }
        let (source_parent, source_name) = source.rel.rsplit_once('/').unwrap_or(("", &source.rel));
        match source.kind {
            EntryKind::File => {
                check_extension_kept(source_name, name)?;
                validate_file_name(name).map_err(|reason| name_error(name, reason))?;
            }
            EntryKind::Folder => {
                validate_name(name, EntryKind::Folder).map_err(|reason| name_error(name, reason))?;
            }
        }
        let in_place = usage == SourceUse::Move && key(source_parent) == into;
        if in_place && name == source_name {
            return Err(invalid_target("nothing would change", &source.rel));
        }
        let case_only = in_place && name.to_lowercase() == source_name.to_lowercase();
        let path = self.child_path(&parent, name, source.below)?;
        check_free(&parent.path, name, &path, case_only.then_some(source_name))?;
        Ok(Destination { path, case_only })
    }

    fn destination_folder(&self, parent: &Checked) -> Result<Checked> {
        if parent.kind != EntryKind::Folder || parent.role != Role::Folder {
            return Err(invalid_target("not a destination folder", &parent.rel));
        }
        self.fresh(parent)
    }

    /// `<parent>/<name>`, within the length limit with `below` added.
    fn child_path(&self, parent: &Checked, name: &str, below: usize) -> Result<PathBuf> {
        let rel = if parent.rel.is_empty() { name.to_string() } else { format!("{}/{name}", parent.rel) };
        let path = join_rel_for(&self.root, &rel, self.windows());
        if units(&path) + below > MAX_PATH_UNITS {
            return Err(ApiError::invalid(format!(
                "invalid name (path_too_long): more than {MAX_PATH_UNITS} characters: {path}"
            ))
            .with_code(ErrorCode::InvalidName));
        }
        Ok(PathBuf::from(path))
    }
}

/// No entry of `dir`, dot entries included, has `name` after lowercasing,
/// `except` aside (the source of a case-only rename).
fn check_free(dir: &Path, name: &str, path: &Path, except: Option<&str>) -> Result<()> {
    let cannot = |e: &io::Error| ApiError::from_io(e, format!("cannot list {}", dir.display()));
    let wanted = name.to_lowercase();
    for entry in fs::read_dir(dir).map_err(|e| cannot(&e))? {
        let found = entry.map_err(|e| cannot(&e))?.file_name();
        let found = found.to_string_lossy();
        if found.to_lowercase() == wanted && except != Some(&*found) {
            return Err(exists(path));
        }
    }
    // The file system may fold more names together than lowercasing does.
    if except.is_none() && fs::symlink_metadata(path).is_ok() {
        return Err(exists(path));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_are_taken_literally() {
        let rel = |abs| relative_to("/v/Notes", abs, false);
        assert_eq!(rel("/v/Notes").as_deref(), Some(""));
        assert_eq!(rel("/v/Notes/a/b.md").as_deref(), Some("a/b.md"));
        assert_eq!(rel("/v/Notes/a/../../x").as_deref(), Some("a/../../x"), "left to the component rules");
        assert_eq!(rel("/v/Notes/").as_deref(), None);
        assert_eq!(rel("/v/Notes2/a.md"), None);
        assert_eq!(rel("/v/notes/a.md"), None);
        assert_eq!(rel("/v"), None);
        assert_eq!(rel("a.md"), None);
        assert_eq!(relative_to("/", "/a.md", false).as_deref(), Some("a.md"));
    }

    #[test]
    fn windows_root_ignores_case_and_separators_only() {
        let root = r"C:\Vault";
        let rel = |abs| relative_to(root, abs, true);
        assert_eq!(rel(r"c:\vault\A\b.md").as_deref(), Some("A/b.md"), "the rest keeps its case");
        assert_eq!(rel("C:/Vault/A/b.md").as_deref(), Some("A/b.md"));
        assert_eq!(rel(r"C:\VAULT").as_deref(), Some(""));
        for outside in [
            r"C:\Vault2\a.md",
            r"C:\Vaul",
            r"\\?\C:\Vault\a.md",
            r"\\.\C:\Vault\a.md",
            r"D:\Vault\a.md",
            r"Vault\a.md",
            r"C:\Vault\",
        ] {
            assert_eq!(rel(outside), None, "{outside}");
        }
        assert_eq!(relative_to(r"C:\", r"C:\a.md", true).as_deref(), Some("a.md"));
    }

    #[test]
    fn hidden_and_aliased_components_are_refused() {
        for rel in [
            ".obsidian",
            ".obsidian/app.json",
            ".OBSIDIAN/app.json",
            ".Obsidian./x",
            "a/.obsidian /x",
            ".git/config",
            "a/.hidden.md",
            "..",
            "a/../b",
            "a/./b",
            "a//b",
            "a/ ./b",
            "a/b/",
            "a\0b",
        ] {
            for windows in [false, true] {
                let err = check_components(rel, windows, rel).expect_err(rel);
                assert_eq!(err.code, Some(ErrorCode::Protected));
            }
        }
        for rel in ["a./b", "a /b", "a.md ", "a.md.", "a.md::$DATA", "a:s"] {
            assert!(check_components(rel, true, rel).is_err(), "{rel}");
        }
        for rel in ["a/b.md", "a.b/c..d.md", "draft~2/x.md"] {
            check_components(rel, true, rel).unwrap();
        }
    }

    #[test]
    fn short_names_are_those_with_a_tilde_and_a_digit() {
        assert!(looks_like_short_name("OBSIDI~1"));
        assert!(!looks_like_short_name("a~b"));
        assert!(!looks_like_short_name("~"));
    }
}
