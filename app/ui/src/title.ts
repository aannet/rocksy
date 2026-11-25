// The editable title above a note (docs/specs/link-update.md, H): which notes can be renamed through it, the
// validation while typing, and when a rename starts. No DOM here: the editor widget (editor/titlewidget.ts) draws
// a field and forwards its events; the application supplies the host. The rename itself is the one of G (fileops.ts).
import { renameProblem, renameProblemText } from "./fileops";
import { t, type TextKey } from "./i18n";
import { extensionOf } from "./names";
import { basename, isMarkdownPath, stripExt, toRel } from "./paths";
import type { Tree } from "./types";

export interface TitleDoc {
  path: string;
  kind: "md" | "canvas" | "image";
  loaded: boolean;
  readOnly: boolean;
  conflict: unknown;
}

export interface TitleHost<D extends TitleDoc> {
  vaultRoot(): string | null;
  tree(): Tree | null;
  /** The open document at `path`. */
  docAt(path: string): D | null;
  isOpen(doc: D): boolean;
  /** The document is the active one of its pane. */
  isShown(doc: D): boolean;
  /** A file operation of this window is running. */
  running(): boolean;
  /** The rename sequence of G; every failure it reports is a toast. */
  rename(path: string, name: string): Promise<{ moved: boolean } | null>;
  toast(message: string): void;
  /** Number of toasts shown so far: tells whether a rename that did nothing said why. */
  toastCount(): number;
  dialogOpen(): boolean;
  /** The keyboard is on something other than a title field or nothing (a search field, the tree filter, the text). */
  keyboardElsewhere(): boolean;
  focusEditor(doc: D): void;
}

/** What a field shows: an input that can be edited, the name as plain text, or the input disabled during its rename. */
export type TitleShown =
  | { mode: "edit"; text: string }
  | { mode: "plain"; text: string; why: string }
  | { mode: "pending"; text: string };

/** The field drawn by the editor widget. */
export interface TitleView {
  /** The note path its editor state holds now. */
  path(): string;
  /** Still part of the page. */
  attached(): boolean;
  /** The input has the keyboard. */
  focused(): boolean;
  value(): string;
  show(shown: TitleShown): void;
  /** The reason under the field, which is marked as refused; null removes both. */
  setReason(reason: string | null): void;
}

export type TitleBlock = "outside" | "read_only" | "conflict" | "not_listed" | "busy";

const BLOCK_TEXT: Record<TitleBlock, TextKey> = {
  outside: "file-ops.titleOutside",
  read_only: "file-ops.titleReadOnly",
  conflict: "file-ops.titleConflict",
  not_listed: "file-ops.titleNotListed",
  busy: "file-ops.errBusy",
};

/** The file name without its extension. */
export function titleOf(path: string): string {
  const name = basename(path);
  return isMarkdownPath(name) ? stripExt(name) : name;
}

/** Why the title of `doc` cannot be edited, or null. */
export function titleBlock<D extends TitleDoc>(host: TitleHost<D>, doc: D): TitleBlock | null {
  const root = host.vaultRoot();
  const rel = root ? toRel(root, doc.path) : null;
  if (rel == null) return "outside";
  if (doc.readOnly) return "read_only";
  if (doc.conflict) return "conflict";
  if (!doc.loaded || doc.kind !== "md" || !isMarkdownPath(doc.path) || !host.tree()?.entries.some((e) => !e.isDir && e.path === rel)) return "not_listed";
  return host.running() ? "busy" : null;
}

/** Why `typed` is refused as the new name of the note, or null (an unchanged name is not checked). */
export function titleProblem<D extends TitleDoc>(host: TitleHost<D>, doc: D, typed: string): string | null {
  if (typed === titleOf(doc.path)) return null;
  const root = host.vaultRoot();
  const tree = host.tree();
  const rel = root ? toRel(root, doc.path) : null;
  if (!tree || rel == null) return null;
  const problem = renameProblem(tree, rel, false, typed);
  return problem ? renameProblemText(problem) : null;
}

/** One edit: bound to the document (and its path) the field showed when it got the keyboard. */
interface Session<D> {
  doc: D;
  path: string;
}

export class TitleField<D extends TitleDoc> {
  private session: Session<D> | null = null;

  constructor(
    private titles: Titles<D>,
    private view: TitleView,
  ) {}

  private get host(): TitleHost<D> {
    return this.titles.host;
  }

  /** Draws the field for the document of its editor, unless an edit is in progress. */
  render(): void {
    if (this.session) return;
    const doc = this.host.docAt(this.view.path());
    const pending = doc ? this.titles.pending.get(doc) : undefined;
    this.view.setReason(null);
    if (pending !== undefined) return this.view.show({ mode: "pending", text: pending });
    const text = titleOf(this.view.path());
    const block = doc ? titleBlock(this.host, doc) : "not_listed";
    this.view.show(block ? { mode: "plain", text, why: t(BLOCK_TEXT[block]) } : { mode: "edit", text });
  }

  /**
   * Something changed (document state, tree, file operation, path): an edit whose note was renamed or can no longer be
   * renamed is abandoned; otherwise its verdict is asked again and the typed text is kept.
   */
  refresh(): void {
    // A field taken out of the page keeps its edit: its focus change is being handled.
    if (!this.view.attached()) return;
    const s = this.session;
    if (s) {
      const doc = this.host.docAt(this.view.path());
      if (doc !== s.doc || s.doc.path !== s.path || titleBlock(this.host, s.doc)) return this.abandon(s);
      this.view.setReason(titleProblem(this.host, s.doc, this.view.value()));
      return;
    }
    this.render();
  }

  /** The input got the keyboard. Coming back after the window lost it resumes the same edit. */
  focus(): void {
    if (this.session) return;
    const doc = this.host.docAt(this.view.path());
    if (doc && !this.titles.pending.has(doc) && !titleBlock(this.host, doc)) this.session = { doc, path: doc.path };
  }

  input(): void {
    const s = this.session;
    if (s) this.view.setReason(titleProblem(this.host, s.doc, this.view.value()));
  }

  /** Enter. The one that ends an input method composition belongs to the composition. */
  enter(composing: boolean): void {
    const s = this.session;
    if (composing || !s) return;
    const typed = this.view.value();
    if (typed === titleOf(s.path)) {
      this.end();
      this.host.focusEditor(s.doc);
      return;
    }
    if (titleBlock(this.host, s.doc) || s.doc.path !== s.path) return this.abandon(s);
    const problem = titleProblem(this.host, s.doc, typed);
    if (problem) return this.view.setReason(problem);
    void this.commit(s, typed, true);
  }

  escape(composing: boolean): void {
    const s = this.session;
    if (composing) return;
    const doc = s?.doc ?? this.host.docAt(this.view.path());
    this.end();
    if (doc) this.host.focusEditor(doc);
  }

  /**
   * The input lost the keyboard; `windowFocused` is `document.hasFocus()` at that moment. When the window itself lost
   * it, nothing happens and the field keeps its value. Otherwise the decision waits for the end of the event: the
   * change of focus may come from the editor redrawing, in the middle of which nothing may be dispatched.
   */
  blur(windowFocused: boolean): void {
    const s = this.session;
    if (!s || !windowFocused) return;
    const typed = this.view.value();
    this.titles.defer(() => this.left(s, typed));
  }

  private left(s: Session<D>, typed: string): void {
    if (this.session !== s || (this.view.attached() && this.view.focused())) return;
    if (typed === titleOf(s.path)) return this.end();
    // Not a focus change the user made: the note was closed, the field was scrolled out of the rendered part of the
    // note, or an application dialog took the keyboard.
    if (!this.host.isOpen(s.doc) || (!this.view.attached() && this.host.isShown(s.doc)) || this.host.dialogOpen()) return this.abandon(s, typed);
    if (s.doc.path !== s.path) return this.abandon(s, typed);
    const block = titleBlock(this.host, s.doc);
    const why = block ? t(BLOCK_TEXT[block]) : titleProblem(this.host, s.doc, typed);
    if (why) {
      this.end();
      this.host.toast(t("file-ops.titleRefused", { reason: why }));
      return;
    }
    void this.commit(s, typed, false);
  }

  /** The application is about to change what is shown without a focus change of the user: the edit is abandoned. */
  drop(): void {
    const s = this.session;
    if (s) this.abandon(s);
  }

  /** The editor removed the field. An edit left waiting (the window had lost the keyboard) is dropped. */
  destroy(windowFocused: boolean): void {
    this.titles.fields.delete(this);
    const s = this.session;
    if (!s) return;
    if (this.view.focused() && windowFocused) this.blur(true);
    else this.titles.defer(() => this.session === s && this.abandon(s));
  }

  private end(): void {
    this.session = null;
    this.render();
  }

  private abandon(s: Session<D>, typed = this.view.value()): void {
    this.end();
    if (typed !== titleOf(s.path)) this.host.toast(t("file-ops.titleAbandoned"));
  }

  private async commit(s: Session<D>, typed: string, fromEnter: boolean): Promise<void> {
    this.session = null;
    this.titles.pending.set(s.doc, typed);
    this.render();
    const toasts = this.host.toastCount();
    try {
      const result = await this.host.rename(s.path, typed + extensionOf(basename(s.path)));
      // A cancelled preview says nothing by itself.
      if (!result?.moved && this.host.toastCount() === toasts) this.host.toast(t("file-ops.titleNotRenamed"));
    } finally {
      this.titles.pending.delete(s.doc);
      this.titles.refresh();
      // Not when the user moved the keyboard elsewhere meanwhile: what they type there would land in the note.
      if (fromEnter && !this.host.dialogOpen() && this.host.isShown(s.doc) && !this.host.keyboardElsewhere()) this.host.focusEditor(s.doc);
    }
  }
}

/** The title fields of the application. */
export class Titles<D extends TitleDoc = TitleDoc> {
  readonly fields = new Set<TitleField<D>>();
  /** Documents being renamed through their title, with the name typed. */
  readonly pending = new Map<D, string>();
  private scheduled = false;

  constructor(
    readonly host: TitleHost<D>,
    readonly defer: (run: () => void) => void = (run) => void setTimeout(run, 0),
  ) {}

  mount(view: TitleView): TitleField<D> {
    const field = new TitleField(this, view);
    this.fields.add(field);
    field.render();
    return field;
  }

  refresh(): void {
    for (const f of [...this.fields]) f.refresh();
  }

  /** Files opened from outside the window are about to be shown: no edit in progress may be committed by it. */
  abandonAll(): void {
    for (const f of [...this.fields]) f.drop();
  }

  /** `refresh` once the current change is complete (path, state and tree agree again). */
  schedule(): void {
    if (this.scheduled) return;
    this.scheduled = true;
    queueMicrotask(() => {
      this.scheduled = false;
      this.refresh();
    });
  }
}
