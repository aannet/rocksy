# Lot E: tree context menu and name dialog in the browser bench and the real app

Date: 2026-11-25, about 03:15 to 03:30. Branch `feat/lot-e` (changes on top of 25e8fdf, committed with this note). No Rust source changed. After the runs one line was added in `app/ui/src/app.ts` (the tree listeners are also told when opening a vault fails); it was covered by no run.

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` into the lot's own folder of the Windows test area, from the UI built just before.
- Real app: isolated instance (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by `app/ui/tools/drive.py` (copy in the lot's folder), under the real-app lock.
- Vault: a fresh copy of the synthetic x1 vault on the local disk (`C:`), warm cache, plus a `.obsidian` folder. No Google Drive, nothing on `G:`.
- Browser bench: headless Edge, simulated backend, same driver.
- Other agents were working on the same machine: durations are observations, not measurements.
- The file explorer and the clipboard were never asked: `revealPath` and `copyPath` of the page's backend object were replaced by recording stubs, and the step that clicks the three items first checks that the stubs are in place.
- Mouse and keys are events sent over CDP, not a physical mouse or keyboard.

## Real app: `app/ui/tools/app/e-treemenu.json` (`e-treemenu.result.json`)

No error reported by the driver, no CSP violation recorded by the page, closed normally (31 ms).

| Step | Observed |
|---|---|
| A1, A2 right click on a folder row, then on a file row | WebView2 sends the context menu event for a right click: five items on the folder, three on the file, the row highlighted; Up and Down wrap; Escape closes and the focus is on the row; a press outside closes |
| A3 vault name, then a scroll of the tree | four items (no relative path); the scroll closes the menu, focus back on the vault name |
| A4 new note in a folder | dialog with "Sans titre" selected and `.md` beside it; `a:b`: reason shown, OK disabled, Enter sends nothing (0 calls); accepted name: the note opened 53 ms after Enter, its row active and in view, folder expanded, editor focused; text typed and saved |
| A5 new folder from the vault name by keyboard, then a note inside it | defaults "Nouveau dossier" and "Sans titre"; the second command was accepted once the folder was listed; the next default is "Nouveau dossier 1" |
| A6 a file with the typed name written on disk just before Enter | one `create_note` call, refused: the dialog stays open with "already taken", OK disabled |
| A7 folder removed from disk while its dialog is open | the dialog closes with the toast "no longer on disk"; nothing created |
| A8 copy path, copy relative path, show in the file explorer (stubbed) | the entry's absolute path, `relative` false then true, then the reveal call, each with the clicked entry's path (`A9_ops`); a toast after each copy, none for the reveal |
| Whole run (`vaultDiff_whole`) | 3 files and 1 folder added: the two notes and the folder created through the menu, and the file the script wrote for A6; nothing removed or changed (the folder of A7 was created and removed by the script) |

An earlier pass of the same scenario had four errors caused by the scenario itself: the tree was too short to scroll at A3, the menu stayed open over the next row, and the following clicks landed on it (its "copy path" ran, stubbed). The scenario was corrected and replayed whole; the result kept here is that second pass.

## Browser bench: `app/ui/tools/scenarios/treemenu.json` (`treemenu.result.json`)

No error. Beyond the above: the menu closes on a `blur` event of the window (sent by the script), when a shortcut moves the focus to another tab of the side panel, when a `tree-updated` no longer lists its entry (focus on the tree) and when the vault is closed; near the bottom edge it is moved inside the window (pointer at y 844 of 900, menu from 805 to 896 for the three items of a file); a refused `exists` (injected) keeps the dialog open; `index_not_ready` gives its toast; English labels and reasons.

The existing scenarios `treefilter`, `shell` and `scale` were replayed on the same build: no error reported by the driver (their saved values were not compared with an earlier run).

## Not run

- A successful copy of a path or "show in file explorer": owner checks.
- Google Drive, a physical mouse or keyboard, a real loss of focus of the window, the menu key, input method composition, a screen reader.
- Closing the window with the dialog open or while a creation runs.
