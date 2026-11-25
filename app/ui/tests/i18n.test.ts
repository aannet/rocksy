// Interface languages (docs/specs/i18n.md). The setup file pins French before every test file; these tests set
// the language themselves. Type errors in this file fail `npm run build` (tsc includes the tests).
import { afterEach, describe, expect, it, vi } from "vitest";
import ts from "typescript";
import { EditorState } from "@codemirror/state";
import {
  applyDocumentLang,
  catalogues,
  chooseLanguage,
  formatNumber,
  type Key,
  lang,
  LANG_KEY,
  LANGUAGES,
  markedLang,
  resolveLang,
  setLangForTests,
  t,
  tn,
} from "../src/i18n";
import type { Entry, Translation } from "../src/i18n/types";
import { openErrorMessage, saveErrorMessage } from "../src/docsync";
import { editorPhrases, PHRASE_KEYS } from "../src/editor/extras";
import { renderInlineHtml, escapeHtml } from "../src/editor/syntax";
import { createMock } from "../src/mock/mock";
import type { ApiError } from "../src/types";

const text = (glob: Record<string, unknown>) => glob as Record<string, string>;
/** Every interface source, the catalogues and the simulated backend excepted. */
const SOURCES = Object.entries(text(import.meta.glob("../src/**/*.ts", { query: "?raw", import: "default", eager: true }))).filter(
  ([path]) => !path.includes("/src/i18n/") && !path.includes("/src/mock/"),
);
const I18N_SOURCES = text(import.meta.glob("../src/i18n/*.ts", { query: "?raw", import: "default", eager: true }));
const CATALOGUES = import.meta.glob("../src/i18n/*.{fr,en}.ts", { import: "default", eager: true }) as Record<string, Record<string, Entry>>;
const INDEX_HTML = text(import.meta.glob("../index.html", { query: "?raw", import: "default", eager: true }))["../index.html"];
const DRIVER = text(import.meta.glob("../tools/drive.py", { query: "?raw", import: "default", eager: true }))["../tools/drive.py"];
const CODEMIRROR = text(
  import.meta.glob("../node_modules/@codemirror/{search,autocomplete,commands,view}/dist/index.js", { query: "?raw", import: "default", eager: true }),
);

const source = (name: string): string => {
  const hit = SOURCES.find(([path]) => path === "../src/" + name);
  if (!hit) throw new Error("no source " + name);
  return hit[1];
};

/** Calls `visit` for every node of a TypeScript source. */
function walk(path: string, code: string, visit: (node: ts.Node) => void): void {
  const file = ts.createSourceFile(path, code, ts.ScriptTarget.Latest, true);
  const go = (node: ts.Node) => {
    visit(node);
    ts.forEachChild(node, go);
  };
  go(file);
}

const keys = () => Object.keys(catalogues.fr) as Key[];
const forms = (entry: Entry): string[] => (typeof entry === "string" ? [entry] : Object.values(entry));
const placeholders = (entry: Entry) => [...new Set(forms(entry).flatMap((s) => s.match(/\{\w+\}|\$/g) ?? []))].sort();

function fakeStorage(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  const writes: [string, string][] = [];
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => {
      writes.push([k, v]);
      data.set(k, v);
    },
    removeItem: (k: string) => void data.delete(k),
  });
  return { data, writes };
}
const brokenStorage = () =>
  vi.stubGlobal("localStorage", {
    getItem: () => {
      throw new Error("denied");
    },
    setItem: () => {
      throw new Error("quota");
    },
  });

afterEach(() => {
  vi.unstubAllGlobals();
  setLangForTests("fr");
});

describe("language choice", () => {
  it("resolves the stored choice first, then the system language (I18N-1)", () => {
    for (const system of ["fr-FR", "en-US", "de", "", undefined]) {
      expect(resolveLang("fr", system)).toBe("fr");
      expect(resolveLang("en", system)).toBe("en");
    }
    for (const stored of [null, undefined, "", "de", "FR", "fr-FR"]) {
      for (const system of ["fr", "FR", "fr-FR", "fr-CA", "Fr-be"]) expect(resolveLang(stored, system)).toBe("fr");
      for (const system of ["en-US", "de-DE", "", null, undefined]) expect(resolveLang(stored, system)).toBe("en");
    }
  });

  it("starts without storage and follows the system language (I18N-1)", () => {
    brokenStorage();
    vi.stubGlobal("navigator", { language: "fr-CA" });
    setLangForTests(null);
    expect(lang()).toBe("fr");
    vi.stubGlobal("navigator", { language: "es-ES" });
    setLangForTests(null);
    expect(lang()).toBe("en");
  });

  it("resolves synchronously: no await, dynamic import or backend call in the i18n sources, no module-level capture (I18N-2)", () => {
    expect(Object.keys(I18N_SOURCES).length).toBeGreaterThan(20);
    for (const [path, code] of Object.entries(I18N_SOURCES)) {
      walk(path, code, (n) => {
        expect(ts.isAwaitExpression(n), path).toBe(false);
        if (ts.isCallExpression(n)) {
          expect(n.expression.kind, path).not.toBe(ts.SyntaxKind.ImportKeyword);
          expect(n.expression.getText(), path).not.toMatch(/^(fetch|invoke)$/);
        }
      });
    }
    // A string read at module level would be captured before the language is resolved.
    for (const [path, code] of SOURCES) {
      walk(path, code, (n) => {
        if (!ts.isCallExpression(n) || !/^(t|tn|translateIn|formatNumber|lang|editorPhrases)$/.test(n.expression.getText())) return;
        let p: ts.Node = n;
        while (p.parent && !ts.isFunctionLike(p)) p = p.parent;
        expect(ts.isFunctionLike(p), `${path}: ${n.getText()} at module level`).toBe(true);
      });
    }
  });

  it("keeps the active language for the life of the page; a stored choice applies at the next start (I18N-3)", () => {
    const s = fakeStorage({ [LANG_KEY]: "fr" });
    setLangForTests(null);
    expect(lang()).toBe("fr");
    chooseLanguage("en", () => undefined);
    expect(s.data.get(LANG_KEY)).toBe("en");
    expect(lang()).toBe("fr");
    expect(t("app.cmdSave")).toBe("Enregistrer");
    expect(markedLang()).toBe("en");
    setLangForTests(null); // the next start
    expect(lang()).toBe("en");
    expect(t("app.cmdSave")).toBe("Save");
  });

  it("never reloads, navigates or closes the page (I18N-4)", () => {
    fakeStorage();
    const page = { reload: vi.fn(), assign: vi.fn(), replace: vi.fn(), close: vi.fn() };
    vi.stubGlobal("location", page);
    vi.stubGlobal("window", { close: page.close, location: page });
    chooseLanguage("en", () => undefined);
    for (const f of Object.values(page)) expect(f).not.toHaveBeenCalled();
    for (const [path, code] of SOURCES) expect(code, path).not.toMatch(/location\.(reload|assign|replace)\(|location(\.href)? = |window\.close\(/);
  });

  it("writes rocksy.lang only on a choice, with fr or en; the mock writes it only from its URL parameter (I18N-5)", () => {
    const s = fakeStorage();
    vi.stubGlobal("navigator", { language: "de" });
    setLangForTests(null);
    lang();
    t("app.cmdSave");
    markedLang();
    createMock(new URLSearchParams("tree=10&delay=0"));
    createMock(new URLSearchParams("tree=10&delay=0&lang=de"));
    expect(s.writes).toEqual([]);
    chooseLanguage("en", () => undefined);
    createMock(new URLSearchParams("tree=10&delay=0&lang=fr"));
    expect(s.writes).toEqual([
      [LANG_KEY, "en"],
      [LANG_KEY, "fr"],
    ]);
    // `chooseLanguage` has no backend: nothing about the language can reach a vault.
    for (const [path, code] of SOURCES) expect(code, path).not.toMatch(/rocksy\.lang|storeLang|savePref\("lang"/);
  });

  it("offers the selector as the palette command only, and announces the next start in the chosen language (I18N-6)", () => {
    const app = source("app.ts");
    expect(app).toContain('c("view.language", t("app.cmdLanguage"), () => void this.chooseUiLanguage());');
    const ribbon = app.slice(app.indexOf("  buildRibbon(): void {"), app.indexOf("  private buildStatusBar()"));
    expect(ribbon.length).toBeGreaterThan(100);
    expect(ribbon).not.toMatch(/view\.language|chooseUiLanguage|cmdLanguage/);
    for (const code of ["fr", "en"] as const) {
      expect(catalogues[code]["app.cmdLanguage"]).toMatch(/langue/);
      expect(catalogues[code]["app.cmdLanguage"]).toMatch(/language/);
    }
    expect(LANGUAGES.map((l) => l.name)).toEqual(["Français", "English"]);
    const said: string[] = [];
    fakeStorage();
    expect(markedLang()).toBe("fr");
    chooseLanguage("fr", (m) => said.push(m));
    expect(said).toEqual([]);
    chooseLanguage("en", (m) => said.push(m));
    expect(said).toEqual(["The new language applies at the next start"]);
    setLangForTests("en");
    chooseLanguage("fr", (m) => said.push(m));
    expect(said[1]).toBe("La nouvelle langue s'appliquera au prochain démarrage");
    brokenStorage();
    chooseLanguage("fr", (m) => said.push(m));
    expect(said[2]).toBe("The language choice was not saved");
  });
});

describe("catalogues", () => {
  it("has an English entry of the same shape for every French key and no other (I18N-7)", () => {
    expect(Object.keys(catalogues.en).sort()).toEqual(keys().sort());
    for (const k of keys()) expect(typeof catalogues.en[k], k).toBe(typeof catalogues.fr[k]);
    // The same rule at build time: each line below must stay a type error.
    type Fr = { "x.a": string; "x.n": { one: string; other: string } };
    const plural = { one: "", other: "" };
    // @ts-expect-error missing English key
    const missing: Translation<Fr> = { "x.a": "" };
    // @ts-expect-error unknown English key
    const unknown: Translation<Fr> = { "x.a": "", "x.n": plural, "x.b": "" };
    // @ts-expect-error plural entry replaced by a plain one
    const flat: Translation<Fr> = { "x.a": "", "x.n": "" };
    // @ts-expect-error unknown key in a feature that has no French key yet
    const early: Translation<Record<never, never>> = { "x.a": "" };
    void [missing, unknown, flat, early];
  });

  it("names each key feature.element after its catalogue file and defines it once (I18N-8)", () => {
    const seen = new Set<string>();
    const features = new Set<string>();
    for (const [path, entries] of Object.entries(CATALOGUES)) {
      const [, feature, code] = /\/([a-z-]+)\.(fr|en)\.ts$/.exec(path)!;
      features.add(feature);
      expect(CATALOGUES[`../src/i18n/${feature}.${code === "fr" ? "en" : "fr"}.ts`], path).toBeDefined();
      expect(I18N_SOURCES["../src/i18n/index.ts"], path).toContain(`from "./${feature}.${code}"`);
      for (const key of Object.keys(entries)) {
        expect(key, path).toMatch(new RegExp(`^${feature}\\.[a-z][A-Za-z0-9]*$`));
        if (code === "fr") {
          expect(seen.has(key), key).toBe(false);
          seen.add(key);
        }
      }
    }
    expect(seen.size).toBe(keys().length);
    for (const planned of ["tree-filter", "right-panel", "shortcuts", "file-ops"]) expect(features).toContain(planned);
    // A key written twice in one object literal would be silently overwritten: look at the sources.
    for (const [path, code] of Object.entries(I18N_SOURCES)) {
      if (!/\.(fr|en)\.ts$/.test(path)) continue;
      const found: string[] = [];
      walk(path, code, (n) => {
        if (ts.isPropertyAssignment(n) && ts.isStringLiteral(n.name)) found.push(n.name.text);
      });
      expect(new Set(found).size, path).toBe(found.length);
    }
  });

  it("uses the same placeholders in both languages (I18N-9)", () => {
    for (const k of keys()) expect(placeholders(catalogues.en[k]), k).toEqual(placeholders(catalogues.fr[k]));
  });

  it("writes no interface text outside the catalogues (I18N-10, heuristic)", () => {
    const french = /[àâäçéèêëîïôöùûüÿœæÀÂÇÉÈÊËÎÏÔÙÛŒ«»]|\b(Aucune?|Ouvrir|Fermer|Fichiers?|Rechercher|Liens|Annuler|Lecture seule|Enregistr\w*|Recharger|Vaults? ouvert)\b/;
    /** Accent folding of the search excerpts, not interface text. */
    const allowed: Record<string, string[]> = { "../src/excerpt.ts": ["æ", "œ"] };
    const found: string[] = [];
    for (const [path, code] of SOURCES) {
      walk(path, code, (n) => {
        if (!ts.isStringLiteralLike(n) && !ts.isTemplateHead(n) && !ts.isTemplateMiddle(n) && !ts.isTemplateTail(n)) return;
        if (french.test(n.text) && !allowed[path]?.includes(n.text)) found.push(`${path}: ${n.text}`);
      });
    }
    expect(found).toEqual([]);
    expect(INDEX_HTML.replace(/<!--[\s\S]*?-->/g, "")).not.toMatch(french);
    expect(INDEX_HTML).not.toMatch(/aria-label=|title="|placeholder=/);
  });

  it("holds no French text in the English catalogue (I18N-11)", () => {
    const french = /[àâäçéèêëîïôöùûüÿœæ«»]|\b(le|la|les|une?|des|est|pas|aucune?|fichiers?|ouvrir|fermer|liens?|dans|sur)\b/i;
    for (const k of keys()) for (const s of forms(catalogues.en[k])) expect(s, k).not.toMatch(french);
  });
});

describe("plurals, numbers, errors", () => {
  it("picks the plural form of the active language, zero included (I18N-12)", () => {
    expect([0, 1, 2].map((n) => tn("app.words", n))).toEqual(["0 mot", "1 mot", "2 mots"]);
    expect(tn("search.fileCount", 1_000_000)).toMatch(/fichiers$/); // "many" has no form: `other`
    expect(tn("dialog.quitTitle", 3)).toBe("3 documents ne sont pas enregistrés");
    setLangForTests("en");
    expect([0, 1, 2].map((n) => tn("app.words", n))).toEqual(["0 words", "1 word", "2 words"]);
    expect(tn("dialog.quitTitle", 1)).toBe("One document is not saved");
  });

  it("formats every number with the locale of the active language, and hard-codes none elsewhere (I18N-13)", () => {
    /** fr-FR groups digits with a narrow no-break space. */
    const plain = (s: string) => s.replace(/\u202f/g, " ");
    expect(formatNumber(1234567.5)).toBe("1\u202f234\u202f567,5");
    expect(plain(t("sidebar.firstOf", { shown: 200, total: 1234 }))).toBe("200 premiers sur 1 234");
    expect(plain(tn("app.chars", 1234))).toBe("1 234 car.");
    expect(t("sync.openTooLarge")).toMatch(/50 Mo$/);
    setLangForTests("en");
    expect(formatNumber(1234567.5)).toBe("1,234,567.5");
    expect(tn("app.chars", 1234)).toBe("1,234 chars");
    expect(t("sync.openTooLarge")).toMatch(/50 MB$/);
    for (const [path, code] of SOURCES) expect(code, path).not.toMatch(/toLocaleString|Intl\.(NumberFormat|PluralRules)|["'](fr-FR|en-US)["']/);
  });

  it("translates errors from the code, the kind and the operation only (I18N-14)", () => {
    const cases: Pick<ApiError, "kind" | "code">[] = [
      { kind: "invalid", code: "too_large" },
      { kind: "invalid", code: "network_path" },
      { kind: "invalid", code: "not_allowed" },
      { kind: "invalid", code: "read_only" },
      { kind: "invalid" },
      { kind: "not_found" },
      { kind: "not_utf8" },
      { kind: "io" },
    ];
    for (const code of ["fr", "en"] as const) {
      setLangForTests(code);
      for (const message of [openErrorMessage, saveErrorMessage]) {
        for (const c of cases) {
          const a = message({ ...c, message: "first wording" });
          const b = message({ ...c, message: "too large, network path, not allowed, read only" });
          expect(a).toContain("first wording");
          expect(b.replace("too large, network path, not allowed, read only", "first wording")).toBe(a);
        }
      }
    }
    setLangForTests("fr");
    expect(openErrorMessage({ kind: "io", message: "disk gone" })).toBe("Erreur de lecture (disk gone)");
    expect(openErrorMessage({ kind: "io", message: "" })).toBe("Erreur de lecture");
    setLangForTests("en");
    expect(openErrorMessage({ kind: "io", message: "disk gone" })).toBe("Read error (disk gone)");
    expect(saveErrorMessage({ kind: "invalid", code: "read_only", message: "x" })).toBe("Save refused: this file is read-only (x)");
  });
});

describe("CodeMirror, page, user content", () => {
  it("gives CodeMirror French phrases in French and its default texts in English (I18N-15)", () => {
    const state = () => EditorState.create({ extensions: [EditorState.phrases.of(editorPhrases())] });
    expect(state().phrase("Find")).toBe("Rechercher");
    expect(state().phrase("replaced $ matches", 3)).toBe("3 occurrences remplacées");
    for (const phrase of Object.keys(PHRASE_KEYS)) expect(editorPhrases()[phrase], phrase).not.toBe(undefined);
    setLangForTests("en");
    for (const [phrase, english] of Object.entries(editorPhrases())) expect(english).toBe(phrase);
    // Every phrase the enabled packages can show is covered.
    const notShown = ["Control character"]; // highlightSpecialChars is not enabled
    const found = new Set<string>();
    expect(Object.keys(CODEMIRROR)).toHaveLength(4);
    for (const code of Object.values(CODEMIRROR)) for (const m of code.matchAll(/\bphrase\((?:view, )?"([^"]+)"/g)) found.add(m[1]);
    expect(found.size).toBeGreaterThan(10);
    expect([...found].filter((p) => !(p in PHRASE_KEYS) && !notShown.includes(p))).toEqual([]);
  });

  it("sets the language of the page before any text is rendered (I18N-16)", () => {
    const page = { documentElement: { lang: "fr" } };
    vi.stubGlobal("document", page);
    for (const code of ["en", "fr"] as const) {
      setLangForTests(code);
      applyDocumentLang();
      expect(page.documentElement.lang).toBe(code);
    }
    const main = source("main.ts");
    expect(main.indexOf("applyDocumentLang();")).toBeGreaterThan(main.indexOf("await getBackend()"));
    expect(main.indexOf("applyDocumentLang();")).toBeLessThan(main.indexOf("new App("));
    expect(INDEX_HTML).toContain('<html lang="fr">');
  });

  it("shows names and paths unchanged, with braces or `$`, and escaped in HTML (I18N-17)", () => {
    const name = "a {name} {count} $& $1 <img src=x> \"q\"";
    for (const code of ["fr", "en"] as const) {
      setLangForTests(code);
      expect(t("sync.reloaded", { name })).toContain(name);
      expect(t("dialog.issue", { name, reason: "{name}" })).toBe(`${name} — {name}`);
      const html = escapeHtml(t("search.noResult", { query: name }));
      expect(html).toContain("&lt;img src=x&gt;");
      expect(html).not.toContain("<img");
    }
    expect(renderInlineHtml("<b>")).toBe("&lt;b&gt;");
    // A translated string is never put in an HTML template without an escape around it.
    for (const [path, code] of SOURCES) {
      walk(path, code, (n) => {
        if (!ts.isTemplateExpression(n) || !/<[a-z/]/i.test(n.getText())) return;
        for (const span of n.templateSpans) {
          const e = span.expression;
          if (ts.isCallExpression(e)) expect(e.expression.getText(), `${path}: ${e.getText()}`).not.toMatch(/^(t|tn|translateIn)$/);
        }
      });
    }
  });
});

describe("tests and scenarios", () => {
  it("do not depend on the system language: the setup pins French, the driver pins both benches (I18N-20)", () => {
    vi.stubGlobal("navigator", { language: "en-US" });
    expect(lang()).toBe("fr");
    expect(DRIVER).toContain('with_lang(step["nav"]');
    expect(DRIVER).toContain('"--lang=%s" % app_lang');
  });
});
