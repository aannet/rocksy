// The context menu of the file tree (docs/specs/tree-operations.md, "Menu"): a registry that each lot adds its
// entries to, and the menu element. Loaded with the sidebar. It knows no command: an entry carries what it runs.
import type { TextKey } from "./i18n";
import { t } from "./i18n";

export type TargetKind = "root" | "folder" | "file";

/** What the menu was opened on: the vault root or one entry of the tree shown. */
export interface MenuTarget {
  kind: TargetKind;
  /** `Tree.root` of the tree shown. */
  root: string;
  /** Vault-relative path with `/` (`TreeEntry.path`); `""` for the vault root. */
  rel: string;
  /** Absolute path, as the commands take it: built from `Tree.root`. */
  path: string;
}

export interface MenuEntry {
  id: string;
  /** Position in the menu (`docs/specs/tree-operations.md`, "Menu", gives the order; leave gaps). */
  order: number;
  label: TextKey;
  /** Kinds of target that offer the entry. */
  on: readonly TargetKind[];
  /** Further condition (a clipboard that holds something, for instance): when false the entry is absent. */
  visible?(target: MenuTarget): boolean;
  run(target: MenuTarget): void | Promise<void>;
}

export class MenuRegistry {
  private readonly entries: MenuEntry[] = [];

  add(...entries: MenuEntry[]): void {
    for (const e of entries) {
      if (this.entries.some((x) => x.id === e.id)) throw new Error("menu entry added twice: " + e.id);
      this.entries.push(e);
    }
    this.entries.sort((a, b) => a.order - b.order);
  }

  itemsFor(target: MenuTarget): MenuEntry[] {
    return this.entries.filter((e) => e.on.includes(target.kind) && (e.visible?.(target) ?? true));
  }
}

export interface ContextMenuOptions {
  target: MenuTarget;
  entries: readonly MenuEntry[];
  /** Pointer position, in viewport coordinates. */
  x: number;
  y: number;
  /** Gives the focus back to what the menu was opened on; called only when the focus was the menu's to give. */
  restoreFocus(): void;
  /** Called once, whatever closed the menu. */
  onClose(): void;
}

export interface ContextMenu {
  readonly target: MenuTarget;
  /** Closes the menu without running anything. */
  close(): void;
}

const MARGIN = 4;

/** Shows the menu. It closes on Escape, a click outside, the window or the menu losing the focus, and `close()`. */
export function openContextMenu(opts: ContextMenuOptions): ContextMenu {
  const el = document.createElement("div");
  el.className = "ctx-menu";
  el.setAttribute("role", "menu");
  el.tabIndex = -1;
  const buttons = opts.entries.map((entry) => {
    const b = document.createElement("button");
    b.setAttribute("role", "menuitem");
    b.tabIndex = -1;
    b.dataset.id = entry.id;
    b.textContent = t(entry.label);
    el.appendChild(b);
    return b;
  });
  let closed = false;
  let current = 0;

  /** `giveBack`: the focus returns to the tree if it is still in the menu. */
  const close = (giveBack: boolean) => {
    if (closed) return;
    closed = true;
    const hadFocus = el.contains(document.activeElement);
    window.removeEventListener("mousedown", onOutside, true);
    window.removeEventListener("blur", onBlur);
    el.remove();
    if (giveBack && hadFocus) opts.restoreFocus();
    opts.onClose();
  };
  const onOutside = (e: Event) => {
    if (!el.contains(e.target as Node)) close(false);
  };
  const onBlur = () => close(true);
  const select = (i: number) => {
    current = (i + buttons.length) % buttons.length;
    buttons[current]?.focus();
  };
  const run = (b: HTMLElement | null | undefined) => {
    const entry = opts.entries[buttons.indexOf(b as HTMLButtonElement)];
    if (closed || !entry) return;
    close(true);
    void entry.run(opts.target);
  };

  el.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      close(true);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      select(current + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      select(current - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(buttons[current]);
    }
  });
  el.addEventListener("click", (e) => run((e.target as HTMLElement).closest("button")));
  // A press between two items keeps the focus where it is.
  el.addEventListener("mousedown", (e) => {
    if (e.target === el) e.preventDefault();
  });
  el.addEventListener("mousemove", (e) => {
    const i = buttons.indexOf((e.target as HTMLElement).closest("button") as HTMLButtonElement);
    if (i >= 0 && i !== current) select(i);
  });
  el.addEventListener("contextmenu", (e) => e.preventDefault());
  el.addEventListener("focusout", (e) => {
    const next = (e as FocusEvent).relatedTarget as Node | null;
    // The focus went elsewhere (picker, search field): the menu goes, the focus stays where it went.
    if (next && !el.contains(next)) close(false);
  });
  window.addEventListener("mousedown", onOutside, true);
  window.addEventListener("blur", onBlur);

  document.body.appendChild(el);
  // Inside the window: moved left or up when it would stick out.
  const place = (at: number, size: number, room: number) => Math.max(MARGIN, Math.min(at, room - size - MARGIN));
  el.style.left = place(opts.x, el.offsetWidth, window.innerWidth) + "px";
  el.style.top = place(opts.y, el.offsetHeight, window.innerHeight) + "px";
  select(0);

  return { target: opts.target, close: () => close(true) };
}
