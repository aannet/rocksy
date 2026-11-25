import { describe, expect, it } from "vitest";
import { Text } from "@codemirror/state";
import { rocksyMarkdown } from "../src/editor/mdlang";
import { countText, groupTags, PROPERTIES_MAX_KEYS, PROPERTY_MAX_VALUE, readProperties, TAGS_MAX_ROWS, type Properties } from "../src/noteinfo";
import { extractOutline } from "../src/outline";
import type { Fragment } from "../src/types";
import { largeNote } from "./largenote";

const read = (src: string) => readProperties(Text.of(src.split("\n")));
function props(frontmatter: string) {
  const r = read(`---\n${frontmatter}\n---\nbody`);
  if (r.status !== "ok") throw new Error(r.status);
  return r.properties;
}
const plain = (frontmatter: string) => props(frontmatter).map(({ truncated: _, ...p }) => p);

describe("RP-18: frontmatter fences", () => {
  it("says when there is none or when it is not closed", () => {
    for (const src of ["", "text", "\n---\na: 1\n---", " ---\na: 1\n---", "----\na: 1\n---", "\uFEFF---\na: 1\n---"])
      expect(read(src), JSON.stringify(src)).toEqual({ status: "none" });
    for (const src of ["---", "---\na: 1", "---\na: 1\n----\n ---"]) expect(read(src), JSON.stringify(src)).toEqual({ status: "unclosed" });
  });

  it("accepts --- and ... with trailing blanks", () => {
    expect(read("--- \t\n...  ")).toEqual({ status: "ok", properties: [], omitted: 0, endLine: 1 });
    expect(read("---\na: 1\n---\t\nb: 2")).toMatchObject({ status: "ok", endLine: 2, properties: [{ key: "a" }] });
  });

  it("agrees with the editor parser on where the frontmatter ends", () => {
    const cases = [
      "---\n---\n# h",
      "---\na: 1\n---\n# h",
      "---\na: 1\n...\n# h",
      "--- \na: 1\n---  \n\n# h",
      "---\na: |\n  ---\n---\n# h",
      "---\na: 1\n ---\n....\n----\n---\n# h",
      "---\na: 1\n---",
      "---\na: 1\n# h",
      "---",
      "text\n---\n",
      "\n---\n---\n",
      " ---\n---\n",
      "---x\n---\n",
    ];
    for (const src of cases) {
      const doc = Text.of(src.split("\n"));
      const node = rocksyMarkdown.parser.parse(src).topNode.getChild("Frontmatter");
      const r = readProperties(doc);
      if (r.status === "none") expect(node, JSON.stringify(src)).toBeNull();
      else {
        expect(node, JSON.stringify(src)).not.toBeNull();
        const last = doc.lineAt(node!.to);
        if (r.status === "ok") expect(last.number - 1, JSON.stringify(src)).toBe(r.endLine);
        else {
          // Unclosed: the editor takes the whole note.
          expect(node!.to, JSON.stringify(src)).toBe(doc.length);
          expect(extractOutline(rocksyMarkdown.parser.parse(src), doc).rows).toEqual([]);
        }
      }
    }
  });
});

describe("RP-18: keys and values", () => {
  it("lists keys in file order, duplicates included", () => {
    expect(plain("b: 2\na: 1\nb: 3")).toEqual([
      { key: "b", kind: "value", value: "2" },
      { key: "a", kind: "value", value: "1" },
      { key: "b", kind: "value", value: "3" },
    ]);
  });

  it("needs a colon followed by a blank or the end of the line", () => {
    expect(props("a:\t1\nurl: http://x.org:80/a\n\"quoted key\": v\n'k' : v\nwith space  : v").map((p) => p.key)).toEqual(["a", "url", "quoted key", "k", "with space"]);
    expect(plain("a:b\n- x: 1\n  y: 2\n# c: 3")).toEqual([]);
  });

  it("hides the lines that belong to no key", () => {
    expect(plain("  lost: 1\n- lost\nk: v")).toEqual([{ key: "k", kind: "value", value: "v" }]);
  });

  it("shows a value as written, trimmed, one pair of outer quotes removed", () => {
    expect(props("a:   x  \nb: \"q\"\nc: ''twice''\nd: \"open\ne: [a, b]\nf: &x 2026-01-01 # note\ng: \"a\\nb\"\nh: \"\ni:").map((p) => p.kind === "value" && p.value)).toEqual([
      "x",
      "q",
      "'twice'",
      '"open',
      "[a, b]",
      "&x 2026-01-01 # note",
      "a\\nb",
      '"',
      "",
    ]);
  });

  it("reads a list, indented or not, skipping blank and comment lines", () => {
    expect(plain("tags:\n  - one\n\n# c\n  # d\n- \"two\"\n  -\n  - k: v\nz: 1")).toEqual([
      { key: "tags", kind: "list", items: ["one", "two", "", "k: v"] },
      { key: "z", kind: "value", value: "1" },
    ]);
  });

  it("shows any other continuation as raw lines", () => {
    expect(plain("map:\n  a: 1\n\n  b: 2\nmixed:\n  - a\n    more\ninline: start\n  - not a list\nflat:\n-nospace")).toEqual([
      { key: "map", kind: "raw", value: "", lines: ["  a: 1", "  b: 2"] },
      { key: "mixed", kind: "raw", value: "", lines: ["  - a", "    more"] },
      { key: "inline", kind: "raw", value: "start", lines: ["  - not a list"] },
      { key: "flat", kind: "raw", value: "", lines: ["-nospace"] },
    ]);
  });

  it("keeps blank and # lines inside a block scalar only", () => {
    expect(plain("a: |-\n  one\n\n  # two\n\n# out\nb: >\n\nc: >2 # k\n    x\nd: v")).toEqual([
      { key: "a", kind: "raw", value: "|-", lines: ["  one", "", "  # two"] },
      { key: "b", kind: "value", value: ">" },
      { key: "c", kind: "raw", value: ">2 # k", lines: ["    x"] },
      { key: "d", kind: "value", value: "v" },
    ]);
    expect(plain("m:\n  s: |\n    # in\n\n    end\n  # out\n  t: 1\nl:\n  - >\n    # in")).toEqual([
      { key: "m", kind: "raw", value: "", lines: ["  s: |", "    # in", "", "    end", "  t: 1"] },
      { key: "l", kind: "raw", value: "", lines: ["  - >", "    # in"] },
    ]);
  });

  it("keeps hostile text literal", () => {
    expect(plain('<b>k</b>: <script>alert(1)</script> [[x]] #y')).toEqual([{ key: "<b>k</b>", kind: "value", value: "<script>alert(1)</script> [[x]] #y" }]);
  });

  it("keeps 200 keys and counts the others", () => {
    const r = read(`---\n${Array.from({ length: PROPERTIES_MAX_KEYS + 5 }, (_, i) => `k${i}: ${i}`).join("\n")}\n---`) as Extract<Properties, { status: "ok" }>;
    expect(r.properties).toHaveLength(PROPERTIES_MAX_KEYS);
    expect(r.properties[199].key).toBe("k199");
    expect(r.omitted).toBe(5);
  });

  it("cuts a displayed value to 500 characters", () => {
    const x = "x".repeat(PROPERTY_MAX_VALUE);
    expect(props(`a: ${x}`)[0]).toEqual({ key: "a", kind: "value", value: x, truncated: false });
    expect(props(`a: ${x}y`)[0]).toEqual({ key: "a", kind: "value", value: x, truncated: true });
    expect(props(`a: ${"x".repeat(499)}\u{1F600}`)[0]).toMatchObject({ value: "x".repeat(499), truncated: true });
  });

  it("cuts a list and raw lines over their whole length, line breaks counted", () => {
    const list = props("a:\n" + `  - ${"i".repeat(99)}\n`.repeat(20) + "b: 1")[0];
    expect(list.kind === "list" && [list.items.join("\n").length, list.items.length, list.truncated]).toEqual([499, 5, true]);
    const empty = props("a:\n" + "  -\n".repeat(2000))[0];
    expect(empty.kind === "list" && empty.items.length).toBe(PROPERTY_MAX_VALUE + 1);
    const raw = props(`a: ${"v".repeat(100)}\n  ${"r".repeat(1000)}\n  next`)[0];
    expect(raw.kind === "raw" && [raw.value.length + 1 + raw.lines.join("\n").length, raw.lines.length, raw.truncated]).toEqual([500, 1, true]);
    expect(props("a:\n  b: 1")[0].truncated).toBe(false);
  });
});

describe("RP-19: tag rows", () => {
  const frag = (tag: string, tagLine = 0): Fragment => ({ path: "p.md", tag, source: "inline", startLine: tagLine, endLine: tagLine, tagLine, tagCol: 0, excerpt: "" });

  it("gives one row per tag ignoring case, first spelling, occurrences, sorted by name", () => {
    const r = groupTags(["Zed", "alpha", "ALPHA", "Beta/gamma", "beta/Gamma", "alpha/x", "Alpha"].map((t, i) => frag(t, i)));
    expect(r).toEqual({
      rows: [
        { tag: "alpha", count: 3 },
        { tag: "alpha/x", count: 1 },
        { tag: "Beta/gamma", count: 2 },
        { tag: "Zed", count: 1 },
      ],
      omitted: 0,
    });
  });

  it("adds no parent level", () => {
    expect(groupTags([frag("a/b/c")]).rows).toEqual([{ tag: "a/b/c", count: 1 }]);
  });

  it("handles no tag and caps at 400 rows", () => {
    expect(groupTags([])).toEqual({ rows: [], omitted: 0 });
    const r = groupTags(Array.from({ length: TAGS_MAX_ROWS + 3 }, (_, i) => frag(`t${String(i).padStart(4, "0")}`)));
    expect(r.rows).toHaveLength(TAGS_MAX_ROWS);
    expect(r.rows[0].tag).toBe("t0000");
    expect(r.omitted).toBe(3);
  });
});

describe("RP-21: word and character count", () => {
  it("counts words as the status bar does, over the whole text", () => {
    expect(countText("")).toEqual({ words: 0, chars: 0 });
    expect(countText("---\nk: v\n---\n# Title\n")).toMatchObject({ words: 3 });
    expect(countText("l'été peut-être a_b aujourd’hui 42 - # ** ==")).toMatchObject({ words: 5 });
  });

  it("counts UTF-16 units, a line break as one", () => {
    expect(countText("a\n\u{1F600}").chars).toBe(4);
    expect(countText(Text.of(["ab", "c"]).toString()).chars).toBe(4);
  });

  it("gives the same result on repeated calls", () => {
    expect(countText("one two")).toEqual(countText("one two"));
  });
});

describe("large note", () => {
  it("reads properties and counts a note of about 320 KB", () => {
    const { text } = largeNote();
    const r = read(text);
    expect(r).toMatchObject({ status: "ok", omitted: 0, properties: [{ key: "title" }, { key: "tags", items: ["alpha", "beta/gamma"] }, { key: "aliases", value: "[a, b]" }] });
    const c = countText(text);
    expect(c.chars).toBe(text.length);
    expect(c.words).toBeGreaterThan(10000);
  });
});
