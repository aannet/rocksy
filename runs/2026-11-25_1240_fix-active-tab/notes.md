# Text loss when the active note is activated again (SV-18): real app before and after the fix

Date: 2026-11-25, about 12:30 to 12:47. Branch `feat/fix-activetab` (base 69ffe54, lot H merged).

## Conditions

- Two exes cross-compiled from WSL with `tools/build-win.sh` (UI built by the script) into this fix's own folder of the Windows test area, never `bin` nor a release folder:
  - base: sources of 69ffe54 (from `git archive`), sha256 starts `31798afb2b66`;
  - fix: the sources committed with this note, sha256 starts `29c5df28e7f6`.
- Isolated instances (`ROCKSY_DATA_DIR` under the fix's test folder), driven over CDP by a copy of `app/ui/tools/drive.py` (identical to the repository) with `--exe`, `--it`, `--vaults` pointing at the fix's own folders, under the real-app lock (`flock ~/.cache/rocksy-target/realapp.lock`). Clicks and keys sent over CDP only, no physical mouse or keyboard. Only the processes the driver started were stopped (normal close, `ourPidsStillAlive` empty).
- Vault: synthetic, generated for this run with `tools/gen-vault.py --scale 1` plus one note `Self.md` that links to itself (`[[Self]]`), on the local disk (`C:`), copied afresh by each run (robocopy), warm cache. No Google Drive, nothing on `G:`, no reference vault.
- Scenario `app/ui/tools/app/fix-activetab.json`, the same for both exes. Results: `fix-activetab-base.json`, `fix-activetab-fix.json` (paths of the test area replaced by `<test-area>`). No scenario error in either run.

## What the scenario does

Two tabs open (`01_WORK/__DAILY NOTES SYNTH.md`, then `Self.md`). In `Self.md`, at the end of line 5, it types a marker with real key events, then shows the same note again in one of four ways, then waits 3.2 s (autosave runs 2 s after the last key) and reads the file through `read_file`:

| Case | Marker | Way the active note is shown again |
|---|---|---|
| A | ` AAA` | click on its own tab (`.tab.is-active`) |
| B | ` BBB` | click on its row in the file tree |
| C | ` CCC` | quick switcher (Ctrl+O, "Self", Enter) |
| D | ` DDD` | Ctrl+click on the link `[[Self]]` inside the note |

Undo: Ctrl+Z after case A and after case D. Last, a switch to the other tab and back.

## Results

| Step | Base (69ffe54) | Fix |
|---|---|---|
| A: editor after the tab click | marker gone (`Line to type after.`) | kept (`Line to type after. AAA`) |
| A: file after autosave | marker absent | marker written |
| A: Ctrl+Z | nothing left to undo | marker removed; the next autosave writes the file without it |
| B: editor after the tree click / file | marker gone / absent | kept / written |
| C: editor after the quick switcher / file | marker gone / absent (the document was even marked clean) | kept / written |
| D: editor after the link / file | marker gone / absent | kept / written |
| D: Ctrl+Z | no effect | ` DDD` removed, ` BBB CCC` kept |
| Switch away and back | the older text | the current text (` BBB CCC`) |
| Final file | `Line to type after.`: every marker lost | `Line to type after. BBB CCC`: what was typed, minus what was undone |

So the defect is reproduced in the real app on the base for the four ways, and absent on the fix.

## Not covered by this run

- The scroll position: the note is short (scroll 0 throughout), so keeping it is covered by the unit tests only.
- Search results and backlinks in the same note, files opened from outside the window, two panes, a reload or a conflict while another tab is loading, a rename while the note is not the active tab: unit tests and code reading only (`app/ui/tests/editorholder.test.ts`).
- Keys typed while the next tab is still being read (the editor still holds the previous note): unit test only; the window is short (the editor is hidden after 120 ms) and was not played in the real app.
- After the tab click the keyboard was on the page body in both builds (as noted for lot H); the first Ctrl+Z still removed the marker on the fix. How the key reached the editor was not investigated.
- Google Drive, a large real vault, a physical keyboard or mouse.
