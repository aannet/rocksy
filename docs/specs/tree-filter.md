# Spec: file tree filter

Status: normative
Last verified at: branch feat/lot-b (target 0.3.0): UI tests, browser bench and real app on an x20 copy (`runs/2026-11-25_0135_tree-filter/`); open points in `docs/status.md`

## Scope

A text field above the file tree of the "Files" tab that narrows the tree to the files and folders whose name matches. UI only: it works on the `Tree` the page already holds, adds no IPC command, event or type (`app/CONTRACT.md` is unchanged), reads no file and writes nothing in the vault. It needs no index, unlike vault search (`docs/specs/vault-index.md`). It builds on the i18n catalogues (`docs/specs/i18n.md`).

## Matching

Substring, not fuzzy. The tree keeps its alphabetical order and does not rank results, so the scattered matches of a subsequence search would be noise among the about 19k files of the x20 synthetic vault (the real vault has about 950, `data/vault-kpis.json`); `Ctrl+O` already offers ranked fuzzy search (`app/ui/src/fuzzy.ts`).

The query is trimmed and split on spaces; every word must occur in the name of the same entry (any order). The name is the entry's own name, not its path (no path matching in 0.3.0, so `/` has no special meaning), as displayed: without the extension for a `.md` file, with it otherwise. Both sides are compared after NFC normalisation, then `foldText` (`app/ui/src/excerpt.ts`), then `œ` to `oe` and `æ` to `ae`: `foldText` alone keeps ligatures and does not fold decomposed accents. An empty or blank query means no filter. The matched part of a name is not highlighted in 0.3.0.

## Behaviour

- **Rows.** Matches and all their ancestor folders, in the normal order and indentation. Ancestors are shown open. A matching folder with no matching descendant is shown closed.
- **Folder clicks.** While filtering, opening or closing a folder is temporary. A folder opened this way shows its matching descendants, or all its children if it has none. These temporary states are forgotten when the words of the query change (a trailing space changes nothing) and when the filter is cleared; a new tree keeps them.
- **Scroll.** A change of the words shows the top of the list. Clearing the filter returns to the scroll position from before filtering, before the active file is revealed.
- **Active file.** Highlighted if it is among the rows. A change of active file while filtering neither adds rows, scrolls the list nor changes the stored folder state. Once the filter is cleared, the normal reveal of the active file applies (its ancestors are expanded and saved, as today). Opening a file while filtering expands nothing else: once the filter is cleared, its folders do not stay expanded unless the normal reveal of the active file expands them.
- **Keyboard.** `Ctrl+Shift+H` (and a command in the palette) shows the sidebar on the "Files" tab, focuses the field and selects its text. In the field: Enter opens the first matching file in tree order (also when its folder was closed during the filter), whatever its type; Escape clears a non-empty field, and on an empty field returns focus to the editor (without an editor to go to, the field only loses the focus). Both are ignored with Ctrl, Alt or Meta, and during an input method composition. A click on a row moves the focus to the tree, as without a filter: the keys of the field then need the shortcut again. Moving a highlight over the rows with Up and Down is deferred. Typing keeps focus in the field. The shortcut does nothing while a dialog or a picker (quick open, palette, vault or language chooser) is open. It requires exactly Ctrl and Shift: with Alt or Meta added it does nothing.
- **Shortcut.** `Ctrl+Shift+H` is accepted by the owner and handled by `onKey` (`app/ui/src/app.ts`) before the editor sees it. Its command id is `view.treeFilter`, under which the shortcut is declared in `app/ui/src/shortcuts.ts`. Checked in the real app with keys sent over CDP only, not with a physical keyboard (`docs/status.md`). See the keyboard shortcuts spec (`docs/specs/keyboard-shortcuts.md`).
- **Creation.** Revealing an entry created from the tree menu clears the filter (`docs/specs/tree-operations.md`, "Actions of E").
- **Lifetime.** The query survives a change of sidebar tab and hiding the sidebar. It is not persisted across launches. It is cleared as soon as the vault is changed or closed, without waiting for the new tree. Until the new tree arrives, a query typed meanwhile lists nothing (no row, no message, no count) and is applied to the new tree.
- **Empty result.** A message replaces the rows. It does not repeat the query.
- **Footer.** While filtering it also gives the number of matching entries (ancestors shown only as context are not counted; matches under a folder closed during the filter are).
- **Strings.** Placeholder, tooltip, command title, empty message and count come from the i18n catalogues of this feature (`app/ui/src/i18n/tree-filter.fr.ts` and `app/ui/src/i18n/tree-filter.en.ts`, keys `tree-filter.element`; see `docs/specs/i18n.md`). The active language is the one that spec defines.

## Invariants

| # | Invariant | Enforced by |
|---|---|---|
| TF-1 | Filtering calls no backend command and writes nothing in the vault | `calls no backend command and stores nothing while typing and opening folders (TF-1)` (`app/ui/tests/treefilter.test.ts`); scenarios `treefilter` and `tf-x20` (backend calls counted, vault fingerprint unchanged) |
| TF-2 | Every matching file and folder of the tree is listed, including those under collapsed folders | `lists every match, also under collapsed folders, in tree order (TF-2)` (`app/ui/tests/treefilter.test.ts`) |
| TF-3 | Every ancestor of a listed match is listed once, before it; apart from the children of a folder the user opens, no other entry is listed | `lists each ancestor once before its matches and nothing else, except under a folder the user opens (TF-3)` (`app/ui/tests/treefilter.test.ts`) |
| TF-4 | Matching ignores case, accents (composed or decomposed) and the `œ`/`æ` ligatures; words are substrings combined with AND, on the displayed name only | `ignores case, composed and decomposed accents and the ligatures, with substring words in AND (TF-4)`; `matches the displayed name only: no .md extension, other extensions kept, no path (TF-4)` (`app/ui/tests/treefilter.test.ts`) |
| TF-5 | While a filter is active, neither the expanded set used when unfiltered nor its stored value (`rocksy.tree.<root>` in `localStorage`) is modified, whatever is clicked or opened | `changes neither the expanded set nor its stored value while filtering (TF-5)` (`app/ui/tests/treefilter.test.ts`) |
| TF-6 | Clearing the filter restores the folder state from before filtering (then reveals the active file as usual) | `restores the folder state and the scroll position once cleared, then reveals the active file (TF-6)` (`app/ui/tests/treefilter.test.ts`) |
| TF-7 | A new tree (`tree-updated`) keeps the query and reapplies it to the new entries; a same-paths update only refreshes the footer and keeps rows and scroll position | `reapplies the query to a new tree; a same-paths update only refreshes the footer (TF-7)` (`app/ui/tests/treefilter.test.ts`) |
| TF-8 | The filter works on a snapshot tree (`fromSnapshot: true`) before the index is ready; a query typed then still applies to the checked tree | `filters a snapshot tree and applies the query to the checked tree (TF-8)` (`app/ui/tests/treefilter.test.ts`) |
| TF-9 | The filtered list stays virtualised: only the rows around the viewport are in the DOM | `stays virtualised on a large result (TF-9)` (`app/ui/tests/treefilter.test.ts`) |
| TF-10 | On the x20 synthetic vault, a keystroke updates the list in under 50 ms (target; measured values in the run of the spec header); folded names are computed at most once per tree, and an empty filter adds no work to tree loading | `folds each name at most once per tree and adds nothing to tree loading with an empty filter (TF-10)` (`app/ui/tests/treefilter.test.ts`); the 50 ms target is not covered by a test, it is measured in `runs/2026-11-25_0135_tree-filter/` |
| TF-11 | The shortcut, Enter and Escape behave as above, without the mouse | `opens the first matching file with Enter and clears then leaves the field with Escape (TF-11)`; `binds Ctrl+Shift+H with exact modifiers, as a palette command that does nothing under a dialog (TF-11)` (source check) (`app/ui/tests/treefilter.test.ts`); real keys in the scenarios `treefilter` and `tf-x20` |
| TF-12 | A query with no match shows the empty-result message and no row | `shows the empty-result message and no row (TF-12)` (`app/ui/tests/treefilter.test.ts`) |
| TF-13 | Names are escaped in every row and attribute; the query is never inserted as markup | `escapes names in rows and attributes and never inserts the query as markup (TF-13)` (`app/ui/tests/treefilter.test.ts`) |
| TF-14 | Changing or closing the vault clears the field and the temporary folder state; no row of the previous vault is filtered into the new one | `forgets the query and the temporary folders when the vault changes, and never filters the old tree (TF-14)` (`app/ui/tests/treefilter.test.ts`) |
| TF-15 | Filter strings follow I18N-10 in `docs/specs/i18n.md` | see I18N-10 |

## Tests and scenarios

- Unit tests: `app/ui/tests/treefilter.test.ts`, on the pure matching and row building and on the real `Sidebar` with a minimal stand-in for the DOM.
- Browser bench: `app/ui/tools/scenarios/treefilter.json` (typing, folder clicks, Escape, Enter, shortcut and its modifiers, palette, picker and dialog, tree update, vault change and close, timing on a 19k-entry tree, English). `app/ui/tools/scenarios/scale.json` and `app/ui/tools/app/it-x20.json` read `Sidebar` internals (`expanded`, `flatten`, `rows`, `treeEl`): keep those names or adapt both.
- Real app: `app/ui/tools/app/tf-x20.json`, on a copy of the x20 vault, with timing per keystroke.

## Code

| What | Where |
|---|---|
| Matching, row building, query and temporary folder state | `app/ui/src/treefilter.ts` |
| Field, rows, footer, empty message, keys in the field | `app/ui/src/sidebar.ts` |
| Shortcut, command `view.treeFilter`, reset on vault change | `app/ui/src/app.ts` |
| Text folding | `foldText` in `app/ui/src/excerpt.ts` |
| Style | `app/ui/src/styles.css` |
