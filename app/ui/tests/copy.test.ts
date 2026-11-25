// Copy, duplicate and the paste of a copied entry (docs/specs/tree-operations.md, I): the numbering rule shared with
// the core, the flows against the mock backend, and the refusals of the mock `copy_entry`.
import { beforeEach, describe, expect, it } from "vitest";
import raw from "../../testdata/copy_name_cases.json?raw";
import { type Backend, toApiError } from "../src/backend";
import { COPY_RETRIES, copyActions } from "../src/copyactions";
import type { DialogOptions } from "../src/dialog";
import type { ClipEntry } from "../src/fileops";
import { setLangForTests } from "../src/i18n";
import { createMock } from "../src/mock/mock";
import { freeCopyName } from "../src/newname";
import type { ApiError, Tree } from "../src/types";

beforeEach(() => setLangForTests("fr"));

describe("copy names (CP-7)", () => {
  const cases = JSON.parse(raw) as { name: string; kind: "file" | "folder"; siblings: string[]; keep: boolean; expected: string }[];

  it("gives the result of the core for every shared case", () => {
    expect(cases.length).toBeGreaterThan(10);
    for (const c of cases) {
      const siblings = new Set(c.siblings.map((s) => s.toLowerCase()));
      expect(freeCopyName(c.name, c.kind, siblings, c.keep), `${c.name} ${c.siblings}`).toBe(c.expected);
    }
  });
});

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The mock backend, its second vault open and listed, and a host that follows its tree as the application does. */
async function app() {
  const { backend, control } = createMock(new URLSearchParams("tree=40&delay=0&searchdelay=0"));
  const root = (await backend.pickFolder())!;
  await backend.addVault(root);
  const listeners = new Set<() => void>();
  const state = { vaultRoot: root as string | null, tree: null as Tree | null, running: false, clip: null as ClipEntry | null };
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
  const dialogs: DialogOptions[] = [];
  const sent: string[] = [];
  const real: Backend["copyEntry"] = backend.copyEntry;
  backend.copyEntry = (source, folder, name) => (sent.push(name), real(source, folder, name));
  const abs = (rel: string) => (rel ? `${root}\\${rel.replace(/\//g, "\\")}` : root);
  const copies = copyActions({
    host: {
      backend,
      get vaultRoot() {
        return state.vaultRoot;
      },
      get tree() {
        return state.tree;
      },
      toast: (m) => log.push("toast " + m),
      openPath: async (p) => log.push("open " + p),
      onTreeChange: (cb) => (listeners.add(cb), () => void listeners.delete(cb)),
      fileOps: {
        get running() {
          return state.running;
        },
        get clipboard() {
          return state.clip;
        },
        copy: (path) => (state.clip = { mode: "copy", path }),
      },
    },
    askChoice: async (o) => (dialogs.push(o), "close"),
    reveal: (rel) => log.push("reveal " + rel),
  });
  const run = async (id: "file.copy" | "file.duplicate", rel: string) => {
    const isDir = state.tree!.entries.find((e) => e.path === rel)?.isDir;
    await copies.entries.find((e) => e.id === id)!.run({ kind: isDir ? "folder" : "file", root, rel, path: abs(rel) });
  };
  const has = (rel: string) => state.tree!.entries.some((e) => e.path === rel);
  const code = async (p: Promise<unknown>) => {
    try {
      await p;
      return "ok";
    } catch (e) {
      return toApiError(e).code;
    }
  };
  return { backend, control, root, state, listeners, log, dialogs, sent, abs, copies, run, has, code };
}

describe("copy, paste and duplicate against the mock (CP-7, CP-8)", () => {
  it("duplicates a note under a numbered name, reveals it and does not open it", async () => {
    const a = await app();
    await a.run("file.duplicate", "Accueil.md");
    await a.run("file.duplicate", "Accueil.md");
    expect(a.sent).toEqual(["Accueil 1.md", "Accueil 2.md"]);
    expect(a.log).toEqual(["reveal Accueil 1.md", "reveal Accueil 2.md"]);
    expect(a.control.textOf(a.abs("Accueil 1.md"))).toBe(a.control.textOf(a.abs("Accueil.md")));
    expect([a.has("Accueil.md"), a.has("Accueil 2.md"), a.dialogs, a.listeners.size]).toEqual([true, true, [], 0]);
  });

  it("duplicates a folder with what it holds", async () => {
    const a = await app();
    await a.run("file.duplicate", "Notes");
    expect(a.sent).toEqual(["Notes 1"]);
    expect(a.log).toEqual(["reveal Notes 1"]);
    expect([a.has("Notes 1/Lecture.md"), a.has("Notes/Lecture.md")]).toEqual([true, true]);
  });

  it("pastes a copied entry under its own name where it is free, numbered otherwise, and keeps the clipboard", async () => {
    const a = await app();
    await a.run("file.copy", "Accueil.md");
    expect(a.sent).toEqual([]);
    await a.copies.paste(a.abs("Notes"));
    await a.copies.paste(a.abs("Notes"));
    await a.copies.paste(a.abs(""));
    expect(a.sent).toEqual(["Accueil.md", "Accueil 1.md", "Accueil 1.md"]);
    expect(a.log).toEqual(["reveal Notes/Accueil.md", "reveal Notes/Accueil 1.md", "reveal Accueil 1.md"]);
    expect(a.state.clip).toEqual({ mode: "copy", path: a.abs("Accueil.md") });
  });

  it("does nothing with a cut entry, which is the paste of the move", async () => {
    const a = await app();
    a.state.clip = { mode: "cut", path: a.abs("Accueil.md") };
    await a.copies.paste(a.abs("Notes"));
    expect(a.sent).toEqual([]);
  });

  it("refuses to paste a folder into itself with its own sentence", async () => {
    const a = await app();
    await a.run("file.copy", "Notes");
    await a.copies.paste(a.abs("Notes"));
    expect(a.log).toEqual(["toast Impossible de copier un dossier dans lui-même ou dans un de ses sous-dossiers."]);
  });

  it("tries the next number on `exists`, at most 20 times", async () => {
    const a = await app();
    const taken: ApiError = { kind: "conflict", code: "exists", message: "x" };
    const asked: string[] = [];
    let refusals = 2;
    const real = a.backend.copyEntry;
    a.backend.copyEntry = (s, f, n) => (asked.push(n), refusals-- > 0 ? Promise.reject(taken) : real(s, f, n));
    await a.run("file.duplicate", "Accueil.md");
    expect(asked).toEqual(["Accueil 1.md", "Accueil 2.md", "Accueil 3.md"]);
    expect(a.log).toEqual(["reveal Accueil 3.md"]);
    asked.length = 0;
    a.log.length = 0;
    refusals = Infinity;
    // A paste: the name itself first, then the numbers.
    await a.run("file.copy", "Accueil.md");
    await a.copies.paste(a.abs("Notes"));
    expect(asked).toHaveLength(COPY_RETRIES + 1);
    expect([asked[0], asked[1], asked[20]]).toEqual(["Accueil.md", "Accueil 1.md", "Accueil 20.md"]);
    expect(a.log).toEqual(["toast Ce nom est déjà pris dans ce dossier."]);
  });

  it("stops on any other refusal, with the message of `invalid_name`", async () => {
    const a = await app();
    let calls = 0;
    a.backend.copyEntry = () => (calls++, Promise.reject({ kind: "invalid", code: "invalid_name", message: "invalid name (path_too_long): x" } satisfies ApiError));
    await a.run("file.duplicate", "Accueil.md");
    expect(calls).toBe(1);
    expect(a.log).toEqual(["toast Nom refusé : invalid name (path_too_long): x"]);
  });

  it("shows a dialog for an incomplete copy, with the count and the reason, and reveals what was copied", async () => {
    const a = await app();
    a.control.failCopyAfter = 2;
    await a.run("file.duplicate", "Notes");
    expect(a.dialogs).toHaveLength(1);
    expect(a.dialogs[0].title).toBe("Copie incomplète");
    expect(a.dialogs[0].lines[0]).toBe("La copie de « Notes » s'est arrêtée après 2 éléments copiés.");
    expect(a.dialogs[0].lines[1]).toContain("injected");
    expect(a.log).toEqual(["reveal Notes 1"]);
  });

  it("shows a toast when nothing was created", async () => {
    const a = await app();
    a.control.failCopyAfter = 0;
    await a.run("file.duplicate", "Notes");
    expect([a.dialogs.length, a.log.length, a.has("Notes 1")]).toEqual([0, 1, false]);
    expect(a.log[0]).toContain("Impossible de copier");
  });

  it("sends nothing during a rename or move, for an entry that left the tree, or for another vault", async () => {
    const a = await app();
    a.state.running = true;
    await a.run("file.duplicate", "Accueil.md");
    a.state.running = false;
    a.state.clip = { mode: "copy", path: a.abs("Disparu.md") };
    await a.copies.paste(a.abs(""));
    a.state.clip = { mode: "copy", path: a.abs("Accueil.md") };
    await a.copies.paste(a.abs("Pas un dossier"));
    expect(a.log.map((l) => l.startsWith("toast "))).toEqual([true, true, true]);
    a.state.vaultRoot = "D:\\autre";
    await a.run("file.duplicate", "Accueil.md");
    expect(a.sent).toEqual([]);
  });

  it("reveals nothing once the vault changed during the copy", async () => {
    const a = await app();
    const real = a.backend.copyEntry;
    a.backend.copyEntry = async (s, f, n) => {
      const answer = await real(s, f, n);
      a.state.vaultRoot = null;
      return answer;
    };
    await a.run("file.duplicate", "Accueil.md");
    expect(a.log).toEqual([]);
  });

  it("refuses in the mock as the core does, and creates nothing", async () => {
    const a = await app();
    const copy = (source: string, into: string, name: string) => a.code(a.backend.copyEntry(a.abs(source), a.abs(into), name));
    const before = a.state.tree!.entries.length;
    expect(await copy("", "Notes", "x")).toBe("protected");
    expect(await copy("Accueil.md", "Accueil.md", "x.md")).toBe("invalid_target");
    expect(await copy("Notes", "Notes", "Notes 1")).toBe("invalid_target");
    expect(await copy("Accueil.md", "Notes", "Accueil.txt")).toBe("invalid_name");
    expect(await copy("Accueil.md", "Notes", "a?.md")).toBe("invalid_name");
    expect(await copy("Accueil.md", "Notes", "lecture.md")).toBe("exists");
    expect(await copy(".obsidian", "", "x")).toBe("protected");
    a.control.opDelayMs = 20;
    const first = copy("Accueil.md", "Notes", "Un.md");
    expect(await copy("Accueil.md", "Notes", "Deux.md")).toBe("busy");
    expect(await first).toBe("ok");
    a.control.opDelayMs = 0;
    a.control.indexReady = false;
    expect(await copy("Accueil.md", "Notes", "Trois.md")).toBe("index_not_ready");
    a.control.indexReady = true;
    await sleep(5);
    expect(a.state.tree!.entries.length).toBe(before + 1);
    // An interrupted rename or move: busy.
    a.control.failApplyAfterMove = true;
    await a.backend.buildTags(a.root);
    await sleep(100);
    const plan = await a.backend.planMove(a.abs("Accueil.md"), a.root, "Ailleurs.md");
    await a.backend.applyPlan(plan.planId).catch(() => undefined);
    await sleep(20);
    expect(await copy("Notes", "", "Notes 9")).toBe("busy");
  });
});
