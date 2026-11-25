//! Link extraction: every form of the contract, the traps, and positions;
//! the byte spans of `link_spans` and their agreement with the index.

use super::links::percent_decode;
use super::parse::{parse, RawLink};
use super::{link_spans, LinkKind, LinkSpan};

fn links(text: &str) -> Vec<RawLink> {
    parse(text).links
}

/// (target, heading, alias, embed, markdown) of a link.
type Shape = (String, Option<String>, Option<String>, bool, bool);

fn shapes(text: &str) -> Vec<Shape> {
    links(text).into_iter().map(|l| (l.target, l.heading, l.alias, l.embed, l.markdown)).collect()
}

fn s(target: &str, heading: Option<&str>, alias: Option<&str>, embed: bool, markdown: bool) -> Shape {
    (target.into(), heading.map(Into::into), alias.map(Into::into), embed, markdown)
}

fn targets(text: &str) -> Vec<String> {
    links(text).into_iter().map(|l| l.target).collect()
}

fn slice16(text: &str, range: (u32, u32)) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[range.0 as usize..range.1 as usize]).unwrap()
}

#[test]
fn every_form_of_the_contract() {
    assert_eq!(shapes("[[cible]]"), [s("cible", None, None, false, false)]);
    assert_eq!(shapes("[[cible#titre]]"), [s("cible", Some("titre"), None, false, false)]);
    assert_eq!(shapes("[[cible#^bloc]]"), [s("cible", Some("^bloc"), None, false, false)]);
    assert_eq!(shapes("[[cible|alias]]"), [s("cible", None, Some("alias"), false, false)]);
    assert_eq!(shapes("[[dossier/Ma note#Un titre|un alias]]"), [s("dossier/Ma note", Some("Un titre"), Some("un alias"), false, false)]);
    assert_eq!(shapes("![[image.png]]"), [s("image.png", None, None, true, false)]);
    assert_eq!(shapes("![[note#section]] et ![[doc.pdf|200]]"), [s("note", Some("section"), None, true, false), s("doc.pdf", None, Some("200"), true, false)]);
    assert_eq!(shapes("[texte](chemin.md)"), [s("chemin.md", None, Some("texte"), false, true)]);
    assert_eq!(shapes("![alt](img/chemin.png)"), [s("img/chemin.png", None, Some("alt"), true, true)]);
    assert_eq!(shapes("[t](../a/Ma%20note.md#Titre \"infobulle\")"), [s("../a/Ma note.md", Some("Titre"), Some("t"), false, true)]);
    assert_eq!(shapes("![](photo.jpg)"), [s("photo.jpg", None, None, true, true)]);
}

#[test]
fn urls_and_in_note_links_are_ignored() {
    for text in [
        "[site](https://example.com/page.md)",
        "[site](http://example.com)",
        "[mail](mailto:a@b.c)",
        "![logo](https://example.com/logo.png)",
        "[app](obsidian://open?vault=x&file=y)",
        "[[#titre interne]]",
        "[[#^bloc|alias]]",
        "[ancre](#titre)",
        "[ref][1] et [^note]",
        "[texte] (pas un lien)",
        "[[]] [[ ]] [[|x]]",
        "<https://example.com/[[x]]>",
    ] {
        assert!(links(text).is_empty(), "{text}");
    }
    assert_eq!(targets("[url](https://x.org) puis [[Vrai]] et [local](a.md)"), ["Vrai", "a.md"]);
}

#[test]
fn code_is_not_scanned() {
    assert_eq!(targets("`[[code]]` puis [[vrai]]"), ["vrai"]);
    assert_eq!(targets("``[x](a.md) ` encore`` [[vrai]]"), ["vrai"]);
    assert_eq!(targets("```\n[[dans un bloc]]\n[x](y.md)\n```\n[[apres]]"), ["apres"]);
    assert_eq!(targets("~~~md\n![[img.png]]\n~~~\n\n![[vrai.png]]"), ["vrai.png"]);
    assert_eq!(targets("texte\n\n    [[code indenté]]\n\n[[vrai]]"), ["vrai"]);
    assert_eq!(targets("- item\n  ```\n  [[non]]\n  ```\n  [[oui]]"), ["oui"]);
    assert_eq!(targets("> ```\n> [[non]]\n> ```\n> [[oui]]"), ["oui"]);
    // Frontmatter is not body text: only its quoted values hold links.
    assert_eq!(targets("---\nlien: [[non cité]]\ncode: `[[x]]`\n---\n[[corps]]"), ["corps"]);
}

#[test]
fn links_are_found_in_every_kind_of_block() {
    let text = "# Titre [[h]]\n\npara [[p1]] et [[p2]]\n\n- item [[l1]]\n  - sous ![[l2.png]]\n\n> [!note] [[c1]]\n> suite [m](c2.md)\n\n| a | b |\n|---|---|\n| [[t1\\|alias]] | [[t2]] |\n\n1. [[o1]]";
    assert_eq!(targets(text), ["h", "p1", "p2", "l1", "l2.png", "c1", "c2.md", "t1", "t2", "o1"]);
    let all = links(text);
    assert_eq!(all[7].alias.as_deref(), Some("alias"), "escaped pipe in a table");
    assert_eq!(all.iter().map(|l| l.line).collect::<Vec<_>>(), [0, 2, 2, 4, 5, 7, 8, 12, 12, 14]);
    // Without any `#` in the text, links are still found.
    assert_eq!(targets("simple [[lien]]"), ["lien"]);
}

#[test]
fn tags_and_links_coexist() {
    let parsed = parse("voir [[Note#Titre]] #tag et [x](a.md#b) #autre\n");
    assert_eq!(parsed.occs.iter().map(|o| o.tag).collect::<Vec<_>>(), ["tag", "autre"]);
    assert_eq!(parsed.links.len(), 2);
    assert_eq!(parsed.links[0].heading.as_deref(), Some("Titre"));
    assert_eq!(parsed.links[1].heading.as_deref(), Some("b"));
}

#[test]
fn positions_are_utf16_columns_on_codemirror_lines() {
    // "🎉" is two units; the embed starts at its "!".
    let all = links("🎉 [[A]] et ![[b.png]]");
    assert_eq!((all[0].line, all[0].col), (0, 3));
    assert_eq!((all[1].line, all[1].col), (0, 12));

    // CRLF and lone CR end lines; a byte-order mark counts for one unit.
    let all = links("\u{feff}[[bom]] x\r\nligne\r\né [[crlf]]\rfin [m](cr.md)");
    assert_eq!(all.iter().map(|l| (l.target.as_str(), l.line, l.col)).collect::<Vec<_>>(), [("bom", 0, 1), ("crlf", 2, 2), ("cr.md", 3, 4)]);
}

#[test]
fn excerpt_shows_the_line_and_where_the_link_is() {
    let all = links("  - été 🎉 [[Ma note|alias]] puis ![img](a b.png) fin");
    assert_eq!(all[0].excerpt, "- été 🎉 [[Ma note|alias]] puis ![img](a b.png) fin");
    assert_eq!(slice16(&all[0].excerpt, all[0].range), "[[Ma note|alias]]");
    assert_eq!(slice16(&all[1].excerpt, all[1].range), "![img](a b.png)");
    assert_eq!(all[1].target, "a");

    // A link far down a very long line: windowed, still pointing at the link.
    let line = format!("{} [[loin]] {}", "é".repeat(700), "z".repeat(700));
    let link = &links(&line)[0];
    assert!(link.excerpt.chars().count() <= 240);
    assert_eq!(slice16(&link.excerpt, link.range), "[[loin]]");
    assert_eq!(link.col, 701);
}

#[test]
fn links_nested_in_the_text_of_a_link() {
    // An image inside a link: both, the outer one first.
    assert_eq!(
        shapes("[![alt](img/a.png)](note.md)"),
        // The text of the outer link is its alias, as for any Markdown link.
        [s("note.md", None, Some("![alt](img/a.png)"), false, true), s("img/a.png", None, Some("alt"), true, true)]
    );
    // Even when the outer destination is a URL (no hit for it).
    assert_eq!(targets("[![badge](b.svg)](https://ci.example)"), ["b.svg"]);
    // In the reference form.
    assert_eq!(targets("[![badge](b.svg)][ref]"), ["b.svg"]);
    // A wikilink or an embed in link text.
    assert_eq!(targets("[voir [[Cible]] ici](y.md) puis [[z]]"), ["y.md", "Cible", "z"]);
    assert_eq!(targets("[![[i.png]]](n.md)"), ["n.md", "i.png"]);
    // Several levels.
    assert_eq!(targets("[a [b [c](c.md)](b.md)](a.md)"), ["a.md", "b.md", "c.md"]);
    // The destination is never scanned, tags stay ignored in link text.
    assert_eq!(targets("[t](a.md \"[[pas un lien]]\")"), ["a.md"]);
    let parsed = parse("[#pas-tag [[x]]](y.md) #tag");
    assert_eq!(parsed.occs.iter().map(|o| o.tag).collect::<Vec<_>>(), ["tag"]);
    // A `#` right after the link does not follow a blank, even when the
    // link text ends with one.
    let parsed = parse("[a ](y.md)#non [b [[c]] ](d.md)#non [e ](f.md) #oui");
    assert_eq!(parsed.occs.iter().map(|o| o.tag).collect::<Vec<_>>(), ["oui"]);
    // Positions of the inner links.
    let all = links("é [![a](i.png)](n.md)");
    assert_eq!(all.iter().map(|l| (l.target.as_str(), l.col)).collect::<Vec<_>>(), [("n.md", 2), ("i.png", 3)]);
}

#[test]
fn wikilinks_in_quoted_frontmatter_values() {
    let text = "---\n\
        titre: Sans lien\n\
        parent: \"[[Parent]]\"\n\
        autre: '[[Dossier/Autre#Titre|alias]]'\n\
        liste:\n  - \"[[Un]]\"\n  - '![[deux.png]]'\n  - [[non cité]]\n\
        flux: [\"[[A]]\", 'texte', \"[[B]] et [[C]]\"]\n\
        imbriqué:\n  clé: \"[[Profond]]\"\n\
        # \"[[commentaire]]\"\n\
        après: x # \"[[commentaire]]\"\n\
        texte: il dit \"[[pas une valeur]]\"\n\
        échappé: \"[[a\\\"b]]\"\n\
        simple: 'l''[[esc]]'\n\
        md: \"[x](lien.md)\"\n\
        multi: \"[[début\n  suite]]\"\n\
        tags: [\"#t\"]\n\
        ---\n[[Corps]]\n";
    let all = links(text);
    assert_eq!(
        all.iter().map(|l| (l.target.as_str(), l.line, l.embed)).collect::<Vec<_>>(),
        [
            ("Parent", 2, false),
            ("Dossier/Autre", 3, false),
            ("Un", 5, false),
            ("deux.png", 6, true),
            ("A", 8, false),
            ("B", 8, false),
            ("C", 8, false),
            ("Profond", 10, false),
            ("Corps", 21, false),
        ]
    );
    assert_eq!((all[1].heading.as_deref(), all[1].alias.as_deref()), (Some("Titre"), Some("alias")));
    assert!(all.iter().all(|l| !l.markdown));
    // Columns and excerpts as for body links.
    assert_eq!((all[0].col, all[2].col, all[3].col, all[5].col), (9, 5, 5, 26));
    assert_eq!(slice16(&all[0].excerpt, all[0].range), "[[Parent]]");
    // The frontmatter tag is still read.
    assert_eq!(parse(text).occs.iter().map(|o| o.tag).collect::<Vec<_>>(), ["t"]);
    // A frontmatter with links and nothing after it.
    assert_eq!(targets("---\nx: \"[[seul]]\"\n---"), ["seul"]);
    // Not a frontmatter: not closed, or not at the start.
    assert_eq!(targets("---\nx: \"[[a]]\"\n"), ["a"], "an unclosed block is body text");
    assert_eq!(targets("texte\n---\nx: '[[a]]'\n---\n"), ["a"]);
}

// ---- Spans ----------------------------------------------------------------

fn span_of<'a>(text: &'a str, l: &LinkSpan) -> (&'a str, &'a str) {
    (&text[l.span.clone()], &text[l.path.clone()])
}

#[test]
fn spans_cover_the_path_as_written() {
    let text = "[[Note]] [[ dossier/Ma note #Titre|alias]] ![[img.png|300]]\n\
        | [[T1\\|a]] | [[t2#h\\|b]] |\n|---|---|\n| x | y |\n\
        [t](../a/Ma%20note.md#Un%20titre \"infobulle\") ![i](<Mon image.png>) [c](caf%C3%A9.md)\n\
        [![alt](img/a.png)](n%2Fote.md) [r](< x.md >)\n";
    let spans = link_spans(text);
    let got: Vec<(&str, &str)> = spans.iter().map(|l| span_of(text, l)).collect();
    assert_eq!(
        got,
        [
            ("[[Note]]", "Note"),
            ("[[ dossier/Ma note #Titre|alias]]", "dossier/Ma note"),
            ("![[img.png|300]]", "img.png"),
            ("[[T1\\|a]]", "T1"),
            ("[[t2#h\\|b]]", "t2"),
            ("[t](../a/Ma%20note.md#Un%20titre \"infobulle\")", "../a/Ma%20note.md"),
            ("![i](<Mon image.png>)", "Mon image.png"),
            ("[c](caf%C3%A9.md)", "caf%C3%A9.md"),
            ("[![alt](img/a.png)](n%2Fote.md)", "n%2Fote.md"),
            ("![alt](img/a.png)", "img/a.png"),
            ("[r](< x.md >)", "x.md"),
        ]
    );
    let flags: Vec<(LinkKind, bool, bool)> = spans.iter().map(|l| (l.kind, l.markdown, l.angle)).collect();
    assert_eq!(flags[2], (LinkKind::Embed, false, false));
    assert_eq!(flags[6], (LinkKind::Embed, true, true));
    assert_eq!(flags[10], (LinkKind::Link, true, true));
    assert_eq!(spans[7].target, "café.md");
    assert_eq!(spans[8].target, "n/ote.md");
    // The rule of the spec: the path as written gives the target.
    for l in &spans {
        let raw = &text[l.path.clone()];
        let expected = if l.markdown { percent_decode(raw).trim().to_string() } else { raw.to_string() };
        assert_eq!(expected, l.target, "{raw}");
        assert!(!l.frontmatter);
    }
}

#[test]
fn spans_with_bom_crlf_and_multibyte_text() {
    let text = "\u{feff}---\r\nlien: \"[[Été]]\"\r\n---\r\n🎉 [[Ça va]] et\r\n\
        ```\r\n[[code]]\r\n```\r\n`[[code]]` [x](d%C3%A9j%C3%A0.md)\rfin ![[ü.png]]";
    let spans = link_spans(text);
    let got: Vec<(&str, &str, u32, u32, bool)> =
        spans.iter().map(|l| (&text[l.span.clone()], &text[l.path.clone()], l.line, l.col, l.frontmatter)).collect();
    assert_eq!(
        got,
        [
            ("[[Été]]", "Été", 1, 7, true),
            ("[[Ça va]]", "Ça va", 3, 3, false),
            ("[x](d%C3%A9j%C3%A0.md)", "d%C3%A9j%C3%A0.md", 7, 11, false),
            ("![[ü.png]]", "ü.png", 8, 4, false),
        ]
    );
    // Byte offsets in the whole text, BOM (3 bytes) and CRLF (2) included.
    assert_eq!(spans[0].span.start, 3 + 3 + 2 + "lien: \"".len());
    for l in &spans {
        assert!(text.is_char_boundary(l.span.start) && text.is_char_boundary(l.span.end));
        assert!(text.is_char_boundary(l.path.start) && text.is_char_boundary(l.path.end));
    }
}

#[test]
fn frontmatter_links_have_exact_spans() {
    let text = "---\nliste: [\"[[A]]\", '![[b c.png|x]]']\n- \" [[ D ]] \"\n---\n";
    let got: Vec<(&str, &str, bool)> =
        link_spans(text).iter().map(|l| (&text[l.span.clone()], &text[l.path.clone()], l.frontmatter)).collect();
    assert_eq!(got, [("[[A]]", "A", true), ("![[b c.png|x]]", "b c.png", true), ("[[ D ]]", "D", true)]);
}

/// The spans and the index agree on every link: same order, targets,
/// headings, aliases, kinds, lines and columns.
fn assert_agree(text: &str) -> usize {
    let index = parse(text).links;
    let spans = link_spans(text);
    assert_eq!(index.len(), spans.len(), "{text:?}");
    for (a, b) in index.iter().zip(&spans) {
        assert_eq!(
            (&a.target, &a.heading, &a.alias, a.embed, a.markdown, a.line, a.col),
            (&b.target, &b.heading, &b.alias, b.kind == LinkKind::Embed, b.markdown, b.line, b.col),
            "{text:?}"
        );
        // The span starts where the index says the link starts.
        let line_start = text[..b.span.start].rfind(['\n', '\r']).map_or(0, |p| p + 1);
        let col: usize = text[line_start..b.span.start].chars().map(char::len_utf16).sum();
        assert_eq!(col as u32, a.col, "{text:?}");
        assert!(b.span.start <= b.path.start && b.path.end <= b.span.end, "{text:?}");
    }
    spans.len()
}

#[test]
fn link_spans_agree_with_the_index() {
    let mut total = 0;
    for text in [
        "# Titre [[h]]\n\npara [[p1]] et [[p2]]\n\n- item [[l1]]\n  - sous ![[l2.png]]\n\n> [!note] [[c1]]\n> suite [m](c2.md)\n\n| a | b |\n|---|---|\n| [[t1\\|alias]] | [[t2]] |\n\n1. [[o1]]",
        "\u{feff}[[bom]] x\r\nligne\r\né [[crlf]]\rfin [m](cr.md)",
        "---\na: \"[[x]]\"\nb: ['[[y]]']\n---\n[![i](a.png)](b.md) [[z]]",
        "  - été 🎉 [[Ma note|alias]] puis ![img](a b.png) fin",
        "```\n[[non]]\n```\n    [[indenté]]\n\n[[oui]] `[[non]]`",
    ] {
        total += assert_agree(text);
    }
    // Generated lines of brackets, escapes and links.
    let pieces = ["[", "]", "(", ")", "[[", "]]", "\\", "!", "`", " ", "a", "é", "🎉", "|", "#", "[a](b.md)", "[[n|a]]", "![[i.png]]", "<x>", "%20", "\r\n", "\n"];
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    for round in 0..3000 {
        let mut text = String::new();
        if round % 5 == 0 {
            text.push_str("---\nk: \"[[f]] [[g|h]]\"\n---\n");
        }
        for _ in 0..(1 + round % 30) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            text.push_str(pieces[(state >> 11) as usize % pieces.len()]);
        }
        total += assert_agree(&text);
    }
    assert!(total > 2000, "the generator must produce links ({total})");
}
