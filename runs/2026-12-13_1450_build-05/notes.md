# Night build 0.5: test build of b15d779 and a short smoke run

Date: 2026-12-13, about 14:40 to 15:00. Sources: `b15d779` (`feat/0.3-base`: the night 0.4 sources plus the SV-18 and SV-19 fix for closed notes and the core part of lot J). The working tree also held uncommitted changes to `README.md`, `docs/README.md`, `docs/status.md` and untracked brand files; none is a source of the exe or of the UI bundle.

## Conditions

- Base gate rerun before the build: core tests passed (no failure), clippy without warnings, 634 vitest tests passed, `tools/check-consistency.py` exit 0.
- Exe cross-compiled from WSL with `tools/build-win.sh` (UI built by the script) into `night\0.5` of the Windows test area. 14,789,632 bytes, sha256 `859cc25a90adca46435ce0e1773f654738430466ed779f8ef024c52e6f002611`. Version 0.2.1 in the manifests. `test-isole.ps1` copied from the night 0.4 folder with the folder and source names changed.
- Isolated instances (`ROCKSY_DATA_DIR` under `night\0.5\test\it`), driven over CDP by `app/ui/tools/run-app.sh` under the real-app lock. Clicks and keys are CDP events, no physical mouse or keyboard.
- Vault: the synthetic `vault-src` of the night 0.4 run (scale 1 plus `Self.md`), copied into `night\0.5\test\vaults` as `vault-src` and as `x1`; local disk (`C:`), warm cache. No Google Drive, nothing on `G:`, reference vaults not used.
- Other work may have run on the machine: no duration here is a measurement.

## Results

| Scenario | Errors | Observed |
|---|---|---|
| `smoke` | none | Tauri backend, the note given as argument shown in the editor (309,938 characters), no CSP violation, no process left running |
| `fix-activetab` | none | The four ways of showing the active note (its tab, its tree row, the quick switcher, a link to itself) keep the typed text; autosave writes the typed text; undo works; final text on disk as expected. Only `Self.md` differs between the working copy and its source |

Raw output is in `night\0.5\test` of the Windows test area (`smoke.out`, `fix-activetab.out`), not copied here.

## Not covered

Every other scenario of the night 0.4 run (`runs/2026-11-25_1300_build-04/notes.md`), among them the tree menu, rename, copy, title, right panel, i18n, shortcuts, CSP, security and upgrade scenarios. A scenario for SV-19 (a closed note never saved again): none was played here. The trash code of lot J: no command calls it, and the Windows adapter was still never executed. A physical mouse or keyboard, native dialogs, Google Drive, cold start, the real vault.
