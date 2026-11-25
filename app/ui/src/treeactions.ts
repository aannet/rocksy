// The tree menu entries of lot E (docs/specs/tree-operations.md, "Actions of E"): new note, new folder, copy the
// path, show in the file explorer. A later lot writes a module like this one; the sidebar adds its entries.
import type { Backend } from "./backend";
import { toApiError } from "./backend";
import type { MenuEntry, MenuTarget } from "./contextmenu";
import type { NameDialogOptions } from "./dialog";
import { t, type TextKey } from "./i18n";
import type { EntryKind } from "./names";
import { firstFreeName, type NameProblem, newNameProblem, siblingNames } from "./newname";
import { samePath, toRel } from "./paths";
import type { ApiError, Tree } from "./types";

/** How long a creation waits for the listing that shows the new entry, before going on without it. */
export const LISTING_WAIT_MS = 15_000;

export interface TreeActionsHost {
  readonly backend: Backend;
  readonly vaultRoot: string | null;
  readonly tree: Tree | null;
  toast(message: string): void;
  openPath(path: string): Promise<unknown>;
  /** Calls `cb` after every change of `tree` or `vaultRoot`; returns the unsubscribe function. */
  onTreeChange(cb: () => void): () => void;
}

export interface TreeActionsDeps {
  host: TreeActionsHost;
  /** The name dialog (`askName` of dialog.ts). */
  askName(options: NameDialogOptions): Promise<boolean>;
  /** Shows an entry of the tree: folders above it expanded, scrolled into view. */
  reveal(rel: string): void;
}

export type Operation = "createNote" | "createFolder" | "copyPath" | "reveal" | "copyEntry";

const FAILED: Record<Operation, TextKey> = {
  createNote: "file-ops.noteFailed",
  createFolder: "file-ops.folderFailed",
  copyPath: "file-ops.copyFailed",
  reveal: "file-ops.revealFailed",
  copyEntry: "file-ops.copyEntryFailed",
};

/** The sentence for a refused or failed operation, from the code, the kind and the operation, never the message. */
export function fileOpErrorMessage(e: ApiError, operation: Operation): string {
  switch (e.code) {
    case "index_not_ready":
      return t("file-ops.errNotListed");
    case "busy":
      return t("file-ops.errBusy");
    case "exists":
      return t("file-ops.nameExists");
    case "protected":
      return t("file-ops.errProtected");
    case "invalid_target":
      return t(operation === "copyEntry" ? "file-ops.copyInvalidTarget" : "file-ops.errTarget");
    case "too_many":
      return operation === "copyEntry" ? t("file-ops.copyTooMany") : t(FAILED[operation], { message: e.message });
    case "invalid_name":
      return t("file-ops.errName", { message: e.message });
    default:
      return e.kind === "not_found" ? t("file-ops.errGone") : t(FAILED[operation], { message: e.message });
  }
}

const PROBLEMS: Record<NameProblem, TextKey> = {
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

/** Resolves true once a listing of the vault holds the entry; false if the vault changes or nothing comes. */
export function whenListed(host: TreeActionsHost, root: string, rel: string, isDir: boolean, timeoutMs = LISTING_WAIT_MS): Promise<boolean> {
  return new Promise((resolve) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let off: (() => void) | undefined;
    let done = false;
    const end = (listed: boolean) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      off?.();
      resolve(listed);
    };
    const check = () => {
      if (!host.vaultRoot || !samePath(host.vaultRoot, root)) return end(false);
      const tree = host.tree;
      if (tree && !tree.fromSnapshot && samePath(tree.root, root) && tree.entries.some((e) => e.isDir === isDir && e.path === rel)) end(true);
    };
    off = host.onTreeChange(check);
    timer = setTimeout(() => end(false), timeoutMs);
    // The event may have arrived before the answer of the command.
    check();
  });
}

export function treeActions({ host, askName, reveal }: TreeActionsDeps): MenuEntry[] {
  const sameVault = (root: string) => !!host.vaultRoot && samePath(host.vaultRoot, root);

  async function create(target: MenuTarget, kind: EntryKind): Promise<void> {
    const { root, rel: parent } = target;
    const note = kind === "file";
    const operation: Operation = note ? "createNote" : "createFolder";
    // Sibling names of the tree as it is now: computed once per tree, read at every keystroke.
    let seen: Tree | null = null;
    let names = new Set<string>();
    const siblings = () => {
      const tree = host.tree;
      if (tree !== seen) {
        seen = tree;
        names = tree && samePath(tree.root, root) ? siblingNames(tree, parent) : new Set();
      }
      return names;
    };
    let created: string | null = null;
    await askName({
      title: t(note ? "file-ops.newNote" : "file-ops.newFolder"),
      initial: firstFreeName(siblings(), t(note ? "file-ops.untitled" : "file-ops.untitledFolder"), kind),
      suffix: note ? ".md" : undefined,
      ok: t("file-ops.create"),
      cancel: t("file-ops.cancel"),
      check: (name) => {
        const problem = newNameProblem(root, siblings(), parent, name, kind);
        return problem ? t(PROBLEMS[problem]) : null;
      },
      submit: async (name) => {
        // The dialog belongs to the vault it was opened on.
        if (!sameVault(root)) return null;
        try {
          const answer = note ? await host.backend.createNote(target.path, name) : await host.backend.createFolder(target.path, name);
          created = answer.path;
        } catch (e) {
          const error = toApiError(e);
          if (error.code === "exists") return t("file-ops.nameExists");
          host.toast(fileOpErrorMessage(error, operation));
        }
        return null;
      },
    });
    const path = created as string | null;
    const rel = path && toRel(root, path);
    if (!path || !rel) return;
    // The entry joins the tree with the listing that follows: nothing acts on it before.
    const listed = await whenListed(host, root, rel, !note);
    if (!sameVault(root)) return;
    if (listed) reveal(rel);
    if (note) await host.openPath(path);
  }

  async function copy(target: MenuTarget, relative: boolean): Promise<void> {
    try {
      await host.backend.copyPath(target.path, relative);
      host.toast(t(relative ? "file-ops.relativePathCopied" : "file-ops.pathCopied"));
    } catch (e) {
      host.toast(fileOpErrorMessage(toApiError(e), "copyPath"));
    }
  }

  async function show(target: MenuTarget): Promise<void> {
    try {
      await host.backend.revealPath(target.path);
    } catch (e) {
      host.toast(fileOpErrorMessage(toApiError(e), "reveal"));
    }
  }

  return [
    { id: "file.newNote", order: 10, label: "file-ops.newNote", on: ["root", "folder"], run: (target) => create(target, "file") },
    { id: "file.newFolder", order: 20, label: "file-ops.newFolder", on: ["root", "folder"], run: (target) => create(target, "folder") },
    { id: "file.copyPath", order: 80, label: "file-ops.copyPath", on: ["root", "folder", "file"], run: (target) => copy(target, false) },
    { id: "file.copyRelativePath", order: 90, label: "file-ops.copyRelativePath", on: ["folder", "file"], run: (target) => copy(target, true) },
    { id: "file.reveal", order: 100, label: "file-ops.reveal", on: ["root", "folder", "file"], run: show },
  ];
}
