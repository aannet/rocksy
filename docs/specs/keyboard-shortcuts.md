# Spec: list of keyboard shortcuts

Status: normative
Last verified at: branch feat/lot-k (target 0.3.0): UI tests and a real-app run on a synthetic vault; open points in `docs/status.md`

## Scope

A read-only list of the keyboard shortcuts of the interface, opened from the command palette: the Rocksy shortcuts and the main editor ones. Not covered: rebinding, mouse actions, every cursor movement and deletion binding of the editor, shortcuts of Windows or of the WebView that the UI sources do not declare. The list adds no shortcut of its own. One existing behaviour changes with it: application shortcuts require their exact modifiers (see "Matching").

No IPC command, event or type is added or changed: `app/CONTRACT.md` is unchanged.

Related: `docs/specs/i18n.md`, `docs/specs/tree-filter.md`, `docs/specs/right-panel.md`, `docs/specs/ui-safety.md`.

## Command and view

- A palette command `view.shortcuts` ("Raccourcis clavier" in French, "Keyboard shortcuts" in English) opens the list. It has no shortcut.
- The list is a modal, scrollable view. Escape and a close button close it and give the focus back to the editor. While it is open, application shortcuts do nothing, as with a dialog, and no key reaches the note behind it.
- It is read-only: no row runs a command, nothing can be rebound.
- Opening it writes nothing and calls no backend command. The view and its tables are loaded on demand: nothing is computed for the list at startup or on the typing path (`docs/specs/startup.md`). Only the application declarations (which `onKey` needs) and the strings of the catalogue are part of the startup code.

## Content

Each row is a key combination (or several for the same action) and a label. Three groups, in this order:

| Group | Content |
|---|---|
| Application | Every global shortcut, including `Ctrl+P` and `Ctrl+Shift+Tab`; `Ctrl+Shift+H` (tree filter) and `Ctrl+Shift+B` (right panel) once their commands exist |
| Editor | Every Rocksy editor binding, and a chosen set of the CodeMirror ones under their own sub-headings (history, search in the note, suggestions, lines and selection) |
| Pickers and fields | Pickers, search panel, tree filter field (once it exists), tag field, context menu of the tree, dialogs (the name dialog included) |

The CodeMirror bindings listed are:

| Sub-heading | Bindings (Windows) |
|---|---|
| History | undo, redo |
| Search in the note | open the search panel (`Ctrl+F`), next and previous match, select the next occurrence, select all occurrences, go to line, close the panel |
| Suggestions | open, accept, close |
| Lines and selection | select all, move a line, copy a line, delete a line, insert a blank line |

- A combination listed is one that works: a library binding hidden by an application or Rocksy binding on the same keys is not listed for the library.
- Only declared combinations are listed.
- CodeMirror bindings are read for Windows (the platform variants of other systems are ignored).
- Not listed: cursor movement, selection extension and deletion by character, word or line end, and the other bindings of the installed keymaps that the table above does not name.

## Matching

- An application shortcut triggers only with its exact modifiers: `Ctrl` (or the Meta key in its place, not both), `Shift` if and only if declared, never `Alt`. `Ctrl+Shift+E` no longer toggles Live Preview; `Ctrl+Shift+S`, `Ctrl+Shift+O`, `Ctrl+Shift+W` and `Ctrl+Shift+P` no longer run a command. On a layout where `\` needs `Shift`, `Ctrl` with that key no longer splits the pane.
- A combination that matches no application shortcut is left to the editor and the WebView. `Ctrl+Shift+P` is the exception: its default action is cancelled, so that it cannot open the print dialog of the WebView.
- A shortcut declared for a command that does not exist does nothing, is not consumed and is not listed.
- `Ctrl+F` is declared for the palette detail of `edit.find` but is handled by the editor search keymap, as before.
- While a dialog or the shortcut list is open, application shortcuts do nothing.

## One source for handlers and list

- Application shortcuts are declared once, as data (command id or internal action, key, modifiers), in `app/ui/src/shortcuts.ts`. `onKey` matches against these declarations; the palette detail, the list, the welcome screen, and the ribbon and status bar tooltips that name a shortcut derive their text from them. Adding a shortcut to a command takes one declaration.
- Rocksy editor bindings are declared once, with a label key, and the CodeMirror keymap is built from that declaration.
- CodeMirror rows are generated from the imported keymap arrays: the list names a command, its keys are read from the keymap. Only the labels are written by hand.
- Pickers, panels and dialogs declare their keys in a table used by the list. Their handlers keep their own tests; a comparison test covers them.
- A test compares the list with the declarations and the installed keymaps, in both directions. Every installed CodeMirror binding is either listed or named in the test as deliberately omitted, so that it fails on a binding added by a CodeMirror upgrade or by a new keymap, on a row with no binding and on a binding with no label.

## Strings

- Strings come from the i18n catalogue "shortcuts" (`app/ui/src/i18n/shortcuts.fr.ts` and `app/ui/src/i18n/shortcuts.en.ts`, keys `shortcuts.element`; `docs/specs/i18n.md`). A row for a palette command reuses the command title.
- Key names are localised everywhere a shortcut is shown: "Maj", "Entrée", "Échap" in French, "Shift", "Enter", "Esc" in English. Declarations hold language-neutral key identifiers.
- Strings are escaped when inserted into HTML (`docs/specs/ui-safety.md`).

## Invariants

| # | Invariant | Enforced by |
|---|---|---|
| KS-1 | `view.shortcuts` is in the palette, has no shortcut and opens the list | `app/ui/tests/shortcuts.test.ts`; opening: real app (`runs/2026-11-25_0136_shortcuts/`) |
| KS-2 | The list is read-only; closing it returns the focus to the editor; application shortcuts do nothing while it is open and keys do not reach the note | not covered by a unit test (no DOM in the tests); real-app scenario `k-shortcuts` (`runs/2026-11-25_0136_shortcuts/`) |
| KS-3 | Every application, Rocksy editor, picker, panel and dialog shortcut and each chosen CodeMirror binding is listed in its group, and every row corresponds to a working binding | `app/ui/tests/shortcuts.test.ts` (declarations, installed keymaps, key tests of the handlers' sources) |
| KS-4 | Handlers, palette details, tooltips and the list use the same declarations where possible; a test fails when they differ | `app/ui/tests/shortcuts.test.ts` |
| KS-5 | Labels and key names follow the active language | `app/ui/tests/shortcuts.test.ts` |
| KS-6 | An application shortcut triggers with its exact modifiers only; the declared combinations behave as in 0.2.1 | `app/ui/tests/shortcuts.test.ts`; real-app scenario `k-shortcuts` (`runs/2026-11-25_0136_shortcuts/`) |
| KS-7 | Nothing is loaded or computed for the list before it is opened; no backend call and no write | `app/ui/tests/shortcuts.test.ts` (static imports and sources); real-app scenario `k-shortcuts` (`runs/2026-11-25_0136_shortcuts/`) (vault fingerprint) |

## Code

`app/ui/src/shortcuts.ts` (application declarations, matching, key names), `app/ui/src/shortcutsview.ts` (the view, loaded on demand: editor and field rows), `app/ui/src/app.ts` (command, `onKey`, palette, tooltips), `app/ui/src/editor/editor.ts` (Rocksy editor declarations), `app/ui/src/dialog.ts` (modal state), `app/ui/src/styles.css`.

To add an application shortcut: one line in `APP_SHORTCUTS`. To add a field with its own keys: its rows in `FIELD_KEYS`.
