//! Lot E1: the primitives of the file operations on a real vault folder,
//! adversarial cases first. Invariants of `docs/specs/tree-operations.md`.

mod common;

use common::{fingerprint, make_vault, TempDir};
use rocksy_core::{
    copy_file_new, create_dir_new, create_file_new, list_tree, rename_case_only, rename_no_replace,
    ApiError, EntryKind, ErrorCode, ErrorKind, Result, SourceUse, TreeEntry, VaultGuard,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Barrier;

const USES: [SourceUse; 3] = [SourceUse::Move, SourceUse::Copy, SourceUse::Trash];

fn go() -> Result<()> {
    Ok(())
}

struct Vault {
    _dir: TempDir,
    outer: PathBuf,
    root: String,
}

impl Vault {
    fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        let root = make_vault(&dir, "vault");
        dir.write("outside/secret.md", "secret");
        let root = list_tree(&root).unwrap().root;
        Self { outer: dir.path().to_path_buf(), _dir: dir, root }
    }

    /// Absolute path string, as the page builds it from `Tree.root`.
    fn abs(&self, rel: &str) -> String {
        rocksy_core::paths::join_rel(&self.root, rel)
    }

    fn path(&self, rel: &str) -> PathBuf {
        PathBuf::from(self.abs(rel))
    }

    fn guard(&self) -> VaultGuard {
        VaultGuard::new(&self.root, &list_tree(Path::new(&self.root)).unwrap()).unwrap()
    }
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    let err: ApiError = result.expect_err("refusal expected");
    err.code.unwrap_or_else(|| panic!("no code: {err}"))
}

fn kind<T: std::fmt::Debug>(result: Result<T>) -> ErrorKind {
    result.expect_err("refusal expected").kind
}

// --- E1-2: exclusive create ------------------------------------------------

#[test]
fn creation_never_truncates_replaces_or_merges() {
    let v = Vault::new("create");
    let before = fingerprint(&v.outer);
    for rel in ["Accueil.md", "02 Perso/vide.md", "02 Perso", "03 Vide", ".obsidian"] {
        assert_eq!(code(create_file_new(&v.path(rel))), ErrorCode::Exists, "file on {rel}");
        assert_eq!(code(create_dir_new(&v.path(rel))), ErrorCode::Exists, "folder on {rel}");
    }
    assert_eq!(kind(create_file_new(&v.path("absent/a.md"))), ErrorKind::NotFound);
    assert_eq!(kind(create_dir_new(&v.path("absent/sub"))), ErrorKind::NotFound);
    assert_eq!(kind(create_file_new(Path::new("relative.md"))), ErrorKind::Invalid);
    assert_eq!(kind(create_dir_new(Path::new("relative"))), ErrorKind::Invalid);
    assert_eq!(fingerprint(&v.outer), before);

    let stamp = create_file_new(&v.path("03 Vide/New.md")).unwrap();
    assert_eq!(stamp.size, 0);
    create_dir_new(&v.path("03 Vide/Sub")).unwrap();
    let mut after = fingerprint(&v.outer);
    assert_eq!(after.remove("vault/03 Vide/New.md").unwrap().unwrap().size, 0);
    assert_eq!(after.remove("vault/03 Vide/Sub/").unwrap(), None);
    assert_eq!(after, before);
}

/// Runs `attempt` from several threads released together; returns the index of
/// the only success. Every other thread must get `exists`.
fn only_one_wins(threads: usize, attempt: impl Fn(usize) -> Result<()> + Sync) -> usize {
    let barrier = Barrier::new(threads);
    let winner = AtomicUsize::new(usize::MAX);
    let wins = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for i in 0..threads {
            let (barrier, winner, wins, attempt) = (&barrier, &winner, &wins, &attempt);
            s.spawn(move || {
                barrier.wait();
                match attempt(i) {
                    Ok(()) => {
                        wins.fetch_add(1, Ordering::SeqCst);
                        winner.store(i, Ordering::SeqCst);
                    }
                    Err(e) => assert_eq!(e.code, Some(ErrorCode::Exists), "{e}"),
                }
            });
        }
    });
    assert_eq!(wins.load(Ordering::SeqCst), 1);
    winner.load(Ordering::SeqCst)
}

#[test]
fn racing_for_one_destination_has_a_single_winner_and_loses_nothing() {
    const N: usize = 8;
    let dir = TempDir::new("race");
    for round in 0..25 {
        let base = dir.path().join(format!("r{round}"));
        fs::create_dir(&base).unwrap();

        let to = base.join("created.md");
        only_one_wins(N, |_| create_file_new(&to).map(|_| ()));
        let to = base.join("folder");
        only_one_wins(N, |_| create_dir_new(&to));

        for (what, copy) in [("moved", false), ("copied", true)] {
            let sources: Vec<PathBuf> =
                (0..N).map(|i| dir.write(&format!("r{round}/{what}-{i}.md"), format!("source {i}"))).collect();
            let to = base.join(format!("{what}.md"));
            let winner = only_one_wins(N, |i| {
                if copy {
                    copy_file_new(&sources[i], &to, &mut go).map(|_| ())
                } else {
                    rename_no_replace(&sources[i], &to, &mut go)
                }
            });
            assert_eq!(fs::read_to_string(&to).unwrap(), format!("source {winner}"));
            for (i, source) in sources.iter().enumerate() {
                if copy || i != winner {
                    assert_eq!(fs::read_to_string(source).unwrap(), format!("source {i}"), "{what} {i}");
                } else {
                    assert!(!source.exists());
                }
            }
        }
        // Folders onto one name: an empty destination folder is not replaced.
        let folders: Vec<PathBuf> = (0..N)
            .map(|i| {
                let f = base.join(format!("dir-{i}"));
                fs::create_dir(&f).unwrap();
                f
            })
            .collect();
        let to = base.join("dir-target");
        only_one_wins(N, |i| rename_no_replace(&folders[i], &to, &mut go));
        assert_eq!(folders.iter().filter(|f| f.is_dir()).count(), N - 1);
        // No temporary file left by the losing copies.
        assert!(fs::read_dir(&base).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".rocksy-tmp")));
    }
}

// --- E1-3 and E1-6: no replacement ------------------------------------------

#[test]
fn rename_never_replaces_and_leaves_both_sides_on_failure() {
    let v = Vault::new("noreplace");
    v.write_extra("03 Vide/full/x.md", "x");
    fs::create_dir(v.path("03 Vide/empty")).unwrap();
    let before = fingerprint(&v.outer);
    let entries = ["Accueil.md", "02 Perso/vide.md", "02 Perso", "03 Vide/empty", "03 Vide/full"];
    for from in entries {
        for to in entries.iter().chain(&[".obsidian", "Tableau.canvas"]) {
            if from == *to {
                continue;
            }
            let result = rename_no_replace(&v.path(from), &v.path(to), &mut go);
            assert!(result.is_err(), "{from} onto {to}");
            #[cfg(not(windows))]
            if !to.starts_with(&format!("{from}/")) && !from.starts_with(&format!("{to}/")) {
                assert_eq!(code(result), ErrorCode::Exists, "{from} onto {to}");
            }
        }
    }
    // The same name in another case, where the volume ignores case.
    if v.path("ACCUEIL.MD").exists() {
        let other = rename_no_replace(&v.path("02 Perso/vide.md"), &v.path("ACCUEIL.MD"), &mut go);
        assert_eq!(code(other), ErrorCode::Exists);
    }
    assert!(rename_no_replace(&v.path("02 Perso"), &v.path("02 Perso/inside"), &mut go).is_err());
    assert_eq!(kind(rename_no_replace(&v.path("Accueil.md"), &v.path("absent/a.md"), &mut go)), ErrorKind::NotFound);
    assert_eq!(kind(rename_no_replace(&v.path("absent.md"), &v.path("b.md"), &mut go)), ErrorKind::NotFound);
    assert_eq!(code(rename_no_replace(&v.path("Accueil.md"), &v.path("Accueil.md"), &mut go)), ErrorCode::InvalidTarget);
    assert_eq!(fingerprint(&v.outer), before);

    // A free destination: the entry moves with its content and nothing else.
    rename_no_replace(&v.path("02 Perso"), &v.path("03 Vide/Perso"), &mut go).unwrap();
    let after = fingerprint(&v.outer);
    let expected: BTreeMap<_, _> = before
        .into_iter()
        .map(|(k, s)| (k.replace("vault/02 Perso/", "vault/03 Vide/Perso/"), s))
        .collect();
    assert_eq!(after, expected);
}

impl Vault {
    fn write_extra(&self, rel: &str, content: &str) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }
}

#[test]
fn copy_adds_one_identical_file_and_nothing_else() {
    let v = Vault::new("copy");
    let before = fingerprint(&v.outer);
    for to in ["Accueil.md", "02 Perso/vide.md", "02 Perso", ".obsidian/app.json"] {
        let result = copy_file_new(&v.path("01 Travail/Journal.md"), &v.path(to), &mut go);
        assert_eq!(code(result), ErrorCode::Exists, "{to}");
    }
    assert_eq!(code(copy_file_new(&v.path("Accueil.md"), &v.path("Accueil.md"), &mut go)), ErrorCode::Exists);
    assert_eq!(code(copy_file_new(&v.path("02 Perso"), &v.path("copy"), &mut go)), ErrorCode::Protected);
    assert_eq!(kind(copy_file_new(&v.path("absent.md"), &v.path("copy.md"), &mut go)), ErrorKind::NotFound);
    assert_eq!(kind(copy_file_new(&v.path("Accueil.md"), &v.path("absent/copy.md"), &mut go)), ErrorKind::NotFound);
    assert_eq!(fingerprint(&v.outer), before);

    let stamp = copy_file_new(&v.path("_ASSETS/image.png"), &v.path("03 Vide/image.png"), &mut go).unwrap();
    let mut after = fingerprint(&v.outer);
    let copy = after.remove("vault/03 Vide/image.png").unwrap().unwrap();
    let source = before["vault/_ASSETS/image.png"].clone().unwrap();
    assert_eq!((copy.hash, copy.size, stamp.size), (source.hash, source.size, source.size));
    assert_eq!(after, before);
}

#[test]
fn case_only_rename_on_disk() {
    let v = Vault::new("caseonly");
    let before = fingerprint(&v.outer);
    rename_case_only(&v.path("Accueil.md"), &v.path("ACCUEIL.md"), &mut go).unwrap();
    rename_case_only(&v.path("02 Perso"), &v.path("02 PERSO"), &mut go).unwrap();
    let expected: BTreeMap<_, _> = before
        .into_iter()
        .map(|(k, s)| {
            (k.replace("vault/Accueil.md", "vault/ACCUEIL.md").replace("vault/02 Perso/", "vault/02 PERSO/"), s)
        })
        .collect();
    assert_eq!(fingerprint(&v.outer), expected);
}

// --- E1-7: the guard ---------------------------------------------------------

#[test]
fn guard_requires_a_real_listing_of_the_same_vault() {
    let v = Vault::new("snapshot");
    let mut tree = list_tree(Path::new(&v.root)).unwrap();
    tree.from_snapshot = true;
    assert_eq!(code(VaultGuard::new(&v.root, &tree)), ErrorCode::IndexNotReady);
    tree.from_snapshot = false;
    let other = v.outer.join("outside");
    assert_eq!(code(VaultGuard::new(other.to_str().unwrap(), &tree)), ErrorCode::IndexNotReady);
    VaultGuard::new(&v.root, &tree).unwrap();
}

#[test]
fn guard_refuses_the_root_as_a_source() {
    let v = Vault::new("root");
    let g = v.guard();
    for usage in USES {
        assert_eq!(code(g.source(&v.root, usage)), ErrorCode::Protected);
    }
    assert_eq!(code(g.source(&format!("{}/", v.root), SourceUse::Trash)), ErrorCode::Protected);
    assert_eq!(code(g.source(&format!("{}/.", v.root), SourceUse::Trash)), ErrorCode::Protected);
    assert!(g.entry(&v.root).unwrap().is_root());
    assert!(g.folder(&v.root).unwrap().is_root());
}

#[test]
fn guard_refuses_dot_entries_outsiders_and_unlisted_paths() {
    let v = Vault::new("refusals");
    let g = v.guard();
    let sep = std::path::MAIN_SEPARATOR;
    let mut paths: Vec<String> = [
        ".obsidian",
        ".obsidian/app.json",
        ".Obsidian/app.json",
        ".OBSIDIAN",
        ".obsidian./app.json",
        ".obsidian /app.json",
        ".obsidian::$DATA",
        "OBSIDI~1",
        "OBSIDI~1/app.json",
        ".trash/ancien.md",
        ".opencode",
        "Accueil.md/",
        "Accueil.md.",
        "Accueil.md ",
        "Accueil.md::$DATA",
        "./Accueil.md",
        "02 Perso//vide.md",
        "02 Perso/../Accueil.md",
        "02 Perso/../../outside/secret.md",
        "../outside/secret.md",
        "..",
        "absent.md",
    ]
    .iter()
    .map(|rel| v.abs(rel))
    .collect();
    paths.extend([
        v.outer.join("outside").join("secret.md").display().to_string(),
        v.outer.display().to_string(),
        format!("{}2{sep}Accueil.md", v.root),
        format!("{}{sep}..{sep}outside{sep}secret.md", v.root),
        "Accueil.md".to_string(),
        String::new(),
        format!("{}\0", v.abs("Accueil.md")),
    ]);
    for path in &paths {
        assert_eq!(code(g.entry(path)), ErrorCode::Protected, "entry {path:?}");
        assert_eq!(code(g.folder(path)), ErrorCode::Protected, "folder {path:?}");
        for usage in USES {
            assert_eq!(code(g.source(path, usage)), ErrorCode::Protected, "source {path:?}");
        }
    }
    // Case: only where the platform ignores it, and then the listed spelling is
    // the one returned.
    match g.entry(&v.abs("accueil.MD")) {
        Ok(_) => panic!("the relative path must be spelled as listed"),
        Err(e) => assert_eq!(e.code, Some(ErrorCode::Protected)),
    }
    assert_eq!(code(g.folder(&v.abs("Accueil.md"))), ErrorCode::InvalidTarget);
    let ok = g.source(&v.abs("01 Travail/Reunions/Point.md"), SourceUse::Move).unwrap();
    assert_eq!((ok.rel(), ok.kind()), ("01 Travail/Reunions/Point.md", EntryKind::File));
    assert_eq!(ok.path(), v.path("01 Travail/Reunions/Point.md"));
}

#[test]
fn guard_does_not_trust_a_stale_tree() {
    let v = Vault::new("stale");
    let g = v.guard();
    let file = g.source(&v.abs("Accueil.md"), SourceUse::Trash).unwrap();
    let folder = g.source(&v.abs("02 Perso"), SourceUse::Trash).unwrap();
    // A file became a folder and the reverse; another entry disappeared.
    fs::remove_file(v.path("Accueil.md")).unwrap();
    fs::create_dir(v.path("Accueil.md")).unwrap();
    fs::remove_dir_all(v.path("02 Perso")).unwrap();
    fs::write(v.path("02 Perso"), "now a file").unwrap();
    for checked in [&file, &folder] {
        assert_eq!(kind(g.recheck(checked)), ErrorKind::NotFound);
    }
    assert_eq!(kind(g.entry(&v.abs("02 Perso/vide.md"))), ErrorKind::NotFound);
    fs::remove_dir(v.path("Accueil.md")).unwrap();
    assert_eq!(kind(g.recheck(&file)), ErrorKind::NotFound);
}

#[test]
fn a_checked_path_of_another_vault_is_refused() {
    let a = Vault::new("vault-a");
    let b = Vault::new("vault-b");
    let from_a = a.guard().source(&a.abs("Accueil.md"), SourceUse::Move).unwrap();
    let folder_a = a.guard().folder(&a.root).unwrap();
    let g = b.guard();
    assert_eq!(code(g.recheck(&from_a)), ErrorCode::Protected);
    assert_eq!(code(g.new_child(&folder_a, "x", EntryKind::File)), ErrorCode::Protected);
    let into_b = g.folder(&b.abs("03 Vide")).unwrap();
    assert_eq!(code(g.destination(&from_a, &into_b, "Accueil.md")), ErrorCode::Protected);
}

#[test]
fn a_folder_holding_a_vault_configuration_is_never_a_source() {
    for (i, nested) in [
        "02 Perso/.obsidian/app.json",
        "02 Perso/a/b/c/.Obsidian/app.json",
        "02 Perso/.hidden/deeper/.OBSIDIAN/app.json",
        "02 Perso/a/.obsidian",
        "02 Perso/a/.obsidian./x",
    ]
    .iter()
    .enumerate()
    {
        let v = Vault::new(&format!("nested{i}"));
        let g = v.guard();
        let before_nesting = g.source(&v.abs("02 Perso"), SourceUse::Move).unwrap();
        // Added after the listing: the walk reads the disk, not the tree.
        v.write_extra(nested, "{}");
        let before = fingerprint(&v.outer);
        for usage in USES {
            assert_eq!(code(g.source(&v.abs("02 Perso"), usage)), ErrorCode::Protected, "{nested}");
        }
        assert_eq!(code(g.recheck(&before_nesting)), ErrorCode::Protected);
        let into = g.folder(&v.abs("03 Vide")).unwrap();
        assert_eq!(code(g.destination(&before_nesting, &into, "02 Perso")), ErrorCode::Protected);
        // Showing it is not changing it, and it can receive new entries.
        g.entry(&v.abs("02 Perso")).unwrap();
        g.folder(&v.abs("02 Perso")).unwrap();
        assert_eq!(fingerprint(&v.outer), before);
    }
}

#[test]
fn destinations_stay_free_contained_and_outside_the_source() {
    let v = Vault::new("destination");
    v.write_extra("01 Travail/.cache", "dot");
    let before = fingerprint(&v.outer);
    let g = v.guard();
    let travail = g.source(&v.abs("01 Travail"), SourceUse::Move).unwrap();
    for inside in ["01 Travail", "01 Travail/Reunions"] {
        let into = g.folder(&v.abs(inside)).unwrap();
        for usage in [SourceUse::Move, SourceUse::Copy] {
            let source = g.source(&v.abs("01 Travail"), usage).unwrap();
            assert_eq!(code(g.destination(&source, &into, "x")), ErrorCode::InvalidTarget, "{inside}");
        }
    }
    let root = g.folder(&v.root).unwrap();
    // Nothing would change; or, for a copy, the name is taken.
    assert_eq!(code(g.destination(&travail, &root, "01 Travail")), ErrorCode::InvalidTarget);
    let copy = g.source(&v.abs("01 Travail"), SourceUse::Copy).unwrap();
    assert_eq!(code(g.destination(&copy, &root, "01 Travail")), ErrorCode::Exists);
    assert_eq!(code(g.destination(&copy, &root, "01 TRAVAIL")), ErrorCode::Exists);
    // Taken names, whatever the case, dot entries and other kinds included.
    let file = g.source(&v.abs("01 Travail/Journal.md"), SourceUse::Move).unwrap();
    for name in ["Accueil.md", "ACCUEIL.md"] {
        assert_eq!(code(g.destination(&file, &root, name)), ErrorCode::Exists, "{name}");
    }
    for name in ["02 perso", "accueil.md", "Tableau.canvas"] {
        assert_eq!(code(g.destination(&travail, &root, name)), ErrorCode::Exists, "{name}");
    }
    // Names that would escape the folder or create a protected entry.
    for name in ["..", ".", "../x.md", "a/b.md", "a\\b.md", ".obsidian", ".x.md", "CON.md", "a#.md", "x.md.", ""] {
        let result = g.destination(&file, &root, name);
        assert_eq!(code(result), ErrorCode::InvalidName, "{name:?}");
        assert_eq!(code(g.destination(&travail, &root, name)), ErrorCode::InvalidName, "folder {name:?}");
    }
    for name in ["Journal.MD", "Journal.txt", "Journal"] {
        assert_eq!(code(g.destination(&file, &root, name)), ErrorCode::InvalidName, "{name}");
    }
    // Wrong roles.
    let trash = g.source(&v.abs("Accueil.md"), SourceUse::Trash).unwrap();
    assert_eq!(code(g.destination(&trash, &root, "b.md")), ErrorCode::InvalidTarget);
    let shown = g.entry(&v.abs("Accueil.md")).unwrap();
    assert_eq!(code(g.destination(&shown, &root, "b.md")), ErrorCode::Protected);
    let shown_folder = g.entry(&v.abs("02 Perso")).unwrap();
    assert_eq!(code(g.destination(&file, &shown_folder, "b.md")), ErrorCode::InvalidTarget);
    assert_eq!(code(g.destination(&file, &travail, "b.md")), ErrorCode::InvalidTarget);

    // Accepted destinations are under the root; nothing was written.
    let moved = g.destination(&file, &root, "Journal.md").unwrap();
    assert_eq!((moved.path, moved.case_only), (v.path("Journal.md"), false));
    let same_folder = g.folder(&v.abs("01 Travail")).unwrap();
    let cased = g.destination(&file, &same_folder, "JOURNAL.md").unwrap();
    assert_eq!((cased.path, cased.case_only), (v.path("01 Travail/JOURNAL.md"), true));
    let cased = g.destination(&travail, &root, "01 travail").unwrap();
    assert!(cased.case_only);
    assert_eq!(fingerprint(&v.outer), before);
}

#[test]
fn new_children_follow_the_name_rules_and_are_free() {
    let v = Vault::new("newchild");
    let before = fingerprint(&v.outer);
    let g = v.guard();
    let root = g.folder(&v.root).unwrap();
    for (name, kind) in [
        ("Accueil", EntryKind::File),
        ("ACCUEIL", EntryKind::File),
        ("02 perso", EntryKind::Folder),
        ("accueil.MD", EntryKind::Folder),
    ] {
        assert_eq!(code(g.new_child(&root, name, kind)), ErrorCode::Exists, "{name}");
    }
    for name in [".obsidian", "..", "a/b", "a\\b", "CON", "x:y", "", "a."] {
        for kind in [EntryKind::File, EntryKind::Folder] {
            assert_eq!(code(g.new_child(&root, name, kind)), ErrorCode::InvalidName, "{name:?}");
        }
    }
    assert_eq!(g.new_child(&root, "Nouvelle", EntryKind::File).unwrap(), v.path("Nouvelle.md"));
    assert_eq!(g.new_child(&root, "draft~2", EntryKind::Folder).unwrap(), v.path("draft~2"));
    // The stem is used as typed, and a folder of the name of a note is free.
    assert_eq!(g.new_child(&root, "Accueil", EntryKind::Folder).unwrap(), v.path("Accueil"));
    assert_eq!(g.new_child(&root, "a.md", EntryKind::File).unwrap(), v.path("a.md.md"));
    let sub = g.folder(&v.abs("03 Vide")).unwrap();
    fs::remove_dir(v.path("03 Vide")).unwrap();
    assert_eq!(kind(g.new_child(&sub, "x", EntryKind::File)), ErrorKind::NotFound);
    fs::create_dir(v.path("03 Vide")).unwrap();
    assert_eq!(fingerprint(&v.outer).len(), before.len());
}

// --- E1-8: path length -------------------------------------------------------

fn units(p: &Path) -> usize {
    p.to_str().unwrap().encode_utf16().count()
}

#[test]
fn new_paths_stay_within_259_utf16_units() {
    let v = Vault::new("length");
    let g = v.guard();
    let root = g.folder(&v.root).unwrap();
    // Room left for a name in the root.
    let room = 259 - units(Path::new(&v.root)) - 1;
    assert!(room < 240, "temporary folder too deep for this test");
    let longest = "n".repeat(room - 3);
    let path = g.new_child(&root, &longest, EntryKind::File).unwrap();
    assert_eq!(units(&path), 259);
    assert_eq!(code(g.new_child(&root, &format!("{longest}n"), EntryKind::File)), ErrorCode::InvalidName);
    assert!(g.new_child(&root, &"n".repeat(room), EntryKind::Folder).is_ok());
    assert_eq!(code(g.new_child(&root, &"n".repeat(room + 1), EntryKind::Folder)), ErrorCode::InvalidName);
    // Counted in UTF-16 units: an emoji takes two.
    let emoji = format!("{}{}", "🌿".repeat((room - 3) / 2), "n".repeat((room - 3) % 2));
    assert!(g.new_child(&root, &emoji, EntryKind::File).is_ok());
    assert_eq!(code(g.new_child(&root, &format!("{emoji}n"), EntryKind::File)), ErrorCode::InvalidName);
}

#[test]
fn the_longest_descendant_counts_for_a_folder() {
    let v = Vault::new("descendant");
    v.write_extra("02 Perso/a/shallow.md", "x");
    v.write_extra(&format!("02 Perso/a/{}.md", "v".repeat(40)), "x");
    // Dot entries go along with a move, not with a copy.
    v.write_extra(&format!("02 Perso/.dot/{}", "h".repeat(60)), "x");
    let g = v.guard();
    let root = g.folder(&v.root).unwrap();
    let room = 259 - units(Path::new(&v.root)) - 1;
    for (usage, below) in [(SourceUse::Move, "/.dot/".len() + 60), (SourceUse::Copy, "/a/".len() + 43)] {
        let source = g.source(&v.abs("02 Perso"), usage).unwrap();
        let fits = "n".repeat(room - below);
        g.destination(&source, &root, &fits).unwrap();
        assert_eq!(code(g.destination(&source, &root, &format!("{fits}n"))), ErrorCode::InvalidName, "{usage:?}");
    }
    // A descendant that appeared after the source was checked counts too.
    let source = g.source(&v.abs("02 Perso"), SourceUse::Move).unwrap();
    v.write_extra(&format!("02 Perso/a/{}", "w".repeat(80)), "x");
    let fits_before = "n".repeat(room - "/.dot/".len() - 60);
    assert_eq!(code(g.destination(&source, &root, &fits_before)), ErrorCode::InvalidName);
}

// --- E1-7: links ---------------------------------------------------------------

/// Creates a link to a folder or a file: a symbolic link on Unix, a junction
/// on Windows (folders only: a file link needs a privilege).
#[cfg(unix)]
fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

#[cfg(windows)]
fn link(target: &Path, at: &Path) {
    let done = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(at)
        .arg(target)
        .output()
        .unwrap();
    assert!(done.status.success(), "mklink: {done:?}");
}

#[test]
fn links_are_refused_wherever_they_are() {
    let v = Vault::new("links");
    let outside = v.outer.join("outside");
    v.write_extra("02 Perso/sub/deep/n.md", "n");
    let g = v.guard();
    let listed = g.source(&v.abs("02 Perso/sub/deep/n.md"), SourceUse::Move).unwrap();
    let listed_folder = g.folder(&v.abs("02 Perso/sub")).unwrap();

    // A folder of the tree is replaced by a link, after the listing.
    fs::rename(v.path("02 Perso/sub"), v.outer.join("moved-away")).unwrap();
    for target in [outside.clone(), v.outer.join("moved-away"), v.path(".obsidian"), v.path("01 Travail")] {
        link(&target, &v.path("02 Perso/sub"));
        let before = fingerprint(&outside);
        assert_eq!(code(g.recheck(&listed)), ErrorCode::Protected, "through {}", target.display());
        assert_eq!(code(g.recheck(&listed_folder)), ErrorCode::Protected);
        assert_eq!(code(g.entry(&v.abs("02 Perso/sub"))), ErrorCode::Protected);
        assert_eq!(code(g.folder(&v.abs("02 Perso/sub"))), ErrorCode::Protected);
        assert_eq!(code(g.entry(&v.abs("02 Perso/sub/deep/n.md"))), ErrorCode::Protected);
        for usage in USES {
            assert_eq!(code(g.source(&v.abs("02 Perso/sub"), usage)), ErrorCode::Protected);
            assert_eq!(code(g.source(&v.abs("02 Perso/sub/deep/n.md"), usage)), ErrorCode::Protected);
        }
        assert_eq!(code(g.new_child(&listed_folder, "x", EntryKind::File)), ErrorCode::Protected);
        assert_eq!(fingerprint(&outside), before);
        unlink(&v.path("02 Perso/sub"));
    }

    // A link somewhere inside a folder source: a move keeps it, a copy and the
    // trash are refused.
    fs::create_dir_all(v.path("02 Perso/a/.dot")).unwrap();
    link(&outside, &v.path("02 Perso/a/.dot/way-out"));
    let g = v.guard();
    for usage in [SourceUse::Copy, SourceUse::Trash] {
        assert_eq!(code(g.source(&v.abs("02 Perso"), usage)), ErrorCode::Protected, "{usage:?}");
    }
    let source = g.source(&v.abs("02 Perso"), SourceUse::Move).unwrap();
    let into = g.folder(&v.abs("03 Vide")).unwrap();
    let to = g.destination(&source, &into, "02 Perso").unwrap();
    let before = fingerprint(&outside);
    rename_no_replace(source.path(), &to.path, &mut || g.recheck(&source).and_then(|_| g.recheck(&into))).unwrap();
    assert_eq!(fingerprint(&outside), before, "the target of the link did not move");
    assert!(fs::symlink_metadata(to.path.join("a/.dot/way-out")).unwrap().file_type().is_symlink());
    unlink(&to.path.join("a/.dot/way-out"));
}

/// A `.obsidian` behind a link inside the folder is not walked into, and the
/// folder can still move.
#[test]
fn the_walk_does_not_follow_links() {
    let v = Vault::new("nofollow");
    fs::create_dir_all(v.outer.join("outside/.obsidian")).unwrap();
    link(&v.outer.join("outside"), &v.path("02 Perso/way-out"));
    // A loop must not make the walk run for ever.
    link(&v.path("02 Perso"), &v.path("02 Perso/loop"));
    let g = v.guard();
    g.source(&v.abs("02 Perso"), SourceUse::Move).unwrap();
    unlink(&v.path("02 Perso/way-out"));
    unlink(&v.path("02 Perso/loop"));
}

fn unlink(at: &Path) {
    #[cfg(unix)]
    fs::remove_file(at).unwrap();
    #[cfg(windows)]
    fs::remove_dir(at).unwrap();
}

/// A move is never turned into a copy: across two volumes it fails.
#[cfg(target_os = "linux")]
#[test]
fn a_rename_across_volumes_fails_and_copies_nothing() {
    use std::os::unix::fs::MetadataExt;
    let v = Vault::new("volumes");
    let other = Path::new("/dev/shm");
    let device = |p: &Path| fs::metadata(p).map(|m| m.dev()).ok();
    if !other.is_dir() || device(other) == device(&v.outer) {
        eprintln!("skipped: no second volume at /dev/shm");
        return;
    }
    let to = other.join(format!("rocksy-core-it-volumes-{}.md", std::process::id()));
    let before = fingerprint(&v.outer);
    let result = rename_no_replace(&v.path("Accueil.md"), &to, &mut go);
    assert_eq!(kind(result), ErrorKind::Io);
    assert!(!to.exists());
    assert_eq!(fingerprint(&v.outer), before);
}

#[cfg(unix)]
#[test]
fn file_links_are_refused_and_not_copied() {
    let v = Vault::new("filelinks");
    let g = v.guard();
    let listed = g.source(&v.abs("Accueil.md"), SourceUse::Copy).unwrap();
    fs::remove_file(v.path("Accueil.md")).unwrap();
    link(&v.outer.join("outside/secret.md"), &v.path("Accueil.md"));
    assert_eq!(code(g.recheck(&listed)), ErrorCode::Protected);
    assert_eq!(code(copy_file_new(&v.path("Accueil.md"), &v.path("stolen.md"), &mut go)), ErrorCode::Protected);
    assert!(!v.path("stolen.md").exists());
    // A dangling link takes its name: nothing is created through it.
    let dangling = v.path("dangling.md");
    link(&v.outer.join("outside/created.md"), &dangling);
    assert_eq!(code(create_file_new(&dangling)), ErrorCode::Exists);
    assert_eq!(code(create_dir_new(&dangling)), ErrorCode::Exists);
    assert_eq!(code(copy_file_new(&v.path("02 Perso/vide.md"), &dangling, &mut go)), ErrorCode::Exists);
    assert_eq!(code(rename_no_replace(&v.path("02 Perso/vide.md"), &dangling, &mut go)), ErrorCode::Exists);
    assert!(!v.outer.join("outside/created.md").exists());
    let root = g.folder(&v.root).unwrap();
    assert_eq!(code(g.new_child(&root, "dangling", EntryKind::File)), ErrorCode::Exists);
}

/// The vault itself may be reached through a link the user chose.
#[test]
fn a_linked_vault_root_works() {
    let v = Vault::new("linkroot");
    let alias = v.outer.join("alias");
    link(Path::new(&v.root), &alias);
    let tree = list_tree(&alias).unwrap();
    let g = VaultGuard::new(&tree.root, &tree).unwrap();
    let path = rocksy_core::paths::join_rel(&tree.root, "02 Perso/vide.md");
    g.source(&path, SourceUse::Move).unwrap();
    g.folder(&tree.root).unwrap();
    // Retargeted after the guard was built: the old canonical root no longer matches.
    unlink(&alias);
    fs::create_dir_all(v.outer.join("outside/02 Perso")).unwrap();
    fs::write(v.outer.join("outside/02 Perso/vide.md"), "").unwrap();
    link(&v.outer.join("outside"), &alias);
    assert_eq!(code(g.source(&path, SourceUse::Move)), ErrorCode::Protected);
    unlink(&alias);
}

// --- Write review of E1: adversarial cases ------------------------------------

/// A tree is data from the caller: an entry it lists does not open a way out.
#[test]
fn a_forged_tree_cannot_list_a_way_out() {
    let v = Vault::new("forged");
    let mut tree = list_tree(Path::new(&v.root)).unwrap();
    let forged = ["../outside/secret.md", "..", ".obsidian", ".obsidian/app.json", "02 Perso/../../outside"];
    for (path, is_dir) in forged.iter().map(|p| (*p, !p.ends_with(".md") && !p.ends_with(".json"))) {
        tree.entries.push(TreeEntry { path: path.into(), is_dir, size: 0, mtime_ms: 0 });
    }
    let g = VaultGuard::new(&v.root, &tree).unwrap();
    for rel in forged {
        let abs = format!("{}/{rel}", v.root);
        assert_eq!(code(g.entry(&abs)), ErrorCode::Protected, "{rel}");
        for usage in USES {
            assert_eq!(code(g.source(&abs, usage)), ErrorCode::Protected, "{rel}");
        }
    }
}

#[test]
fn a_folder_whose_name_extends_the_source_name_is_not_inside_it() {
    let v = Vault::new("prefix");
    fs::create_dir(v.path("01 Travail 2")).unwrap();
    fs::create_dir(v.path("01 Travail2")).unwrap();
    let g = v.guard();
    let source = g.source(&v.abs("01 Travail"), SourceUse::Move).unwrap();
    for into in ["01 Travail 2", "01 Travail2"] {
        let into = g.folder(&v.abs(into)).unwrap();
        g.destination(&source, &into, "01 Travail").unwrap();
    }
}

/// On a case-sensitive volume another entry may differ by case only: it is
/// never the target of a rename, by the guard or by the primitive.
#[cfg(target_os = "linux")]
#[test]
fn a_case_twin_is_never_the_target() {
    let v = Vault::new("twin");
    v.write_extra("accueil.md", "twin");
    let g = v.guard();
    let root = g.folder(&v.root).unwrap();
    let source = g.source(&v.abs("Accueil.md"), SourceUse::Move).unwrap();
    for name in ["accueil.md", "ACCUEIL.md"] {
        assert_eq!(code(g.destination(&source, &root, name)), ErrorCode::Exists, "{name}");
    }
    let twin = g.source(&v.abs("accueil.md"), SourceUse::Move).unwrap();
    assert_eq!(code(g.destination(&twin, &root, "Accueil.md")), ErrorCode::Exists);
    let before = fingerprint(&v.outer);
    assert!(rename_case_only(&v.path("accueil.md"), &v.path("Accueil.md"), &mut go).is_err());
    assert_eq!(fingerprint(&v.outer), before);
}

/// An existing name that breaks a rule (made by another program) can go to the
/// trash or be renamed to a valid name, but is not moved or copied as it is.
#[test]
fn an_existing_bad_name_is_renamed_or_trashed_not_carried() {
    let v = Vault::new("badname");
    v.write_extra("Réunion #1.md", "x");
    let g = v.guard();
    let root = g.folder(&v.root).unwrap();
    let into = g.folder(&v.abs("03 Vide")).unwrap();
    g.source(&v.abs("Réunion #1.md"), SourceUse::Trash).unwrap();
    for usage in [SourceUse::Move, SourceUse::Copy] {
        let source = g.source(&v.abs("Réunion #1.md"), usage).unwrap();
        assert_eq!(code(g.destination(&source, &into, "Réunion #1.md")), ErrorCode::InvalidName);
    }
    let source = g.source(&v.abs("Réunion #1.md"), SourceUse::Move).unwrap();
    assert!(!g.destination(&source, &root, "Réunion 1.md").unwrap().case_only);
}

/// What the walk cannot read, it cannot clear.
#[cfg(unix)]
#[test]
fn an_unreadable_subfolder_refuses_a_folder_source() {
    use std::os::unix::fs::PermissionsExt;
    let v = Vault::new("unreadable");
    v.write_extra("02 Perso/locked/x.md", "x");
    let g = v.guard();
    let locked = v.path("02 Perso/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // A superuser reads it anyway: nothing to check then.
    if fs::read_dir(&locked).is_err() {
        for usage in USES {
            assert_eq!(kind(g.source(&v.abs("02 Perso"), usage)), ErrorKind::Io, "{usage:?}");
        }
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_copy_into_a_vanished_folder_leaves_nothing() {
    let v = Vault::new("copygone");
    let g = v.guard();
    let source = g.source(&v.abs("Accueil.md"), SourceUse::Copy).unwrap();
    let into = g.folder(&v.abs("03 Vide")).unwrap();
    let to = g.destination(&source, &into, "Accueil.md").unwrap();
    fs::remove_dir(v.path("03 Vide")).unwrap();
    let before = fingerprint(&v.outer);
    assert_eq!(kind(copy_file_new(source.path(), &to.path, &mut go)), ErrorKind::NotFound);
    assert_eq!(fingerprint(&v.outer), before);
}

/// The callbacks of the case-only rename and of the copy are where the caller
/// reruns the guards: a destination folder swapped for a link after the first
/// check stops them before anything changes.
#[test]
fn the_guards_run_again_inside_every_primitive_that_moves_an_entry() {
    let v = Vault::new("recheck");
    let outside = v.outer.join("outside");
    let g = v.guard();
    let file = g.source(&v.abs("Accueil.md"), SourceUse::Move).unwrap();
    let copied = g.source(&v.abs("Accueil.md"), SourceUse::Copy).unwrap();
    let root = g.folder(&v.root).unwrap();
    let into = g.folder(&v.abs("03 Vide")).unwrap();
    let cased = g.destination(&file, &root, "ACCUEIL.md").unwrap();
    assert!(cased.case_only);
    let copy_to = g.destination(&copied, &into, "Accueil.md").unwrap();
    let moved_to = g.destination(&file, &into, "Accueil.md").unwrap();

    fs::remove_dir(v.path("03 Vide")).unwrap();
    let before = fingerprint(&v.outer);
    link(&outside, &v.path("03 Vide"));
    let recheck = |checked: &[&rocksy_core::Checked]| -> Result<()> {
        checked.iter().try_for_each(|c| g.recheck(c))
    };
    let r = rename_no_replace(file.path(), &moved_to.path, &mut || recheck(&[&file, &into]));
    assert_eq!(code(r), ErrorCode::Protected);
    let r = copy_file_new(copied.path(), &copy_to.path, &mut || recheck(&[&copied, &into]));
    assert_eq!(code(r), ErrorCode::Protected);
    unlink(&v.path("03 Vide"));
    assert_eq!(fingerprint(&v.outer), before, "nothing written, through the link or beside it");

    // The case-only rename: a refusing check leaves the name as it was.
    let r = rename_case_only(file.path(), &cased.path, &mut || {
        Err(ApiError::invalid("stop").with_code(ErrorCode::Protected))
    });
    assert_eq!(code(r), ErrorCode::Protected);
    assert!(fs::read_dir(&v.root).unwrap().any(|e| e.unwrap().file_name() == "Accueil.md"));
}

// --- Windows -------------------------------------------------------------------

#[cfg(windows)]
mod windows {
    use super::*;

    #[test]
    fn case_and_separators_of_the_root_are_ignored_not_those_of_entries() {
        let v = Vault::new("wincase");
        let g = v.guard();
        let upper_root = format!("{}/02 Perso/vide.md", v.root.to_uppercase().replace('\\', "/"));
        let checked = g.source(&upper_root, SourceUse::Move).unwrap();
        assert_eq!(checked.path(), v.path("02 Perso/vide.md"), "rebuilt from the tree root");
        assert_eq!(code(g.entry(&v.abs("02 PERSO/vide.md"))), ErrorCode::Protected);
        assert_eq!(code(g.entry(&format!(r"\\?\{}", v.abs("Accueil.md")))), ErrorCode::Protected);
    }

    #[test]
    fn streams_are_never_created() {
        let v = Vault::new("winstream");
        let before = fingerprint(&v.outer);
        assert_eq!(kind(create_file_new(&v.path("Accueil.md:extra"))), ErrorKind::Invalid);
        let copy = copy_file_new(&v.path("02 Perso/vide.md"), &v.path("Accueil.md:extra"), &mut go);
        assert_eq!(kind(copy), ErrorKind::Invalid);
        assert_eq!(fingerprint(&v.outer), before);
    }

    /// Needs 8.3 names on the volume of the temporary folder; says so when
    /// there are none.
    #[test]
    fn short_names_never_lead_to_another_entry() {
        let v = Vault::new("winshort");
        fs::create_dir(v.path("LONGFO~1")).unwrap();
        let g = v.guard();
        let listed = g.source(&v.abs("LONGFO~1"), SourceUse::Trash).unwrap();
        // The listed folder goes; another one then answers to its name.
        fs::remove_dir(v.path("LONGFO~1")).unwrap();
        v.write_extra("Long folder name/x.md", "x");
        if !v.path("LONGFO~1").exists() {
            eprintln!("skipped: no 8.3 names on this volume");
            return;
        }
        assert!(g.recheck(&listed).is_err());
        assert_eq!(code(g.entry(&v.abs("LONGFO~1"))), ErrorCode::Protected);
        for usage in USES {
            assert_eq!(code(g.source(&v.abs("LONGFO~1"), usage)), ErrorCode::Protected);
        }
        // The alias of .obsidian is not a way in, and a new name that is the
        // alias of another entry is taken.
        assert!(v.path("OBSIDI~1").exists(), "alias expected next to .obsidian");
        assert_eq!(code(g.entry(&v.abs("OBSIDI~1/app.json"))), ErrorCode::Protected);
        let root = g.folder(&v.root).unwrap();
        assert_eq!(code(g.new_child(&root, "LONGFO~1", EntryKind::Folder)), ErrorCode::Exists);
        assert_eq!(code(create_dir_new(&v.path("OBSIDI~1"))), ErrorCode::Exists);
    }

    #[test]
    fn a_folder_with_an_open_file_stays_in_place() {
        let v = Vault::new("winopen");
        let handle = fs::File::open(v.path("02 Perso/vide.md")).unwrap();
        let before = fingerprint(&v.outer);
        let result = rename_no_replace(&v.path("02 Perso"), &v.path("Perso"), &mut go);
        assert_eq!(kind(result), ErrorKind::Io);
        drop(handle);
        assert_eq!(fingerprint(&v.outer), before);
    }
}
