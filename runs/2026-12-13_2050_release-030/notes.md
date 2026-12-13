# Release 0.3.0 (pre-release): build and real-app run

Date: 2026-12-13, about 20:40 to 21:30. Sources: branch `feat/0.3-base`, the working tree committed together with this note (`be6f09a` plus the version bump to 0.3.0, `release/README.md`, the logo files and the knowledge-base updates). The exe was built from that working tree before the commit: same `app/` content as the commit.

## Conditions

- Base gate on these sources: core tests 453 passed, clippy without warnings, UI build, 635 vitest tests passed, `tools/check-consistency.py` exit 0.
- Exe cross-compiled from WSL with `tools/build-win.sh` (UI built by the script) into a work folder of the Windows test area (not `bin`, not a night or release folder). 14,767,616 bytes, sha256 `2395e0678e0d3d7cbb0262c99e36a476ad1b42e4ea8db25a884beff26ecc0fc4`. Version 0.3.0 in the manifests. This exe is the one packaged.
- Isolated instances (`ROCKSY_DATA_DIR` under the work folder), driven over CDP by `app/ui/tools/run-app.sh` under the real-app lock, one scenario at a time. Clicks and keys are CDP events or calls from the page, no physical mouse or keyboard.
- Vaults: the synthetic copies made for the night 0.5 run (`vault-src`: scale 1 plus `Self.md`, also used as `x1`), copied again by each scenario, and the files `sv-fixes` writes itself. Local disk (`C:`), warm cache. No Google Drive, nothing on `G:`, reference vaults not used.
- Other work may have run on the machine: no duration here is a measurement.

## Results

"No error" means that no step of the scenario failed and that the driver recorded no page error. The saved values were not compared with those of earlier runs, except where stated.

| Scenario | Result |
|---|---|
| `smoke` | no error; no CSP violation |
| `sv-fixes` | no error; no CSP violation (dot entries refused and read-only, undo paths, case-only renames, rename onto a stale tab refused; same scenario as `runs/2026-12-13_1630_fixes/notes.md`) |
| `fix-activetab` | no error |
| `g-rename`, `g-treemenu`, `i-copy`, `h-title`, `e-treemenu`, `e2-files`, `right-panel` | no error |
| `i18n-fr`, `i18n-en`, `k-shortcuts` | no error; no CSP violation |
| `a5-integrity` | one console message, "Viewport failed to stabilize" (listed in `docs/status.md`); no step failed |
| `fix-activetab-2` | not played: the vault used has no `Long.md`, which the scenario needs (seven steps failed on the missing file and on what depends on it). A fault of the test data, not a result about the product |

No process of the driver left running.

## Package

`rocksy-0.3.0-windows-x64.zip`: `rocksy.exe` (the exe above), `WebView2Loader.dll`, `install.ps1` and `README.md` from `release/`. Its hash is given with the GitHub release.

## Not covered

An upgrade from a 0.2.2 or 0.2.1 data folder with this exe (the night 0.4 run upgraded from a night 0.3 folder only). The scenarios not listed above (`a5-csp`, `a5-security`, `a5-links`, `tf-x20`, `d-lotd-*`, `h-latency`, `h-scroll`, `it-*`, `is-*` and the others). Google Drive, the real vault, a cold start, a physical keyboard or mouse, native dialogs, a real second launch or file drop. `release/install.ps1`, never run. The trash code of lot J: no command calls it. A dependency audit (SEC-17).
