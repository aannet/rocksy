//! The new text of a link target ("Rewrite rules" of
//! `docs/specs/link-update.md`). Pure functions: the plan feeds them the
//! files after the move through a [`LinkResolver`].

use crate::tags::{clean_path, parse_markdown_link, parse_wikilink, percent_decode, LinkResolver};

/// Folder part of a relative path (`""` at the root).
pub(super) fn folder_of(rel: &str) -> &str {
    rel.rfind('/').map_or("", |pos| &rel[..pos])
}

/// The extension of the file name of `rel`, dot included: the text from the
/// last `.` of the name when that dot is not its first character; `""`
/// otherwise.
fn ext_of(rel: &str) -> &str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot..],
        _ => "",
    }
}

fn ends_with_ignore_case(s: &str, suffix: &str) -> bool {
    s.to_lowercase().ends_with(&suffix.to_lowercase())
}

/// `x` with its extension kept when the old target `written` ends with it,
/// omitted otherwise (only `.md` can be omitted: the resolver adds nothing
/// else).
fn with_extension_rule(x: &str, written: &str) -> String {
    let ext = ext_of(x);
    if ext.is_empty() || ends_with_ignore_case(written, ext) || !ext.eq_ignore_ascii_case(".md") {
        x.to_string()
    } else {
        x[..x.len() - ext.len()].to_string()
    }
}

/// The path from the folder `from` to `to` (both relative to the root), with
/// `../` segments.
pub(super) fn relative_path(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.split('/').filter(|c| !c.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').filter(|c| !c.is_empty()).collect();
    // The last component of `to` is the file: never part of the common folder.
    let folders = &to_parts[..to_parts.len().saturating_sub(1)];
    let common = from.iter().zip(folders).take_while(|(a, b)| a == b).count();
    let mut out: Vec<&str> = vec![".."; from.len() - common];
    out.extend(&to_parts[common..]);
    out.join("/")
}

/// A relative path written with `./` in front when the old target `written`
/// started with `./` and the path does not climb: it stays a target that
/// resolves only from the folder of the note.
fn keep_dot_slash(relative: String, written: &str) -> String {
    let w = written.trim().replace('\\', "/");
    if w.starts_with("./") && !relative.starts_with("../") {
        format!("./{relative}")
    } else {
        relative
    }
}

/// How a link target was resolved: through which step of the resolution
/// order of `docs/specs/vault-index.md`. Used for Markdown destinations (the
/// rewrite mode) and, for both syntaxes, to tell whether a link still
/// resolves the same way after the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Through the folder of the note.
    Relative,
    /// From the vault root.
    Root,
    /// By path suffix (neither of the above): written like a wikilink.
    Suffix,
}

/// The mode of a Markdown destination `target` (as stored: decoded) written
/// in the note `source` (relative, before the move), that resolved to
/// `resolved` (relative, before the move). Order of
/// `docs/specs/vault-index.md`: exact path from the root, then from the
/// folder of the note, then path suffix.
pub(super) fn markdown_mode(target: &str, source: &str, resolved: &str) -> Mode {
    let t = target.trim().replace('\\', "/").to_lowercase();
    if t == "." || t == ".." || t.starts_with("./") || t.starts_with("../") {
        return Mode::Relative;
    }
    if t.starts_with('/') {
        return Mode::Root;
    }
    let resolved = resolved.to_lowercase();
    let hits = |path: Option<String>| path.is_some_and(|p| [".md", ""].iter().any(|ext| format!("{p}{ext}") == resolved));
    if hits(clean_path(&t)) {
        return Mode::Root;
    }
    let folder = folder_of(source).to_lowercase();
    if !folder.is_empty() && hits(clean_path(&format!("{folder}/{t}"))) {
        return Mode::Relative;
    }
    Mode::Suffix
}

/// A possible new text for a link target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Candidate {
    /// Text written between `target_start` and `target_end`.
    pub written: String,
    /// The target the index would store for it (decoded for Markdown).
    pub target: String,
}

/// A wikilink path that reads back as itself: no heading, alias, bracket,
/// line break or edge blank can cut it.
fn wiki_ok(c: &str) -> bool {
    !c.is_empty()
        && !c.contains(['[', ']', '\n', '\r'])
        && !c.ends_with('\\')
        && parse_wikilink(c).is_some_and(|l| l.target == c && l.path == (0, c.len()) && l.heading.is_none())
}

/// Candidates for a wikilink whose target was written `w`, to reach `x`
/// (relative, after the move) from the note `source_after`.
pub(super) fn wiki_candidates(w: &str, x: &str, source_after: &str) -> Vec<Candidate> {
    let base = with_extension_rule(x, w);
    let wn = w.replace('\\', "/");
    let texts: Vec<String> = if wn.starts_with("./") || wn.starts_with("../") {
        vec![keep_dot_slash(relative_path(folder_of(source_after), &base), &wn), base]
    } else if !wn.contains('/') {
        // The file name, then one more folder at a time, up to the full path.
        let parts: Vec<&str> = base.split('/').collect();
        (1..=parts.len()).map(|k| parts[parts.len() - k..].join("/")).collect()
    } else {
        vec![base]
    };
    texts.into_iter().filter(|t| wiki_ok(t)).map(|t| Candidate { target: t.clone(), written: t }).collect()
}

/// `%`, `(`, `)` and spaces escaped (spaces kept raw when the old
/// destination held a raw space).
fn encode_destination(path: &str, raw_space: bool) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        match c {
            '%' => out.push_str("%25"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            ' ' if !raw_space => out.push_str("%20"),
            c => out.push(c),
        }
    }
    out
}

fn balanced_parens(s: &str) -> bool {
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// The candidate for a Markdown destination written `written` (inside
/// `<...>` when `angle`), if it reads back as a path that the index stores
/// as `percent_decode(written)`.
fn markdown_candidate(written: String, angle: bool) -> Option<Candidate> {
    if written.is_empty()
        || written.contains(['[', ']', '<', '>', '\\', '\n', '\r'])
        || !balanced_parens(&written)
    {
        return None;
    }
    let (dest, offset) = if angle { (format!("<{written}>"), 1) } else { (written.clone(), 0) };
    let parsed = parse_markdown_link("x", &dest)?;
    let target = percent_decode(&written).trim().to_string();
    let ok = parsed.target == target && parsed.path == (offset, offset + written.len()) && parsed.heading.is_none();
    ok.then_some(Candidate { written, target })
}

/// Candidates for a Markdown destination: `target` as stored (decoded),
/// `written` as written (encoded, without angle brackets), to reach `x`
/// (relative, after the move) from `source_after`.
pub(super) fn markdown_candidates(
    target: &str,
    written: &str,
    angle: bool,
    mode: Mode,
    x: &str,
    source_after: &str,
) -> Vec<Candidate> {
    let base = with_extension_rule(x, target);
    let relative = keep_dot_slash(relative_path(folder_of(source_after), &base), target);
    let paths: Vec<String> = match mode {
        Mode::Relative => vec![relative, base],
        Mode::Root => vec![base, relative],
        Mode::Suffix if !target.replace('\\', "/").contains('/') => {
            // The file name, then one more folder at a time, then relative.
            let parts: Vec<&str> = base.split('/').collect();
            let mut out: Vec<String> = (1..=parts.len()).map(|k| parts[parts.len() - k..].join("/")).collect();
            out.push(relative);
            out
        }
        Mode::Suffix => vec![base, relative],
    };
    let raw_space = written.contains(' ');
    paths
        .into_iter()
        .filter_map(|p| markdown_candidate(if angle { p } else { encode_destination(&p, raw_space) }, angle))
        .collect()
}

/// Whether `text` may replace a target inside a frontmatter value quoted
/// with `quote` (`None`: unquoted).
pub(super) fn quote_allows(quote: Option<char>, text: &str) -> bool {
    match quote {
        Some('\'') => !text.contains('\''),
        Some(_) => !text.contains(['"', '\\']),
        None => !text.contains([',', '{', '}', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`']),
    }
}

/// What to do with one link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Decision {
    Keep,
    Rewrite(String),
    NotRewritable,
}

/// One link to decide.
pub(super) struct LinkCase<'a> {
    pub markdown: bool,
    /// Target as the index stores it.
    pub target: &'a str,
    /// Target as written (encoded for Markdown, without angle brackets).
    pub written: &'a str,
    pub angle: bool,
    /// `None` in the body; in the frontmatter, the quote of the value.
    pub frontmatter_quote: Option<Option<char>>,
    /// The note, relative, before and after the move.
    pub source_before: &'a str,
    pub source_after: &'a str,
    /// The file it resolved to before the move (relative) and where that
    /// file is after the move: position in the resolver after the move and
    /// relative path.
    pub resolved_before: &'a str,
    pub expected: usize,
    pub expected_rel: &'a str,
    /// The file it resolved to moved.
    pub target_moved: bool,
    /// The note itself moved.
    pub source_moved: bool,
    /// The text as written still resolves to `expected` after the move.
    pub unchanged_ok: bool,
}

/// The guarantee of `docs/specs/link-update.md` for one link that resolved
/// before the move.
pub(super) fn decide(case: &LinkCase<'_>, after: &LinkResolver) -> Decision {
    // Still resolves to its target through the same step of the resolution
    // order: it means the same thing in the same way, left as written.
    if case.unchanged_ok
        && markdown_mode(case.target, case.source_before, case.resolved_before)
            == markdown_mode(case.target, case.source_after, case.expected_rel)
    {
        return Decision::Keep;
    }
    let candidates = if case.markdown {
        let mode = markdown_mode(case.target, case.source_before, case.resolved_before);
        markdown_candidates(case.target, case.written, case.angle, mode, case.expected_rel, case.source_after)
    } else {
        wiki_candidates(case.written, case.expected_rel, case.source_after)
    };
    let keep_or_refuse = if case.unchanged_ok { Decision::Keep } else { Decision::NotRewritable };
    let Some(preferred) =
        candidates.into_iter().find(|c| after.resolve_index(case.source_after, &c.target) == Some(case.expected))
    else {
        return keep_or_refuse;
    };
    let moved = case.target_moved || case.source_moved;
    if moved && preferred.target.to_lowercase() == case.target.trim().to_lowercase() {
        // Written as preferred, case aside: it resolves as the preferred text.
        return Decision::Keep;
    }
    if !moved && case.unchanged_ok {
        return Decision::Keep;
    }
    if preferred.written == case.written {
        return keep_or_refuse;
    }
    if let Some(quote) = case.frontmatter_quote {
        if !quote_allows(quote, &preferred.written) {
            return keep_or_refuse;
        }
    }
    Decision::Rewrite(preferred.written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_climb_then_descend() {
        assert_eq!(relative_path("b", "a/New.md"), "../a/New.md");
        assert_eq!(relative_path("", "a/New.md"), "a/New.md");
        assert_eq!(relative_path("b", "b/Note.md"), "Note.md");
        assert_eq!(relative_path("c", "b/sub/img.png"), "../b/sub/img.png");
        assert_eq!(relative_path("a/b/c", "a/x.md"), "../../x.md");
        assert_eq!(relative_path("a", "a"), "../a");
    }

    #[test]
    fn extensions_are_kept_only_when_written() {
        assert_eq!(with_extension_rule("a/New.md", "Note"), "a/New");
        assert_eq!(with_extension_rule("a/New.md", "Note.MD"), "a/New.md");
        assert_eq!(with_extension_rule("b/sub/img.png", "img.png"), "b/sub/img.png");
        assert_eq!(with_extension_rule("x/v1.2 notes.md", "v1.2 notes"), "x/v1.2 notes");
        assert_eq!(with_extension_rule("x/LICENSE", "LICENSE"), "x/LICENSE");
        assert_eq!(with_extension_rule("x/n.markdown", "n.markdown"), "x/n.markdown");
    }

    #[test]
    fn wikilink_candidates_follow_the_form_written() {
        let texts = |w, x, s| wiki_candidates(w, x, s).into_iter().map(|c| c.written).collect::<Vec<_>>();
        assert_eq!(texts("Note", "c/d/New.md", "b/x.md"), ["New", "d/New", "c/d/New"]);
        assert_eq!(texts("../a/Note", "a/New.md", "b/x.md"), ["../a/New", "a/New"]);
        assert_eq!(texts("a/Note", "z/a/Note.md", "b/x.md"), ["z/a/Note"]);
        assert_eq!(texts("Note.md", "a/New.md", "b/x.md"), ["New.md", "a/New.md"]);
        // `./` stays when the path does not climb.
        assert_eq!(texts("./Note", "a/New.md", "a/x.md"), ["./New", "a/New"]);
        assert_eq!(texts("./Note", "a/New.md", "b/x.md"), ["../a/New", "a/New"]);
        // A path that a wikilink cannot carry is no candidate.
        assert!(texts("Note", "a#b/x.md", "y.md").iter().all(|t| !t.contains('#')));
        assert_eq!(texts("Note", "a]]b/x.md", "y.md"), ["x"]);
    }

    #[test]
    fn markdown_candidates_encode_and_choose_their_mode() {
        let texts = |t, w, angle, mode, x, s| {
            markdown_candidates(t, w, angle, mode, x, s).into_iter().map(|c| c.written).collect::<Vec<_>>()
        };
        assert_eq!(texts("../a/Note.md", "../a/Note.md", false, Mode::Relative, "a/New note.md", "b/x.md"), [
            "../a/New%20note.md",
            "a/New%20note.md"
        ]);
        assert_eq!(texts("../a/Note.md", "../a/Note.md", true, Mode::Relative, "a/New note.md", "b/x.md"), [
            "../a/New note.md",
            "a/New note.md"
        ]);
        assert_eq!(texts("a/Note.md", "a/Note.md", false, Mode::Root, "a/100% (x).md", "y.md"), [
            "a/100%25%20%28x%29.md",
            "a/100%25%20%28x%29.md"
        ]);
        assert_eq!(texts("Note", "Note", false, Mode::Root, "a/New.md", "y.md"), ["a/New", "a/New"]);
        assert_eq!(texts("Note.md", "Note.md", false, Mode::Suffix, "a/New.md", "b/x.md"), [
            "New.md",
            "a/New.md",
            "../a/New.md"
        ]);
        assert_eq!(texts("s/i.png", "s/i.png", false, Mode::Suffix, "b/s/i.png", "c/x.md"), [
            "b/s/i.png",
            "../b/s/i.png"
        ]);
        // An unbalanced parenthesis cannot sit inside angle brackets.
        assert!(texts("x.md", "x.md", true, Mode::Root, "a(b.md", "y.md").is_empty());
        assert_eq!(texts("x.md", "x.md", false, Mode::Root, "a(b.md", "y.md"), ["a%28b.md", "a%28b.md"]);
    }

    #[test]
    fn modes_follow_the_resolution_order() {
        assert_eq!(markdown_mode("../a/Note.md", "b/x.md", "a/Note.md"), Mode::Relative);
        assert_eq!(markdown_mode("a/Note.md", "y.md", "a/Note.md"), Mode::Root);
        assert_eq!(markdown_mode("sub/img.png", "b/x.md", "b/sub/img.png"), Mode::Relative);
        assert_eq!(markdown_mode("/a/Note.md", "b/x.md", "a/Note.md"), Mode::Root);
        assert_eq!(markdown_mode("Note.md", "b/x.md", "a/Note.md"), Mode::Suffix);
        assert_eq!(markdown_mode("Note", "b/x.md", "b/Note.md"), Mode::Relative);
    }

    #[test]
    fn frontmatter_quotes_forbid_what_yaml_would_read_otherwise() {
        assert!(!quote_allows(Some('\''), "l'été"));
        assert!(quote_allows(Some('"'), "l'été"));
        assert!(!quote_allows(Some('"'), "a\"b"));
        assert!(!quote_allows(None, "a, b"));
        assert!(!quote_allows(None, "100%"));
        assert!(quote_allows(None, "Note"));
    }
}
