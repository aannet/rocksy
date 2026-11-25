// Dialogs of rename and move (docs/specs/link-update.md, G "Interface"): the preview of a plan with warnings, the
// notes not updated and the interrupted journal. The name dialog is `askName` of dialog.ts. Every text is written as
// text by `askChoice` (textContent).
import { askChoice } from "./dialog";
import { previewLines } from "./fileops";
import { t } from "./i18n";
import { basename, toRel } from "./paths";
import type { ApplyResult, FileOpJournal, MovePlan } from "./types";

const shown = (root: string | null, p: string) => (root && toRel(root, p) != null ? toRel(root, p)! : p);

/** Preview: counts and warnings grouped by kind. Annuler is the default (focused) button and Escape. */
export async function confirmWarnings(plan: MovePlan, root: string | null): Promise<boolean> {
  const { lines, items } = previewLines(plan, root);
  const choice = await askChoice({
    title: t("file-ops.previewTitle", { name: basename(plan.source) }),
    lines,
    items,
    // The last button gets the focus: Annuler.
    buttons: [
      { id: "apply", label: t("file-ops.previewApply"), kind: "danger" },
      { id: "cancel", label: t("file-ops.cancel") },
    ],
    cancelId: "cancel",
  });
  return choice === "apply";
}

/** The notes an apply or an undo left as they were, with a button to undo the operation after an apply. */
export async function showSkipped(result: ApplyResult, canUndo: boolean, root: string | null): Promise<"undo" | "close"> {
  const choice = await askChoice({
    title: t("file-ops.skippedTitle"),
    lines: [t("file-ops.skippedText")],
    items: result.skipped.map((s) =>
      t("file-ops.skippedLine", { path: shown(root, s.path), reason: s.reason === "changed" ? t("file-ops.skippedChanged") : t("file-ops.skippedFailed") }),
    ),
    buttons: [
      ...(canUndo ? [{ id: "undo", label: t("file-ops.undoOperation") }] : []),
      { id: "close", label: t("file-ops.skippedClose"), kind: "primary" as const },
    ],
    cancelId: "close",
  });
  return choice === "undo" ? "undo" : "close";
}

/** The interrupted journal: Annuler l'opération (default), Oublier (confirmed). Escape decides nothing. */
export async function askJournal(j: FileOpJournal, root: string | null): Promise<"undo" | "dismiss" | "later"> {
  const lines = j.canUndo ? [t("file-ops.journalText", { source: shown(root, j.source), dest: shown(root, j.dest) }), t("file-ops.journalChoice")] : [t("file-ops.journalUnreadable")];
  const choice = await askChoice({
    title: t("file-ops.journalTitle"),
    lines,
    buttons: [
      { id: "dismiss", label: t("file-ops.journalDismiss") },
      ...(j.canUndo ? [{ id: "undo", label: t("file-ops.undoOperation"), kind: "primary" as const }] : []),
    ],
    cancelId: "later",
  });
  if (choice === "undo") return "undo";
  if (choice !== "dismiss") return "later";
  const sure = await askChoice({
    title: t("file-ops.journalConfirmTitle"),
    lines: [t("file-ops.journalConfirmText")],
    buttons: [
      { id: "dismiss", label: t("file-ops.journalDismiss"), kind: "danger" },
      { id: "cancel", label: t("file-ops.cancel") },
    ],
    cancelId: "cancel",
  });
  return sure === "dismiss" ? "dismiss" : "later";
}
