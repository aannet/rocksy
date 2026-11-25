# Lot H: editable title above a note, in the real app

Date: 2026-11-25, about 11:45 to 12:15. Branch `feat/lot-h` merged with `feat/0.3-base` (46528b5, lot I included), the sources committed with this note.

## Form shipped

The primary form of `docs/specs/link-update.md` (H): a CodeMirror block widget at position 0. The fallback (a fixed header above the editor) was not needed: no lost keystroke and no caret jumping to the editor was seen.

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` into the lot's own folder of the Windows test area; sha256 starts `34fec919`. Baseline for latency and scrolling: the same sources with the title extension left out of the editor, sha256 starts `f10861c7` (not committed code).
- Isolated instances (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by the lot's copy of `app/ui/tools/drive.py` (identical to the repository except its base folder), under the real-app lock. Clicks and keys sent over CDP only, no physical mouse or keyboard.
- Vault: synthetic, generated for the lot with `tools/gen-vault.py --scale 1` (not a reference vault), on the local disk (`C:`), copied afresh by each scenario, warm cache. No Google Drive, nothing on `G:`.
- Other agents were working on the same machine. A first run, interrupted by a reboot of the machine, is not counted.
- Fingerprints: every file and folder, size and SHA-1, names compared with their case. Paths of the test area are replaced by `<test-area>`.

## `h-title` (`h-title.json`, captures `h-*.png`)

No scenario error, no CSP violation, no process of ours left.

| Step | Observed |
|---|---|
| Open a note with frontmatter | Title first in the editor, 54 px high, above the properties; the note text holds nothing of it |
| `a/b: ?` typed, Enter, Escape; then `<x>` and a click in the text | Reason under the field; no command sent; Escape restores the name and gives the previous selection back; the click reverts with a toast. Vault unchanged |
| Rename with Enter | `plan_move` then `apply_plan`; file renamed, 10 links in 6 notes rewritten, nothing else changed; focus in the editor, same selection and text |
| Undo | Vault identical to the start (bytes), the field shows the old name |
| Case-only rename | Only the name's case changes; no note rewritten; undo identical |
| Rename by a click in the text | Renamed, focus stays in the text; undo identical |
| Tab clicked while the title is edited | The note of the edit is renamed, the other one is shown; undo identical. The focus is then on the page body, as after the same tab click without an edit (`H5_plainTabClick`) |
| Text typed in the note, then rename by title | Saved first, kept, editor equal to the disk; after the undo of the rename, Ctrl+Z still removes the typed line; vault identical to the start |
| Name of another note of the folder | Marked as taken |
| Preview (canvas references) cancelled | Only `plan_move`; toast "not renamed"; vault unchanged |
| File deleted by another program while its title is edited | Conflict: edit abandoned with a toast, plain text with the reason; no command sent |
| Caret far in a 310,000-character note, title typed at the top | The view stays at the top, the keys go to the title, Escape returns to the editor with its selection |

In one earlier pass of the same sources before the merge, the field showed "not listed in the file tree yet" as plain text for 17 ms between the answer of `apply_plan` and the new listing; the pass above did not show it.

## Typing latency (`h-latency-*.json`)

`latencyStart`/`latencyStop` of the app, 145 keys per series, two series per note and per run, runs alternated (with, without, with, without). Editor update, median / 95th percentile in ms. Note A: 240,000 characters, the title rendered while typing. Note B: 310,000 characters, caret near line 20, title not rendered at the time of the count.

| Run | Note A, series 1 and 2 | Note B, series 1 and 2 |
|---|---|---|
| With title, run 1 | 1.6 / 2.2, 1.5 / 2.2 | 2.2 / 3.0, 2.2 / 3.0 |
| Without, run 1 | 1.7 / 2.2, 1.6 / 2.2 | 2.4 / 3.6, 2.2 / 3.0 |
| With title, run 2 | 1.5 / 2.2, 1.6 / 2.4 | 2.3 / 3.2, 2.2 / 3.2 |
| Without, run 2 | 1.7 / 2.4, 1.4 / 2.0 | 2.1 / 2.9, 2.3 / 3.1 |

No difference beyond the spread between runs. The figures with layout follow the same pattern.

## Scroll restore and jump to a line (`h-scroll-*.json`)

Long note, scroll position set, then six switches to another tab and back; `openAt` called twice for four lines.

- Restore: stable at 300 px in both builds. At 4,000 px both builds drift the same way (+52, +52, +26 ... px; first visible line 182 to 186). At 20,000 px both drift, by a different amount: with the title the position goes from 20,019 to 20,627 px (line 663 to 710), without it from 20,075 to 20,293 px (line 664 to 695).
- Jump: the same offsets in both builds, including a second call to the same line that leaves it far out of view (for line 801: 80 px from the top, then 3,227).
- So the drift and the second jump exist without the title; that the title has no effect on the size of the drift is not shown (one position differs).

## Other replays on the same exe

- `g-rename` (`g-rename.json`): no scenario error, no CSP violation; undo identical to the start (bytes) for R2, R3, R4; R5 text kept and link rewritten; R6 refused with the vault unchanged; R7 undone from the dialog, leaving the atomic-write temporary file of the killed process, as already documented.
- `i-copy` (`i-copy.json`): no scenario error, no CSP violation; nothing changed by the refusals nor outside the vault.

## Browser bench

Scenario `title` (Edge, mock backend) on the UI build of the same sources (`browser-title.json`): no error, no CSP violation. Window focus loss is simulated there by overriding `document.hasFocus`.

## Not covered by this run

A real loss of the window focus; a real input method; a physical mouse or keyboard; a read-only note and a note outside the vault in the real app (browser bench and unit tests); closing the window or switching vaults during an edit; a rename by title during a copy; Google Drive; a large real vault.
