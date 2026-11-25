import { describe, expect, it } from "vitest";
import { EditorState, Text } from "@codemirror/state";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { rocksyMarkdown } from "../src/editor/mdlang";
import { extractOutline, OUTLINE_MAX_ROWS, OUTLINE_MAX_TEXT } from "../src/outline";
import { largeNote } from "./largenote";

function outline(src: string) {
  const doc = Text.of(src.split("\n"));
  return extractOutline(rocksyMarkdown.parser.parse(src), doc);
}
const rows = (src: string) => outline(src).rows.map((r) => [r.level, r.text]);
const texts = (src: string) => outline(src).rows.map((r) => r.text);

describe("RP-2: headings in document order with their level", () => {
  it("lists ATX H1 to H6 and setext H1 and H2", () => {
    const src = "# a\n## b\n### c\n#### d\n##### e\n###### f\n\ng\n===\n\nh\n---\n\n####### seven\n#nospace";
    expect(rows(src)).toEqual([[1, "a"], [2, "b"], [3, "c"], [4, "d"], [5, "e"], [6, "f"], [1, "g"], [2, "h"]]);
  });

  it("gives the start position and the 0-based line, duplicates included", () => {
    const src = "intro\n\n## Same\n\ntext\n\nSame\n---\n\n## Same";
    expect(outline(src).rows.map((r) => [r.from, r.line])).toEqual([
      [src.indexOf("## Same"), 2],
      [src.indexOf("Same\n---"), 6],
      [src.lastIndexOf("## Same"), 9],
    ]);
  });

  it("lists headings in quotes, callouts and list items", () => {
    const src = "> # quote\n\n> [!note] t\n> ## callout\n\n- ### item\n  - #### nested\n1. ##### ordered\n\n> - > ###### deep";
    expect(rows(src)).toEqual([[1, "quote"], [2, "callout"], [3, "item"], [4, "nested"], [5, "ordered"], [6, "deep"]]);
    expect(outline(src).rows[0].from).toBe(2);
  });

  it("keeps skipped levels as they are", () => {
    expect(rows("# a\n#### d\n## b")).toEqual([[1, "a"], [4, "d"], [2, "b"]]);
  });

  it("returns nothing for a note without heading", () => {
    expect(outline("just text\n\n- item")).toEqual({ rows: [], omitted: 0, complete: true });
    expect(outline("")).toEqual({ rows: [], omitted: 0, complete: true });
  });
});

describe("RP-3: nothing from code blocks or the frontmatter", () => {
  it("ignores fenced and indented code, also inside containers", () => {
    const src = "```\n# a\n```\n\n~~~md\n# b\nc\n===\n~~~\n\n    # d\n\n> ```\n> # e\n> ```\n\n- x\n\n  ```\n  # f\n  ```\n\n# kept\n\n```\n# unclosed";
    expect(texts(src)).toEqual(["kept"]);
  });

  it("ignores a closed frontmatter, with either closing fence", () => {
    expect(texts("---\n# comment\nk: v\n---\n# kept")).toEqual(["kept"]);
    expect(texts("---\ntitle\n===\n...\n# kept")).toEqual(["kept"]);
  });

  it("is empty when the frontmatter is never closed, as in the editor", () => {
    expect(outline("---\ntitle: x\n\n# one\n## two\n")).toEqual({ rows: [], omitted: 0, complete: true });
  });

  it("does not treat a later --- fence as frontmatter", () => {
    expect(rows("\n---\nTitle\n---\n")).toEqual([[2, "Title"]]);
  });

  it("ignores HTML blocks and tables", () => {
    expect(texts("<div>\n# a\n</div>\n\n| # b |\n|---|\n| # c |")).toEqual([]);
  });
});

describe("row text", () => {
  it("drops the markers", () => {
    expect(texts("#   spaced   \n## closed ##\n# C#\nunder\n=====")).toEqual(["spaced", "closed", "C#", "under"]);
  });

  it("does not list a heading with no text", () => {
    expect(texts("#\n## \n### ###\n# ** **x\n# ok")).toEqual(["** **x", "ok"]);
    expect(texts("# [[]]\n# ![](a.png)")).toEqual(["[[]]"]);
  });

  it("reduces emphasis, code, highlight and strikethrough", () => {
    expect(texts("# *a* **b** _c_ ***d*** `e *f*` ==g== ~~h~~")).toEqual(["a b c d e *f* g h"]);
    expect(texts("# **==`x`==** y\\*z")).toEqual(["x y*z"]);
  });

  it("shows the alias of a wikilink, else its target", () => {
    expect(texts("# [[note|The alias]] and [[other]] and [[n#sec]] and [[#here]] and [[x|]]")).toEqual(["The alias and other and n#sec and #here and x"]);
    expect(texts("# ![[pic.png|300]] ![[doc|Name]]")).toEqual(["pic.png Name"]);
  });

  it("shows the label of a Markdown link and keeps bare brackets", () => {
    expect(texts("# [*the* label](http://e.com/a_(b) \"t\") end")).toEqual(["the label end"]);
    expect(texts("# [label][ref] ![alt|200](a.png) [empty]()")).toEqual(["label alt empty"]);
    expect(texts("# [2026] review [*x*]")).toEqual(["[2026] review [x]"]);
    expect(texts("# see <http://e.com> or https://f.org #tag")).toEqual(["see http://e.com or https://f.org #tag"]);
  });

  it("joins the lines of a multi-line setext heading, quote marks and indentation removed", () => {
    expect(texts("first *line\nsecond* line  \nthird\\\nfourth\n---")).toEqual(["first line second line third fourth"]);
    expect(texts("> one\n> two\n> ===\n\n- three\n  four\n  ---")).toEqual(["one two", "three four"]);
    expect(texts("> > a **b\n> > c** d\n> > e\n> > ---\n\n- > f\n  > g\n  > --")).toEqual(["a b c d e", "f g"]);
  });

  it("is cut to 200 characters without splitting a surrogate pair", () => {
    expect(texts("# " + "a".repeat(500))[0]).toBe("a".repeat(OUTLINE_MAX_TEXT));
    expect(texts("# " + "a".repeat(199) + "\u{1F600}b")[0]).toBe("a".repeat(199));
  });

  it("keeps hostile text literal", () => {
    expect(texts('# <img src=x onerror="alert(1)">')).toEqual(['<img src=x onerror="alert(1)">']);
  });

  it("survives very deep inline nesting", () => {
    // Far beyond the recursion limit of the extractor, and still within what the editor parser accepts.
    const n = 300;
    const r = outline("# " + "*a ".repeat(n) + "b" + " c*".repeat(n));
    expect(r.rows).toHaveLength(1);
    expect(r.rows[0].text.length).toBeLessThanOrEqual(OUTLINE_MAX_TEXT);
  });
});

describe("row cap", () => {
  it("keeps 2000 rows and counts the others", () => {
    const r = outline("# h\n".repeat(OUTLINE_MAX_ROWS + 7) + "#\n");
    expect(r.rows).toHaveLength(OUTLINE_MAX_ROWS);
    expect(r.omitted).toBe(7);
  });
});

describe("completeness of the tree", () => {
  it("is complete for whole parses ending in any block", () => {
    for (const src of ["a\n", "a\n\n\n", "# a\n\n", "---\na: 1\n---\n", "---\nx", "```\ncode\n", "- a\n\n", "> q\n>\n", "\n", "   ", "[a]: http://x\n"])
      expect(outline(src).complete, JSON.stringify(src)).toBe(true);
  });

  it("flags a tree that stops early and lists only what it covers", () => {
    const src = "# first\n\n" + "text\n\n".repeat(2000) + "# last\n";
    const doc = Text.of(src.split("\n"));
    const parse = rocksyMarkdown.parser.startParse(src);
    parse.stopAt(500);
    let tree = null;
    while (!tree) tree = parse.advance();
    const r = extractOutline(tree, doc);
    expect(tree.length).toBeLessThan(doc.length);
    expect(r.complete).toBe(false);
    expect(r.rows.map((x) => x.text)).toEqual(["first"]);
  });

  it("works on the tree of an editor state, partial then completed", () => {
    const src = largeNote().text;
    const state = EditorState.create({ doc: src, extensions: [rocksyMarkdown] });
    const partial = extractOutline(syntaxTree(state), state.doc);
    expect(partial.complete).toBe(false);
    const tree = ensureSyntaxTree(state, state.doc.length, 30000)!;
    const full = extractOutline(tree, state.doc);
    expect(full.complete).toBe(true);
    expect(full.rows.slice(0, partial.rows.length)).toEqual(partial.rows);
  });
});

describe("large note", () => {
  it("lists exactly the generated headings of a note of about 320 KB", () => {
    const note = largeNote();
    expect(note.text.length).toBeGreaterThanOrEqual(320 * 1024);
    const r = outline(note.text);
    expect(r.complete).toBe(true);
    expect(r.omitted).toBe(0);
    expect(r.rows.map((x) => [x.level, x.text])).toEqual(note.headings);
  });
});
