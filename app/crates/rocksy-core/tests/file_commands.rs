//! Lot E2: what the commands `create_note`, `create_folder`, `reveal_path`
//! and `copy_path` decide, on a real vault folder. The cases of
//! `testdata/file_command_cases.json` are also played against the mock
//! backend of the interface.

mod common;

use common::{fingerprint, TempDir};
use rocksy_core::{
    clipboard_text, create_entry, list_tree, refresh_pass, reveal_target, AccessPolicy, ApiError, BuildOptions,
    CancelToken, ChangedPaths, Created, EntryKind, ErrorCode, ErrorKind, OpenVault, OwnWrites, RefreshOutcome,
    Result, TagIndex, Tree, VaultRef,
};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Cases {
    files: Vec<String>,
    cases: Vec<Case>,
}

#[derive(Deserialize, Debug)]
struct Case {
    command: String,
    at: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    relative: bool,
    expect: String,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("../../../testdata/file_command_cases.json")).unwrap()
}

/// A vault with the files of the case file, plus hidden entries the listing
/// leaves out, next to a folder that is not part of it.
struct Vault {
    dir: TempDir,
    root: String,
    policy: AccessPolicy,
    tree: Tree,
}

impl Vault {
    fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        for rel in &cases().files {
            dir.write(&format!("vault/{rel}"), format!("contenu de {rel}\n"));
        }
        dir.write("vault/.obsidian/app.json", "{}");
        dir.write("Ailleurs/secret.md", "secret");
        let tree = list_tree(&dir.path().join("vault")).unwrap();
        let root = tree.root.clone();
        let policy = AccessPolicy::new(&[VaultRef { path: root.clone(), name: "vault".into() }]);
        Self { dir, root, policy, tree }
    }

    /// Absolute path string, as the page builds it from `Tree.root`.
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
}

fn create(vault: OpenVault<'_>, kind: EntryKind, parent: &str, name: &str) -> Result<Created> {
    create_entry(vault, parent, name, kind)
}

fn outcome<T>(result: &Result<T>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(ApiError { code: Some(code), .. }) => code.as_str().into(),
        Err(e) => format!("{:?}", e.kind),
    }
}

#[test]
fn shared_file_command_cases() {
    for (i, case) in cases().cases.iter().enumerate() {
        let v = Vault::new(&format!("case-{i}"));
        let before = fingerprint(v.dir.path());
        let at = v.abs(&case.at);
        let mut expected = before.clone();
        let got = match case.command.as_str() {
            "create_note" | "create_folder" => {
                let note = case.command == "create_note";
                let kind = if note { EntryKind::File } else { EntryKind::Folder };
                let result = create(v.open(), kind, &at, &case.name);
                if let Ok(created) = &result {
                    let leaf = if note { format!("{}.md", case.name) } else { case.name.clone() };
                    let rel = if case.at.is_empty() { leaf } else { format!("{}/{leaf}", case.at) };
                    assert_eq!(created.entry.path, v.abs(&rel), "{case:?}");
                    let key = format!("vault/{rel}{}", if note { "" } else { "/" });
                    // Exactly the planned entry is new, and it is empty.
                    let after = fingerprint(v.dir.path());
                    let state = after.get(&key).unwrap_or_else(|| panic!("{key} not created: {case:?}"));
                    match state {
                        Some(file) => {
                            assert!(note && file.size == 0, "{case:?}");
                            assert_eq!(created.stamp.size, 0);
                            assert!(created.stamp.mtime_ms > 0);
                        }
                        None => assert!(!note, "{case:?}"),
                    }
                    expected.insert(key.clone(), state.clone());
                }
                outcome(&result)
            }
            "reveal_path" => {
                let result = reveal_target(v.open(), &at);
                if let Ok(path) = &result {
                    assert_eq!(path, &PathBuf::from(&at), "{case:?}");
                }
                outcome(&result)
            }
            "copy_path" => {
                let result = clipboard_text(v.open(), &at, case.relative);
                if let Ok(text) = &result {
                    assert_eq!(text, if case.relative { &case.at } else { &at }, "{case:?}");
                }
                outcome(&result)
            }
            other => panic!("unknown command {other}"),
        };
        assert_eq!(got, case.expect, "{case:?}");
        assert_eq!(fingerprint(v.dir.path()), expected, "{case:?}");
    }
}

/// Every command, on a path it accepts.
fn every_command(vault: OpenVault<'_>, folder: &str) -> [Result<()>; 4] {
    [
        create(vault, EntryKind::File, folder, "x").map(|_| ()),
        create(vault, EntryKind::Folder, folder, "y").map(|_| ()),
        reveal_target(vault, folder).map(|_| ()),
        clipboard_text(vault, folder, false).map(|_| ()),
    ]
}

fn all_refused(vault: OpenVault<'_>, folder: &str, code: ErrorCode) {
    for result in every_command(vault, folder) {
        assert_eq!(result.expect_err("refusal expected").code, Some(code), "{folder}");
    }
}

#[test]
fn only_the_vault_open_in_the_tree_is_reached() {
    let v = Vault::new("open-vault");
    let other = Vault::new("other-vault");
    let before = (fingerprint(v.dir.path()), fingerprint(other.dir.path()));
    let both = AccessPolicy::new(&[
        VaultRef { path: v.root.clone(), name: "a".into() },
        VaultRef { path: other.root.clone(), name: "b".into() },
    ]);
    let open = OpenVault { policy: &both, ..v.open() };
    // Another registered vault, which the page may read and write.
    all_refused(open, &other.abs("Notes"), ErrorCode::Protected);
    // A prefix of the root's name, a relative path, an empty one.
    for path in [format!("{}2", v.root), "Notes".into(), String::new()] {
        all_refused(open, &path, ErrorCode::Protected);
    }
    // No vault open.
    all_refused(OpenVault { root: None, tree: None, ..v.open() }, &v.abs("Notes"), ErrorCode::Protected);
    // The access policy no longer knows the vault (removed meanwhile).
    let none = AccessPolicy::new(&[]);
    all_refused(OpenVault { policy: &none, ..v.open() }, &v.abs("Notes"), ErrorCode::Protected);
    assert_eq!((fingerprint(v.dir.path()), fingerprint(other.dir.path())), before);
}

#[test]
fn a_tree_that_was_not_listed_refuses_every_command() {
    let v = Vault::new("snapshot");
    let before = fingerprint(v.dir.path());
    let snapshot = Tree { root: v.tree.root.clone(), from_snapshot: true, entries: v.tree.entries.clone() };
    let other = Vault::new("snapshot-other");
    for tree in [None, Some(&snapshot), Some(&other.tree)] {
        let open = OpenVault { tree, ..v.open() };
        all_refused(open, &v.abs("Notes"), ErrorCode::IndexNotReady);
    }
    assert_eq!(fingerprint(v.dir.path()), before);
}

#[test]
fn an_entry_gone_since_the_listing_is_not_found() {
    let v = Vault::new("gone");
    fs::remove_dir_all(v.dir.path().join("vault/Notes")).unwrap();
    let before = fingerprint(v.dir.path());
    for result in every_command(v.open(), &v.abs("Notes")) {
        assert_eq!(result.expect_err("refusal expected").kind, ErrorKind::NotFound);
    }
    assert_eq!(fingerprint(v.dir.path()), before);
}

#[test]
fn an_entry_created_since_the_listing_is_never_replaced() {
    let v = Vault::new("late");
    v.dir.write("vault/Notes/Tard.md", "écrit ailleurs");
    let before = fingerprint(v.dir.path());
    for kind in [EntryKind::File, EntryKind::Folder] {
        let name = if kind == EntryKind::File { "TARD" } else { "tard.md" };
        let err = create(v.open(), kind, &v.abs("Notes"), name).unwrap_err();
        assert_eq!((err.kind, err.code), (ErrorKind::Conflict, Some(ErrorCode::Exists)));
    }
    assert_eq!(fingerprint(v.dir.path()), before);
}

/// A folder swapped for a link after the listing.
#[cfg(unix)]
#[test]
fn a_link_put_where_a_listed_folder_was_is_refused() {
    let v = Vault::new("swap");
    fs::remove_dir_all(v.dir.path().join("vault/Notes")).unwrap();
    std::os::unix::fs::symlink(v.dir.path().join("Ailleurs"), v.dir.path().join("vault/Notes")).unwrap();
    let outside = fingerprint(&v.dir.path().join("Ailleurs"));
    all_refused(v.open(), &v.abs("Notes"), ErrorCode::Protected);
    assert_eq!(fingerprint(&v.dir.path().join("Ailleurs")), outside);
}

/// What the shell does after a creation: the listing that follows shows the
/// entry (the tree changed) and the index reads the new note.
#[test]
fn a_created_entry_reaches_the_tree_and_the_index_through_the_listing() {
    let v = Vault::new("listing");
    let data = v.dir.path().join("appdata");
    let root = Path::new(&v.root);
    let index = TagIndex::new();
    let cancel = CancelToken::new();
    index.reconcile(&data, root, BuildOptions::default(), &cancel, |_| {}).unwrap().unwrap();
    let own = OwnWrites::new();
    let mut known = v.tree.clone();
    for (kind, name, rel, reread) in
        [(EntryKind::File, "Neuve", "Neuve.md", 1), (EntryKind::Folder, "Vide", "Vide", 0)]
    {
        let open = OpenVault { tree: Some(&known), ..v.open() };
        let created = create(open, kind, &v.root, name).unwrap();
        own.record(&created.entry.path, created.stamp.size, created.stamp.mtime_ms, true);
        // Even a batch made of this path only is not skipped.
        let changes = ChangedPaths::from_paths(vec![created.entry.path.clone()]);
        let outcome = refresh_pass(&data, root, Some(&known), &changes, &own, &|| false).unwrap();
        let RefreshOutcome::Listed(refresh) = outcome else { panic!("no listing: {outcome:?}") };
        assert!(refresh.changed);
        assert!(refresh.tree.entries.iter().any(|e| e.path == rel && e.is_dir == (reread == 0)));
        let report = index.reconcile_with_tree(&data, &refresh.tree, BuildOptions::default(), &cancel, |_| {});
        assert_eq!(report.unwrap().unwrap().reread, reread, "{rel}");
        known = refresh.tree;
    }
    // The new folder is a destination once listed.
    let open = OpenVault { tree: Some(&known), ..v.open() };
    create(open, EntryKind::File, &v.abs("Vide"), "Dedans").unwrap();
}
