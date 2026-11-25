# Spec: right panel (details of the current note)

Status: normative
Last verified at: branch feat/lot-c2 (target 0.3.0): UI tests, browser bench and real app on synthetic vaults (`runs/2026-11-25_0230_right-panel/`); open points in `docs/status.md`

## Scope

A second side panel, on the right of the workspace, that shows details of the active document: the outline of the note, its properties (frontmatter), its tags, its incoming links (backlinks), its outgoing links and information about the file. All of this is in the 0.3.0 scope.

Fixed decision: the "Links" tab of the left sidebar moves to this panel. The left sidebar keeps Files, Search and Tags.

No IPC command, event or type is added or changed: `app/CONTRACT.md` stays as it is. The panel uses the existing `backlinks`, `outgoing_links` and `file_tags` commands; everything else is derived by the UI from what it already holds.

Related: the keyboard shortcuts spec (docs/specs/keyboard-shortcuts.md), `docs/specs/vault-index.md` (link index), `docs/specs/startup.md` (startup order), `docs/specs/ui-safety.md` (escaping, CSP), `docs/specs/tree-filter.md` (the other change to the left sidebar).

## Layout and behaviour

### Active document

The panel describes one document: the active tab of the focused pane. With two panes there is still one panel, and it follows the focus. A link clicked in the panel opens in the focused pane.

The 0.2.1 sources told the sidebar about the active document only on a change of focused pane and at the end of an activation: not when the last tab of the only pane was closed, when closing the last tab of one of two panes removed that pane, or when a split created an empty focused pane (found by reading the code). One notification of the application (`App.panelChanged`) now covers every change of the active document, including "no document", its loading, its modification date (save, reload), the vault and `index-ready`; text changes are notified from the editor update. The left sidebar receives the three cases above too, so its active file highlight and the "This file" mode of the tags panel follow them.

### Sections

One scrolling column with a header (icon and name of the document) and sections stacked in this order, each foldable: Outline, Properties, Tags, Incoming links, Outgoing links, File info. Folding a section is remembered; on first use every section is unfolded.

| Active document | Outline | Incoming links | Outgoing links |
|---|---|---|---|
| Markdown note (`.md`, `.markdown`) in the open vault | yes | yes | yes |
| Markdown note outside a vault, or no vault open | yes | message | message |
| Text file or file without extension (opened in the editor) | yes (same parser as notes) | as in 0.2.1: yes in the vault, message outside | section absent (0.2.1 shows it, always empty) |
| Canvas or image in the open vault | message | yes | section absent |
| Canvas or image outside a vault | message | message | section absent |
| Document being loaded | waiting state, nothing from the previous document stays clickable | same | same |
| Document that failed to load | message | as its path and kind allow | message |
| No document (welcome screen, empty pane) | one message for the whole panel, no header name, no row | | |

Between a change of active document and the computation that follows the paint, the derived sections are empty. A folded section keeps no row.

Before lot D the index covers `.md` only (`app/crates/rocksy-core/src/tags/store.rs:153-156`): a `.markdown` note shows an empty outgoing section, as in 0.2.1.

| Active document | Properties | Tags | File info |
|---|---|---|---|
| Markdown note, text file or file without extension, in or outside a vault, or with no vault open | yes | yes | path, counts, modification date |
| Canvas | section absent | section absent | path, modification date |
| Image | section absent | section absent | path |
| Document being loaded | waiting state | waiting state | waiting state |
| Document that failed to load | message | message | path |
| No document | covered by the single message above | | |

### Outline

- Source: the syntax tree of the editor state of the active document (`App.stateOf`), parsed by `app/ui/src/editor/mdlang.ts`. Neither the disk nor the index is read, so unsaved edits appear and the outline works without a vault and in a read-only document.
- Headings: `ATXHeading1` to `ATXHeading6`, `SetextHeading1` and `SetextHeading2`. Fenced and indented code blocks and the frontmatter contribute nothing. "Frontmatter" means what the editor parser calls so: in particular, an opening `---` on the first line that is never closed makes the whole note frontmatter, hence an empty outline. The outline stays faithful to the editor; changing the parser is a separate change (the index only accepts a closed frontmatter, VI-2 in `docs/specs/vault-index.md`).
- Headings inside a quote, a callout or a list item are headings for the parser and are listed.
- Row text: the heading without its markers (`#`, closing `#`, setext underline), inline markup reduced to its visible text (emphasis, code, highlight; a wikilink shows its alias, else its target; a Markdown link shows its label). The lines of a multi-line setext heading are joined with a space. A bare `[text]` (no destination, no reference label) is not a link and stays as written; an image shows its alternative text without the `|width` suffix; an embed shows its alias, else its target; a wikilink target is shown as written, `#heading` included; HTML tags and entities stay as written. A heading with no text is not listed. A row is cut to 200 characters.
- Order is document order; indentation follows the level (a skipped level is not filled in). Rows are not collapsible in 0.3.0. At most 2,000 rows are rendered, followed by a line giving the number left out.
- No heading: a message says so.
- Click: the editor of the focused pane scrolls to that heading, puts the cursor on its first line, flashes it (`revealLines`) and takes the focus. The target is found by position, not by heading text, so duplicates and setext headings work. If the text changed since the rows were computed, the position of the row is mapped through the edits and the outline is recomputed; when the heading was deleted or no heading of that level starts on the mapped line, the click only recomputes: it never lands on another heading.
- Timing: nothing is extracted or rendered inside the editor update that handles a keystroke. A change only (re)arms a timer; extraction runs 300 ms after the last change, outside that update. A change of active document computes at once, after the editor has painted. A reload from disk counts as a change. The DOM is replaced only when the rows differ.
- Large note: the editor parser does not necessarily cover the whole document (its background work stops some distance after the viewport, `MaxParseAhead` in the CodeMirror language package). The panel asks for the rest in slices, each with a 20 ms `ensureSyntaxTree` budget, yielding between slices. When the first slice does not reach the end, it shows the headings already parsed with a line saying the outline is incomplete, and replaces it when the tree reaches the end. Slices stop when the document, its text, the panel or the section changes. The reference case is a note of about 320 KB. Measured in Node on a synthetic note of that size (`app/ui/tests/extract-timing.test.ts`, one machine, 2026-11-25, median of 21 runs): 4 to 6 ms to extract the outline from a complete tree, 4 to 5 ms for the word count, against 80 to 90 ms to parse the whole note (median of 5). WebView measurements: `runs/2026-11-25_0230_right-panel/`.
- Nothing is computed while the panel is closed or the Outline section is folded.

### Derived sections: common rules

Outline, Properties, Tags and the counts of File info come from the editor state of the active document (`App.stateOf`), never from the disk or the index, so they include unsaved edits and work without a vault, outside a vault and in a read-only document. They share the schedule of the outline: nothing is computed, serialised or sent inside the editor update of a keystroke; 300 ms after the last change, or at once after a change of active document once the editor has painted. A reload from disk counts as a change. Nothing is computed for a section that is folded or while the panel is closed. The DOM of a section is replaced only when its result differs.

### Properties

The frontmatter of the note, read-only: no editing, no click action, no link or tag rendering inside a value.

- Frontmatter: a first line `---` closed by a later line `---` or `...` (trailing spaces or tabs allowed), the fence rule of `app/ui/src/editor/mdlang.ts`. None: a message says so. Opened and never closed: a message says that the frontmatter is not closed, and no property is listed.
- The UI has no frontmatter value parser today (Live Preview only counts lines). The panel uses a small line-based reader, not a YAML parser. A key is a line that does not start with a space, a tab, `-` or `#` and has a `:` followed by a space, a tab or the end of the line. The key is the text before that colon, trimmed, without surrounding quotes.
- A value written on the key line is shown as written, trimmed, with one pair of matching outer quotes removed. Escapes, comments, types, dates, anchors and aliases are not interpreted; a flow list such as `[a, b]` stays as text.
- A key with nothing after the colon followed only by `- item` lines (indented or not) shows those items as a list, quotes handled as above. Any other continuation (nested map, block scalar introduced by `|` or `>`, multi-line value) is shown as the raw lines of the file, after the value of the key line if there is one. Blank lines and lines starting with `#` (indented or not) are skipped, except inside a block scalar, whose trailing blank lines are dropped. A key with no value shows an empty value.
- Keys are listed in file order, duplicates included. Lines that belong to no key are not shown. At most 200 keys, followed by a line giving the number left out; a displayed value is cut to 500 characters, counted over the whole value of a key (value, list items or raw lines, one more per line break between them).
- Stated limit: for unusual YAML the panel can differ from what a YAML parser would read, and from the Tags section, which uses the core parser. The number shown by the folded "Propriétés" block of Live Preview is a count of lines, not of keys.

### Tags

- Source: `file_tags(path, text)` with the text of the editor state, as the "This file" mode of the tags panel already does. It reads no file, so it works with unsaved text, outside a vault and with no vault open. Inline and frontmatter tags follow the "Tag rules" of `app/CONTRACT.md`.
- One row per distinct tag of the note (compared ignoring case, first spelling shown) with its number of occurrences, sorted by name. Parent levels that the note does not carry are not added, and a parent's number does not include its descendants. At most 400 rows, followed by a line giving the number left out. No tag: a message says so.
- The call is made only when the section is visible and unfolded and the document or its text has changed. A late answer for an earlier document or text is dropped. On error, a message replaces the rows. The whole text goes through IPC at each such pass; its cost on a large note is not measured.
- Click: shows the fragments of that tag, and of its descendants, in the existing tags panel of the left sidebar, opening the sidebar if needed (the path of a click on a tag in the editor, `App.openTag`). For a note in the open vault the tags panel keeps its current mode. For a document outside the open vault it is switched to "This file", since vault fragments cannot contain that file.
- Limit: in "Vault" mode the fragments come from the saved, indexed content. A tag not yet saved can give no fragment, or only those of other notes. In "This file" mode the fragments are those of the active document at the time of the request; the tags panel does not recompute them while typing, as in 0.2.1.

### File info

- Path: the full path as the application holds it, and the vault-relative path for a file in the open vault. No click action and no copy action in 0.3.0.
- Words and characters: the definition of the status bar, over the whole editor text, frontmatter and Markdown markers included; characters are UTF-16 units, a line break counting as one. One function (`countText`) serves both, so they agree once both have refreshed.
- Modification date: `FileContent.mtimeMs` as kept on the open document, updated by a successful save and by a reload. It is the date of the content last read or saved, not a live reading of the disk: in a conflict, or after the file was deleted, it keeps the earlier value. Formatted with the locale of the active language. Unsaved edits do not change it.
- Images are not read through `read_file`, so they have no modification date in the UI. A canvas has one, and no counts. A value that is not available is left out, never estimated.
- Not included: file size, creation date, read-only reason, line endings.

### Links

The behaviour of the 0.2.1 `app/ui/src/linkspanel.ts` is kept, in the new place:

- The two link sections use `backlinks` and `outgoing_links` only, called only while the panel is visible (open, with a document that allows them), and not while that document is loading. A folded link section still gets its count.
- They describe the **saved** content as indexed. An unsaved link appears after the save and the `index-ready` that follows.
- Refresh is keyed on the vault, the document path and `IndexReady.linksGeneration`: nothing is asked again while the three are unchanged. It is evaluated on every notification of the panel. A late answer for a previous document is dropped. On a change of document the rows of the previous one are removed at once (0.2.1 dimmed them until the answer); on a new generation the rows stay until the answer. After an error the request is made again at the next evaluation. The DOM is replaced only when the result differs.
- Known limit carried over: an edit that changes the text around a link without moving any link leaves `linksGeneration` unchanged, so a displayed excerpt can stay old until the next refresh.
- Incoming links are grouped by source note; outgoing links are in text order, unresolved ones marked and counted. Clicking an incoming link opens the source at the link; clicking an outgoing link opens the target (at its heading if any) or says it was not found. "Index in preparation" and error messages are unchanged.
- Following a heading link still uses `findHeadingLine`, which only knows ATX headings. 0.3.0 does not change it: aligning it with the outline on setext headings is a later change.

### Opening, width, persistence, shortcut

- Open and close: a palette command (`view.rightPanel`) that toggles the panel, bound to `Ctrl+Shift+B`, and a close button in the panel header. The ribbon button `rb-links` and the command `view.links` open the panel if closed and unfold the two link sections. There is no second ribbon button. Showing the panel with the shortcut or the command does not move the focus out of the editor, and a mouse press in the panel does not either (a side effect: text of the panel cannot be selected with the mouse). Closing it moves the focus to the editor only when the focus was inside the panel. The shortcut does nothing while a dialog is open.
- `Ctrl+Shift+B` is accepted by the owner. It is declared in `app/ui/src/shortcuts.ts` under the command id `view.rightPanel`; checked in WebView2 with an injected key event only. It differs from the tree filter shortcut. See the keyboard shortcuts spec (docs/specs/keyboard-shortcuts.md).
- The two side panels are independent. `Ctrl+Shift+F` and the left sidebar toggle do not touch the right panel.
- Width: drag handle on the left edge, default 290 px, clamped to 180–600 px, and never leaving the workspace narrower than 300 px while the window allows it. In a window too narrow for that, the panel shrinks (down to 180 px) and stays usable; it is not closed automatically.
- Persistence, in `localStorage`, global to the application: `rocksy.rightPanel` (`1`: open), `rocksy.rightPanelWidth`, `rocksy.outlineFold`, `rocksy.propertiesFold`, `rocksy.tagsFold`, `rocksy.fileInfoFold` (`1`: folded), and the existing `rocksy.linksIn` and `rocksy.linksOut` (`0`: folded, as in 0.2.1). Unavailable or invalid values give the defaults. The panel is closed on first launch.
- Closed panel on startup: the panel chunk is not requested and no extraction, link or tag command runs for the panel. Open panel on startup: its column is reserved before the first document is shown (no shift of the editor), with or without a vault; its module is loaded and filled only after the editor is usable (`docs/specs/startup.md`). The panel has its own lazy chunk and does not require the left sidebar to be loaded.

### Safety and strings

- Heading text, property keys and values, tags, note names, paths, targets, aliases, excerpts and error messages come from files: they are inserted as text nodes or escaped (`escapeHtml`, `segmentsHtml`). No inline script, no event attribute, no new source in the content security policy; heading indentation uses classes.
- Every user-visible string of the panel comes from the i18n catalogues: `app/ui/src/i18n/right-panel.fr.ts` and `app/ui/src/i18n/right-panel.en.ts` (keys `right-panel.element`); the moved links strings keep their own `links` catalogue (see `docs/specs/i18n.md`). The modification date goes through `formatDate`.

## Invariants

| # | Invariant | Enforced by |
|---|---|---|
| RP-1 | The left sidebar has no Links tab; links are shown only in the right panel; `view.links` and `rb-links` open it | source check in `app/ui/tests/rightpanel.test.ts`; browser scenarios `right-panel` and `links` |
| RP-2 | The outline lists ATX H1-H6 and setext H1-H2 headings in document order with their level, including those in quotes and list items | extractor: `app/ui/tests/outline.test.ts`; rendering: browser scenario `right-panel` and real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`) |
| RP-3 | Nothing inside a code block or the frontmatter appears in the outline | extractor: `app/ui/tests/outline.test.ts` |
| RP-4 | The outline is built from the editor state: it follows unsaved edits and reloads, and works without a vault, outside a vault and in a read-only document | `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` |
| RP-5 | A click on an outline row reveals that very heading, including a duplicate title, a setext heading, or after an edit not yet reflected in the rows | `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` |
| RP-6 | No extraction, tag command or panel rendering runs in the editor update of a keystroke; after typing they wait 300 ms of quiet | `app/ui/tests/rightpanel.test.ts` (controller); the editor update calls nothing else of the panel by reading `app/ui/src/app.ts`, not by a test |
| RP-7 | On a partially parsed note the panel marks the outline as incomplete and completes it in slices, each with a 20 ms `ensureSyntaxTree` budget, yielding between slices; it drops the work when it is no longer wanted | `app/ui/tests/rightpanel.test.ts`; incomplete flag also in `app/ui/tests/outline.test.ts` |
| RP-8 | Panel closed: no extraction and no `backlinks`, `outgoing_links` or panel `file_tags` call; Outline, Properties, Tags or File info folded: nothing is computed or requested for it | `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` (mock call log) |
| RP-9 | Links come from the saved, indexed content and are asked again only when the vault, the document or `linksGeneration` changes; a late answer never replaces a newer one | `app/ui/tests/rightpanel.test.ts`; browser scenarios `links` and `reload` |
| RP-10 | The panel always describes the active document of the focused pane, including after a change of pane, a split, the removal of a pane, the closing of the last tab and a vault change; with no document it holds no stale row | controller cases: `app/ui/tests/rightpanel.test.ts`; pane, split, last tab and vault cases: browser scenario `right-panel` and real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`) |
| RP-11 | Each kind of document shows what the table in "Sections" says | `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` |
| RP-12 | Open state, width and folding survive a restart; invalid or unavailable storage gives the defaults; nothing is written in the vault | `app/ui/tests/rightpanel.test.ts`; reload in the browser scenario `right-panel`, restart in the real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`); "nothing in the vault": vault fingerprint of that run |
| RP-13 | The width stays within its bounds, after dragging and after reading storage | `app/ui/tests/rightpanel.test.ts`; drag in the browser scenario `right-panel` (synthetic mouse events); window narrower than the minimum not tried in a browser |
| RP-14 | Closed at startup: the panel chunk is not requested and no extraction or link command runs (mock call log). Open at startup: its column is reserved before the first document and the panel loads after the editor is usable | closed: browser scenario `right-panel` and real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`); order of the start-up calls: source check in `app/ui/tests/rightpanel.test.ts`; the absence of a shift of the editor is not covered by a test |
| RP-15 | Hostile heading, property, tag, path, note name, alias or excerpt text is displayed literally; no CSP violation | `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` |
| RP-16 | Opening the panel or clicking in it keeps the editor focus, except that an outline, link or tag fragment destination may focus its editor | browser scenario `right-panel` and real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`) (shortcut, outline row, section header, drag); not covered by a unit test |
| RP-17 | Panel strings follow I18N-10 in `docs/specs/i18n.md` | see I18N-10 |
| RP-18 | Properties lists the keys and values of a closed frontmatter as described, from unsaved text too; an unclosed or absent frontmatter gives its message; nothing in the section edits the note | reader: `app/ui/tests/noteinfo.test.ts`; unsaved text: `app/ui/tests/rightpanel.test.ts`; messages: browser scenario `right-panel`; absence of editing not covered by a test |
| RP-19 | Tags lists the distinct tags returned by `file_tags` for the editor text, with their counts; a late answer never replaces a newer one | grouping and counts: `app/ui/tests/noteinfo.test.ts`; call and late answers: `app/ui/tests/rightpanel.test.ts` |
| RP-20 | A click on a tag shows its fragments in the tags panel, in "This file" mode for a document outside the open vault | browser scenario `right-panel` and real app scenario `right-panel` (`runs/2026-11-25_0230_right-panel/`) |
| RP-21 | File info shows the path, the same word and character counts as the status bar and the `mtimeMs` of the last read or save, and leaves out what is not available | count: `app/ui/tests/noteinfo.test.ts`; sharing, path and date: `app/ui/tests/rightpanel.test.ts`; browser scenario `right-panel` |

## Tests and scenarios

- Unit tests: `app/ui/tests/outline.test.ts`, `app/ui/tests/noteinfo.test.ts` (pure extractors), `app/ui/tests/rightpanel.test.ts` (controller, preferences, escaping).
- The mock backend accepts `panel=0|1` (closed or open, default width and folding); the browser driver adds `panel=0` to the first navigation of a scenario that does not say otherwise.
- Browser scenarios: `app/ui/tools/scenarios/right-panel.json`, and `links.json`, `reload.json`, `i18n.json` in the same folder.
- Real-app scenarios: `app/ui/tools/app/right-panel.json`, and `a5-links.json`, `a5-csp.json`, `a5-integrity.json`, `is-f7.json`, `is-w1.json`, `is-x20.json`, `i18n-en.json`, `i18n-fr.json` in the same folder.

## Code

| What | Where |
|---|---|
| Sections by kind of document, schedule, parse slices, tags, link refresh, folding (no DOM) | `app/ui/src/rightpanelmodel.ts` |
| Panel DOM, header, resize handle, clicks (lazy chunk) | `app/ui/src/rightpanel.ts` |
| Rows of the two link sections | `app/ui/src/linkspanel.ts` |
| Open state and width (startup code) | `app/ui/src/rightpanelprefs.ts` |
| Outline, properties, tag rows, word count | `app/ui/src/outline.ts`, `app/ui/src/noteinfo.ts` |
| Notification, commands, ribbon, column reservation, lazy loading | `app/ui/src/app.ts`, `app/ui/src/main.ts`, `app/ui/index.html`, `app/ui/src/styles.css` |
| Tag selected in "This file" mode | `Sidebar.selectTag` in `app/ui/src/sidebar.ts` |

What else to update when one of these changes: the rows of `docs/impacts.md`.
