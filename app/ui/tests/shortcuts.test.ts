// List of keyboard shortcuts (docs/specs/keyboard-shortcuts.md): declarations, matching, content of the list.
import { afterEach, describe, expect, it } from "vitest";
import ts from "typescript";
import { completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, historyKeymap } from "@codemirror/commands";
import { openSearchPanel, searchKeymap } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import { type KeyBinding, keymap } from "@codemirror/view";
import { createEditorState, type EditorHost, ROCKSY_EDITOR_KEYS } from "../src/editor/editor";
import { extras } from "../src/editor/extras";
import { dialogOpen, holdModal } from "../src/dialog";
import { catalogues, setLangForTests, t } from "../src/i18n";
import { APP_SHORTCUTS, BLOCKED_KEYS, declaredKeys, type KeyPress, keysText, matchShortcut, pressed, shortcutText } from "../src/shortcuts";
import { FIELD_KEYS, type Group, LIBRARY_KEYS, shortcutGroups, shortcutsHtml, windowsKeys } from "../src/shortcutsview";

const SOURCES = import.meta.glob("../src/**/*.ts", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const source = (name: string) => {
  const code = SOURCES["../src/" + name];
  if (code === undefined) throw new Error("no source " + name);
  return code;
};

/** The commands the application declares, read from `buildCommands`. */
const COMMAND_IDS = [...source("app.ts").matchAll(/\bc\("([\w.-]+)",/g)].map((m) => m[1]);
const COMMANDS = COMMAND_IDS.map((id) => ({ id, title: "title of " + id }));
const has = (id: string) => COMMAND_IDS.includes(id);

/** `press("Mod-Shift-f")`: the event of a combination, Ctrl for `Mod`. */
function press(keys: string, over: Partial<KeyPress> = {}): KeyPress {
  const parts = keys.split("-");
  const key = parts.pop()!;
  return { key, ctrlKey: parts.includes("Mod") || parts.includes("Ctrl"), metaKey: false, shiftKey: parts.includes("Shift"), altKey: parts.includes("Alt"), ...over };
}

const rows = (groups: Group[]) => groups.flatMap((g) => g.sections.flatMap((s) => s.rows));
/** The keys a keymap binds on Windows, `shift` variants included. */
const windows = (map: readonly KeyBinding[]) =>
  map.flatMap((b) => {
    const key = b.win ?? b.key;
    return key ? [...(b.run || b.any ? [key] : []), ...(b.shift ? ["Shift-" + key] : [])] : [];
  });
/** One spelling per combination: CodeMirror writes both `Mod-Shift-k` and `Shift-Mod-k`. */
const norm = (keys: string) => {
  const parts = keys.split("-");
  const key = parts.pop()!;
  return [...parts.sort(), key].join("-");
};

const host = { onUpdate: () => undefined } as unknown as EditorHost;
const installed = () => {
  const state = createEditorState("", "a.md", host);
  const withExtras = EditorState.create({ extensions: [extras({ completeFiles: () => [], completeTags: async () => [] })] });
  return [...state.facet(keymap), ...withExtras.facet(keymap)];
};

afterEach(() => setLangForTests("fr"));

describe("application shortcuts", () => {
  it("run on their exact modifiers only (KS-6)", () => {
    const run = (e: KeyPress) => matchShortcut(e, has)?.id ?? null;
    const expected: [string, string][] = [
      ["Mod-p", "palette"],
      ["Mod-o", "file.quickopen"],
      ["Mod-s", "file.save"],
      ["Mod-Tab", "tab.next"],
      ["Mod-Shift-Tab", "tab.previous"],
      ["Mod-w", "tab.close"],
      ["Mod-\\", "pane.split"],
      ["Mod-e", "view.preview"],
      ["Mod-Shift-f", "view.search"],
    ];
    for (const [keys, id] of expected) {
      expect(run(press(keys)), keys).toBe(id);
      // The Meta key stands for Ctrl; both together, Alt (AltGr) or a changed Shift do not trigger.
      expect(run(press(keys, { ctrlKey: false, metaKey: true })), keys).toBe(id);
      expect(run(press(keys, { metaKey: true })), keys).toBeNull();
      expect(run(press(keys, { altKey: true })), keys).toBeNull();
      expect(run(press(keys, { ctrlKey: false })), keys).toBeNull();
      const flipped = run(press(keys, { shiftKey: !keys.includes("Shift") }));
      expect(flipped, keys).toBe(keys === "Mod-Tab" ? "tab.previous" : keys === "Mod-Shift-Tab" ? "tab.next" : null);
    }
    // A real keyboard gives the upper-case letter with Shift.
    expect(run(press("Mod-Shift-f", { key: "F" }))).toBe("view.search");
    // Caps Lock gives an upper-case letter without Shift.
    expect(run(press("Mod-s", { key: "S" }))).toBe("file.save");
    for (const keys of ["Mod-Shift-e", "Mod-Shift-s", "Mod-Shift-o", "Mod-Shift-w", "Mod-Shift-p", "Mod-Shift-\\", "Mod-f"]) expect(run(press(keys)), keys).toBeNull();
    expect(BLOCKED_KEYS.some((k) => pressed(press("Mod-Shift-p", { key: "P" }), k))).toBe(true);
    for (const s of APP_SHORTCUTS) for (const k of BLOCKED_KEYS) expect(pressed(press(s.keys), k)).toBe(false);
  });

  it("declare each combination and each id once, for an existing command or a labelled action (KS-4)", () => {
    const ids = APP_SHORTCUTS.map((s) => s.id);
    const combos = APP_SHORTCUTS.map((s) => norm(s.keys));
    expect(new Set(ids).size).toBe(ids.length);
    expect(new Set(combos).size).toBe(combos.length);
    /** Declared ahead of their feature. */
    const later: Record<string, string> = { "view.treeFilter": "tree-filter.", "view.rightPanel": "right-panel." };
    for (const s of APP_SHORTCUTS) {
      expect(s.keys, s.id).toMatch(/^Mod-(Shift-)?([a-z\\]|Tab)$/);
      if (!s.label && !later[s.id]) expect(COMMAND_IDS, s.id).toContain(s.id);
    }
    // Once a feature has strings, its command must carry the declared id, or its shortcut would stay inert.
    for (const [id, prefix] of Object.entries(later)) {
      if (Object.keys(catalogues.fr).some((k) => k.startsWith(prefix))) expect(COMMAND_IDS, `declare the command of ${prefix}* as ${id}`).toContain(id);
    }
  });

  it("leave a shortcut inert and unlisted until its command exists, one declaration being enough (KS-3)", () => {
    for (const [keys, id] of [
      ["Mod-Shift-h", "view.treeFilter"],
      ["Mod-Shift-b", "view.rightPanel"],
    ]) {
      expect(declaredKeys(id)).toBe(keys);
      expect(matchShortcut(press(keys), () => false)).toBeNull();
      expect(matchShortcut(press(keys), (c) => c === id)?.id).toBe(id);
      const without = rows(shortcutGroups([]));
      expect(without.some((r) => r.keys.includes(keys))).toBe(false);
      const with_ = shortcutGroups([{ id, title: "Feature" }]);
      expect(with_[0].sections[0].rows).toContainEqual({ keys: [keys], label: "Feature" });
    }
    expect(shortcutGroups([])[2].sections.map((s) => s.title)).not.toContain(t("shortcuts.treeFilter"));
    expect(shortcutGroups([{ id: "view.treeFilter", title: "x" }])[2].sections.map((s) => s.title)).toContain(t("shortcuts.treeFilter"));
  });

  it("are the only shortcut tests of the application: handler, palette, tooltips and welcome screen read them (KS-4)", () => {
    const app = source("app.ts");
    const onKey = app.slice(app.indexOf("  private onKey("), app.indexOf("  private async showShortcuts("));
    expect(onKey).toContain("matchShortcut(e,");
    expect(onKey).not.toMatch(/k === |toLowerCase|shiftKey/);
    expect(app).toContain("detail: shortcutText(c.id)");
    for (const [path, code] of Object.entries(SOURCES)) if (!path.includes("/i18n/")) expect(code, path).not.toMatch(/["'`>]Ctrl\+|<kbd>Ctrl/);
    for (const code of ["fr", "en"] as const) {
      for (const [key, entry] of Object.entries(catalogues[code])) expect(JSON.stringify(entry), key).not.toMatch(/(Ctrl|Maj|Shift)\+/);
    }
    for (const call of ['shortcutText("view.search")', 'shortcutText("file.quickopen")', 'shortcutText("palette")', 'shortcutText("view.preview")']) expect(app).toContain(call);
  });
});

describe("the list", () => {
  it("is a palette command without a shortcut (KS-1)", () => {
    expect(source("app.ts")).toContain('c("view.shortcuts", t("shortcuts.cmd"), () => void this.showShortcuts());');
    expect(declaredKeys("view.shortcuts")).toBe("");
    expect(t("shortcuts.cmd")).toBe("Raccourcis clavier");
    setLangForTests("en");
    expect(t("shortcuts.cmd")).toBe("Keyboard shortcuts");
  });

  it("has the three groups, a label on every row and at least one combination (KS-3)", () => {
    const groups = shortcutGroups(COMMANDS);
    expect(groups.map((g) => g.title)).toEqual(["Application", "Éditeur", "Listes, champs et dialogues"]);
    for (const r of rows(groups)) {
      expect(r.label.length, JSON.stringify(r)).toBeGreaterThan(0);
      expect(r.keys.length, r.label).toBeGreaterThan(0);
    }
    // Application group: the declarations of existing commands and actions, editor-handled ones excepted.
    const wanted = APP_SHORTCUTS.filter((s) => !s.editor && (s.label || has(s.id))).map((s) => s.keys);
    expect(groups[0].sections[0].rows.map((r) => r.keys).flat()).toEqual(wanted);
    expect(wanted).toEqual(expect.arrayContaining(["Mod-p", "Mod-Shift-Tab"]));
  });

  it("builds the editor keymap from the Rocksy declarations and lists each of them (KS-3, KS-4)", () => {
    const own = shortcutGroups(COMMANDS)[1].sections[0].rows;
    const declared = ROCKSY_EDITOR_KEYS.flatMap((b) => [b.key, ...(b.shift ? ["Shift-" + b.key] : [])]);
    expect(own.flatMap((r) => r.keys)).toEqual(declared);
    // The first keymap of an editor state is the high-precedence Rocksy one.
    const first = createEditorState("", "a.md", host).facet(keymap)[0];
    expect(first.map((b) => [b.key, b.run, b.shift])).toEqual(ROCKSY_EDITOR_KEYS.map((b) => [b.key, b.run, b.shift?.run]));
  });

  it("installs no keymap it does not know of (KS-3)", () => {
    const known = new Set<KeyBinding>([...defaultKeymap, ...historyKeymap, ...searchKeymap, ...completionKeymap]);
    const own = new Set(ROCKSY_EDITOR_KEYS.map((b) => b.run));
    const all = installed().flat();
    for (const b of all) expect(known.has(b) || (!!b.run && own.has(b.run)), `unlisted binding ${b.key}`).toBe(true);
    for (const b of known) expect(all, `declared but not installed: ${b.key}`).toContain(b);
  });

  it("lists library rows that are installed and not hidden, and every other binding is omitted on purpose (KS-3)", () => {
    /** Installed, deliberately not listed: cursor, selection extension, deletion and secondary bindings. */
    const omitted: Record<string, string> = {
      "shortcuts.history": "Mod-u Alt-u",
      "shortcuts.noteSearch": "",
      "shortcuts.suggestions": "ArrowDown ArrowUp PageDown PageUp",
      "shortcuts.lines": [
        "Alt-ArrowLeft Shift-Alt-ArrowLeft Alt-ArrowRight Shift-Alt-ArrowRight",
        "Mod-Alt-ArrowUp Mod-Alt-ArrowDown Escape Alt-l Mod-i Mod-[ Mod-] Mod-Alt-\\ Shift-Mod-\\ Mod-/ Alt-A Ctrl-m",
        "ArrowLeft Shift-ArrowLeft Mod-ArrowLeft Shift-Mod-ArrowLeft ArrowRight Shift-ArrowRight Mod-ArrowRight Shift-Mod-ArrowRight",
        "ArrowUp Shift-ArrowUp ArrowDown Shift-ArrowDown PageUp Shift-PageUp PageDown Shift-PageDown",
        "Home Shift-Home Mod-Home Shift-Mod-Home End Shift-End Mod-End Shift-Mod-End",
        "Enter Shift-Enter Backspace Shift-Backspace Delete Mod-Backspace Mod-Delete",
      ].join(" "),
    };
    const hidden = new Set([...APP_SHORTCUTS.filter((s) => !s.editor).map((s) => norm(s.keys)), ...ROCKSY_EDITOR_KEYS.map((b) => norm(b.key))]);
    const sections = shortcutGroups(COMMANDS)[1].sections.slice(1);
    expect(sections).toHaveLength(LIBRARY_KEYS.length);
    LIBRARY_KEYS.forEach((s, i) => {
      for (const [label, command] of s.rows) expect(windowsKeys(s.keymap, command).length, `no binding for ${label}`).toBeGreaterThan(0);
      const listed = sections[i].rows.flatMap((r) => r.keys);
      const left = omitted[s.title].split(" ").filter(Boolean);
      expect([...listed, ...left].sort(), s.title).toEqual(windows(s.keymap).sort());
      // The suggestion keys have precedence over the editor while the list of suggestions is open.
      if (s.title !== "shortcuts.suggestions") for (const k of listed) expect(hidden.has(norm(k)), `${k} is taken`).toBe(false);
    });
    // Ctrl+F is declared for the palette and handled by the search keymap: the two must agree.
    expect(windowsKeys(searchKeymap, openSearchPanel)).toEqual([declaredKeys("edit.find")]);
    expect(APP_SHORTCUTS.find((s) => s.id === "edit.find")?.editor).toBe(true);
  });

  it("matches the keys that pickers, panels and dialogs test in their handlers, both ways (KS-3)", () => {
    const tested = (code: string) => {
      const found = new Set<string>();
      const file = ts.createSourceFile("x.ts", code, ts.ScriptTarget.Latest, true);
      const go = (n: ts.Node) => {
        if (ts.isBinaryExpression(n) && ts.isPropertyAccessExpression(n.left) && n.left.name.text === "key" && ts.isStringLiteral(n.right) && /Equals/.test(ts.SyntaxKind[n.operatorToken.kind])) found.add(n.right.text);
        ts.forEachChild(n, go);
      };
      go(file);
      return [...found].sort();
    };
    const sections = FIELD_KEYS.filter((s) => !s.command || has(s.command));
    for (const name of new Set(FIELD_KEYS.map((s) => s.file))) {
      const listed = sections.filter((s) => s.file === name).flatMap((s) => s.rows.flatMap(([, keys]) => keys.map((k) => k.split("-").pop()!)));
      expect(tested(source(name)), name).toEqual([...new Set(listed)].sort());
    }
    // A new source that tests keys must be given its rows (app.ts: typing latency probe; the view: its own closing).
    const others = new Set(["app.ts", "shortcutsview.ts", ...FIELD_KEYS.map((s) => s.file)]);
    for (const [path, code] of Object.entries(SOURCES)) {
      const name = path.replace("../src/", "");
      if (!others.has(name)) expect(tested(code), `keys of ${name} are not listed`).toEqual([]);
    }
  });

  it("follows the active language, key names included (KS-5)", () => {
    expect(shortcutText("view.search")).toBe("Ctrl+Maj+F");
    expect(keysText("Shift-Mod-k")).toBe("Ctrl+Maj+K");
    expect(keysText("Escape")).toBe("Échap");
    expect(keysText("Alt-ArrowUp")).toBe("Alt+↑");
    expect(keysText("Ctrl-Space")).toBe("Ctrl+Espace");
    expect(shortcutText("view.shortcuts")).toBe("");
    const french = shortcutsHtml(shortcutGroups(COMMANDS));
    expect(french).toContain("<kbd>Entrée</kbd>");
    setLangForTests("en");
    expect(shortcutText("view.search")).toBe("Ctrl+Shift+F");
    expect(keysText("Enter")).toBe("Enter");
    const english = shortcutsHtml(shortcutGroups(COMMANDS));
    expect(english).toContain("<kbd>Esc</kbd>");
    expect(english).not.toMatch(/Entrée|Échap|Maj|[àâçéèêîôûœ]/);
  });

  it("escapes what it shows and offers nothing to run (KS-2)", () => {
    const html = shortcutsHtml(shortcutGroups([{ id: "file.save", title: '<img src=x> "&' }]));
    expect(html).toContain("&lt;img src=x&gt; &quot;&amp;");
    expect(html).not.toMatch(/<img|<button|<a |data-cmd|style=/);
  });

  it("suspends application shortcuts while a modal view holds them (KS-2)", () => {
    expect(dialogOpen()).toBe(false);
    const release = holdModal();
    expect(dialogOpen()).toBe(true);
    release();
    expect(dialogOpen()).toBe(false);
  });

  it("is loaded on demand, calls no backend and stores nothing (KS-7)", () => {
    for (const [path, code] of Object.entries(SOURCES)) expect(code, path).not.toMatch(/^import (?!type)[^;]*from "\.{1,2}\/shortcutsview"/m);
    expect(source("app.ts")).toContain('await import("./shortcutsview")');
    expect(source("shortcutsview.ts").replace(/^\s*(\/\/|\/\*).*$/gm, "")).not.toMatch(/backend|localStorage|invoke|runCommand|\.run\(/);
    expect(source("shortcuts.ts").match(/^import .*$/gm)).toEqual(['import { t, type TextKey } from "./i18n";']);
  });
});
