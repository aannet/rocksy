// Rename and move with link rewrite, undo, the interrupted journal (docs/specs/link-update.md, G), and the shared
// "Open documents" sequence of docs/specs/tree-operations.md (flush and block, retargeting). No DOM here: the
// application supplies the editors, the dialogs and the retargeting of its panes; the tests drive this module with the
// mock backend.
//
// Entry points for the interface: `rename(path, name)`, `cut(path)`, `copy(path)` and `paste(folder)` of a cut entry
// (the tree menu; the paste of a copied entry is in copyactions.ts),
// `undo()` and `reopenJournal()` (palette), `checkJournal()` (after the tree of a vault arrives).
import type { Backend } from "./backend";
import { toApiError } from "./backend";
import type { DocSync, SyncDoc } from "./docsync";
import { formatNumber, t, type TextKey, tn } from "./i18n";
import { type EntryKind, extensionOf, validateName } from "./names";
import { basename, joinAbs, samePath, toRel } from "./paths";
import type { ApiError, ApplyResult, FileOpJournal, MovePlan, MoveWarning, Tree } from "./types";

/** Longest absolute path a file operation may create, in UTF-16 units (as in the core). */
export const MAX_PATH_UNITS = 259;
/** Lines per warning kind in the preview before "and N more". */
export const PREVIEW_LINES = 20;

/** The in-app clipboard, shared by cut (G) and copy (I). */
export type ClipEntry = { mode: "cut" | "copy"; path: string };

export interface FileOpsHost<D extends SyncDoc> {
  readonly backend: Pick<Backend, "planMove" | "applyPlan" | "fileOpJournal" | "undoFileOp" | "dismissFileOp" | "readFile">;
  readonly sync: DocSync<D>;
  vaultRoot(): string | null;
  /** Every open document. */
  docs(): D[];
  /** Locks the editor of a document, or gives it back its own read-only state. */
  setLocked(doc: D, locked: boolean): void;
  /** Open documents, tabs, session, expanded folders, highlight and clipboard follow `from` (a file or a folder) to `to`. */
  retarget(from: string, to: string): void;
  /** Reloads a document from disk, without the "reloaded" toast. */
  reloadQuietly(doc: D): Promise<void>;
  toast(message: string): void;
  /** Preview of a plan with warnings: true to apply anyway. */
  confirmWarnings(plan: MovePlan): Promise<boolean>;
  /** Notes not updated by an apply (`canUndo`) or an undo. */
  showSkipped(result: ApplyResult, canUndo: boolean): Promise<"undo" | "close">;
  /** The interrupted journal: undo it, dismiss it (confirmed), or decide later. */
  askJournal(journal: FileOpJournal): Promise<"undo" | "dismiss" | "later">;
  /** `running` changed (the editable titles follow it). */
  runningChanged?(): void;
}

/** The sentence for a refused or failed rename, move or undo, chosen on the stable code (never the message). */
export function moveErrorMessage(e: ApiError): string {
  switch (e.code) {
    case "index_not_ready":
      return t("file-ops.moveIndexNotReady");
    case "plan_stale":
      return t("file-ops.movePlanStale");
    case "busy":
      return t("file-ops.errBusy");
    case "exists":
      return t("file-ops.moveExists");
    case "protected":
      return t("file-ops.errProtected");
    case "invalid_target":
      return t("file-ops.moveInvalidTarget");
    case "invalid_name":
      return t("file-ops.errName", { message: e.message });
    case "too_many":
      return t("file-ops.moveTooMany");
    default:
      return e.kind === "not_found" ? t("file-ops.errGone") : t("file-ops.moveFailed", { message: e.message });
  }
}

export type RenameProblem = ReturnType<typeof validateName> | "path_too_long" | "exists";

/** Folder part of a vault-relative path (`""` at the root). */
export function parentRel(rel: string): string {
  const i = rel.lastIndexOf("/");
  return i < 0 ? "" : rel.slice(0, i);
}

/**
 * What the tree says about renaming the entry `rel` to `typed` (the stem of a file, the name of a folder): the shared
 * rules, the path length (the longest descendant for a folder) and the names of the other entries of its folder,
 * case-insensitive, the entry itself excluded so that a case-only rename is possible. The backend checks again.
 */
export function renameProblem(tree: Tree, rel: string, isDir: boolean, typed: string): RenameProblem | null {
  const kind: EntryKind = isDir ? "folder" : "file";
  const reason = validateName(typed, kind);
  if (reason) return reason;
  const name = isDir ? typed : typed + extensionOf(basename(rel));
  const parent = parentRel(rel);
  const next = parent ? `${parent}/${name}` : name;
  let longest = joinAbs(tree.root, next).length;
  if (isDir) {
    for (const e of tree.entries) if (e.path.startsWith(rel + "/")) longest = Math.max(longest, joinAbs(tree.root, next + e.path.slice(rel.length)).length);
  }
  if (longest > MAX_PATH_UNITS) return "path_too_long";
  const wanted = next.toLowerCase();
  const self = rel.toLowerCase();
  return tree.entries.some((e) => e.path.toLowerCase() === wanted && e.path.toLowerCase() !== self) ? "exists" : null;
}

const PROBLEM_TEXT: Record<NonNullable<RenameProblem>, TextKey> = {
  empty: "file-ops.nameEmpty",
  too_long: "file-ops.nameTooLong",
  control: "file-ops.nameControl",
  forbidden_char: "file-ops.nameForbidden",
  link_char: "file-ops.nameLinkChar",
  leading_dot: "file-ops.nameLeadingDot",
  edge_space: "file-ops.nameEdgeSpace",
  trailing_dot: "file-ops.nameTrailingDot",
  reserved: "file-ops.nameReserved",
  path_too_long: "file-ops.namePathTooLong",
  exists: "file-ops.nameExists",
};

/** The message shown under the name field for a problem. */
export function renameProblemText(p: NonNullable<RenameProblem>): string {
  return t(PROBLEM_TEXT[p]);
}

const WARNING_TITLE: Record<MoveWarning["kind"], TextKey> = {
  not_rewritable: "file-ops.warnNotRewritable",
  now_resolved: "file-ops.warnNowResolved",
  canvas: "file-ops.warnCanvas",
  canvas_unchecked: "file-ops.warnCanvasUnchecked",
};

/** `path` after `from` moved to `to` (the path itself or one below it), or null when it did not move. */
export function movedPath(path: string, from: string, to: string): string | null {
  if (samePath(path, from)) return to;
  const rel = toRel(from, path);
  return rel == null ? null : joinAbs(to, rel);
}

/** Vault-relative folder paths (stored expanded folders) after `fromRel` moved to `toRel`. */
export function retargetRels(rels: readonly string[], fromRel: string, toRel: string): string[] {
  return rels.map((r) => (r === fromRel ? toRel : r.startsWith(fromRel + "/") ? toRel + r.slice(fromRel.length) : r));
}

/** The lines of the preview: counts, then the warnings grouped by kind, at most `PREVIEW_LINES` each. */
export function previewLines(plan: MovePlan, root: string | null): { lines: string[]; items: string[] } {
  const lines = [
    tn("file-ops.previewNotes", plan.editedNotes, { links: tn("file-ops.previewLinks", plan.rewrittenLinks) }),
    t("file-ops.previewWarned"),
  ];
  const items: string[] = [];
  const shown = (p: string | null) => (p == null ? "" : root && toRel(root, p) != null ? toRel(root, p)! : p);
  const kinds: MoveWarning["kind"][] = ["not_rewritable", "now_resolved", "canvas", "canvas_unchecked"];
  for (const kind of kinds) {
    const list = plan.warnings.filter((w) => w.kind === kind);
    if (!list.length) continue;
    items.push(t(WARNING_TITLE[kind]));
    for (const w of list.slice(0, PREVIEW_LINES)) {
      items.push(w.path == null ? tn("file-ops.warnUnchecked", w.count) : t("file-ops.warnLine", { path: shown(w.path), count: formatNumber(w.count) }));
    }
    if (list.length > PREVIEW_LINES) items.push(tn("file-ops.warnMore", list.length - PREVIEW_LINES));
  }
  return { lines, items };
}

export class FileOps<D extends SyncDoc> {
  private busy = false;
  /** The journal of the open vault as last read, or null. */
  journal: FileOpJournal | null = null;
  private clip: ClipEntry | null = null;
  private clipListeners = new Set<() => void>();

  constructor(private host: FileOpsHost<D>) {}

  /** An operation of this window is running (its documents are held). */
  get running(): boolean {
    return this.busy;
  }

  set running(value: boolean) {
    this.busy = value;
    this.host.runningChanged?.();
  }

  // ---------------------------------------------------------------- clipboard (cut and copy)

  get clipboard(): ClipEntry | null {
    return this.clip;
  }

  setClipboard(entry: ClipEntry | null): void {
    this.clip = entry;
    for (const cb of this.clipListeners) cb();
  }

  onClipboardChange(cb: () => void): () => void {
    this.clipListeners.add(cb);
    return () => void this.clipListeners.delete(cb);
  }

  /** Couper: the entry is moved by the next paste. */
  cut(path: string): void {
    this.setClipboard({ mode: "cut", path });
  }

  /** Copier: the entry is copied by every following paste (copyactions.ts); the clipboard keeps it. */
  copy(path: string): void {
    this.setClipboard({ mode: "copy", path });
  }

  /** The clipboard follows a move, and is emptied when the vault changes. */
  private clipFollows(from: string, to: string): void {
    if (!this.clip) return;
    const next = movedPath(this.clip.path, from, to);
    if (next != null) this.setClipboard({ ...this.clip, path: next });
  }

  vaultChanged(): void {
    this.journal = null;
    if (this.clip) this.setClipboard(null);
  }

  // ---------------------------------------------------------------- operations

  /** Renames the entry `path` to `name` (full name: a file keeps its extension). */
  rename(path: string, name: string): Promise<ApplyResult | null> {
    const root = this.host.vaultRoot();
    const rel = root ? toRel(root, path) : null;
    if (!root || rel == null) return Promise.resolve(null);
    const parent = parentRel(rel);
    return this.move({ source: path, destParent: parent ? joinAbs(root, parent) : root, name });
  }

  /** Coller with a cut entry: moves it into `folder` under the same name; pasting into its own folder does nothing. */
  async paste(folder: string): Promise<ApplyResult | null> {
    const clip = this.clip;
    const root = this.host.vaultRoot();
    if (!clip || clip.mode !== "cut" || !root) return null;
    const rel = toRel(root, clip.path);
    if (rel == null) return null;
    const parent = parentRel(rel);
    if (samePath(parent ? joinAbs(root, parent) : root, folder)) return null;
    const result = await this.move({ source: clip.path, destParent: folder, name: basename(clip.path) });
    if (result?.moved) this.setClipboard(null);
    return result;
  }

  /** The sequence of docs/specs/link-update.md, G "Interface": flush and block, plan, abort on an unsaved touched document, preview only with warnings, apply, retarget and reload, toast. */
  async move(req: { source: string; destParent: string; name: string }): Promise<ApplyResult | null> {
    const root = this.host.vaultRoot();
    if (!root) return null;
    if (this.running) {
      this.host.toast(t("file-ops.errBusy"));
      return null;
    }
    this.running = true;
    const held = await this.hold(root);
    /** What runs once the documents are released (it may start another operation). */
    let then: "undo" | "journal" | null = null;
    try {
      let plan: MovePlan;
      try {
        plan = await this.host.backend.planMove(req.source, req.destParent, req.name);
      } catch (e) {
        this.host.toast(moveErrorMessage(toApiError(e)));
        return null;
      }
      // Every open document, also one opened while the plan was made (not held, so maybe typed into).
      const blocking = this.host.docs().find((d) => (this.host.sync.unsaved(d) || !!d.conflict) && this.isTouched(d.path, plan));
      if (blocking) {
        this.host.toast(t("file-ops.moveUnsaved", { name: blocking.name }));
        return null;
      }
      // A tab is still open at the destination or below it (RN-20). The plan refuses a destination that exists, so
      // this is a tab left for a file that is gone: after the move two tabs would share the path, and its
      // "Recreate" (a forced save) would write its old text over the note that was moved there.
      const occupying = this.host.docs().find((d) => movedPath(d.path, plan.dest, plan.dest) != null && movedPath(d.path, plan.source, plan.source) == null);
      if (occupying) {
        this.host.toast(t("file-ops.moveOccupied", { name: occupying.name }));
        return null;
      }
      if (plan.warnings.length && !(await this.host.confirmWarnings(plan))) return null;
      let result: ApplyResult;
      try {
        result = await this.host.backend.applyPlan(plan.planId);
      } catch (e) {
        if (await this.failed(toApiError(e), plan.source, plan.dest)) then = "journal";
        return null;
      }
      await this.settle(result);
      void this.readJournal();
      this.host.toast(result.skipped.length ? tn("file-ops.moveDonePartial", result.edited.length) : tn("file-ops.moveDone", plan.rewrittenLinks));
      if (result.skipped.length && (await this.host.showSkipped(result, true)) === "undo") then = "undo";
      return result;
    } finally {
      this.release(held.docs);
      this.running = false;
      if (then === "undo") void this.undo();
      else if (then === "journal") void this.reopenJournal();
    }
  }

  /** Annuler le dernier renommage ou déplacement (also an interrupted one). */
  async undo(): Promise<ApplyResult | null> {
    const root = this.host.vaultRoot();
    if (!root) return null;
    if (this.running) {
      this.host.toast(t("file-ops.errBusy"));
      return null;
    }
    this.running = true;
    const held = await this.hold(root);
    try {
      const before = await this.readJournal();
      let result: ApplyResult;
      try {
        result = await this.host.backend.undoFileOp(root);
      } catch (e) {
        const err = toApiError(e);
        this.host.toast(err.kind === "not_found" ? t("file-ops.undoNothing") : t("file-ops.undoFailed", { reason: moveErrorMessage(err) }));
        // Part of the undo may have run: the documents follow the item wherever it is now.
        if (before?.source && before.dest) await this.relocate(before.dest, before.source);
        await this.readJournal();
        return null;
      }
      await this.settle(result);
      await this.readJournal();
      this.host.toast(t("file-ops.undoDone"));
      if (result.skipped.length) await this.host.showSkipped(result, false);
      return result;
    } finally {
      this.release(held.docs);
      this.running = false;
    }
  }

  /** After the tree of a vault arrives: an interrupted journal opens its dialog. */
  async checkJournal(): Promise<void> {
    const j = await this.readJournal();
    if (j?.state === "interrupted") await this.reopenJournal();
  }

  /** The dialog of the interrupted journal (also from the palette after Escape). */
  async reopenJournal(): Promise<void> {
    const j = this.journal;
    const root = this.host.vaultRoot();
    if (!j || j.state !== "interrupted" || !root) return;
    const choice = await this.host.askJournal(j);
    if (choice === "undo") await this.undo();
    else if (choice === "dismiss") {
      try {
        await this.host.backend.dismissFileOp(root);
        this.host.toast(t("file-ops.journalDismissed"));
        // The files stay where they are: open documents follow the item if it is at the destination.
        if (j.source && j.dest) await this.relocate(j.source, j.dest);
      } catch (e) {
        this.host.toast(moveErrorMessage(toApiError(e)));
      }
      await this.readJournal();
    }
  }

  /** Reads the journal of the open vault again (null when none, or when it cannot be read). */
  async readJournal(): Promise<FileOpJournal | null> {
    const root = this.host.vaultRoot();
    if (!root) return (this.journal = null);
    try {
      const j = await this.host.backend.fileOpJournal(root);
      if (this.host.vaultRoot() === root) this.journal = j;
      return j;
    } catch {
      return null;
    }
  }

  // ---------------------------------------------------------------- open documents

  /** Steps 1 to 3: lock every editor of the vault, flush each document, suspend its saving. */
  private async hold(root: string): Promise<{ docs: D[] }> {
    const docs = this.host.docs().filter((d) => toRel(root, d.path) != null);
    for (const d of docs) this.host.setLocked(d, true);
    await Promise.all(docs.map((d) => this.host.sync.suspend(d)));
    return { docs };
  }

  /** Step 5, last part: each editor gets its own read-only state back, saving resumes. */
  private release(docs: D[]): void {
    for (const d of docs) {
      this.host.setLocked(d, false);
      this.host.sync.resume(d);
    }
  }

  private isTouched(path: string, plan: MovePlan): boolean {
    return movedPath(path, plan.source, plan.source) != null || plan.touched.some((p) => samePath(p, path));
  }

  /**
   * Step 5: retarget what moved, reload the rewritten (or restored) open notes quietly. A document holding unsaved text
   * (one the operation did not hold, or whose save failed before an undo) is not reloaded: it goes to the `external`
   * conflict (RN-18).
   */
  private async settle(result: ApplyResult): Promise<void> {
    if (result.moved) this.retarget(result.source, result.dest);
    for (const path of result.edited) {
      const doc = this.host.docs().find((d) => samePath(d.path, path));
      if (doc && doc.loaded) await this.host.sync.reloadRewritten(doc, (d) => this.host.reloadQuietly(d));
    }
  }

  private retarget(from: string, to: string): void {
    this.host.retarget(from, to);
    this.clipFollows(from, to);
  }

  /**
   * An apply failed: the message, then the journal; once its header is written the item may have moved. True when the
   * journal is interrupted: its dialog is shown once the documents are released (it may run an undo).
   */
  private async failed(err: ApiError, source: string, dest: string): Promise<boolean> {
    this.host.toast(moveErrorMessage(err));
    const j = await this.readJournal();
    if (j?.state !== "interrupted") return false;
    await this.relocate(source, dest);
    return true;
  }

  /** Open documents at or under `from` follow to `to` when the item is found there and no longer at `from`. */
  private async relocate(from: string, to: string): Promise<void> {
    const doc = this.host.docs().find((d) => movedPath(d.path, from, to) != null);
    if (!doc) return;
    const exists = async (p: string) => {
      try {
        await this.host.backend.readFile(p);
        return true;
      } catch (e) {
        return toApiError(e).kind !== "not_found";
      }
    };
    const next = movedPath(doc.path, from, to)!;
    if (!(await exists(doc.path)) && (await exists(next))) this.retarget(from, to);
  }
}
