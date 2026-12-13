//! Move engine (lot F, `docs/specs/link-update.md`): the rewrite cases, the
//! guarantee on generated vaults, fault injection at every step of apply and
//! undo, and whole-vault fingerprints showing that only the planned bytes
//! change. Synthetic vaults in temporary folders only.

mod common;

use common::{fingerprint, FileState, TempDir};
use rocksy_core::moves::{
    apply, dismiss, journal_info, journal_paths, plan_move, tombstone_moved, undo, Hooks, JournalPhase,
    JournalState, MoveRequest, MoveWarning, NoHooks, Outcome, Plan, SkipReason, Step, WarningKind, OPS_DIR,
};
use rocksy_core::paths::join_rel;
use rocksy_core::{
    list_tree, purge_vault_data, ApiError, BuildOptions, CancelToken, ErrorCode, ErrorKind, Result, TagIndex,
    Tombstones, VaultGuard,
};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

type Fp = BTreeMap<String, Option<FileState>>;

struct V {
    dir: TempDir,
    root: PathBuf,
    /// Root as the tree gives it.
    roots: String,
    ops: PathBuf,
    index: TagIndex,
}

fn vault(files: &[(&str, &str)]) -> V {
    let dir = TempDir::new("moves");
    let root = dir.path().join("vault");
    fs::create_dir_all(&root).unwrap();
    for (rel, text) in files {
        if let Some(folder) = rel.strip_suffix('/') {
            fs::create_dir_all(root.join(folder)).unwrap();
        } else {
            dir.write(&format!("vault/{rel}"), text);
        }
    }
    let roots = list_tree(&root).unwrap().root;
    let ops = dir.path().join("local").join(OPS_DIR);
    let v = V { dir, root, roots, ops, index: TagIndex::new() };
    v.reindex();
    v
}

fn folder_of(rel: &str) -> &str {
    rel.rfind('/').map_or("", |i| &rel[..i])
}

impl V {
    fn reindex(&self) {
        self.index.build(&self.root, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    }
    fn guard(&self) -> VaultGuard {
        VaultGuard::new(&self.roots, &list_tree(&self.root).unwrap()).unwrap()
    }
    fn abs(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.roots.clone()
        } else {
            join_rel(&self.roots, rel)
        }
    }
    fn req(&self, rel: &str, dest_parent: &str, name: &str) -> MoveRequest {
        MoveRequest { source: self.abs(rel), dest_parent: self.abs(dest_parent), name: name.to_string() }
    }
    fn rename(&self, rel: &str, name: &str) -> MoveRequest {
        self.req(rel, folder_of(rel), name)
    }
    fn plan(&self, req: &MoveRequest) -> Result<Plan> {
        plan_move(&self.index, &self.guard(), req)
    }
    fn apply_with(&self, plan: Plan, hooks: &mut dyn Hooks) -> Result<Outcome> {
        apply(plan, &self.index, &self.guard(), &self.ops, hooks)
    }
    fn apply(&self, plan: Plan) -> Result<Outcome> {
        self.apply_with(plan, &mut NoHooks)
    }
    fn undo_with(&self, hooks: &mut dyn Hooks) -> Result<Outcome> {
        undo(&self.ops, &self.guard(), hooks)
    }
    fn undo(&self) -> Result<Outcome> {
        self.undo_with(&mut NoHooks)
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }
    fn exists(&self, rel: &str) -> bool {
        fs::symlink_metadata(self.root.join(rel)).is_ok()
    }
    fn fp(&self) -> Fp {
        fingerprint(&self.root)
    }
    fn info(&self) -> Option<rocksy_core::moves::JournalInfo> {
        journal_info(&self.ops, &self.roots)
    }
    fn journal_text(&self) -> String {
        fs::read_to_string(journal_paths(&self.ops, &self.roots).0).unwrap_or_default()
    }
}

fn code(e: &ApiError) -> Option<ErrorCode> {
    e.code
}

/// Relative path (with `/`) of an absolute one under the vault.
fn rel_of(v: &V, abs: &Path) -> String {
    abs.strip_prefix(&v.root).unwrap().to_string_lossy().replace('\\', "/")
}

/// Key of a fingerprint after the move of `from` to `to` (relative).
fn moved_key(key: &str, from: &str, to: &str) -> String {
    if key == from {
        return to.to_string();
    }
    match key.strip_prefix(&format!("{from}/")) {
        Some(rest) => format!("{to}/{rest}"),
        None => key.to_string(),
    }
}

fn apply_replacements(text: &[u8], reps: &[(usize, usize, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    for (s, e, new) in reps {
        out.extend_from_slice(&text[at..*s]);
        out.extend_from_slice(new.as_bytes());
        at = *e;
    }
    out.extend_from_slice(&text[at..]);
    out
}

/// Plans `req` (checking that the plan writes nothing), applies it, and
/// checks on the whole vault that only the planned item moved and only the
/// planned target ranges of the planned notes changed (MV-1, MV-3, MV-13).
fn run(v: &V, req: &MoveRequest) -> (Vec<MoveWarning>, Outcome) {
    let before = v.fp();
    let local_before = fs::metadata(v.dir.path().join("local")).is_ok();
    let plan = v.plan(req).unwrap();
    assert_eq!(v.fp(), before, "a plan writes nothing in the vault");
    assert_eq!(fs::metadata(v.dir.path().join("local")).is_ok(), local_before, "nor in the data folder");
    let warnings = plan.warnings().to_vec();
    let from = rel_of(v, plan.source());
    let to = rel_of(v, plan.dest());
    let mut expected_edits: HashMap<String, Vec<u8>> = HashMap::new();
    for edit in plan.edits() {
        let old = fs::read(&edit.path_before).unwrap();
        expected_edits.insert(rel_of(v, &edit.path_after), apply_replacements(&old, &edit.replacements));
    }
    let out = v.apply(plan).unwrap();
    assert!(out.moved && out.ended && out.skipped.is_empty(), "{out:?}");
    let after = v.fp();
    let expected: Fp = before.iter().map(|(k, s)| (moved_key(k.trim_end_matches('/'), &from, &to) + if k.ends_with('/') { "/" } else { "" }, s.clone())).collect();
    assert_eq!(after.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>(), "only the item moved, nothing created");
    for (key, state) in &after {
        match expected_edits.get(key) {
            Some(bytes) => {
                let state = state.as_ref().unwrap();
                assert_eq!(state.hash, rocksy_core::paths::fnv1a64(bytes), "{key}: only the planned ranges changed");
                assert_eq!(fs::read(v.root.join(key)).unwrap(), *bytes, "{key}");
            }
            None => assert_eq!(state, &expected[key], "{key} untouched"),
        }
    }
    assert_eq!(out.edited.len(), expected_edits.len());
    (warnings, out)
}

const BASE: &[(&str, &str)] = &[("a/Note.md", "# Note\n"), ("b/sub/img.png", "PNG"), ("y.md", "y\n")];

fn with<'a>(extra: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut files: Vec<(&str, &str)> = BASE.to_vec();
    files.extend_from_slice(extra);
    files
}

fn warning(warnings: &[MoveWarning], kind: WarningKind) -> Vec<&MoveWarning> {
    warnings.iter().filter(|w| w.kind == kind).collect()
}

// ---------------------------------------------------------------------------
// The rewrite cases of the spec ("Cases the core tests must cover")
// ---------------------------------------------------------------------------

fn rename_case(note: &str, text: &str, new_name: &str) -> (V, Vec<MoveWarning>) {
    let v = vault(&with(&[(note, text)]));
    let (w, _) = run(&v, &v.rename("a/Note.md", new_name));
    (v, w)
}

#[test]
fn case_01_to_06_wikilink_forms() {
    for (text, expected) in [
        ("[[Note]]\n", "[[New]]\n"),
        ("[[Note|alias]]\n", "[[New|alias]]\n"),
        ("| [[Note\\|alias]] | x |\n", "| [[New\\|alias]] | x |\n"),
        ("[[Note#Heading]] [[Note#^block]]\n", "[[New#Heading]] [[New#^block]]\n"),
        ("![[Note]]\n", "![[New]]\n"),
        ("[[a/Note]]\n", "[[a/New]]\n"),
        ("[[Note.md]]\n", "[[New.md]]\n"),
        ("[[ Note ]] et [[note]]\n", "[[ New ]] et [[New]]\n"),
    ] {
        let (v, w) = rename_case("b/x.md", text, "New.md");
        assert_eq!(v.read("b/x.md"), expected, "{text}");
        assert!(w.is_empty(), "{text}: {w:?}");
    }
}

#[test]
fn case_07_to_09_markdown_forms() {
    for (note, text, expected) in [
        ("b/x.md", "[t](../a/Note.md)\n", "[t](../a/New.md)\n"),
        ("y.md", "[t](a/Note.md)\n", "[t](a/New.md)\n"),
        ("b/x.md", "[t](<../a/Note.md>)\n", "[t](<../a/New.md>)\n"),
        ("b/x.md", "[t](../a/Note.md \"titre\") ![i](../a/Note.md#h)\n", "[t](../a/New.md \"titre\") ![i](../a/New.md#h)\n"),
    ] {
        let (v, w) = rename_case(note, text, "New.md");
        assert_eq!(v.read(note), expected, "{text}");
        assert!(w.is_empty());
    }
}

#[test]
fn case_10_a_name_with_a_space() {
    let (v, _) = rename_case("b/x.md", "[t](../a/Note.md) [[Note]] [u](<../a/Note.md>)\n", "New note.md");
    assert_eq!(v.read("b/x.md"), "[t](../a/New%20note.md) [[New note]] [u](<../a/New note.md>)\n");
    let (v, _) = rename_case("b/x.md", "[t](../a/Note.md)\n", "Note (100%).md");
    assert_eq!(v.read("b/x.md"), "[t](../a/Note%20%28100%25%29.md)\n");
}

#[test]
fn case_11_a_link_that_would_switch_to_the_renamed_note_keeps_its_target() {
    let v = vault(&with(&[("c/d/New.md", "other\n"), ("b/x.md", "[[New]] [[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    assert_eq!(v.read("b/x.md"), "[[d/New]] [[New]]\n");
}

#[test]
fn case_12_folder_move() {
    let v = vault(&with(&[("z/", ""), ("b/x.md", "[[a/Note]] [[Note]]\n")]));
    let (w, out) = run(&v, &v.req("a", "z", "a"));
    assert_eq!(v.read("b/x.md"), "[[z/a/Note]] [[Note]]\n");
    assert!(w.is_empty());
    assert_eq!(out.moved_files.len(), 1);
    assert!(v.exists("z/a/Note.md") && !v.exists("a"));
}

#[test]
fn case_12b_note_moved_next_to_the_linking_note() {
    let v = vault(&with(&[("b/x.md", "[[a/Note]] [[Note]] [t](../a/Note.md)\n")]));
    run(&v, &v.req("a/Note.md", "b", "Note.md"));
    assert_eq!(v.read("b/x.md"), "[[b/Note]] [[Note]] [t](Note.md)\n");
}

#[test]
fn case_13_links_inside_a_moved_note() {
    let v = vault(&with(&[("c/keep.md", ""), ("b/x.md", "[t](sub/img.png) [t](../a/Note.md) [[Note]]\n")]));
    run(&v, &v.req("b/x.md", "c", "x.md"));
    assert_eq!(v.read("c/x.md"), "[t](../b/sub/img.png) [t](../a/Note.md) [[Note]]\n");
}

#[test]
fn case_14_a_link_that_starts_to_resolve_is_left_and_reported() {
    let (v, w) = rename_case("b/x.md", "[[New]] [[New]]\n", "New.md");
    assert_eq!(v.read("b/x.md"), "[[New]] [[New]]\n");
    let now = warning(&w, WarningKind::NowResolved);
    assert_eq!(now.len(), 1);
    assert_eq!((now[0].path.as_deref(), now[0].count), (Some(Path::new(&v.abs("b/x.md"))), 2));
}

#[test]
fn case_15_frontmatter_quotes() {
    let (v, w) = rename_case("b/x.md", "---\nup: \"[[Note]]\"\nrel: ['[[Note]]', \"[[y]]\"]\n---\n[[Note]]\n", "New.md");
    assert_eq!(v.read("b/x.md"), "---\nup: \"[[New]]\"\nrel: ['[[New]]', \"[[y]]\"]\n---\n[[New]]\n");
    assert!(w.is_empty());
    let text = "---\nup: '[[Note]]'\ndown: \"[[Note]]\"\n---\n";
    let (v, w) = rename_case("b/x.md", text, "l'été.md");
    assert_eq!(v.read("b/x.md"), "---\nup: '[[Note]]'\ndown: \"[[l'été]]\"\n---\n");
    let refused = warning(&w, WarningKind::NotRewritable);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].count, 1);
}

#[test]
fn case_16_case_only_rename_rewrites_nothing() {
    let v = vault(&with(&[("b/x.md", "[[Note]] [[a/Note]] [t](../a/Note.md) ![[Note.md]]\n")]));
    let plan = v.plan(&v.rename("a/Note.md", "note.md")).unwrap();
    assert!(plan.case_only() && plan.edits().is_empty() && plan.warnings().is_empty());
    let (_, out) = run(&v, &v.rename("a/Note.md", "note.md"));
    assert!(out.edited.is_empty());
    let names: Vec<String> = fs::read_dir(v.root.join("a")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["note.md"], "MV-14: the new case on disk, one entry");
    // A folder too.
    let v = vault(&with(&[("b/x.md", "[[a/Note]]\n")]));
    let (_, out) = run(&v, &v.rename("a", "A"));
    assert!(out.edited.is_empty());
    assert!(fs::read_dir(&v.root).unwrap().any(|e| e.unwrap().file_name() == "A"));
}

#[test]
fn case_17_canvases_are_warned_never_written() {
    let canvas = r#"{"nodes":[{"id":"1","type":"file","file":"a/Note.md"},{"id":"2","type":"file","file":"A/NOTE.md"},{"id":"3","type":"text","text":"[[Note]]"}],"edges":[]}"#;
    let v = vault(&with(&[("c.canvas", canvas), ("bad.canvas", "{not json"), ("b/x.md", "[[Note]]\n")]));
    let (w, _) = run(&v, &v.rename("a/Note.md", "New.md"));
    assert_eq!(v.read("c.canvas"), canvas);
    let c = warning(&w, WarningKind::Canvas);
    assert_eq!((c.len(), c[0].count), (1, 2));
    let u = warning(&w, WarningKind::CanvasUnchecked);
    assert_eq!((u.len(), u[0].count, u[0].path.is_none()), (1, 1, true));
}

#[test]
fn case_18_code_is_not_rewritten() {
    let text = "`[[Note]]` and\n\n```\n[[Note]] [t](../a/Note.md)\n```\n\n    [[Note]]\n";
    let (v, w) = rename_case("b/x.md", text, "New.md");
    assert_eq!(v.read("b/x.md"), text);
    assert!(w.is_empty());
}

#[test]
fn case_19_bom_and_crlf_stay() {
    let text = "\u{feff}---\r\nup: \"[[Note]]\"\r\n---\r\nligne\r\n[[Note]] et [t](../a/Note.md)\r\n\r\nfin";
    let (v, _) = rename_case("b/x.md", text, "New.md");
    let bytes = fs::read(v.root.join("b/x.md")).unwrap();
    assert_eq!(bytes, "\u{feff}---\r\nup: \"[[New]]\"\r\n---\r\nligne\r\n[[New]] et [t](../a/New.md)\r\n\r\nfin".as_bytes());
}

#[test]
fn files_that_are_not_indexed_notes_are_never_written() {
    // MV-6: a .txt, a note under a dot folder, a canvas, a nested vault's
    // configuration: links there are not links of the index.
    let v = vault(&with(&[
        ("notes.txt", "[[Note]]"),
        (".obsidian/x.md", "[[Note]]"),
        (".hidden/n.md", "[[Note]]"),
        ("c.canvas", r#"{"nodes":[]}"#),
        ("b/x.md", "[[Note]]"),
    ]));
    let (_, out) = run(&v, &v.rename("a/Note.md", "New.md"));
    assert_eq!(out.edited.len(), 1);
    for rel in ["notes.txt", ".obsidian/x.md", ".hidden/n.md"] {
        assert_eq!(v.read(rel), "[[Note]]", "{rel}");
    }
}

#[test]
fn nested_links_and_markdown_notes() {
    let v = vault(&with(&[
        ("b/x.markdown", "[voir [[Note]]](../a/Note.md) [![i](sub/img.png)](../a/Note.md)\n"),
        ("b/sub/r.md", "[[../../a/Note]] [[./../../a/Note]]\n"),
    ]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    assert_eq!(v.read("b/x.markdown"), "[voir [[New]]](../a/New.md) [![i](sub/img.png)](../a/New.md)\n");
    assert_eq!(v.read("b/sub/r.md"), "[[../../a/New]] [[../../a/New]]\n");
}

#[test]
fn moving_a_note_keeps_its_own_links() {
    let v = vault(&with(&[
        ("a/Note.md", "[[Note]] [s](Note.md) [i](../b/sub/img.png) [[y]] [[./Other]]\n"),
        ("a/Other.md", ""),
    ]));
    run(&v, &v.req("a/Note.md", "b/sub", "Note.md"));
    assert_eq!(v.read("b/sub/Note.md"), "[[Note]] [s](Note.md) [i](img.png) [[y]] [[../../a/Other]]\n");
}

// ---------------------------------------------------------------------------
// MV-2: the guarantee on generated vaults
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn percent(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29")
}

fn relative(from_folder: &str, to: &str) -> String {
    let from: Vec<&str> = from_folder.split('/').filter(|c| !c.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from.iter().zip(&to_parts[..to_parts.len() - 1]).take_while(|(a, b)| a == b).count();
    let mut out = vec![".."; from.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
}

/// A vault of notes in nested folders, names repeated across folders, with
/// links of every form to notes, attachments and nothing.
fn generated_vault(seed: u64) -> (V, Vec<String>) {
    let mut rng = Rng(seed);
    let folders = ["", "f1", "f1/sub", "f 2", "f 2/deep (x)", "g"];
    let stems = ["Alpha", "Beta", "Gamma note", "Delta (1)", "été", "Same"];
    let mut notes: Vec<String> = Vec::new();
    for (i, folder) in folders.iter().enumerate() {
        for stem in stems.iter().skip(i % 2).step_by(2).chain(["Same"].iter()) {
            let rel = if folder.is_empty() { format!("{stem}.md") } else { format!("{folder}/{stem}.md") };
            if !notes.contains(&rel) {
                notes.push(rel);
            }
        }
    }
    let attachments = ["f1/img.png", "f 2/doc (v2).pdf", "g/pic.png"];
    let targets: Vec<String> = notes.iter().cloned().chain(attachments.iter().map(|s| s.to_string())).collect();
    let mut files: Vec<(String, String)> = Vec::new();
    for note in &notes {
        let folder = folder_of(note);
        let mut text = String::new();
        if rng.below(3) == 0 {
            let t = rng.pick(&targets);
            text.push_str(&format!("---\nup: \"[[{}]]\"\n---\n", t.trim_end_matches(".md").rsplit('/').next().unwrap()));
        }
        for _ in 0..8 {
            let t = rng.pick(&targets).clone();
            let stem = t.trim_end_matches(".md");
            let name = stem.rsplit('/').next().unwrap();
            let link = match rng.below(9) {
                0 => format!("[[{name}]]"),
                1 => format!("[[{name}|alias]]"),
                2 => format!("[[{stem}#Titre]]"),
                3 => format!("[[{}]]", relative(folder, &t).trim_end_matches(".md")),
                4 => format!("![[{}]]", t.rsplit('/').next().unwrap()),
                5 => format!("[l]({})", percent(&relative(folder, &t))),
                6 => format!("[l]({})", percent(&t)),
                7 => format!("[l](<{}>)", relative(folder, &t)),
                _ => "[[Missing note]]".to_string(),
            };
            text.push_str(&link);
            text.push_str(if rng.below(2) == 0 { "\n" } else { " text " });
        }
        files.push((note.clone(), text));
    }
    for a in attachments {
        files.push((a.to_string(), "bin".to_string()));
    }
    files.push(("g/New name.md".to_string(), "[[Renamed]]\n".to_string()));
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let v = vault(&refs);
    (v, folders.iter().filter(|f| !f.is_empty()).map(|f| f.to_string()).collect())
}

/// Resolved target (absolute) of every link of every note, by note.
fn resolution(v: &V) -> BTreeMap<String, Vec<Option<String>>> {
    let tree = list_tree(&v.root).unwrap();
    tree.entries
        .iter()
        .filter(|e| !e.is_dir && (e.path.ends_with(".md") || e.path.ends_with(".markdown")))
        .map(|e| {
            let abs = v.abs(&e.path);
            let links = v.index.outgoing_links(Path::new(&abs)).into_iter().map(|l| l.resolved).collect();
            (abs, links)
        })
        .collect()
}

fn moved_abs(path: &str, from: &str, to: &str) -> String {
    let sep = if cfg!(windows) { '\\' } else { '/' };
    if path == from {
        return to.to_string();
    }
    match path.strip_prefix(&format!("{from}{sep}")) {
        Some(rest) => format!("{to}{sep}{rest}"),
        None => path.to_string(),
    }
}

#[test]
fn every_link_keeps_its_target_through_random_renames_and_moves() {
    let mut checked_links = 0;
    let mut applied = 0;
    for seed in [7u64, 99, 2024, 31337] {
        let (v, folders) = generated_vault(seed);
        let mut rng = Rng(seed ^ 0x9e37_79b9);
        let new_stems = ["Renamed", "Autre nom", "Note (2)", "Été bis", "Same", "x.y", "New name"];
        for _ in 0..12 {
            let tree = list_tree(&v.root).unwrap();
            let entries: Vec<_> = tree.entries.iter().filter(|e| !e.path.ends_with(".png") || rng.below(4) == 0).collect();
            let entry = rng.pick(&entries);
            let name = entry.path.rsplit('/').next().unwrap().to_string();
            let mut dest_folders: Vec<String> = vec![String::new()];
            dest_folders.extend(tree.entries.iter().filter(|e| e.is_dir).map(|e| e.path.clone()));
            let req = if rng.below(2) == 0 {
                // Rename.
                let stem = rng.pick(&new_stems);
                let new = if entry.is_dir {
                    stem.to_string()
                } else {
                    let ext = name.rfind('.').map_or("", |i| &name[i..]);
                    format!("{stem}{ext}")
                };
                v.rename(&entry.path, &new)
            } else {
                v.req(&entry.path, rng.pick(&dest_folders), &name)
            };
            let _ = &folders;
            let before = resolution(&v);
            let plan = match v.plan(&req) {
                Ok(plan) => plan,
                Err(e) => {
                    assert!(
                        matches!(code(&e), Some(ErrorCode::Exists | ErrorCode::InvalidTarget | ErrorCode::InvalidName)),
                        "{e}"
                    );
                    continue;
                }
            };
            let warned: Vec<String> = plan
                .warnings()
                .iter()
                .filter(|w| matches!(w.kind, WarningKind::NotRewritable | WarningKind::NowResolved))
                .filter_map(|w| w.path.as_ref().map(|p| p.to_string_lossy().into_owned()))
                .collect();
            let (from, to) = (plan.source().to_string_lossy().into_owned(), plan.dest().to_string_lossy().into_owned());
            let out = v.apply(plan).unwrap();
            assert!(out.ended && out.skipped.is_empty(), "{out:?}");
            applied += 1;
            v.reindex();
            let after = resolution(&v);
            for (note, links) in &before {
                if warned.contains(note) {
                    continue;
                }
                let now = &after[&moved_abs(note, &from, &to)];
                assert_eq!(now.len(), links.len(), "{note}");
                for (i, (was, is)) in links.iter().zip(now).enumerate() {
                    let expected = was.as_ref().map(|t| moved_abs(t, &from, &to));
                    assert_eq!(is, &expected, "seed {seed}, {from} -> {to}: link {i} of {note}");
                    checked_links += 1;
                }
            }
        }
    }
    assert!(applied >= 20, "{applied} operations applied");
    assert!(checked_links > 2000, "{checked_links} links checked");
}

// ---------------------------------------------------------------------------
// Apply and the journal
// ---------------------------------------------------------------------------

/// A folder move that rewrites notes outside the folder, inside it, and
/// the moved note itself.
fn scenario() -> V {
    vault(&[
        ("a/Note.md", "[[Note]] [i](../b/img.png) [[Other]]\n"),
        ("a/Other.md", "[o](Note.md) [[a/Note]]\n"),
        ("b/img.png", "PNG"),
        ("b/x.md", "\u{feff}[[a/Note]]\r\n[t](../a/Other.md)\r\n"),
        ("y.md", "[[a/Other]] [[Note]]\n"),
        ("z/keep.md", "keep\n"),
        ("c.canvas", r#"{"nodes":[{"id":"1","type":"file","file":"a/Note.md"}]}"#),
    ])
}

fn scenario_request(v: &V) -> MoveRequest {
    v.req("a", "z", "a")
}

#[test]
fn apply_writes_a_journal_that_undo_reverses_byte_for_byte() {
    let v = scenario();
    let before = v.fp();
    let (_, out) = run(&v, &scenario_request(&v));
    assert_eq!(out.edited.len(), 4, "{out:?}");
    assert_eq!(v.read("y.md"), "[[z/a/Other]] [[Note]]\n");
    assert_eq!(v.read("z/a/Note.md"), "[[Note]] [i](../../b/img.png) [[Other]]\n");
    let info = v.info().unwrap();
    assert_eq!((info.state, info.phase, info.edits, info.can_undo), (JournalState::Done, JournalPhase::Apply, 4, true));
    // The journal and its backups are in the data folder, never in the vault.
    let (journal, backups) = journal_paths(&v.ops, &v.roots);
    assert!(journal.starts_with(v.dir.path().join("local")) && backups.join("0.bak").is_file());
    assert!(!v.fp().keys().any(|k| k.ends_with(".jsonl") || k.ends_with(".bak")));

    let back = v.undo().unwrap();
    assert!(back.moved && back.ended && back.skipped.is_empty(), "{back:?}");
    assert_eq!(back.edited.len(), 4);
    // The outcome names the notes where they are after the undo (MV-18):
    // those inside the item went back with it.
    let mut restored: Vec<String> =
        back.edited.iter().map(|n| n.path.strip_prefix(&v.roots).unwrap().to_string_lossy().replace('\\', "/")).collect();
    restored.sort();
    assert!(restored.contains(&"a/Note.md".to_string()) && restored.contains(&"y.md".to_string()), "{restored:?}");
    assert!(!restored.iter().any(|p| p.starts_with("z/")), "{restored:?}");
    for note in &back.edited {
        assert_eq!(fs::read_to_string(&note.path).unwrap(), note.text, "{:?}", note.path);
    }
    let now = v.fp();
    assert_eq!(now.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    for (k, s) in &now {
        assert_eq!(s.as_ref().map(|s| (s.hash, s.size)), before[k].as_ref().map(|s| (s.hash, s.size)), "{k}");
    }
    assert_eq!(v.info().unwrap().state, JournalState::Undone);
    // A second undo changes nothing.
    let again = v.fp();
    assert_eq!(v.undo().unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(v.fp(), again);
}

#[test]
fn the_journal_is_synced_before_the_first_change_and_each_step_before_the_next() {
    // MV-7.
    struct Inspect<'a> {
        v: &'a V,
        seen: Vec<Step>,
    }
    impl Hooks for Inspect<'_> {
        fn before_step(&mut self, step: Step) -> Result<()> {
            let text = self.v.journal_text();
            let lines: Vec<&str> = text.lines().collect();
            match step {
                Step::Backup(_) | Step::Header => assert!(text.is_empty(), "no header before the backups"),
                Step::Move => {
                    assert_eq!(lines.len(), 1, "the header, alone");
                    assert!(self.v.exists("a") && !self.v.exists("z/a"), "nothing moved yet");
                    let header: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
                    let (_, backups) = journal_paths(&self.v.ops, &self.v.roots);
                    for e in header["edits"].as_array().unwrap() {
                        let bak = fs::read(backups.join(e["backup"].as_str().unwrap())).unwrap();
                        assert_eq!(bak.len() as u64, e["before"]["len"].as_u64().unwrap());
                        assert_eq!(rocksy_core::paths::fnv1a64(&bak), e["before"]["fnv"].as_u64().unwrap());
                    }
                }
                Step::Edit(i) => assert_eq!(lines.len(), 2 + i, "header, move, then one line per note"),
                Step::End => assert!(lines.last().unwrap().contains("\"edit\"")),
                _ => {}
            }
            self.seen.push(step);
            Ok(())
        }
    }
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let mut hooks = Inspect { v: &v, seen: Vec::new() };
    apply(plan, &v.index, &v.guard(), &v.ops, &mut hooks).unwrap();
    assert!(hooks.seen.contains(&Step::Move) && hooks.seen.contains(&Step::End));
    let lines: Vec<String> = v.journal_text().lines().map(String::from).collect();
    assert_eq!(lines.len(), 1 + 1 + 4 + 1);
    assert_eq!(lines[1], r#"{"move":"done"}"#);
    assert_eq!(lines[2], r#"{"edit":0,"r":"done"}"#);
    assert_eq!(lines[6], r#"{"end":"done"}"#);
}

/// Stops the run at the `at`-th step, as a crash would; records the steps.
struct FailAt {
    at: usize,
    seen: Vec<Step>,
}

impl Hooks for FailAt {
    fn before_step(&mut self, step: Step) -> Result<()> {
        self.seen.push(step);
        if self.seen.len() - 1 == self.at {
            return Err(ApiError::io(format!("injected fault at {step:?}")));
        }
        Ok(())
    }
}

fn content(fp: &Fp) -> BTreeMap<String, Option<(u64, u64)>> {
    fp.iter().map(|(k, s)| (k.clone(), s.as_ref().map(|s| (s.hash, s.size)))).collect()
}

/// Runs undo once more, without a fault: it must reach its end (or find
/// nothing to undo, when the fault came before the commit point).
fn undo_to_the_end(v: &V) {
    match v.undo() {
        Ok(out) => assert!(out.ended, "undo did not end: {out:?}"),
        Err(e) => assert_eq!(e.kind, ErrorKind::NotFound, "undo failed: {e}"),
    }
}

#[test]
fn a_fault_at_any_step_of_apply_or_undo_is_undone_byte_for_byte() {
    // MV-8: count the steps of a clean apply and of a clean undo.
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let mut count = FailAt { at: usize::MAX, seen: Vec::new() };
    v.apply_with(plan, &mut count).unwrap();
    let apply_steps = count.seen.clone();
    let mut count = FailAt { at: usize::MAX, seen: Vec::new() };
    v.undo_with(&mut count).unwrap();
    let undo_steps = count.seen.clone();
    assert!(apply_steps.len() >= 15 && undo_steps.len() >= 9, "{apply_steps:?} {undo_steps:?}");

    let mut runs = 0;
    for (k, step) in apply_steps.iter().enumerate() {
        // Undo without a fault, then with a fault at each of its steps.
        for j in std::iter::once(usize::MAX).chain(0..undo_steps.len()) {
            let v = scenario();
            let before = v.fp();
            let plan = v.plan(&scenario_request(&v)).unwrap();
            let mut hooks = FailAt { at: k, seen: Vec::new() };
            let err = v.apply_with(plan, &mut hooks).unwrap_err();
            assert!(err.message.contains("injected"), "{err}");
            if j != usize::MAX {
                let mut hooks = FailAt { at: j, seen: Vec::new() };
                let _ = v.undo_with(&mut hooks);
            }
            undo_to_the_end(&v);
            assert_eq!(content(&v.fp()), content(&before), "fault at apply step {k} ({step:?}), undo step {j}");
            // Nothing left to do: a further undo changes nothing.
            let settled = v.fp();
            assert!(v.undo().is_err());
            assert_eq!(v.fp(), settled);
            runs += 1;
        }
    }
    assert!(runs > 100, "{runs}");
}

#[test]
fn an_interrupted_journal_blocks_the_next_operation_until_undone_or_dismissed() {
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let mut hooks = FailAt { at: usize::MAX, seen: Vec::new() };
    // Stop right after the move.
    let steps = {
        v.apply_with(plan, &mut hooks).unwrap();
        hooks.seen.clone()
    };
    v.undo().unwrap();
    v.reindex();
    let at = steps.iter().position(|s| *s == Step::MoveLine).unwrap();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    v.apply_with(plan, &mut FailAt { at, seen: Vec::new() }).unwrap_err();
    let info = v.info().unwrap();
    assert_eq!((info.state, info.phase, info.can_undo), (JournalState::Interrupted, JournalPhase::Apply, true));
    v.reindex();
    let plan = v.plan(&v.rename("y.md", "w.md")).unwrap();
    assert_eq!(code(&v.apply(plan).unwrap_err()), Some(ErrorCode::Busy));
    // An interrupted undo too.
    let undo_at = 1;
    let _ = v.undo_with(&mut FailAt { at: undo_at, seen: Vec::new() });
    let info = v.info().unwrap();
    assert_eq!((info.state, info.phase), (JournalState::Interrupted, JournalPhase::Undo));
    // Dismiss: the files stay as they are, the journal and backups go.
    let state = v.fp();
    dismiss(&v.ops, &v.roots).unwrap();
    assert_eq!(v.fp(), state);
    assert!(v.info().is_none());
    let (journal, backups) = journal_paths(&v.ops, &v.roots);
    assert!(!journal.exists() && !backups.exists());
    // The next operation runs, and replaces an ended journal.
    v.reindex();
    run(&v, &v.rename("y.md", "w.md"));
    let first = v.info().unwrap().id;
    v.reindex();
    run(&v, &v.rename("w.md", "y.md"));
    assert_ne!(v.info().unwrap().id, first);
}

#[test]
fn a_line_cut_by_a_crash_is_ignored_and_closed() {
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let at = 7; // somewhere after the move
    v.apply_with(plan, &mut FailAt { at, seen: Vec::new() }).unwrap_err();
    let (journal, _) = journal_paths(&v.ops, &v.roots);
    let mut text = fs::read_to_string(&journal).unwrap();
    text.push_str("{\"edit\":1,\"r\":\"do");
    fs::write(&journal, &text).unwrap();
    assert_eq!(v.info().unwrap().state, JournalState::Interrupted);
    undo_to_the_end(&v);
    assert_eq!(v.info().unwrap().state, JournalState::Undone);
    assert!(v.journal_text().lines().all(|l| l.starts_with('{')));
}

#[test]
fn a_note_changed_since_the_plan_is_never_written() {
    // MV-5, three moments: before apply, before its rewrite, right before
    // the rename of its atomic write (the modification time check).
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    fs::write(v.root.join("y.md"), "edited by someone else [[a/Other]]\n").unwrap();
    let out = v.apply(plan).unwrap();
    assert_eq!(v.read("y.md"), "edited by someone else [[a/Other]]\n");
    assert_eq!(out.skipped.len(), 1);
    assert_eq!(out.skipped[0].reason, SkipReason::Changed);
    assert_eq!(v.info().unwrap().state, JournalState::DoneWithIssues);
    assert_eq!(v.info().unwrap().edits, 3, "a changed note is not in the header");

    struct Meddle {
        root: PathBuf,
        at: Step,
    }
    impl Hooks for Meddle {
        fn before_step(&mut self, step: Step) -> Result<()> {
            if step == self.at {
                let path = self.root.join("y.md");
                fs::write(&path, "late edit\n").unwrap();
                let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
                fs::OpenOptions::new().write(true).open(&path).unwrap().set_modified(later).unwrap();
            }
            Ok(())
        }
    }
    for moment in ["Edit", "EditRename"] {
        let v = scenario();
        let plan = v.plan(&scenario_request(&v)).unwrap();
        let i = plan.edits().iter().position(|e| e.path_before.ends_with("y.md")).unwrap();
        let at = if moment == "Edit" { Step::Edit(i) } else { Step::EditRename(i) };
        let out = v.apply_with(plan, &mut Meddle { root: v.root.clone(), at }).unwrap();
        assert_eq!(v.read("y.md"), "late edit\n", "{moment}");
        assert_eq!(out.skipped.len(), 1, "{moment}: {out:?}");
        assert_eq!(out.skipped[0].reason, SkipReason::Changed);
        assert!(!v.fp().keys().any(|k| k.ends_with(".rocksy-tmp")), "no temporary file left");
        // Undo leaves that note alone too: its hash is not the written one.
        let back = v.undo().unwrap();
        assert_eq!(v.read("y.md"), "late edit\n");
        assert!(back.skipped.iter().any(|s| s.path.ends_with("y.md") && s.reason == SkipReason::Changed));
    }
}

#[test]
fn undo_never_writes_a_note_changed_since_nor_recreates_a_missing_one() {
    // MV-9.
    let v = scenario();
    let before = v.fp();
    run(&v, &scenario_request(&v));
    fs::write(v.root.join("y.md"), "mine now\n").unwrap();
    fs::remove_file(v.root.join("b/x.md")).unwrap();
    let back = v.undo().unwrap();
    assert!(back.ended);
    assert_eq!(v.read("y.md"), "mine now\n");
    assert!(!v.exists("b/x.md"), "never recreated");
    let mut reasons: Vec<(String, SkipReason)> =
        back.skipped.iter().map(|s| (rel_of(&v, &s.path), s.reason)).collect();
    reasons.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(reasons, [("b/x.md".to_string(), SkipReason::Changed), ("y.md".to_string(), SkipReason::Changed)]);
    assert_eq!(v.info().unwrap().state, JournalState::Undone);
    // The rest is back as it was.
    assert_eq!(fs::read(v.root.join("a/Note.md")).unwrap(), b"[[Note]] [i](../b/img.png) [[Other]]\n");
    assert_eq!(v.fp()["a/Other.md"].as_ref().unwrap().hash, before["a/Other.md"].as_ref().unwrap().hash);
}

#[test]
fn a_failed_move_leaves_the_vault_unchanged_and_no_journal() {
    // MV-10: the destination folder disappears right before the rename.
    struct Vanish(PathBuf);
    impl Hooks for Vanish {
        fn before_step(&mut self, step: Step) -> Result<()> {
            if step == Step::Move {
                fs::remove_dir(&self.0).unwrap();
            }
            Ok(())
        }
    }
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[a/Note]]"), ("z/", "")]);
    let plan = v.plan(&v.req("a/Note.md", "z", "Note.md")).unwrap();
    let mut expected = v.fp();
    expected.remove("z/");
    let err = v.apply_with(plan, &mut Vanish(v.root.join("z"))).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound, "{err}");
    assert_eq!(v.fp(), expected);
    assert!(v.info().is_none());
    assert!(!journal_paths(&v.ops, &v.roots).1.exists(), "no backup left");
}

#[test]
fn apply_never_replaces_and_moves_by_renaming() {
    // MV-4. A destination that appears after the plan.
    let v = vault(&[("a/Note.md", "x"), ("b/x.md", "[[a/Note]]"), ("z/", "")]);
    let plan = v.plan(&v.req("a/Note.md", "z", "Note.md")).unwrap();
    fs::write(v.root.join("z/note.md"), "intruder").unwrap();
    let before = v.fp();
    assert_eq!(code(&v.apply(plan).unwrap_err()), Some(ErrorCode::Exists));
    assert_eq!(v.fp(), before);
    assert!(v.info().is_none());

    // One that appears in the last moment, after the commit point: the
    // rename refuses, the intruder stays, the journal says it is unclear.
    struct Intrude(PathBuf);
    impl Hooks for Intrude {
        fn before_step(&mut self, step: Step) -> Result<()> {
            if step == Step::Move {
                fs::write(&self.0, "intruder").unwrap();
            }
            Ok(())
        }
    }
    let v = vault(&[("a/Note.md", "[[Note]] self"), ("b/x.md", "[[a/Note]]"), ("z/", "")]);
    let plan = v.plan(&v.req("a/Note.md", "z", "Note.md")).unwrap();
    let err = v.apply_with(plan, &mut Intrude(v.root.join("z/Note.md"))).unwrap_err();
    assert_eq!(code(&err), Some(ErrorCode::Exists));
    assert_eq!(v.read("z/Note.md"), "intruder");
    assert_eq!(v.read("a/Note.md"), "[[Note]] self");
    assert_eq!(v.info().unwrap().state, JournalState::Interrupted);
    let out = v.undo().unwrap();
    assert!(!out.ended && out.error.is_some(), "the item cannot be told apart: {out:?}");
    assert_eq!(v.read("z/Note.md"), "intruder");
    assert_eq!(v.read("b/x.md"), "[[a/Note]]");
    dismiss(&v.ops, &v.roots).unwrap();

    // A move is a rename: the same file (inode), never a copy.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let v = vault(&[("a/Note.md", "x"), ("z/", "")]);
        let ino = fs::metadata(v.root.join("a/Note.md")).unwrap().ino();
        run(&v, &v.req("a", "z", "a"));
        assert_eq!(fs::metadata(v.root.join("z/a/Note.md")).unwrap().ino(), ino);
    }
}

#[test]
fn plans_are_refused_when_the_index_does_not_match_or_beyond_the_caps() {
    // MV-11. A note changed on disk since it was indexed.
    let v = scenario();
    fs::write(v.root.join("y.md"), "[[a/Other]] [[Note]] more\n").unwrap();
    assert_eq!(code(&v.plan(&scenario_request(&v)).unwrap_err()), Some(ErrorCode::IndexNotReady));
    // Same size and time, other links: the rescan disagrees with the index.
    let v = scenario();
    let path = v.root.join("y.md");
    let meta = fs::metadata(&path).unwrap();
    fs::write(&path, "[[a/Other]] [[Nope]]\n").unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), meta.len());
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_modified(meta.modified().unwrap()).unwrap();
    assert_eq!(code(&v.plan(&scenario_request(&v)).unwrap_err()), Some(ErrorCode::IndexNotReady));
    // A file the index does not know.
    let v = scenario();
    fs::write(v.root.join("new.png"), "x").unwrap();
    assert_eq!(code(&v.plan(&scenario_request(&v)).unwrap_err()), Some(ErrorCode::IndexNotReady));
    // A tree read from a snapshot.
    let v = scenario();
    let mut tree = list_tree(&v.root).unwrap();
    tree.from_snapshot = true;
    assert_eq!(code(&VaultGuard::new(&v.roots, &tree).unwrap_err()), Some(ErrorCode::IndexNotReady));
    // While a reconcile runs.
    let v = scenario();
    let data = v.dir.path().join("local");
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        s.spawn(|| {
            let tx = std::sync::Mutex::new(Some(tx));
            let go = std::sync::Mutex::new(go_rx);
            v.index
                .reconcile(&data, &v.root, BuildOptions::default(), &CancelToken::new(), |_| {
                    if let Some(tx) = tx.lock().unwrap().take() {
                        tx.send(()).unwrap();
                        let _ = go.lock().unwrap().recv();
                    }
                })
                .unwrap();
        });
        rx.recv().unwrap();
        assert!(v.index.is_reconciling());
        assert_eq!(code(&v.plan(&scenario_request(&v)).unwrap_err()), Some(ErrorCode::IndexNotReady));
        go_tx.send(()).unwrap();
    });
    let local = fs::read_dir(&data).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert!(!local.contains(&OPS_DIR.to_string()), "no journal from a refused plan: {local:?}");

    // Caps: notes and links rewritten.
    let mut files: Vec<(String, String)> = vec![("a/Note.md".into(), String::new())];
    for i in 0..1001 {
        files.push((format!("n/{i}.md"), "[[a/Note]]".into()));
    }
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let v = vault(&refs);
    let before = v.fp();
    assert_eq!(code(&v.plan(&v.rename("a/Note.md", "New.md")).unwrap_err()), Some(ErrorCode::TooMany));
    assert_eq!(v.fp(), before);
    let many = "[[a/Note]] ".repeat(20_001);
    let v = vault(&[("a/Note.md", ""), ("b.md", &many)]);
    assert_eq!(code(&v.plan(&v.rename("a/Note.md", "New.md")).unwrap_err()), Some(ErrorCode::TooMany));
    // Moved files.
    let v = vault(&[("big/", "")]);
    for i in 0..10_001 {
        fs::write(v.root.join(format!("big/{i}.png")), "").unwrap();
    }
    fs::create_dir_all(v.root.join("z")).unwrap();
    v.reindex();
    assert_eq!(code(&v.plan(&v.req("big", "z", "big")).unwrap_err()), Some(ErrorCode::TooMany));
}

#[test]
fn apply_refuses_a_stale_plan() {
    // The links of the vault changed after the plan.
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    v.index.update_file(&v.root.join("y.md"), "[[other]]\n");
    let before = v.fp();
    assert_eq!(code(&v.apply(plan).unwrap_err()), Some(ErrorCode::PlanStale));
    assert_eq!(v.fp(), before);
    assert!(v.info().is_none());
    // A plan made for another vault.
    let v = scenario();
    let other = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let err = apply(plan, &other.index, &other.guard(), &other.ops, &mut NoHooks).unwrap_err();
    assert_eq!(code(&err), Some(ErrorCode::PlanStale));
}

#[test]
fn the_journal_never_lives_in_the_vault_and_goes_with_it() {
    // MV-12.
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let inside = v.root.join(".rocksy-ops");
    let err = apply(plan, &v.index, &v.guard(), &inside, &mut NoHooks).unwrap_err();
    assert_eq!(code(&err), Some(ErrorCode::Protected));
    assert!(!inside.exists());
    assert_eq!(code(&undo(&inside, &v.guard(), &mut NoHooks).unwrap_err()), Some(ErrorCode::Protected));

    // remove_vault purges the journal and its backups with the other
    // derived data.
    let (_, _) = run(&v, &scenario_request(&v));
    let (journal, backups) = journal_paths(&v.ops, &v.roots);
    assert!(journal.is_file() && backups.is_dir());
    let local = v.dir.path().join("local");
    assert_eq!(purge_vault_data(&local, &v.root).unwrap(), 2);
    assert!(!journal.exists() && !backups.exists());
}

#[test]
fn moved_paths_are_tombstoned_with_open_documents_last() {
    let t = Tombstones::with_limits(std::time::Duration::from_secs(60), 3);
    let files: Vec<(PathBuf, PathBuf)> =
        ["/v/a/1.md", "/v/a/open.md", "/v/a/2.md", "/v/a/3.md", "/v/a/4.md"].iter().map(|p| (PathBuf::from(p), PathBuf::from(p.replace("/a/", "/z/")))).collect();
    tombstone_moved(&t, &files, &|p: &Path| p.ends_with("open.md"));
    assert!(t.contains("/v/a/open.md"), "an open document is never the one dropped");
    assert_eq!(t.len(), 3);
}

#[test]
fn hooks_see_every_moved_file() {
    struct Seen(Vec<(PathBuf, PathBuf)>);
    impl Hooks for Seen {
        fn moved(&mut self, _from: &Path, _to: &Path, files: &[(PathBuf, PathBuf)]) {
            self.0.extend_from_slice(files);
        }
    }
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    assert_eq!(plan.moved_files(), 2);
    let touched = plan.touched();
    assert!(touched.contains(&PathBuf::from(v.abs("y.md"))) && touched.contains(&PathBuf::from(v.abs("a/Note.md"))));
    let mut seen = Seen(Vec::new());
    v.apply_with(plan, &mut seen).unwrap();
    let mut rels: Vec<(String, String)> = seen.0.iter().map(|(a, b)| (rel_of(&v, a), rel_of(&v, b))).collect();
    rels.sort();
    assert_eq!(rels, [("a/Note.md".into(), "z/a/Note.md".into()), ("a/Other.md".into(), "z/a/Other.md".into())]);
    let mut seen = Seen(Vec::new());
    v.undo_with(&mut seen).unwrap();
    let mut rels: Vec<(String, String)> = seen.0.iter().map(|(a, b)| (rel_of(&v, a), rel_of(&v, b))).collect();
    rels.sort();
    assert_eq!(rels, [("z/a/Note.md".into(), "a/Note.md".into()), ("z/a/Other.md".into(), "a/Other.md".into())]);
}

#[test]
fn guards_refuse_what_a_move_may_never_touch() {
    let v = vault(&[("a/Note.md", ""), ("a/sub/x.md", ""), (".obsidian/app.json", "{}"), ("b/", ""), ("n/.obsidian/x.json", "{}")]);
    let refused = |req: MoveRequest| v.plan(&req).unwrap_err();
    assert_eq!(code(&refused(v.req("", "b", "x"))), Some(ErrorCode::Protected), "the root");
    assert_eq!(code(&refused(v.req(".obsidian", "b", ".obsidian"))), Some(ErrorCode::Protected));
    assert_eq!(code(&refused(v.req("a", "a/sub", "a"))), Some(ErrorCode::InvalidTarget), "into itself");
    assert_eq!(code(&refused(v.rename("a/Note.md", "Note.md"))), Some(ErrorCode::InvalidTarget), "nothing changes");
    assert_eq!(code(&refused(v.rename("a/Note.md", "Note.txt"))), Some(ErrorCode::InvalidName), "extension");
    assert_eq!(code(&refused(v.rename("a/Note.md", "a#b.md"))), Some(ErrorCode::InvalidName));
    assert_eq!(code(&refused(v.req("n", "b", "n"))), Some(ErrorCode::Protected), "a nested vault");
    fs::write(v.root.join("b/note.md"), "").unwrap();
    v.reindex();
    assert_eq!(code(&refused(v.req("a/Note.md", "b", "Note.md"))), Some(ErrorCode::Exists), "any case");
}

// ---------------------------------------------------------------------------
// Write review (adversarial): inputs built to corrupt, lose or retarget
// ---------------------------------------------------------------------------

/// Applies `req` through `run` (only planned bytes change), reindexes, and
/// checks that every link of every note not warned about resolves to the
/// moved target or to its unchanged target.
fn run_and_check_links(v: &V, req: &MoveRequest) -> (Vec<MoveWarning>, Outcome) {
    let before = resolution(v);
    let (warnings, out) = run(v, req);
    let warned: Vec<String> = warnings
        .iter()
        .filter(|w| matches!(w.kind, WarningKind::NotRewritable | WarningKind::NowResolved))
        .filter_map(|w| w.path.as_ref().map(|p| p.to_string_lossy().into_owned()))
        .collect();
    let (from, to) = (out.source.to_string_lossy().into_owned(), out.dest.to_string_lossy().into_owned());
    v.reindex();
    let after = resolution(v);
    for (note, links) in &before {
        if warned.contains(note) {
            continue;
        }
        let now = &after[&moved_abs(note, &from, &to)];
        assert_eq!(now.len(), links.len(), "{note}: links lost or gained");
        for (i, (was, is)) in links.iter().zip(now).enumerate() {
            let expected = was.as_ref().map(|t| moved_abs(t, &from, &to));
            assert_eq!(is, &expected, "{from} -> {to}: link {i} of {note}");
        }
    }
    (warnings, out)
}

#[test]
fn review_multibyte_bom_crlf_and_table_pipes_keep_every_other_byte() {
    let text = "\u{feff}---\r\ntitre: \"😀 [[Note|été]]\"\r\nup: \"[[Note]]\" # commentaire\r\nliste:\r\n  - \"[[Note]]\"\r\n  - '[[Note#Tête]]'\r\ntags: [été, 😀x]\r\n---\r\n😀😀 [[Note#Tête|é]] ![[Note]] [é](../a/Note.md \"t😀\")\r\n| a | [[Note\\|alias]] | ✓ |\r\n\u{00a0}[[a/Note]]\u{2003}[x](<../a/Note.md>)\r\nfin sans saut 😀";
    let v = vault(&with(&[("b/x.md", text), ("b/é😀.md", "[[Note]]")]));
    let tags_before = rocksy_core::file_tags("x", text).into_iter().map(|f| f.tag).collect::<Vec<_>>();
    let (w, _) = run_and_check_links(&v, &v.rename("a/Note.md", "Ñoël 😀 (2).md"));
    assert!(w.is_empty(), "{w:?}");
    let now = v.read("b/x.md");
    assert_eq!(
        now,
        text.replace("[[Note", "[[Ñoël 😀 (2)")
            .replace("[[a/Note]]", "[[a/Ñoël 😀 (2)]]")
            .replace("(../a/Note.md \"", "(../a/Ñoël%20😀%20%282%29.md \"")
            .replace("<../a/Note.md>", "<../a/Ñoël 😀 (2).md>")
    );
    let tags_after = rocksy_core::file_tags("x", &now).into_iter().map(|f| f.tag).collect::<Vec<_>>();
    assert_eq!(tags_before, tags_after, "frontmatter still reads the same");
}

#[test]
fn review_nested_and_overlapping_link_spans() {
    let text = "[[[Note]]](../a/Note.md) [![[Note]]](../a/Note.md) [a [b [[Note]]](../a/Note.md)](../a/Note.md) [[Note|[x](../a/Note.md)]] [![i](../a/Note.md)](<../a/Note.md>) [[Note]][[Note]] [](../a/Note.md)\n";
    let v = vault(&with(&[("b/x.md", text)]));
    run_and_check_links(&v, &v.rename("a/Note.md", "New.md"));
    // Every link the scanner sees is rewritten. `[[[Note]]](...)` and a
    // Markdown link inside a wikilink alias are not links of the index
    // (lot D's scanner): they stay as written, like any other text.
    let now = v.read("b/x.md");
    let spans = rocksy_core::tags::link_spans(&now);
    assert_eq!(spans.len(), rocksy_core::tags::link_spans(text).len());
    // `[[[Note]]]` holds the unresolved wikilink `[Note`, left as is.
    assert_eq!(
        now,
        "[[[Note]]](../a/Note.md) [![[New]]](../a/New.md) [a [b [[New]]](../a/New.md)](../a/New.md) [[New|[x](../a/Note.md)]] [![i](../a/New.md)](<../a/New.md>) [[New]][[New]] [](../a/New.md)\n"
    );
    assert!(spans.iter().any(|s| &now[s.path.clone()] == "[Note"));
}

#[test]
fn review_frontmatter_names_that_yaml_would_misread() {
    let text = "---\nup: \"[[Note]]\"\nalt: '[[Note]]'\nmap: {k: \"[[Note]]\", j: '[[Note]]'}\nseq: [\"[[Note]]\", '[[Note]]']\ntags: [projet, x/y]\n---\n[[Note]]\n";
    for name in ["a, b & c.md", "100% @x!.md", "l'x {1}.md", "q\u{2019}r.md", "x: y.md"] {
        let v = vault(&with(&[("b/x.md", text)]));
        let req = v.rename("a/Note.md", name);
        let plan = match v.plan(&req) {
            Ok(p) => p,
            Err(e) => {
                assert_eq!(code(&e), Some(ErrorCode::InvalidName), "{name}: {e}");
                continue;
            }
        };
        drop(plan);
        let tags_before = rocksy_core::file_tags("x", text).into_iter().map(|f| f.tag).collect::<Vec<_>>();
        run_and_check_links(&v, &req);
        let now = v.read("b/x.md");
        let tags_after = rocksy_core::file_tags("x", &now).into_iter().map(|f| f.tag).collect::<Vec<_>>();
        assert_eq!(tags_before, tags_after, "{name}: {now}");
        // Every link of the frontmatter is still seen.
        assert_eq!(rocksy_core::tags::link_spans(&now).len(), rocksy_core::tags::link_spans(text).len(), "{name}: {now}");
    }
}

#[test]
fn review_ambiguous_names_and_capture_by_a_moved_file() {
    // [[Note]] resolves to a/Note.md (same length as c/Note.md, code point
    // order). Moving a/Note.md deeper makes c/Note.md the shortest: the link
    // must follow a/Note.md. Links to c/Note.md must keep c/Note.md even when
    // a moved file would capture them.
    let v = vault(&with(&[
        ("c/Note.md", "c"),
        ("deep/er/", ""),
        ("b/x.md", "[[Note]] [[c/Note]] [t](../c/Note.md) [u](Note.md)\n"),
        ("Other.md", "[[Note]]"),
    ]));
    run_and_check_links(&v, &v.req("a/Note.md", "deep/er", "Note.md"));
    // A root note named like the bare link captures everything by the root rule.
    let v = vault(&with(&[("c/Note.md", "c"), ("b/x.md", "[[Note]] [[c/Note]] [t](Note.md) [r](/c/Note.md)\n"), ("y2.md", "")]));
    run_and_check_links(&v, &v.req("c/Note.md", "", "Note.md"));
}

#[test]
fn review_case_only_folder_rename_with_paths_inside() {
    // A case-only rename changes no resolution: it must rewrite nothing,
    // whatever the form of the links inside the renamed folder (MV-14).
    let v = vault(&[
        ("B/x.md", "[[sub/img.png]] [[B/sub/img]] [t](sub/img.png) [[./sub/img.png]] [[x]]\n"),
        ("B/sub/img.png", "PNG"),
        ("y.md", "[[B/x]] [[b/x]] [t](B/x.md) [[sub/img.png]]\n"),
    ]);
    let plan = v.plan(&v.rename("B", "b")).unwrap();
    assert!(plan.case_only());
    assert!(plan.edits().is_empty(), "{:?}", plan.edits());
    let (_, out) = run(&v, &v.rename("B", "b"));
    assert!(out.edited.is_empty());
    // And back by undo, the old case on disk.
    let back = v.undo().unwrap();
    assert!(back.ended && back.moved, "{back:?}");
    let names: Vec<String> =
        fs::read_dir(&v.root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(names.contains(&"B".to_string()) && !names.contains(&"b".to_string()), "{names:?}");
}

#[test]
fn review_folder_move_leaves_links_that_still_resolve_the_same_way() {
    // Links between notes of a moved folder that resolve through the folder
    // of the note keep resolving that way: nothing to rewrite in them.
    let v = vault(&[
        ("p/x.md", "[[sub/y]] [t](sub/y.md) [[./sub/y]] [[y]]\n"),
        ("p/sub/y.md", "[[../x]] [u](../x.md)\n"),
        ("z/", ""),
    ]);
    let plan = v.plan(&v.req("p", "z", "p")).unwrap();
    let edited: Vec<String> = plan.edits().iter().map(|e| rel_of(&v, &e.path_before)).collect();
    drop(plan);
    run_and_check_links(&v, &v.req("p", "z", "p"));
    assert_eq!(v.read("z/p/x.md"), "[[sub/y]] [t](sub/y.md) [[./sub/y]] [[y]]\n", "edited: {edited:?}");
    assert_eq!(v.read("z/p/sub/y.md"), "[[../x]] [u](../x.md)\n");
}

#[test]
fn review_undo_restores_no_link_when_the_way_back_is_taken() {
    // After a rename, a new note takes the old name. Undo cannot move the
    // item back; it must not first rewrite the backlinks to the old name,
    // which would hand them to the new note.
    let v = vault(&with(&[("b/x.md", "[[Note]] [t](../a/Note.md)\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    assert_eq!(v.read("b/x.md"), "[[New]] [t](../a/New.md)\n");
    fs::write(v.root.join("a/Note.md"), "a new note\n").unwrap();
    let before = v.fp();
    let out = v.undo().unwrap();
    assert!(!out.ended && out.error.is_some(), "{out:?}");
    assert_eq!(content(&v.fp()), content(&before), "nothing changed in the vault");
    assert_eq!(v.read("b/x.md"), "[[New]] [t](../a/New.md)\n");
    assert!(v.info().unwrap().can_undo);
    // Once the way is free again, undo completes.
    fs::remove_file(v.root.join("a/Note.md")).unwrap();
    let out = v.undo().unwrap();
    assert!(out.ended, "{out:?}");
    assert_eq!(v.read("b/x.md"), "[[Note]] [t](../a/Note.md)\n");
    assert!(v.exists("a/Note.md") && !v.exists("a/New.md"));

    // The item was moved away by someone else (neither path exists).
    let v = vault(&with(&[("b/x.md", "[[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    fs::rename(v.root.join("a/New.md"), v.root.join("a/Elsewhere.md")).unwrap();
    let before = v.fp();
    let out = v.undo().unwrap();
    assert!(!out.ended && out.error.is_some());
    assert_eq!(content(&v.fp()), content(&before));
}

#[test]
fn review_undo_never_overwrites_a_note_changed_during_its_restore() {
    struct Meddle {
        path: PathBuf,
        at: Step,
    }
    impl Hooks for Meddle {
        fn before_step(&mut self, step: Step) -> Result<()> {
            if step == self.at {
                fs::write(&self.path, "typed during the undo\n").unwrap();
                let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
                fs::OpenOptions::new().write(true).open(&self.path).unwrap().set_modified(later).unwrap();
            }
            Ok(())
        }
    }
    for moment in 0..2 {
        let v = scenario();
        run(&v, &scenario_request(&v));
        let journal = v.journal_text();
        let header: serde_json::Value = serde_json::from_str(journal.lines().next().unwrap()).unwrap();
        let i = header["edits"].as_array().unwrap().iter().position(|e| e["path"].as_str().unwrap().ends_with("y.md")).unwrap();
        let at = if moment == 0 { Step::UndoEdit(i) } else { Step::UndoEditRename(i) };
        let out = v.undo_with(&mut Meddle { path: v.root.join("y.md"), at }).unwrap();
        assert_eq!(v.read("y.md"), "typed during the undo\n", "{at:?}");
        assert!(out.skipped.iter().any(|s| s.path.ends_with("y.md") && s.reason == SkipReason::Changed), "{out:?}");
        assert!(!v.fp().keys().any(|k| k.contains("rocksy-tmp")));
    }
}

#[test]
fn review_a_moved_note_changed_after_the_move_is_not_overwritten() {
    struct Meddle(PathBuf);
    impl Hooks for Meddle {
        fn before_step(&mut self, step: Step) -> Result<()> {
            if step == Step::MoveLine {
                fs::write(&self.0, "edited right after the move\n").unwrap();
            }
            Ok(())
        }
    }
    let v = scenario();
    let plan = v.plan(&scenario_request(&v)).unwrap();
    let out = v.apply_with(plan, &mut Meddle(v.root.join("z/a/Note.md"))).unwrap();
    assert_eq!(v.read("z/a/Note.md"), "edited right after the move\n");
    assert!(out.skipped.iter().any(|s| s.path.ends_with("Note.md") && s.reason == SkipReason::Changed));
    let back = v.undo().unwrap();
    assert!(back.ended);
    assert_eq!(v.read("a/Note.md"), "edited right after the move\n", "moved back with the edit");
}

#[test]
fn review_a_tampered_journal_never_writes_outside_the_vault() {
    let v = vault(&with(&[("b/x.md", "[[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    let (journal, backups) = journal_paths(&v.ops, &v.roots);
    let text = fs::read_to_string(&journal).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut header: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    // A note outside the vault holding exactly the rewritten bytes.
    let outside = v.dir.path().join("outside.md");
    fs::write(&outside, v.read("b/x.md")).unwrap();
    header["edits"][0]["path"] = serde_json::json!(outside.to_string_lossy());
    lines[0] = header.to_string();
    fs::write(&journal, lines.join("\n") + "\n").unwrap();
    let out = v.undo().unwrap();
    assert_eq!(fs::read_to_string(&outside).unwrap(), "[[New]]\n", "never written");
    assert!(out.skipped.iter().any(|s| s.reason == SkipReason::Failed));
    assert!(out.ended);

    // A backup name that climbs out of the backup folder; a source and a
    // destination outside the vault.
    let v = vault(&with(&[("b/x.md", "[[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    let (journal, backups2) = journal_paths(&v.ops, &v.roots);
    let _ = backups;
    let evil = v.dir.path().join("evil.bak");
    fs::write(&evil, "[[Evil]]\n").unwrap();
    let text = fs::read_to_string(&journal).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut header: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    header["edits"][0]["backup"] = serde_json::json!("../../evil.bak");
    lines[0] = header.to_string();
    fs::write(&journal, lines.join("\n") + "\n").unwrap();
    assert!(backups2.is_dir());
    let out = v.undo().unwrap();
    assert_eq!(v.read("b/x.md"), "[[New]]\n");
    assert!(out.skipped.iter().any(|s| s.reason == SkipReason::Failed));

    let v = vault(&with(&[("b/x.md", "[[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    let (journal, _) = journal_paths(&v.ops, &v.roots);
    let outside_dir = v.dir.path().join("elsewhere");
    fs::create_dir_all(&outside_dir).unwrap();
    let text = fs::read_to_string(&journal).unwrap();
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let mut header: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    header["source"] = serde_json::json!(outside_dir.join("Note.md").to_string_lossy());
    lines[0] = header.to_string();
    fs::write(&journal, lines.join("\n") + "\n").unwrap();
    let before = v.fp();
    let out = v.undo().unwrap();
    assert!(!out.ended && out.error.is_some());
    assert!(!outside_dir.join("Note.md").exists());
    assert_eq!(content(&v.fp()), content(&before));

    // Garbage, or the journal of another vault: unreadable, only dismiss.
    let v = vault(&with(&[("b/x.md", "[[Note]]\n")]));
    run(&v, &v.rename("a/Note.md", "New.md"));
    let (journal, _) = journal_paths(&v.ops, &v.roots);
    for garbage in ["\u{0}\u{1}garbage", "{\"v\":1}\n", ""] {
        fs::write(&journal, garbage).unwrap();
        let info = v.info().unwrap();
        assert!(info.state == JournalState::Interrupted && !info.can_undo, "{garbage:?}");
        let before = v.fp();
        assert!(v.undo().is_err());
        assert_eq!(v.fp(), before);
        v.reindex();
        let plan = v.plan(&v.rename("y.md", "w.md")).unwrap();
        assert_eq!(code(&v.apply(plan).unwrap_err()), Some(ErrorCode::Busy));
    }
    dismiss(&v.ops, &v.roots).unwrap();
    assert!(v.info().is_none());
}

#[test]
fn review_a_plan_made_before_another_apply_is_refused() {
    // Two plans from the same index; the first is applied. The second was
    // computed on a file set that no longer exists: applying it could hand
    // its rewritten links to a file the first one moved.
    let v = vault(&with(&[("c/New.md", "other"), ("b/x.md", "[[Note]] [[New]]\n"), ("q.md", "[[y]]\n")]));
    let first = v.plan(&v.rename("a/Note.md", "Moved.md")).unwrap();
    let second = v.plan(&v.rename("y.md", "w.md")).unwrap();
    v.apply(first).unwrap();
    let before = v.fp();
    let err = v.apply(second).unwrap_err();
    assert!(matches!(code(&err), Some(ErrorCode::IndexNotReady | ErrorCode::PlanStale)), "{err}");
    assert_eq!(v.fp(), before);
}

#[test]
fn review_a_journal_that_cannot_be_written_stops_the_run_and_undo_still_works() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        struct Lock(PathBuf);
        impl Hooks for Lock {
            fn before_step(&mut self, step: Step) -> Result<()> {
                if step == Step::MoveLine {
                    fs::set_permissions(&self.0, fs::Permissions::from_mode(0o444)).unwrap();
                }
                Ok(())
            }
        }
        let v = scenario();
        let before = v.fp();
        let plan = v.plan(&scenario_request(&v)).unwrap();
        let (journal, _) = journal_paths(&v.ops, &v.roots);
        let err = v.apply_with(plan, &mut Lock(journal.clone())).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Io, "{err}");
        assert!(v.exists("z/a/Note.md"), "moved; nothing rewritten");
        let stuck = v.fp();
        assert!(v.undo().is_err(), "undo cannot write its journal either");
        assert_eq!(v.fp(), stuck, "and then changes nothing");
        fs::set_permissions(&journal, fs::Permissions::from_mode(0o644)).unwrap();
        undo_to_the_end(&v);
        assert_eq!(content(&v.fp()), content(&before));
    }
}

#[test]
fn review_links_inside_a_moved_folder_are_not_followed() {
    #[cfg(unix)]
    {
        // A link to a folder outside the vault, inside the moved folder:
        // moved as an entry, never followed, nothing outside written.
        let v = vault(&with(&[("z/", ""), ("b/x.md", "[[Note]]\n")]));
        let outside = v.dir.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("n.md"), "[[Note]] [[a/Note]]\n").unwrap();
        std::os::unix::fs::symlink(&outside, v.root.join("a/ext")).unwrap();
        v.reindex();
        let plan = v.plan(&v.req("a", "z", "a")).unwrap();
        assert!(plan.edits().iter().all(|e| e.path_before.starts_with(&v.root)));
        let out = v.apply(plan).unwrap();
        assert!(out.ended && out.skipped.is_empty(), "{out:?}");
        assert_eq!(v.read("b/x.md"), "[[Note]]\n");
        assert_eq!(fs::read_to_string(outside.join("n.md")).unwrap(), "[[Note]] [[a/Note]]\n");
        assert!(fs::symlink_metadata(v.root.join("z/a/ext")).unwrap().file_type().is_symlink());
        v.undo().unwrap();
        assert!(fs::symlink_metadata(v.root.join("a/ext")).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(outside.join("n.md")).unwrap(), "[[Note]] [[a/Note]]\n");
    }
}

#[test]
fn review_undo_after_an_interrupted_undo_and_a_new_note_at_the_source() {
    // Undo stopped after restoring the notes and before moving the item
    // back; then a note appears at the source. Running undo again must not
    // overwrite it, and the vault must stay readable.
    let v = scenario();
    run(&v, &scenario_request(&v));
    let mut seen = FailAt { at: usize::MAX, seen: Vec::new() };
    // Count the steps, on a copy of the same run.
    {
        let w = scenario();
        run(&w, &scenario_request(&w));
        w.undo_with(&mut seen).unwrap();
    }
    let at = seen.seen.iter().position(|s| *s == Step::UndoMove).unwrap();
    let _ = v.undo_with(&mut FailAt { at, seen: Vec::new() });
    fs::create_dir_all(v.root.join("a")).unwrap();
    fs::write(v.root.join("a/Note.md"), "someone's new note\n").unwrap();
    let out = v.undo().unwrap();
    assert!(!out.ended && out.error.is_some());
    assert_eq!(v.read("a/Note.md"), "someone's new note\n");
    assert!(v.exists("z/a/Other.md"));
}
