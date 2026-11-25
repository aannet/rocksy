# Write review of lot G: replays after the fixes

Date: 2026-11-25, 04:51 to 04:56. Branch `feat/lot-g`, the code committed with this note (fixes of the write review: RN-18, RN-19 and the abort check on every open document, `docs/specs/link-update.md`).

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` (UI built just before by the gates) into the lot's own folder of the Windows test area; sha256 starts `e4aff513`.
- Isolated instance (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by the lot's copy of `app/ui/tools/drive.py` (identical to the repository except its base folder), under the real-app lock. Scenarios `g-rename` and `g-treemenu` of `app/ui/tools/app/`, unchanged.
- Vault: the synthetic vault the lot generated with `tools/gen-vault.py --scale 1` (not a reference vault), on the local disk (`C:`), copied afresh by each scenario, warm cache. No Google Drive, nothing on `G:`.
- Fingerprints as in `runs/2026-11-25_0435_lot-g-tree-menu/notes.md` (every file and folder, size and SHA-1, names compared with their case). Paths of the test area are replaced by `<test-area>` in the result files.
- Other agents were working on the same machine: no duration is a measurement.

## Results

- `g-rename`: no scenario error, no CSP violation, no process of ours left. R1: 10 links rewritten, journal `done`. R2, R3, R4: undo identical to the start (bytes). R5 (text typed in a touched note just before the rename): saved first, kept, link rewritten, disk equals editor. R6 (touched note in conflict): refused before any change, vault unchanged. R7 (app killed during the rewrite of 400 notes, then undo from the dialog at restart): undo identical to the start, with no leftover temporary file this time (the kill fell elsewhere than in the lot's runs).
- `g-treemenu`: no scenario error, no CSP violation. S1 to S5: each change touched only the item and the expected notes; each undo identical to the start (bytes). S6: paste into the own folder and into a taken name changed nothing.

## Not covered by this run

- The two fixed paths themselves: a note opened or typed into while an operation runs, an undo whose save of a restored note fails, a save sent during an apply. They are covered by `never replaces unsaved text when it reloads a rewritten or restored note: the document goes to the external conflict (RN-18)` (`app/ui/tests/fileops.test.ts`, mock) and `a_save_waits_for_a_running_apply_or_undo` (`app/crates/rocksy-core/tests/move_commands.rs`); the call of the save lock in the shell's `save_file` is checked by reading only.
- A physical mouse or keyboard; Google Drive; a large real vault; closing the window or switching vaults during an operation.
