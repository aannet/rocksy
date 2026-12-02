//! JSON shapes of the contract and an end-to-end pass through the public API,
//! plus the `rocksy-cli` binary.

mod common;

use common::{make_vault, TempDir};
use rocksy_core::{
    add_vault, open_tree, read_file, reconcile_tree, save_file, ApiError, BuildOptions, ErrorCode,
    CancelToken, ErrorKind, TagIndex, TagsProgress, TagsReady, VaultRef,
};
use serde_json::{json, Value};
use std::process::Command;
use std::sync::{mpsc, Arc};

#[test]
fn error_and_payload_json_shapes() {
    for (kind, name) in [
        (ErrorKind::NotFound, "not_found"),
        (ErrorKind::NotUtf8, "not_utf8"),
        (ErrorKind::Conflict, "conflict"),
        (ErrorKind::Io, "io"),
        (ErrorKind::Invalid, "invalid"),
    ] {
        let value = serde_json::to_value(ApiError::new(kind, "msg")).unwrap();
        assert_eq!(value, json!({"kind": name, "message": "msg"}));
        let back: ApiError = serde_json::from_value(value).unwrap();
        assert_eq!(back.kind, kind);
        assert_eq!(back.code, None);
    }
    // `code` is only present on the errors a caller tells apart.
    for (code, name) in [
        (ErrorCode::TooLarge, "too_large"),
        (ErrorCode::NetworkPath, "network_path"),
        (ErrorCode::NotAllowed, "not_allowed"),
        (ErrorCode::ReadOnly, "read_only"),
        (ErrorCode::Gone, "gone"),
        (ErrorCode::InvalidName, "invalid_name"),
        (ErrorCode::Exists, "exists"),
        (ErrorCode::Protected, "protected"),
        (ErrorCode::InvalidTarget, "invalid_target"),
        (ErrorCode::IndexNotReady, "index_not_ready"),
        (ErrorCode::Busy, "busy"),
        (ErrorCode::PlanStale, "plan_stale"),
        (ErrorCode::TooMany, "too_many"),
        (ErrorCode::TrashUnavailable, "trash_unavailable"),
    ] {
        let error = ApiError::invalid("msg").with_code(code);
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(value, json!({"kind": "invalid", "message": "msg", "code": name}));
        assert_eq!(serde_json::from_value::<ApiError>(value).unwrap(), error);
        assert_eq!(code.as_str(), name);
    }
    assert_eq!(
        serde_json::to_value(rocksy_core::CreatedEntry { path: "/v/n.md".into() }).unwrap(),
        json!({"path": "/v/n.md"})
    );
    let mut copy = rocksy_core::CopyResult {
        path: "/v/a 1".into(),
        files: 2,
        folders: 1,
        skipped: 3,
        complete: true,
        error: None,
    };
    assert_eq!(
        serde_json::to_value(&copy).unwrap(),
        json!({"path": "/v/a 1", "files": 2, "folders": 1, "skipped": 3, "complete": true})
    );
    copy.complete = false;
    copy.error = Some(ApiError::invalid("msg").with_code(ErrorCode::TooMany));
    let value = serde_json::to_value(&copy).unwrap();
    assert_eq!(value["complete"], json!(false));
    assert_eq!(value["error"], json!({"kind": "invalid", "message": "msg", "code": "too_many"}));
    assert_eq!(serde_json::from_value::<rocksy_core::CopyResult>(value).unwrap(), copy);
    assert_eq!(serde_json::to_value(TagsProgress { done: 3, total: 9 }).unwrap(), json!({"done": 3, "total": 9}));
    assert_eq!(
        serde_json::to_value(TagsReady { files: 1, tags: 2, occurrences: 3, ms: 4 }).unwrap(),
        json!({"files": 1, "tags": 2, "occurrences": 3, "ms": 4})
    );
    assert_eq!(
        serde_json::to_value(VaultRef { path: "/v".into(), name: "v".into() }).unwrap(),
        json!({"path": "/v", "name": "v"})
    );
}

#[test]
fn move_command_json_shapes() {
    use rocksy_core::moves::{ApplyResult, FileOpJournal, MovePlan, MoveWarningInfo, SkippedFile};
    let plan = MovePlan {
        plan_id: "p1".into(),
        source: "/v/a.md".into(),
        dest: "/v/b.md".into(),
        is_dir: false,
        moved_files: 1,
        edited_notes: 2,
        rewritten_links: 3,
        touched: vec!["/v/a.md".into()],
        warnings: vec![
            MoveWarningInfo { kind: "canvas".into(), path: Some("/v/c.canvas".into()), count: 1 },
            MoveWarningInfo { kind: "canvas_unchecked".into(), path: None, count: 4 },
        ],
    };
    assert_eq!(
        serde_json::to_value(&plan).unwrap(),
        json!({"planId": "p1", "source": "/v/a.md", "dest": "/v/b.md", "isDir": false, "movedFiles": 1, "editedNotes": 2,
               "rewrittenLinks": 3, "touched": ["/v/a.md"],
               "warnings": [{"kind": "canvas", "path": "/v/c.canvas", "count": 1}, {"kind": "canvas_unchecked", "path": null, "count": 4}]})
    );
    let result = ApplyResult {
        moved: true,
        source: "/v/a.md".into(),
        dest: "/v/b.md".into(),
        edited: vec!["/v/n.md".into()],
        skipped: vec![SkippedFile { path: "/v/m.md".into(), reason: "changed".into() }],
    };
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({"moved": true, "source": "/v/a.md", "dest": "/v/b.md", "edited": ["/v/n.md"], "skipped": [{"path": "/v/m.md", "reason": "changed"}]})
    );
    let journal = FileOpJournal {
        id: "p1".into(),
        state: "interrupted".into(),
        phase: "apply".into(),
        source: "/v/a.md".into(),
        dest: "/v/b.md".into(),
        created_ms: 5,
        edits: 2,
        can_undo: true,
    };
    assert_eq!(
        serde_json::to_value(&journal).unwrap(),
        json!({"id": "p1", "state": "interrupted", "phase": "apply", "source": "/v/a.md", "dest": "/v/b.md", "createdMs": 5, "edits": 2, "canUndo": true})
    );
}

#[test]
fn file_content_and_save_result_json() {
    let dir = TempDir::new("contract-file");
    let p = dir.write("n.md", "abc");
    let content = serde_json::to_value(read_file(&p).unwrap()).unwrap();
    let keys: Vec<&str> = content.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["mtimeMs", "path", "size", "text"]);
    let saved = serde_json::to_value(save_file(&p, "abcd", None).unwrap()).unwrap();
    assert_eq!(saved["size"], 4);
    assert!(saved["mtimeMs"].as_u64().unwrap() > 0);
    assert_eq!(saved.as_object().unwrap().len(), 2);

    // The refusals the UI reacts to carry their code.
    let txt = dir.write("n.txt", "abc");
    let refused = save_file(&txt, "x", None).unwrap_err();
    assert_eq!((refused.kind, refused.code), (ErrorKind::Invalid, Some(ErrorCode::ReadOnly)));
    let gone = save_file(&dir.path().join("absent.md"), "x", Some(1)).unwrap_err();
    assert_eq!((gone.kind, gone.code), (ErrorKind::Conflict, Some(ErrorCode::Gone)));
    let changed = save_file(&p, "x", Some(1)).unwrap_err();
    assert_eq!((changed.kind, changed.code), (ErrorKind::Conflict, None));
}

#[test]
fn index_ready_carries_its_vault_and_the_links_generation() {
    let dir = TempDir::new("contract-index-ready");
    let vault = make_vault(&dir, "vault");
    let data = dir.path().join("appdata");
    let index = TagIndex::new();
    let empty = serde_json::to_value(index.index_ready(true, 0, None)).unwrap();
    assert_eq!(empty["vault"], "");
    let report = index.reconcile(&data, &vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    let ready = serde_json::to_value(index.index_ready(false, 7, Some(&report))).unwrap();
    let mut keys: Vec<&str> = ready.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "files", "fromCache", "links", "linksGeneration", "ms", "occurrences", "pending", "removed",
            "reread", "searchDocs", "searchReady", "tags", "unresolvedLinks", "vault"
        ]
    );
    assert_eq!(ready["pending"], 0);
    assert!(empty.get("pending").is_none(), "no pending count without a reconcile");
    assert_eq!(ready["vault"], open_tree(&data, &vault).unwrap().root);
    assert_eq!(ready["linksGeneration"].as_u64().unwrap(), index.links_generation());
}

#[test]
fn background_flow_as_the_tauri_glue_will_run_it() {
    let dir = TempDir::new("contract-flow");
    let vault = make_vault(&dir, "vault");
    let data = dir.path().join("appdata");
    add_vault(&data, &vault).unwrap();

    // open_vault: tree now, reconcile on a thread, `tree-updated` if needed.
    let tree = open_tree(&data, &vault).unwrap();
    std::fs::write(vault.join("Nouveau.md"), "#nouveau\n").unwrap();
    let (tx, rx) = mpsc::channel();
    let (d, v) = (data.clone(), vault.clone());
    let handle = std::thread::spawn(move || reconcile_tree(&d, &v, |t| tx.send(t.clone()).unwrap()));
    assert!(handle.join().unwrap().unwrap());
    let updated = rx.recv().unwrap();
    assert_eq!(updated.entries.len(), tree.entries.len() + 1);

    // build_tags: shared index, built on a thread, events through a channel.
    let index = Arc::new(TagIndex::new());
    let (tx, rx) = mpsc::channel();
    let (idx, v) = (Arc::clone(&index), vault.clone());
    let cancel = CancelToken::new();
    let worker_cancel = cancel.clone();
    let handle = std::thread::spawn(move || {
        idx.build(&v, BuildOptions::default(), &worker_cancel, |p| tx.send(p).unwrap())
    });
    let ready = handle.join().unwrap().unwrap().unwrap();
    let progress: Vec<TagsProgress> = rx.iter().collect();
    assert_eq!(progress.last().unwrap().done, ready.files);
    assert_eq!(ready.files, 7);

    // Save a note, then reflect it in the index.
    let note = vault.join("Nouveau.md");
    let content = read_file(&note).unwrap();
    let text = "#nouveau/bis et #demo\n";
    save_file(&note, text, Some(content.mtime_ms)).unwrap();
    assert!(index.update_file(&note, text));
    let list = index.tags_list("nouv");
    assert_eq!(list.iter().map(|t| (t.tag.as_str(), t.count)).collect::<Vec<_>>(), [("nouveau", 1), ("nouveau/bis", 1)]);
    assert_eq!(index.tag_fragments("demo", Some(10)).len(), 2);
}

fn cli(args: &[&str]) -> (bool, Value, String) {
    // ROCKSY_CLI_EXE: location of the binary when the tests are cross-compiled
    // and run on another machine (the path baked in by cargo is the build host's).
    let exe = std::env::var("ROCKSY_CLI_EXE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_rocksy-cli").to_string());
    let out = Command::new(exe).args(args).output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let value = serde_json::from_str(&stdout).unwrap_or(Value::Null);
    (out.status.success(), value, String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn cli_commands_print_json() {
    let dir = TempDir::new("contract-cli");
    let vault = make_vault(&dir, "vault");
    let data = dir.path().join("cli-data");
    let before = common::fingerprint(&vault);

    let (ok, tree, stderr) = cli(&["tree", vault.to_str().unwrap(), "--data-dir", data.to_str().unwrap()]);
    assert!(ok, "{stderr}");
    assert_eq!(tree["command"], "tree");
    assert_eq!(tree["markdownFiles"], 6);
    assert_eq!(tree["snapshotRoundTripOk"], true);
    assert_eq!(tree["openTreeMs"]["fromSnapshot"], true);
    assert_eq!(tree["reconcileNoChangeMs"]["changed"], false);
    assert!(tree["snapshotBytes"].as_u64().unwrap() > 0);

    let (ok, tags, stderr) = cli(&["tags", vault.to_str().unwrap(), "--reps", "3", "--threads", "2"]);
    assert!(ok, "{stderr}");
    assert_eq!(tags["build"]["files"], 6);
    assert_eq!(tags["build"]["skipped"], 1);
    assert!(tags["tagsList"].as_array().unwrap().len() >= 3);
    assert!(!tags["tagFragments"].as_array().unwrap().is_empty());

    let work = dir.path().join("cli-work");
    let (ok, persist, stderr) = cli(&[
        "tags-persist", vault.to_str().unwrap(), "--data-dir", data.to_str().unwrap(),
        "--work-dir", work.to_str().unwrap(), "--modify", "2",
    ]);
    assert!(ok, "{stderr}");
    assert_eq!(persist["fullBuild"]["report"]["reread"], 6);
    assert_eq!(persist["roundTripOk"], true);
    assert_eq!(persist["loadMs"]["files"], 6);
    assert_eq!(persist["reconcileNoChangeMs"]["report"]["reread"], 0);
    assert_eq!(persist["reconcileNoChangeMs"]["report"]["persisted"], false);
    assert_eq!(persist["reconcileAfterChanges"]["rounds"][0]["report"]["reread"], 2);
    assert_eq!(persist["reconcileAfterChanges"]["oneAddedOneRemoved"]["report"]["removed"], 1);
    assert!(persist["persistedBytes"].as_u64().unwrap() > 0);
    assert!(std::fs::read_dir(&work).map(|mut d| d.next().is_none()).unwrap_or(true), "work copy removed");

    let (ok, search, stderr) = cli(&["search", vault.to_str().unwrap(), "bienvenu", "--data-dir", data.to_str().unwrap()]);
    assert!(ok, "{stderr}");
    assert_eq!(search["result"]["total"], 1);
    assert_eq!(search["result"]["searchReady"], true);
    assert_eq!(search["result"]["hits"][0]["matches"][0]["line"], 5);
    assert_eq!(search["result"]["hits"][0]["matches"][0]["len"], 9);
    assert_eq!(search["index"]["searchDocs"], 5);
    let (ok, search, stderr) = cli(&["search", vault.to_str().unwrap(), "bienvenu", "--data-dir", data.to_str().unwrap()]);
    assert!(ok, "{stderr}");
    assert_eq!(search["fromCache"], true);
    assert_eq!(search["coldSearch"]["total"], 1, "answered from the persisted index before any reconcile");
    assert_eq!(search["reconcile"]["reread"], 0);

    let (ok, links, stderr) = cli(&["links", vault.to_str().unwrap(), "Accueil.md", "--data-dir", data.to_str().unwrap()]);
    assert!(ok, "{stderr}");
    assert!(links["outgoing"].as_array().unwrap().is_empty());
    assert!(links["backlinks"].as_array().unwrap().is_empty());

    let (ok, bench, stderr) = cli(&[
        "search-bench", vault.to_str().unwrap(), "--data-dir", data.to_str().unwrap(),
        "--work-dir", work.to_str().unwrap(), "--modify", "2",
    ]);
    assert!(ok, "{stderr}");
    assert_eq!(bench["fullIndexing"]["report"]["reread"], 6);
    assert_eq!(bench["newProcess"]["searchReady"], true);
    assert_eq!(bench["reconcileNoChangeMs"]["reread"], 0);
    assert_eq!(bench["onCopy"]["rounds"][0]["reread"], 2);
    assert_eq!(bench["onCopy"]["rounds"][0]["searchableAfter"], 2);
    assert_eq!(bench["onCopy"]["reconcileAfterSaves"]["reread"], 0);
    assert!(bench["persisted"]["searchBytes"].as_u64().unwrap() > 0);

    let note = vault.join("01 Travail/Reunions/Point.md");
    let (ok, fragments, stderr) = cli(&["fragments", note.to_str().unwrap()]);
    assert!(ok, "{stderr}");
    assert_eq!(fragments["count"], 2);
    assert_eq!(fragments["fragments"][0]["tag"], "reunion");
    assert_eq!(fragments["fragments"][0]["endLine"], 1);
    assert_eq!(fragments["fragments"][1]["startLine"], 5);

    // Errors: non-zero exit code, message on stderr, nothing on stdout.
    let (ok, value, stderr) = cli(&["fragments", vault.join("02 Perso/latin1.md").to_str().unwrap()]);
    assert!(!ok && value.is_null());
    assert!(stderr.starts_with("not_utf8"), "{stderr}");
    let (ok, _, stderr) = cli(&["nope"]);
    assert!(!ok && stderr.contains("usage"));

    assert_eq!(common::fingerprint(&vault), before, "measuring does not touch the vault");
}
