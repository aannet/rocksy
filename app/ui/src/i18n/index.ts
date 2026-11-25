// Interface strings in French and English (docs/specs/i18n.md). One catalogue per feature and per language;
// this file assembles them and holds the language choice, the lookup, the plurals and the number format.
// Everything is a static import and synchronous: nothing here delays the first paint.
import type { Entry, Plural, Translation } from "./types";
import appEn from "./app.en";
import appFr from "./app.fr";
import canvasEn from "./canvas.en";
import canvasFr from "./canvas.fr";
import dialogEn from "./dialog.en";
import dialogFr from "./dialog.fr";
import editorEn from "./editor.en";
import editorFr from "./editor.fr";
import fileOpsEn from "./file-ops.en";
import fileOpsFr from "./file-ops.fr";
import linksEn from "./links.en";
import linksFr from "./links.fr";
import pickerEn from "./picker.en";
import pickerFr from "./picker.fr";
import rightPanelEn from "./right-panel.en";
import rightPanelFr from "./right-panel.fr";
import searchEn from "./search.en";
import searchFr from "./search.fr";
import shortcutsEn from "./shortcuts.en";
import shortcutsFr from "./shortcuts.fr";
import sidebarEn from "./sidebar.en";
import sidebarFr from "./sidebar.fr";
import syncEn from "./sync.en";
import syncFr from "./sync.fr";
import treeFilterEn from "./tree-filter.en";
import treeFilterFr from "./tree-filter.fr";

/** French is the reference: its keys and shapes type the English catalogue. */
const fr = {
  ...appFr,
  ...dialogFr,
  ...syncFr,
  ...sidebarFr,
  ...searchFr,
  ...linksFr,
  ...pickerFr,
  ...canvasFr,
  ...editorFr,
  ...treeFilterFr,
  ...rightPanelFr,
  ...shortcutsFr,
  ...fileOpsFr,
};
const en: Translation<typeof fr> = {
  ...appEn,
  ...dialogEn,
  ...syncEn,
  ...sidebarEn,
  ...searchEn,
  ...linksEn,
  ...pickerEn,
  ...canvasEn,
  ...editorEn,
  ...treeFilterEn,
  ...rightPanelEn,
  ...shortcutsEn,
  ...fileOpsEn,
};

export type Lang = "fr" | "en";
export type Key = keyof typeof fr;
export type PluralKey = { [K in Key]: (typeof fr)[K] extends string ? never : K }[Key];
export type TextKey = Exclude<Key, PluralKey>;
export type Args = Record<string, string | number>;

export const catalogues: Record<Lang, Record<Key, Entry>> = { fr, en };

/** `localStorage` key of the stored choice; written only when the user picks a language. */
export const LANG_KEY = "rocksy.lang";
/** The choices of the selector, each written in its own language. */
export const LANGUAGES: readonly { code: Lang; name: string }[] = [
  { code: "fr", name: "Français" },
  { code: "en", name: "English" },
];
const LOCALES: Record<Lang, string> = { fr: "fr-FR", en: "en-US" };

const isLang = (v: unknown): v is Lang => v === "fr" || v === "en";

/** A valid stored choice wins; otherwise a system language starting with `fr` gives French, anything else English. */
export function resolveLang(stored: string | null | undefined, system: string | null | undefined): Lang {
  if (isLang(stored)) return stored;
  return /^fr/i.test(system ?? "") ? "fr" : "en";
}

export function storedLang(): Lang | null {
  try {
    const v = localStorage.getItem(LANG_KEY);
    return isLang(v) ? v : null;
  } catch {
    return null;
  }
}

/** False when the choice could not be written. */
export function storeLang(code: Lang): boolean {
  try {
    localStorage.setItem(LANG_KEY, code);
    return true;
  } catch {
    return false;
  }
}

let active: Lang | null = null;

/** The active language: resolved at the first use, then fixed for the life of the page. */
export function lang(): Lang {
  active ??= resolveLang(storedLang(), globalThis.navigator?.language);
  return active;
}

/** Tests only: pins the active language, or forgets it (`null`) so that it is resolved again. */
export function setLangForTests(code: Lang | null): void {
  active = code;
}

const numberFormats: Partial<Record<Lang, Intl.NumberFormat>> = {};
const pluralRules: Partial<Record<Lang, Intl.PluralRules>> = {};

/** The only formatter of numbers shown to the user. */
export function formatNumber(n: number, code: Lang = lang()): string {
  return (numberFormats[code] ??= new Intl.NumberFormat(LOCALES[code])).format(n);
}

/** One pass: braces or `$` inside a value (note name, error message) are shown as they are. */
function fill(template: string, args: Args | undefined, code: Lang): string {
  if (!args) return template;
  return template.replace(/\{(\w+)\}/g, (all, name: string) => {
    if (!Object.prototype.hasOwnProperty.call(args, name)) return all;
    const v = args[name];
    return typeof v === "number" ? formatNumber(v, code) : v;
  });
}

/** Text of `key` in a given language. Plain text: escape it, and its arguments, before putting it in HTML. */
export function translateIn(code: Lang, key: TextKey, args?: Args): string {
  return fill(catalogues[code][key] as string, args, code);
}

export function t(key: TextKey, args?: Args): string {
  return translateIn(lang(), key, args);
}

/** Counted text: the plural category of `count` picks the form; `{count}` is filled with the formatted number. */
export function tn(key: PluralKey, count: number, args?: Args): string {
  const code = lang();
  const forms = catalogues[code][key] as Plural;
  const category = (pluralRules[code] ??= new Intl.PluralRules(LOCALES[code])).select(count);
  return fill(forms[category] ?? forms.other, { count, ...args }, code);
}

const dateFormats: Partial<Record<Lang, Intl.DateTimeFormat>> = {};

/** The only formatter of dates shown to the user (date and time, local time zone). */
export function formatDate(ms: number, code: Lang = lang()): string {
  return (dateFormats[code] ??= new Intl.DateTimeFormat(LOCALES[code], { dateStyle: "medium", timeStyle: "short" })).format(ms);
}

/** `<html lang>`; called before any text is rendered. */
export function applyDocumentLang(): void {
  document.documentElement.lang = lang();
}

/** The language marked in the selector: the stored choice, or the active language without one. */
export function markedLang(): Lang {
  return storedLang() ?? lang();
}

/** Stores a choice, which applies at the next start: no reload, no navigation, the page is left as it is. */
export function chooseLanguage(code: Lang, notify: (message: string) => void): void {
  if (!storeLang(code)) notify(t("app.languageNotSaved"));
  else if (code !== lang()) notify(translateIn(code, "app.languageNextStart"));
}
