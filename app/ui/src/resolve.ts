// Link and image resolution (pure logic, unit-tested).
import type { TreeEntry } from "./types";
import { basename, dirname, isAbsolute, isNetworkPath, joinAbs, safeRelPath, stripExt, toRel } from "./paths";

export interface WikiLink {
  target: string;
  heading: string | null;
  alias: string | null;
}

/** Parses the inside of `[[...]]`: `note`, `note|alias`, `note#heading`, `note#heading|alias`; in a table the pipe is written `\|`. */
export function parseWikilink(inner: string): WikiLink {
  let alias: string | null = null;
  let rest = inner;
  const bar = inner.indexOf("|");
  if (bar >= 0) {
    alias = inner.slice(bar + 1).trim() || null;
    rest = inner.slice(0, bar);
    // A pipe escaped in a table: the backslash belongs to neither side (as in the core).
    if (rest.endsWith("\\")) rest = rest.slice(0, -1);
  }
  let heading: string | null = null;
  const hash = rest.indexOf("#");
  if (hash >= 0) {
    heading = rest.slice(hash + 1).trim() || null;
    rest = rest.slice(0, hash);
  }
  return { target: rest.trim(), heading, alias };
}

export function wikilinkDisplay(l: WikiLink): string {
  if (l.alias) return l.alias;
  if (l.heading) return l.target ? `${l.target} > ${l.heading}` : l.heading;
  return l.target;
}

/**
 * Decodes `%20`-style escapes of a Markdown destination like the core (`percent_decode`): invalid sequences are kept
 * as written, and a result that is not UTF-8 keeps the whole string as written (`decodeURIComponent` would throw on
 * the first invalid sequence instead).
 */
export function percentDecode(s: string): string {
  if (!s.includes("%")) return s;
  const src = new TextEncoder().encode(s);
  const out = new Uint8Array(src.length);
  let n = 0;
  const hex = (c: number): number => (c >= 48 && c <= 57 ? c - 48 : c >= 65 && c <= 70 ? c - 55 : c >= 97 && c <= 102 ? c - 87 : -1);
  for (let i = 0; i < src.length; i++) {
    if (src[i] === 37 && i + 2 < src.length) {
      const h = hex(src[i + 1]);
      const l = hex(src[i + 2]);
      if (h >= 0 && l >= 0) {
        out[n++] = h * 16 + l;
        i += 2;
        continue;
      }
    }
    out[n++] = src[i];
  }
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(out.subarray(0, n));
  } catch {
    return s;
  }
}

/** Length in UTF-8 bytes: the core compares path lengths in bytes. */
function utf8Length(s: string): number {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0x80) n += 1;
    else if (c < 0x800) n += 2;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length) {
      n += 4;
      i++;
    } else n += 3;
  }
  return n;
}

/** Code point order (the core compares UTF-8 bytes); plain `<` compares UTF-16 units, which differs above U+FFFF. */
function compareCodePoints(a: string, b: string): number {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) {
    const x = a.charCodeAt(i);
    const y = b.charCodeAt(i);
    if (x === y) continue;
    const xs = x >= 0xd800 && x <= 0xdfff;
    const ys = y >= 0xd800 && y <= 0xdfff;
    if (xs !== ys) return xs ? 1 : -1;
    return x - y;
  }
  return a.length - b.length;
}

/** Resolves `.` and `..` in a `/`-separated path; null if it climbs above the root. */
function cleanPath(p: string): string | null {
  const parts: string[] = [];
  for (const part of p.split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else parts.push(part);
  }
  return parts.join("/");
}

interface Candidate {
  path: string;
  lower: string;
}

/**
 * Lookup structure over the files of a vault: the interface twin of the core's `LinkResolver`
 * (`app/crates/rocksy-core/src/tags/graph.rs`). Both play `app/testdata/link_resolution_cases.json`.
 */
export class FileIndex {
  /** lower-cased relative path -> original relative path (the best one when paths differ only by case) */
  private byPath = new Map<string, string>();
  /** lower-cased file name (with extension) -> candidates, best first: shortest lower-cased path in UTF-8 bytes, then code point order */
  private byName = new Map<string, Candidate[]>();
  readonly files: string[] = [];

  constructor(entries: readonly TreeEntry[]) {
    for (const e of entries) if (!e.isDir) this.files.push(e.path);
    const all: (Candidate & { len: number })[] = [];
    for (const path of this.files) {
      if (!path) continue;
      const lower = path.toLowerCase();
      all.push({ path, lower, len: utf8Length(lower) });
    }
    all.sort((a, b) => a.len - b.len || compareCodePoints(a.lower, b.lower));
    for (const c of all) {
      if (!this.byPath.has(c.lower)) this.byPath.set(c.lower, c.path);
      const name = c.lower.slice(c.lower.lastIndexOf("/") + 1);
      const list = this.byName.get(name);
      if (list) list.push(c);
      else this.byName.set(name, [c]);
    }
  }

  /** An index over any list of vault-relative, `/`-separated paths (to resolve links as they will be after a move). */
  static fromPaths(paths: readonly string[]): FileIndex {
    return new FileIndex(paths.map((path) => ({ path, isDir: false })));
  }

  has(rel: string): string | null {
    return this.byPath.get(rel.toLowerCase()) ?? null;
  }

  /** Files of that name, best first. */
  named(name: string): string[] {
    return (this.byName.get(name.toLowerCase()) ?? []).map((c) => c.path);
  }

  /**
   * The file a link target written in the note `sourceRel` points to (the rule of `docs/specs/vault-index.md`, "Link
   * resolution"). `target` is a wikilink target as written, or a Markdown destination already percent-decoded.
   */
  resolve(sourceRel: string, target: string): string | null {
    const t = target.trim().replace(/\\/g, "/").toLowerCase();
    if (!t) return null;
    const relativeOnly = t === "." || t === ".." || t.startsWith("./") || t.startsWith("../");
    const rootOnly = t.startsWith("/");
    const slash = sourceRel.lastIndexOf("/");
    const folder = slash >= 0 ? sourceRel.slice(0, slash).toLowerCase() : "";
    const nonEmpty = (p: string | null): string | null => (p ? p : null);
    const fromRoot = relativeOnly ? null : nonEmpty(cleanPath(t));
    // At the root, the path from the note's folder is the path from the root.
    const relative = rootOnly || (folder === "" && !relativeOnly) ? null : nonEmpty(cleanPath(`${folder}/${t}`));
    for (const ext of [".md", ""]) {
      for (const p of [fromRoot, relative]) {
        if (p == null) continue;
        const hit = this.byPath.get(p + ext);
        if (hit !== undefined) return hit;
      }
    }
    if (relativeOnly || rootOnly || fromRoot == null) return null;
    for (const ext of [".md", ""]) {
      const hit = this.bySuffix(fromRoot + ext);
      if (hit != null) return hit;
    }
    return null;
  }

  /** Best file whose lower-cased path is `wanted` or ends with `/wanted`. */
  private bySuffix(wanted: string): string | null {
    const list = this.byName.get(wanted.slice(wanted.lastIndexOf("/") + 1));
    if (!list) return null;
    if (!wanted.includes("/")) return list[0].path;
    const tail = "/" + wanted;
    const hit = list.find((c) => c.lower === wanted || c.lower.endsWith(tail));
    return hit ? hit.path : null;
  }
}

/**
 * Resolves a wikilink / Markdown link target to a vault-relative path, exactly as the core does (`FileIndex.resolve`).
 * `fromRel` is the vault-relative path of the file containing the link ("" when unknown). A Markdown destination must
 * be percent-decoded by the caller (`percentDecode`); a wikilink target is used as written. Interface-only: an empty
 * target (`[[#heading]]`) designates the note itself.
 */
export function resolveLink(target: string, fromRel: string, index: FileIndex): string | null {
  if (!target.trim()) return fromRel || null;
  return index.resolve(fromRel, target);
}

export interface ImageContext {
  /** Absolute path of the note containing the image. */
  fileAbs: string;
  /** Root of the open vault, or null (file opened outside a vault). */
  vaultRoot: string | null;
  index: FileIndex | null;
}

/**
 * Turns a `file:` URL into a local path; other strings are returned unchanged. Returns null when the URL names a
 * host or a network path (`file://server/x`, `file:////server/x`, `file:\\server\x`): those are not loadable.
 */
export function stripFileScheme(s: string): string | null {
  const m = /^file:([\\/]*)([\s\S]*)$/i.exec(s);
  if (!m) return s;
  const slashes = m[1].length;
  const rest = m[2];
  if (slashes === 0) return rest;
  if (/^[a-zA-Z]:([\\/]|$)/.test(rest)) return slashes <= 3 ? rest : null;
  // `file:/x` and `file:///x` are local absolute paths; two slashes introduce a host, four or more a UNC path.
  return slashes === 1 || slashes === 3 ? "/" + rest : null;
}

export type ImageTarget = { kind: "local"; abs: string } | { kind: "remote"; url: string } | { kind: "missing" };

/**
 * Resolves an image source (`![[x.png]]` or `![alt](rel.png)`).
 * Order: path relative to the file, then (in a vault) path from the vault root, then lookup by name in the tree.
 * Outside a vault there is no tree: the path relative to the file is returned as is.
 */
export function resolveImage(src: string, ctx: ImageContext): ImageTarget {
  let s = src.trim();
  if (!s) return { kind: "missing" };
  if (/^(https?:|data:)/i.test(s)) return { kind: "remote", url: s };
  if (s.startsWith("<") && s.endsWith(">")) s = s.slice(1, -1);
  try {
    s = decodeURIComponent(s);
  } catch {
    /* keep raw */
  }
  const local = stripFileScheme(s);
  // Network paths (UNC, `\\?\`, `file://host/…`) are never loaded: displaying the note must not open an SMB connection.
  if (local == null || isNetworkPath(local)) return { kind: "missing" };
  s = local;
  if (isAbsolute(s)) return { kind: "local", abs: s };
  const fileDir = dirname(ctx.fileAbs);
  const fileRel = ctx.vaultRoot ? toRel(ctx.vaultRoot, ctx.fileAbs) : null;
  if (!ctx.vaultRoot || !ctx.index || fileRel == null) return { kind: "local", abs: joinAbs(fileDir, s) };
  const rel = resolveLink(s, fileRel, ctx.index);
  if (rel) return { kind: "local", abs: joinAbs(ctx.vaultRoot, rel) };
  return { kind: "missing" };
}

/** Text shown in the wikilink completion list for a file (name without `.md`). */
export function linkTextFor(rel: string, index: FileIndex): string {
  const name = basename(rel);
  const isMd = /\.md$/i.test(name);
  const short = isMd ? stripExt(name) : name;
  return index.named(name).length > 1 ? (isMd ? stripExt(rel) : rel) : short;
}

/**
 * True when a link or image source written in a note designates a network or device path (`\\server\share`,
 * `//server/share`, `\\?\…`, `file://server/…`): such a source is never loaded nor opened. Same normalisation as `resolveImage`.
 */
export function isNetworkSource(src: string): boolean {
  let s = src.trim();
  if (s.startsWith("<") && s.endsWith(">")) s = s.slice(1, -1);
  try {
    s = decodeURIComponent(s);
  } catch {
    /* keep raw */
  }
  const local = stripFileScheme(s);
  return local == null || isNetworkPath(local);
}

/** True when two trees list the same paths (same order, same kinds): nothing that depends on the set of files has to be rebuilt. */
export function sameTreePaths(a: readonly TreeEntry[], b: readonly TreeEntry[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i].path !== b[i].path || a[i].isDir !== b[i].isDir) return false;
  return true;
}

/**
 * Absolute path of a file referenced by a canvas (`file` field, untrusted), or null when it must not be touched.
 * In a vault the reference is looked up in the vault index (it has to be a file of the tree) and the result has to
 * lie under the vault root; without index (tree not loaded yet) nothing resolves. Outside a vault the file has to
 * stay under the folder of the canvas.
 */
export function resolveCanvasFile(ref: string, ctx: ImageContext): string | null {
  const rel = safeRelPath(ref);
  if (!rel) return null;
  const inVault = !!ctx.vaultRoot && toRel(ctx.vaultRoot, ctx.fileAbs) != null;
  const base = inVault ? ctx.vaultRoot! : dirname(ctx.fileAbs);
  const hit = inVault ? (ctx.index?.has(rel) ?? null) : rel;
  if (!hit) return null;
  const abs = joinAbs(base, hit);
  return toRel(base, abs) != null ? abs : null;
}
