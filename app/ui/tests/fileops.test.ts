// Rename and move with link rewrite (docs/specs/link-update.md, G): the sequence of fileops.ts (flush and block, plan,
// preview only with warnings, apply, retargeting, quiet reload, undo, interrupted journal) driven against the mock
// backend, which answers the five commands with the refusals and shapes of the core (RN-13).
import { describe, expect, it } from "vitest";
import { Text } from "@codemirror/state";
import { createMock } from "../src/mock/mock";
import type { Backend } from "../src/backend";
import type { ApiError, ApplyResult, BackendEvents, FileOpJournal, MovePlan, Tree } from "../src/types";
import { DocSync, type SyncDoc, type Timers } from "../src/docsync";
import { decodeText } from "../src/eol";
import { FileOps, movedPath, moveErrorMessage, PREVIEW_LINES, previewLines, renameProblem, retargetRels } from "../src/fileops";
import { basename, joinAbs, samePath, stripExt, toRel } from "../src/paths";
import { createEditorState, lockEffect, pathEffect, pathOf } from "../src/editor/editor";
import { undoDepth } from "@codemirror/commands";

type Doc = SyncDoc & { text: Text; locked: boolean };

const tick = (ms = 0) => new Promise((r) => setTimeout(r, ms));

function next<K extends keyof BackendEvents>(backend: Backend, event: K): Promise<BackendEvents[K]> {
  return new Promise((resolve) => {
    const off = backend.on(event, (payload) => {
      off();
      resolve(payload);
    });
  });
}

function fakeTimers() {
  let n = 1;
  const pending = new Map<number, { fn: () => void; ms: number }>();
  const timers: Timers = {
    set: (fn, ms) => {
      pending.set(n, { fn, ms });
      return n++;
    },
    clear: (id) => void pending.delete(id),
  };
  return { timers, pending };
}

const FILES: Record<string, string> = {
  "Accueil.md": "Voir [[Plan]] et [[Projets/Plan|le plan]].\n",
  "Notes/Idées en vrac.md": "# Idées\n",
  "Notes/Lecture.md": "Rien ici.\n",
  "Projets/Plan.md": "# Plan\n\nVers [[Budget]].\n",
  "Projets/Budget.md": "# Budget\n",
};

interface Script {
  preview: boolean[];
  skipped: ("undo" | "close")[];
  journal: ("undo" | "dismiss" | "later")[];
  /** Runs while the preview is shown: between the plan and the apply. */
  onPreview?: () => void | Promise<void>;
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
  backend.on("tree-updated", (t) => (tree = t));
  const ready = next(backend, "tags-ready");
  await backend.buildTags(root);
  await ready;

  const clock = fakeTimers();
  const toasts: string[] = [];
  const docs: Doc[] = [];
  const reloaded: string[] = [];
  const locks: [string, boolean][] = [];
  const script: Script = { preview: [], skipped: [], journal: [] };
  const asked = { preview: [] as MovePlan[], skipped: [] as ApplyResult[], journal: [] as FileOpJournal[] };
  const sync = new DocSync<Doc>(
    {
      backend,
      autosave: () => true,
      textOf: (d) => (d.loaded ? d.text : null),
      applyDisk: (d, text) => (d.text = Text.of(text.split(/\r\n?|\n/))),
      refresh: () => undefined,
      saved: () => undefined,
      toast: (m) => toasts.push(m),
    },
    clock.timers,
  );
  const ops = new FileOps<Doc>({
    backend,
    sync,
    vaultRoot: () => root,
    docs: () => docs,
    setLocked: (d, locked) => {
      d.locked = locked;
      locks.push([basename(d.path), locked]);
    },
    retarget: (from, to) => {
      for (const d of docs) {
        const n = movedPath(d.path, from, to);
        if (n == null) continue;
        d.path = n;
        d.name = stripExt(basename(n));
      }
    },
    reloadQuietly: async (d) => {
      reloaded.push(d.path);
      await sync.reload(d);
    },
    toast: (m) => toasts.push(m),
    confirmWarnings: async (plan) => {
      asked.preview.push(plan);
      await script.onPreview?.();
      return script.preview.shift() ?? false;
    },
    showSkipped: async (result) => {
      asked.skipped.push(result);
      return script.skipped.shift() ?? "close";
    },
    askJournal: async (j) => {
      asked.journal.push(j);
      return script.journal.shift() ?? "later";
    },
  });
  const open = async (rel: string): Promise<Doc> => {
    const path = abs(rel);
    const fc = await backend.readFile(path);
    const dec = decodeText(fc.text);
    const doc: Doc = {
      path,
      name: stripExt(basename(path)),
      kind: "md",
      loaded: true,
      readOnly: fc.readOnly,
      error: null,
      saveError: null,
      retries: 0,
      mtimeMs: fc.mtimeMs,
      eol: dec.eol,
      eolMixed: dec.mixed,
      bom: dec.bom,
      dirty: false,
      saving: null,
      conflict: null,
      pendingExternal: null,
      timer: 0,
      text: Text.of(dec.text.split(/\r\n?|\n/)),
      locked: false,
    };
    docs.push(doc);
    return doc;
  };
  const type = (doc: Doc, s: string) => {
    doc.text = doc.text.replace(doc.text.length, doc.text.length, Text.of(s.split("\n")));
    doc.dirty = true;
    sync.scheduleAutosave(doc);
  };
  const text = (rel: string) => control.textOf(abs(rel));
  return { backend, control, root, abs, ops, sync, docs, open, type, text, toasts, reloaded, locks, script, asked, clock, tree: () => tree };
}

const settled = () => tick(40);
const code = (p: Promise<unknown>) =>
  p.then(
    () => "ok",
    (e: ApiError) => e.code ?? e.kind,
  );

describe("rename and move: the sequence", () => {
  it("renames a note, rewrites its links and applies at once when the plan has no warning (RN-3)", async () => {
    const t = await setup();
    const result = await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille de route.md");
    expect(result?.moved).toBe(true);
    expect(t.asked.preview).toHaveLength(0);
    expect(t.text("Accueil.md")).toBe("Voir [[Feuille de route]] et [[Projets/Feuille de route|le plan]].\n");
    expect(t.text("Projets/Plan.md")).toBeNull();
    expect(t.text("Projets/Feuille de route.md")).toBe("# Plan\n\nVers [[Budget]].\n");
    expect(t.toasts.at(-1)).toContain("2");
    expect(t.control.calls.filter((c) => c === "plan_move" || c === "apply_plan")).toEqual(["plan_move", "apply_plan"]);
    await settled();
    expect(t.tree().entries.some((e) => e.path === "Projets/Feuille de route.md")).toBe(true);
  });

  it("shows the preview only with warnings, and applies only when the user confirms (RN-3)", async () => {
    const t = await setup({ "Notes/Lecture.md": "[lien](../Projets/Plan.md)\n" });
    t.script.preview.push(false);
    expect(await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md")).toBeNull();
    expect(t.asked.preview).toHaveLength(1);
    expect(t.asked.preview[0].warnings).toEqual([{ kind: "not_rewritable", path: t.abs("Notes/Lecture.md"), count: 1 }]);
    expect(t.control.calls).not.toContain("apply_plan");
    expect(t.text("Projets/Plan.md")).toBe(FILES["Projets/Plan.md"]);
    t.script.preview.push(true);
    expect((await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md"))?.moved).toBe(true);
    expect(t.text("Notes/Lecture.md")).toBe("[lien](../Projets/Plan.md)\n");
    expect(t.text("Accueil.md")).toContain("[[Feuille]]");
  });

  it("saves every open document of the vault before the plan, locks the editors meanwhile and gives them back (RN-4, RN-5)", async () => {
    const t = await setup();
    const a = await t.open("Notes/Idées en vrac.md");
    const b = await t.open("Accueil.md");
    t.type(a, "\nnouvelle idée");
    t.control.calls.length = 0;
    const result = await t.ops.rename(t.abs("Projets/Budget.md"), "Budget 2027.md");
    expect(result?.moved).toBe(true);
    expect(t.control.calls.indexOf("save_file")).toBeGreaterThanOrEqual(0);
    expect(t.control.calls.indexOf("save_file")).toBeLessThan(t.control.calls.indexOf("plan_move"));
    expect(t.text("Notes/Idées en vrac.md")).toBe("# Idées\n\nnouvelle idée");
    expect(t.locks.filter(([, l]) => l).map(([n]) => n).sort()).toEqual(["Accueil.md", "Idées en vrac.md"]);
    expect(a.locked || b.locked).toBe(false);
    expect(a.suspended || b.suspended).toBe(false);
  });

  it("aborts before any change when a touched document stays unsaved, and a forced retry pending at that moment never runs (RN-4)", async () => {
    const t = await setup();
    const plan = await t.open("Projets/Plan.md");
    t.type(plan, "\nmodifié");
    // A forced save (overwrite after a conflict) failed and waits for its retry.
    t.control.failSaves = [{ kind: "io", message: "locked" }, { kind: "io", message: "locked" }];
    await t.sync.save(plan, true);
    expect(plan.saveError).toBe("io");
    expect(t.clock.pending.size).toBe(1);
    const result = await t.ops.rename(t.abs("Projets/Plan.md"), "Autre.md");
    expect(result).toBeNull();
    expect(t.toasts.at(-1)).toContain("Plan");
    expect(t.control.calls).not.toContain("apply_plan");
    expect(t.text("Projets/Plan.md")).toBe(FILES["Projets/Plan.md"]);
    // The forced retry was cancelled; what is pending now is an ordinary autosave.
    const saves = t.control.saves.length;
    for (const p of [...t.clock.pending.values()]) p.fn();
    await tick(30);
    expect(t.control.saves.slice(saves).every((s) => s.expectedMtimeMs != null)).toBe(true);
  });

  it("refuses a destination where a tab is still open, so its Recreate can never overwrite the moved note (RN-20)", async () => {
    const t = await setup();
    // A tab left for a note that another tool deleted: banner "deleted / Recreate".
    const stale = await t.open("Notes/Lecture.md");
    t.control.remove(t.abs("Notes/Lecture.md"));
    stale.path = t.abs("Notes/Ancienne.md");
    stale.name = "Ancienne";
    stale.conflict = "deleted";
    const moving = await t.open("Notes/Idées en vrac.md");
    const result = await t.ops.rename(t.abs("Notes/Idées en vrac.md"), "Ancienne.md");
    expect(result).toBeNull();
    expect(t.toasts.at(-1)).toContain("Ancienne");
    expect(t.control.calls).not.toContain("apply_plan");
    expect(moving.path).toBe(t.abs("Notes/Idées en vrac.md"));
    expect(t.text("Notes/Idées en vrac.md")).toBe(FILES["Notes/Idées en vrac.md"]);
    expect(moving.suspended || stale.suspended).toBe(false);
    // The same below a moved folder: a stale tab under the destination folder.
    stale.path = t.abs("Archives/Projets/Vieux.md");
    expect(await t.ops.move({ source: t.abs("Projets"), destParent: t.abs("Archives"), name: "Projets" })).toBeNull();
    expect(t.control.calls).not.toContain("apply_plan");
    // Once the tab is closed, the rename goes through.
    t.docs.splice(t.docs.indexOf(stale), 1);
    expect((await t.ops.rename(t.abs("Notes/Idées en vrac.md"), "Ancienne.md"))?.moved).toBe(true);
    // A case-only rename is not stopped by the documents of the item itself.
    await tick(60);
    const cased = await t.ops.rename(t.abs("Notes/Ancienne.md"), "ANCIENNE.md");
    expect(cased?.moved, t.toasts.at(-1)).toBe(true);
    expect(moving.path).toBe(t.abs("Notes/ANCIENNE.md"));
  });

  it("retargets the open documents of a moved folder and reloads the rewritten ones without the reloaded toast (RN-6, RN-7)", async () => {
    const t = await setup();
    const inside = await t.open("Projets/Plan.md");
    const home = await t.open("Accueil.md");
    const result = await t.ops.move({ source: t.abs("Projets"), destParent: t.abs("Notes"), name: "Projets" });
    expect(result?.moved).toBe(true);
    expect(inside.path).toBe(t.abs("Notes/Projets/Plan.md"));
    expect(home.path).toBe(t.abs("Accueil.md"));
    expect(t.reloaded).toEqual([t.abs("Accueil.md")]);
    expect(home.text.toString()).toBe("Voir [[Plan]] et [[Notes/Projets/Plan|le plan]].\n");
    expect(t.toasts.some((m) => /recharg|reloaded/i.test(m))).toBe(false);
    // A save of the moved document goes to its new path.
    t.type(inside, "\nsuite");
    await t.sync.save(inside);
    expect(t.control.saves.at(-1)?.path).toBe(t.abs("Notes/Projets/Plan.md"));
  });

  it("undoes the last operation: the notes and the place as they were (RN-11)", async () => {
    const t = await setup();
    await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md");
    await settled();
    expect(t.ops.journal?.canUndo).toBe(true);
    const doc = await t.open("Projets/Feuille.md");
    const undone = await t.ops.undo();
    expect(undone?.dest).toBe(t.abs("Projets/Plan.md"));
    expect(doc.path).toBe(t.abs("Projets/Plan.md"));
    for (const [rel, text] of Object.entries(FILES)) expect(t.text(rel), rel).toBe(text);
    expect(t.ops.journal?.state).toBe("undone");
    expect(t.ops.journal?.canUndo).toBe(false);
    await settled();
    expect(await t.ops.undo()).toBeNull();
  });

  it("offers an interrupted journal, refuses every mutating command until a decision, and undoes it (RN-10)", async () => {
    const t = await setup();
    const doc = await t.open("Projets/Plan.md");
    t.control.failApplyAfterMove = true;
    t.script.journal.push("later");
    expect(await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md")).toBeNull();
    await settled();
    expect(t.asked.journal).toHaveLength(1);
    expect(t.ops.journal?.state).toBe("interrupted");
    // The document followed the item, which is at the destination.
    expect(doc.path).toBe(t.abs("Projets/Feuille.md"));
    expect(await code(t.backend.createNote(t.root, "Nouvelle"))).toBe("busy");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "Maison.md"))).toBe("busy");
    t.script.journal.push("undo");
    await t.ops.reopenJournal();
    expect(doc.path).toBe(t.abs("Projets/Plan.md"));
    expect(t.text("Projets/Plan.md")).toBe(FILES["Projets/Plan.md"]);
    await settled();
    expect(await code(t.backend.createNote(t.root, "Nouvelle"))).toBe("ok");
  });

  it("dismisses an interrupted journal: the files stay as they are, the documents follow the item", async () => {
    const t = await setup();
    const doc = await t.open("Projets/Plan.md");
    t.control.failApplyAfterMove = true;
    t.script.journal.push("dismiss");
    await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md");
    await settled();
    expect(t.ops.journal).toBeNull();
    expect(doc.path).toBe(t.abs("Projets/Feuille.md"));
    expect(t.text("Projets/Feuille.md")).toBe(FILES["Projets/Plan.md"]);
    // Links were not rewritten (the apply stopped before): the dialog said so.
    expect(t.text("Accueil.md")).toBe(FILES["Accueil.md"]);
  });

  it("never replaces unsaved text when it reloads a rewritten or restored note: the document goes to the external conflict (RN-18)", async () => {
    const t = await setup();
    // A document opened while the preview is shown (the operation did not hold it), typed into before the apply.
    t.control.moveWarnings = [{ kind: "canvas_unchecked", path: null, count: 1 }];
    t.script.preview.push(true);
    let late: Doc | null = null;
    t.script.onPreview = async () => {
      late = await t.open("Accueil.md");
      t.type(late, "\ntapé pendant l'aperçu");
    };
    expect((await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md"))?.moved).toBe(true);
    const home = late as unknown as Doc;
    expect(t.text("Accueil.md")).toContain("[[Feuille]]");
    expect(home.text.toString()).toContain("tapé pendant l'aperçu");
    expect(home.conflict).toBe("external");
    await settled();
    // An undo whose save of a restored note failed (file locked): the restored note is not reloaded over the text.
    home.conflict = null;
    await t.sync.reload(home);
    t.type(home, "\nencore");
    t.control.failSaves = [{ kind: "io", message: "locked" }];
    const undone = await t.ops.undo();
    expect(undone?.edited).toContain(t.abs("Accueil.md"));
    expect(t.text("Accueil.md")).toBe(FILES["Accueil.md"]);
    expect(home.text.toString()).toContain("encore");
    expect(home.conflict).toBe("external");
    expect(home.suspended).toBe(false);
  });

  it("lists the notes not updated and can undo from there", async () => {
    const t = await setup();
    t.control.moveWarnings = [{ kind: "canvas_unchecked", path: null, count: 1 }];
    t.script.preview.push(true);
    // Another program changes a note to rewrite between the plan and the apply.
    t.script.onPreview = () => t.control.setFile(t.abs("Accueil.md"), "Autre texte [[Plan]]\n");
    t.script.skipped.push("undo");
    const result = await t.ops.rename(t.abs("Projets/Plan.md"), "Feuille.md");
    expect(result?.skipped).toEqual([{ path: t.abs("Accueil.md"), reason: "changed" }]);
    expect(t.asked.skipped).toHaveLength(1);
    expect(t.text("Accueil.md")).toBe("Autre texte [[Plan]]\n");
    // The undo the dialog asked for runs once the documents are released.
    await settled();
    await settled();
    expect(t.text("Projets/Plan.md")).toBe(FILES["Projets/Plan.md"]);
    expect(t.ops.journal?.state).toBe("undone");
  });
});

describe("cut and paste", () => {
  it("does nothing into the entry's own folder, moves into another one and empties the clipboard (RN-12)", async () => {
    const t = await setup();
    t.ops.cut(t.abs("Projets/Budget.md"));
    expect(await t.ops.paste(t.abs("Projets"))).toBeNull();
    expect(t.control.calls).not.toContain("plan_move");
    const result = await t.ops.paste(t.abs("Notes"));
    expect(result?.dest).toBe(t.abs("Notes/Budget.md"));
    expect(t.ops.clipboard).toBeNull();
    expect(t.text("Projets/Plan.md")).toBe("# Plan\n\nVers [[Budget]].\n");
  });

  it("gives exists for a taken name and moves nothing (RN-12)", async () => {
    const t = await setup();
    await t.backend.createNote(t.abs("Notes"), "Budget");
    await settled();
    t.ops.cut(t.abs("Projets/Budget.md"));
    expect(await t.ops.paste(t.abs("Notes"))).toBeNull();
    expect(t.text("Projets/Budget.md")).toBe(FILES["Projets/Budget.md"]);
    expect(t.ops.clipboard?.path).toBe(t.abs("Projets/Budget.md"));
    expect(t.toasts.at(-1)).toBe(moveErrorMessage({ kind: "conflict", message: "", code: "exists" }));
  });

  it("the clipboard follows a move of its entry and is emptied when the vault changes", async () => {
    const t = await setup();
    t.ops.cut(t.abs("Projets/Budget.md"));
    await t.ops.move({ source: t.abs("Projets"), destParent: t.abs("Notes"), name: "Projets" });
    expect(t.ops.clipboard?.path).toBe(t.abs("Notes/Projets/Budget.md"));
    t.ops.vaultChanged();
    expect(t.ops.clipboard).toBeNull();
  });
});

describe("mock parity (RN-13)", () => {
  it("refuses like the core: stale plans, case and names, the vault root, busy, a save to a moved-away path (RN-2, RN-8)", async () => {
    const t = await setup();
    const first = await t.backend.planMove(t.abs("Accueil.md"), t.root, "Maison.md");
    const second = await t.backend.planMove(t.abs("Accueil.md"), t.root, "Home.md");
    expect(await code(t.backend.applyPlan(first.planId))).toBe("plan_stale");
    // The kept plan went with that apply.
    expect(await code(t.backend.applyPlan(second.planId))).toBe("plan_stale");
    t.control.planTtlMs = 0;
    const old = await t.backend.planMove(t.abs("Accueil.md"), t.root, "Maison.md");
    expect(await code(t.backend.applyPlan(old.planId))).toBe("plan_stale");
    t.control.planTtlMs = 120_000;
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "Accueil.txt"))).toBe("invalid_name");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "a#b.md"))).toBe("invalid_name");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "Accueil.md"))).toBe("invalid_target");
    expect(await code(t.backend.planMove(t.abs("Projets"), t.abs("Projets"), "Projets"))).toBe("invalid_target");
    expect(await code(t.backend.planMove(t.root, t.root, "x"))).toBe("protected");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.abs("Projets"), "plan.md"))).toBe("exists");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.abs("Accueil.md"), "x.md"))).toBe("invalid_target");
    // Case-only rename: allowed, rewrites nothing.
    const caseOnly = await t.backend.planMove(t.abs("Accueil.md"), t.root, "accueil.md");
    expect(caseOnly.editedNotes).toBe(0);
    // A save to a moved-away path, forced or not.
    const moved = await t.backend.planMove(t.abs("Projets/Budget.md"), t.abs("Notes"), "Budget.md");
    await t.backend.applyPlan(moved.planId);
    expect(await code(t.backend.saveFile(t.abs("Projets/Budget.md"), "x"))).toBe("gone");
    expect(await code(t.backend.saveFile(t.abs("Projets/Budget.md"), "x", 1))).toBe("gone");
    // Until the listing that follows, plans wait for the index and the new path is unknown.
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "Maison.md"))).toBe("index_not_ready");
    await settled();
    expect(await code(t.backend.planMove(t.abs("Notes/Budget.md"), t.root, "Budget.md"))).toBe("ok");
    expect(await code(t.backend.fileOpJournal("D:\\Ailleurs"))).toBe("not_allowed");
    expect(await code(t.backend.undoFileOp("D:\\Ailleurs"))).toBe("protected");
  });

  it("answers busy while an operation runs", async () => {
    const t = await setup();
    t.control.opDelayMs = 30;
    const plan = t.backend.planMove(t.abs("Accueil.md"), t.root, "Maison.md");
    expect(await code(t.backend.planMove(t.abs("Accueil.md"), t.root, "Home.md"))).toBe("busy");
    expect(await code(t.backend.createNote(t.root, "x"))).toBe("busy");
    await plan;
  });

  it("returns the shapes of the contract and emits tree-updated after a move", async () => {
    const t = await setup();
    const plan = await t.backend.planMove(t.abs("Projets/Plan.md"), t.abs("Projets"), "P.md");
    expect(Object.keys(plan).sort()).toEqual(["dest", "editedNotes", "isDir", "movedFiles", "planId", "rewrittenLinks", "source", "touched", "warnings"]);
    expect(plan.touched.map((p) => toRel(t.root, p)).sort()).toEqual(["Accueil.md", "Projets/Plan.md"]);
    const updated = next(t.backend, "tree-updated");
    const result = await t.backend.applyPlan(plan.planId);
    expect(Object.keys(result).sort()).toEqual(["dest", "edited", "moved", "skipped", "source"]);
    expect((await updated).entries.some((e) => e.path === "Projets/P.md")).toBe(true);
    const j = await t.backend.fileOpJournal(t.root);
    expect(j && Object.keys(j).sort()).toEqual(["canUndo", "createdMs", "dest", "edits", "id", "phase", "source", "state"]);
    expect(j?.state).toBe("done");
    await t.backend.dismissFileOp(t.root);
    expect(await t.backend.fileOpJournal(t.root)).toBeNull();
  });
});

describe("editor state", () => {
  it("a new note path keeps the selection and the undo history (RN-9)", () => {
    const host = { onUpdate: () => undefined } as never;
    let state = createEditorState("# Plan\n", "C:\\V\\a\\Plan.md", host);
    state = state.update({ changes: { from: 7, insert: "texte" }, selection: { anchor: 9 } }).state;
    expect(undoDepth(state)).toBe(1);
    // Locked during the operation, then the new path, then unlocked: nothing else changes.
    state = state.update({ effects: lockEffect(state, true)! }).state;
    expect(state.update({ changes: { from: 0, insert: "X" } }).state.doc.toString()).toBe("# Plan\ntexte");
    state = state.update({ effects: pathEffect(host, "C:\\V\\b\\Feuille.md") }).state;
    state = state.update({ effects: lockEffect(state, false)! }).state;
    expect(pathOf(state)).toBe("C:\\V\\b\\Feuille.md");
    expect(state.selection.main.head).toBe(9);
    expect(undoDepth(state)).toBe(1);
    expect(state.doc.toString()).toBe("# Plan\ntexte");
  });
});

describe("pure helpers", () => {
  const tree: Tree = {
    root: "C:\\V",
    fromSnapshot: false,
    entries: [
      { path: "a", isDir: true },
      { path: "a/Note.md", isDir: false },
      { path: "a/Other.md", isDir: false },
      { path: "a/img.png", isDir: false },
    ],
  };
  it("judges a rename like the core: rules, case-only, siblings, path length", () => {
    expect(renameProblem(tree, "a/Note.md", false, "New")).toBeNull();
    expect(renameProblem(tree, "a/Note.md", false, "note")).toBeNull();
    expect(renameProblem(tree, "a/Note.md", false, "other")).toBe("exists");
    expect(renameProblem(tree, "a/Note.md", false, "a#b")).toBe("link_char");
    expect(renameProblem(tree, "a/Note.md", false, "")).toBe("empty");
    expect(renameProblem(tree, "a/img.png", false, "Note")).toBeNull();
    expect(renameProblem(tree, "a", true, "x".repeat(250))).toBe("path_too_long");
  });
  it("groups the warnings of the preview by kind, at most twenty lines each", () => {
    const plan: MovePlan = {
      planId: "p",
      source: "C:\\V\\a\\Note.md",
      dest: "C:\\V\\a\\New.md",
      isDir: false,
      movedFiles: 1,
      editedNotes: 3,
      rewrittenLinks: 4,
      touched: [],
      warnings: [
        ...Array.from({ length: PREVIEW_LINES + 3 }, (_, i) => ({ kind: "not_rewritable" as const, path: `C:\\V\\n${i}.md`, count: 1 })),
        { kind: "canvas", path: "C:\\V\\c.canvas", count: 2 },
        { kind: "canvas_unchecked", path: null, count: 7 },
      ],
    };
    const { lines, items } = previewLines(plan, "C:\\V");
    expect(lines[0]).toMatch(/3/);
    expect(items.filter((i) => i.startsWith("n"))).toHaveLength(PREVIEW_LINES);
    expect(items.some((i) => i.includes("3"))).toBe(true);
    expect(items).toContain("c.canvas (2)");
    expect(items.length).toBe(1 + PREVIEW_LINES + 1 + 2 + 2);
  });
  it("moves paths and stored folders under the moved item only", () => {
    expect(movedPath("C:\\V\\a\\Note.md", "C:\\V\\a", "C:\\V\\z\\a")).toBe("C:\\V\\z\\a\\Note.md");
    expect(movedPath("C:\\V\\ab\\Note.md", "C:\\V\\a", "C:\\V\\z")).toBeNull();
    expect(samePath(movedPath("C:\\V\\a", "C:\\V\\a", "C:\\V\\b")!, "C:\\V\\b")).toBe(true);
    expect(retargetRels(["a", "a/b", "ab", "c"], "a", "z/a")).toEqual(["z/a", "z/a/b", "ab", "c"]);
  });
});
