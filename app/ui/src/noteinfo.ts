// Data derived from the text of a note for the right panel (docs/specs/right-panel.md):
// properties, tag rows, word and character counts. Pure: no DOM, no timer, no application state.
import type { Text } from "@codemirror/state";
import type { Fragment, TagCount } from "./types";

// ---------------------------------------------------------------- properties

export const PROPERTIES_MAX_KEYS = 200;
export const PROPERTY_MAX_VALUE = 500;

/**
 * One key of the frontmatter, as displayed. `truncated`: the value was cut to `PROPERTY_MAX_VALUE`
 * characters, counted over the whole value (value, items or lines, one more per line break between them).
 */
export type Property = { key: string; truncated: boolean } & (
  | { kind: "value"; value: string }
  | { kind: "list"; items: string[] }
  /** `value`: what follows the colon (may be empty); `lines`: the lines of the file, as written. */
  | { kind: "raw"; value: string; lines: string[] }
);

export type Properties =
  | { status: "none" }
  | { status: "unclosed" }
  /** `omitted`: keys after the first `PROPERTIES_MAX_KEYS`. `endLine`: 0-based line of the closing fence. */
  | { status: "ok"; properties: Property[]; omitted: number; endLine: number };

// The fences of `editor/mdlang.ts`.
const OPEN = /^---[ \t]*$/;
const CLOSE = /^(---|\.\.\.)[ \t]*$/;

const KEY_COLON = /:(?=[ \t]|$)/;
const ITEM = /^[ \t]*-(?:[ \t]+(.*))?$/;
/** A value that introduces a block scalar: `|` or `>`, indicators, possibly a comment. */
const BLOCK = /^[|>][0-9+-]*(?:[ \t]+#.*)?$/;
/** The same at the end of a continuation line (`sub: |`, `- >-`). */
const NESTED_BLOCK = /(?::|^[ \t]*-)[ \t]+[|>][0-9+-]*[ \t]*$/;

/** Reads the frontmatter with a line-based reader, not a YAML parser. */
export function readProperties(doc: Text): Properties {
  const lines = doc.iterLines();
  const first = lines.next();
  if (first.done || !OPEN.test(first.value)) return { status: "none" };
  const body: string[] = [];
  for (let line = lines.next(); !line.done; line = lines.next()) {
    if (CLOSE.test(line.value)) return { status: "ok", ...readKeys(body), endLine: body.length + 1 };
    body.push(line.value);
  }
  return { status: "unclosed" };
}

function isKey(line: string): number {
  if (!line || line[0] === " " || line[0] === "\t" || line[0] === "-" || line[0] === "#") return -1;
  const m = KEY_COLON.exec(line);
  return m ? m.index : -1;
}

function unquote(s: string): string {
  const q = s[0];
  return s.length >= 2 && (q === '"' || q === "'") && s[s.length - 1] === q ? s.slice(1, -1) : s;
}

function indentOf(line: string): number {
  let n = 0;
  while (line[n] === " " || line[n] === "\t") n++;
  return n;
}

function readKeys(body: string[]): { properties: Property[]; omitted: number } {
  const properties: Property[] = [];
  let omitted = 0;
  let i = 0;
  // Lines before the first key belong to no key.
  while (i < body.length && isKey(body[i]) < 0) i++;
  while (i < body.length) {
    const line = body[i++];
    const colon = isKey(line);
    const value = line.slice(colon + 1).trim();
    const rest: string[] = [];
    /** Indentation of the line that introduced the running block scalar: deeper and blank lines are its content. */
    let block: number | null = BLOCK.test(value) ? 0 : null;
    let blanks = 0;
    for (; i < body.length && isKey(body[i]) < 0; i++) {
      const l = body[i];
      const blank = l.trim() === "";
      if (block !== null) {
        if (blank) {
          // Kept only if the scalar goes on after it.
          blanks++;
          rest.push(l);
          continue;
        }
        if (indentOf(l) > block) {
          blanks = 0;
          rest.push(l);
          continue;
        }
        rest.length -= blanks;
        blanks = 0;
        block = null;
      }
      if (blank || l.trimStart().startsWith("#")) continue;
      rest.push(l);
      if (NESTED_BLOCK.test(l)) block = indentOf(l);
    }
    rest.length -= blanks;
    if (properties.length < PROPERTIES_MAX_KEYS) properties.push(property(unquote(line.slice(0, colon).trim()), value, rest));
    else omitted++;
  }
  return { properties, omitted };
}

function property(key: string, value: string, rest: string[]): Property {
  if (!rest.length) {
    const { parts, truncated } = cutParts([unquote(value)]);
    return { key, kind: "value", value: parts[0] ?? "", truncated };
  }
  if (!value && rest.every((l) => ITEM.test(l))) {
    const { parts, truncated } = cutParts(rest.map((l) => unquote((ITEM.exec(l)![1] ?? "").trim())));
    return { key, kind: "list", items: parts, truncated };
  }
  const { parts, truncated } = cutParts(value ? [unquote(value), ...rest] : rest);
  return { key, kind: "raw", value: value ? parts[0] : "", lines: value ? parts.slice(1) : parts, truncated };
}

/** Keeps the first `PROPERTY_MAX_VALUE` characters of the parts, a line break counting between two of them. */
function cutParts(all: string[]): { parts: string[]; truncated: boolean } {
  const parts: string[] = [];
  let left = PROPERTY_MAX_VALUE;
  for (let i = 0; i < all.length; i++) {
    if (i) left--;
    const p = all[i];
    if (left < 0 || p.length > left) {
      if (left > 0) {
        const c = p.charCodeAt(left - 1);
        const head = p.slice(0, c >= 0xd800 && c <= 0xdbff ? left - 1 : left);
        if (head) parts.push(head);
      }
      return { parts, truncated: true };
    }
    parts.push(p);
    left -= p.length;
  }
  return { parts, truncated: false };
}

// ---------------------------------------------------------------- tags

export const TAGS_MAX_ROWS = 400;

export interface TagRows {
  /** One row per distinct tag (case ignored, first spelling returned), sorted by name. */
  rows: TagCount[];
  /** Distinct tags after the first `TAGS_MAX_ROWS` in that order. */
  omitted: number;
}

/** Created at the first use: this module is also loaded at startup, for the word count. */
let collator: Intl.Collator | null = null;

/** Groups the answer of `file_tags`: one fragment is one occurrence. No parent level is added or summed. */
export function groupTags(fragments: readonly Fragment[]): TagRows {
  const byKey = new Map<string, TagCount>();
  for (const f of fragments) {
    const key = f.tag.toLowerCase();
    const row = byKey.get(key);
    if (row) row.count++;
    else byKey.set(key, { tag: f.tag, count: 1 });
  }
  const byName = (collator ??= new Intl.Collator(undefined, { sensitivity: "base" }));
  const rows = [...byKey.values()].sort((a, b) => byName.compare(a.tag, b.tag));
  const omitted = Math.max(0, rows.length - TAGS_MAX_ROWS);
  if (omitted) rows.length = TAGS_MAX_ROWS;
  return { rows, omitted };
}

// ---------------------------------------------------------------- counts

export interface TextCounts {
  words: number;
  /** UTF-16 units of the editor text (a line break counts as one). */
  chars: number;
}

/** The definition of the status bar (`App.updateStatus`), over the whole editor text. */
export function countText(text: string): TextCounts {
  let words = 0;
  const re = /[\p{L}\p{N}][\p{L}\p{N}'’_-]*/gu;
  while (re.exec(text)) words++;
  return { words, chars: text.length };
}
