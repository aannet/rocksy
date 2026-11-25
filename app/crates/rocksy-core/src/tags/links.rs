//! Link syntax: what a wikilink or a Markdown link points to.
//!
//! Recognised (see CONTRACT.md, "Liens"): `[[target]]`, `[[target#heading]]`,
//! `[[target#^block]]`, `[[target|alias]]`, embeds `![[...]]`, Markdown links
//! `[text](path.md)` and images `![alt](path.png)` to a local file. Links to
//! a URL (`http:`, `mailto:`, any scheme) and links inside the same note
//! (`[[#heading]]`, `[text](#heading)`) are not links between files.

/// Target of a link as written in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkTarget {
    /// Target without heading nor alias (percent-decoded for a Markdown
    /// link).
    pub target: String,
    /// Heading or block (`^id`), without the `#`.
    pub heading: Option<String>,
    pub alias: Option<String>,
    /// Byte range of the path as written (before percent decoding, without
    /// heading, alias, title or angle brackets, trimmed like `target`),
    /// relative to the string given to the parser.
    pub path: (usize, usize),
    /// Markdown destination written `<...>`.
    pub angle: bool,
}

impl LinkTarget {
    /// The same target with `path` moved by `base` bytes (from a part of a
    /// line to the line).
    pub(crate) fn shifted(mut self, base: usize) -> Self {
        self.path = (self.path.0 + base, self.path.1 + base);
        self
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Range of `s.trim()` inside `s`, shifted by `base`.
fn trimmed_range(s: &str, base: usize) -> (usize, usize) {
    let lead = s.len() - s.trim_start().len();
    (base + lead, base + lead + s.trim().len())
}

/// Parses the inside of `[[...]]`. `None` for a link inside the same note.
pub(crate) fn parse_wikilink(inner: &str) -> Option<LinkTarget> {
    let (left, alias) = match inner.find('|') {
        Some(pos) => (&inner[..pos], Some(&inner[pos + 1..])),
        None => (inner, None),
    };
    // Inside a table the separator is written `\|`.
    let left = left.strip_suffix('\\').unwrap_or(left);
    let (target, heading) = match left.find('#') {
        Some(pos) => (&left[..pos], Some(&left[pos + 1..])),
        None => (left, None),
    };
    let path = trimmed_range(target, 0);
    let target = non_empty(target)?;
    Some(LinkTarget { target, heading: heading.and_then(non_empty), alias: alias.and_then(non_empty), path, angle: false })
}

/// True if `dest` starts with a URI scheme (`http:`, `mailto:`, `obsidian:`)
/// or is protocol-relative (`//host`).
fn has_scheme(dest: &str) -> bool {
    if dest.starts_with("//") {
        return true;
    }
    let Some(colon) = dest.find(':') else { return false };
    let scheme = &dest[..colon];
    // One letter is a Windows drive, not a scheme.
    scheme.len() >= 2
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// Decodes `%20`-style escapes; invalid sequences are kept as written, and
/// a result that is not UTF-8 keeps the whole string as written. The
/// interface applies the same rule (`percentDecode` in `app/ui/src/resolve.ts`).
pub fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Longest alias taken from the text of a Markdown link, in characters.
pub(crate) const MARKDOWN_ALIAS_MAX: usize = 240;

/// The alias of a Markdown link: its text, trimmed, cut to
/// [`MARKDOWN_ALIAS_MAX`] characters (an ellipsis marks the cut). The cut
/// keeps links nested in a long text from copying it once per level.
fn markdown_alias(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    Some(match t.char_indices().nth(MARKDOWN_ALIAS_MAX) {
        Some((cut, _)) => format!("{}…", t[..cut].trim_end()),
        None => t.to_string(),
    })
}

/// Parses a Markdown link: `text` is what is between the brackets, `dest`
/// what is between the parentheses (destination and optional title).
/// `None` for a URL or a link inside the same note. `path` is relative to
/// `dest`.
pub(crate) fn parse_markdown_link(text: &str, dest: &str) -> Option<LinkTarget> {
    let lead = dest.len() - dest.trim_start().len();
    let trimmed = dest.trim();
    let (path, base, angle) = if let Some(rest) = trimmed.strip_prefix('<') {
        (&rest[..rest.find('>')?], lead + 1, true)
    } else {
        // The destination ends at the first blank; a title may follow.
        (trimmed.split(|c: char| c.is_whitespace()).next().unwrap_or(""), lead, false)
    };
    if path.is_empty() || path.starts_with('#') || has_scheme(path) {
        return None;
    }
    let (file, heading) = match path.find('#') {
        Some(pos) => (&path[..pos], Some(&path[pos + 1..])),
        None => (path, None),
    };
    let span = trimmed_range(file, base);
    let target = non_empty(&percent_decode(file.trim()))?;
    Some(LinkTarget {
        target,
        heading: heading.map(percent_decode).as_deref().and_then(non_empty),
        alias: markdown_alias(text),
        path: span,
        angle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Shape = (String, Option<String>, Option<String>);

    fn t(target: &str, heading: Option<&str>, alias: Option<&str>) -> Option<Shape> {
        Some((target.into(), heading.map(Into::into), alias.map(Into::into)))
    }

    fn shape(l: Option<LinkTarget>) -> Option<Shape> {
        l.map(|l| (l.target, l.heading, l.alias))
    }

    fn wiki(inner: &str) -> Option<Shape> {
        shape(parse_wikilink(inner))
    }

    fn md(text: &str, dest: &str) -> Option<Shape> {
        shape(parse_markdown_link(text, dest))
    }

    /// The path as written, sliced with the range the parser gives.
    fn wiki_path(inner: &str) -> &str {
        let p = parse_wikilink(inner).unwrap().path;
        &inner[p.0..p.1]
    }

    fn md_path(dest: &str) -> (&str, bool) {
        let l = parse_markdown_link("x", dest).unwrap();
        (&dest[l.path.0..l.path.1], l.angle)
    }

    #[test]
    fn path_ranges_cover_the_path_as_written() {
        assert_eq!(wiki_path("Note"), "Note");
        assert_eq!(wiki_path("  dossier/Ma note  # Titre | alias"), "dossier/Ma note");
        assert_eq!(wiki_path("Note\\|alias"), "Note");
        assert_eq!(wiki_path("Été 🎉\\|a"), "Été 🎉");
        assert_eq!(wiki_path(" a|b|c"), "a");
        assert_eq!(md_path("note.md"), ("note.md", false));
        assert_eq!(md_path("  ../a/Ma%20note.md#Un%20titre \"t\" "), ("../a/Ma%20note.md", false));
        assert_eq!(md_path("<Ma note.md#h>"), ("Ma note.md", true));
        assert_eq!(md_path(" < Ma note.md > \"t\""), ("Ma note.md", true));
        assert_eq!(md_path("caf%C3%A9.md"), ("caf%C3%A9.md", false));
    }

    #[test]
    fn wikilink_forms() {
        assert_eq!(wiki("Note"), t("Note", None, None));
        assert_eq!(wiki("dossier/Ma note"), t("dossier/Ma note", None, None));
        assert_eq!(wiki("Note#Titre long"), t("Note", Some("Titre long"), None));
        assert_eq!(wiki("Note#^bloc-1"), t("Note", Some("^bloc-1"), None));
        assert_eq!(wiki("Note|alias affiché"), t("Note", None, Some("alias affiché")));
        assert_eq!(wiki("Note#Titre|alias"), t("Note", Some("Titre"), Some("alias")));
        assert_eq!(wiki(" Note # Titre | a|b "), t("Note", Some("Titre"), Some("a|b")));
        assert_eq!(wiki("Note\\|alias"), t("Note", None, Some("alias")));
        assert_eq!(wiki("image.png|300"), t("image.png", None, Some("300")));
        assert_eq!(wiki("Note#"), t("Note", None, None));
        // Links inside the same note, and empty links.
        assert_eq!(wiki("#Titre"), None);
        assert_eq!(wiki("#^bloc|alias"), None);
        assert_eq!(wiki(""), None);
        assert_eq!(wiki(" | alias"), None);
    }

    #[test]
    fn markdown_link_forms() {
        assert_eq!(md("texte", "note.md"), t("note.md", None, Some("texte")));
        assert_eq!(md("", "img/photo.png"), t("img/photo.png", None, None));
        assert_eq!(md("x", "../autre/Ma%20note.md#Un%20titre"), t("../autre/Ma note.md", Some("Un titre"), Some("x")));
        assert_eq!(md("x", "note.md \"un titre\""), t("note.md", None, Some("x")));
        assert_eq!(md("x", "<Ma note.md>"), t("Ma note.md", None, Some("x")));
        assert_eq!(md("x", "caf%C3%A9.md"), t("café.md", None, Some("x")));
        assert_eq!(md("x", "100%.md"), t("100%.md", None, Some("x")));
        // URLs and in-note anchors are not file links.
        for dest in ["http://example.com/a.md", "https://x.org", "mailto:a@b.c", "obsidian://open?vault=x", "//host/x", "#titre", "", "ftp://x/y.png", "tel:123"] {
            assert_eq!(md("x", dest), None, "{dest}");
        }
        // A Windows drive letter is not a scheme.
        assert!(parse_markdown_link("x", "C:/notes/a.md").is_some());
    }

    #[test]
    fn a_long_link_text_gives_a_cut_alias() {
        let long = format!(" {} ", "é".repeat(500));
        let alias = parse_markdown_link(&long, "a.md").unwrap().alias.unwrap();
        assert_eq!(alias.chars().count(), MARKDOWN_ALIAS_MAX + 1);
        assert!(alias.ends_with('…') && alias.starts_with('é'));
        let exact = "x".repeat(MARKDOWN_ALIAS_MAX);
        assert_eq!(parse_markdown_link(&exact, "a.md").unwrap().alias.as_deref(), Some(exact.as_str()));
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("%C3%A9t%C3%A9"), "été");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%2"), "%zz%2");
        assert_eq!(percent_decode("%FF"), "%FF", "invalid UTF-8 is left as written");
        assert_eq!(percent_decode("plain"), "plain");
    }
}
