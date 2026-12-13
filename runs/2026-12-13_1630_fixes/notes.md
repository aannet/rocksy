# Four fixes after the bug hunt: dot entries, undo paths, case-only rename, stale tab at a destination

Date: 2026-12-13, about 15:10 to 16:40. Sources: the working tree on top of `b15d779` (`feat/0.3-base`), not committed. What changed: `docs/specs/saving.md` (SV-2), `docs/specs/link-update.md` (MV-18, MV-19, RN-20), `app/CONTRACT.md`, and the code and tests they name.

## What was fixed

1. `save_file` wrote into dot entries of a vault other than `.obsidian` (`.trash/x.md`, `.hidden.md`). Now refused with `read_only`, also through a link; the document opens read-only (SV-2).
2. An undo reported the restored notes of the moved item at the destination they had left: phantom index entry, open note not reloaded (MV-18).
3. After a case-only rename the index kept the old spelling, and every later plan answered `index_not_ready` until a note was added (MV-19). Windows only.
4. A rename onto the path of a tab left for a deleted note gave two tabs with one path; "Recreate" on the stale one would overwrite the moved note. The rename is now refused (RN-20).

## Conditions

- Linux (WSL): core tests 453 passed, clippy without warnings, UI build, 635 vitest tests passed, `tools/check-consistency.py` exit 0.
- Windows, local NTFS (`C:`, the temporary folder of the user): the test executables `move_commands`, `moves` and `access_policy` cross-compiled (`x86_64-pc-windows-gnullvm`, debug) and run from a work folder of the Windows test area.
- Real app: exe cross-compiled with `tools/build-win.sh --skip-ui` into a work folder of the Windows test area (not `bin`, not a release or night folder), 14,767,616 bytes, sha256 `38609011d74fb7a7952da0bf1b45e911129c41879479abe9900f96b3b328b246`. Isolated instance (`ROCKSY_DATA_DIR` under the work folder), driven over CDP by `app/ui/tools/run-app.sh` under the real-app lock; scenario `app/ui/tools/app/sv-fixes.json`. Vault: nine small files written by the scenario in the work folder, local disk, with a junction `bin` to `.trash`. No Google Drive, nothing on `G:`, reference vaults not used. Clicks and keys: none, the scenario calls the interface's own file operations and the backend commands from the page.

## Results

| Check | Result |
|---|---|
| Windows test executables | `move_commands` 11 passed, `moves` 46 passed, `access_policy` 4 passed, no failure |
| Fix 3 without its line (the adoption of the listing's spelling at a reconciliation removed, same test executable rebuilt) | `a_case_only_rename_leaves_the_index_in_step_with_the_tree` fails with `index_not_ready`: the defect is reproduced on NTFS; with the line it passes |
| `sv-fixes`, saves | `.trash/old.md`, `.hidden.md`, `sub/.cache/x.md`, a new `.trash/new.md`, and `bin/old.md` and `bin/other.md` through the junction: all `invalid` / `read_only`; the four existing files unchanged on disk, nothing created in `.trash`; `read_file` gives `readOnly` true for the two dot files tried, false for a plain note, whose save succeeds |
| `sv-fixes`, undo | Folder `a` moved to `b` with `a/Note.md` open and its link rewritten; undo answers `edited: ["a/Note.md"]`; the open note is at `a/Note.md` with its text restored, not modified, no conflict, also 7.5 s later (no "reloaded" toast seen at that moment); `outgoing_links` gives `a/Other` for `a/Note.md` and nothing for `b/Note.md` |
| `sv-fixes`, case-only | `cased.md` to `Cased.md`, then another rename succeeds; folder `a` to `A`, then another rename succeeds; the names on disk have the new case; the open note follows to `A/Note.md` |
| `sv-fixes`, stale tab | Note deleted from outside while open (conflict `deleted`), then a rename of another note onto its path: refused with the new message, both tabs keep their paths, the file is not recreated, the other note is unchanged |

No error and no CSP violation recorded by the scenario; no process of the driver left running. Raw output stayed in the work folder, not copied here.

## Not covered

Google Drive, the real vault, a cold start. A physical keyboard or mouse: the banner button "Recreate" was not clicked, and the read-only state of a dot-entry note was read from `read_file`, not from the editor. A symbolic link (only a junction was tried on Windows; the Linux test uses symbolic links). A Windows short name leading into a dot entry. The undo of an interrupted operation in the real app (covered by the core tests only). The other eight findings of the bug hunt, which are not fixed.
