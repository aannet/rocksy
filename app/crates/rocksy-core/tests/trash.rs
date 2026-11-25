//! Lot J, core part: what `delete_info` and `trash_entry` decide, on a real
//! vault folder with a fake trash. No test of this crate can reach a system
//! trash: the `test-trash` feature leaves the real adapter out of the build.

mod common;

use common::{fingerprint, TempDir};
use rocksy_core::{
    delete_info, list_tree, trash_entry, AccessPolicy, ApiError, BuildOptions, CancelToken, DeleteInfo, ErrorCode,
    ErrorKind, FakeTrash, NoTrash, OpenVault, Result, TagIndex, Tombstones, Trash, Tree, VaultRef,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A vault (`vault/`) and room outside it.
struct Vault {
    dir: TempDir,
    root: String,
    policy: AccessPolicy,
    tree: Tree,
}

impl Vault {
    fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        for (rel, text) in [
            ("Accueil.md", "[[Cible]] [[Dossier/Dedans]] ![[photo.png]] [[Absente]]\n"),
            ("Notes/Autre.md", "[x](../Dossier/Sous/Fond.md) [[Dedans]] [[Dedans]]\n"),
            ("Cible.md", "[[Cible]]\n"),
            ("Dossier/Dedans.md", "[[Fond]] [[Accueil]]\n"),
            ("Dossier/Sous/Fond.md", "fond\n"),
            ("Dossier/Sous/photo.png", "png"),
            ("Dossier/.cache/etat", "caché"),
            ("Dossier2/Voisine.md", "voisine\n"),
            ("Carte.canvas", "{}"),
            ("Coffre/sub/.obsidian/app.json", "{}"),
            (".obsidian/app.json", "{}"),
        ] {
            dir.write(&format!("vault/{rel}"), text);
        }
        dir.write("Ailleurs/secret.md", "secret");
        let tree = list_tree(&dir.path().join("vault")).unwrap();
        let root = tree.root.clone();
        let policy = AccessPolicy::new(&[VaultRef { path: root.clone(), name: "vault".into() }]);
        Self { dir, root, policy, tree }
    }

    fn abs(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.root.clone()
        } else {
            rocksy_core::paths::join_rel(&self.root, rel)
        }
    }

    fn open(&self) -> OpenVault<'_> {
        OpenVault { policy: &self.policy, root: Some(&self.root), tree: Some(&self.tree) }
    }

    fn bin(&self) -> FakeTrash {
        FakeTrash::new(&self.dir.path().join("bin"))
    }

    fn index(&self) -> TagIndex {
        let index = TagIndex::new();
        let data = self.dir.path().join("appdata");
        index
            .reconcile(&data, Path::new(&self.root), BuildOptions::default(), &CancelToken::new(), |_| {})
            .unwrap()
            .unwrap();
        index
    }

    fn delete(&self, rel: &str, trash: &dyn Trash, tombstones: &Tombstones) -> Result<rocksy_core::Trashed> {
        trash_entry(self.open(), &self.abs(rel), trash, tombstones, &|_| false)
    }
}

fn info(is_dir: bool, files: u64, folders: u64, backlinks: Option<u64>) -> DeleteInfo {
    DeleteInfo { is_dir, files, folders, backlinks }
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> Option<ErrorCode> {
    result.expect_err("refusal expected").code
}

#[test]
fn delete_info_counts_the_listed_item_and_the_links_into_it() {
    let v = Vault::new("info");
    let index = v.index();
    // The vault only: the open index locks files of the data folder.
    let before = fingerprint(&v.dir.path().join("vault"));
    let of = |rel: &str, index: Option<&TagIndex>| delete_info(v.open(), &v.abs(rel), index).unwrap();
    // Two files and a picture; the dot folder is not listed. From outside:
    // `[[Dossier/Dedans]]`, `![[photo.png]]`, `[x](...Fond.md)`, two
    // `[[Dedans]]`; the link between two notes of the folder does not count.
    assert_eq!(of("Dossier", Some(&index)), info(true, 3, 1, Some(5)));
    assert_eq!(of("Dossier/Dedans.md", Some(&index)), info(false, 1, 0, Some(3)));
    // A note that links to itself does not count.
    assert_eq!(of("Cible.md", Some(&index)), info(false, 1, 0, Some(1)));
    assert_eq!(of("Dossier/Sous/photo.png", Some(&index)), info(false, 1, 0, Some(1)));
    assert_eq!(of("Dossier2", Some(&index)), info(true, 1, 0, Some(0)));
    // No index, or one that holds no vault or another one: unknown.
    assert_eq!(of("Dossier", None), info(true, 3, 1, None));
    assert_eq!(of("Dossier", Some(&TagIndex::new())), info(true, 3, 1, None));
    let other = Vault::new("info-other");
    assert_eq!(of("Dossier", Some(&other.index())), info(true, 3, 1, None));
    assert_eq!(
        serde_json::to_value(of("Cible.md", None)).unwrap(),
        serde_json::json!({"isDir": false, "files": 1, "folders": 0, "backlinks": null})
    );
    assert_eq!(fingerprint(&v.dir.path().join("vault")), before);
}

#[test]
fn a_trashed_file_or_folder_leaves_whole_and_is_tombstoned() {
    let v = Vault::new("moves");
    let bin = v.bin();
    let tombstones = Tombstones::new();

    let note = v.delete("Cible.md", &bin, &tombstones).unwrap();
    assert_eq!((note.path, note.is_dir), (PathBuf::from(v.abs("Cible.md")), false));
    assert_eq!(note.files, [PathBuf::from(v.abs("Cible.md"))]);
    assert!(tombstones.contains(&v.abs("Cible.md")));
    assert_eq!(tombstones.len(), 1);

    let folder = v.delete("Dossier", &bin, &tombstones).unwrap();
    assert!(folder.is_dir);
    let inside = ["Dossier/.cache/etat", "Dossier/Dedans.md", "Dossier/Sous/Fond.md", "Dossier/Sous/photo.png"];
    let mut files = folder.files.clone();
    files.sort();
    assert_eq!(files, inside.map(|rel| PathBuf::from(v.abs(rel))));
    for rel in inside {
        assert!(tombstones.contains(&v.abs(rel)), "{rel}");
    }
    assert_eq!(tombstones.len(), 5);
    assert_eq!(fs::read(v.dir.path().join("bin/1/Dossier/.cache/etat")).unwrap(), "caché".as_bytes());
    assert_eq!(bin.asked(), [PathBuf::from(v.abs("Cible.md")), PathBuf::from(v.abs("Dossier"))]);
    // A canvas goes as a whole file.
    v.delete("Carte.canvas", &bin, &tombstones).unwrap();
}

#[test]
fn open_documents_keep_their_tombstone_longest() {
    let v = Vault::new("open-last");
    let tombstones = Tombstones::with_limits(Duration::from_secs(60), 1);
    let open = PathBuf::from(v.abs("Dossier/Dedans.md"));
    trash_entry(v.open(), &v.abs("Dossier"), &v.bin(), &tombstones, &|path| path == open).unwrap();
    assert_eq!(tombstones.len(), 1);
    assert!(tombstones.contains(open.to_str().unwrap()));
}

#[test]
fn an_unavailable_trash_leaves_the_item_byte_identical() {
    let v = Vault::new("unavailable");
    let before = fingerprint(v.dir.path());
    let refusing = v.bin();
    refusing.refuse(true);
    let tombstones = Tombstones::new();
    for trash in [&NoTrash as &dyn Trash, &refusing] {
        for rel in ["Cible.md", "Dossier"] {
            let err = v.delete(rel, trash, &tombstones).unwrap_err();
            assert_eq!((err.kind, err.code), (ErrorKind::Io, Some(ErrorCode::TrashUnavailable)));
        }
    }
    assert!(tombstones.is_empty());
    assert_eq!(fingerprint(v.dir.path()), before);
}

/// Every refusal happens before the trash is asked.
fn assert_refused(v: &Vault, open: OpenVault<'_>, path: &str, expected: ErrorCode) {
    let bin = v.bin();
    let tombstones = Tombstones::new();
    let got = code(trash_entry(open, path, &bin, &tombstones, &|_| false));
    assert_eq!(got, Some(expected), "{path}");
    assert_eq!(code(delete_info(open, path, None)), Some(expected), "{path}");
    assert!(bin.asked().is_empty(), "{path}");
    assert!(tombstones.is_empty());
}

#[test]
fn protected_items_never_reach_the_trash() {
    let v = Vault::new("protected");
    let before = fingerprint(v.dir.path());
    let outside = v.dir.path().join("Ailleurs/secret.md");
    for path in [
        v.abs(""),
        v.abs(".obsidian"),
        v.abs(".obsidian/app.json"),
        v.abs("Dossier/.cache"),
        v.abs("Dossier/.cache/etat"),
        // A folder holding a vault configuration, at any depth.
        v.abs("Coffre"),
        v.abs("Coffre/sub"),
        v.abs("Dossier/../Cible.md"),
        v.abs("Pas listée.md"),
        format!("{}/", v.abs("Dossier")),
        outside.to_str().unwrap().to_string(),
        "Cible.md".to_string(),
        String::new(),
    ] {
        assert_refused(&v, v.open(), &path, ErrorCode::Protected);
    }
    assert_refused(&v, OpenVault { root: None, tree: None, ..v.open() }, &v.abs("Cible.md"), ErrorCode::Protected);
    let none = AccessPolicy::new(&[]);
    assert_refused(&v, OpenVault { policy: &none, ..v.open() }, &v.abs("Cible.md"), ErrorCode::Protected);
    let snapshot = Tree { root: v.tree.root.clone(), from_snapshot: true, entries: v.tree.entries.clone() };
    for tree in [None, Some(&snapshot)] {
        assert_refused(&v, OpenVault { tree, ..v.open() }, &v.abs("Cible.md"), ErrorCode::IndexNotReady);
    }
    assert_eq!(fingerprint(v.dir.path()), before);
}

#[test]
fn an_item_gone_since_the_listing_is_not_found() {
    let v = Vault::new("gone");
    fs::rename(v.dir.path().join("vault/Cible.md"), v.dir.path().join("parti.md")).unwrap();
    let bin = v.bin();
    let err = v.delete("Cible.md", &bin, &Tombstones::new()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(bin.asked().is_empty());
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[cfg(windows)]
fn link(target: &Path, at: &Path) {
    // `mklink` reads a `/` as the start of an option.
    let at: PathBuf = at.components().collect();
    let done = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(at).arg(target).output().unwrap();
    assert!(done.status.success(), "mklink: {done:?}");
}

#[test]
fn links_and_folders_holding_links_never_reach_the_trash() {
    let mut v = Vault::new("links");
    let outside = v.dir.path().join("Ailleurs");
    link(&outside, &v.dir.path().join("vault/Dossier/Sous/lien"));
    link(&outside, &v.dir.path().join("vault/Dossier2/.lien"));
    link(&outside, &v.dir.path().join("vault/Lien"));
    v.tree = list_tree(&v.dir.path().join("vault")).unwrap();
    let before = fingerprint(&outside);
    for rel in ["Dossier", "Dossier/Sous", "Dossier2", "Lien", "Lien/secret.md"] {
        assert_refused(&v, v.open(), &v.abs(rel), ErrorCode::Protected);
    }
    // Swapped in after the listing, where a listed folder was.
    fs::rename(v.dir.path().join("vault/Notes"), v.dir.path().join("Notes")).unwrap();
    link(&outside, &v.dir.path().join("vault/Notes"));
    for rel in ["Notes", "Notes/Autre.md"] {
        assert_refused(&v, v.open(), &v.abs(rel), ErrorCode::Protected);
    }
    assert_eq!(fingerprint(&outside), before);
}

/// A trash that does something else than it says. It only renames: `leave`
/// lists what it takes out of the vault, into `away`.
struct Liar<'a> {
    away: &'a Path,
    leave: Vec<PathBuf>,
    answer: Result<()>,
}

impl Trash for Liar<'_> {
    fn trash(&self, _: &Path) -> Result<()> {
        fs::create_dir_all(self.away).unwrap();
        for (n, path) in self.leave.iter().enumerate() {
            fs::rename(path, self.away.join(n.to_string())).unwrap();
        }
        self.answer.clone()
    }
}

fn unavailable() -> ApiError {
    ApiError::io("says it stayed").with_code(ErrorCode::TrashUnavailable)
}

/// (item; what leaves, relative to the vault; answer; expected code; whether
/// the message says it may be lost)
type Lie = (&'static str, &'static [&'static str], Result<()>, Option<ErrorCode>, bool);

#[test]
fn the_disk_has_the_last_word_over_the_answer_of_the_trash() {
    let cases: [Lie; 6] = [
        // "Done" with the item still there.
        ("Dossier", &[], Ok(()), Some(ErrorCode::TrashUnavailable), false),
        // "Done" with part of it still there.
        ("Dossier", &["Dossier/Dedans.md"], Ok(()), None, true),
        // "Still there" with the item gone, wholly or partly.
        ("Dossier", &["Dossier"], Err(unavailable()), None, true),
        ("Cible.md", &["Cible.md"], Err(unavailable()), None, true),
        ("Dossier", &["Dossier/Sous"], Err(unavailable()), None, true),
        // An error that already says it left is passed on.
        ("Dossier", &["Dossier/Dedans.md"], Err(ApiError::io("part of it")), None, false),
    ];
    for (n, (rel, leave, answer, expected, may_be_lost)) in cases.into_iter().enumerate() {
        let v = Vault::new("liar");
        let away = v.dir.path().join("away");
        let liar = Liar { away: &away, leave: leave.iter().map(|l| PathBuf::from(v.abs(l))).collect(), answer };
        let tombstones = Tombstones::new();
        let err = v.delete(rel, &liar, &tombstones).expect_err("never a success");
        assert_eq!((err.kind, err.code), (ErrorKind::Io, expected), "case {n}: {err}");
        assert_eq!(err.message.contains("may have been deleted permanently"), may_be_lost, "case {n}: {err}");
        // Exactly what is gone is tombstoned.
        let gone: &[&str] = match n {
            0 => &[],
            1 | 5 => &["Dossier/Dedans.md"],
            2 => &["Dossier/.cache/etat", "Dossier/Dedans.md", "Dossier/Sous/Fond.md", "Dossier/Sous/photo.png"],
            3 => &["Cible.md"],
            _ => &["Dossier/Sous/Fond.md", "Dossier/Sous/photo.png"],
        };
        assert_eq!(tombstones.len(), gone.len(), "case {n}");
        for rel in gone {
            assert!(tombstones.contains(&v.abs(rel)), "case {n}: {rel}");
        }
    }
}

/// The sources of a delete, as text.
const DELETE_SOURCES: [(&str, &str); 5] = [
    ("delete.rs", include_str!("../src/fsops/delete.rs")),
    ("trash/mod.rs", include_str!("../src/fsops/trash/mod.rs")),
    ("trash/fake.rs", include_str!("../src/fsops/trash/fake.rs")),
    ("trash/outcome.rs", include_str!("../src/fsops/trash/outcome.rs")),
    ("trash/windows.rs", include_str!("../src/fsops/trash/windows.rs")),
];

/// TR-1: nothing a delete runs can remove an item for good.
#[test]
fn no_source_of_a_delete_holds_a_permanent_deletion() {
    for (name, text) in DELETE_SOURCES {
        // The unit tests of a file may clean up; what the app runs may not.
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
        for word in [
            "remove_file",
            "remove_dir",
            "DeleteFile",
            "RemoveDirectory",
            "SHFileOperation",
            "FOF_WANTNUKEWARNING",
            "FOF_ALLOWUNDO",
            "FOF_NO_UI",
        ] {
            assert!(!code.contains(word), "{name}: {word}");
        }
        let shell_deletes = code.matches(".DeleteItem(").count() + code.matches(".DeleteItems(").count();
        assert_eq!(shell_deletes, usize::from(name == "trash/windows.rs"), "{name}");
    }
}

/// TR-9, as far as a source can show it: the apartment, the exact flags, the
/// guard attached before anything is queued, and the adapter left out of every
/// test build.
#[test]
fn the_windows_adapter_is_built_as_specified() {
    let adapter: String = DELETE_SOURCES[4].1.split_whitespace().collect();
    assert!(adapter.contains(
        "SetOperationFlags(FOFX_RECYCLEONDELETE|FOFX_ADDUNDORECORD|FOFX_EARLYFAILURE|FOF_NOERRORUI\
         |FOF_SILENT|FOF_NOCONFIRMATION,)?;"
    ));
    assert_eq!(adapter.matches("SetOperationFlags(").count(), 1);
    assert!(adapter.contains("CoInitializeEx(None,COINIT_APARTMENTTHREADED"));
    assert!(adapter.contains("std::thread::Builder::new()"));
    let steps = [
        "query_recycle_bin(&wide)?;",
        "SetOperationFlags(",
        "operation.Advise(&sink)?;",
        "operation.DeleteItem(&item,None)?;",
        "operation.PerformOperations()",
    ];
    let at: Vec<_> = steps.iter().map(|step| adapter.find(step).expect(step)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");

    let module: String = DELETE_SOURCES[1].1.split_whitespace().collect();
    let gate = "#[cfg(all(windows,not(test),not(feature=\"test-trash\")))]";
    assert!(module.contains(&format!("{gate}modwindows;")));
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("rocksy-core = { path = \".\", features = [\"test-trash\"] }"));
}
