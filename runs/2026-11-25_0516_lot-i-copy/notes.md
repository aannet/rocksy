# Lot I: copy, paste and duplicate in the real app

Date: 2026-11-25. Branch feat/lot-i. Work build (sha256 starts 02e5028cd1b472a7), isolated instance (`ROCKSY_DATA_DIR` in the test folder), run alone under the real-app lock. Synthetic vault written by the scenario `app/ui/tools/app/i-copy.json` on local NTFS; Drive not involved. Menu opened by right clicks sent over CDP; no physical mouse or keyboard.

Raw output: `i-copy.json` (user folder masked). No scenario error, no CSP violation, the process closed normally.

## Copies

Through the tree menu: duplicate of a note twice ("Note 1.md", "Note 2.md"), copy of the note and paste into a folder twice ("Note.md" then "Note 1.md", clipboard kept), duplicate of a folder ("Dossier 1": 3 files, 2 folders, 2 dot entries skipped), duplicate and paste of a canvas, paste of a folder into another folder and onto the vault root ("Dossier 2"). Each copy appeared in the tree after the listing; no note was opened.

Fingerprint of the whole vault (size, SHA-1, modification time per file, folders included) before and after: 21 entries added, all of them the planned copies; none removed, none changed. The 15 file copies compared with their sources: identical bytes. No `.rocksy-tmp` file left.

## Refusals

Nothing added, removed or changed (same fingerprint, modification times included), and the folder reached by the junction unchanged.

- Menu: paste of a folder into its own subfolder (`invalid_target`), duplicate of a folder holding a junction (`protected`), duplicate of a folder holding `.obsidian` (`protected`), each with its sentence in the status bar.
- `copy_entry` called from the page: taken name (`exists`); changed extension, the same name with the extension in upper case included, reserved name, forbidden character, leading dot (`invalid_name`); vault root as source, `.obsidian` as source and as destination, destination outside the vault, source and destination through the junction, source absent from the tree (`protected`); file as destination, folder into itself (`invalid_target`).

## Core tests cross-compiled, run on local NTFS

`copy_entry` 18 passed, `move_commands` 9 passed, `no_unwanted_writes` 11 passed; library tests 229 passed and 2 failed, `contract` 5 passed and 1 failed: the three failures already listed in `docs/status.md`, in code this lot does not change.

## Not run

Incomplete copy and its dialog, a copy long enough to meet a save, a rename or a close, `busy` in the real app, Google Drive.
