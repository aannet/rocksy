// Prints the extraction times on a note of about 320 KB (Node, not the WebView). No threshold: a log, not a test of speed.
// Run: npx vitest run tests/extract-timing.test.ts --disableConsoleIntercept
import { expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import { rocksyMarkdown } from "../src/editor/mdlang";
import { countText, groupTags, readProperties } from "../src/noteinfo";
import { extractOutline } from "../src/outline";
import type { Fragment } from "../src/types";
import { largeNote } from "./largenote";

function time(label: string, fn: () => unknown, runs = 21): void {
  const ms: number[] = [];
  for (let i = 0; i < runs; i++) {
    const t = performance.now();
    fn();
    ms.push(performance.now() - t);
  }
  const first = ms[0];
  ms.sort((a, b) => a - b);
  console.log(`${label.padEnd(34)} runs=${runs} first=${first.toFixed(2)} median=${ms[runs >> 1].toFixed(2)} max=${ms[runs - 1].toFixed(2)} ms`);
}

it("logs extraction times on a note of about 320 KB", () => {
  const { text, headings } = largeNote();
  const state = EditorState.create({ doc: text, extensions: [rocksyMarkdown] });
  console.log(`note: ${text.length} UTF-16 units, ${state.doc.lines} lines, ${headings.length} headings`);
  const initial = syntaxTree(state);
  console.log(`tree of a new editor state covers ${initial.length} of ${state.doc.length}`);
  time("full parse (parser, not cached)", () => rocksyMarkdown.parser.parse(text), 5);
  const tree = ensureSyntaxTree(state, state.doc.length, 30000)!;
  time("extractOutline, full tree", () => extractOutline(tree, state.doc));
  time("extractOutline, initial tree", () => extractOutline(initial, state.doc));
  time("readProperties", () => readProperties(state.doc));
  time("countText with doc.toString()", () => countText(state.doc.toString()));
  const fragments: Fragment[] = Array.from({ length: 3000 }, (_, i) => ({ path: "p.md", tag: `tag/sub${i % 50}`, source: "inline", startLine: i, endLine: i, tagLine: i, tagCol: 0, excerpt: "" }));
  time("groupTags, 3000 fragments", () => groupTags(fragments));
  expect(extractOutline(tree, state.doc).rows).toHaveLength(headings.length);
});
