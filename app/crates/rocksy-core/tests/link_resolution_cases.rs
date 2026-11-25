//! Link resolution: the rule of `docs/specs/vault-index.md` ("Link
//! resolution") on a set of cases shared with the UI
//! (`testdata/link_resolution_cases.json`, also played by
//! `ui/tests/linkcases.test.ts` against `resolveLink`). Both sides must give
//! the same answers, and the index must give them too.

mod common;

use common::TempDir;
use rocksy_core::{link_spans, percent_decode, BuildOptions, CancelToken, LinkResolver, VaultIndex};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Case {
    why: String,
    from: String,
    syntax: String,
    target: String,
    expected: Option<String>,
}

#[derive(Deserialize)]
struct Decode {
    raw: String,
    decoded: String,
}

#[derive(Deserialize)]
struct Cases {
    files: Vec<String>,
    cases: Vec<Case>,
    decode: Vec<Decode>,
}

const CASES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/link_resolution_cases.json"));

fn cases() -> Cases {
    serde_json::from_str(CASES).unwrap()
}

/// The target the index stores for a case.
fn stored(case: &Case) -> String {
    match case.syntax.as_str() {
        "wiki" => case.target.trim().to_string(),
        "markdown" => percent_decode(&case.target).trim().to_string(),
        other => panic!("unknown syntax {other}"),
    }
}

/// The link of a case as written in a note.
fn written(case: &Case) -> String {
    match case.syntax.as_str() {
        "wiki" => format!("[[{}]]", case.target),
        _ => format!("[x](<{}>)", case.target),
    }
}

fn at(root: &Path, rel: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    rel.split('/').for_each(|c| path.push(c));
    path
}

#[test]
fn link_resolution_follows_the_shared_cases() {
    let shared = cases();
    assert!(shared.cases.len() >= 40, "the UI test checks the same count");

    // 1. On a resolver built from the list of paths.
    let resolver = LinkResolver::new(shared.files.iter().cloned());
    assert_eq!(resolver.len(), shared.files.len());
    for case in &shared.cases {
        assert_eq!(resolver.resolve(&case.from, &stored(case)), case.expected.as_deref(), "{}: {:?}", case.why, case.target);
    }

    // 2. On a real index of a vault holding these files, each case written
    //    as a link in its note.
    let dir = TempDir::new("link-cases");
    let vault = dir.path().join("v");
    let data = dir.path().join("data");
    let mut by_note: BTreeMap<&str, Vec<&Case>> = BTreeMap::new();
    for case in &shared.cases {
        by_note.entry(case.from.as_str()).or_default().push(case);
    }
    for file in &shared.files {
        let text = by_note.get(file.as_str()).map(|cases| cases.iter().map(|c| written(c) + "\n").collect::<String>());
        dir.write(&format!("v/{file}"), text.unwrap_or_default());
    }
    let index = VaultIndex::new();
    index.reconcile(&data, &vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    let prefix = vault.to_str().unwrap().len() + 1;
    for (note, cases) in &by_note {
        let out = index.outgoing_links(&at(&vault, note));
        assert_eq!(out.len(), cases.len(), "{note}");
        for (link, case) in out.iter().zip(cases) {
            assert_eq!(link.target, stored(case), "{}", case.why);
            let got = link.resolved.as_ref().map(|r| r[prefix..].replace('\\', "/"));
            assert_eq!(got.as_deref(), case.expected.as_deref(), "index, {}: {:?}", case.why, case.target);
        }
        // And the spans of the note give the same targets.
        let text = std::fs::read_to_string(at(&vault, note)).unwrap();
        let targets: Vec<String> = link_spans(&text).into_iter().map(|l| l.target).collect();
        assert_eq!(targets, cases.iter().map(|c| stored(c)).collect::<Vec<_>>(), "{note}");
    }
}

#[test]
fn percent_decoding_follows_the_shared_cases() {
    for case in cases().decode {
        assert_eq!(percent_decode(&case.raw), case.decoded, "{:?}", case.raw);
    }
}

#[test]
fn resolver_from_paths_matches_the_index() {
    // The same files listed in another order, and after a move: the
    // resolver answers what the index answers once the move is on disk.
    let shared = cases();
    let mut reversed = shared.files.clone();
    reversed.reverse();
    let forward = LinkResolver::new(shared.files.iter().map(String::as_str));
    let backward = LinkResolver::new(reversed);
    for case in &shared.cases {
        assert_eq!(forward.resolve(&case.from, &stored(case)), backward.resolve(&case.from, &stored(case)), "{}", case.why);
    }

    let dir = TempDir::new("link-move");
    let vault = dir.path().join("v");
    let data = dir.path().join("data");
    dir.write("v/Accueil.md", "[[Plan]] [[Notes/Plan]] [p](Notes/Plan.md) [[Suivi]]\n");
    dir.write("v/Notes/Plan.md", "");
    dir.write("v/Projets/Plan.md", "");
    dir.write("v/Projets/Suivi.md", "");
    let index = VaultIndex::new();
    let reconcile = || index.reconcile(&data, &vault, BuildOptions::default(), &CancelToken::new(), |_| {}).unwrap().unwrap();
    reconcile();
    let after: Vec<&str> = vec!["Accueil.md", "Projets/Plan.md", "Projets/Suivi.md", "Archives/Plan.md"];
    let moved = LinkResolver::new(after.iter().copied());
    let predicted: Vec<Option<&str>> =
        index.outgoing_links(&vault.join("Accueil.md")).iter().map(|l| moved.resolve("Accueil.md", &l.target)).collect();

    std::fs::create_dir_all(vault.join("Archives")).unwrap();
    std::fs::rename(at(&vault, "Notes/Plan.md"), at(&vault, "Archives/Plan.md")).unwrap();
    reconcile();
    let prefix = vault.to_str().unwrap().len() + 1;
    let actual: Vec<Option<String>> = index
        .outgoing_links(&vault.join("Accueil.md"))
        .iter()
        .map(|l| l.resolved.as_ref().map(|r| r[prefix..].replace('\\', "/")))
        .collect();
    assert_eq!(predicted, actual.iter().map(Option::as_deref).collect::<Vec<_>>());
    assert_eq!(predicted, [Some("Projets/Plan.md"), None, None, Some("Projets/Suivi.md")]);
    assert_eq!(moved.resolve_index("Accueil.md", "Plan"), Some(1));
}
