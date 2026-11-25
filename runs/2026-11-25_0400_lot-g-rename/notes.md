# Lot G (part 1): rename and move with link rewrite in the real app

Date: 2026-11-25, about 03:55 to 04:12. Branch `feat/lot-g` (on top of b26797e), the code committed with this note.

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` into the lot's own folder of the Windows test area (UI built just before).
- Isolated instance (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by `app/ui/tools/drive.py` (copied to the lot's folder), scenario `app/ui/tools/app/g-rename.json`, under the real-app lock.
- Vault: a fresh copy of the synthetic x1 vault on the local disk (`C:`), warm cache. No Google Drive, nothing on `G:`.
- The fingerprint (`py hash`) covers every file (size, SHA-1, and the modification time when stated) and every folder of the vault copy.
- Other agents were working on the same machine: durations are observations, not measurements.
- Two passes. The first one (03:55) stopped on the preview dialog of R3, which the scenario did not expect (the folder is referenced by a canvas); it was confirmed by hand over CDP after more than 120 s, so the plan had expired and the apply answered `plan_stale`, as specified; the same happened in R5. That pass gave `g-r3-preview.png`; its R1, R2, R4, R6 and R7 agree with the second pass. The scenario now confirms the previews itself (R3 and R4 by clicking the dialog's button, later ones through the host). The figures below are from the second pass (`g-rename.result.json`, absolute paths replaced by `<vault>` and `<test-area>`).

## Results

| Step | What was done | Observed |
|---|---|---|
| R1 | Rename `LLM/Modèle hypothèse 00026.md` (10 links from 6 notes) through the palette command "Renommer la note active" and the name dialog, typed with the keyboard | applied without preview (no warning) about 125 ms after Enter; tab and status bar show the new name; toast "Fait : 10 liens mis à jour."; the 6 notes hold 10 links to the new name and none to the old one. Fingerprint against the start: 1 file removed (the old name), 1 added (the new name), 6 changed: exactly the plan's moved file and edited notes. Captures `g-r1-dialog.png`, `g-r1-after.png` |
| R2 | Undo through the palette command | the tab follows back to the old name; fingerprint without modification times identical to the start (byte for byte, every file and folder) |
| R3 | Rename the folder `MEETINGS` (73 files) to `Réunions`, with a note inside it open | preview shown (a canvas references a moved file; `g-r3-preview.png`, Annuler focused by default), confirmed; 0 note rewritten (bare-name links keep resolving); the open note follows to `Réunions/…`, no "deleted" banner. Fingerprint: the 73 files and their folders moved, nothing else changed. Undo: byte for byte identical to the start |
| R4 | Move the folder `01_WORK/roadmap 000-01` (156 files) to the vault root | preview (two canvases), confirmed; 20 notes inside the folder rewritten, 20 links: a relative image link `../../_ASSETS/…` became `../_ASSETS/…`. Fingerprint: the 156 files moved, no file outside the folder changed. Undo: byte for byte identical to the start |
| R5 | A note linking to `Revue architecture 00005` open and modified (not saved), then rename of the target | the open note was saved first (flush), then rewritten and reloaded: no dirty state, no conflict, the typed line kept, the link rewritten, the disk text equal to the editor text. Undo restored the old link and kept the typed line |
| R6 | A touched note open, modified, then changed on disk by another program (conflict), then rename of its link target | refused before any change: toast "« Outil risque 00405 » n'est pas enregistré ou est en conflit : rien n'a été modifié."; fingerprint before and after identical |
| R7 | 400 notes created with 2 links each to `Cible kill.md` (800 links), rename of the target started, the app killed (`taskkill /F`) about 0.9 s later, as soon as `file_op_journal` said the journal was interrupted, then relaunched | at the kill: the target moved, 23 of the 400 notes rewritten, one atomic-write temporary file left. At the restart the journal dialog opened once the tree was shown (`g-r7-journal.png`); "Annuler l'opération": journal `undone`; fingerprint without modification times identical to the state before the rename, except the orphaned temporary file `.Lien kill 119.md.<pid>-<n>.rocksy-tmp` (a dot file, not in the tree, removed by the cleaning at vault opening once older than one hour) |
| Whole run | | no CSP violation; the app closed normally |

## Not covered by this run

- Typing in a locked editor during an operation (the operations took 100 to 900 ms); closing the window during an operation.
- The tree menu entries (part 2, after lot E): Renommer, Couper, Coller.
- Save to a moved-away path through the real IPC (`gone`): covered by core and mock tests only.
- Google Drive, symbolic links, network shares; plan and listing times on a large vault (each plan, apply and undo lists the vault once).
