# Lot G (part 2): rename, cut and paste from the tree menu in the real app

Date: 2026-11-25, about 04:25 to 04:35. Branch `feat/lot-g` after the merge of `feat/0.3-base` (context menu of lot E, copy core of lot I), the code committed with this note.

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` into the lot's own folder of the Windows test area (UI built just before).
- Isolated instance (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by `app/ui/tools/drive.py` (a copy in the lot's folder), under the real-app lock. Scenarios `g-treemenu` (new), `g-rename` and `e-treemenu` of `app/ui/tools/app/`.
- Vault: generated for this run with `tools/gen-vault.py --scale 1` (the reference vaults were not read), on the local disk (`C:`), copied afresh by each scenario, warm cache. No Google Drive, nothing on `G:`.
- Fingerprints (`py hash`) cover every file (size, SHA-1) and every folder of the vault copy; "identical" below is without modification times unless stated. File names are compared with their case.
- A first pass of `g-treemenu` was discarded: the vault had been extracted with the Windows `tar.exe`, which mangled the accented names. It was extracted again as UTF-8 (Python `tarfile`) before the pass reported here.
- Other agents were working on the same machine: no duration is a measurement.

## Results of `g-treemenu` (no scenario error, no CSP violation)

| Step | What was done | Observed |
|---|---|---|
| S1 | Right click on a note with 10 links from 6 notes, "Renommer", name typed in the dialog (stem selected, `.md` beside), Enter | applied without preview; tab follows; toast "Fait : 10 liens mis à jour."; fingerprint: the note renamed and exactly the 6 linking notes changed. Undo: identical to the start |
| S2 | Case-only rename of the same note from the menu | accepted by the dialog; only the name changed (no note rewritten). Undo: identical |
| S3 | Case-only rename of the expanded folder `MEETINGS` (73 files) to `Meetings`, a note of it open | preview (one canvas), applied; open note and expanded folder (memory and `localStorage`) follow. Undo: identical |
| S4 | "Couper" on a note, "Coller" on another folder | the cut row is drawn at opacity 0.5 (`g-cut-dimmed.png`); "Coller" offered only then; preview (canvas), moved, clipboard emptied. Undo: identical |
| S5 | "Couper" on the folder `01_WORK/roadmap 000-01` with expanded subfolders, "Coller" on a file of the vault root | moved to the root; 20 links rewritten in 20 notes; expanded folders re-keyed in memory and in storage (`g-folder-moved.png`). Undo: identical |
| S6 | "Coller" into the entry's own folder; then into a folder that holds the same name | own folder: no command sent, fingerprint unchanged, entry still cut. Taken name: toast "Ce nom est déjà pris dans le dossier de destination.", fingerprint with modification times unchanged, entry still cut |

## Replays on the same exe

- `g-rename` (R1 to R7 of the part 1 run note, selector of the name dialog updated for `askName`): no scenario error; undo identical to the start in R2, R3 and R4; R6 changed nothing; after the kill and the undo of R7 the only difference is the orphaned atomic-write temporary file, as in part 1.
- `e-treemenu`: no scenario error; the menus now also list Couper and Renommer (folder and file), Coller stays absent with an empty clipboard; whole-vault difference: the two notes, the folder and the file the scenario itself creates.

## Not covered by this run

- A physical mouse or keyboard; Google Drive; a large real vault.
- The interrupted-journal path started from the menu (run through `fileOps` in R7 only); typing in a locked editor during an operation; closing the window during an operation.
- The English interface of the three new entries (catalogue tests only).
