// Application shortcuts, declared once (docs/specs/keyboard-shortcuts.md): `onKey` matches against this table, and the
// palette details, the tooltips, the welcome screen and the shortcut list take their text from it.
// Loaded at startup: no import beyond the catalogues. Everything only the list needs is in shortcutsview.ts.
import { t, type TextKey } from "./i18n";

export interface AppShortcut {
  /** Palette command id, or the name of an internal action (then `label` is set). */
  id: string;
  /** CodeMirror notation, language-neutral: `Mod-Shift-f`, `Mod-Tab`. `Mod` is Ctrl (or Meta). */
  keys: string;
  /** Set for an action that has no palette command. */
  label?: TextKey;
  /** Handled by the editor keymap: declared for its text only, `onKey` leaves it alone. */
  editor?: true;
}

/**
 * A shortcut of a command that does not exist yet is inert: not matched, not consumed, not listed.
 * The order is the one of the list.
 */
export const APP_SHORTCUTS: readonly AppShortcut[] = [
  { id: "palette", keys: "Mod-p", label: "shortcuts.palette" },
  { id: "file.quickopen", keys: "Mod-o" },
  { id: "file.save", keys: "Mod-s" },
  { id: "tab.next", keys: "Mod-Tab" },
  { id: "tab.previous", keys: "Mod-Shift-Tab", label: "shortcuts.previousTab" },
  { id: "tab.close", keys: "Mod-w" },
  { id: "pane.split", keys: "Mod-\\" },
  { id: "view.preview", keys: "Mod-e" },
  { id: "view.search", keys: "Mod-Shift-f" },
  { id: "view.treeFilter", keys: "Mod-Shift-h" },
  { id: "view.rightPanel", keys: "Mod-Shift-b" },
  { id: "edit.find", keys: "Mod-f", editor: true },
];

/** Not bound to anything, but their default action in the WebView is cancelled (Ctrl+Shift+P: print dialog). */
export const BLOCKED_KEYS: readonly string[] = ["Mod-Shift-p"];

export type KeyPress = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey">;

/** Exact match: Ctrl or Meta (not both), Shift if and only if declared, never Alt (AltGr types characters). */
export function pressed(e: KeyPress, keys: string): boolean {
  const parts = keys.split("-");
  const key = parts.pop()!;
  return (
    !e.altKey &&
    e.ctrlKey !== e.metaKey &&
    parts.includes("Mod") &&
    e.shiftKey === parts.includes("Shift") &&
    (key.length === 1 ? e.key.toLowerCase() === key : e.key === key)
  );
}

/** The shortcut `onKey` has to run for this event, if any. */
export function matchShortcut(e: KeyPress, hasCommand: (id: string) => boolean): AppShortcut | null {
  return APP_SHORTCUTS.find((s) => !s.editor && pressed(e, s.keys) && (!!s.label || hasCommand(s.id))) ?? null;
}

const KEY_NAMES: Record<string, TextKey> = {
  Mod: "shortcuts.keyCtrl",
  Ctrl: "shortcuts.keyCtrl",
  Alt: "shortcuts.keyAlt",
  Shift: "shortcuts.keyShift",
  Enter: "shortcuts.keyEnter",
  Escape: "shortcuts.keyEscape",
  Space: "shortcuts.keySpace",
  Tab: "shortcuts.keyTab",
};
const KEY_SIGNS: Record<string, string> = { ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
const MODIFIERS = ["Mod", "Ctrl", "Alt", "Shift"];

/** The names of the keys of a combination, in the active language and the usual order (Ctrl, Alt, Shift, key). */
export function keyNames(keys: string): string[] {
  const parts = keys.split("-");
  const key = parts.pop()!;
  const mods = MODIFIERS.filter((m) => parts.includes(m));
  return [...mods, key].map((k) => (KEY_NAMES[k] ? t(KEY_NAMES[k]) : (KEY_SIGNS[k] ?? (k.length === 1 ? k.toUpperCase() : k))));
}

export function keysText(keys: string): string {
  return keyNames(keys).join("+");
}

/** The combination declared for a command or an action, `""` without one. */
export function declaredKeys(id: string): string {
  return APP_SHORTCUTS.find((s) => s.id === id)?.keys ?? "";
}

/** Same, as shown to the user. */
export function shortcutText(id: string): string {
  const keys = declaredKeys(id);
  return keys ? keysText(keys) : "";
}
