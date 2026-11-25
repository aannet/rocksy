// Modal dialog of the application (never `window.confirm`, which blocks the page and the test driver).
export interface DialogButton {
  id: string;
  label: string;
  kind?: "primary" | "danger";
}

export interface DialogOptions {
  title: string;
  /** Paragraphs (plain text). */
  lines: string[];
  /** Bullet list shown after the paragraphs (plain text). */
  items?: string[];
  buttons: DialogButton[];
  /** Button id returned by Escape. */
  cancelId: string;
}

let open = 0;

/** True while a dialog or another modal view is shown: global shortcuts are suspended. */
export function dialogOpen(): boolean {
  return open > 0;
}

/** For a modal view that is not a dialog (the shortcut list): suspends global shortcuts until the returned call. */
export function holdModal(): () => void {
  open++;
  return () => void open--;
}

export interface NameDialogOptions {
  title: string;
  /** Text of the field when it opens, selected. */
  initial: string;
  /** Fixed text beside the field (the extension of a file). */
  suffix?: string;
  ok: string;
  cancel: string;
  /** Why the name is refused, or null. Asked at every keystroke and again before `submit`. */
  check(name: string): string | null;
  /** Acts on an accepted name. Null: done, the dialog closes; a text: refused, it stays open with that reason. */
  submit(name: string): Promise<string | null>;
}

/**
 * Dialog with one name field: validates while typing, shows the reason under the field and disables OK while the name
 * is refused. Enter confirms, Escape cancels. Resolves true once `submit` returned null, false when cancelled.
 */
export function askName(opts: NameDialogOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const backdrop = document.createElement("div");
    backdrop.className = "dialog-backdrop";
    const box = document.createElement("div");
    box.className = "dialog";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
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
    cancel.textContent = opts.cancel;
    cancel.dataset.choice = "cancel";
    const ok = document.createElement("button");
    ok.textContent = opts.ok;
    ok.dataset.choice = "ok";
    ok.className = "primary";
    row.append(cancel, ok);
    box.append(h, field, reason, row);
    backdrop.appendChild(box);

    const previous = document.activeElement as HTMLElement | null;
    /** `submit` is running: nothing can be cancelled any more, and nothing is sent twice. */
    let pending = false;
    let done = false;
    /** The name `submit` refused: it is not sent again until the field changes. */
    let rejected: string | null = null;
    const show = (why: string | null) => {
      reason.textContent = why ?? "";
      ok.disabled = pending || why !== null;
    };
    const finish = (accepted: boolean) => {
      done = true;
      open--;
      backdrop.remove();
      previous?.focus?.();
      resolve(accepted);
    };
    const confirm = async () => {
      if (pending || done) return;
      // The tree may have changed since the last keystroke.
      const why = opts.check(input.value);
      if (why !== null) return show(why);
      if (input.value === rejected) return;
      show(null);
      pending = true;
      input.readOnly = true;
      ok.disabled = cancel.disabled = true;
      let refused: string | null;
      try {
        refused = await opts.submit(input.value);
      } catch (e) {
        refused = e instanceof Error ? e.message : String(e);
      }
      pending = false;
      if (refused === null) return finish(true);
      input.readOnly = false;
      cancel.disabled = false;
      rejected = input.value;
      show(refused);
      input.focus();
    };
    const dismiss = () => {
      if (!pending && !done) finish(false);
    };
    input.addEventListener("input", () => {
      rejected = null;
      show(opts.check(input.value));
    });
    row.addEventListener("click", (e) => {
      const id = (e.target as HTMLElement).closest("button")?.dataset.choice;
      if (id === "ok") void confirm();
      else if (id === "cancel") dismiss();
    });
    backdrop.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        dismiss();
      } else if (e.key === "Enter" && e.target === input) {
        e.preventDefault();
        // The Enter that ends an input method composition belongs to the composition.
        if (!e.isComposing) void confirm();
      } else if (e.key === "Tab") {
        e.preventDefault();
        const stops: HTMLElement[] = [input, cancel, ok].filter((s) => !(s as HTMLButtonElement).disabled);
        const i = stops.indexOf(document.activeElement as HTMLElement);
        stops[(i + (e.shiftKey ? stops.length - 1 : 1)) % stops.length].focus();
      }
      e.stopPropagation();
    });
    // A press beside the field keeps the keyboard in the dialog.
    backdrop.addEventListener("mousedown", (e) => {
      if (e.target !== input) e.preventDefault();
    });
    open++;
    document.body.appendChild(backdrop);
    show(opts.check(input.value));
    input.focus();
    input.select();
  });
}

/** Shows the dialog and resolves with the id of the chosen button. All listeners live on the dialog itself and go with it. */
export function askChoice(opts: DialogOptions): Promise<string> {
  return new Promise((resolve) => {
    const backdrop = document.createElement("div");
    backdrop.className = "dialog-backdrop";
    const box = document.createElement("div");
    box.className = "dialog";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    const h = document.createElement("h2");
    h.textContent = opts.title;
    box.appendChild(h);
    for (const line of opts.lines) {
      const p = document.createElement("p");
      p.textContent = line;
      box.appendChild(p);
    }
    if (opts.items?.length) {
      const ul = document.createElement("ul");
      for (const item of opts.items) {
        const li = document.createElement("li");
        li.textContent = item;
        ul.appendChild(li);
      }
      box.appendChild(ul);
    }
    const row = document.createElement("div");
    row.className = "dialog-buttons";
    const buttons: HTMLButtonElement[] = [];
    for (const b of opts.buttons) {
      const el = document.createElement("button");
      el.textContent = b.label;
      el.dataset.choice = b.id;
      if (b.kind) el.className = b.kind;
      row.appendChild(el);
      buttons.push(el);
    }
    box.appendChild(row);
    backdrop.appendChild(box);
    const previous = document.activeElement as HTMLElement | null;
    const done = (id: string) => {
      open--;
      backdrop.remove();
      previous?.focus?.();
      resolve(id);
    };
    row.addEventListener("click", (e) => {
      const id = (e.target as HTMLElement).closest("button")?.dataset.choice;
      if (id) done(id);
    });
    backdrop.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        done(opts.cancelId);
      } else if (e.key === "Tab" && buttons.length) {
        e.preventDefault();
        const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
        buttons[(i + (e.shiftKey ? buttons.length - 1 : 1)) % buttons.length].focus();
      }
      e.stopPropagation();
    });
    open++;
    document.body.appendChild(backdrop);
    (buttons.find((b) => b.classList.contains("primary")) ?? buttons[buttons.length - 1])?.focus();
  });
}
