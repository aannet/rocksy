# Spec: file tree filter

Status: normative
Last verified at: not implemented (target 0.3.0; no invariant has been verified)

## Scope

A text field above the file tree of the "Files" tab that narrows the tree to the files and folders whose name matches. UI only: it works on the `Tree` the page already holds, adds no IPC command, event or type (`app/CONTRACT.md` is unchanged), reads no file and writes nothing in the vault. It needs no index, unlike vault search (`docs/specs/vault-index.md`). It is implemented after the i18n lot.

## Matching

Substring, not fuzzy. The tree keeps its alphabetical order and does not rank results, so the scattered matches of a subsequence search would be noise among the about 19k files of the x20 synthetic vault (the real vault has about 950, `data/vault-kpis.json`); `Ctrl+O` already offers ranked fuzzy search (`app/ui/src/fuzzy.ts`).

The query is trimmed and split on spaces; every word must occur in the name of the same entry (any order). The name is the entry's own name, not its path (no path matching in 0.3.0, so `/` has no special meaning), as displayed: without the extension for a `.md` file, with it otherwise. Both sides are compared after NFC normalisation, then `foldText` (`app/ui/src/excerpt.ts`), then `œ` to `oe` and `æ` to `ae`: `foldText` alone keeps ligatures and does not fold decomposed accents. An empty or blank query means no filter. The matched part of a name is not highlighted in 0.3.0.

## Behaviour

- **Rows.** Matches and all their ancestor folders, in the normal order and indentation. Ancestors are shown open. A matching folder with no matching descendant is shown closed.
- **Folder clicks.** While filtering, opening or closing a folder is temporary. A folder opened this way shows its matching descendants, or all its children if it has none.
- **Active file.** Highlighted if it is among the rows. A change of active file while filtering neither adds rows nor changes the stored folder state. Once the filter is cleared, the normal reveal of the active file applies (its ancestors are expanded and saved, as today). Opening a file while filtering expands nothing else: once the filter is cleared, its folders do not stay expanded unless the normal reveal of the active file expands them.
- **Keyboard.** `Ctrl+Shift+H` (and a command in the palette) shows the sidebar on the "Files" tab, focuses the field and selects its text. In the field: Enter opens the first matching file; Escape clears a non-empty query, and on an empty field returns focus to the editor. Moving a highlight over the rows with Up and Down is deferred. Typing keeps focus in the field. The shortcut does nothing while a dialog is open.
- **Shortcut.** `Ctrl+Shift+H` is accepted by the owner. Its behaviour with the editor keymaps and in WebView2 is to verify in the real-app run. Its command id is `view.treeFilter`, under which the shortcut is declared in `app/ui/src/shortcuts.ts`. `Ctrl+Shift+E`, the more usual combination, is bound to nothing (it toggled Live Preview in 0.2.1). See the keyboard shortcuts spec (docs/specs/keyboard-shortcuts.md).
- **Lifetime.** The query survives a change of sidebar tab and hiding the sidebar. It is not persisted across launches. It is cleared as soon as the vault is changed or closed, without waiting for the new tree.
- **Empty result.** A message replaces the rows. It does not repeat the query.
- **Footer.** While filtering it also gives the number of matching entries (ancestors shown only as context are not counted).
- **Strings.** Placeholder, tooltip, command title, empty message and count come from the i18n catalogues of this feature (future files app/ui/src/i18n/tree-filter.fr.ts and tree-filter.en.ts, keys `tree-filter.element`; see `docs/specs/i18n.md`). The active language is the one that spec defines.

## Invariants

| # | Invariant | Enforced by |
|---|---|---|
| TF-1 | Filtering calls no backend command and writes nothing in the vault | not covered by a test yet |
| TF-2 | Every matching file and folder of the tree is listed, including those under collapsed folders | not covered by a test yet |
| TF-3 | Every ancestor of a listed match is listed once, before it; apart from the children of a folder the user opens, no other entry is listed | not covered by a test yet |
| TF-4 | Matching ignores case, accents (composed or decomposed) and the `œ`/`æ` ligatures; words are substrings combined with AND, on the displayed name only | not covered by a test yet |
| TF-5 | While a filter is active, neither the expanded set used when unfiltered nor its stored value (`rocksy.tree.<root>` in `localStorage`) is modified, whatever is clicked or opened | not covered by a test yet |
| TF-6 | Clearing the filter restores the folder state from before filtering (then reveals the active file as usual) | not covered by a test yet |
| TF-7 | A new tree (`tree-updated`) keeps the query and reapplies it to the new entries; a same-paths update only refreshes the footer and keeps rows and scroll position | not covered by a test yet |
| TF-8 | The filter works on a snapshot tree (`fromSnapshot: true`) before the index is ready; a query typed then still applies to the checked tree | not covered by a test yet |
| TF-9 | The filtered list stays virtualised: only the rows around the viewport are in the DOM | not covered by a test yet |
| TF-10 | On the x20 synthetic vault, a keystroke updates the list in under 50 ms (target, not measured); folded names are computed at most once per tree, and an empty filter adds no work to tree loading | not covered by a test yet |
| TF-11 | The shortcut, Enter and Escape behave as above, without the mouse | not covered by a test yet |
| TF-12 | A query with no match shows the empty-result message and no row | not covered by a test yet |
| TF-13 | Names are escaped in every row and attribute; the query is never inserted as markup | not covered by a test yet |
| TF-14 | Changing or closing the vault clears the field and the temporary folder state; no row of the previous vault is filtered into the new one | not covered by a test yet |
| TF-15 | Filter strings follow I18N-10 in `docs/specs/i18n.md` | see I18N-10 |

## Tests and scenarios

- Unit tests (Vitest, new test file under `app/ui/tests/`): keep matching and row building pure, apart from the DOM, for TF-2 to TF-8, TF-12 and TF-13.
- Browser bench: a new scenario for typing, Escape, shortcut, tree update and vault change. `app/ui/tools/scenarios/scale.json` reads `Sidebar` internals (`expanded`, `flatten`, `rows`, `treeEl`), as does `app/ui/tools/app/it-x20.json`: keep those names or adapt both; add the filter timing there (TF-10). `app/ui/tools/scenarios/reload.json` reads the footer text: unchanged when no filter is active.
- Real app: a dated run on an x20 copy for TF-10.
- With the implementation: the shortcut and usage in `release/README.md`, its row in `docs/README.md`, `docs/status.md`.

## Code

`app/ui/src/sidebar.ts` (tree, folder state, rendering), `app/ui/src/app.ts` (shortcut, command, vault change: today `openVault` does not tell the sidebar before the new tree arrives), `app/ui/src/excerpt.ts` (`foldText`), `app/ui/src/styles.css`.
