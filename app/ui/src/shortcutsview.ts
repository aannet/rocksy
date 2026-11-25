// The list of keyboard shortcuts (command `view.shortcuts`), loaded when first opened. Read-only: nothing runs a
// command, nothing is stored, no backend call (docs/specs/keyboard-shortcuts.md).
import { acceptCompletion, closeCompletion, completionKeymap, startCompletion } from "@codemirror/autocomplete";
import { copyLineDown, copyLineUp, defaultKeymap, deleteLine, historyKeymap, insertBlankLine, moveLineDown, moveLineUp, redo, selectAll, undo } from "@codemirror/commands";
import { closeSearchPanel, findNext, findPrevious, gotoLine, openSearchPanel, searchKeymap, selectNextOccurrence, selectSelectionMatches } from "@codemirror/search";
import type { Command as EditorCommand, KeyBinding } from "@codemirror/view";
import { holdModal } from "./dialog";
import { ROCKSY_EDITOR_KEYS } from "./editor/editor";
import { iconSvg } from "./icons";
import { t, type TextKey } from "./i18n";
import { APP_SHORTCUTS, BLOCKED_KEYS, keyNames, pressed } from "./shortcuts";

export interface ListedCommand {
  id: string;
  title: string;
}

export interface Row {
  /** Combinations in CodeMirror notation; any of them does the action. */
  keys: string[];
  label: string;
}

export interface Section {
  title: string;
  rows: Row[];
}

export interface Group {
  title: string;
  sections: Section[];
}

/** CodeMirror commands shown in the list: the command is named here, its keys are read from the installed keymap. */
export const LIBRARY_KEYS: readonly { title: TextKey; keymap: readonly KeyBinding[]; rows: readonly [TextKey, EditorCommand][] }[] = [
  {
    title: "shortcuts.history",
    keymap: historyKeymap,
    rows: [
      ["shortcuts.undo", undo],
      ["shortcuts.redo", redo],
    ],
  },
  {
    title: "shortcuts.noteSearch",
    keymap: searchKeymap,
    rows: [
      ["shortcuts.findOpen", openSearchPanel],
      ["shortcuts.findNext", findNext],
      ["shortcuts.findPrevious", findPrevious],
      ["shortcuts.selectNextOccurrence", selectNextOccurrence],
      ["shortcuts.selectAllOccurrences", selectSelectionMatches],
      ["shortcuts.gotoLine", gotoLine],
      ["shortcuts.findClose", closeSearchPanel],
    ],
  },
  {
    title: "shortcuts.suggestions",
    keymap: completionKeymap,
    rows: [
      ["shortcuts.suggestOpen", startCompletion],
      ["shortcuts.suggestAccept", acceptCompletion],
      ["shortcuts.suggestClose", closeCompletion],
    ],
  },
  {
    title: "shortcuts.lines",
    keymap: defaultKeymap,
    rows: [
      ["shortcuts.selectAll", selectAll],
      ["shortcuts.moveLineUp", moveLineUp],
      ["shortcuts.moveLineDown", moveLineDown],
      ["shortcuts.copyLineUp", copyLineUp],
      ["shortcuts.copyLineDown", copyLineDown],
      ["shortcuts.deleteLine", deleteLine],
      ["shortcuts.insertBlankLine", insertBlankLine],
    ],
  },
];

/** The Windows combinations that run `command` in a keymap (`shift` bindings included). */
export function windowsKeys(keymap: readonly KeyBinding[], command: EditorCommand): string[] {
  const out: string[] = [];
  for (const b of keymap) {
    const key = b.win ?? b.key;
    if (!key) continue;
    if (b.run === command) out.push(key);
    if (b.shift === command) out.push("Shift-" + key);
  }
  return out;
}

/**
 * Keys that pickers, fields and dialogs test in their own handlers (`file`). `command`: the section belongs to a
 * feature and is listed only when that palette command exists.
 */
export const FIELD_KEYS: readonly { title: TextKey; file: string; command?: string; rows: readonly [TextKey, string[]][] }[] = [
  {
    title: "shortcuts.pickers",
    file: "picker.ts",
    rows: [
      ["shortcuts.nextItem", ["ArrowDown", "Tab"]],
      ["shortcuts.previousItem", ["ArrowUp", "Shift-Tab"]],
      ["shortcuts.openItem", ["Enter"]],
      ["shortcuts.closeList", ["Escape"]],
    ],
  },
  {
    title: "shortcuts.vaultSearch",
    file: "searchpanel.ts",
    rows: [
      ["shortcuts.nextResult", ["ArrowDown"]],
      ["shortcuts.previousResult", ["ArrowUp"]],
      ["shortcuts.openResult", ["Enter"]],
      ["shortcuts.clearSearch", ["Escape"]],
    ],
  },
  {
    title: "shortcuts.treeFilter",
    file: "sidebar.ts",
    command: "view.treeFilter",
    rows: [
      ["shortcuts.openFirstMatch", ["Enter"]],
      ["shortcuts.clearOrLeave", ["Escape"]],
    ],
  },
  { title: "shortcuts.tagField", file: "sidebar.ts", rows: [["shortcuts.clearFilter", ["Escape"]]] },
  {
    title: "shortcuts.treeMenu",
    file: "contextmenu.ts",
    rows: [
      ["shortcuts.nextItem", ["ArrowDown"]],
      ["shortcuts.previousItem", ["ArrowUp"]],
      ["shortcuts.runItem", ["Enter"]],
      ["shortcuts.closeMenu", ["Escape"]],
    ],
  },
  {
    title: "shortcuts.noteTitle",
    file: "editor/titlewidget.ts",
    rows: [
      ["shortcuts.renameFromTitle", ["Enter"]],
      ["shortcuts.revertTitle", ["Escape"]],
    ],
  },
  {
    title: "shortcuts.dialogs",
    file: "dialog.ts",
    rows: [
      ["shortcuts.confirmName", ["Enter"]],
      ["shortcuts.cancelDialog", ["Escape"]],
      ["shortcuts.nextButton", ["Tab"]],
      ["shortcuts.previousButton", ["Shift-Tab"]],
    ],
  },
];

/** The content of the list, for the commands the application has. Pure. */
export function shortcutGroups(commands: readonly ListedCommand[]): Group[] {
  const titles = new Map(commands.map((c) => [c.id, c.title]));
  const app: Row[] = [];
  for (const s of APP_SHORTCUTS) {
    // `editor` shortcuts only work in the editor: they are listed there.
    if (s.editor) continue;
    const label = s.label ? t(s.label) : titles.get(s.id);
    if (label !== undefined) app.push({ keys: [s.keys], label });
  }
  const own: Row[] = [];
  for (const b of ROCKSY_EDITOR_KEYS) {
    own.push({ keys: [b.key], label: t(b.label) });
    if (b.shift) own.push({ keys: ["Shift-" + b.key], label: t(b.shift.label) });
  }
  const library = LIBRARY_KEYS.map((s) => ({ title: t(s.title), rows: s.rows.map(([label, command]) => ({ keys: windowsKeys(s.keymap, command), label: t(label) })) }));
  const fields = FIELD_KEYS.filter((s) => !s.command || titles.has(s.command)).map((s) => ({ title: t(s.title), rows: s.rows.map(([label, keys]) => ({ keys, label: t(label) })) }));
  return [
    { title: t("shortcuts.application"), sections: [{ title: "", rows: app }] },
    { title: t("shortcuts.editor"), sections: [{ title: t("shortcuts.writing"), rows: own }, ...library] },
    { title: t("shortcuts.fields"), sections: fields },
  ];
}

function esc(s: string): string {
  return s.replace(/[&<>"]/g, (c) => (c === "&" ? "&amp;" : c === "<" ? "&lt;" : c === ">" ? "&gt;" : "&quot;"));
}

const combo = (keys: string) => `<span class="sc-combo">${keyNames(keys).map((k) => `<kbd>${esc(k)}</kbd>`).join("+")}</span>`;

export function shortcutsHtml(groups: readonly Group[]): string {
  let html = "";
  for (const g of groups) {
    html += `<h3>${esc(g.title)}</h3>`;
    for (const s of g.sections) {
      if (s.title) html += `<h4>${esc(s.title)}</h4>`;
      html += "<dl>";
      for (const r of s.rows) html += `<div class="sc-row"><dt>${esc(r.label)}</dt><dd>${r.keys.map(combo).join("")}</dd></div>`;
      html += "</dl>";
    }
  }
  return html;
}

let shown = false;

export function openShortcuts(commands: readonly ListedCommand[], onClose: () => void): void {
  if (shown) return;
  shown = true;
  const title = esc(t("shortcuts.title"));
  const backdrop = document.createElement("div");
  backdrop.className = "shortcuts-backdrop";
  backdrop.innerHTML = `<div class="shortcuts" role="dialog" aria-modal="true" aria-label="${title}"><div class="sc-head"><h2>${title}</h2><button class="sc-close" title="${esc(t("shortcuts.close"))}" aria-label="${esc(t("shortcuts.close"))}">${iconSvg("x", 15)}</button></div><div class="sc-body" tabindex="0">${shortcutsHtml(shortcutGroups(commands))}</div></div>`;
  const body = backdrop.querySelector(".sc-body") as HTMLElement;
  const button = backdrop.querySelector(".sc-close") as HTMLButtonElement;
  // As with a dialog: application shortcuts are suspended while the list is shown.
  const release = holdModal();
  const close = () => {
    if (!shown) return;
    shown = false;
    window.removeEventListener("keydown", onKey, true);
    release();
    backdrop.remove();
    onClose();
  };
  const onKey = (e: KeyboardEvent) => {
    // A dialog of the application opened above the list handles its own keys.
    if (document.querySelector(".dialog-backdrop")) return;
    const inside = backdrop.contains(e.target as Node);
    // Declared shortcuts are cancelled too: the WebView must not apply its own action (print, find) to them.
    const swallow = APP_SHORTCUTS.some((s) => pressed(e, s.keys)) || BLOCKED_KEYS.some((k) => pressed(e, k));
    if (inside && !swallow && e.key !== "Escape" && e.key !== "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") close();
    // The focus left the list (a file opened from outside): bring it back, nothing is typed into the note.
    else if (!inside) body.focus();
    else if (e.key === "Tab" && !swallow) (document.activeElement === button ? body : button).focus();
  };
  window.addEventListener("keydown", onKey, true);
  button.addEventListener("click", close);
  // A click beside the list must not move the focus out of it.
  backdrop.addEventListener("mousedown", (e) => {
    if (e.target === backdrop) e.preventDefault();
  });
  document.body.appendChild(backdrop);
  body.focus();
}
