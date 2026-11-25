// What the right panel shows and when it computes it (docs/specs/right-panel.md). No DOM: the panel
// (rightpanel.ts) renders the sections this controller publishes; the tests drive it with fakes.
import { type ChangeDesc, type EditorState, MapMode, type Text } from "@codemirror/state";
import { ensureSyntaxTree, syntaxTree } from "@codemirror/language";
import type { Tree } from "@lezer/common";
import { extractOutline, type OutlineRow } from "./outline";
import { countText, groupTags, type Properties, readProperties, type TextCounts } from "./noteinfo";
import { isMarkdownPath, toRel } from "./paths";
import { type Read, readStorage, writeStorage } from "./rightpanelprefs";
import type { TextKey } from "./i18n";
import type { Fragment, LinkRef, OutLink, TagCount } from "./types";

export const SECTIONS = ["outline", "properties", "tags", "linksIn", "linksOut", "info"] as const;
export type SectionId = (typeof SECTIONS)[number];
/** Computed from the editor text, on the typing schedule. */
type Derived = "outline" | "properties" | "tags" | "info";
const DERIVED: readonly Derived[] = ["outline", "properties", "tags", "info"];

export const QUIET_MS = 300;
export const SLICE_MS = 20;

export interface PanelDoc {
  path: string;
  name: string;
  kind: "md" | "canvas" | "image";
  loaded: boolean;
  error: string | null;
  outside: boolean;
  mtimeMs: number;
}

export type Availability = "content" | "waiting" | "absent" | { message: TextKey };

/** The two tables of the "Sections" part of the spec, for a document. */
export function availability(doc: PanelDoc, root: string | null): Record<SectionId, Availability> {
  const all = (a: Availability): Record<SectionId, Availability> => ({ outline: a, properties: a, tags: a, linksIn: a, linksOut: a, info: a });
  if (!doc.loaded && !doc.error) return all("waiting");
  const links: Availability = !root ? { message: "links.noVault" } : doc.outside ? { message: "links.outside" } : "content";
  if (!doc.loaded) {
    const failed: Availability = { message: "right-panel.failed" };
    return { outline: failed, properties: failed, tags: failed, linksIn: links, linksOut: failed, info: "content" };
  }
  if (doc.kind !== "md") return { outline: { message: "right-panel.noOutline" }, properties: "absent", tags: "absent", linksIn: links, linksOut: "absent", info: "content" };
  return { outline: "content", properties: "content", tags: "content", linksIn: links, linksOut: isMarkdownPath(doc.path) ? links : "absent", info: "content" };
}

export type Body =
  /** Nothing to show yet: the previous document leaves nothing behind. */
  | { t: "blank" }
  | { t: "waiting" }
  | { t: "message"; key: TextKey; args?: Record<string, string> }
  | { t: "outline"; rows: OutlineRow[]; omitted: number; complete: boolean }
  | { t: "properties"; data: Properties }
  | { t: "tags"; rows: TagCount[]; omitted: number }
  | { t: "linksIn"; root: string; items: LinkRef[]; preparing: boolean }
  | { t: "linksOut"; root: string; items: OutLink[]; preparing: boolean }
  | { t: "info"; path: string; rel: string | null; counts: TextCounts | null; mtimeMs: number | null };

export interface Section {
  present: boolean;
  folded: boolean;
  body: Body;
}

export interface PanelHost {
  vaultRoot(): string | null;
  /** The active document of the focused pane. The same object as long as it is the same tab. */
  doc(): PanelDoc | null;
  /** Editor state of the active document, when it is a loaded text. */
  state(): EditorState | null;
  /** `IndexReady.linksGeneration`, null before the index is ready. */
  linksGeneration(): number | null;
  backlinks(path: string): Promise<LinkRef[]>;
  outgoingLinks(path: string): Promise<OutLink[]>;
  fileTags(path: string, text: string): Promise<Fragment[]>;
  /** Counters and durations for the test drivers. */
  metrics: Record<string, number>;
}

export interface PanelView {
  /** Null: no document, the panel shows its single message. */
  header(doc: PanelDoc | null): void;
  section(id: SectionId, section: Section): void;
}

export interface PanelEnv {
  setTimeout(fn: () => void, ms: number): number;
  clearTimeout(id: number): void;
  /** Runs `fn` once the next frame is painted; returns a cancel function. */
  afterPaint(fn: () => void): () => void;
  tree(state: EditorState): Tree;
  ensureTree(state: EditorState, upto: number, ms: number): Tree | null;
  read: Read;
  write(key: string, value: string): void;
}

export const parserEnv = {
  tree: (state: EditorState) => syntaxTree(state),
  ensureTree: (state: EditorState, upto: number, ms: number) => ensureSyntaxTree(state, upto, ms),
  read: readStorage,
  write: writeStorage,
};

/** `linksIn` and `linksOut` keep the keys and values of 0.2.1 ("0": folded); the others store "1" when folded. */
const FOLD: Record<SectionId, { key: string; folded: string; open: string }> = {
  outline: { key: "rocksy.outlineFold", folded: "1", open: "0" },
  properties: { key: "rocksy.propertiesFold", folded: "1", open: "0" },
  tags: { key: "rocksy.tagsFold", folded: "1", open: "0" },
  linksIn: { key: "rocksy.linksIn", folded: "0", open: "1" },
  linksOut: { key: "rocksy.linksOut", folded: "0", open: "1" },
  info: { key: "rocksy.fileInfoFold", folded: "1", open: "0" },
};

export class PanelController {
  readonly sections: Record<SectionId, Section>;
  private open = false;
  private current: PanelDoc | null = null;
  /** Identity of what is shown, besides the document object; null forces a rebuild. */
  private currentKey: string | null = null;
  private avail: Record<SectionId, Availability> | null = null;
  private timer = 0;
  private cancelPaint: (() => void) | null = null;
  /** Text each derived section was computed (or requested) for. */
  private done: Partial<Record<Derived, Text>> = {};
  private counts: TextCounts | null = null;
  private shownMtime = 0;
  // outline
  private outlineGen = 0;
  private slice = 0;
  /** Edits since the rows were computed, to map a click. */
  private edits: ChangeDesc[] = [];
  private tagSeq = 0;
  // links
  private linksSeq = 0;
  private linksKey: string | null = null;

  constructor(
    private host: PanelHost,
    private view: PanelView,
    private env: PanelEnv,
  ) {
    const section = (id: SectionId): Section => ({ present: false, folded: env.read(FOLD[id].key) === FOLD[id].folded, body: { t: "blank" } });
    this.sections = Object.fromEntries(SECTIONS.map((id) => [id, section(id)])) as Record<SectionId, Section>;
  }

  get isOpen(): boolean {
    return this.open;
  }

  setOpen(open: boolean): void {
    if (this.open === open) return;
    this.open = open;
    if (open) return this.update();
    this.cancelWork();
    this.current = null;
    this.currentKey = null;
    this.avail = null;
  }

  /** The single notification: active document, its loading and modification date, vault, index. Idempotent. */
  update(): void {
    if (!this.open) return;
    const doc = this.host.doc();
    const root = this.host.vaultRoot();
    // `error` also holds the message of a failed save: only a failed load changes what is shown.
    const key = doc ? [root, doc.path, doc.name, doc.kind, doc.loaded, !doc.loaded && !!doc.error, doc.outside].join("\n") : "";
    if (doc !== this.current || key !== this.currentKey) this.rebuild(doc, root, key);
    else if (doc) {
      const state = this.host.state();
      // A text replaced without an editor update (not expected) is still caught here.
      if (state && !this.timer && !this.cancelPaint && this.wanted().some((id) => this.done[id] && this.done[id] !== state.doc)) this.arm();
      if (doc.mtimeMs !== this.shownMtime && this.avail?.info === "content") this.renderInfo();
    }
    this.refreshLinks();
  }

  private rebuild(doc: PanelDoc | null, root: string | null, key: string): void {
    this.cancelWork();
    this.current = doc;
    this.currentKey = key;
    this.shownMtime = doc?.mtimeMs ?? 0;
    this.linksKey = null;
    this.avail = doc ? availability(doc, root) : null;
    this.view.header(doc);
    for (const id of SECTIONS) {
      const a = this.avail?.[id] ?? "absent";
      const s = this.sections[id];
      s.present = a !== "absent";
      s.body = typeof a === "object" ? { t: "message", key: a.message } : a === "waiting" ? { t: "waiting" } : { t: "blank" };
      if (id !== "info" || a !== "content") this.view.section(id, s);
    }
    if (!doc || this.avail?.info !== "content") return;
    // Without a text there is nothing to compute: the path and the date are known.
    if (this.hasText()) {
      this.view.section("info", this.sections.info);
      this.cancelPaint = this.env.afterPaint(() => {
        this.cancelPaint = null;
        this.compute();
      });
    } else this.renderInfo();
  }

  /** A loaded text: the derived sections are computed from its editor state. */
  private hasText(): boolean {
    return !!this.current && this.current.loaded && this.current.kind === "md";
  }

  /** The derived sections to compute: shown, unfolded, with content. */
  private wanted(): Derived[] {
    if (!this.open || !this.hasText()) return [];
    return DERIVED.filter((id) => this.avail?.[id] === "content" && !this.sections[id].folded);
  }

  private cancelWork(): void {
    this.env.clearTimeout(this.timer);
    this.timer = 0;
    this.cancelPaint?.();
    this.cancelPaint = null;
    this.stopOutline();
    this.tagSeq++;
    this.linksSeq++;
    this.done = {};
    this.counts = null;
  }

  private arm(): void {
    this.env.clearTimeout(this.timer);
    this.timer = this.env.setTimeout(() => {
      this.timer = 0;
      this.compute();
    }, QUIET_MS);
  }

  /**
   * The text of the active document changed. Called inside the editor update of a keystroke: it only notes the
   * edit, drops the running work and (re)arms the timer.
   */
  contentChanged(changes: ChangeDesc): void {
    if (!this.wanted().length) return;
    if (this.done.outline) this.edits.push(changes);
    this.stopOutline();
    this.tagSeq++;
    // The request of the previous text is dropped: it has to be made again.
    delete this.done.tags;
    this.arm();
  }

  private compute(): void {
    const state = this.host.state();
    // A document change not notified yet: its own computation follows the notification.
    if (!state || this.host.doc() !== this.current) return;
    for (const id of this.wanted()) {
      if (this.done[id] === state.doc) continue;
      if (id === "outline") this.computeOutline(state);
      else if (id === "properties") {
        this.done.properties = state.doc;
        this.set("properties", { t: "properties", data: readProperties(state.doc) });
      } else if (id === "tags") this.requestTags(state.doc);
      else {
        this.done.info = state.doc;
        this.counts = countText(state.doc.toString());
        this.renderInfo();
      }
    }
  }

  private set(id: SectionId, body: Body): void {
    this.sections[id].body = body;
    this.view.section(id, this.sections[id]);
  }

  private renderInfo(): void {
    const doc = this.current;
    if (!doc) return;
    this.shownMtime = doc.mtimeMs;
    const root = this.host.vaultRoot();
    // The date of the content last read or saved; an image is not read, a failed document has none.
    const mtimeMs = doc.loaded && doc.kind !== "image" && doc.mtimeMs > 0 ? doc.mtimeMs : null;
    this.set("info", { t: "info", path: doc.path, rel: root && !doc.outside ? toRel(root, doc.path) : null, counts: this.hasText() ? this.counts : null, mtimeMs });
  }

  // ------------------------------------------------------------ outline

  private stopOutline(): void {
    this.outlineGen++;
    this.env.clearTimeout(this.slice);
    this.slice = 0;
  }

  private computeOutline(state: EditorState): void {
    this.stopOutline();
    this.done.outline = state.doc;
    this.edits = [];
    const tree = this.env.tree(state);
    if (tree.length >= state.doc.length) this.showOutline(state, tree, true);
    else this.parseSlice(this.outlineGen, state.doc, false);
  }

  /** Asks the editor parser for the rest of a large note, `SLICE_MS` at a time, yielding in between. */
  private parseSlice(gen: number, text: Text, partialShown: boolean): void {
    this.slice = 0;
    const state = this.host.state();
    if (gen !== this.outlineGen || !state || state.doc !== text) return;
    this.host.metrics.outlineSlices = (this.host.metrics.outlineSlices ?? 0) + 1;
    const tree = this.env.ensureTree(state, text.length, SLICE_MS);
    if (tree) return this.showOutline(state, tree, true);
    if (!partialShown) this.showOutline(state, this.env.tree(state), false);
    this.slice = this.env.setTimeout(() => this.parseSlice(gen, text, true), 0);
  }

  private showOutline(state: EditorState, tree: Tree, complete: boolean): void {
    const t0 = performance.now();
    const out = extractOutline(tree, state.doc);
    this.host.metrics.outlineMs = Math.round((performance.now() - t0) * 100) / 100;
    this.host.metrics.outlineRows = out.rows.length;
    this.host.metrics.outlineComplete = complete ? 1 : 0;
    this.set("outline", { t: "outline", rows: out.rows, omitted: out.omitted, complete });
  }

  /**
   * The line to reveal for a click on an outline row, or null when that heading cannot be found for sure (the
   * outline is then computed again). Never the line of another heading.
   */
  outlineTarget(index: number): number | null {
    const body = this.sections.outline.body;
    const state = this.host.state();
    if (body.t !== "outline" || !state || this.host.doc() !== this.current) return null;
    const row = body.rows[index];
    if (!row) return null;
    if (this.done.outline === state.doc) return row.line;
    const line = this.mapRow(row, state);
    this.computeOutline(state);
    return line;
  }

  /** Follows a row through the edits made since it was computed. */
  private mapRow(row: OutlineRow, state: EditorState): number | null {
    let length = this.done.outline?.length;
    let pos: number | null = row.from;
    for (const c of this.edits) {
      if (c.length !== length || pos === null) return null;
      // Null when the first character of the heading was deleted.
      pos = c.mapPos(pos, 1, MapMode.TrackAfter);
      length = c.newLength;
    }
    if (pos === null || length !== state.doc.length) return null;
    const line = state.doc.lineAt(pos);
    const tree = this.env.ensureTree(state, line.to, SLICE_MS) ?? this.env.tree(state);
    // Still a heading of the same level starting on that line?
    const heading = new RegExp(`^(ATX|Setext)Heading${row.level}$`);
    let found = false;
    tree.iterate({
      from: line.from,
      to: line.to,
      enter: (n) => {
        if (heading.test(n.name) && state.doc.lineAt(n.from).number === line.number) found = true;
      },
    });
    return found ? line.number - 1 : null;
  }

  // ------------------------------------------------------------ tags

  private requestTags(text: Text): void {
    const doc = this.current!;
    this.done.tags = text;
    const seq = ++this.tagSeq;
    this.host.fileTags(doc.path, text.toString()).then(
      (fragments) => {
        if (seq === this.tagSeq) this.set("tags", { t: "tags", ...groupTags(fragments) });
      },
      (e: unknown) => {
        if (seq !== this.tagSeq) return;
        delete this.done.tags;
        this.set("tags", { t: "message", key: "right-panel.tagsError", args: { message: messageOf(e) } });
      },
    );
  }

  // ------------------------------------------------------------ links

  /**
   * Links come from the saved, indexed content. They are asked again only when the vault, the document or
   * `linksGeneration` changes; a late answer is dropped.
   */
  private refreshLinks(): void {
    const doc = this.current;
    const root = this.host.vaultRoot();
    const wantIn = this.avail?.linksIn === "content";
    const wantOut = this.avail?.linksOut === "content";
    if (!doc || !root || (!wantIn && !wantOut)) return;
    const generation = this.host.linksGeneration();
    const key = `${root}\n${doc.path}\n${generation ?? "-"}\n${wantIn}${wantOut}`;
    if (key === this.linksKey) {
      this.host.metrics.linksSkipped = (this.host.metrics.linksSkipped ?? 0) + 1;
      return;
    }
    this.linksKey = key;
    const seq = ++this.linksSeq;
    this.host.metrics.linksRequests = (this.host.metrics.linksRequests ?? 0) + 1;
    Promise.all([wantIn ? this.host.backlinks(doc.path) : Promise.resolve([]), wantOut ? this.host.outgoingLinks(doc.path) : Promise.resolve([])]).then(
      ([back, out]) => {
        if (seq !== this.linksSeq) return;
        const preparing = this.host.linksGeneration() === null;
        if (wantIn) {
          this.host.metrics.backlinks = back.length;
          this.set("linksIn", { t: "linksIn", root, items: back, preparing });
        }
        if (wantOut) {
          this.host.metrics.outgoing = out.length;
          this.set("linksOut", { t: "linksOut", root, items: out, preparing });
        }
      },
      (e: unknown) => {
        if (seq !== this.linksSeq) return;
        this.linksKey = null;
        const body: Body = { t: "message", key: "links.unavailable", args: { message: messageOf(e) } };
        if (wantIn) this.set("linksIn", body);
        if (wantOut) this.set("linksOut", body);
      },
    );
  }

  // ------------------------------------------------------------ folding

  toggle(id: SectionId): void {
    this.setFolded(id, !this.sections[id].folded);
  }

  setFolded(id: SectionId, folded: boolean): void {
    const s = this.sections[id];
    this.env.write(FOLD[id].key, folded ? FOLD[id].folded : FOLD[id].open);
    if (s.folded === folded) return;
    s.folded = folded;
    if (folded) {
      if (id === "outline") {
        this.stopOutline();
        delete this.done.outline;
      } else if (id === "tags") {
        this.tagSeq++;
        delete this.done.tags;
      }
    }
    this.view.section(id, s);
    if (!folded && this.open) this.compute();
  }
}

function messageOf(e: unknown): string {
  return String((e as { message?: string })?.message ?? e);
}
