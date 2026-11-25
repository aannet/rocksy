// Right panel (docs/specs/right-panel.md): everything that needs no real layout. The DOM, the pane changes of the
// application and the startup order are exercised by the scenarios `right-panel` and `links`.
import { describe, expect, it } from "vitest";
import { type ChangeSpec, EditorState } from "@codemirror/state";
import { ensureSyntaxTree } from "@codemirror/language";
import { rocksyMarkdown } from "../src/editor/mdlang";
import { availability, type Body, PanelController, type PanelDoc, type PanelEnv, type PanelHost, parserEnv, QUIET_MS, type Section, type SectionId, SECTIONS, SLICE_MS } from "../src/rightpanelmodel";
import { OPEN_KEY, RIGHT_DEFAULT_WIDTH, shownWidth, storedOpen, storedWidth, WIDTH_KEY } from "../src/rightpanelprefs";
import { bodyHtml } from "../src/rightpanel";
import type { Fragment, LinkRef, OutLink } from "../src/types";
import { largeNote } from "./largenote";

const SOURCES = import.meta.glob("../src/**/*.ts", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const source = (name: string) => SOURCES["../src/" + name];

const ROOT = "C:\\v";
const note = (over: Partial<PanelDoc> = {}): PanelDoc => ({ path: ROOT + "\\a.md", name: "a", kind: "md", loaded: true, error: null, outside: false, mtimeMs: 1000, ...over });
const mkState = (text: string) => EditorState.create({ doc: text, extensions: [rocksyMarkdown] });
/** Lets the resolved promises of the fake backend run their callbacks. */
const settle = () => new Promise<void>((r) => setTimeout(r, 0));

interface Deferred<T> {
  resolve(v: T): void;
  reject(e: unknown): void;
}

function rig(opts: { text?: string; doc?: PanelDoc | null; stored?: Record<string, string>; env?: Partial<PanelEnv>; manual?: boolean } = {}) {
  const world = {
    root: ROOT as string | null,
    doc: opts.doc === undefined ? note() : opts.doc,
    state: mkState(opts.text ?? "# One\n\n#tag text\n") as EditorState | null,
    generation: 1 as number | null,
  };
  const calls: string[] = [];
  const pending = { back: [] as Deferred<LinkRef[]>[], tags: [] as Deferred<Fragment[]>[] };
  const back: LinkRef[] = [];
  const out: OutLink[] = [];
  const host: PanelHost = {
    vaultRoot: () => world.root,
    doc: () => world.doc,
    state: () => (world.doc && world.doc.kind === "md" && world.doc.loaded ? world.state : null),
    linksGeneration: () => world.generation,
    backlinks: (p) => {
      calls.push("backlinks " + p);
      return opts.manual ? new Promise((resolve, reject) => pending.back.push({ resolve, reject })) : Promise.resolve(back);
    },
    outgoingLinks: (p) => {
      calls.push("outgoing " + p);
      return Promise.resolve(out);
    },
    fileTags: (p, text) => {
      calls.push("tags " + p);
      if (opts.manual) return new Promise((resolve, reject) => pending.tags.push({ resolve, reject }));
      return Promise.resolve([...text.matchAll(/#([a-z]+)/g)].map((m) => fragment(m[1])));
    },
    metrics: {},
  };
  const headers: (string | null)[] = [];
  const shown = {} as Record<SectionId, Section>;
  const renders: [SectionId, Body["t"]][] = [];
  const timers = new Map<number, { fn: () => void; at: number }>();
  let now = 0;
  let nextId = 1;
  let paints: (() => void)[] = [];
  const stored = new Map(Object.entries(opts.stored ?? {}));
  const env: PanelEnv = {
    ...parserEnv,
    setTimeout: (fn, ms) => {
      timers.set(nextId, { fn, at: now + ms });
      return nextId++;
    },
    clearTimeout: (id) => void timers.delete(id),
    afterPaint: (fn) => {
      paints.push(fn);
      return () => (paints = paints.filter((f) => f !== fn));
    },
    read: (k) => stored.get(k) ?? null,
    write: (k, v) => void stored.set(k, v),
    ...opts.env,
  };
  const controller = new PanelController(host, { header: (d) => headers.push(d?.name ?? null), section: (id, s) => {
    shown[id] = { ...s };
    renders.push([id, s.body.t]);
  } }, env);
  const paint = () => {
    for (const f of paints.splice(0)) f();
  };
  /** Runs the timers due within `ms`, in order. */
  const advance = (ms: number) => {
    const end = now + ms;
    for (;;) {
      const due = [...timers].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      timers.delete(due[0]);
      now = due[1].at;
      due[1].fn();
    }
    now = end;
  };
  /** An editor change of the active document. */
  const edit = (changes: ChangeSpec) => {
    const tr = world.state!.update({ changes });
    world.state = tr.state;
    controller.contentChanged(tr.changes);
  };
  const open = async () => {
    controller.setOpen(true);
    paint();
    await settle();
  };
  const body = <T extends Body["t"]>(id: SectionId, kind: T) => {
    const b = controller.sections[id].body;
    expect(b.t, id).toBe(kind);
    return b as Extract<Body, { t: T }>;
  };
  const titles = () => body("outline", "outline").rows.map((r) => r.text);
  return { world, host, controller, calls, pending, back, out, headers, shown, renders, timers, stored, paint, advance, edit, open, body, titles };
}

function fragment(tag: string): Fragment {
  return { tag, path: ROOT + "\\a.md", startLine: 0, endLine: 0, excerpt: "#" + tag, source: "inline" } as Fragment;
}

describe("preferences and width (RP-12, RP-13)", () => {
  it("gives the defaults for absent, invalid or unavailable storage", () => {
    expect(storedOpen(() => null)).toBe(false);
    for (const v of ["0", "true", "yes", ""]) expect(storedOpen(() => v), v).toBe(false);
    expect(storedOpen((k) => (k === OPEN_KEY ? "1" : null))).toBe(true);
    for (const v of [null, "", "  ", "abc", "NaN", "Infinity"]) expect(storedWidth(() => v), String(v)).toBe(RIGHT_DEFAULT_WIDTH);
    expect(storedWidth((k) => (k === WIDTH_KEY ? "333.4" : null))).toBe(333);
    // `localStorage` does not exist in Node: reading it must not throw.
    expect(storedOpen()).toBe(false);
    expect(storedWidth()).toBe(RIGHT_DEFAULT_WIDTH);
  });

  it("keeps the width within 180 to 600 px and leaves the workspace 300 px while the window allows it", () => {
    expect(storedWidth(() => "20")).toBe(180);
    expect(storedWidth(() => "5000")).toBe(600);
    expect(shownWidth(290, 1600, 290)).toBe(290);
    expect(shownWidth(5000, 1600, 290)).toBe(600);
    // 1000 - 40 - 290 - 300 = 370
    expect(shownWidth(600, 1000, 290)).toBe(370);
    // Too narrow for both: the panel stays usable.
    expect(shownWidth(600, 700, 290)).toBe(180);
    expect(shownWidth(10, 1600, 0)).toBe(180);
  });

  it("remembers the folding of each section, everything unfolded on first use", () => {
    const first = rig();
    expect(SECTIONS.map((id) => first.controller.sections[id].folded)).toEqual(SECTIONS.map(() => false));
    for (const id of SECTIONS) first.controller.toggle(id);
    expect(Object.fromEntries(first.stored)).toEqual({
      "rocksy.outlineFold": "1",
      "rocksy.propertiesFold": "1",
      "rocksy.tagsFold": "1",
      "rocksy.linksIn": "0",
      "rocksy.linksOut": "0",
      "rocksy.fileInfoFold": "1",
    });
    const next = rig({ stored: Object.fromEntries(first.stored) });
    expect(SECTIONS.map((id) => next.controller.sections[id].folded)).toEqual(SECTIONS.map(() => true));
    const junk = rig({ stored: { "rocksy.outlineFold": "yes", "rocksy.linksIn": "x" } });
    expect(junk.controller.sections.outline.folded).toBe(false);
    expect(junk.controller.sections.linksIn.folded).toBe(false);
  });
});

describe("sections by kind of document (RP-11)", () => {
  const short = (doc: PanelDoc, root: string | null) => {
    const a = availability(doc, root);
    return SECTIONS.map((id) => {
      const v = a[id];
      return typeof v === "string" ? v : v.message;
    });
  };
  const Y = "content";
  const NO = "absent";
  const V = "links.noVault";
  const O = "links.outside";
  const F = "right-panel.failed";
  const NL = "right-panel.noOutline";
  // outline, properties, tags, incoming, outgoing, info
  it.each([
    ["note in the vault", note(), ROOT, [Y, Y, Y, Y, Y, Y]],
    [".markdown note", note({ path: ROOT + "\\a.markdown" }), ROOT, [Y, Y, Y, Y, Y, Y]],
    ["note outside the vault", note({ outside: true }), ROOT, [Y, Y, Y, O, O, Y]],
    ["note without vault", note({ outside: true }), null, [Y, Y, Y, V, V, Y]],
    ["text file", note({ path: ROOT + "\\a.txt" }), ROOT, [Y, Y, Y, Y, NO, Y]],
    ["file without extension, outside", note({ path: "D:\\LICENSE", outside: true }), ROOT, [Y, Y, Y, O, NO, Y]],
    ["canvas", note({ path: ROOT + "\\a.canvas", kind: "canvas" }), ROOT, [NL, NO, NO, Y, NO, Y]],
    ["image outside", note({ path: "D:\\a.png", kind: "image", outside: true }), ROOT, [NL, NO, NO, O, NO, Y]],
    ["loading", note({ loaded: false }), ROOT, Array(6).fill("waiting")],
    ["failed", note({ loaded: false, error: "x" }), ROOT, [F, F, F, Y, F, Y]],
    ["failed outside", note({ loaded: false, error: "x", outside: true }), ROOT, [F, F, F, O, F, Y]],
  ])("%s", (_name, doc, root, expected) => {
    expect(short(doc, root)).toEqual(expected);
  });

  it("shows the path alone for an image or a failed document, and a date without counts for a canvas", async () => {
    const path = ROOT + "\\sub\\a.png";
    const image = rig({ doc: note({ path, kind: "image", mtimeMs: 0 }) });
    await image.open();
    expect(image.body("info", "info")).toEqual({ t: "info", path, rel: "sub/a.png", counts: null, mtimeMs: null });
    const canvas = rig({ doc: note({ kind: "canvas", mtimeMs: 42 }) });
    await canvas.open();
    expect(canvas.body("info", "info")).toMatchObject({ counts: null, mtimeMs: 42 });
    const failed = rig({ doc: note({ loaded: false, error: "no" }) });
    await failed.open();
    expect(failed.body("info", "info")).toMatchObject({ counts: null, mtimeMs: null });
    expect(failed.calls).toEqual(["backlinks " + failed.world.doc!.path]);
  });
});

describe("closed panel and folded sections (RP-8)", () => {
  it("computes and asks nothing while closed", async () => {
    const r = rig();
    r.controller.update();
    r.edit({ from: 0, insert: "x" });
    r.paint();
    r.advance(5000);
    await settle();
    expect(r.calls).toEqual([]);
    expect(r.renders).toEqual([]);
    expect(r.timers.size).toBe(0);
  });

  it("stops all work when closed", async () => {
    const r = rig();
    await r.open();
    r.edit({ from: 0, insert: "x" });
    r.controller.setOpen(false);
    expect(r.timers.size).toBe(0);
    const n = r.calls.length;
    r.world.generation = 2;
    r.controller.update();
    expect(r.calls.length).toBe(n);
  });

  it("computes and asks nothing for a folded section, then catches up when unfolded", async () => {
    const stored = { "rocksy.outlineFold": "1", "rocksy.propertiesFold": "1", "rocksy.tagsFold": "1", "rocksy.fileInfoFold": "1" };
    const r = rig({ stored });
    await r.open();
    r.edit({ from: 0, insert: "# Zero\n" });
    r.advance(QUIET_MS);
    await settle();
    expect(r.calls.filter((c) => c.startsWith("tags"))).toEqual([]);
    for (const id of ["outline", "properties", "tags", "info"] as const) expect(r.controller.sections[id].body.t, id).toBe("blank");
    expect(r.host.metrics.outlineRows).toBeUndefined();
    // Folded link sections still get their count.
    expect(r.calls.filter((c) => c.startsWith("backlinks"))).toHaveLength(1);
    r.controller.toggle("outline");
    expect(r.titles()).toEqual(["Zero", "One"]);
    r.controller.toggle("tags");
    await settle();
    expect(r.body("tags", "tags").rows).toEqual([{ tag: "tag", count: 1 }]);
  });
});

describe("schedule (RP-6, RP-4)", () => {
  it("computes after the paint on a document change, and 300 ms after the last edit, never inside the update", async () => {
    const r = rig();
    r.controller.setOpen(true);
    expect(r.controller.sections.outline.body.t).toBe("blank");
    expect(r.calls.filter((c) => c.startsWith("tags"))).toEqual([]);
    r.paint();
    await settle();
    expect(r.titles()).toEqual(["One"]);
    const renders = r.renders.length;
    const calls = r.calls.length;
    r.edit({ from: 0, insert: "# Zero\n" });
    r.advance(QUIET_MS - 1);
    r.edit({ from: 0, insert: "---\nk: v\n---\n" });
    r.advance(QUIET_MS - 1);
    expect(r.renders.length).toBe(renders);
    expect(r.calls.length).toBe(calls);
    r.advance(1);
    await settle();
    // Unsaved text.
    expect(r.titles()).toEqual(["Zero", "One"]);
    expect(r.body("properties", "properties").data).toMatchObject({ status: "ok", properties: [{ key: "k", value: "v" }] });
    expect(r.body("info", "info").counts).toEqual({ words: 6, chars: r.world.state!.doc.length });
    expect(r.calls.length).toBe(calls + 1);
  });

  it("works outside a vault and without one", async () => {
    const r = rig({ doc: note({ outside: true }) });
    r.world.root = null;
    await r.open();
    expect(r.titles()).toEqual(["One"]);
    expect(r.calls).toEqual(["tags " + r.world.doc!.path]);
  });
});

describe("outline click (RP-5)", () => {
  const text = "# Same\n\na\n\n# Same\n\nb\n\nSetext\n---\n\nc\n";

  it("targets the very heading, duplicates and setext included", async () => {
    const r = rig({ text });
    await r.open();
    expect([0, 1, 2].map((i) => r.controller.outlineTarget(i))).toEqual([0, 4, 8]);
    expect(r.controller.outlineTarget(3)).toBeNull();
  });

  it("follows edits not yet reflected in the rows", async () => {
    const r = rig({ text });
    await r.open();
    r.edit({ from: 0, insert: "intro\n\n# New\n\n" });
    // The row clicked is the second "Same" of the rows still shown.
    expect(r.controller.outlineTarget(1)).toBe(8);
    // The click recomputed the rows.
    expect(r.titles()).toEqual(["New", "Same", "Same", "Setext"]);
  });

  it("goes nowhere when the heading was deleted or stopped being one, rather than to another", async () => {
    for (const changes of [
      { from: 0, to: text.indexOf("# Same", 1) },
      { from: 0, to: 2 },
      { from: 0, insert: "```\n" },
      { from: 0, insert: "x" },
    ]) {
      const r = rig({ text });
      await r.open();
      r.edit(changes);
      expect(r.controller.outlineTarget(0), JSON.stringify(changes)).toBeNull();
    }
  });

  it("ignores a click on rows of a document that is no longer the active one", async () => {
    const r = rig({ text });
    await r.open();
    r.world.doc = note({ path: ROOT + "\\b.md", name: "b" });
    expect(r.controller.outlineTarget(0)).toBeNull();
  });
});

describe("large note (RP-7)", () => {
  const parser = (slices: number) => {
    const asked: number[] = [];
    let left = slices;
    return {
      asked,
      env: {
        ensureTree: (state: EditorState, upto: number, ms: number) => {
          asked.push(ms);
          return --left > 0 ? null : ensureSyntaxTree(state, upto, 30000);
        },
      },
    };
  };

  it("shows the parsed headings as incomplete, then completes them in 20 ms slices that yield", () => {
    const note_ = largeNote();
    const p = parser(3);
    const r = rig({ text: note_.text, env: p.env });
    r.controller.setOpen(true);
    r.paint();
    expect(p.asked).toEqual([SLICE_MS]);
    const partial = r.body("outline", "outline");
    expect(partial.complete).toBe(false);
    expect(partial.rows.length).toBeLessThan(note_.headings.length);
    r.advance(0);
    expect(p.asked).toEqual([SLICE_MS, SLICE_MS, SLICE_MS]);
    const full = r.body("outline", "outline");
    expect(full.complete).toBe(true);
    expect(full.rows.length).toBe(note_.headings.length);
    expect(r.timers.size).toBe(0);
  });

  it.each(["fold", "close", "document", "edit"])("drops the slices on %s", (how) => {
    const p = parser(1000);
    const r = rig({ text: largeNote().text, env: p.env });
    r.controller.setOpen(true);
    r.paint();
    expect(r.timers.size).toBe(1);
    if (how === "fold") r.controller.toggle("outline");
    else if (how === "close") r.controller.setOpen(false);
    else if (how === "document") {
      r.world.doc = null;
      r.controller.update();
    } else r.edit({ from: 0, insert: "x" });
    const n = p.asked.length;
    r.advance(QUIET_MS - 1);
    expect(p.asked.length).toBe(n);
    // After an edit the quiet period starts new slices for the new text; otherwise nothing is left.
    expect(r.timers.size).toBe(how === "edit" ? 1 : 0);
  });
});

describe("links (RP-9)", () => {
  it("asks again only when the vault, the document or linksGeneration changes", async () => {
    const r = rig();
    await r.open();
    const links = () => r.calls.filter((c) => !c.startsWith("tags")).length;
    expect(links()).toBe(2);
    r.controller.update();
    r.controller.update();
    r.edit({ from: 0, insert: "[[x]]" });
    r.advance(QUIET_MS);
    r.world.doc!.mtimeMs = 2000;
    r.controller.update();
    expect(links()).toBe(2);
    r.world.generation = 2;
    r.controller.update();
    expect(links()).toBe(4);
    r.world.root = "C:\\other";
    r.controller.update();
    expect(links()).toBe(6);
  });

  it("never lets a late answer replace a newer one, nor reach another document", async () => {
    const r = rig({ manual: true });
    await r.open();
    r.world.doc = note({ path: ROOT + "\\b.md", name: "b" });
    r.controller.update();
    expect(r.controller.sections.linksIn.body.t).toBe("blank");
    const ref = (path: string) => ({ path, line: 0, col: 0, excerpt: "", ranges: [], kind: "link" }) as unknown as LinkRef;
    r.pending.back[1].resolve([ref("new")]);
    await settle();
    r.pending.back[0].resolve([ref("old")]);
    await settle();
    expect(r.body("linksIn", "linksIn").items.map((i) => i.path)).toEqual(["new"]);
    r.world.doc = null;
    r.controller.update();
    expect(r.controller.sections.linksIn.present).toBe(false);
  });

  it("says the index is preparing, and shows an error then asks again", async () => {
    const r = rig({ manual: true });
    r.world.generation = null;
    await r.open();
    r.pending.back[0].reject({ message: "boom" });
    await settle();
    expect(r.body("linksIn", "message")).toMatchObject({ key: "links.unavailable", args: { message: "boom" } });
    r.controller.update();
    r.pending.back[1].resolve([]);
    await settle();
    expect(r.body("linksIn", "linksIn").preparing).toBe(true);
  });
});

describe("active document (RP-10)", () => {
  it("holds no row of the previous document, whatever replaces it", async () => {
    const r = rig();
    await r.open();
    expect(r.headers.at(-1)).toBe("a");
    r.world.doc = note({ path: ROOT + "\\b.md", name: "b", loaded: false });
    r.controller.update();
    expect(SECTIONS.map((id) => r.controller.sections[id].body.t)).toEqual(Array(6).fill("waiting"));
    r.world.doc = null;
    r.controller.update();
    expect(r.headers.at(-1)).toBeNull();
    expect(SECTIONS.map((id) => [r.shown[id].present, r.shown[id].body.t])).toEqual(Array(6).fill([false, "blank"]));
  });

  it("drops the computation of a document that was left before the paint", async () => {
    const r = rig();
    r.controller.setOpen(true);
    r.world.doc = null;
    r.controller.update();
    r.paint();
    await settle();
    expect(r.calls.filter((c) => c.startsWith("tags"))).toEqual([]);
  });

  it("follows the loading of the document, and keeps its content on a failed save", async () => {
    const doc = note({ loaded: false });
    const r = rig({ doc });
    await r.open();
    expect(r.calls).toEqual([]);
    doc.loaded = true;
    r.controller.update();
    r.paint();
    await settle();
    expect(r.titles()).toEqual(["One"]);
    const renders = r.renders.length;
    // `error` is also the message of a failed save.
    doc.error = "disk full";
    r.controller.update();
    expect(r.renders.length).toBe(renders);
  });
});

describe("tags (RP-19)", () => {
  it("drops the answer for an earlier text and replaces the rows with a message on error", async () => {
    const r = rig({ manual: true });
    await r.open();
    r.edit({ from: 0, insert: "x" });
    r.pending.tags[0].resolve([fragment("old")]);
    await settle();
    expect(r.controller.sections.tags.body.t).toBe("blank");
    r.advance(QUIET_MS);
    r.pending.tags[1].resolve([fragment("new"), fragment("New")]);
    await settle();
    expect(r.body("tags", "tags").rows).toEqual([{ tag: "new", count: 2 }]);
    r.edit({ from: 0, insert: "y" });
    r.advance(QUIET_MS);
    r.pending.tags[2].reject(new Error("ipc"));
    await settle();
    expect(r.body("tags", "message").key).toBe("right-panel.tagsError");
  });
});

describe("file info (RP-21)", () => {
  it("shows the date of the last read or save", async () => {
    const r = rig();
    await r.open();
    expect(r.body("info", "info")).toMatchObject({ rel: "a.md", mtimeMs: 1000 });
    r.edit({ from: 0, insert: "x " });
    expect(r.body("info", "info").mtimeMs).toBe(1000);
    r.advance(QUIET_MS);
    r.world.doc!.mtimeMs = 5000;
    r.controller.update();
    expect(r.body("info", "info")).toMatchObject({ mtimeMs: 5000, counts: { chars: r.world.state!.doc.length } });
  });

  it("shares the count with the status bar", () => {
    const app = source("app.ts");
    expect(app).toContain("countText(state.doc.toString())");
    expect(app).not.toContain("[\\p{L}\\p{N}]");
  });
});

describe("safety and startup", () => {
  it("shows text from files literally, without inline style or event attribute (RP-15)", () => {
    const x = '<img src=x onerror="alert(1)">';
    const bodies: Body[] = [
      { t: "outline", rows: [{ level: 1, text: x, from: 0, line: 0 }], omitted: 0, complete: true },
      { t: "properties", data: { status: "ok", omitted: 0, endLine: 2, properties: [{ key: x, kind: "value", value: x, truncated: false }, { key: "l", kind: "list", items: [x], truncated: true }, { key: "r", kind: "raw", value: x, lines: [x], truncated: false }] } },
      { t: "tags", rows: [{ tag: x, count: 1 }], omitted: 0 },
      { t: "linksIn", root: ROOT, preparing: false, items: [{ path: ROOT + "\\" + x + ".md", line: 0, col: 0, excerpt: x, ranges: [[0, 3]], kind: "link" } as unknown as LinkRef] },
      { t: "linksOut", root: ROOT, preparing: false, items: [{ target: x, alias: x, heading: x, resolved: null, line: 0, col: 0, kind: "link" } as unknown as OutLink] },
      { t: "info", path: x, rel: x, counts: null, mtimeMs: null },
      { t: "message", key: "links.unavailable", args: { message: x } },
    ];
    for (const b of bodies) {
      const html = bodyHtml(b);
      expect(html, b.t).toContain("&lt;");
      expect(html, b.t).not.toContain("<img");
      // Attribute values removed (they are quoted, and escaped above): no inline style, no event attribute.
      expect(html.replace(/="[^"]*"/g, '=""'), b.t).not.toMatch(/<[a-z]+[^<>]*\s(style|on[a-z]+)=/);
    }
  });

  it("has no Links tab in the left sidebar, and loads the panel on demand only (RP-1, RP-14)", () => {
    expect(source("sidebar.ts")).not.toMatch(/links/i);
    expect(source("app.ts")).toContain('c("view.links", t("links.cmdShow"), () => void this.openRightPanel(true));');
    expect(source("app.ts")).toContain('btn("rb-links", "link", t("links.title"), () => void this.openRightPanel(true));');
    // Only types may be imported statically from the panel chunk, outside of that chunk.
    const chunk = ["rightpanel", "rightpanelmodel", "linkspanel", "outline"];
    const staticImport = new RegExp(`^import (?!type )[^;]*from "\\./(${chunk.join("|")})";`, "m");
    for (const [path, code] of Object.entries(SOURCES)) if (!chunk.some((m) => path === `../src/${m}.ts`)) expect(code, path).not.toMatch(staticImport);
    const main = source("main.ts");
    expect(main.indexOf("app.reserveRightPanel()")).toBeLessThan(main.indexOf("await app.openPath(first)"));
    expect(main.indexOf("app.startRightPanel()")).toBeGreaterThan(main.indexOf("void painted.then("));
  });
});
