// The tree menu entries of lot G (docs/specs/link-update.md, G "Interface"): cut, paste, rename. The sequences live in
// fileops.ts and in the application; the sidebar adds these entries to the menu registry.
import type { MenuEntry, MenuTarget } from "./contextmenu";
import type { NameDialogOptions } from "./dialog";
import { type ClipEntry, parentRel, renameProblem, renameProblemText } from "./fileops";
import { t } from "./i18n";
import { extensionOf } from "./names";
import { basename, isMarkdownPath, joinAbs, samePath, toRel } from "./paths";
import type { Tree } from "./types";

export interface MoveActionsHost {
  readonly vaultRoot: string | null;
  readonly fileOps: {
    readonly clipboard: ClipEntry | null;
    cut(path: string): void;
    paste(folder: string): Promise<unknown>;
  };
  renameEntry(path: string, isDir: boolean): Promise<void>;
}

export interface RenameHost {
  readonly vaultRoot: string | null;
  readonly tree: Tree | null;
  readonly fileOps: { readonly running: boolean; rename(path: string, name: string): Promise<unknown> };
  toast(message: string): void;
}

export interface RenameDeps {
  host: RenameHost;
  /** The name dialog (`askName` of dialog.ts). */
  askName(options: NameDialogOptions): Promise<boolean>;
}

/**
 * Rename of a file or a folder of the open vault listed in the tree: the name dialog (a file: the stem, its extension
 * shown beside; a folder: the whole name), then the rename sequence. A case-only change is accepted; an unchanged name
 * does nothing; a dialog whose vault is no longer open sends nothing.
 */
export async function askRename({ host, askName }: RenameDeps, path: string, isDir: boolean): Promise<void> {
  const root = host.vaultRoot;
  const tree = host.tree;
  const rel = root ? toRel(root, path) : null;
  if (host.fileOps.running) return host.toast(t("file-ops.errBusy"));
  if (!root || !tree || !rel || !tree.entries.some((e) => e.isDir === isDir && e.path === rel)) return host.toast(t("file-ops.errGone"));
  const full = basename(rel);
  const ext = isDir ? "" : extensionOf(full);
  const stem = full.slice(0, full.length - ext.length);
  const sameVault = () => !!host.vaultRoot && samePath(host.vaultRoot, root);
  let chosen: string | null = null;
  const ok = await askName({
    title: t("file-ops.renameTitle", { name: !isDir && isMarkdownPath(full) ? stem : full }),
    initial: stem,
    suffix: ext || undefined,
    ok: t("file-ops.rename"),
    cancel: t("file-ops.cancel"),
    check: (name) => {
      const problem = renameProblem((sameVault() && host.tree) || tree, rel, isDir, name);
      return problem ? renameProblemText(problem) : null;
    },
    submit: async (name) => {
      chosen = name;
      return null;
    },
  });
  const name = chosen as string | null;
  if (!ok || name == null || name === stem || !sameVault()) return;
  await host.fileOps.rename(path, name + ext);
}

/** The folder a paste goes into: the folder or vault root clicked, the folder of a file row. */
export function pasteFolder(target: MenuTarget): string {
  if (target.kind !== "file") return target.path;
  const parent = parentRel(target.rel);
  return parent ? joinAbs(target.root, parent) : target.root;
}

/** `pasteCopy`: the paste of a copied entry (copyactions.ts); without it Paste is offered for a cut entry only. */
export function moveActions(host: MoveActionsHost, pasteCopy?: (folder: string) => Promise<unknown>): MenuEntry[] {
  /** The menu belongs to the vault it was opened on. */
  const sameVault = (target: MenuTarget) => !!host.vaultRoot && samePath(host.vaultRoot, target.root);
  return [
    {
      id: "file.cut",
      order: 30,
      label: "file-ops.cut",
      on: ["folder", "file"],
      run: (target) => {
        if (sameVault(target)) host.fileOps.cut(target.path);
      },
    },
    {
      id: "file.paste",
      order: 50,
      label: "file-ops.paste",
      on: ["root", "folder", "file"],
      visible: () => {
        const mode = host.fileOps.clipboard?.mode;
        return mode === "cut" || (mode === "copy" && !!pasteCopy);
      },
      run: async (target) => {
        if (!sameVault(target)) return;
        const folder = pasteFolder(target);
        if (host.fileOps.clipboard?.mode === "copy") await pasteCopy?.(folder);
        else await host.fileOps.paste(folder);
      },
    },
    {
      id: "file.rename",
      order: 60,
      label: "file-ops.rename",
      on: ["folder", "file"],
      run: async (target) => {
        if (sameVault(target)) await host.renameEntry(target.path, target.kind === "folder");
      },
    },
  ];
}
