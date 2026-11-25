# File tree filter (lot B) — 2026-11-25

Spec: `docs/specs/tree-filter.md`. Branch `feat/lot-b`.

Executable: built from this branch with `tools/build-win.sh --skip-ui` into a work folder of the Windows test area (`wt-lot-b`), version 0.2.1 in the manifests, 14,061,568 bytes, sha256 `0d44e2d5…3dcb`.

Conditions: Windows 11 (build 26200), Intel i7-10750H. Isolated instance (`ROCKSY_DATA_DIR` under the work folder), driven over CDP. A copy of the x20 synthetic vault (22,765 files on disk, 19,062 shown in the tree, 20,747 tree entries) made with robocopy into the work folder, on the local disk `C:` (warm cache; no Google Drive, no cold start, no real vault; the reference vault was only read to make the copy). Autosave off. Index ready before typing. Real-app runs taken under the shared lock; other agents were building on the same machine during the night, so timings carry that noise. JSON results have the Windows user folder replaced by `<user>`.

## Real app (`real-app/tf-x20.json`)

| Check | Observed |
|---|---|
| `Ctrl+Shift+H` | Field focused and its text selected, also from a hidden sidebar; nothing with `Ctrl+H` or `Ctrl+Shift+Alt+H` |
| Typing | Rows, count and empty message as specified; focus stays in the field; no backend call recorded while typing, closing and reopening a folder, and clearing |
| Folder state | Expanded set and stored value unchanged while filtering; after clearing, the folders of the active file are expanded (normal reveal) |
| Escape, Enter | First Escape clears, second returns to the editor; Enter opens the first matching file |
| Snapshot tree after a restart | Query typed on the snapshot tree; after a file added from outside, the checked tree arrived and the query was applied to it (1 to 2 matches) |
| Vault change and close | Field cleared; the second vault is filtered on its own entries |
| Vault writes | Fingerprint (size and SHA-1 of every file) of the x20 copy identical before the first launch and after the typing, opening and relaunch steps, taken before the scenario's own external write |
| Errors | No error, no CSP violation at either close |

### Duration per keystroke

Real key events sent over CDP, 200 ms apart. `handler` is the time of the input handler (matching, row building, writing the visible rows in the DOM). `to frame` goes from the `keydown` to the first task after the next animation frame, so it includes the wait for the frame; it is close to, but is not, a measured paint.

| Final run, milliseconds | n | median | p95 | max |
|---|---|---|---|---|
| handler | 50 | 2.2 | 4.2 | 26.6 |
| to frame | 50 | 6.2 | 19 | 35.8 |

The 50 keystrokes leave out spaces (the words do not change, nothing is recomputed) and the programmatic clearings between queries. The maximum is the first keystroke on the tree, which folds every name.

First keystroke on a rebuilt tree (`a`, 17,871 rows), eight samples: handler 13.3 to 24.9 ms, to frame 17.6 to 31.5 ms.

Earlier passes of the same scenario the same night (result files overwritten, values read from the driver output): the very first keystroke took 36.5 ms in the handler and 51.5 ms to frame in the first pass, 21.8 ms and 39 ms in the second. So the 50 ms target held for the handler in every pass; to frame it was exceeded once, by 1.5 ms, on the first keystroke of a tree.

The first pass also reported one failed step, a fault of the scenario: it waited for the snapshot tree to be replaced after a restart with an unchanged vault, but `tree-updated` is only emitted when the tree changed (contract), so the footer keeps "snapshot, checking…". The scenario now adds a file from outside. In the same pass the first-keystroke samples recorded the clearing instead of the key.

## Browser bench

`browser/treefilter.json` (new scenario `treefilter`, 19,000-entry mock tree): no error, no CSP violation. Covers also the palette command, a picker and a dialog open (shortcut ignored), `Ctrl+Shift+Meta+H`, a tree update during a filter, vault change and close, and English. Handler plus forced layout over 60 programmatic queries: median 5.5 ms, p95 10.6 ms, max 16.1 ms; first query on a rebuilt tree 26.9 to 35.9 ms (an earlier pass: 15.3 to 18 ms). `browser/scale.json`, and the scenarios `reload`, `i18n` and `smoke` (results not kept), replayed without error.

Screenshots: `real-app/tf-x20-typed.png`, `real-app/tf-x20-snapshot.png`, `browser/tf-many.png`. At the minimum sidebar width (180 px) the three footer texts wrap on two lines.

## Not covered

A physical keyboard (the keys were sent over CDP, so a WebView2 or Windows binding of `Ctrl+Shift+H` would not show). Input method composition. Screen readers. Google Drive, cold start, the real vault. A dialog open in the real app (browser bench only). The existing real-app scenarios (`it-*`, `is-*`, `a5-*`) were not replayed. Startup timings were not compared.
