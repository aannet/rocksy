# Spec: list of keyboard shortcuts

Status: normative
Last verified at: not implemented yet (target 0.3.0); the "current state" notes come from reading the 0.2.1 sources, nothing was run

## Scope

A read-only list of all keyboard shortcuts of the interface, opened from the command palette. Not covered: rebinding, mouse actions, shortcuts of Windows or of the WebView that the UI sources do not declare. It adds no shortcut of its own and changes no existing binding.

No IPC command, event or type is added or changed: `app/CONTRACT.md` is unchanged.

Related: `docs/specs/i18n.md`, `docs/specs/tree-filter.md`, `docs/specs/right-panel.md`, `docs/specs/ui-safety.md`.

## Current state (0.2.1)

- The palette (`palette` in `app/ui/src/app.ts`, opened by `Ctrl+P`) shows the `keys` string of a command as its detail, for the commands that have one.
- `keys` is display text only. `onKey` in the same file matches keys in its own chain of tests. `Ctrl+P` and `Ctrl+Shift+Tab` are handled there and declared on no command; `Ctrl+F` is declared on `edit.find` but handled by the editor search keymap.
- The editor bindings appear nowhere: `Enter`, `Tab`, `Shift+Tab`, `Mod-b`, `Mod-i` and the up and down arrows in `app/ui/src/editor/editor.ts`, with the default and history keymaps of CodeMirror; the search and completion keymaps in `app/ui/src/editor/extras.ts`.
- Pickers (`app/ui/src/picker.ts`), the search panel (`app/ui/src/searchpanel.ts`), the tag field (`app/ui/src/sidebar.ts`) and dialogs (`app/ui/src/dialog.ts`) test keys in their own handlers.
- `onKey` accepts the Meta key like `Ctrl`, and ignores Shift for most letters: `Ctrl+Shift+E` toggles Live Preview because the `Ctrl+E` test does not look at Shift.

## Command and view

- A palette command `view.shortcuts` ("Raccourcis clavier" in French, "Keyboard shortcuts" in English) opens the list. It has no shortcut.
- The list is a modal, scrollable view. Escape and a close button close it and give the focus back to the editor. While it is open, application shortcuts do nothing, as with a dialog.
- It is read-only: no row runs a command, nothing can be rebound.
- Opening it writes nothing and calls no backend command. It is loaded on demand: no work is added at startup or on the typing path (`docs/specs/startup.md`).

## Content

Each row is a key combination (or several for the same action) and a label. Three groups, in this order:

| Group | Content |
|---|---|
| Application | Every global shortcut, including `Ctrl+P`, `Ctrl+Shift+Tab`, `Ctrl+Shift+H` (tree filter) and `Ctrl+Shift+B` (right panel) |
| Editor | The bindings of Rocksy and of every CodeMirror keymap it installs (default, history, search, completion), cursor and deletion keys included, under their own sub-headings |
| Pickers and fields | Pickers, search panel, tree filter field, tag field, dialogs |

- A combination listed is one that works: a library binding hidden by an application or Rocksy binding on the same keys is not listed for the library.
- Only declared combinations are listed. An accidental match such as `Ctrl+Shift+E` is not.
- CodeMirror bindings are read for Windows (the platform variants of other systems are ignored).
- The tree filter and right panel rows appear once those features exist.

## One source for handlers and list

- Application shortcuts are declared once, as data (command id or internal action, key, modifiers). `onKey` matches against these declarations; the palette detail, the list and the ribbon and status bar tooltips that name a shortcut derive their text from them.
- Rocksy editor bindings are declared once, with a label key, and the CodeMirror keymap is built from that declaration.
- CodeMirror bindings are generated from the imported keymap arrays. Only their labels are written by hand.
- Pickers, panels and dialogs declare their keys in a table used by the list, and by the handler where that does not complicate it. Where a handler keeps its own tests, the comparison test covers it.
- A test compares the list with the declarations and the installed keymaps, in both directions. It fails on a binding with no row, on a row with no binding and on a binding with no label, including after a CodeMirror upgrade.

## Strings

- Strings come from the i18n catalogue "shortcuts" (future files shortcuts.fr.ts and shortcuts.en.ts in the i18n folder, keys `shortcuts.element`; `docs/specs/i18n.md`). A row for a palette command reuses the command title.
- Key names are localised everywhere a shortcut is shown: "Maj", "Entrée", "Échap" in French, "Shift", "Enter", "Esc" in English. Declarations hold language-neutral key identifiers.
- Strings are escaped when inserted into HTML (`docs/specs/ui-safety.md`).

## Invariants

| # | Invariant | Enforced by |
|---|---|---|
| KS-1 | `view.shortcuts` is in the palette, has no shortcut and opens the list | not covered by a test yet |
| KS-2 | The list is read-only; closing it returns the focus to the editor; application shortcuts do nothing while it is open | not covered by a test yet |
| KS-3 | Every application, editor, picker, panel and dialog shortcut is listed in its group, and every row corresponds to a working binding | not covered by a test yet |
| KS-4 | Handlers, palette details, tooltips and the list use the same declarations where possible; a test fails when they differ | not covered by a test yet |
| KS-5 | Labels and key names follow the active language | not covered by a test yet |
| KS-6 | No existing shortcut changes its behaviour with this feature | not covered by a test yet |
| KS-7 | Nothing is loaded or computed for the list before it is opened; no backend call and no write | not covered by a test yet |

## Code

Not written yet. Existing code concerned: `app/ui/src/app.ts`, `app/ui/src/editor/editor.ts`, `app/ui/src/editor/extras.ts`, `app/ui/src/picker.ts`, `app/ui/src/searchpanel.ts`, `app/ui/src/sidebar.ts`, `app/ui/src/dialog.ts`. Documents to update with the code: `release/README.md` and `app/ui/README.md` (shortcut tables), `docs/impacts.md` (row: add or change a shortcut), this file.

## Open questions

- Should `onKey` require the exact modifiers, so that `Ctrl+Shift+E` stops toggling Live Preview? It would be a behaviour change, to be specified separately (KS-6).
