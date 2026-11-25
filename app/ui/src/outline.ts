// Heading outline of a note, read from the editor syntax tree (docs/specs/right-panel.md).
// Pure: no DOM, no timer, no application state.
import type { Text } from "@codemirror/state";
import type { SyntaxNode, Tree } from "@lezer/common";
import { parseEmbed } from "./editor/syntax";

export const OUTLINE_MAX_ROWS = 2000;
export const OUTLINE_MAX_TEXT = 200;

export interface OutlineRow {
  /** 1 to 6. */
  level: number;
  /** Visible text of the heading, never empty, at most `OUTLINE_MAX_TEXT` UTF-16 units. */
  text: string;
  /** Start of the heading node in the document. */
  from: number;
  /** 0-based line of `from` (the line model of `revealLines`). */
  line: number;
}

export interface Outline {
  /** Document order, at most `OUTLINE_MAX_ROWS`. */
  rows: OutlineRow[];
  /** Headings found after the last row kept. */
  omitted: number;
  /** False when the tree stops before the end of the document: later headings are not known yet. */
  complete: boolean;
}

/** The only blocks that can hold a heading. Code blocks, the frontmatter and leaf blocks are never entered. */
const CONTAINERS = new Set(["Document", "Blockquote", "BulletList", "OrderedList", "ListItem"]);
const HEADING = /^(?:ATX|Setext)Heading([1-6])$/;
const MARKS = new Set(["HeaderMark", "EmphasisMark", "CodeMark", "HighlightMark", "StrikethroughMark", "LinkMark", "QuoteMark"]);
/** Inline nesting beyond this is shown as written (bounds the recursion). */
const MAX_DEPTH = 64;

/** `tree` must be the parse of `doc` (possibly of a prefix of it). */
export function extractOutline(tree: Tree, doc: Text): Outline {
  const rows: OutlineRow[] = [];
  let omitted = 0;
  tree.iterate({
    enter(ref) {
      const m = HEADING.exec(ref.name);
      if (!m) return CONTAINERS.has(ref.name);
      const text = headingText(ref.node, doc);
      if (!text) return false;
      if (rows.length < OUTLINE_MAX_ROWS) rows.push({ level: Number(m[1]), text, from: ref.from, line: doc.lineAt(ref.from).number - 1 });
      else omitted++;
      return false;
    },
  });
  return { rows, omitted, complete: tree.length >= doc.length };
}

function headingText(node: SyntaxNode, doc: Text): string {
  const out: string[] = [];
  // The underline of a setext heading is its last line: left out whole, with the quote prefix it may carry.
  const end = node.name.startsWith("Setext") ? doc.lineAt(node.to).from : node.to;
  render(node, node.from, end, doc, out, 0);
  const text = out
    .join("")
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .join(" ");
  return cut(text, OUTLINE_MAX_TEXT);
}

/** Cuts to `max` UTF-16 units without leaving half of a surrogate pair. */
function cut(s: string, max: number): string {
  if (s.length <= max) return s;
  const c = s.charCodeAt(max - 1);
  return s.slice(0, c >= 0xd800 && c <= 0xdbff ? max - 1 : max).trimEnd();
}

/** Appends the visible text of the part [from, to] of `node`: the text between its children, then each child. */
function render(node: SyntaxNode, from: number, to: number, doc: Text, out: string[], depth: number): void {
  let pos = from;
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (child.from < from) continue;
    if (child.to > to) break;
    if (child.from > pos) out.push(doc.sliceString(pos, child.from));
    renderNode(child, doc, out, depth + 1);
    pos = child.to;
  }
  if (to > pos) out.push(doc.sliceString(pos, to));
}

function renderNode(node: SyntaxNode, doc: Text, out: string[], depth: number): void {
  const name = node.name;
  if (MARKS.has(name)) return;
  if (depth > MAX_DEPTH) {
    out.push(doc.sliceString(node.from, node.to));
    return;
  }
  switch (name) {
    case "Escape":
      out.push(doc.sliceString(node.from + 1, node.to));
      return;
    case "HardBreak":
      out.push("\n");
      return;
    case "Wikilink": {
      // `[[target|alias]]`: the alias, else the target as written (with its `#heading`).
      const inner = doc.sliceString(node.from + 2, node.to - 2);
      const bar = inner.indexOf("|");
      out.push(bar < 0 ? inner : inner.slice(bar + 1).trim() || inner.slice(0, bar));
      return;
    }
    case "Embed": {
      const e = parseEmbed(doc.sliceString(node.from + 3, node.to - 2));
      out.push(e.alias ?? e.target);
      return;
    }
    case "Link":
    case "Image": {
      const marks = node.getChildren("LinkMark");
      // A bare `[text]` is not a link: it has no destination and no reference label, and stays as written.
      const isLink = marks.length >= 2 && (marks.length >= 4 || !!node.getChild("URL") || !!node.getChild("LinkLabel"));
      if (!isLink) {
        // Keep the brackets, still reduce what is inside them.
        let pos = node.from;
        for (let child = node.firstChild; child; child = child.nextSibling) {
          if (child.from > pos) out.push(doc.sliceString(pos, child.from));
          if (child.name === "LinkMark") out.push(doc.sliceString(child.from, child.to));
          else renderNode(child, doc, out, depth + 1);
          pos = child.to;
        }
        if (node.to > pos) out.push(doc.sliceString(pos, node.to));
        return;
      }
      if (name === "Image") {
        // The alternative text, without the Obsidian size suffix (`alt|300`).
        const alt: string[] = [];
        render(node, marks[0].to, marks[1].from, doc, alt, depth);
        out.push(alt.join("").replace(/\|\d+(?:x\d+)?$/, ""));
      } else render(node, marks[0].to, marks[1].from, doc, out, depth);
      return;
    }
    default:
      // Emphasis, code, highlight, autolinks, tags...: the content without the marks.
      render(node, node.from, node.to, doc, out, depth);
  }
}
