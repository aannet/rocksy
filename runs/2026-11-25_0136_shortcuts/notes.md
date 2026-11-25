# List of keyboard shortcuts and exact modifiers (lot K) — 2026-11-25

Spec: `docs/specs/keyboard-shortcuts.md`. Branch `feat/lot-k`. Scenario: `app/ui/tools/app/k-shortcuts.json`.

Executable: built from this branch with `tools/build-win.sh --skip-ui` into the work folder `wt-lot-k` of the Windows test area, version 0.2.1 in the manifests, 14,064,640 bytes, sha256 `60b5192b…4850`.

Conditions: Windows 11, isolated instance (`ROCKSY_DATA_DIR` under the work folder), driven over CDP (injected key events, no physical keyboard), a two-note synthetic vault written by the scenario on the local disk `C:` (warm cache; no Google Drive, no cold start, no real or reference vault). Taken under the shared lock. The Windows user folder is replaced by `<user>` in the result.

## Observed (`k-shortcuts.json`)

| Check | Observed |
|---|---|
| Errors, CSP violations, processes left | none |
| Welcome screen, ribbon and status bar tooltips, palette details, French | text derived from the declarations, with "Maj" |
| View chunk | not in the resource list before the first opening, present after it |
| List opened from the palette | three groups; no tree filter and no right panel row (their commands do not exist); scrolls with Page Down |
| Keys while the list is open (Ctrl+P, O, E, W, Tab, \, F, Ctrl+Shift+F, Ctrl+Shift+P, Ctrl+B, Enter, typed text) | no picker, no mode, tab or pane change, no document modified |
| Tab in the list; focus moved to the editor by script, then a key | focus alternates between the close button and the list; the key does not reach the note and the focus comes back |
| Escape, close button | list closed, focus on the editor; a click beside the list changes nothing |
| Vault fingerprint around the openings | no file added, removed or changed |
| Ctrl+Shift+E, W, S, O, H, B, Ctrl+Shift with the `\` key, Ctrl+Alt+E | no command ran; default action not cancelled |
| Ctrl+Shift+P | no palette; default action cancelled |
| Ctrl+E, Meta+E, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+O, Ctrl+F, Ctrl+\, Ctrl+W, Ctrl+Shift+F | behave as before |
| Alt+Down, Ctrl+Z, Ctrl+Y, Ctrl+Shift+K | move line, undo, redo, delete line; the note ends with its first content |
| Second start in English | tooltips, palette details and list in English ("Shift", "Esc") |

A first run of the scenario sent lower-case letters with Shift, which a keyboard does not do: Ctrl+Shift+B then made the note dirty (CodeMirror read it as Ctrl+B). The scenario was changed to send upper-case letters, as a keyboard does, and replayed; only the second result is kept here.

## Not covered

A physical keyboard and non-US layouts. What WebView2 does with the combinations that are no longer consumed (injected events may not reach its own accelerators), including whether Ctrl+Shift+P would open a print dialog without the cancellation. The listed editor keys other than those above (checked against the installed keymaps by the unit tests). A dialog opened above the list. Existing real-app and browser-bench scenarios were not replayed. Startup timings.
