// Dialogs of rename and move (docs/specs/link-update.md, G "Interface"): the preview of a plan with warnings, the
// notes not updated, the interrupted journal, and a minimal name dialog for the palette command until the name dialog
// of lot E (`askName` of dialog.ts) is merged. Every text is escaped by `askChoice` (textContent) or set as text here.
import { askChoice, holdModal } from "./dialog";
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
      { id: "cancel", label: t("file-ops.previewCancel") },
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
      ...(canUndo ? [{ id: "undo", label: t("file-ops.skippedUndo") }] : []),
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
      ...(j.canUndo ? [{ id: "undo", label: t("file-ops.journalUndo"), kind: "primary" as const }] : []),
    ],
    cancelId: "later",
  });
  if (choice === "undo") return "undo";
  if (choice !== "dismiss") return "later";
  const sure = await askChoice({
    title: t("file-ops.journalConfirmTitle"),
    lines: [t("file-ops.journalConfirmText")],
    buttons: [
      { id: "dismiss", label: t("file-ops.journalConfirm"), kind: "danger" },
      { id: "cancel", label: t("file-ops.renameCancel") },
    ],
    cancelId: "cancel",
  });
  return sure === "dismiss" ? "dismiss" : "later";
}

/** Same shape as `NameDialogOptions` of lot E (dialog.ts), so that part 2 swaps this dialog for `askName`. */
export interface NameDialogOptions {
  title: string;
  initial: string;
  suffix?: string;
  ok: string;
  cancel: string;
  check(name: string): string | null;
  submit(name: string): Promise<string | null>;
}

/**
 * Minimal name dialog: validates while typing, OK disabled while refused. A native `<dialog>` holding a form: Enter
 * submits the form and Escape cancels the dialog (the browser handles both keys; the shortcut list documents those of
 * the name dialog of lot E, which replaces this one in part 2).
 */
export function askName(opts: NameDialogOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const release = holdModal();
    const dlg = document.createElement("dialog");
    dlg.className = "dialog";
    const form = document.createElement("form");
    const h = document.createElement("h2");
    h.textContent = opts.title;
    const field = document.createElement("div");
    field.className = "dialog-field";
    const input = document.createElement("input");
    input.type = "text";
    input.spellcheck = false;
    input.autocomplete = "off";
    input.setAttribute("aria-label", opts.title);
    input.value = opts.initial;
    field.appendChild(input);
    if (opts.suffix) {
      const suffix = document.createElement("span");
      suffix.textContent = opts.suffix;
      field.appendChild(suffix);
    }
    const reason = document.createElement("p");
    reason.className = "dialog-reason";
    reason.setAttribute("role", "alert");
    const row = document.createElement("div");
    row.className = "dialog-buttons";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = opts.cancel;
    const ok = document.createElement("button");
    ok.type = "submit";
    ok.textContent = opts.ok;
    ok.className = "primary";
    row.append(cancel, ok);
    form.append(h, field, reason, row);
    dlg.appendChild(form);
    const previous = document.activeElement as HTMLElement | null;
    let pending = false;
    let done = false;
    const show = (why: string | null) => {
      reason.textContent = why ?? "";
      ok.disabled = pending || why !== null;
    };
    const finish = (accepted: boolean) => {
      if (done) return;
      done = true;
      release();
      dlg.close();
      dlg.remove();
      previous?.focus?.();
      resolve(accepted);
    };
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      if (pending) return;
      const why = opts.check(input.value);
      if (why !== null) return show(why);
      pending = true;
      input.readOnly = true;
      ok.disabled = cancel.disabled = true;
      void opts
        .submit(input.value)
        .catch((err: unknown) => (err instanceof Error ? err.message : String(err)))
        .then((refused) => {
          pending = false;
          if (refused === null) return finish(true);
          input.readOnly = false;
          cancel.disabled = false;
          show(refused);
          input.focus();
        });
    });
    input.addEventListener("input", () => show(opts.check(input.value)));
    cancel.addEventListener("click", () => !pending && finish(false));
    // Escape: the browser cancels the dialog; refused while the name is being submitted.
    dlg.addEventListener("cancel", (e) => {
      e.preventDefault();
      if (!pending) finish(false);
    });
    document.body.appendChild(dlg);
    dlg.showModal();
    show(opts.check(input.value));
    input.focus();
    input.select();
  });
}
