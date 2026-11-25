# Night build 0.4: full smoke run of the real app on 88e287f

Date: 2026-11-25, about 12:55 to 13:30. Sources: `88e287f` (`feat/0.3-base`: lots H and I merged, SV-18 fix). It replaces the earlier night build of `0245615`, whose runs are not counted (obsolete sources, interrupted by a reboot of the machine).

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh` (UI built by the script) into `night\0.4` of the Windows test area. 14,781,440 bytes, sha256 `a1368fca29651ddc8846e95f904f5264c4a6ba8a8db3f05189a20576380ae060`. Version 0.2.1 in the manifests.
- Comparison exe for the upgrade path: the night 0.3 build (sources `08e4ab0`, sha256 starts `da606da4`), run in place and not modified.
- Isolated instances (`ROCKSY_DATA_DIR` under the test folder), driven over CDP by a copy of `app/ui/tools/drive.py` (changed in the copy only: base folder, and a `tagsversion` step that reads the header of the tags files), each scenario under the real-app lock. Clicks and keys are CDP events, no physical mouse or keyboard.
- Vaults: synthetic, generated for this run with `tools/gen-vault.py` (scale 1 and 20; not the reference vaults) or written by the scenarios, on the local disk (`C:`), warm cache. `vault-src` is the scale 1 vault plus `Self.md`; `ZZ_LOTD/` (four lot D files, rewritten from the lot D run note) was added to the x20 vault after `tf-x20`. No Google Drive, nothing on `G:`.
- Other work may have run on the machine: no duration here is a measurement.

## Results

Raw output in `results/` (test area path replaced by `<test-area>`). "Same as" means that the saved values equal those of the named earlier run once paths, identifiers and numbers are masked.

| Scenario | Errors | Observed |
|---|---|---|
| `g-rename` | none | Same as the lot H run, except that the kill of R7 left no atomic-write temporary file this time. Undo identical to the start |
| `g-treemenu` | none | Same as the lot G review run, except the menus, which now list Copier and Dupliquer |
| `i-copy` | none | Same as the lot I run: 21 entries added, refusals and outside folder unchanged |
| `h-title` | none | Same as the lot H run |
| `h-review` (new) | none | See below |
| `h-latency` | none | 145 keys per series, editor update median / p95 in ms: 240,000 characters 1.4 / 1.9 and 1.5 / 1.9; 310,000 characters 2.2 / 2.8 and 2.2 / 2.9. No build without the title was run |
| `h-scroll` | none | Scroll restore: same positions as the lot H run with the title (the drift at 4,000 and 20,000 px is still there). Jump to a line: the eight calls left the line 80 px from the top; the lot H run had other offsets. Cause of the change not established |
| `fix-activetab` | none | Same behaviour as the "fix" run: the four ways of showing the active note keep the typed text, undo works. The note `Self.md` differs in one sentence |
| `e-treemenu` | none | Same as the lot G replay, except the menu entries |
| `e2-files` | none | Same as the lot E2 run |
| `right-panel` | none | Same as the night 0.3 run (timings aside); only the typed note changed |
| `tf-x20` | none | Same 61 keystroke samples and row counts as the lot B run; the `fresh` flag differs on 8 samples; x20 vault identical before and after |
| `i18n-fr`, `i18n-en`, `k-shortcuts` | none | Same as the night 0.3 run, plus the new command "rename the active note" and the shortcut groups of the tree menu and the note title |
| `a5-csp` | none | No CSP violation. One saved value (rows drawn in the tree right after opening) was 11 here and 0 in two reruns, on 0.3 and 0.4 alike; cause not established |
| `a5-links`, `a5-security` | none | Same as the night 0.3 run |
| `a5-integrity` | one console message, "Viewport failed to stabilize" (listed in `docs/status.md`) | Read-only session changes nothing, one save changes one note |
| `d-lotd-1-first`, `-2-bump`, `-3-warm` | none | 9,763 notes, 19,266 links, 400 unresolved, as in the lot D run; the same link resolutions (positions in `Source D.md` differ because the fixture was rewritten). All notes reread after the version field was overwritten, none on the warm reopen. `d-lotd-0-base` (0.2.1 base exe) not played |
| `upg-1` to `upg-3` (new) | `upg-2`, and a first pass of `upg-3`: one step failed, a scenario fault (`file_op_journal` called without its argument); `upg-3` replayed without error | See below |

No CSP violation recorded by the page in any scenario that saves it, and no process of the driver left running.

## Review fixes of lot H (`h-review`)

How it was played: an isolated instance has no single-instance plugin and a file drop cannot be sent over CDP, so the outside open was simulated by calling `App.openFiles` (the handler of the `open-files` event and of drops) from the page. The slow rename was made by delaying `applyPlan` in the page by 4 s.

- Title being edited, then `openFiles` with an open note, a note not yet open, the edited note itself, and two notes: each time the edit was abandoned with its toast, no `plan_move` or `apply_plan` was sent, the field showed the file name again; the vault, modification times included, was identical afterwards.
- Control: the same edit followed by `openPath` (not the outside path) did rename, so the check can tell the two apart. Undone.
- Slow rename after Enter, keyboard left alone: it went back to the editor with the previous selection.
- Slow rename, keyboard moved to the vault search or to the tree filter: it stayed there, and further typing went into the field, not into the note.
- Slow rename, click in the note text: the selection stayed where clicked. The keys typed during the operation did not reach the note (editors locked, RN-5); keys typed afterwards did.

A first pass was discarded: the page may not emit `open-files` (refused by the ACL), so the pending titles were committed by the scenario's own `openPath` calls.

## Upgrade from the night 0.3 data directory

`upg-1` (0.3 exe): vault added, two tabs, folders expanded, right panel open, autosave off, language choice `en` stored. `upg-2` and `upg-3` (0.4 exe, same data directory):

- Tags file: header `RKTAGIDX` version 3 before and after; index loaded from the cache, 0 notes reread; same counts (488 notes, 1,410 links, 27 unresolved), same backlinks, tags and search hits.
- Session and settings: same vault, tabs, active note, `localStorage` entries and `session.json`; the interface came up in English; autosave still off; right panel open.
- Vault identical (bytes and modification times). No file operation journal.

Not checked: a split pane (the scenario asks for one, nothing shows it was kept or restored), several vaults, going back from 0.4 to 0.3.

## Vault fingerprints

Names, sizes by content (SHA-1), files and folders. `fp-vaults-before.txt`, `-mid` (after the x1 scenarios and `tf-x20`) and `-after`: the three source vaults never changed, apart from the deliberate addition of `ZZ_LOTD/` to x20 (`fp-x20-lotd-before.txt` equals the final value). Working copies compared with their sources (`fp-copies.txt`): unchanged for the lot D, upgrade and scroll copies; the two typed notes changed in the latency copy; `Self.md` changed in the active-tab copy. Other scenarios take their own fingerprints (see their results).

## Not covered

A real second launch or file drop; a real loss of window focus; a physical mouse or keyboard; input methods; a successful "show in explorer" or path copy; native dialogs; the Recycle Bin (lot J not merged); an incomplete copy; closing during an operation; Google Drive, cold start, the real vault; the `it-*`, `is-*`, `a5-first`, `a5-loss`, `a5-order`, `a5-perf`, `a5-robust` and `smoke` scenarios; core tests, clippy and vitest (not rerun here).
