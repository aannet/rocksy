//! Unit tests of the move engine that need its private parts: expiry, a
//! tampered plan, the journal reader, the place of the item. The behaviour
//! on whole vaults is tested in `tests/moves.rs`.

use super::apply::{apply_at, locate, Place};
use super::journal::{self, Loaded};
use super::*;
use crate::error::ErrorCode;
use crate::testutil::{all_files, TempDir};
use crate::{list_tree, BuildOptions, CancelToken, TagIndex, VaultGuard};
use std::fs;

struct Setup {
    dir: TempDir,
    root: String,
    index: TagIndex,
}

fn setup(files: &[(&str, &str)]) -> Setup {
    let dir = TempDir::new("moves-unit");
    for (rel, text) in files {
        dir.write(&format!("vault/{rel}"), text);
    }
    let path = dir.path().join("vault");
    let index = TagIndex::new();
    index.build(&path, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    let root = list_tree(&path).unwrap().root;
    Setup { dir, root, index }
}

impl Setup {
    fn guard(&self) -> VaultGuard {
        VaultGuard::new(&self.root, &list_tree(std::path::Path::new(&self.root)).unwrap()).unwrap()
    }
    fn abs(&self, rel: &str) -> String {
        crate::paths::join_rel(&self.root, rel)
    }
    fn ops(&self) -> PathBuf {
        self.dir.path().join("local").join(OPS_DIR)
    }
    fn plan(&self, rel: &str, name: &str) -> Plan {
        let req = MoveRequest { source: self.abs(rel), dest_parent: self.abs("a"), name: name.into() };
        plan_move(&self.index, &self.guard(), &req).unwrap()
    }
}

#[test]
fn a_plan_expires_after_two_minutes() {
    let s = setup(&[("a/Note.md", ""), ("b.md", "[[a/Note]]")]);
    let plan = s.plan("a/Note.md", "New.md");
    let late = plan.created + PLAN_TTL;
    let err = apply_at(plan, &s.index, &s.guard(), &s.ops(), &mut NoHooks, late).unwrap_err();
    assert_eq!(err.code, Some(ErrorCode::PlanStale));
    assert!(fs::metadata(s.dir.path().join("vault/a/Note.md")).is_ok());
    let plan = s.plan("a/Note.md", "New.md");
    let in_time = plan.created + PLAN_TTL - std::time::Duration::from_millis(1);
    apply_at(plan, &s.index, &s.guard(), &s.ops(), &mut NoHooks, in_time).unwrap();
}

#[test]
fn a_tampered_plan_never_writes_a_canvas_or_a_dot_file() {
    // MV-6: whatever a plan says, apply writes only `.md` and `.markdown`
    // files outside dot folders.
    let canvas = r#"{"nodes":[{"id":"1","type":"text","text":"[[Note]]"}]}"#;
    let s = setup(&[("a/Note.md", ""), ("b.md", "[[a/Note]]"), ("c.canvas", canvas), (".obsidian/n.md", "[[a/Note]]")]);
    for (target, text) in [("c.canvas", canvas), (".obsidian/n.md", "[[a/Note]]"), ("b.md", "[[a/Note]]")] {
        let mut plan = s.plan("a/Note.md", format!("N{}.md", target.len()).as_str());
        let path = std::path::PathBuf::from(s.abs(target));
        let bytes = fs::read(&path).unwrap();
        plan.edits = vec![Edit {
            path_before: path.clone(),
            path_after: if target == "b.md" { path.with_extension("canvas") } else { path.clone() },
            before: crate::fsops::content_hash(&bytes),
            mtime_ms: 0,
            replacements: vec![(0, 1, "X".into())],
        }];
        let out = apply_at(plan, &s.index, &s.guard(), &s.ops(), &mut NoHooks, Instant::now()).unwrap();
        assert_eq!(out.skipped.len(), 1, "{target}");
        assert_eq!(out.skipped[0].reason, SkipReason::Failed);
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "{target}");
        undo(&s.ops(), &s.guard(), &mut NoHooks).unwrap();
        s.index.build(std::path::Path::new(&s.root), BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap();
    }
    assert!(!all_files(&s.dir.path().join("vault")).iter().any(|f| f.ends_with(".rocksy-tmp")));
}

#[test]
fn replacements_that_do_not_fit_the_text_refuse_the_note() {
    let s = setup(&[("a/Note.md", ""), ("b.md", "[[a/Note]] é")]);
    for bad in [vec![(0, 99, "x".to_string())], vec![(11, 12, "x".to_string())], vec![(4, 6, "a".into()), (2, 5, "b".into())]] {
        let mut plan = s.plan("a/Note.md", "M.md");
        plan.edits[0].replacements = bad.clone();
        let out = apply_at(plan, &s.index, &s.guard(), &s.ops(), &mut NoHooks, Instant::now()).unwrap();
        assert_eq!(out.skipped.len(), 1, "{bad:?}");
        assert_eq!(fs::read_to_string(s.dir.path().join("vault/b.md")).unwrap(), "[[a/Note]] é");
        undo(&s.ops(), &s.guard(), &mut NoHooks).unwrap();
    }
}

#[test]
fn the_reader_ignores_bad_lines_and_needs_a_header_of_this_vault() {
    let dir = TempDir::new("journal-read");
    let ops = dir.path().join(OPS_DIR);
    fs::create_dir_all(&ops).unwrap();
    let vault = "/v/Notes";
    let (path, _) = journal_paths(&ops, vault);
    let header = r#"{"v":1,"id":"x","vault":"/v/Notes","kind":"move","createdMs":5,"source":"/v/Notes/a","dest":"/v/Notes/b","caseOnly":false,"edits":[]}"#;
    let state = |text: &str| {
        fs::write(&path, text).unwrap();
        journal_info(&ops, vault).map(|i| (i.state, i.phase, i.can_undo))
    };
    use JournalPhase::*;
    use JournalState::*;
    assert_eq!(state(&format!("{header}\n")), Some((Interrupted, Apply, true)));
    assert_eq!(state(&format!("{header}\n{{\"move\":\"done\"}}\n{{\"end\":\"done\"}}\n")), Some((Done, Apply, true)));
    assert_eq!(state(&format!("{header}\n{{\"end\":\"done_with_issues\"}}\n")), Some((DoneWithIssues, Apply, true)));
    assert_eq!(state(&format!("{header}\n{{\"end\":\"done\"}}\n{{\"undo\":\"start\"}}\n")), Some((Interrupted, Undo, true)));
    assert_eq!(
        state(&format!("{header}\n{{\"end\":\"done\"}}\n{{\"undo\":\"start\"}}\n{{\"undoEnd\":\"done\"}}\n")),
        Some((Undone, Undo, false))
    );
    // A cut last line, a cut line in the middle: ignored.
    assert_eq!(state(&format!("{header}\n{{\"end\":\"do")), Some((Interrupted, Apply, true)));
    assert_eq!(state(&format!("{header}\n{{\"end\":\"do\n{{\"move\":\"done\"}}\n")), Some((Interrupted, Apply, true)));
    // No readable header, or the header of another vault: only dismiss.
    assert_eq!(state("{\"v\":1,\"id\""), Some((Interrupted, Apply, false)));
    assert_eq!(state(&header.replace("/v/Notes\",\"kind", "/v/Other\",\"kind")), Some((Interrupted, Apply, false)));
    assert!(matches!(journal::load(&ops, vault), Loaded::Unreadable));
    dismiss(&ops, vault).unwrap();
    assert!(journal_info(&ops, vault).is_none());
    dismiss(&ops, vault).unwrap();
}

#[test]
fn appending_closes_a_cut_line_first() {
    let dir = TempDir::new("journal-append");
    let path = dir.path().join("j.jsonl");
    fs::write(&path, "{\"v\":1}\n{\"edit\":0,\"r\":\"do").unwrap();
    journal::append(&path, &serde_json::json!({ "undo": "start" })).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "{\"v\":1}\n{\"edit\":0,\"r\":\"do\n{\"undo\":\"start\"}\n");
    // A line never starts a journal.
    assert!(journal::append(&dir.path().join("none.jsonl"), &serde_json::json!({})).is_err());
}

#[test]
fn the_item_is_where_exactly_one_side_holds_it() {
    let dir = TempDir::new("locate");
    let (a, b) = (dir.path().join("a.md"), dir.path().join("b.md"));
    assert_eq!(locate(&a, &b, false), Place::Unknown);
    fs::write(&a, "").unwrap();
    assert_eq!(locate(&a, &b, false), Place::Source);
    fs::write(&b, "").unwrap();
    assert_eq!(locate(&a, &b, false), Place::Unknown);
    fs::remove_file(&a).unwrap();
    assert_eq!(locate(&a, &b, false), Place::Dest);
    // Case only: the spelling in the folder decides.
    let (lower, upper) = (dir.path().join("note.md"), dir.path().join("Note.md"));
    fs::write(&upper, "").unwrap();
    assert_eq!(locate(&upper, &lower, true), Place::Source);
    assert_eq!(locate(&lower, &upper, true), Place::Dest);
}

#[test]
fn frontmatter_quotes_are_found_like_the_scanner_finds_values() {
    use crate::tags::quote_around;
    let line = "up: \"[[a]]\" # c";
    assert_eq!(quote_around(line, 7), Some('"'));
    assert_eq!(quote_around("up: '[[a]]'", 7), Some('\''));
    assert_eq!(quote_around("rel: ['[[a]]', \"[[b]]\"]", 17), Some('"'));
    assert_eq!(quote_around("rel: ['[[a]]', \"[[b]]\"]", 9), Some('\''));
    assert_eq!(quote_around("up: [[a]]", 6), None);
    assert_eq!(quote_around("# '[[a]]'", 5), None);
}
