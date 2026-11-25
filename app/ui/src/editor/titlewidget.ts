// The title field above the first line of a Markdown note (docs/specs/link-update.md, H): a block widget at
// position 0, so above the frontmatter, scrolling with the note. It is not part of the text. The editor ignores its
// events; the rules are in ../title.ts.
import { StateField, type Extension } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, WidgetType } from "@codemirror/view";
import { t } from "../i18n";
import { isMarkdownPath } from "../paths";
import type { TitleDoc, TitleField, Titles } from "../title";
import { lpConfig } from "./livepreview";

/** Height of the field without a reason under it, for the editor's estimate before it is measured. */
const HEIGHT = 56;

const mounted = new WeakMap<HTMLElement, TitleField<TitleDoc>>();

class TitleWidget extends WidgetType {
  constructor(private titles: Titles<TitleDoc>) {
    super();
  }

  eq(other: TitleWidget): boolean {
    return other.titles === this.titles;
  }

  get estimatedHeight(): number {
    return HEIGHT;
  }

  ignoreEvent(): boolean {
    return true;
  }

  toDOM(view: EditorView): HTMLElement {
    const box = document.createElement("div");
    box.className = "cm-title";
    const input = document.createElement("input");
    input.type = "text";
    input.className = "cm-title-input";
    input.spellcheck = false;
    input.autocomplete = "off";
    input.setAttribute("aria-label", t("file-ops.titleLabel"));
    const plain = document.createElement("div");
    plain.className = "cm-title-plain";
    const reason = document.createElement("p");
    reason.className = "cm-title-reason";
    reason.setAttribute("role", "alert");
    reason.hidden = true;
    box.append(input, plain, reason);
    const field = this.titles.mount({
      path: () => view.state.facet(lpConfig)?.path ?? "",
      attached: () => box.isConnected,
      focused: () => document.activeElement === input,
      value: () => input.value,
      show: (shown) => {
        input.hidden = shown.mode === "plain";
        plain.hidden = shown.mode !== "plain";
        input.disabled = shown.mode === "pending";
        // Writing the same value would move the caret of a focused field.
        if (input.value !== shown.text) input.value = shown.text;
        plain.textContent = shown.text;
        plain.title = shown.mode === "plain" ? shown.why : "";
        view.requestMeasure();
      },
      setReason: (why) => {
        const text = why ?? "";
        input.classList.toggle("is-refused", why !== null);
        input.setAttribute("aria-invalid", why !== null ? "true" : "false");
        if (reason.textContent === text && reason.hidden === (why === null)) return;
        reason.textContent = text;
        reason.hidden = why === null;
        view.requestMeasure();
      },
    });
    mounted.set(box, field);
    input.addEventListener("focus", () => field.focus());
    input.addEventListener("input", () => field.input());
    input.addEventListener("blur", () => field.blur(document.hasFocus()));
    input.addEventListener("keydown", (e) => {
      // keyCode 229: a key consumed by an input method.
      const composing = e.isComposing || e.keyCode === 229;
      if (e.key !== "Enter" && e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Enter") field.enter(composing);
      else field.escape(composing);
    });
    return box;
  }

  destroy(dom: HTMLElement): void {
    mounted.get(dom)?.destroy(document.hasFocus());
  }
}

export function titleExtension(titles: Titles<TitleDoc>): Extension {
  const shown = Decoration.set([Decoration.widget({ widget: new TitleWidget(titles), block: true, side: -1 }).range(0)]);
  return StateField.define<DecorationSet>({
    create: (state) => (isMarkdownPath(state.facet(lpConfig)?.path ?? "") ? shown : Decoration.none),
    update: (value) => value,
    provide: (f) => EditorView.decorations.from(f),
  });
}
