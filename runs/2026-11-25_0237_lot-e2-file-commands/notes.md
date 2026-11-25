# Lot E2: file operation commands in the real app

Date: 2026-11-25, about 02:30 to 02:40. Branch `feat/lot-e2` (changes on top of 18b827a, committed with this note). After the runs only the mock backend, its test and documents changed.

## Conditions

- Exe cross-compiled from WSL with `tools/build-win.sh --skip-ui` into the lot's own folder of the Windows test area (UI built just before).
- Isolated instance (`ROCKSY_DATA_DIR` under the lot's test folder), driven over CDP by `app/ui/tools/drive.py` (copied to the lot's folder), under the real-app lock.
- Vaults: fresh copies of the synthetic x1 vault on the local disk (`C:`), warm cache, plus a `.obsidian` folder, a folder outside the vault and, inside the vault, a junction to it. No Google Drive, nothing on `G:`.
- Other agents were working on the same machine: durations are observations, not measurements.

## Scenario `app/ui/tools/app/e2-files.json` (`e2-files.result.json`)

The fingerprint covers every file (size, SHA-1, modification time) and every folder of the vault and of the outside folder.

| Step | Observed |
|---|---|
| E1 refusals: 168 calls (dot folders, paths outside the vault, `..`, junction, verbatim, network and device paths, wrong case, trailing separator, dot, space, stream, short-name look-alike, bad names, taken names, parent that is a file, relative path of the root, five plugin commands) | none unexpected: 117 `protected`, 40 `invalid_name`, 3 `exists`, 3 `invalid_target`, 5 plugin commands refused by the ACL. Vault and outside folder unchanged. The junction is not in the tree |
| E2 five creations (folders and notes, accents and an emoji, a stem ending in `.md`, a name with `~2`) | each answered `{ path }` in 4 to 6 ms; in the page's tree 16 ms (first) to about 1 s later (the refresh worker lists at most once a second); five `tree-updated`; the two new notes whose path matches the query found by `search`; the same names in another case: `exists`; a new note reads as empty and writable. Fingerprint: exactly 3 files and 2 folders added |
| E3 one save in a created note | only that file changed |
| E4 20 pairs of identical `create_note` sent together | each pair: one success, one `busy`. A note asked in a folder created just before, not yet listed: `protected`; once listed: accepted |
| E6 relaunch, then `create_note` as soon as the page had a tree | accepted at the first try: the `index_not_ready` window of a start from a snapshot was not observed in the real app (core and mock tests cover the refusal) |
| Whole run (E8) | the only differences with the initial vault are the entries listed in `E8_vaultDiff_whole` (all created by the scenario, one of them then saved); no file changed or removed, no temporary file left; outside folder unchanged; no CSP violation; the app closed normally (29 to 35 ms) |

`e2-files-tree.png`: the page after the creations and the save.

## Existing scenarios on the same build

- `a5-security`, extended here with 27 calls of the four commands (`S6_fileCommandRefusals`: 24 `protected`, 1 `invalid_target`, 1 `invalid_name`, 1 `exists`, none accepted; vault and outside folder unchanged, folders and modification times included). No error reported by the driver (`a5-security.result.json`).
- `a5-integrity`, unchanged: read-only session changes nothing, one save changes one file. The driver reports one console message, "Viewport failed to stabilize", already listed in `docs/status.md` (`a5-integrity.result.json`).

## Cross-compiled core tests run by hand on the same machine (local NTFS)

`file_commands` 6 passed (shared cases included, so the case-insensitive collisions on NTFS), `no_unwanted_writes` 9, `fsops` 27, unit tests under `fsops::` 27, `contract` 5 (with `ROCKSY_CLI_EXE` pointing to the copied command-line binary; without it the one test that runs the binary fails on another machine than the build host).

## Not run

- A successful `reveal_path` or `copy_path`: the file explorer and the system clipboard are owner checks. Only their refusals were called, which stop before either.
- Closing the app while an operation runs.
- Google Drive, symbolic links on Windows, network shares, a volume without canonicalisation.
