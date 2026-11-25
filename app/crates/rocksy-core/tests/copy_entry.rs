//! Lot I, core: copy and duplicate on a real vault folder, adversarial cases
//! first. Invariants CP-1 to CP-6 of `docs/specs/tree-operations.md`. Every
//! test compares the fingerprint of the whole test folder, vault and
//! surroundings, before and after.

mod common;

use common::{fingerprint, make_vault, FileState, TempDir};
use rocksy_core::{
    copy_entry, free_copy_name, list_tree, run_copy, AccessPolicy, ApiError, CopyResult, EntryKind, ErrorCode,
    ErrorKind, OpenVault, OperationLock, Result, Tree, VaultRef,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

type Print = BTreeMap<String, Option<FileState>>;

const CANVAS: &[u8] = b"{\"nodes\":[ {\"id\":\"1\",\r\n\"type\":\"file\",\"file\":\"01 Travail/Journal.md\"}],\"edges\":[]}\n\n";

struct Vault {
    dir: TempDir,
    root: String,
    tree: Tree,
    policy: AccessPolicy,
}

impl Vault {
    fn new(label: &str) -> Self {
        Self::with(label, |_| {})
    }

    /// The vault of `common`, plus what `more` writes before the listing.
    fn with(label: &str, more: impl FnOnce(&Path)) -> Self {
        let dir = TempDir::new(label);
        let root = make_vault(&dir, "vault");
        dir.write("outside/secret.md", "secret");
        dir.write("vault/01 Travail/Plan.canvas", CANVAS);
        more(&root);
        let tree = list_tree(&root).unwrap();
        let policy = AccessPolicy::new(&[VaultRef { path: tree.root.clone(), name: "vault".into() }]);
        Self { root: tree.root.clone(), dir, tree, policy }
    }

    fn relist(&mut self) {
        self.tree = list_tree(Path::new(&self.root)).unwrap();
    }

    fn abs(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.root.clone()
        } else {
            rocksy_core::paths::join_rel(&self.root, rel)
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        PathBuf::from(self.abs(rel))
    }

    fn open(&self) -> OpenVault<'_> {
        OpenVault { policy: &self.policy, root: Some(&self.root), tree: Some(&self.tree) }
    }

    fn copy(&self, source: &str, into: &str, name: &str) -> Result<CopyResult> {
        copy_entry(self.open(), &self.abs(source), &self.abs(into), name)
    }

    fn print(&self) -> Print {
        fingerprint(self.dir.path())
    }

    /// Everything that was there is as it was, modification times included.
    /// Returns what was added.
    fn added_since(&self, before: &Print) -> Vec<String> {
        let after = self.print();
        for (path, state) in before {
            assert_eq!(after.get(path), Some(state), "{path} changed or disappeared");
        }
        after.keys().filter(|k| !before.contains_key(*k)).cloned().collect()
    }

    /// The call is refused with `code` and nothing at all changes.
    #[track_caller]
    fn refused(&self, source: &str, into: &str, name: &str, code: ErrorCode) -> ApiError {
        let before = self.print();
        let err = self.copy(source, into, name).expect_err(&format!("{source} into {into} as {name}"));
        assert_eq!(err.code, Some(code), "{source} into {into} as {name}: {err}");
        assert_eq!(self.print(), before, "{source} into {into} as {name}");
        err
    }

    fn same_bytes(&self, source: &str, copy: &str) {
        assert_eq!(fs::read(self.path(source)).unwrap(), fs::read(self.path(copy)).unwrap(), "{source} -> {copy}");
    }
}

// --- CP-1, CP-6: byte-identical copies, nothing else ---------------------------

#[test]
fn a_file_of_any_kind_is_copied_byte_for_byte() {
    let v = Vault::new("cp-files");
    for source in [
        "01 Travail/Journal.md",
        "01 Travail/Plan.canvas",
        "02 Perso/latin1.md",
        "02 Perso/vide.md",
        "_ASSETS/image.png",
        "Tableau.canvas",
    ] {
        let name = source.rsplit('/').next().unwrap();
        let before = v.print();
        let result = v.copy(source, "03 Vide", name).unwrap();
        let copy = format!("03 Vide/{name}");
        assert_eq!(
            result,
            CopyResult { path: v.abs(&copy), files: 1, folders: 0, skipped: 0, complete: true, error: None }
        );
        assert_eq!(v.added_since(&before), [format!("vault/{copy}")]);
        v.same_bytes(source, &copy);
    }
    assert_eq!(fs::read(v.path("03 Vide/Plan.canvas")).unwrap(), CANVAS);
}

#[test]
fn a_duplicate_takes_the_next_free_number_and_retries_on_exists() {
    let v = Vault::new("cp-duplicate");
    let names = |v: &Vault| -> Vec<String> {
        fs::read_dir(v.path("01 Travail")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    };
    let before = v.print();
    for _ in 0..2 {
        let on_disk = names(&v);
        let name = free_copy_name("Plan.canvas", EntryKind::File, on_disk.iter().map(String::as_str), false);
        v.copy("01 Travail/Plan.canvas", "01 Travail", &name).unwrap();
    }
    assert_eq!(v.added_since(&before), ["vault/01 Travail/Plan 1.canvas", "vault/01 Travail/Plan 2.canvas"]);
    v.same_bytes("01 Travail/Plan.canvas", "01 Travail/Plan 2.canvas");
    // A stale list of names: the core refuses, the next number is free.
    v.refused("01 Travail/Plan.canvas", "01 Travail", "Plan 1.canvas", ErrorCode::Exists);
    v.refused("01 Travail/Plan.canvas", "01 Travail", "PLAN 2.canvas", ErrorCode::Exists);
    v.copy("01 Travail/Plan.canvas", "01 Travail", "Plan 3.canvas").unwrap();
}

#[test]
fn a_folder_is_copied_whole_without_its_dot_entries() {
    let v = Vault::with("cp-folder", |root| {
        for (rel, content) in [
            ("01 Travail/.cache", "dot file"),
            ("01 Travail/.secret/inner.md", "dot folder"),
            ("01 Travail/Reunions/.DS_Store", "x"),
            ("01 Travail/Reunions/a#b.md", "links dislike the name"),
            ("01 Travail/Reunions/ lead.md", "kept as it is"),
            ("01 Travail/Reunions/Deep/er/note.md", "[[Journal]] [x](../../Journal.md)"),
        ] {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }
        fs::create_dir(root.join("01 Travail/Vide")).unwrap();
    });
    let before = v.print();
    let result = v.copy("01 Travail", "02 Perso", "Copie").unwrap();
    assert_eq!(
        result,
        CopyResult {
            path: v.abs("02 Perso/Copie"),
            files: 6,
            folders: 5,
            skipped: 3,
            complete: true,
            error: None
        }
    );
    let expected: Vec<String> = [
        "",
        "Journal.md",
        "Plan.canvas",
        "Reunions/",
        "Reunions/ lead.md",
        "Reunions/Deep/",
        "Reunions/Deep/er/",
        "Reunions/Deep/er/note.md",
        "Reunions/Point.md",
        "Reunions/a#b.md",
        "Vide/",
    ]
    .iter()
    .map(|rel| format!("vault/02 Perso/Copie/{rel}"))
    .collect();
    assert_eq!(v.added_since(&before), expected);
    let after = v.print();
    for path in expected.iter().filter(|p| !p.ends_with('/')) {
        let source = path.replace("vault/02 Perso/Copie/", "vault/01 Travail/");
        let (a, b) = (after[path].as_ref().unwrap(), after[&source].as_ref().unwrap());
        assert_eq!((a.hash, a.size), (b.hash, b.size), "{path}");
    }
}

#[test]
fn a_folder_is_duplicated_in_place_and_copied_to_the_root() {
    let mut v = Vault::new("cp-folder-root");
    let before = v.print();
    let result = v.copy("01 Travail/Reunions", "01 Travail", "Reunions 1").unwrap();
    assert_eq!((result.files, result.folders, result.complete), (1, 1, true));
    v.relist();
    v.copy("01 Travail/Reunions", "", "Reunions").unwrap();
    v.copy("03 Vide", "", "03 Vide 1").unwrap();
    assert_eq!(
        v.added_since(&before),
        [
            "vault/01 Travail/Reunions 1/",
            "vault/01 Travail/Reunions 1/Point.md",
            "vault/03 Vide 1/",
            "vault/Reunions/",
            "vault/Reunions/Point.md",
        ]
    );
}

// --- CP-2 and the guards: refusals create nothing -------------------------------

#[test]
fn nothing_that_exists_is_replaced_or_merged() {
    let v = Vault::new("cp-taken");
    for (source, into, name) in [
        ("Accueil.md", "", "Accueil.md"),
        ("Accueil.md", "", "ACCUEIL.md"),
        ("02 Perso/vide.md", "", "accueil.md"),
        ("01 Travail", "", "01 Travail"),
        ("01 Travail", "", "02 perso"),
        ("01 Travail", "", "Accueil.md"),
        ("03 Vide", "", "_ASSETS"),
        ("_ASSETS/image.png", "01 Travail", "Plan.canvas.png"),
    ] {
        if name == "Plan.canvas.png" {
            v.copy(source, into, name).unwrap();
        }
        v.refused(source, into, name, ErrorCode::Exists);
    }
    // An entry created since the listing.
    fs::write(v.path("03 Vide/Accueil.md"), "theirs").unwrap();
    v.refused("Accueil.md", "03 Vide", "Accueil.md", ErrorCode::Exists);
}

#[test]
fn only_visible_entries_of_the_open_vault_are_copied_into_it() {
    let v = Vault::new("cp-protected");
    let p = ErrorCode::Protected;
    for source in [
        "",
        ".obsidian",
        ".obsidian/app.json",
        ".OBSIDIAN/app.json",
        ".obsidian./app.json",
        ".trash/ancien.md",
        ".opencode",
        "absent.md",
        "02 Perso/../Accueil.md",
        "../outside/secret.md",
        "Accueil.md::$DATA",
    ] {
        v.refused(source, "03 Vide", "x.json", p);
    }
    for into in [".obsidian", ".trash", "absent", "03 Vide/..", "../outside"] {
        v.refused("Accueil.md", into, "Accueil.md", p);
    }
    let before = v.print();
    let outside = v.dir.path().join("outside").display().to_string();
    let secret = v.dir.path().join("outside/secret.md").display().to_string();
    for (source, into) in [(secret.as_str(), v.abs("03 Vide")), (&v.abs("Accueil.md"), outside)] {
        let err = copy_entry(v.open(), source, &into, "secret.md").unwrap_err();
        assert_eq!(err.code, Some(p), "{err}");
    }
    // No vault, a tree from a snapshot, no tree.
    let (from, into) = (v.abs("Accueil.md"), v.abs("03 Vide"));
    let none = OpenVault { policy: &v.policy, root: None, tree: None };
    assert_eq!(copy_entry(none, &from, &into, "Accueil.md").unwrap_err().code, Some(p));
    let mut snapshot = v.tree.clone();
    snapshot.from_snapshot = true;
    for tree in [None, Some(&snapshot)] {
        let open = OpenVault { policy: &v.policy, root: Some(&v.root), tree };
        let err = copy_entry(open, &from, &into, "Accueil.md").unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::IndexNotReady));
    }
    // A policy that does not know the vault.
    let stranger = AccessPolicy::new(&[]);
    let open = OpenVault { policy: &stranger, root: Some(&v.root), tree: Some(&v.tree) };
    assert_eq!(copy_entry(open, &from, &into, "Accueil.md").unwrap_err().code, Some(p));
    assert_eq!(v.print(), before);
}

#[test]
fn names_extensions_and_targets_are_checked() {
    let v = Vault::new("cp-names");
    for name in ["", "..", "../x.md", "a/b.md", ".x.md", ".obsidian", "CON.md", "a#.md", "x.md.", "x.md ", "a:b.md"] {
        v.refused("Accueil.md", "03 Vide", name, ErrorCode::InvalidName);
        v.refused("01 Travail", "03 Vide", name, ErrorCode::InvalidName);
    }
    // The extension never changes.
    for name in ["Accueil", "Accueil.MD", "Accueil.canvas", "Accueil.md.txt"] {
        v.refused("Accueil.md", "03 Vide", name, ErrorCode::InvalidName);
    }
    v.refused("Tableau.canvas", "03 Vide", "Tableau.md", ErrorCode::InvalidName);
    for into in ["01 Travail", "01 Travail/Reunions"] {
        v.refused("01 Travail", into, "Copie", ErrorCode::InvalidTarget);
    }
    v.refused("Accueil.md", "Tableau.canvas", "Accueil.md", ErrorCode::InvalidTarget);
}

#[test]
fn an_entry_gone_since_the_listing_is_not_found() {
    let v = Vault::new("cp-gone");
    fs::remove_file(v.path("Accueil.md")).unwrap();
    fs::remove_dir(v.path("03 Vide")).unwrap();
    let before = v.print();
    assert_eq!(v.copy("Accueil.md", "", "b.md").unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(v.copy("Tableau.canvas", "03 Vide", "Tableau.canvas").unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(v.print(), before);
}

// --- CP-3: dot entries, nested vaults, links -------------------------------------

#[test]
fn a_nested_vault_refuses_the_copy() {
    for nested in ["01 Travail/.obsidian/app.json", "01 Travail/Reunions/.hidden/.Obsidian/app.json"] {
        let v = Vault::new("cp-nested");
        let p = v.path(nested);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "{}").unwrap();
        v.refused("01 Travail", "03 Vide", "Copie", ErrorCode::Protected);
    }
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

fn unlink(at: &Path) {
    #[cfg(unix)]
    fs::remove_file(at).unwrap();
    #[cfg(windows)]
    fs::remove_dir(at).unwrap();
}

/// A link or a junction at any depth, behind dot folders included, refuses the
/// whole copy; nothing is created and what it leads to is not read.
#[test]
fn a_link_anywhere_inside_refuses_the_copy_before_anything_is_created() {
    for at in ["01 Travail/zz-way-out", "01 Travail/Reunions/way-out", "01 Travail/.dot/deeper/way-out"] {
        for target in ["outside", "vault/.obsidian", "vault/02 Perso"] {
            let v = Vault::new("cp-links");
            let way_out = v.path(at);
            fs::create_dir_all(way_out.parent().unwrap()).unwrap();
            link(&v.dir.path().join(target), &way_out);
            let err = v.copy("01 Travail", "03 Vide", "Copie").unwrap_err();
            assert_eq!(err.code, Some(ErrorCode::Protected), "{at} -> {target}: {err}");
            assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
            unlink(&way_out);
        }
    }
}

/// A listed folder replaced by a link: neither a source nor a destination.
#[test]
fn a_link_is_neither_a_source_nor_a_destination() {
    let v = Vault::new("cp-linked");
    fs::rename(v.path("01 Travail"), v.dir.path().join("moved-away")).unwrap();
    link(&v.dir.path().join("outside"), &v.path("01 Travail"));
    for (source, into, name) in [
        ("01 Travail", "03 Vide", "Copie"),
        ("01 Travail/Journal.md", "03 Vide", "Journal.md"),
        ("Accueil.md", "01 Travail", "Accueil.md"),
        ("02 Perso", "01 Travail", "02 Perso"),
        ("Accueil.md", "01 Travail/Reunions", "Accueil.md"),
    ] {
        let err = v.copy(source, into, name).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::Protected), "{source} into {into}: {err}");
    }
    assert_eq!(fs::read_dir(v.dir.path().join("outside")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
    unlink(&v.path("01 Travail"));
}

#[cfg(unix)]
#[test]
fn file_links_and_special_files_refuse_the_copy() {
    let v = Vault::new("cp-filelinks");
    link(&v.dir.path().join("outside/secret.md"), &v.path("01 Travail/Reunions/lien.md"));
    v.refused("01 Travail", "03 Vide", "Copie", ErrorCode::Protected);
    fs::remove_file(v.path("01 Travail/Reunions/lien.md")).unwrap();
    // A socket is neither a file nor a folder.
    let _socket = std::os::unix::net::UnixListener::bind(v.path("01 Travail/s")).unwrap();
    let err = v.copy("01 Travail", "03 Vide", "Copie").unwrap_err();
    assert_eq!(err.code, Some(ErrorCode::Protected), "{err}");
    assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
    // A dangling link takes its name: nothing is written through it.
    link(&v.dir.path().join("outside/created.md"), &v.path("03 Vide/Accueil.md"));
    let err = v.copy("Accueil.md", "03 Vide", "Accueil.md").unwrap_err();
    assert_eq!(err.code, Some(ErrorCode::Exists), "{err}");
    assert!(!v.dir.path().join("outside/created.md").exists());
}

// --- Names and lengths inside a folder -------------------------------------------

/// Names Windows would read or create as something else. Only a file system
/// that is not Windows lets a test make them.
#[cfg(unix)]
#[test]
fn a_name_inside_that_cannot_be_created_as_it_is_refuses_the_copy() {
    use std::os::unix::ffi::OsStrExt;
    for name in ["CON.md", "aux", "a:b.md", "x.", "x ", "a\\b.md", "a\tb", "q?.md"] {
        let v = Vault::new("cp-badinside");
        fs::write(v.path("01 Travail/Reunions").join(name), "x").unwrap();
        v.refused("01 Travail", "03 Vide", "Copie", ErrorCode::InvalidName);
    }
    let v = Vault::new("cp-notunicode");
    let name = std::ffi::OsStr::from_bytes(b"caf\xE9.md");
    fs::write(v.path("01 Travail").join(name), "x").unwrap();
    let err = v.copy("01 Travail", "03 Vide", "Copie").unwrap_err();
    assert_eq!(err.code, Some(ErrorCode::InvalidName), "{err}");
    assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
}

#[test]
fn new_paths_stay_within_259_units_or_nothing_is_created() {
    let v = Vault::with("cp-length", |root| {
        fs::create_dir_all(root.join("s/sub")).unwrap();
        fs::write(root.join("s/sub").join(format!("{}.md", "n".repeat(60))), "deep").unwrap();
    });
    let below = "/sub/".len() + 63;
    let room = 259 - v.root.encode_utf16().count() - 1 - below;
    v.refused("s", "", &"d".repeat(room + 1), ErrorCode::InvalidName);
    let result = v.copy("s", "", &"d".repeat(room));
    let result = result.unwrap();
    assert!(result.complete, "{result:?}");
}

/// A short file name in a deep folder: the final path fits in 259 units, the
/// longer temporary name next to it does not. On Windows this refuses the copy
/// before anything is created.
#[test]
fn a_folder_too_deep_for_the_temporary_file_is_refused_on_windows_only() {
    let mut v = Vault::new("cp-deep");
    let room = 259 - v.root.encode_utf16().count() - 1 - "/s/a.md".len();
    let folder = "d".repeat(room);
    fs::create_dir(v.path(&folder)).unwrap();
    fs::create_dir(v.path("s")).unwrap();
    fs::write(v.path("s/a.md"), "a").unwrap();
    v.relist();
    assert_eq!(v.abs(&format!("{folder}/s/a.md")).encode_utf16().count(), 259);
    // The file alone, two units higher up, and the folder that holds it.
    for (source, name, copy) in [("s/a.md", "a.md", format!("{folder}/a.md")), ("s", "s", format!("{folder}/s/a.md"))] {
        if cfg!(windows) {
            v.refused(source, &folder, name, ErrorCode::InvalidName);
        } else {
            let result = v.copy(source, &folder, name).unwrap();
            assert!(result.complete, "{result:?}");
            v.same_bytes("s/a.md", &copy);
        }
    }
}

// --- CP-4: caps -------------------------------------------------------------------

#[test]
fn more_than_10000_entries_create_nothing() {
    let v = Vault::with("cp-many", |root| {
        fs::create_dir(root.join("many")).unwrap();
        // With the folder: 10 001 entries.
        for i in 0..10_000 {
            fs::File::create(root.join(format!("many/{i}.md"))).unwrap();
        }
    });
    let err = v.copy("many", "03 Vide", "many").unwrap_err();
    assert_eq!((err.kind, err.code), (ErrorKind::Invalid, Some(ErrorCode::TooMany)));
    assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
    // One entry less, plus a dot entry that does not count.
    fs::remove_file(v.path("many/0.md")).unwrap();
    fs::write(v.path("many/.dot"), "x").unwrap();
    let result = v.copy("many", "03 Vide", "many").unwrap();
    assert_eq!((result.files, result.folders, result.skipped, result.complete), (9_999, 1, 1, true));
}

/// A sparse file: 2 GiB on paper only (not made on Windows, where it would take
/// the room).
#[cfg(unix)]
#[test]
fn more_than_2_gib_create_nothing() {
    let v = Vault::with("cp-big", |root| {
        fs::create_dir(root.join("big")).unwrap();
        fs::File::create(root.join("big/half.bin")).unwrap().set_len(1 << 30).unwrap();
        fs::File::create(root.join("big/rest.bin")).unwrap().set_len((1 << 30) + 1).unwrap();
        fs::File::create(root.join("huge.bin")).unwrap().set_len((2 << 30) + 1).unwrap();
    });
    for source in ["big", "huge.bin"] {
        let err = v.copy(source, "03 Vide", source).unwrap_err();
        assert_eq!(err.code, Some(ErrorCode::TooMany), "{source}");
    }
    assert_eq!(fs::read_dir(v.path("03 Vide")).unwrap().count(), 0);
}

// --- CP-5: a failure half way ------------------------------------------------------

/// Runs a folder copy in which `Reunions/Point.md` cannot be read: what came
/// before stays, nothing else happens.
fn stops_at_the_unreadable_file(v: &Vault, before: &Print) {
    let result = v.copy("01 Travail", "03 Vide", "Copie").unwrap();
    assert!(!result.complete);
    assert_eq!(result.error.as_ref().unwrap().kind, ErrorKind::Io, "{result:?}");
    assert_eq!((result.files, result.folders, result.skipped), (2, 2, 0));
    let after: Vec<String> = fingerprint_names(v.dir.path());
    let added: Vec<&String> = after.iter().filter(|p| !before.contains_key(*p)).collect();
    assert_eq!(
        added,
        [
            "vault/03 Vide/Copie/",
            "vault/03 Vide/Copie/Journal.md",
            "vault/03 Vide/Copie/Plan.canvas",
            "vault/03 Vide/Copie/Reunions/",
        ],
        "what was copied stays, no temporary file, nothing after the failure"
    );
}

/// The names of `fingerprint`, without reading the files.
fn fingerprint_names(base: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let rel = entry.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if entry.file_type().unwrap().is_dir() {
                out.push(format!("{rel}/"));
                walk(base, &entry.path(), out);
            } else {
                out.push(rel);
            }
        }
    }
    let mut out = Vec::new();
    walk(base, base, &mut out);
    out.sort();
    out
}

/// `Reunions/Zzz.md` comes after the file that fails.
fn with_a_later_file(label: &str) -> Vault {
    Vault::with(label, |root| fs::write(root.join("01 Travail/Reunions/Zzz.md"), "later").unwrap())
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_stops_the_copy_and_what_was_copied_stays() {
    use std::os::unix::fs::PermissionsExt;
    let v = with_a_later_file("cp-unreadable");
    let locked = v.path("01 Travail/Reunions/Point.md");
    let before = v.print();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // A superuser reads it anyway: nothing to check then.
    if fs::File::open(&locked).is_err() {
        stops_at_the_unreadable_file(&v, &before);
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    for (path, state) in &before {
        assert_eq!(v.print().get(path), Some(state), "{path}");
    }
}

#[cfg(windows)]
#[test]
fn a_locked_file_stops_the_copy_and_what_was_copied_stays() {
    use std::os::windows::fs::OpenOptionsExt;
    let v = with_a_later_file("cp-locked");
    let before = v.print();
    let handle =
        fs::OpenOptions::new().read(true).share_mode(0).open(v.path("01 Travail/Reunions/Point.md")).unwrap();
    stops_at_the_unreadable_file(&v, &before);
    // A single file that cannot be read: an error, nothing created.
    let err = v.copy("01 Travail/Reunions/Point.md", "02 Perso", "Point.md").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io, "{err}");
    assert!(!v.path("02 Perso/Point.md").exists());
    drop(handle);
    for (path, state) in &before {
        assert_eq!(v.print().get(path), Some(state), "{path}");
    }
}

// --- Shapes ------------------------------------------------------------------------

#[test]
fn the_result_serializes_as_the_contract_will_say() {
    let done = CopyResult { path: "/v/c".into(), files: 2, folders: 1, skipped: 0, complete: true, error: None };
    assert_eq!(
        serde_json::to_value(&done).unwrap(),
        serde_json::json!({"path": "/v/c", "files": 2, "folders": 1, "skipped": 0, "complete": true})
    );
    let stopped = CopyResult { complete: false, error: Some(ApiError::io("disk full")), ..done };
    assert_eq!(
        serde_json::to_value(&stopped).unwrap()["error"],
        serde_json::json!({"kind": "io", "message": "disk full"})
    );
    assert_eq!(ErrorCode::TooMany.as_str(), "too_many");
    assert_eq!(serde_json::to_value(ErrorCode::TooMany).unwrap(), "too_many");
}

/// The cases shared with `freeCopyName` of the interface.
#[test]
fn shared_copy_name_cases() {
    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        kind: String,
        siblings: Vec<String>,
        keep: bool,
        expected: String,
    }
    let cases: Vec<Case> = serde_json::from_str(include_str!("../../../testdata/copy_name_cases.json")).unwrap();
    assert!(cases.len() > 10);
    for c in cases {
        let kind = if c.kind == "folder" { EntryKind::Folder } else { EntryKind::File };
        let got = free_copy_name(&c.name, kind, c.siblings.iter().map(String::as_str), c.keep);
        assert_eq!(got, c.expected, "{} among {:?}", c.name, c.siblings);
    }
}

/// `run_copy`, what the command runs: one operation at a time, and a refresh
/// once something was created, never for a refusal.
#[test]
fn the_command_holds_the_operation_lock_and_asks_for_a_refresh() {
    let v = Vault::new("cp-command");
    let ops = OperationLock::new();
    let ops_dir = v.dir.path().join("ops");
    let mut refreshed: Vec<String> = Vec::new();
    let mut run = |ops: &OperationLock, name: &str| {
        run_copy(ops, &ops_dir, v.open(), &v.abs("Accueil.md"), &v.abs("03 Vide"), name, &mut |root| {
            // The lock is still held.
            assert_eq!(ops.begin().unwrap_err().code, Some(ErrorCode::Busy));
            refreshed.push(root.to_string());
        })
    };
    let before = v.print();
    let running = ops.begin().unwrap();
    assert_eq!(run(&ops, "a.md").unwrap_err().code, Some(ErrorCode::Busy));
    drop(running);
    assert_eq!(v.print(), before, "busy: nothing created");
    assert!(run(&ops, "a.md").unwrap().complete);
    assert_eq!(run(&ops, "a.md").unwrap_err().code, Some(ErrorCode::Exists));
    drop(ops.begin().expect("released after a success and after a refusal"));
    ops.close();
    assert_eq!(run(&ops, "b.md").unwrap_err().code, Some(ErrorCode::Busy));
    assert_eq!(refreshed, std::slice::from_ref(&v.root));
}

/// A partial copy is a success for the command: the refresh is asked too.
#[cfg(unix)]
#[test]
fn a_partial_copy_asks_for_a_refresh() {
    use std::os::unix::fs::PermissionsExt;
    let v = Vault::with("cp-command-partial", |root| {
        fs::create_dir(root.join("Part")).unwrap();
        fs::write(root.join("Part/a.md"), "a").unwrap();
        fs::write(root.join("Part/b.md"), "b").unwrap();
    });
    let locked = v.path("Part/b.md");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&locked).is_ok() {
        return; // Running as root: the file cannot be made unreadable.
    }
    let ops = OperationLock::new();
    let mut refreshed = 0;
    let result = run_copy(&ops, &v.dir.path().join("ops"), v.open(), &v.abs("Part"), &v.abs("03 Vide"), "Part", &mut |_| {
        refreshed += 1
    });
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!result.unwrap().complete);
    assert_eq!(refreshed, 1);
}
