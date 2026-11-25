// The editable title above a note (docs/specs/link-update.md, H): the rules of title.ts driven with a field without
// DOM, over the real rename sequence of fileops.ts and the mock backend; the wiring of the widget on a minimal
// stand-in for the input. Layout, real keys, focus and scrolling are played by the scenarios `title` and `h-title`.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import raw from "../../testdata/name_cases.json?raw";
import type { Backend } from "../src/backend";
import { DocSync, type SyncDoc, type Timers } from "../src/docsync";
import { createEditorState } from "../src/editor/editor";
import { FileOps, renameProblem, renameProblemText } from "../src/fileops";
import { setLangForTests, t } from "../src/i18n";
import { createMock } from "../src/mock/mock";
import { joinAbs, samePath } from "../src/paths";
import { type TitleShown, Titles, type TitleView, titleBlock, titleOf, titleProblem, type TitleHost } from "../src/title";
import type { BackendEvents, MovePlan, Tree } from "../src/types";

beforeEach(() => setLangForTests("fr"));
afterEach(() => vi.unstubAllGlobals());

const tick = (ms = 40) => new Promise((r) => setTimeout(r, ms));

type Doc = SyncDoc;

function next<K extends keyof BackendEvents>(backend: Backend, event: K): Promise<BackendEvents[K]> {
  return new Promise((resolve) => {
    const off = backend.on(event, (payload) => {
      off();
      resolve(payload);
    });
  });
}

const FILES: Record<string, string> = {
  "Accueil.md": "Voir [[Plan]].\n",
  "Projets/Plan.md": "---\nstatut: brouillon\n---\n# Plan\r\n\r\nVers [[Budget]].\r\n",
  "Projets/Budget.md": "# Budget\n",
};

class FakeView implements TitleView {
  text = "";
  mode: TitleShown["mode"] | null = null;
  why = "";
  reason: string | null = null;
  isAttached = true;
  hasKeyboard = false;
  constructor(public at: () => string) {}
  path = () => this.at();
  attached = () => this.isAttached;
  focused = () => this.hasKeyboard;
  value = () => this.text;
  show(shown: TitleShown) {
    this.mode = shown.mode;
    this.text = shown.text;
    this.why = shown.mode === "plain" ? shown.why : "";
  }
  setReason(reason: string | null) {
    this.reason = reason;
  }
}

async function setup(extra: Record<string, string> = {}) {
  const { backend, control } = createMock(new URLSearchParams("tree=40&delay=0&searchdelay=0"));
  const root = (await backend.pickFolder())!;
  await backend.addVault(root);
  const abs = (rel: string) => joinAbs(root, rel);
  for (const [rel, text] of Object.entries({ ...FILES, ...extra })) control.setFile(abs(rel), text);
  const listing = next(backend, "tree-updated");
  await backend.openVault(root);
  let tree: Tree = await listing;
  const ready = next(backend, "tags-ready");
  await backend.buildTags(root);
  await ready;

  const docs: Doc[] = [];
  /** The active document of the (only) pane. */
  const pane: { active: Doc | null } = { active: null };
  const toasts: string[] = [];
  const focused: string[] = [];
  const plans: MovePlan[] = [];
  const script = { confirm: false, dialog: false, elsewhere: false, onPreview: undefined as undefined | (() => void) };
  const timers: Timers = { set: () => 1, clear: () => undefined };
  const sync = new DocSync<Doc>({ backend, autosave: () => true, textOf: () => null, applyDisk: () => undefined, refresh: () => titles.schedule(), saved: () => undefined, toast: (m) => toasts.push(m) }, timers);
  const ops: FileOps<Doc> = new FileOps<Doc>({
    backend,
    sync,
    vaultRoot: () => root,
    docs: () => docs,
    setLocked: () => undefined,
    retarget: (from, to) => {
      for (const d of docs) if (samePath(d.path, from)) d.path = to;
      titles.schedule();
    },
    reloadQuietly: async (d) => void (await sync.reload(d)),
    toast: (m) => toasts.push(m),
    confirmWarnings: async (plan) => {
      plans.push(plan);
      script.onPreview?.();
      return script.confirm;
    },
    showSkipped: async () => "close",
    askJournal: async () => "later",
    runningChanged: () => titles.schedule(),
  });
  const queue: (() => void)[] = [];
  const host: TitleHost<Doc> = {
    vaultRoot: () => root,
    tree: () => tree,
    docAt: (path) => docs.find((d) => samePath(d.path, path)) ?? null,
    isOpen: (d) => docs.includes(d),
    isShown: (d) => pane.active === d,
    running: () => ops.running,
    rename: (path, name) => ops.rename(path, name),
    toast: (m) => toasts.push(m),
    toastCount: () => toasts.length,
    dialogOpen: () => script.dialog,
    keyboardElsewhere: () => script.elsewhere,
    focusEditor: (d) => focused.push(d.path),
  };
  const titles: Titles<Doc> = new Titles<Doc>(host, (run) => queue.push(run));
  backend.on("tree-updated", (next) => {
    tree = next;
    titles.schedule();
  });
  /** Runs what waited for the end of the event, then lets the backend answer. */
  const run = async () => {
    for (const job of queue.splice(0)) job();
    await tick();
  };
  const open = async (rel: string, extra: Partial<Doc> = {}) => {
    const path = abs(rel);
    const fc = await backend.readFile(path);
    const doc: Doc = { path, name: titleOf(path), kind: "md", loaded: true, readOnly: fc.readOnly, error: null, saveError: null, retries: 0, mtimeMs: fc.mtimeMs, eol: "\n", eolMixed: null, bom: false, dirty: false, saving: null, conflict: null, pendingExternal: null, timer: 0, ...extra };
    docs.push(doc);
    pane.active = doc;
    return doc;
  };
  /** The field the editor draws for `doc`. */
  const mount = (doc: Doc) => {
    const view = new FakeView(() => doc.path);
    const field = titles.mount(view);
    const focus = () => {
      view.hasKeyboard = true;
      field.focus();
    };
    const type = (value: string) => {
      view.text = value;
      field.input();
    };
    /** The keyboard goes elsewhere in the window (or, `false`, the window itself loses it). */
    const leave = (windowFocused = true) => {
      if (windowFocused) view.hasKeyboard = false;
      field.blur(windowFocused);
    };
    return { view, field, focus, type, leave };
  };
  const sent = () => control.calls.filter((c) => c === "plan_move" || c === "apply_plan");
  const text = (rel: string) => control.textOf(abs(rel));
  return { backend, control, root, abs, docs, pane, open, mount, run, ops, host, titles, queue, toasts, focused, plans, script, sent, text, tree: () => tree };
}

describe("title: the rename", () => {
  it("renames the file on Enter, rewrites the links and leaves the note bytes unchanged (TI-1, TI-6)", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Plan.md");
    const f = s.mount(doc);
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Plan"]);
    f.focus();
    f.type("Feuille de route");
    f.field.enter(false);
    expect(f.view.mode).toBe("pending");
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
    expect(s.text("Projets/Feuille de route.md")).toBe(FILES["Projets/Plan.md"]);
    expect(s.text("Projets/Plan.md")).toBeNull();
    expect(s.text("Accueil.md")).toBe("Voir [[Feuille de route]].\n");
    expect(doc.path).toBe(s.abs("Projets/Feuille de route.md"));
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Feuille de route"]);
    // After Enter the keyboard goes back to the editor.
    expect(s.focused).toEqual([doc.path]);
  });

  it("keeps the extension, whatever is typed (TI-6)", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Budget.txt");
    f.field.enter(false);
    await s.run();
    expect(s.text("Projets/Budget.txt.md")).toBe(FILES["Projets/Budget.md"]);
    expect(s.text("Projets/Budget.txt")).toBeNull();
  });

  it("accepts a case-only change", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("budget");
    expect(f.view.reason).toBeNull();
    f.field.enter(false);
    await s.run();
    expect(s.tree().entries.some((e) => e.path === "Projets/budget.md")).toBe(true);
    expect(f.view.text).toBe("budget");
  });

  it("starts on a focus change inside the window, without taking the keyboard back (TI-2)", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Comptes");
    f.leave();
    expect(s.sent()).toEqual([]);
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
    expect(s.text("Projets/Comptes.md")).not.toBeNull();
    expect(s.focused).toEqual([]);
  });

  it("starts nothing when the window loses the keyboard, and keeps the typed value (TI-2)", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Comptes");
    f.leave(false);
    await s.run();
    s.titles.refresh();
    expect(s.sent()).toEqual([]);
    expect(f.view.text).toBe("Comptes");
    // Back in the window: the same edit goes on.
    f.focus();
    f.leave();
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
  });

  it("starts nothing for an unchanged value; Enter then goes to the editor (TI-2)", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.field.enter(false);
    expect(s.focused).toEqual([doc.path]);
    f.focus();
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
    expect(s.toasts).toEqual([]);
  });

  it("Escape restores the name, goes to the editor and starts nothing, even followed by the focus change (TI-2, TI-5)", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Com:ptes");
    f.field.escape(false);
    expect([f.view.text, f.view.reason]).toEqual(["Budget", null]);
    expect(s.focused).toEqual([doc.path]);
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
  });
});

describe("title: validation", () => {
  it("marks a forbidden character while typing; Enter stays in the field, leaving it reverts with a toast (TI-2, TI-5)", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("a/b");
    expect(f.view.reason).toBe(renameProblemText("forbidden_char"));
    f.field.enter(false);
    expect([f.view.text, f.view.reason]).toEqual(["a/b", renameProblemText("forbidden_char")]);
    expect(s.focused).toEqual([]);
    f.type("ab");
    expect(f.view.reason).toBeNull();
    f.type("Plan");
    expect(f.view.reason).toBe(renameProblemText("exists"));
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
    expect([f.view.text, f.view.reason]).toEqual(["Budget", null]);
    expect(s.toasts).toEqual([t("file-ops.titleRefused", { reason: renameProblemText("exists") })]);
  });

  it("gives the verdict of the shared cases, the path length and the folder's names (TI-3)", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const cases = (JSON.parse(raw) as { name: string; kind: string; ok: boolean; reason?: Parameters<typeof renameProblemText>[0] }[]).filter((c) => c.kind === "file");
    expect(cases.length).toBeGreaterThan(20);
    const tree: Tree = { root: "G:\\", fromSnapshot: false, entries: [{ path: "Budget.md", isDir: false }] };
    const short: TitleHost<Doc> = { ...s.host, vaultRoot: () => "G:\\", tree: () => tree };
    const there = { ...doc, path: "G:\\Budget.md" };
    for (const c of cases) expect(titleProblem(short, there, c.name), JSON.stringify(c.name.slice(0, 20))).toBe(c.ok ? null : renameProblemText(c.reason!));
    const room = 259 - s.abs("Projets").length - 1 - ".md".length;
    expect(titleProblem(s.host, doc, "a".repeat(room))).toBeNull();
    expect(titleProblem(s.host, doc, "a".repeat(room + 1))).toBe(renameProblemText("path_too_long"));
    expect(titleProblem(s.host, doc, "PLAN")).toBe(renameProblemText("exists"));
    expect(titleProblem(s.host, doc, "BUDGET")).toBeNull();
    expect(titleProblem(s.host, doc, "Accueil")).toBeNull();
    // The same function as the name dialog.
    expect(renameProblem(s.tree(), "Projets/Budget.md", false, "PLAN")).toBe("exists");
  });
});

describe("title: when it can be edited (TI-4)", () => {
  it("is plain text with the reason for a note that cannot be renamed", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    expect(titleBlock(s.host, doc)).toBeNull();
    expect(titleBlock(s.host, { ...doc, readOnly: true })).toBe("read_only");
    expect(titleBlock(s.host, { ...doc, path: "C:\\ailleurs\\Note.md" })).toBe("outside");
    expect(titleBlock(s.host, { ...doc, path: s.abs("Projets/Absente.md") })).toBe("not_listed");
    expect(titleBlock(s.host, { ...doc, loaded: false })).toBe("not_listed");
    for (const conflict of ["save", "external", "deleted"] as const) expect(titleBlock(s.host, { ...doc, conflict })).toBe("conflict");
    s.ops.running = true;
    expect(titleBlock(s.host, doc)).toBe("busy");
    const f = s.mount(doc);
    expect([f.view.mode, f.view.why]).toEqual(["plain", t("file-ops.errBusy")]);
    // Focus events on a field that cannot be edited start nothing.
    f.focus();
    f.type("Autre");
    f.field.enter(false);
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
    s.ops.running = false;
    await s.run();
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Budget"]);
  });

  it("abandons an edit when the note gets into conflict or an operation starts", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Comptes");
    doc.conflict = "external";
    s.titles.refresh();
    expect([f.view.mode, f.view.text]).toEqual(["plain", "Budget"]);
    expect(s.toasts).toEqual([t("file-ops.titleAbandoned")]);
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
  });

  it("follows a rename made elsewhere, abandoning the edit in progress", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Comptes");
    await s.ops.rename(doc.path, "Tresorerie.md");
    await s.run();
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Tresorerie"]);
    expect(s.toasts).toContain(t("file-ops.titleAbandoned"));
    f.leave();
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
    expect(s.text("Projets/Comptes.md")).toBeNull();
  });
});

describe("title: failures leave the name (TI-5)", () => {
  it("says that a cancelled preview renamed nothing", async () => {
    const s = await setup({ "Notes/Lecture.md": "[lien](../Projets/Budget.md)\n" });
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Comptes");
    f.field.enter(false);
    await s.run();
    expect(s.plans).toHaveLength(1);
    expect(s.sent()).toEqual(["plan_move"]);
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Budget"]);
    expect(s.toasts).toEqual([t("file-ops.titleNotRenamed")]);
    expect(s.focused).toEqual([doc.path]);
  });

  it("shows the current name again after a refused plan", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    vi.spyOn(s.backend, "planMove").mockRejectedValueOnce({ kind: "invalid", code: "index_not_ready", message: "" });
    f.focus();
    f.type("Comptes");
    f.field.enter(false);
    await s.run();
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Budget"]);
    expect(s.toasts).toEqual([t("file-ops.moveIndexNotReady")]);
    expect(s.text("Projets/Budget.md")).not.toBeNull();
  });
});

describe("title: bound to the note it was typed for (TI-8)", () => {
  it("renames the note captured at focus when another one is shown at the focus change", async () => {
    const s = await setup();
    const budget = await s.open("Projets/Budget.md");
    const f = s.mount(budget);
    f.focus();
    f.type("Comptes");
    // Another tab: the editor removes the field, the keyboard leaves it.
    const home = await s.open("Accueil.md");
    const other = s.mount(home);
    f.view.isAttached = false;
    f.leave();
    f.field.destroy(true);
    s.titles.refresh();
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
    expect(budget.path).toBe(s.abs("Projets/Comptes.md"));
    expect(home.path).toBe(s.abs("Accueil.md"));
    expect(other.view.text).toBe("Accueil");
  });

  it.each([
    ["the note was closed", (s: Awaited<ReturnType<typeof setup>>, v: FakeView) => (s.docs.splice(0), (v.isAttached = false))],
    ["the field was scrolled out of the note still shown", (_s: unknown, v: FakeView) => (v.isAttached = false)],
    ["a dialog took the keyboard", (s: Awaited<ReturnType<typeof setup>>) => (s.script.dialog = true)],
  ])("abandons when %s", async (_name, happen) => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Comptes");
    happen(s, f.view);
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
    expect(s.toasts).toEqual([t("file-ops.titleAbandoned")]);
  });

  it("abandons when files opened from outside the window are about to be shown", async () => {
    const s = await setup();
    const budget = await s.open("Projets/Budget.md");
    const f = s.mount(budget);
    f.focus();
    f.type("Comptes");
    // The window lost the keyboard (the file is opened from the file explorer), then takes it back to show the file.
    f.leave(false);
    f.focus();
    s.titles.abandonAll();
    expect([f.view.mode, f.view.text]).toEqual(["edit", "Budget"]);
    expect(s.toasts).toEqual([t("file-ops.titleAbandoned")]);
    // The note opened takes the place of the field, which still had the keyboard.
    await s.open("Accueil.md");
    f.view.isAttached = false;
    f.field.destroy(true);
    f.leave();
    await s.run();
    expect(s.sent()).toEqual([]);
    expect(budget.path).toBe(s.abs("Projets/Budget.md"));
  });

  it("drops an edit left waiting when its field is removed", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Comptes");
    f.leave(false);
    f.view.isAttached = false;
    f.field.destroy(false);
    await s.run();
    expect(s.sent()).toEqual([]);
    expect(s.toasts).toEqual([t("file-ops.titleAbandoned")]);
    expect(s.titles.fields.size).toBe(0);
  });
});

describe("title: the keyboard after Enter (TI-11)", () => {
  it("leaves the keyboard where the user moved it during the rename (TI-11)", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Comptes");
    f.field.enter(false);
    // During the rename the user clicks in the vault search and types there.
    s.script.elsewhere = true;
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
    expect(doc.path).toBe(s.abs("Projets/Comptes.md"));
    expect(s.focused).toEqual([]);
  });
});

describe("title: one rename at most (TI-9)", () => {
  it("sends one plan for Enter, a second Enter, the focus change and the removal of the field", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    const f = s.mount(doc);
    f.focus();
    f.type("Comptes");
    f.field.enter(false);
    f.field.enter(false);
    f.leave();
    // A field drawn again meanwhile is disabled and starts nothing.
    const again = s.mount(doc);
    expect([again.view.mode, again.view.text]).toEqual(["pending", "Comptes"]);
    again.focus();
    again.field.enter(false);
    f.field.destroy(true);
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
  });

  it("sends one plan for a focus change followed by the removal of the field", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("Comptes");
    await s.open("Accueil.md");
    f.leave();
    f.view.isAttached = false;
    f.field.destroy(true);
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
  });
});

describe("title: input method composition (TI-10)", () => {
  it("leaves the Enter and the Escape of a composition to the composition", async () => {
    const s = await setup();
    const f = s.mount(await s.open("Projets/Budget.md"));
    f.focus();
    f.type("ke");
    f.field.enter(true);
    f.field.escape(true);
    expect(f.view.text).toBe("ke");
    expect(s.sent()).toEqual([]);
    expect(s.focused).toEqual([]);
  });

  it("the widget reads isComposing and the key code 229, ignores the editor and reads the window focus", async () => {
    const s = await setup();
    const doc = await s.open("Projets/Budget.md");
    class El {
      value = "";
      textContent = "";
      title = "";
      hidden = false;
      disabled = false;
      isConnected = true;
      className = "";
      classList = { toggle: () => false };
      on: Record<string, (e?: unknown) => void> = {};
      constructor(readonly tag: string) {}
      setAttribute() {}
      append() {}
      addEventListener(type: string, f: (e?: unknown) => void) {
        this.on[type] = f;
      }
    }
    const made: El[] = [];
    let windowFocus = true;
    const fake = { createElement: (tag: string) => (made.push(new El(tag)), made.at(-1)), activeElement: null as unknown, hasFocus: () => windowFocus };
    vi.stubGlobal("document", fake);
    const lp = { epoch: () => 0, isImage: () => false, resolveImage: () => ({ kind: "missing" as const }), linkExists: () => null, openLink: () => undefined, openTag: () => undefined, onUpdate: () => undefined };
    const state = createEditorState(FILES["Projets/Budget.md"], doc.path, { ...lp, titles: s.titles });
    const decorations = state.facet(EditorView.decorations).flatMap((set) => {
      if (typeof set === "function") return [];
      const out: { from: number; widget: any; block: boolean }[] = [];
      for (const it = set.iter(); it.value; it.next()) if (it.value.spec.widget && "titles" in it.value.spec.widget) out.push({ from: it.from, widget: it.value.spec.widget, block: !!it.value.spec.block });
      return out;
    });
    expect(decorations.map((d) => [d.from, d.block])).toEqual([[0, true]]);
    // Nothing of it is in the note (TI-1, TI-7).
    expect(state.doc.toString()).toBe(FILES["Projets/Budget.md"]);
    const widget = decorations[0].widget;
    expect(widget.ignoreEvent()).toBe(true);
    widget.toDOM({ state, requestMeasure: () => undefined });
    const input = made.find((e) => e.tag === "input")!;
    expect(input.value).toBe("Budget");
    const key = (k: string, extra: object = {}) => input.on.keydown({ key: k, isComposing: false, keyCode: 13, preventDefault: () => undefined, stopPropagation: () => undefined, ...extra });
    fake.activeElement = input;
    input.on.focus();
    input.value = "Comptes";
    input.on.input();
    key("Enter", { isComposing: true });
    key("Enter", { keyCode: 229 });
    key("Escape", { isComposing: true });
    windowFocus = false;
    input.on.blur();
    await s.run();
    expect([input.value, s.sent()]).toEqual(["Comptes", []]);
    windowFocus = true;
    key("Enter");
    await s.run();
    expect(s.sent()).toEqual(["plan_move", "apply_plan"]);
  });

  it("is added to Markdown notes only", async () => {
    const s = await setup();
    const lp = { epoch: () => 0, isImage: () => false, resolveImage: () => ({ kind: "missing" as const }), linkExists: () => null, openLink: () => undefined, openTag: () => undefined, onUpdate: () => undefined };
    const count = (path: string) => {
      const state = createEditorState("x\n", path, { ...lp, titles: s.titles });
      let n = 0;
      for (const set of state.facet(EditorView.decorations)) if (typeof set !== "function") for (const it = set.iter(); it.value; it.next()) if (it.value.spec.widget && "titles" in it.value.spec.widget) n++;
      return n;
    };
    expect(count(s.abs("Projets/Budget.md"))).toBe(1);
    expect(count(s.abs("Projets/Autre.markdown"))).toBe(1);
    expect(count(s.abs("Projets/Liste.txt"))).toBe(0);
    expect(titleOf(s.abs("Projets/Autre.markdown"))).toBe("Autre");
  });
});
