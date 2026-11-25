# Status

Status: living
Last verified at: release 0.2.1 (branch kb-restructure; contents compiled from the 0.2.1 sources listed at the end, nothing re-measured)

What was never verified, what is known to be wrong or limited, which audit findings are still open, and which measurements only the owner can take. Update this file in the same change as anything that adds to these lists.

## 1. Never verified

Conditions of every measurement so far: synthetic vaults on a local disk (`C:`), warm cache, isolated profile (`ROCKSY_DATA_DIR`), driven over CDP. Therefore not covered:

- The real vault on Google Drive, and any cold start after a Windows reboot (Drive cache cold). All performance numbers in the archive and in `runs/` are warm-cache numbers on synthetic data.
- Native dialogs (`pick_folder`, `pick_file`) and therefore adding a vault in a normal profile. The refusal of `add_vault` for a folder not picked in the dialog is covered by core tests and the mock backend only.
- Drag and drop of a file onto the window.
- Single-instance behaviour in a normal profile (a second launch opening a tab in the running window). An isolated profile is its own instance, so scenarios cannot exercise it.
- The real migration of index folders from `%APPDATA%` to `%LOCALAPPDATA%` on a real profile (the 0.2.1 release note says it was never tried on the owner's real profile).
- `release/install.ps1`: never executed on any machine. Only its syntax and its PATH handling were checked.
- Opening an external link in the system browser (the call is verified, the launch is not).
- IME (input method editors): no source records a check; treat as unverified.
- File operations for 0.3.0 and later (spike `tools/spike-fs/`, `runs/2026-11-25_0107_spike-fs/notes.md`): no-replace rename, case-only rename and junction detection were tried on local NTFS only; symbolic links, Google Drive and the whole Recycle Bin path (never executed) are unverified and are for the owner to run.
- Interface languages (0.3.0, `docs/specs/i18n.md`): what WebView2 reports in `navigator.language` compared with the Windows display language, in a launch without the pinning `--lang` argument (the scenarios always pin it; `--lang` itself is applied, `runs/2026-11-25_0120_i18n/`); a system language actually set to something else than French or English on a real machine; the cost of shipping both catalogues at startup (the main bundle grew from 437.13 kB to 466.34 kB, 144.02 to 151.40 kB gzipped, as reported by the build; no startup timing was compared); the English wording, not proofread by a native reader or by the owner; the French plural changes ("0 fichier", "1 lien"); the existing real-app scenarios, not replayed after the change.
- Right panel (0.3.0, `docs/specs/right-panel.md`, `runs/2026-11-25_0230_right-panel/`): `Ctrl+Shift+B` sent over CDP only, never typed on a physical keyboard; the resize handle was driven by synthetic mouse events in the browser bench, never dragged by hand; the absence of an editor shift at startup with the panel open, a window narrower than the panels allow, a screen reader and keyboard navigation inside the panel (rows are not focusable) were not checked; the IPC cost of `file_tags` was measured only through the unfolding of the section on one large note; timings were taken once, on one machine, warm cache, synthetic vault on the local disk; nothing on the real vault or Drive.
- File tree filter (0.3.0, `docs/specs/tree-filter.md`, `runs/2026-11-25_0135_tree-filter/`): `Ctrl+Shift+H`, Enter and Escape were sent over CDP only, never typed on a physical keyboard (a WebView2 or Windows binding of the combination would not show); keys on another layout than the driver's, input method composition and a screen reader were not tried; the 50 ms target of TF-10 was exceeded once in three real-app passes, by the first keystroke on the tree measured up to the next frame (51.5 ms; 36.5 ms in the input handler), and timings were taken on one machine with a warm cache, on a synthetic vault on the local disk, with other work running; not tried on the real vault or on Drive.
- Core primitives of the file operations (lot E1, `app/crates/rocksy-core/src/fsops/`): tested on Linux and, by a manual run of the cross-compiled tests on 2026-11-25, on local NTFS (junctions, case-insensitive collisions, case-only rename, 8.3 names, sharing violation). Unverified: everything on the Google Drive volume (including whether canonicalisation fails there, which leaves the link walk alone), symbolic links on Windows, a rename across volumes on Windows, network shares. A change made by another process between the last guard check and the disk change is not covered by the guard.
- File operation commands (lot E2: `create_note`, `create_folder`, `reveal_path`, `copy_path`): run in the real app only on a synthetic vault on local NTFS, creations through the tree menu or called over CDP (`runs/2026-11-25_0237_lot-e2-file-commands/`). Owner checks, never run: the success of `reveal_path` (file explorer, item selected, a path on the Drive volume) and of `copy_path` (system clipboard); junctions in the real app (the scenario has none; the guards were run on local NTFS junctions by the E1 core tests); everything on Google Drive (creation, case-insensitive collision, whether canonicalisation fails). Not exercised anywhere: closing the app while an operation runs, and the shell code that takes the lock (a creation is too short to be interrupted by a script; the lock itself is unit tested). An operation stuck on an unresponsive volume keeps the app from exiting until the system call returns.
- Tree context menu and name dialog (lot E, `runs/2026-11-25_0324_lot-e-tree-menu/`): the right click and the keys were sent over CDP only, never with a physical mouse or keyboard; the success of "Copy path", "Copy relative path" and "Show in file explorer" from the menu was not run (the two backend calls were replaced in the page: owner check); a real loss of focus of the window, input method composition, a screen reader, the menu key and a high display scale were not tried; the wait for the listing after a creation was timed once, on a small synthetic vault on the local disk (not on Drive, where a listing may exceed the 15 s after which a created note is opened without being revealed); closing the window while the name dialog is open was not tried.
- The watcher on Google Drive: the app relies on the focus safety net if Drive sends no notification, but notification delivery on Drive was not verified.
- Planned file operations (`docs/specs/tree-operations.md`, `docs/specs/link-update.md`, not implemented): the Windows Recycle Bin path of the spike kit was never executed, and Microsoft does not document that the shell withholds the recycle flag from an item it is going to destroy, so delete (lot J) waits for the owner's `--trash` runs on `C:` (also with its Recycle Bin disabled) and on Drive. No-replace rename, one-step case-only rename and the reparse flags of Drive files were checked on local NTFS only, never on the Drive volume. Running Obsidian on the same vault during a rename or move, and an edit made on another machine to a note the rewrite touches before Drive syncs, are not handled (one version wins; Drive keeps earlier revisions online).
- Link resolution against Obsidian itself: the single rule of `docs/specs/vault-index.md` ("Link resolution", lot D) is read from ADR 0009 and the Obsidian documentation; no vault was opened in Obsidian to compare which file each link reaches.
- The full reindex caused by the tags and links format version 3 (lot D) on the real vault: measured on synthetic vaults only (see the lot D run under `runs/`).
- The first real-vault timings with the manual timers (F8/F9), and the Obsidian baseline on a comparable scope (the old Obsidian baseline folder was an empty placeholder, now `docs/archive/obsidian-baseline-runs/`).

## 2. Known defects and limits (0.2.1)

From the "remaining defects" section of `runs/2026-11-23_2240_integration-audits/notes.md` and from `release/README.md` ("Limits"):

- `asset:` and network paths: a request to `http://asset.localhost/` followed by a network path is refused, but only after about 1.3 s (2 ms for other refusals), which indicates Tauri touches the path before testing its scope. The UI never makes this request; injected content could (the CSP allows `asset:` for images). Not fixed.
- CodeMirror logs "Viewport failed to stabilize" during tab switches chained by scripts (seen twice; also 2 of 12 runs of the browser scenario `links` on the interface-language branch, 0 of 12 on its base, cause not established). No observed effect.
- Typing at the end of a single 216,000-character line: median 76 ms. Known extreme case, out of scope of the audit batch.
- A damaged search index is announced ready for about 0.25 s before its checksum verification, then rebuilt.
- Working set doubles at startup on the x20 vault (about 60 MB to 122 MB; private memory unchanged at 39 MB) because the search index checksums are verified at each open. Accepted regression, to revisit if it weighs on Drive.
- Tag index: a note changed by another tool without a change of size or mtime is not seen before its next modification (change detection is size + mtime only).
- Index writes can be refused on freshly copied files (suspected antivirus scan, an unproven hypothesis): the app retries and shows "Index: N notes to re-read..." (see `docs/specs/vault-index.md`).
- Not implemented: graph, tag rename, link update on rename, note creation from an unresolved link, file creation/rename/deletion from the tree (0.3.0 work in progress: the creation commands exist, nothing in the interface calls them), search OR operator and stemming, mods and store, automatic import of Obsidian vaults.
- A language choice is lost if the process is killed shortly after it (`localStorage` is written to disk with a delay; seen once with a forced kill, `runs/2026-11-25_0120_i18n/`). A normal close keeps it.
- The interface language does not reach Windows dialogs, the backend error details (English) or `release/install.ps1` (French).
- After a start from a tree snapshot, the tree footer keeps "snapshot, checking…" while the vault is unchanged: the contract emits `tree-updated` only when the tree changed, so nothing tells the page that the check ended (seen for 120 s on an x20 copy, `runs/2026-11-25_0135_tree-filter/`; the code of that path was not changed by the tree filter).
- Scenario `a5-integrity` reports the console error "Viewport failed to stabilize" when the large note is scrolled to an image; the same on the base build (`runs/2026-11-25_0230_right-panel/`).
- Editor parser, found with the right panel outline (`app/ui/src/editor/mdlang.ts`, not changed by that lot): after text is inserted above a frontmatter and removed again, the incremental parse does not recognise the frontmatter any more until the note is parsed from scratch; its lines show as a setext heading (reproduced in Node, also seen in the outline of the browser bench). The properties section reads the lines itself and is not affected.
- Browser scenario `close`: 5 steps time out (steps 5, 32, 36, 38, 39) on the branch and, identically, on the sources before the right panel (commit e423f43); cause not established.
- UTF-8 only; files over 50 MiB refused. A rename is seen as a deletion and an addition.
- Going back to a 0.2.0 exe after running 0.2.1 forces a full reindex (0.2.0 looks for its indexes in `%APPDATA%`).
- Since lot D the tags and links file is at version 3: the first opening of each vault with a build that contains it rereads every note once, and going back to 0.2.x afterwards does the same.
- Link fidelity limits (lot D): navigation in `app/ui/src/app.ts` still decodes a Markdown destination with `decodeURIComponent` instead of `percentDecode` (it differs from the core only on a destination mixing valid and invalid escapes, which then stays unresolved in the interface), and `resolveImage` decodes the target of a wikilink embed although the core does not; frontmatter links are read only in quoted values without YAML escapes; the mock backend does not find nested or frontmatter links.
- Images of a note outside a vault load only from its folder or below; images of a vault on a network share are not shown.
- The exe grew from 11.6 to 14.1 MB between 0.2.0 and 0.2.1.
- Shortcut list and exact modifiers (`docs/specs/keyboard-shortcuts.md`): runs used key events injected over CDP, never a physical keyboard. Not verified: AZERTY and other layouts (`Ctrl+\` needs AltGr on a French AZERTY layout and AltGr combinations are ignored, as in 0.2.1, so it is probably unreachable there); what WebView2 itself does with the combinations no longer consumed (`Ctrl+Shift+S`, `Ctrl+Shift+O`, `Ctrl+Shift+W`, `Ctrl+Shift+E`); whether `Ctrl+Shift+P` would open a print dialog without the cancellation Rocksy applies; most listed editor keys were checked against the installed keymaps by tests, not pressed.

## 3. Open audit findings (not treated in 0.2.1)

Defined in `docs/archive/audits/` (French). Sources: the 0.2.1 session journal and report.

| Finding | Subject | Why open |
|---|---|---|
| PERF-11 | tantivy writer (3 threads, 48 MB budget) kept until close; the audit proposes freeing it after about 30 s idle | not treated |
| PERF-12 | one fewer `stat` in `read_file`; `save_file` to be measured on Drive first | not treated; gain unmeasured on Drive |
| PERF-15 | derive `file-changed` from watcher batches instead of polling open files every 2 s | not treated; the audit says to keep polling until Drive notifications are verified |
| PERF-6, second part | the audit lists (a) a form without `size`/`mtimeMs`, (b) `tree-updated` without the full tree, (c) a compact form. The contract shows `TreeEntry` is `{path, isDir}` (a) while `tree-updated` still carries the tree, so (b) and (c) are the likely open part. The journal only says "the second part": this reading is an inference | not treated |
| SEC-17 | dependency audit tool (`cargo-audit` or `cargo-deny`) to run before each release; not installed | not treated |

## 4. Measurements only the owner can take

- Manual cold-start timers on the real vault, once warm and once after a Windows restart (Drive cold): `tools/measure-coldstart.ps1` (see `docs/runbooks/measure.md`). The same on Obsidian for the baseline, which was never taken.
- The extended KPI script on the real vault: `tools/vault-kpis.ps1` (counters only; it asks for the vault path).
- Trying 0.2.1 on the real profile: index migration without reindexing, adding a vault through the dialog, drag and drop of a `.md`, second launch opening a tab, closing right after typing, saving a note whose name contains `~` followed by a digit.
- Any decision still open that needs the owner: code signing (`docs/handoffs/code-signing.md`), repository licence (none today).

## Sources

`release/README.md` ("Limits"), `runs/2026-11-23_2240_integration-audits/notes.md` (sections "Remaining defects and remarks" and "Not verified"), the "actionsAlec" list and the final report points in `docs/archive/session-2026-11-23/etat.js`.
