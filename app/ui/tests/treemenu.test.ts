// Context menu of the tree, name dialog and the actions of lot E (docs/specs/tree-operations.md, E): the registry,
// the menu, `askName` and the real `Sidebar` on a minimal stand-in for the DOM (the tests run under Node), the
// flows against the mock backend. Layout, real keys and focus are played by the scenarios `treemenu` and `e-treemenu`.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import raw from "../../testdata/name_cases.json?raw";
import { type ContextMenu, MenuRegistry, type MenuTarget, openContextMenu, type TargetKind } from "../src/contextmenu";
import { copyActions } from "../src/copyactions";
import { askName, dialogOpen, type NameDialogOptions } from "../src/dialog";
import { setLangForTests } from "../src/i18n";
import { createMock } from "../src/mock/mock";
import { askRename, moveActions, type RenameHost } from "../src/moveactions";
import type { ClipEntry } from "../src/fileops";
import { firstFreeName, newNameProblem, siblingNames } from "../src/newname";
import { Sidebar } from "../src/sidebar";
import { fileOpErrorMessage, treeActions, type TreeActionsHost, whenListed } from "../src/treeactions";
import type { ApiError, Tree } from "../src/types";

vi.mock("../src/searchpanel", () => ({ SearchPanel: class { body = { hidden: false }; reset() {} show() {} onIndex() {} } }));

const SOURCES = import.meta.glob("../src/{app,contextmenu,copyactions,dialog,moveactions,sidebar,treeactions}.ts", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const source = (name: string) => SOURCES["../src/" + name];

// ------------------------------------------------------------ DOM stand-in

type Handler = (e: any) => void;
let frames: (() => void)[] = [];
let active: El | null = null;
let windowListeners: Record<string, Set<Handler>> = {};

class El {
  className = "";
  value = "";
  textContent = "";
  title = "";
  placeholder = "";
  type = "";
  hidden = false;
  disabled = false;
  readOnly = false;
  selected = false;
  tabIndex = 0;
  scrollTop = 0;
  clientHeight = 600;
  offsetWidth = 200;
  offsetHeight = 150;
  parent: El | null = null;
  dataset: Record<string, string> = {};
  style: Record<string, string> = {};
  attributes: Record<string, string> = {};
  children: El[] = [];
  private html = "";
  private rowStubs = new Map<string, El>();
  private on: Record<string, Handler[]> = {};
  classes = new Set<string>();
  classList = { toggle: () => false, add: (c: string) => void this.classes.add(c), remove: (c: string) => void this.classes.delete(c) };
  constructor(public tag = "div") {}
  get innerHTML() {
    return this.html;
  }
  set innerHTML(v: string) {
    this.html = v;
    this.rowStubs.clear();
  }
  setAttribute(k: string, v: string) {
    this.attributes[k] = v;
  }
  appendChild(c: El) {
    c.parent = this;
    this.children.push(c);
    return c;
  }
  append(...c: El[]) {
    for (const x of c) this.appendChild(x);
  }
  remove() {
    if (this.parent) this.parent.children.splice(this.parent.children.indexOf(this), 1);
    this.parent = null;
    if (active && this.contains(active)) active = null;
  }
  contains(x: unknown): boolean {
    return x === this || this.children.some((c) => c.contains(x));
  }
  closest(selector: string): El | null {
    const hit = selector === "button" ? this.tag === "button" : this.className.split(" ").includes(selector.slice(1));
    return hit ? this : (this.parent?.closest(selector) ?? null);
  }
  /** Only what the sidebar asks: the rendered row of an index. */
  querySelector(selector: string): El | null {
    const i = /data-i="(\d+)"/.exec(selector)?.[1];
    if (i == null || !this.html.includes(`data-i="${i}"`)) return null;
    let row = this.rowStubs.get(i);
    if (!row) this.rowStubs.set(i, (row = new El()));
    return row;
  }
  addEventListener(type: string, f: Handler) {
    (this.on[type] ??= []).push(f);
  }
  fire(type: string, e: any = {}) {
    const event = { target: this, preventDefault: vi.fn(), stopPropagation: vi.fn(), ...e };
    for (const f of this.on[type] ?? []) f(event);
    return event;
  }
  focus() {
    const before = active;
    active = this;
    if (before && before !== this) for (let p: El | null = before; p; p = p.parent) p.fire("focusout", { relatedTarget: this });
  }
  blur() {
    if (active === this) active = null;
  }
  select() {
    this.selected = true;
  }
}

let body = new El("body");
const windowFire = (type: string, e: any = {}) => {
  for (const f of [...(windowListeners[type] ?? [])]) f(e);
};

beforeEach(() => {
  setLangForTests("fr");
  frames = [];
  active = null;
  body = new El("body");
  windowListeners = {};
  vi.stubGlobal("document", {
    createElement: (tag: string) => new El(tag),
    getElementById: () => null,
    documentElement: new El(),
    body,
    get activeElement() {
      return active;
    },
  });
  vi.stubGlobal("window", {
    innerWidth: 1000,
    innerHeight: 700,
    addEventListener: (t: string, f: Handler) => (windowListeners[t] ??= new Set()).add(f),
    removeEventListener: (t: string, f: Handler) => windowListeners[t]?.delete(f),
    setTimeout,
  });
  vi.stubGlobal("ResizeObserver", class { observe() {} });
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => frames.push(f));
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => undefined, removeItem: () => undefined });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const ROOT = "C:\\vaults\\demo";
const tree = (paths: string[], extra: Partial<Tree> = {}): Tree => ({
  root: ROOT,
  fromSnapshot: false,
  entries: paths.map((p) => (p.endsWith("/") ? { path: p.slice(0, -1), isDir: true } : { path: p, isDir: false })),
  ...extra,
});
const PATHS = ["Projets/", "Projets/Alpha/", "Projets/Alpha/Plan.md", "Projets/Sans titre.md", "Vide/", "Accueil.md", "photo.png"];

// ------------------------------------------------------------ names

describe("new names against the tree (EU-2)", () => {
  const cases = JSON.parse(raw) as { name: string; kind: "file" | "folder"; ok: boolean; reason?: string }[];

  it("gives the result of the shared rules for every shared case", () => {
    expect(cases.length).toBeGreaterThan(40);
    for (const c of cases) {
      // A drive root is short enough for the longest name the rules accept.
      expect(newNameProblem("G:\\", new Set(), "", c.name, c.kind), JSON.stringify(c.name.slice(0, 20))).toBe(c.ok ? null : c.reason);
    }
  });

  it("limits the whole path to 259 UTF-16 units, the extension included", () => {
    const fits = 259 - ROOT.length - 1 - "Projets".length - 1;
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits), "folder")).toBeNull();
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits + 1), "folder")).toBe("path_too_long");
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits - 3), "file")).toBeNull();
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits - 2), "file")).toBe("path_too_long");
    // The leaf counts two units.
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits - 2) + "🌿", "folder")).toBeNull();
    expect(newNameProblem(ROOT, new Set(), "Projets", "a".repeat(fits - 1) + "🌿", "folder")).toBe("path_too_long");
  });

  it("takes the names of the folder only, whatever their case, files and folders alike", () => {
    const t = tree(PATHS);
    expect([...siblingNames(t, "")].sort()).toEqual(["accueil.md", "photo.png", "projets", "vide"]);
    expect([...siblingNames(t, "Projets")].sort()).toEqual(["alpha", "sans titre.md"]);
    const root = siblingNames(t, "");
    expect(newNameProblem(ROOT, root, "", "ACCUEIL", "file")).toBe("exists");
    expect(newNameProblem(ROOT, root, "", "projets", "folder")).toBe("exists");
    // A folder "Accueil" and a note "Projets" do not collide.
    expect(newNameProblem(ROOT, root, "", "Accueil", "folder")).toBeNull();
    expect(newNameProblem(ROOT, root, "", "Projets", "file")).toBeNull();
    expect(newNameProblem(ROOT, root, "", "Plan", "file")).toBeNull();
  });

  it("proposes the first free default name", () => {
    expect(firstFreeName(new Set(), "Sans titre", "file")).toBe("Sans titre");
    expect(firstFreeName(new Set(["sans titre.md", "sans titre 2.md"]), "Sans titre", "file")).toBe("Sans titre 1");
    expect(firstFreeName(new Set(["sans titre.md", "sans titre 1.md", "sans titre 2.md"]), "Sans titre", "file")).toBe("Sans titre 3");
    expect(firstFreeName(new Set(["sans titre.md"]), "Sans titre", "folder")).toBe("Sans titre");
    expect(firstFreeName(new Set(["nouveau dossier"]), "Nouveau dossier", "folder")).toBe("Nouveau dossier 1");
  });
});

// ------------------------------------------------------------ name dialog

function dialog(over: Partial<NameDialogOptions> = {}) {
  const submitted: string[] = [];
  let settled: boolean | undefined;
  const taken = new Set(["pris"]);
  void askName({
    title: "T",
    initial: "Sans titre",
    suffix: ".md",
    ok: "Créer",
    cancel: "Annuler",
    check: (n) => (n === "" ? "vide" : taken.has(n) ? "pris" : null),
    submit: async (n) => (submitted.push(n), null),
    ...over,
  }).then((v) => (settled = v));
  const backdrop = body.children[body.children.length - 1];
  const [, field, reason, row] = backdrop.children[0].children;
  const [input, suffix] = field.children;
  const [cancel, ok] = row.children;
  return {
    backdrop,
    input,
    suffix,
    reason,
    ok,
    cancel,
    taken,
    submitted,
    settled: () => settled,
    type(v: string) {
      input.value = v;
      input.fire("input");
    },
    async key(key: string, more: object = {}) {
      backdrop.fire("keydown", { key, target: active, ...more });
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();
    },
    async click(b: El) {
      row.fire("click", { target: b });
      await Promise.resolve();
      await Promise.resolve();
      await Promise.resolve();
    },
  };
}

describe("name dialog (EU-2, EU-3)", () => {
  it("opens with the name selected, the extension beside it and the focus in the field", () => {
    const d = dialog();
    expect([d.input.value, d.input.selected, d.suffix.textContent, active === d.input]).toEqual(["Sans titre", true, ".md", true]);
    expect([d.ok.disabled, d.reason.textContent, dialogOpen()]).toEqual([false, "", true]);
    void d.key("Escape");
  });

  it("shows the reason and disables OK while the name is refused, and never sends it", async () => {
    const d = dialog();
    for (const [name, why] of [["", "vide"], ["pris", "pris"]]) {
      d.type(name);
      expect([d.ok.disabled, d.reason.textContent]).toEqual([true, why]);
      await d.key("Enter");
      await d.click(d.ok);
    }
    expect(d.submitted).toEqual([]);
    d.type("libre");
    expect([d.ok.disabled, d.reason.textContent]).toEqual([false, ""]);
    await d.key("Enter");
    expect([d.submitted, d.settled(), body.children.length, dialogOpen()]).toEqual([["libre"], true, 0, false]);
  });

  it("checks again before sending: the tree may have changed since the last keystroke", async () => {
    const d = dialog();
    d.type("bientôt");
    d.taken.add("bientôt");
    await d.click(d.ok);
    expect([d.submitted, d.reason.textContent, d.ok.disabled]).toEqual([[], "pris", true]);
    void d.key("Escape");
  });

  it("stays open with the reason of a refusal of the submit, and sends that name once", async () => {
    const sent: string[] = [];
    const d = dialog({ submit: async (n) => (sent.push(n), n === "Sans titre" ? "déjà là" : null) });
    await d.key("Enter");
    expect([d.reason.textContent, d.ok.disabled, d.settled(), active === d.input]).toEqual(["déjà là", true, undefined, true]);
    await d.key("Enter");
    await d.click(d.ok);
    expect(sent).toEqual(["Sans titre"]);
    d.type("Autre");
    await d.key("Enter");
    expect([sent, d.settled()]).toEqual([["Sans titre", "Autre"], true]);
  });

  it("cancels with Escape or the button, and sends nothing", async () => {
    for (const how of ["key", "button"]) {
      const d = dialog();
      if (how === "key") await d.key("Escape");
      else await d.click(d.cancel);
      expect([d.settled(), d.submitted, dialogOpen()]).toEqual([false, [], false]);
    }
  });

  it("sends once and cannot be cancelled while the submit runs; a composition Enter confirms nothing", async () => {
    let end!: (v: string | null) => void;
    const sent: string[] = [];
    const d = dialog({ submit: (n) => (sent.push(n), new Promise((r) => (end = r))) });
    await d.key("Enter", { isComposing: true });
    expect(sent).toEqual([]);
    await d.key("Enter");
    await d.key("Enter");
    await d.key("Escape");
    await d.click(d.cancel);
    expect([sent.length, d.settled(), d.ok.disabled, d.cancel.disabled, d.input.readOnly]).toEqual([1, undefined, true, true, true]);
    end(null);
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    expect(d.settled()).toBe(true);
  });

  it("writes every text as text, never as markup (EU-3)", () => {
    const hostile = '<img src=x onerror=alert(1)>"&';
    const d = dialog({ title: hostile, initial: hostile, check: () => hostile });
    expect([d.input.value, d.reason.textContent, d.backdrop.children[0].children[0].textContent]).toEqual([hostile, hostile, hostile]);
    for (const name of ["contextmenu.ts", "copyactions.ts", "dialog.ts", "moveactions.ts", "treeactions.ts"]) expect(source(name), name).not.toContain("innerHTML");
    void d.key("Escape");
  });
});

// ------------------------------------------------------------ menu

const target = (kind: TargetKind, rel = kind === "root" ? "" : "x"): MenuTarget => ({ kind, root: ROOT, rel, path: ROOT + (rel ? "\\" + rel : "") });
const host = (): TreeActionsHost => ({ backend: createMock(new URLSearchParams("delay=0")).backend, vaultRoot: ROOT, tree: null, toast: () => undefined, openPath: async () => null, onTreeChange: () => () => undefined });
function moveHost() {
  const done: string[] = [];
  const state = { clip: null as ClipEntry | null, vaultRoot: ROOT as string | null };
  const h = {
    get vaultRoot() {
      return state.vaultRoot;
    },
    fileOps: {
      get clipboard() {
        return state.clip;
      },
      cut: (path: string) => void done.push("cut " + path),
      paste: async (folder: string) => void done.push("paste " + folder),
    },
    renameEntry: async (path: string, isDir: boolean) => void done.push(`rename ${path} ${isDir}`),
  };
  return { h, state, done };
}
const registry = (moves = moveHost()) => {
  const r = new MenuRegistry();
  r.add(...treeActions({ host: host(), askName: async () => false, reveal: () => undefined }));
  const copyHost = {
    ...host(),
    fileOps: {
      running: false,
      get clipboard() {
        return moves.h.fileOps.clipboard;
      },
      copy: (path: string) => void moves.done.push("copy " + path),
    },
  };
  const copies = copyActions({ host: copyHost, askChoice: async () => "close", reveal: () => undefined });
  r.add(...moveActions(moves.h, async (folder) => void moves.done.push("pasteCopy " + folder)), ...copies.entries);
  return r;
};

describe("menu registry (EU-1)", () => {
  it("offers exactly the items of the table for each kind of row, in its order, and none of a lot not merged", () => {
    const labels = (kind: TargetKind) => registry().itemsFor(target(kind)).map((e) => e.id);
    expect(labels("root")).toEqual(["file.newNote", "file.newFolder", "file.copyPath", "file.reveal"]);
    expect(labels("folder")).toEqual(["file.newNote", "file.newFolder", "file.cut", "file.copy", "file.rename", "file.duplicate", "file.copyPath", "file.copyRelativePath", "file.reveal"]);
    expect(labels("file")).toEqual(["file.cut", "file.copy", "file.rename", "file.duplicate", "file.copyPath", "file.copyRelativePath", "file.reveal"]);
  });

  it("offers Paste while the clipboard holds a cut or a copied entry, on the root, a folder and a file", () => {
    const moves = moveHost();
    const r = registry(moves);
    const labels = (kind: TargetKind) => r.itemsFor(target(kind)).map((e) => e.id);
    for (const mode of ["cut", "copy"] as const) {
      moves.state.clip = { mode, path: ROOT + "\\x" };
      expect(labels("root")).toEqual(["file.newNote", "file.newFolder", "file.paste", "file.copyPath", "file.reveal"]);
      expect(labels("folder")).toEqual(["file.newNote", "file.newFolder", "file.cut", "file.copy", "file.paste", "file.rename", "file.duplicate", "file.copyPath", "file.copyRelativePath", "file.reveal"]);
      expect(labels("file")).toEqual(["file.cut", "file.copy", "file.paste", "file.rename", "file.duplicate", "file.copyPath", "file.copyRelativePath", "file.reveal"]);
    }
  });

  it("copies the entry clicked and pastes a copied entry through the copy, never across vaults", async () => {
    const moves = moveHost();
    moves.state.clip = { mode: "copy", path: ROOT + "\\x" };
    const r = registry(moves);
    const run = async (kind: TargetKind, rel: string, id: string) => {
      const on = target(kind, rel);
      await r.itemsFor(on).find((e) => e.id === id)!.run(on);
    };
    await run("file", "a/b.md", "file.copy");
    await run("file", "a/b.md", "file.paste");
    await run("folder", "a", "file.paste");
    expect(moves.done).toEqual([`copy ${ROOT}\\a/b.md`, `pasteCopy ${ROOT}\\a`, `pasteCopy ${ROOT}\\a`]);
  });

  it("cuts and renames the entry clicked, pastes into the folder clicked or the folder of a file, never across vaults", async () => {
    const moves = moveHost();
    moves.state.clip = { mode: "cut", path: ROOT + "\\x" };
    const r = registry(moves);
    const run = async (kind: TargetKind, rel: string, id: string) => {
      const on = target(kind, rel);
      await r.itemsFor(on).find((e) => e.id === id)!.run(on);
    };
    await run("file", "a/b.md", "file.cut");
    await run("file", "a/b.md", "file.rename");
    await run("folder", "a", "file.rename");
    await run("root", "", "file.paste");
    await run("folder", "a", "file.paste");
    await run("file", "a/c/d.md", "file.paste");
    await run("file", "d.md", "file.paste");
    expect(moves.done).toEqual([`cut ${ROOT}\\a/b.md`, `rename ${ROOT}\\a/b.md false`, `rename ${ROOT}\\a true`, `paste ${ROOT}`, `paste ${ROOT}\\a`, `paste ${ROOT}\\a\\c`, `paste ${ROOT}`]);
    moves.done.length = 0;
    moves.state.vaultRoot = "C:\\vaults\\other";
    for (const id of ["file.cut", "file.paste", "file.rename"]) await run("file", "d.md", id);
    expect(moves.done).toEqual([]);
  });

  it("takes the entries of a later lot at their place, and hides one that says it has nothing to do", () => {
    const r = registry();
    let clipboard = false;
    r.add({ id: "x.copy", order: 45, label: "file-ops.create", on: ["root", "folder"], visible: () => clipboard, run: () => undefined });
    expect(r.itemsFor(target("folder")).map((e) => e.id)).not.toContain("x.copy");
    clipboard = true;
    expect(r.itemsFor(target("folder")).map((e) => e.id)).toEqual(["file.newNote", "file.newFolder", "file.cut", "file.copy", "x.copy", "file.rename", "file.duplicate", "file.copyPath", "file.copyRelativePath", "file.reveal"]);
    expect(() => r.add({ id: "file.reveal", order: 1, label: "file-ops.reveal", on: ["file"], run: () => undefined })).toThrow();
  });
});

function menu(at: { x: number; y: number } = { x: 10, y: 20 }) {
  const ran: string[] = [];
  const restore = vi.fn();
  const closed = vi.fn();
  const entries = ["a", "b", "c"].map((id, i) => ({ id, order: i, label: "file-ops.reveal" as const, on: ["file" as const], run: (t: MenuTarget) => void ran.push(id + ":" + t.rel) }));
  const m: ContextMenu = openContextMenu({ target: target("file"), entries, ...at, restoreFocus: restore, onClose: closed });
  const el = body.children[body.children.length - 1];
  const key = (k: string) => el.fire("keydown", { key: k });
  return { m, el, ran, restore, closed, key, shown: () => body.children.includes(el), listeners: () => Object.values(windowListeners).reduce((n, s) => n + s.size, 0) };
}

describe("menu element (EU-3, EU-4)", () => {
  it("shows the labels of the active language as text, and stays inside the window", () => {
    const a = menu();
    expect(a.el.children.map((b) => b.textContent)).toEqual(Array(3).fill("Afficher dans l'Explorateur"));
    expect([a.el.style.left, a.el.style.top, active === a.el.children[0]]).toEqual(["10px", "20px", true]);
    a.m.close();
    setLangForTests("en");
    const b = menu({ x: 990, y: 695 });
    expect(b.el.children[0].textContent).toBe("Show in file explorer");
    expect([b.el.style.left, b.el.style.top]).toEqual(["796px", "546px"]);
  });

  it("moves with Up and Down, runs the item with Enter once, and gives the focus back first", () => {
    const a = menu();
    a.key("ArrowDown");
    a.key("ArrowDown");
    a.key("ArrowDown");
    expect(active).toBe(a.el.children[0]);
    a.key("ArrowUp");
    expect(active).toBe(a.el.children[2]);
    a.key("Enter");
    expect([a.ran, a.shown(), a.restore.mock.calls.length, a.closed.mock.calls.length, a.listeners()]).toEqual([["c:x"], false, 1, 1, 0]);
    a.key("Enter");
    a.el.fire("click", { target: a.el.children[0] });
    expect(a.ran).toEqual(["c:x"]);
  });

  it("runs the item clicked", () => {
    const a = menu();
    a.el.fire("click", { target: a.el.children[1] });
    expect([a.ran, a.shown()]).toEqual([["b:x"], false]);
  });

  const closings: [string, (a: ReturnType<typeof menu>) => void, number][] = [
    ["Escape", (a) => void a.key("Escape"), 1],
    ["a press outside", () => windowFire("mousedown", { target: new El() }), 0],
    ["the window losing the focus", () => windowFire("blur"), 1],
    ["the focus going elsewhere", () => new El().focus(), 0],
    ["its owner (scroll, vault, tree)", (a) => a.m.close(), 1],
  ];
  for (const [how, act, restored] of closings) {
    it(`closes on ${how}, and nothing runs afterwards`, () => {
      const a = menu();
      const first = a.el.children[0];
      act(a);
      expect([a.shown(), a.restore.mock.calls.length, a.closed.mock.calls.length, a.listeners()]).toEqual([false, restored, 1, 0]);
      a.key("Enter");
      a.el.fire("click", { target: first });
      a.m.close();
      expect([a.ran, a.closed.mock.calls.length]).toEqual([[], 1]);
    });
  }

  it("stays on a press inside it", () => {
    const a = menu();
    windowFire("mousedown", { target: a.el.children[1] });
    expect(a.shown()).toBe(true);
  });
});

// ------------------------------------------------------------ the sidebar

function sidebar(paths = PATHS) {
  const app = {
    tree: null as Tree | null,
    vaultRoot: ROOT as string | null,
    vaults: [],
    metrics: {} as Record<string, number>,
    tagsProgress: null,
    sidebarTab: "files",
    activeDoc: () => null,
    openPath: vi.fn(async () => null),
    focused: { focusEditor: vi.fn() },
    chooseVault: () => undefined,
    toast: vi.fn(),
    onTreeChange: () => () => undefined,
    renameEntry: async () => undefined,
    fileOps: {
      clipboard: null as ClipEntry | null,
      listener: () => undefined as void,
      onClipboardChange(cb: () => void) {
        this.listener = cb;
        return () => undefined;
      },
      cut: () => undefined,
      paste: async () => null,
    },
    backend: createMock(new URLSearchParams("delay=0")).backend,
  };
  const sb = new Sidebar(new El() as unknown as HTMLElement, app as never);
  const s = sb as any;
  sb.setTree(tree(paths));
  const flush = () => {
    for (const f of frames.splice(0)) f();
  };
  flush();
  const index = (rel: string) => s.rows.findIndex((r: { path: string }) => r.path === rel);
  const rowTarget = (rel: string) => {
    const row = new El();
    row.className = "tree-row";
    row.dataset.i = String(index(rel));
    return row;
  };
  const menuEl = () => body.children.find((c) => c.className === "ctx-menu");
  const clip = (entry: ClipEntry | null) => {
    app.fileOps.clipboard = entry;
    app.fileOps.listener();
  };
  return {
    clip,
    app,
    sb,
    s,
    flush,
    menuEl,
    index,
    ids: () => menuEl()?.children.map((b) => b.dataset.id),
    row: (rel: string): El => s.sizer.querySelector(`.tree-row[data-i="${index(rel)}"]`),
    rightClick: (rel: string | null, button = 2) => s.treeEl.fire("contextmenu", { target: rel === null ? s.sizer : rowTarget(rel), button, clientX: 40, clientY: 60 }),
  };
}

describe("menu on the tree (EU-1, EU-4)", () => {
  it("acts on the row clicked, highlights it while open, and never shows the menu of the browser", () => {
    const t = sidebar();
    const e = t.rightClick("Projets");
    expect(e.preventDefault).toHaveBeenCalled();
    expect([t.s.menu.target.kind, t.s.menu.target.path]).toEqual(["folder", ROOT + "\\Projets"]);
    expect(t.ids()).toHaveLength(9);
    const row = t.row("Projets");
    expect(row.classes.has("is-menu")).toBe(true);
    // A render while the menu is open keeps the highlight, on that row only.
    t.s.renderedFrom = -1;
    t.sb.renderRows();
    expect(t.s.sizer.innerHTML.match(/is-menu/g)).toHaveLength(1);
    expect(t.s.sizer.innerHTML).toMatch(/is-dir is-menu" data-i="0"/);
    t.rightClick("Accueil.md");
    expect([t.s.menu.target.kind, t.s.menu.target.path, t.ids()!.length]).toEqual(["file", ROOT + "\\Accueil.md", 7]);
    expect(body.children.filter((c) => c.className === "ctx-menu")).toHaveLength(1);
  });

  it("acts on the entry drawn under the pointer when a listing arrived before the next render", () => {
    const t = sidebar();
    const drawn = (rel: string) => {
      const row = new El();
      row.className = "tree-row";
      row.dataset.i = String(t.index(rel));
      return row;
    };
    const vide = drawn("Vide");
    const accueil = drawn("Accueil.md");
    // A new entry above them moves every index; the rows are not redrawn yet.
    t.sb.setTree(tree(["Aaa/", ...PATHS]));
    expect(t.index("Vide")).not.toBe(Number(vide.dataset.i));
    t.s.treeEl.fire("contextmenu", { target: vide, button: 2, clientX: 1, clientY: 1 });
    expect([t.s.menu?.target.kind, t.s.menu?.target.rel]).toEqual(["folder", "Vide"]);
    t.sb.closeMenu();
    // The entry drawn is gone from the new tree: no menu, on another entry or the root.
    t.sb.setTree(tree(["Aaa/", ...PATHS.filter((p) => p !== "Accueil.md")]));
    t.s.treeEl.fire("contextmenu", { target: accueil, button: 2, clientX: 1, clientY: 1 });
    expect(t.menuEl()).toBeUndefined();
    t.flush();
    t.rightClick("Vide");
    expect(t.s.menu?.target.rel).toBe("Vide");
  });

  it("takes the empty area and the vault name for the vault root", () => {
    const t = sidebar();
    t.rightClick(null);
    expect([t.s.menu.target.kind, t.s.menu.target.path, t.s.menu.target.rel]).toEqual(["root", ROOT, ""]);
    t.sb.closeMenu();
    const e = t.s.vaultBtn.fire("contextmenu", { button: 2, clientX: 1, clientY: 1 });
    expect([e.preventDefault.mock.calls.length, t.s.menu.target.kind]).toEqual([1, "root"]);
    t.menuEl()!.fire("keydown", { key: "Escape" });
    expect([t.menuEl(), active === t.s.vaultBtn]).toEqual([undefined, true]);
  });

  it("opens on a right click only, and not on the rows of a vault being left", () => {
    const t = sidebar();
    expect(t.rightClick("Projets", 0).preventDefault).toHaveBeenCalled();
    expect(t.menuEl()).toBeUndefined();
    t.app.vaultRoot = "D:\\autre";
    t.rightClick("Projets");
    t.rightClick(null);
    expect(t.menuEl()).toBeUndefined();
  });

  it("closes on a scroll of the tree and gives the focus back to the row", () => {
    const t = sidebar();
    t.rightClick("Vide");
    t.s.treeEl.fire("scroll");
    expect(t.menuEl(), "an event without movement").toBeDefined();
    t.s.treeEl.scrollTop = 30;
    t.s.treeEl.fire("scroll");
    expect(t.menuEl()).toBeUndefined();
    expect(active).toBe(t.row("Vide"));
  });

  it("closes when the tree no longer lists its entry, when the vault goes and on another tab; stays otherwise", () => {
    const t = sidebar();
    t.rightClick("Vide");
    t.sb.setTree(tree(PATHS, { fromSnapshot: true }), true);
    t.sb.setTree(tree([...PATHS, "Neuf.md"]));
    expect(t.menuEl()).toBeDefined();
    t.sb.setTree(tree(PATHS.filter((p) => p !== "Vide/")));
    expect(t.menuEl()).toBeUndefined();
    expect(active, "the focus stays on the tree").toBe(t.s.treeEl);
    // The same path as another kind is another entry.
    t.sb.setTree(tree(PATHS));
    t.rightClick("Vide");
    t.sb.setTree(tree(PATHS.map((p) => (p === "Vide/" ? "Vide" : p))));
    expect(t.menuEl()).toBeUndefined();
    t.rightClick(null);
    t.sb.setTree(null);
    expect(t.menuEl()).toBeUndefined();
    t.sb.setTree(tree(PATHS));
    t.rightClick("Projets");
    t.sb.setTab("search");
    expect(t.menuEl()).toBeUndefined();
    // The application closes it as soon as the vault changes or closes, before anything is awaited.
    expect(source("app.ts")).toMatch(/async openVault\(path: string\): Promise<void> \{\s*this\.sidebar\?\.closeMenu\(\);/);
    expect(source("app.ts")).toMatch(/\n  closeVault\(\): void \{\s*this\.sidebar\?\.closeMenu\(\);/);
  });

  it("reveals a created entry: filter cleared, folders above it expanded", () => {
    const t = sidebar();
    t.s.filterInput.value = "accueil";
    t.s.filterInput.fire("input");
    t.sb.reveal("Projets/Alpha/Plan.md");
    t.flush();
    expect([t.s.filterInput.value, t.s.filter.active, [...t.s.expanded].sort()]).toEqual(["", false, ["Projets", "Projets/Alpha"]]);
    expect(t.index("Projets/Alpha/Plan.md")).toBeGreaterThan(0);
  });
});

describe("cut row and retargeting in the sidebar (RN-6)", () => {
  it("dims the row of the cut entry until the clipboard changes", () => {
    const t = sidebar();
    const dimmed = () => [...(t.s.sizer.innerHTML as string).matchAll(/class="tree-row[^"]*is-cut[^"]*" data-i="(\d+)"/g)].map((m) => t.s.renderedRows[Number(m[1])].path);
    t.clip({ mode: "cut", path: ROOT + "\\Accueil.md" });
    t.flush();
    expect(dimmed()).toEqual(["Accueil.md"]);
    t.clip({ mode: "cut", path: ROOT + "\\Projets" });
    t.flush();
    expect(dimmed()).toEqual(["Projets"]);
    t.clip({ mode: "copy", path: ROOT + "\\Projets" });
    t.flush();
    expect(dimmed()).toEqual([]);
    t.clip(null);
    t.flush();
    expect(dimmed()).toEqual([]);
  });

  const MOVED = PATHS.map((p) => p.replace(/^Projets\//, "Plans/"));

  for (const listingFirst of [false, true]) {
    it(`keeps a renamed folder open and stores it (${listingFirst ? "listing before" : "listing after"} the answer)`, () => {
      const stored: Record<string, string> = {};
      vi.stubGlobal("localStorage", { getItem: (k: string) => stored[k] ?? null, setItem: (k: string, v: string) => void (stored[k] = v), removeItem: () => undefined });
      const t = sidebar();
      t.sb.reveal("Projets/Alpha/Plan.md");
      t.flush();
      if (listingFirst) t.sb.setTree(tree(MOVED));
      t.sb.retargetPaths("Projets", "Plans");
      if (!listingFirst) t.sb.setTree(tree(MOVED));
      t.flush();
      expect([...t.s.expanded].filter((p) => p.startsWith("Plans")).sort()).toEqual(["Plans", "Plans/Alpha"]);
      expect(JSON.parse(stored["rocksy.tree." + ROOT])).toEqual(["Plans", "Plans/Alpha"]);
      expect(t.index("Plans/Alpha/Plan.md")).toBeGreaterThan(0);
    });
  }
});

describe("rename from the tree (RN-6, RN-12)", () => {
  function renaming(typed: string | null, over: Partial<{ running: boolean; leave: boolean }> = {}) {
    const state = { vaultRoot: ROOT as string | null };
    const sent: [string, string][] = [];
    const toasts: string[] = [];
    let options: NameDialogOptions | null = null;
    const host: RenameHost = {
      get vaultRoot() {
        return state.vaultRoot;
      },
      tree: tree(PATHS),
      fileOps: { running: !!over.running, rename: async (p, n) => void sent.push([p, n]) },
      toast: (m) => toasts.push(m),
    };
    const run = (rel: string, isDir: boolean) =>
      askRename(
        {
          host,
          askName: async (o) => {
            options = o;
            if (typed === null) return false;
            if (o.check(typed) !== null) return false;
            if (over.leave) state.vaultRoot = null;
            await o.submit(typed);
            return true;
          },
        },
        ROOT + "\\" + rel.replace(/\//g, "\\"),
        isDir,
      );
    return { run, sent, toasts, options: () => options! };
  }

  it("edits the stem of a file with its extension beside, and the whole name of a folder", async () => {
    const f = renaming("Bilan");
    await f.run("Projets/Alpha/Plan.md", false);
    expect([f.options().initial, f.options().suffix, f.sent]).toEqual(["Plan", ".md", [[ROOT + "\\Projets\\Alpha\\Plan.md", "Bilan.md"]]]);
    const d = renaming("Beta.v2");
    await d.run("Projets/Alpha", true);
    expect([d.options().initial, d.options().suffix, d.sent]).toEqual(["Alpha", undefined, [[ROOT + "\\Projets\\Alpha", "Beta.v2"]]]);
  });

  it("accepts a case-only change, of a file and of a folder, and refuses a taken name", async () => {
    const f = renaming("ACCUEIL");
    await f.run("Accueil.md", false);
    expect(f.sent).toEqual([[ROOT + "\\Accueil.md", "ACCUEIL.md"]]);
    const d = renaming("PROJETS");
    await d.run("Projets", true);
    expect(d.sent).toEqual([[ROOT + "\\Projets", "PROJETS"]]);
    expect(d.options().check("vide")).not.toBeNull();
  });

  it("sends nothing for an unchanged name, a cancel, a vault left, a missing entry or while an operation runs", async () => {
    for (const [typed, over] of [["Accueil", {}], [null, {}], ["Autre", { leave: true }], ["Autre", { running: true }]] as const) {
      const r = renaming(typed, over);
      await r.run("Accueil.md", false);
      expect(r.sent, String(typed)).toEqual([]);
    }
    const gone = renaming("Autre");
    await gone.run("Absent.md", false);
    expect([gone.sent, gone.toasts.length, gone.options()]).toEqual([[], 1, null]);
  });
});

// ------------------------------------------------------------ actions

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The mock backend, its second vault open and listed, and a host that follows its tree as the application does. */
async function app() {
  const { backend, control } = createMock(new URLSearchParams("tree=40&delay=0&searchdelay=0"));
  const root = (await backend.pickFolder())!;
  await backend.addVault(root);
  const listeners = new Set<() => void>();
  const state = { vaultRoot: root as string | null, tree: null as Tree | null };
  backend.on("tree-updated", (t) => {
    state.tree = t;
    for (const f of [...listeners]) f();
  });
  const listed = new Promise<void>((r) => {
    const off = backend.on("tree-updated", () => (off(), r()));
  });
  await backend.openVault(root);
  await listed;
  const log: string[] = [];
  const host: TreeActionsHost = {
    backend,
    get vaultRoot() {
      return state.vaultRoot;
    },
    get tree() {
      return state.tree;
    },
    toast: (m) => log.push("toast " + m),
    openPath: async (p) => log.push(`open ${p} listed=${state.tree!.entries.some((e) => p.endsWith(e.path.replace(/\//g, "\\")))}`),
    onTreeChange: (cb) => (listeners.add(cb), () => void listeners.delete(cb)),
  };
  let asked: NameDialogOptions | null = null;
  /** What the user does in the dialog: the names typed, one after the other, until one is accepted. */
  const typed: (string | undefined)[] = [];
  const refusals: (string | null)[] = [];
  const entries = treeActions({
    host,
    askName: async (o) => {
      asked = o;
      for (;;) {
        const name = typed.length ? typed.shift() : o.initial;
        if (name === undefined) return false;
        const why = o.check(name) ?? (await o.submit(name));
        refusals.push(why);
        if (why === null) return true;
        if (!typed.length) return false;
      }
    },
    reveal: (rel) => log.push("reveal " + rel),
  });
  const abs = (rel: string) => (rel ? `${root}\\${rel.replace(/\//g, "\\")}` : root);
  const run = async (id: string, rel: string, kind: TargetKind = rel ? "folder" : "root") => {
    await entries.find((e) => e.id === id)!.run({ kind, root, rel, path: abs(rel) });
  };
  return { backend, control, host, state, listeners, log, typed, refusals, run, abs, asked: () => asked! };
}

describe("actions of the menu (EU-2, EU-5)", () => {
  it("creates a note with the default name, then reveals it and opens it once listed", async () => {
    const a = await app();
    await a.run("file.newNote", "Notes");
    expect([a.asked().title, a.asked().initial, a.asked().suffix]).toEqual(["Nouvelle note", "Sans titre", ".md"]);
    expect(a.control.calls.filter((c) => c === "create_note")).toHaveLength(1);
    expect(a.log).toEqual(["reveal Notes/Sans titre.md", `open ${a.abs("Notes/Sans titre.md")} listed=true`]);
    expect(a.listeners.size).toBe(0);
    await a.run("file.newNote", "Notes");
    expect(a.asked().initial).toBe("Sans titre 1");
  });

  it("creates a folder and reveals it, without opening anything", async () => {
    const a = await app();
    await a.run("file.newFolder", "");
    expect([a.asked().title, a.asked().initial, a.asked().suffix]).toEqual(["Nouveau dossier", "Nouveau dossier", undefined]);
    expect(a.log).toEqual(["reveal Nouveau dossier"]);
    setLangForTests("en");
    await a.run("file.newNote", "Nouveau dossier");
    expect(a.asked().initial).toBe("Untitled");
    await a.run("file.newFolder", "");
    expect(a.asked().initial).toBe("New folder");
  });

  it("never sends a refused name", async () => {
    const a = await app();
    a.typed.push("", "a/b", ".caché", "a".repeat(250), "ACCUEIL", undefined);
    // Each refused name is followed by the next one, as a user correcting the field.
    await a.run("file.newNote", "");
    expect(a.refusals.every((r) => r !== null)).toBe(true);
    expect(a.refusals).toHaveLength(5);
    expect(a.control.calls.filter((c) => c === "create_note")).toHaveLength(0);
    expect(a.log).toEqual([]);
  });

  it("keeps the dialog open on `exists` and goes on with the next name", async () => {
    const a = await app();
    const real = a.backend.createNote;
    let first = true;
    a.backend.createNote = async (p, n) => {
      if (first) {
        first = false;
        throw { kind: "conflict", code: "exists", message: "x" } satisfies ApiError;
      }
      return real(p, n);
    };
    a.typed.push("Un", "Deux");
    await a.run("file.newNote", "");
    expect(a.refusals).toEqual(["Ce nom est déjà pris dans ce dossier.", null]);
    expect(a.log[0]).toBe("reveal Deux.md");
  });

  it("shows other errors as a toast chosen on the code, and creates and opens nothing", async () => {
    const a = await app();
    a.control.indexReady = false;
    await a.run("file.newNote", "");
    await a.run("file.copyPath", "");
    a.control.indexReady = true;
    await a.run("file.reveal", "Absent");
    expect(a.log).toEqual([
      "toast La liste des fichiers n'est pas encore à jour : réessayez dans un instant.",
      "toast La liste des fichiers n'est pas encore à jour : réessayez dans un instant.",
      "toast " + fileOpErrorMessage({ kind: "invalid", code: "protected", message: "" }, "reveal"),
    ]);
    expect(a.refusals).toEqual([null]);
  });

  it("chooses the sentence from the code, the kind and the operation, never the message", () => {
    for (const lang of ["fr", "en"] as const) {
      setLangForTests(lang);
      for (const code of ["index_not_ready", "busy", "exists", "protected", "invalid_target"] as const) {
        const say = (message: string) => fileOpErrorMessage({ kind: "invalid", code, message }, "createNote");
        expect(say("one"), code).toBe(say("two"));
      }
      expect(fileOpErrorMessage({ kind: "io", message: "disk {x} $1" }, "createFolder")).toContain("disk {x} $1");
      const gone = (message: string) => fileOpErrorMessage({ kind: "not_found", message }, "copyPath");
      expect(gone("one")).toBe(gone("two"));
    }
  });

  it("copies the absolute or relative path, with a toast, and asks to show the entry", async () => {
    const a = await app();
    await a.run("file.copyPath", "Notes");
    await a.run("file.copyRelativePath", "Notes");
    await a.run("file.reveal", "");
    expect(a.control.copied).toEqual([a.abs("Notes"), "Notes"]);
    expect(a.control.revealed).toEqual([a.abs("")]);
    expect(a.log).toEqual(["toast Chemin copié dans le presse-papiers.", "toast Chemin relatif copié dans le presse-papiers."]);
  });

  it("does nothing when the vault changed under the dialog or before the listing", async () => {
    const a = await app();
    a.state.vaultRoot = "D:\\autre";
    await a.run("file.newNote", "");
    expect(a.control.calls).not.toContain("create_note");
    a.state.vaultRoot = a.abs("");
    const real = a.backend.createNote;
    a.backend.createNote = async (p, n) => {
      const answer = await real(p, n);
      a.state.vaultRoot = null;
      return answer;
    };
    await a.run("file.newNote", "");
    expect(a.log).toEqual([]);
  });

  it("waits for the listing, and gives up after a delay", async () => {
    const a = await app();
    vi.useFakeTimers();
    let got: boolean | undefined;
    void whenListed(a.host, a.abs(""), "Pas encore.md", false, 1000).then((v) => (got = v));
    await vi.advanceTimersByTimeAsync(999);
    expect(got).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect([got, a.listeners.size]).toEqual([false, 0]);
    vi.useRealTimers();
    const later = whenListed(a.host, a.abs(""), "Plus tard.md", false, 1000);
    await a.backend.createNote(a.abs(""), "Plus tard");
    await sleep(0);
    expect(await later).toBe(true);
  });
});
