# Night build 0.6: test build of be6f09a (the four fixes) and a short run

Date: 2026-12-13, about 17:10 to 17:25. Sources: `be6f09a` (`feat/0.3-base`: the night 0.5 sources plus the fixes SV-2, MV-18, MV-19 and RN-20 of `runs/2026-12-13_1630_fixes/notes.md`). The working tree also held uncommitted changes to `README.md`, `docs/README.md`, `docs/status.md` and untracked brand files; none is a source of the exe or of the UI bundle.

## Conditions

- Base gate: not rerun for this build. It passed on the same sources before the commit (`runs/2026-12-13_1630_fixes/notes.md`: core tests 453, clippy clean, 635 vitest tests, checker).
- Exe cross-compiled from WSL with `tools/build-win.sh` (UI built by the script) into `night\0.6` of the Windows test area. 14,767,616 bytes, sha256 `1e503adc605339675ed16df524ed1a8ab743ec6681fe5b9ec4f983628bc5206e`. Version 0.2.1 in the manifests. `test-isole.ps1` copied from the night 0.5 folder with the folder and source names changed.
- Isolated instances (`ROCKSY_DATA_DIR` under `night\0.6\test\it`), driven over CDP by `app/ui/tools/run-app.sh` under the real-app lock. Clicks and keys are CDP events or calls from the page, no physical mouse or keyboard.
- Vaults: the synthetic copies of the night 0.5 run for `smoke` and `fix-activetab`; the nine files written by `sv-fixes` itself. Local disk (`C:`), warm cache. No Google Drive, nothing on `G:`, reference vaults not used.

## Results

| Scenario | Errors | Observed |
|---|---|---|
| `smoke` | none | Tauri backend, the note given as argument shown in the editor |
| `fix-activetab` | none | Same saved values as the night 0.5 run, timings and process id aside |
| `sv-fixes` | none | Same saved values as the run on the work build (`runs/2026-12-13_1630_fixes/notes.md`), timings and process id aside: dot entries refused and read-only, undo paths, case-only renames followed by other renames, rename onto a stale tab refused |

Raw output is in `night\0.6\test` of the Windows test area, not copied here.

## Not covered

Every other scenario of the night 0.4 run (`runs/2026-11-25_1300_build-04/notes.md`). The limits listed in `runs/2026-12-13_1630_fixes/notes.md` (Drive, a physical keyboard or mouse, the "Recreate" button, a short name or a symbolic link on Windows). The trash code of lot J: no command calls it.
