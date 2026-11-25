import { APP_SHORTCUTS } from "../src/shortcuts";
// File tree filter (docs/specs/tree-filter.md): the matching and row building of `treefilter.ts`, and the real
// `Sidebar` on a minimal stand-in for the DOM (the tests run under Node). Keys, layout and focus in a real page
// are played by the browser scenario `treefilter` and the real-app scenario `tf-x20`.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Sidebar } from "../src/sidebar";
import { displayName, filterTree, foldName, queryWords } from "../src/treefilter";
import { setLangForTests } from "../src/i18n";
import type { Tree, TreeEntry } from "../src/types";

vi.mock("../src/searchpanel", () => ({ SearchPanel: class { body = { hidden: false }; reset() {} show() {} onIndex() {} } }));
vi.mock("../src/linkspanel", () => ({ LinksPanel: class { body = { hidden: false }; refresh() {} } }));

const SOURCES = import.meta.glob("../src/{app,treefilter,sidebar}.ts", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

let frames: (() => void)[] = [];
let focused: El | null = null;
let stored = new Map<string, string>();
let writes: string[] = [];

class El {
  className = "";
  value = "";
  innerHTML = "";
  textContent = "";
  title = "";
  placeholder = "";
  hidden = false;
  scrollTop = 0;
  clientHeight = 600;
  selected = false;
  dataset: Record<string, string> = {};
  style: Record<string, string> = {};
  classList = { toggle() {}, add() {}, remove() {} };
  children: El[] = [];
  private on: Record<string, ((e: unknown) => void)[]> = {};
  appendChild(c: El) {
    this.children.push(c);
    return c;
  }
  append(...c: El[]) {
    this.children.push(...c);
  }
  addEventListener(type: string, f: (e: unknown) => void) {
    (this.on[type] ??= []).push(f);
  }
  fire(type: string, e: unknown = {}) {
    for (const f of this.on[type] ?? []) f(e);
  }
  focus() {
    focused = this;
  }
  blur() {
    if (focused === this) focused = null;
  }
  select() {
    this.selected = true;
  }
}

const ROOT = "C:\\vaults\\demo";
const file = (path: string): TreeEntry => ({ path, isDir: false });
const dir = (path: string): TreeEntry => ({ path, isDir: true });
const tree = (paths: string[], extra: Partial<Tree> = {}): Tree => ({ root: ROOT, fromSnapshot: false, entries: paths.map((p) => (p.endsWith("/") ? dir(p.slice(0, -1)) : file(p))), ...extra });

const PATHS = [
  "Projets/",
  "Projets/Alpha/",
  "Projets/Alpha/Compte rendu.md",
  "Projets/Alpha/schema.png",
  "Projets/Beta/",
  "Projets/Beta/Plan.md",
  "Réunions/",
  "Réunions/Hebdo.md",
  "Vide/",
  "Accueil.md",
];

function setup(paths = PATHS) {
  const calls: string[] = [];
  const app = {
    tree: null as Tree | null,
    vaultRoot: ROOT as string | null,
    vaults: [],
    metrics: {} as Record<string, number>,
    tagsProgress: null,
    sidebarTab: "files",
    doc: null as { path: string; kind: string } | null,
    activeDoc() {
      return this.doc;
    },
    openPath: vi.fn(async (_p: string) => null),
    focused: { focusEditor: vi.fn() },
    chooseVault: () => undefined,
    backend: new Proxy({}, { get: (_t, k) => (calls.push(String(k)), () => Promise.resolve(null)) }),
  };
  const host = new El();
  const sb = new Sidebar(host as unknown as HTMLElement, app as never);
  const s = sb as any;
  const input: El = s.filterInput;
  sb.setTree(tree(paths));
  const flush = () => {
    for (const f of frames.splice(0)) f();
  };
  flush();
  return {
    app,
    sb,
    s,
    input,
    calls,
    flush,
    type(q: string) {
      input.value = q;
      input.fire("input");
      flush();
    },
    key(key: string, more: object = {}) {
      input.fire("keydown", { key, preventDefault() {}, ...more });
      flush();
    },
    click(path: string) {
      const i = s.rows.findIndex((r: { path: string }) => r.path === path);
      expect(i, "row " + path).toBeGreaterThanOrEqual(0);
      s.treeEl.fire("click", { target: { closest: () => ({ dataset: { i: String(i) } }) } });
      flush();
    },
    activate(rel: string) {
      app.doc = { path: ROOT + "\\" + rel.replace(/\//g, "\\"), kind: "md" };
      sb.onActiveDoc();
      flush();
    },
    rows: (): string[] => s.rows.map((r: { path: string }) => r.path),
    html: (): string => s.sizer.innerHTML,
    foot: (): string => s.treeFoot.innerHTML,
    expanded: (): string[] => [...s.expanded].sort() as string[],
  };
}

beforeEach(() => {
  setLangForTests("fr");
  frames = [];
  focused = null;
  stored = new Map();
  writes = [];
  vi.stubGlobal("document", { createElement: () => new El(), getElementById: () => null });
  vi.stubGlobal("ResizeObserver", class { observe() {} });
  vi.stubGlobal("requestAnimationFrame", (f: () => void) => frames.push(f));
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => stored.get(k) ?? null,
    setItem: (k: string, v: string) => (writes.push(k), stored.set(k, v)),
  });
});

describe("matching", () => {
  const names = (list: string[], q: string) => {
    const nodes = list.map((name) => ({ path: name, name, children: null }));
    return filterTree<{ path: string; name: string; children: null }>(nodes, queryWords(q)).rows.map((n) => n.name);
  };

  it("ignores case, composed and decomposed accents and the ligatures, with substring words in AND (TF-4)", () => {
    const list = ["Réunion d'équipe.md", "RE\u0301UNION annuelle.md", "Œuvre complète.md", "oeuvre.md", "Ex Æquo.md", "Plan.md"];
    expect(names(list, "reunion")).toEqual(list.slice(0, 2));
    expect(names(list, "Re\u0301uni")).toEqual(list.slice(0, 2));
    expect(names(list, "ÉQUIPE  réu")).toEqual([list[0]]);
    expect(names(list, "oeuv")).toEqual([list[2], list[3]]);
    expect(names(list, "œuv")).toEqual([list[2], list[3]]);
    expect(names(list, "aequo ex")).toEqual([list[4]]);
    expect(names(list, "æquo")).toEqual([list[4]]);
    // Substring, not subsequence; every word in the same name.
    expect(names(list, "pn")).toEqual([]);
    expect(names(list, "plan réunion")).toEqual([]);
    expect(queryWords("   ")).toEqual([]);
    expect(foldName("E\u0301")).toBe("e");
  });

  it("matches the displayed name only: no .md extension, other extensions kept, no path (TF-4)", () => {
    expect(displayName("Note.md")).toBe("Note");
    expect(displayName("Note.MD")).toBe("Note");
    expect(displayName("Note.markdown")).toBe("Note.markdown");
    expect(displayName(".md")).toBe(".md");
    expect(names(["Note.md", "Carte.canvas", "photo.png"], "md")).toEqual([]);
    expect(names(["Note.md", "Carte.canvas", "photo.png"], ".canvas")).toEqual(["Carte.canvas"]);
    const v = setup();
    v.type("projets");
    expect(v.rows()).toEqual(["Projets"]);
    v.type("alpha/compte");
    expect(v.rows()).toEqual([]);
  });
});

describe("rows", () => {
  it("lists every match, also under collapsed folders, in tree order (TF-2)", () => {
    const v = setup();
    expect(v.rows()).toEqual(["Projets", "Réunions", "Vide", "Accueil.md"]);
    v.type("e");
    const expected = PATHS.map((p) => p.replace(/\/$/, "")).filter((p) => foldName(displayName(p.slice(p.lastIndexOf("/") + 1))).includes("e"));
    for (const p of expected) expect(v.rows()).toContain(p);
    expect(v.foot()).toContain(`<span class="tree-count">${expected.length} résultats</span>`);
    expect(v.foot()).toContain("5 fichiers");
  });

  it("lists each ancestor once before its matches and nothing else, except under a folder the user opens (TF-3)", () => {
    const v = setup();
    v.type("a");
    // "Alpha" matches and has a matching descendant ("schema"): open, and "Compte rendu" is not listed.
    expect(v.rows()).toEqual(["Projets", "Projets/Alpha", "Projets/Alpha/schema.png", "Projets/Beta", "Projets/Beta/Plan.md", "Accueil.md"]);
    expect(new Set(v.rows()).size).toBe(v.rows().length);
    // A matching folder without a matching descendant is closed; opening it shows all its children.
    v.type("beta");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta"]);
    expect(v.foot()).toContain("1 résultat</span>");
    v.click("Projets/Beta");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta", "Projets/Beta/Plan.md"]);
    v.click("Projets/Beta");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta"]);
    // An ancestor can be closed, and reopened it shows its matching descendants again.
    v.click("Projets");
    expect(v.rows()).toEqual(["Projets"]);
    expect(v.foot()).toContain("1 résultat</span>");
    v.click("Projets");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta"]);
    // Folders opened under an opened folder show their children too.
    v.type("projets");
    v.click("Projets");
    expect(v.rows()).toEqual(["Projets", "Projets/Alpha", "Projets/Beta"]);
    v.click("Projets/Alpha");
    expect(v.rows()).toEqual(["Projets", "Projets/Alpha", "Projets/Alpha/Compte rendu.md", "Projets/Alpha/schema.png", "Projets/Beta"]);
    expect(v.html().match(/is-open/g)).toHaveLength(2);
    // A new query starts again from its matches.
    v.type("beta");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta"]);
  });

  it("stays virtualised on a large result (TF-9)", () => {
    const many = Array.from({ length: 19000 }, (_, i) => `D${i % 40}/note ${i}.md`);
    const v = setup(many);
    v.type("note");
    expect(v.rows()).toHaveLength(19040);
    const inDom = v.html().split('class="tree-row').length - 1;
    expect(inDom).toBeGreaterThan(10);
    expect(inDom).toBeLessThan(80);
    expect(v.app.metrics.treeRowsInDom).toBe(inDom);
  });

  it("folds each name at most once per tree and adds nothing to tree loading with an empty filter (TF-10)", () => {
    const spy = vi.spyOn(String.prototype, "normalize");
    try {
      const v = setup();
      expect(spy.mock.calls.length).toBe(0);
      v.type("a");
      expect(spy.mock.calls.length).toBe(PATHS.length + 1);
      spy.mockClear();
      v.type("al");
      v.type("alp ha");
      v.type("");
      v.type("z");
      expect(spy.mock.calls.length).toBe(4);
      spy.mockClear();
      v.type("");
      v.sb.setTree(tree([...PATHS, "Nouveau.md"]));
      expect(spy.mock.calls.length).toBe(0);
    } finally {
      spy.mockRestore();
    }
  });

  it("shows the empty-result message and no row (TF-12)", () => {
    const v = setup();
    v.type("introuvable");
    expect(v.rows()).toEqual([]);
    expect(v.html()).toBe('<div class="tree-empty">Aucun fichier ni dossier ne correspond</div>');
    expect(v.foot()).toContain("0 résultat</span>");
    v.type("");
    expect(v.html()).not.toContain("tree-empty");
    expect(v.foot()).not.toContain("tree-count");
  });

  it("escapes names in rows and attributes and never inserts the query as markup (TF-13)", () => {
    const v = setup(['<img src=x> & "q".md', 'a"<b>/x.md']);
    v.type("<img");
    expect(v.html()).toContain("&lt;img src=x&gt; &amp; &quot;q&quot;");
    expect(v.html()).not.toContain("<img");
    v.type('a"<b>');
    expect(v.html()).toContain("a&quot;&lt;b&gt;");
    expect(v.html()).not.toContain("<b>");
    v.type("<script>zz");
    expect(v.html() + v.foot()).not.toContain("script");
  });
});

describe("folder state and lifetime", () => {
  const KEY = "rocksy.tree." + ROOT;

  it("changes neither the expanded set nor its stored value while filtering (TF-5)", () => {
    const v = setup();
    v.click("Réunions");
    const before = stored.get(KEY);
    writes = [];
    v.type("projets");
    v.click("Projets");
    v.click("Projets/Beta");
    v.click("Projets/Beta/Plan.md");
    v.activate("Projets/Beta/Plan.md");
    v.sb.setTree(tree([...PATHS, "Projets/Beta/Autre.md"]));
    v.flush();
    expect(v.expanded()).toEqual(["Réunions"]);
    expect(stored.get(KEY)).toBe(before);
    expect(writes).toEqual([]);
    // The active file is highlighted when it is listed, and adds no row otherwise.
    expect(v.html()).toContain("is-active");
    const rows = v.rows();
    v.activate("Réunions/Hebdo.md");
    expect(v.rows()).toEqual(rows);
    expect(v.html()).not.toContain("is-active");
    expect(writes).toEqual([]);
  });

  it("restores the folder state and the scroll position once cleared, then reveals the active file (TF-6)", () => {
    const v = setup();
    v.click("Réunions");
    const unfiltered = v.rows();
    v.s.treeEl.scrollTop = 12;
    v.type("plan");
    expect(v.s.treeEl.scrollTop).toBe(0);
    v.activate("Projets/Beta/Plan.md");
    v.activate("Accueil.md");
    v.type("  ");
    // The file opened during the filter and left since expands nothing.
    expect(v.rows()).toEqual(unfiltered);
    expect(v.expanded()).toEqual(["Réunions"]);
    v.type("plan");
    v.activate("Projets/Beta/Plan.md");
    v.type("");
    expect(v.expanded()).toEqual(["Projets", "Projets/Beta", "Réunions"]);
    expect(JSON.parse(stored.get(KEY)!).sort()).toEqual(["Projets", "Projets/Beta", "Réunions"]);
    expect(v.rows()).toContain("Projets/Beta/Plan.md");
  });

  it("reapplies the query to a new tree; a same-paths update only refreshes the footer (TF-7)", () => {
    const v = setup();
    v.type("plan");
    v.s.treeEl.scrollTop = 40;
    const rows = v.s.rows;
    const html = v.html();
    v.sb.setTree(tree(PATHS, { fromSnapshot: true }), true);
    v.flush();
    expect(v.s.rows).toBe(rows);
    expect(v.html()).toBe(html);
    expect(v.s.treeEl.scrollTop).toBe(40);
    expect(v.foot()).toContain("instantané");
    expect(v.foot()).toContain("1 résultat</span>");
    v.sb.setTree(tree([...PATHS, "Vide/Plan B.md"]));
    v.flush();
    expect(v.input.value).toBe("plan");
    expect(v.rows()).toEqual(["Projets", "Projets/Beta", "Projets/Beta/Plan.md", "Vide", "Vide/Plan B.md"]);
    expect(v.foot()).toContain("2 résultats");
  });

  it("filters a snapshot tree and applies the query to the checked tree (TF-8)", () => {
    const v = setup([]);
    v.sb.setTree(tree(PATHS, { fromSnapshot: true }));
    v.type("hebdo");
    expect(v.rows()).toEqual(["Réunions", "Réunions/Hebdo.md"]);
    expect(v.foot()).toContain("instantané");
    v.sb.setTree(tree([...PATHS, "Hebdo 2.md"]));
    v.flush();
    expect(v.rows()).toEqual(["Réunions", "Réunions/Hebdo.md", "Hebdo 2.md"]);
  });

  it("calls no backend command and stores nothing while typing and opening folders (TF-1)", () => {
    const v = setup();
    writes = [];
    for (const q of ["p", "pr", "projets", "beta", "zzz", ""]) v.type(q);
    v.type("beta");
    v.click("Projets/Beta");
    v.key("Escape");
    expect(v.calls).toEqual([]);
    expect(v.app.openPath).not.toHaveBeenCalled();
    expect(writes).toEqual([]);
    expect(SOURCES["../src/treefilter.ts"].replace(/^\s*\/\/.*$/gm, "")).not.toMatch(/backend|invoke|localStorage|document\./);
  });

  it("forgets the query and the temporary folders when the vault changes, and never filters the old tree (TF-14)", () => {
    const v = setup();
    v.type("beta");
    v.click("Projets/Beta");
    v.app.vaultRoot = "C:\\vaults\\other";
    v.sb.resetFilter();
    v.flush();
    expect(v.input.value).toBe("");
    // The new tree has not arrived: a query typed now lists nothing of the old one.
    v.type("beta");
    expect(v.rows()).toEqual([]);
    expect(v.html()).toBe("");
    expect(v.foot()).not.toContain("tree-count");
    v.key("Enter");
    expect(v.app.openPath).not.toHaveBeenCalled();
    v.sb.setTree({ ...tree(["Projets/", "Projets/Beta/", "Projets/Beta/Neuf.md"]), root: "C:\\vaults\\other" });
    v.flush();
    expect(v.rows()).toEqual(["Projets", "Projets/Beta"]);
    // Closing the vault clears the field too.
    v.app.vaultRoot = null;
    v.sb.setTree(null);
    expect(v.input.value).toBe("");
    expect(v.rows()).toEqual([]);
    const app = SOURCES["../src/app.ts"];
    const open = app.slice(app.indexOf("async openVault("), app.indexOf("closeVault(): void"));
    expect(open.indexOf("resetFilter()")).toBeGreaterThan(0);
    expect(open.indexOf("resetFilter()")).toBeLessThan(open.indexOf("await "));
  });
});

describe("keyboard", () => {
  it("opens the first matching file with Enter and clears then leaves the field with Escape (TF-11)", () => {
    const v = setup();
    v.sb.focusFilter();
    expect(focused).toBe(v.input);
    expect(v.input.selected).toBe(true);
    v.key("Enter");
    expect(v.app.openPath).not.toHaveBeenCalled();
    v.type("a");
    v.key("Enter", { isComposing: true });
    expect(v.app.openPath).not.toHaveBeenCalled();
    v.key("Enter");
    expect(v.app.openPath).toHaveBeenLastCalledWith(ROOT + "\\Projets\\Alpha\\schema.png");
    // The first match stays the first one when its folder is closed.
    v.click("Projets");
    v.key("Enter");
    expect(v.app.openPath).toHaveBeenCalledTimes(2);
    v.type("beta");
    v.key("Enter");
    expect(v.app.openPath).toHaveBeenCalledTimes(2);
    v.key("Escape");
    expect(v.input.value).toBe("");
    expect(v.rows()).toEqual(["Projets", "Réunions", "Vide", "Accueil.md"]);
    expect(v.app.focused.focusEditor).not.toHaveBeenCalled();
    v.key("Escape");
    expect(v.app.focused.focusEditor).toHaveBeenCalledTimes(1);
    expect(focused).toBe(null);
  });

  it("binds Ctrl+Shift+H with exact modifiers, as a palette command that does nothing under a dialog (TF-11)", () => {
    const app = SOURCES["../src/app.ts"];
    expect(APP_SHORTCUTS.find((s) => s.id === "view.treeFilter")?.keys).toBe("Mod-Shift-h");
    expect(app).toMatch(/c\("view\.treeFilter", t\("tree-filter\.command"\), /);
    expect(app).toMatch(/async showTreeFilter\(\)[^{]*\{\s*if \(this\.pickerOpen \|\| dialogOpen\(\)\) return;/);
    const onKey = app.slice(app.indexOf("private onKey("));
    expect(onKey.indexOf("if (dialogOpen()) return;")).toBeLessThan(onKey.indexOf("matchShortcut(e, "));
    expect(onKey).toContain("matchShortcut(e, ");
  });
});
