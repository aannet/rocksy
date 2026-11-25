// Copy, duplicate and the paste of a copied entry (docs/specs/tree-operations.md, I "Interface"). A copy only adds
// entries: open documents are not flushed and nothing is retargeted. The sidebar adds these entries to the menu
// registry; Paste is the entry of moveactions.ts, which calls `paste` here for a copied entry.
import { toApiError } from "./backend";
import type { MenuEntry } from "./contextmenu";
import type { DialogOptions } from "./dialog";
import { type ClipEntry, parentRel } from "./fileops";
import { t, tn } from "./i18n";
import { freeCopyName, siblingNames } from "./newname";
import { basename, joinAbs, samePath, toRel } from "./paths";
import { fileOpErrorMessage, type TreeActionsHost, whenListed } from "./treeactions";
import type { CopyResult, Tree } from "./types";

/** How many more names are tried when the backend answers that the one sent is taken. */
export const COPY_RETRIES = 20;

export interface CopyActionsHost extends TreeActionsHost {
  readonly fileOps: {
    readonly running: boolean;
    readonly clipboard: ClipEntry | null;
    copy(path: string): void;
  };
}

export interface CopyActionsDeps {
  host: CopyActionsHost;
  /** The application dialog (`askChoice` of dialog.ts). */
  askChoice(options: DialogOptions): Promise<string>;
  /** Shows an entry of the tree: folders above it expanded, scrolled into view. */
  reveal(rel: string): void;
}

export interface CopyActions {
  /** Copier (40) and Dupliquer (70). */
  entries: MenuEntry[];
  /** Coller with a copied entry, into `folder` (the vault root or a folder of the tree). */
  paste(folder: string): Promise<void>;
}

export function copyActions({ host, askChoice, reveal }: CopyActionsDeps): CopyActions {
  const sameVault = (root: string) => !!host.vaultRoot && samePath(host.vaultRoot, root);

  /**
   * Copies `source` into `folder` under the name the tree says is free (`keepName`: its own name if it is), trying the
   * next number while the backend answers `exists`; then reveals the copy, without opening it.
   */
  async function copy(source: string, folder: string, keepName: boolean): Promise<void> {
    const root = host.vaultRoot;
    if (host.fileOps.running) return host.toast(t("file-ops.errBusy"));
    const entryOf = (tree: Tree | null, rel: string) => tree?.entries.find((e) => e.path === rel);
    const rel = root ? toRel(root, source) : null;
    const entry = rel ? entryOf(host.tree, rel) : undefined;
    const into = root ? (samePath(folder, root) ? "" : toRel(root, folder)) : null;
    if (!root || !rel || !entry || into == null || (into && !entryOf(host.tree, into)?.isDir)) return host.toast(t("file-ops.errGone"));
    const kind = entry.isDir ? "folder" : "file";
    const name = basename(rel);
    /** Names the backend refused, lowercased: the tree may not show them yet. */
    const refused: string[] = [];
    let result: CopyResult | null = null;
    let sent = "";
    for (let attempt = 0; !result; attempt++) {
      const tree = host.tree;
      if (!sameVault(root) || !tree) return;
      const siblings = siblingNames(tree, into);
      for (const taken of refused) siblings.add(taken);
      sent = freeCopyName(name, kind, siblings, keepName);
      try {
        result = await host.backend.copyEntry(source, folder, sent);
      } catch (e) {
        const error = toApiError(e);
        if (error.code === "exists" && attempt < COPY_RETRIES) refused.push(sent.toLowerCase());
        else return host.toast(fileOpErrorMessage(error, "copyEntry"));
      }
    }
    const copied = into ? `${into}/${sent}` : sent;
    // The copy joins the tree with the listing that follows.
    const listed = whenListed(host, root, copied, entry.isDir);
    if (!result.complete) {
      await askChoice({
        title: t("file-ops.incompleteTitle"),
        lines: [
          tn("file-ops.incompleteText", result.files + result.folders, { name }),
          ...(result.error ? [fileOpErrorMessage(result.error, "copyEntry")] : []),
          t("file-ops.incompleteKept"),
        ],
        buttons: [{ id: "close", label: t("file-ops.close"), kind: "primary" }],
        cancelId: "close",
      });
    }
    if ((await listed) && sameVault(root)) reveal(copied);
  }

  return {
    entries: [
      {
        id: "file.copy",
        order: 40,
        label: "file-ops.copy",
        on: ["folder", "file"],
        run: (target) => {
          if (sameVault(target.root)) host.fileOps.copy(target.path);
        },
      },
      {
        id: "file.duplicate",
        order: 70,
        label: "file-ops.duplicate",
        on: ["folder", "file"],
        run: async (target) => {
          if (!sameVault(target.root)) return;
          const parent = parentRel(target.rel);
          await copy(target.path, parent ? joinAbs(target.root, parent) : target.root, false);
        },
      },
    ],
    async paste(folder) {
      const clip = host.fileOps.clipboard;
      if (clip?.mode === "copy") await copy(clip.path, folder, true);
    },
  };
}
