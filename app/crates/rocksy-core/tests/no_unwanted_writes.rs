//! F7: the core never writes to a vault on its own. Opening the tree,
//! reconciling, indexing tags, reading files and managing the registry must
//! leave every byte and every modification time of the vault untouched, and
//! create nothing in it. The only writes are `save_file` on the file asked
//! for and the file operations, each of which changes only what it plans.
//! The only deletion is that of Rocksy's own orphaned temporary files
//! (`.<name>.rocksy-tmp`, older than an hour) when a vault is opened.

mod common;

use common::{fingerprint, make_vault, TempDir};
use rocksy_core::{
    add_vault, clean_vault_temp_files, clipboard_text, create_entry, file_tags, list_tree, list_vaults,
    load_session, open_tree, purge_vault_data, read_file, reconcile_tree, refresh_pass, remove_vault, reveal_target,
    save_file, save_session, trash_entry, vault_for_path, AccessPolicy, BuildOptions, CancelToken, ChangedPaths, EntryKind,
    ErrorKind, FakeTrash, OpenVault, OwnWrites, Session, TagIndex, Tombstones,
};
use std::fs;
use std::time::{Duration, SystemTime};

#[test]
fn opening_reconciling_and_indexing_do_not_touch_the_vault() {
    let dir = TempDir::new("f7");
    let vault = make_vault(&dir, "vault");
    let data = dir.path().join("appdata");
    let before = fingerprint(&vault);
    assert!(before.len() > 20);

    // Registry.
    add_vault(&data, &vault).unwrap();
    assert_eq!(list_vaults(&data).len(), 1);
    assert!(vault_for_path(&data, &vault.join("Accueil.md")).is_some());

    // Tree: first open (listing + snapshot), second open (snapshot), reconcile.
    let first = open_tree(&data, &vault).unwrap();
    assert!(!first.from_snapshot);
    assert!(first.entries.iter().all(|e| !e.path.split('/').any(|c| c.starts_with('.'))));
    let second = open_tree(&data, &vault).unwrap();
    assert!(second.from_snapshot);
    assert!(!reconcile_tree(&data, &vault, |_| panic!("nothing changed")).unwrap());
    // The refresh pass of the worker, and the cleanup of orphaned temporary
    // files run at opening: a vault without such files loses nothing.
    refresh_pass(&data, &vault, Some(&first), &ChangedPaths::unknown(), &OwnWrites::new(), &|| false).unwrap();
    assert_eq!(clean_vault_temp_files(&first, SystemTime::now(), &|| false), 0);
    assert_eq!(clean_vault_temp_files(&first, SystemTime::now() + Duration::from_secs(10 * 365 * 86_400), &|| false), 0);

    // Tag index: build, query, update in memory.
    let index = TagIndex::new();
    let ready = index.build(&vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    assert_eq!(ready.files, 6);
    assert_eq!(index.stats().skipped, 1, "the Latin-1 file is skipped, not converted");
    let tags = index.tags_list("");
    assert!(tags.iter().any(|t| t.tag == "projet" && t.count == 1));
    assert!(tags.iter().any(|t| t.tag == "été"));
    assert!(!tags.iter().any(|t| ["canvas", "corbeille", "not-a-tag"].contains(&t.tag.as_str())));
    for t in &tags {
        assert_eq!(index.tag_fragments(&t.tag, None).len() as u32, t.count);
    }
    index.update_file(&vault.join("Accueil.md"), "#modifie en memoire\n");

    // Reading files, including the ones that must fail.
    for entry in &first.entries {
        if !entry.is_dir {
            let _ = read_file(&vault.join(&entry.path));
        }
    }
    assert_eq!(read_file(&vault.join("02 Perso/latin1.md")).unwrap_err().kind, ErrorKind::NotUtf8);
    let journal = read_file(&vault.join("01 Travail/Journal.md")).unwrap();
    assert!(journal.text.starts_with('\u{feff}') && journal.text.contains("\r\n"));
    file_tags(&journal.path, &journal.text);

    // Session, then removal from the registry.
    save_session(&data, &Session { active_vault: Some(first.root.clone()), tabs: vec![journal.path.clone()], active_tab: Some(journal.path) }).unwrap();
    assert!(load_session(&data).is_some());

    // Refused writes.
    for rel in [".obsidian/app.json", ".obsidian/nouveau.json", "Tableau.canvas", "Nouveau.canvas", ".obsidian/plugins/demo/data.json"] {
        assert_eq!(save_file(&vault.join(rel), "x", None).unwrap_err().kind, ErrorKind::Invalid, "{rel}");
    }
    remove_vault(&data, &vault).unwrap();
    // Removing a vault purges what was derived from it, in the data directory only.
    assert!(data.join("trees").read_dir().unwrap().next().is_some());
    purge_vault_data(&data, &vault).unwrap();
    assert!(data.join("trees").read_dir().unwrap().next().is_none());
    let _ = open_tree(&data, &vault).unwrap();

    // Nothing created, removed, modified or even re-timestamped.
    let after = fingerprint(&vault);
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    assert_eq!(after, before);

    // Rocksy's own data is in the data directory only.
    let data_files = fingerprint(&data);
    let names: Vec<&str> = data_files.keys().map(String::as_str).collect();
    assert_eq!(names.len(), 4, "{names:?}");
    assert!(names.contains(&"vaults.json") && names.contains(&"session.json") && names.contains(&"trees/"));
    assert!(names.iter().any(|n| n.starts_with("trees/") && n.ends_with(".tree")));
}

#[test]
fn save_changes_only_the_saved_file() {
    let dir = TempDir::new("f7-save");
    let vault = make_vault(&dir, "vault");
    let before = fingerprint(&vault);

    let target = vault.join("01 Travail/Journal.md");
    let original = read_file(&target).unwrap();
    let edited = format!("{}- mardi #journal/2026\r\n", original.text);
    let saved = save_file(&target, &edited, Some(original.mtime_ms)).unwrap();
    assert_eq!(saved.size, edited.len() as u64);

    let after = fingerprint(&vault);
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>(), "no file created (no leftover temporary)");
    for (path, state) in &after {
        if path == "01 Travail/Journal.md" {
            assert_ne!(state, &before[path]);
        } else if !path.ends_with('/') {
            assert_eq!(state, &before[path], "{path}");
        }
    }
    // Byte-order mark and CRLF survive the round trip untouched.
    let bytes = fs::read(&target).unwrap();
    assert_eq!(bytes, edited.as_bytes());
    assert!(bytes.starts_with(b"\xEF\xBB\xBF# Journal\r\n"));

    // Saving the same text back restores the exact original bytes.
    save_file(&target, &original.text, Some(saved.mtime_ms)).unwrap();
    assert_eq!(fingerprint(&vault)["01 Travail/Journal.md"].as_ref().unwrap().hash, before["01 Travail/Journal.md"].as_ref().unwrap().hash);
}

#[test]
fn a_file_outside_any_vault_gets_nothing_created_next_to_it() {
    let dir = TempDir::new("f7-loose");
    // A folder that looks like an Obsidian vault but is not registered.
    let folder = make_vault(&dir, "not-registered");
    let data = dir.path().join("appdata");
    let note = folder.join("Accueil.md");
    let before = fingerprint(&folder);

    assert!(vault_for_path(&data, &note).is_none(), "unregistered folder: isolated file");
    let content = read_file(&note).unwrap();
    let fragments = file_tags(&content.path, &content.text);
    assert_eq!(fragments.iter().map(|f| f.tag.as_str()).collect::<Vec<_>>(), ["accueil", "projet/rocksy", "demo"]);
    // An index that was never built accepts in-memory updates without touching the disk.
    let index = TagIndex::new();
    index.update_file(&note, &content.text);
    assert_eq!(index.tags_list("demo").len(), 1);

    assert_eq!(fingerprint(&folder), before);
    assert!(!data.exists(), "nothing persisted just for reading a loose file");

    // A file inside an unregistered `.obsidian` folder opens like any other.
    let inner = read_file(&folder.join(".obsidian/app.json")).unwrap();
    assert_eq!(inner.text, "{\"promptDelete\":false}");
    assert_eq!(fingerprint(&folder), before);
}

#[test]
fn persisting_and_reconciling_tags_do_not_touch_the_vault() {
    let dir = TempDir::new("f7-persist");
    let vault = make_vault(&dir, "vault");
    let data = dir.path().join("appdata");
    let before = fingerprint(&vault);

    // First session: full build through reconcile, in-memory edits, save.
    let index = TagIndex::new();
    let report = index.reconcile(&data, &vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    assert_eq!((report.files, report.reread, report.persisted), (6, 6, true));
    index.update_file(&vault.join("Accueil.md"), "#modifie en memoire\n");
    index.update_file_with_meta(&vault.join("02 Perso/vide.md"), "#autre\n", 7, 1);
    index.remove_file(&vault.join("02 Perso/Recettes.md"));
    assert!(index.save(&data).unwrap());

    // Second session: load, reconcile (re-reads what the edits made stale), save.
    let session = TagIndex::new();
    assert!(session.load_persisted(&data, &vault).is_some());
    let report = session.reconcile(&data, &vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    assert_eq!((report.files, report.reread, report.removed), (6, 3, 0));
    assert!(!session.save(&data).unwrap());
    // Cancelled reconcile and clear.
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(session.reconcile(&data, &vault, BuildOptions::default(), &cancel, |_| {}).unwrap().is_none());
    session.clear();

    assert_eq!(fingerprint(&vault), before, "vault untouched, nothing created in it");

    // The persisted index and the full-text index (which hold text of the
    // notes) are in the data directory only. Both indexes are closed first:
    // on Windows the full-text index keeps its lock file open.
    drop(session);
    drop(index);
    let data_files = fingerprint(&data);
    let names: Vec<&str> = data_files.keys().map(String::as_str).collect();
    assert!(names.iter().all(|n| n.starts_with("tags/") || n.starts_with("search/")), "{names:?}");
    assert_eq!(names.iter().filter(|n| n.ends_with(".tags")).count(), 1);
    assert!(names.iter().any(|n| n.starts_with("search/") && n.ends_with("meta.json")));
}

#[test]
fn a_rename_changes_only_the_item_and_the_planned_notes_and_undo_restores_them() {
    use rocksy_core::moves::{apply, plan_move, undo, MoveRequest, NoHooks, OPS_DIR};
    use rocksy_core::paths::join_rel;
    let dir = TempDir::new("f7-move");
    let vault = make_vault(&dir, "vault");
    dir.write("vault/01 Travail/Liens.md", "\u{feff}[[Accueil]]\r\n[a](../Accueil.md) #lien\r\n");
    let data = dir.path().join("appdata");
    let index = TagIndex::new();
    index.build(&vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    let tree = list_tree(&vault).unwrap();
    let guard = rocksy_core::VaultGuard::new(&tree.root, &tree).unwrap();
    let before = fingerprint(&vault);

    let req = MoveRequest { source: join_rel(&tree.root, "Accueil.md"), dest_parent: tree.root.clone(), name: "Maison.md".into() };
    let plan = plan_move(&index, &guard, &req).unwrap();
    assert_eq!(fingerprint(&vault), before, "a plan writes nothing");
    let out = apply(plan, &index, &guard, &data.join(OPS_DIR), &mut NoHooks).unwrap();
    assert_eq!(out.edited.len(), 1);

    let after = fingerprint(&vault);
    let mut expected = before.clone();
    let moved = expected.remove("Accueil.md").unwrap();
    expected.insert("Maison.md".into(), moved);
    assert_eq!(after.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
    for (path, state) in &after {
        if path == "01 Travail/Liens.md" {
            assert_eq!(fs::read(vault.join(path)).unwrap(), "\u{feff}[[Maison]]\r\n[a](../Maison.md) #lien\r\n".as_bytes());
        } else {
            assert_eq!(state, &expected[path], "{path}");
        }
    }
    // Rocksy's journal is in the data folder.
    assert!(fingerprint(&data).keys().all(|k| k.starts_with("ops/")));

    let guard = rocksy_core::VaultGuard::new(&tree.root, &list_tree(&vault).unwrap()).unwrap();
    undo(&data.join(OPS_DIR), &guard, &mut NoHooks).unwrap();
    let restored = fingerprint(&vault);
    assert_eq!(restored.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    for (path, state) in &restored {
        let (now, then) = (state.as_ref().map(|s| (s.hash, s.size)), before[path].as_ref().map(|s| (s.hash, s.size)));
        assert_eq!(now, then, "{path}");
        if path != "01 Travail/Liens.md" {
            assert_eq!(state, &before[path], "{path}: not even re-timestamped");
        }
    }
}

#[test]
fn opening_a_vault_removes_only_rocksys_old_temporary_files() {
    let dir = TempDir::new("f7-tmp");
    let vault = make_vault(&dir, "vault");
    let age = |path: &std::path::Path, secs: u64| {
        fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
    };
    // Leftovers of a killed process, next to a note and in a sub-folder...
    let orphan_a = dir.write("vault/.Accueil.md.4242-3.rocksy-tmp", "half-written");
    let orphan_b = dir.write("vault/01 Travail/.Journal.md.4242-9.rocksy-tmp", "half-written");
    age(&orphan_a, 2 * 3600);
    age(&orphan_b, 30 * 86_400);
    // ...and everything that looks close but must stay.
    let recent = dir.write("vault/.Accueil.md.4242-4.rocksy-tmp", "being written right now");
    let in_obsidian = dir.write("vault/.obsidian/.app.json.1-1.rocksy-tmp", "hidden folder: never visited");
    let foreign = dir.write("vault/01 Travail/.~lock.Journal.md#", "another tool");
    let visible = dir.write("vault/01 Travail/notes.rocksy-tmp", "a user file with our suffix but no dot");
    for path in [&in_obsidian, &foreign, &visible] {
        age(path, 30 * 86_400);
    }
    let mut expected = fingerprint(&vault);
    assert!(expected.remove(".Accueil.md.4242-3.rocksy-tmp").is_some());
    assert!(expected.remove("01 Travail/.Journal.md.4242-9.rocksy-tmp").is_some());

    let tree = list_tree(&vault).unwrap();
    assert_eq!(clean_vault_temp_files(&tree, SystemTime::now(), &|| false), 2);

    // Exactly the two orphans are gone; every other byte, name and
    // modification time of a file is as before (the two folders that lost
    // an entry got a new modification time, which is not part of a
    // fingerprint).
    assert_eq!(fingerprint(&vault), expected);
    assert!(recent.exists());
}

/// One test per command of the file operations: the whole difference between
/// before and after is the planned entry.
fn fingerprint_of_a_command(label: &str, run: impl Fn(OpenVault<'_>, &str)) -> (Vec<String>, TempDir) {
    let dir = TempDir::new(label);
    make_vault(&dir, "vault");
    let tree = list_tree(&dir.path().join("vault")).unwrap();
    let vaults = [rocksy_core::VaultRef { path: tree.root.clone(), name: "vault".into() }];
    let policy = AccessPolicy::new(&vaults);
    let before = fingerprint(dir.path());
    run(OpenVault { policy: &policy, root: Some(&tree.root), tree: Some(&tree) }, &tree.root);
    let after = fingerprint(dir.path());
    for (path, state) in &before {
        assert_eq!(after.get(path), Some(state), "{path} changed or disappeared");
    }
    let added = after.keys().filter(|k| !before.contains_key(*k)).cloned().collect();
    (added, dir)
}

#[test]
fn create_note_adds_one_empty_note_and_nothing_else() {
    let (added, dir) = fingerprint_of_a_command("f7-note", |vault, root| {
        let parent = rocksy_core::paths::join_rel(root, "01 Travail");
        create_entry(vault, &parent, "Neuve", EntryKind::File).unwrap();
    });
    assert_eq!(added, ["vault/01 Travail/Neuve.md"]);
    assert_eq!(fs::read(dir.path().join("vault/01 Travail/Neuve.md")).unwrap(), b"");
}

#[test]
fn create_folder_adds_one_empty_folder_and_nothing_else() {
    let (added, _dir) = fingerprint_of_a_command("f7-folder", |vault, root| {
        create_entry(vault, root, "Neuf", EntryKind::Folder).unwrap();
    });
    assert_eq!(added, ["vault/Neuf/"]);
}

#[test]
fn reveal_path_writes_nothing() {
    let (added, _dir) = fingerprint_of_a_command("f7-reveal", |vault, root| {
        reveal_target(vault, root).unwrap();
        reveal_target(vault, &rocksy_core::paths::join_rel(root, "Accueil.md")).unwrap();
    });
    assert!(added.is_empty(), "{added:?}");
}

#[test]
fn copy_path_writes_nothing() {
    let (added, _dir) = fingerprint_of_a_command("f7-copy-path", |vault, root| {
        clipboard_text(vault, root, false).unwrap();
        clipboard_text(vault, &rocksy_core::paths::join_rel(root, "Accueil.md"), true).unwrap();
    });
    assert!(added.is_empty(), "{added:?}");
}

#[test]
fn copy_entry_adds_only_the_copy() {
    use rocksy_core::paths::join_rel;
    let (added, dir) = fingerprint_of_a_command("f7-copy-entry", |vault, root| {
        // A duplicate of a note, and a folder copied into another one.
        let folder = join_rel(root, "01 Travail");
        rocksy_core::copy_entry(vault, &join_rel(&folder, "Journal.md"), &folder, "Journal 1.md").unwrap();
        let result = rocksy_core::copy_entry(vault, &folder, &join_rel(root, "03 Vide"), "01 Travail").unwrap();
        assert!(result.complete, "{result:?}");
    });
    assert_eq!(
        added,
        [
            "vault/01 Travail/Journal 1.md",
            "vault/03 Vide/01 Travail/",
            "vault/03 Vide/01 Travail/Journal 1.md",
            "vault/03 Vide/01 Travail/Journal.md",
            "vault/03 Vide/01 Travail/Reunions/",
            "vault/03 Vide/01 Travail/Reunions/Point.md",
        ]
    );
    // The folder copy takes what is on disk, the duplicate made since the
    // listing included. Every copy has the bytes of the note.
    let source = fs::read(dir.path().join("vault/01 Travail/Journal.md")).unwrap();
    for copy in ["01 Travail/Journal 1.md", "03 Vide/01 Travail/Journal.md", "03 Vide/01 Travail/Journal 1.md"] {
        assert_eq!(fs::read(dir.path().join("vault").join(copy)).unwrap(), source, "{copy}");
    }
}

#[test]
fn trash_entry_takes_the_confirmed_item_out_of_the_vault_and_nothing_else() {
    for (label, item) in [("f7-trash-note", "Accueil.md"), ("f7-trash-folder", "01 Travail")] {
        let dir = TempDir::new(label);
        make_vault(&dir, "vault");
        let tree = list_tree(&dir.path().join("vault")).unwrap();
        let vaults = [rocksy_core::VaultRef { path: tree.root.clone(), name: "vault".into() }];
        let policy = AccessPolicy::new(&vaults);
        let open = OpenVault { policy: &policy, root: Some(&tree.root), tree: Some(&tree) };
        let before = fingerprint(dir.path());
        let bin = FakeTrash::new(&dir.path().join("bin"));
        let path = rocksy_core::paths::join_rel(&tree.root, item);
        trash_entry(open, &path, &bin, &Tombstones::new(), &|_| false).unwrap();

        // The item is in the fake trash, byte for byte; the rest is untouched.
        let moved = |key: &str| {
            key.strip_prefix(&format!("vault/{item}"))
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
                .map(|rest| format!("bin/0/{item}{rest}"))
        };
        let mut expected: std::collections::BTreeMap<_, _> =
            before.into_iter().map(|(key, state)| (moved(&key).unwrap_or(key), state)).collect();
        expected.insert("bin/".into(), None);
        expected.insert("bin/0/".into(), None);
        assert_eq!(fingerprint(dir.path()), expected, "{item}");
    }
}
