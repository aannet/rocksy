# Impact map

Status: normative
Last verified at: release 0.2.1 (branch kb-restructure; the command-surface row is enforced by `tools/check-consistency.py`, the other rows come from the contract, the tests and the audit analysis)

"If you touch X, also update Y and run Z." Seeded from what is known to break. Add a row when a change turns out to touch something that was not listed.

All commands run from the repository root unless noted. "Core tests" = `cd app && CARGO_TARGET_DIR=~/.cache/rocksy-target/core cargo test -p rocksy-core`; "UI tests" = `cd app/ui && npm run build && npx vitest run` (see `docs/runbooks/test.md`).

## Interface

| Change | Also update | Run |
|---|---|---|
| Add, remove or change an IPC command | 1. `app/CONTRACT.md` (commands table, types, errors) first; 2. the `#[tauri::command]` function and `generate_handler!` in `app/src-tauri/src/main.rs`; 3. `COMMANDS` in `app/src-tauri/build.rs`; 4. `app/src-tauri/capabilities/default.json` (`allow-<command>` with dashes); 5. `app/ui/src/backend.ts` (interface `Backend` and the Tauri implementation) and `app/ui/src/types.ts`; 6. the mock backend in `app/ui/src/mock/`; 7. a core type and `app/crates/rocksy-core/tests/contract.rs` if the JSON shape is new; 8. the matching spec in `docs/specs/` | `python3 tools/check-consistency.py` (command surface identical in the six places), core tests, UI tests, a real-app scenario if visible |
| Add or change an event or a payload type | `app/CONTRACT.md` (events table, types); the core type; `app/ui/src/backend.ts` and `app/ui/src/types.ts`; the mock (`app/ui/src/mock/`, which must emit it the same way); `app/crates/rocksy-core/tests/contract.rs` (JSON shapes are camelCase); events that concern a vault carry `vault` and the UI filters on it (`app/ui/src/vaultevents.ts`) | core tests, UI tests |
| Add a stable error code | `app/CONTRACT.md` (Errors table); the core; the UI recognises it by `code`, never by `message`; the mock | core tests (`error_and_payload_json_shapes`), UI tests |
| Change tag sorting or filtering (`tags_list`) | `app/testdata/tags_list_cases.json`, shared by a core test (`app/crates/rocksy-core/tests/tags_list_cases.rs`) and a UI test (`app/ui/tests/tagcases.test.ts`); the UI filters its cached list with the same rule (`app/ui/src/tagtree.ts` and the mock scanner); contract section "tags_list sorting and filtering" | core tests, UI tests |
| Add or change a user-visible string, or add a language-dependent format | The French and the English catalogue of the feature in `app/ui/src/i18n/` (and its index for a new feature); `docs/specs/i18n.md` if a rule changes; the tests and scenarios that assert the French text; the CodeMirror phrases (`app/ui/src/editor/extras.ts`) if an extension is added | UI tests (`i18n.test.ts`), the scenarios of the feature, one look in each language |
| Add or change a keyboard shortcut, a key handled by a list, field or dialog, or a CodeMirror keymap | Application: one line in `APP_SHORTCUTS` (`app/ui/src/shortcuts.ts`), never a test written in `onKey`; Rocksy editor binding: `ROCKSY_EDITOR_KEYS` (`app/ui/src/editor/editor.ts`); field keys: `FIELD_KEYS` (`app/ui/src/shortcutsview.ts`); a new or upgraded CodeMirror binding: list it in `LIBRARY_KEYS` or name it as omitted in `app/ui/tests/shortcuts.test.ts`; labels in the shortcuts catalogues; `docs/specs/keyboard-shortcuts.md`; the shortcut tables of `release/README.md` and `app/ui/README.md` | UI tests (`shortcuts.test.ts`), real-app scenario `k-shortcuts` if the handling changes |
| Change what `create_note`, `create_folder`, `reveal_path` or `copy_path` accept or refuse | `app/crates/rocksy-core/src/fsops/commands.rs`; the mock (`listed` and `create` in `app/ui/src/mock/mock.ts`); `app/testdata/file_command_cases.json`, shared by a core test and a UI test; `docs/specs/tree-operations.md` (E2) and `app/CONTRACT.md` ("File operations", Errors) | core tests (`file_commands`, `no_unwanted_writes`), UI tests (`filecommands.test.ts`), real-app scenario `e2-files` |
| Change a name rule of the file operations | `docs/specs/tree-operations.md` ("Names"); `app/testdata/name_cases.json`, shared by a core test and a UI test; `app/crates/rocksy-core/src/fsops/names.rs`; `app/ui/src/names.ts` | core tests, UI tests |
| Change search semantics or excerpts | `app/CONTRACT.md` (Search); `app/crates/rocksy-core/src/search/`; the mock search in `app/ui/src/mock/` (parity is tested in `app/ui/tests/logic.test.ts`); `app/ui/src/excerpt.ts`; `docs/specs/vault-index.md` | core tests, UI tests |
| Change heading, frontmatter or inline syntax rules in `app/ui/src/editor/mdlang.ts` | The outline extractor `app/ui/src/outline.ts` (container and mark node names), the heading check of `app/ui/src/rightpanelmodel.ts` (`mapRow`) and the properties reader `app/ui/src/noteinfo.ts` (frontmatter fences); `docs/specs/right-panel.md` | UI tests (`outline.test.ts`, `noteinfo.test.ts`) |
| Change the word count (`countText`, shared by the status bar and the right panel) or the `file_tags` results | `app/ui/src/noteinfo.ts` (`countText`, `groupTags`); the File info and Tags sections; `docs/specs/right-panel.md` | UI tests (`noteinfo.test.ts`, `rightpanel.test.ts`), scenario `right-panel` |
| Change how the active document changes (activation, focus, panes, tab or vault closing, loading, reload, save, index events) | The notification of the right panel (`App.activeChanged`, `App.panelChanged`, and `contentChanged` in `App.onUpdate`, which must stay cheap); `app/ui/src/rightpanelmodel.ts`; `docs/specs/right-panel.md` | UI tests (`rightpanel.test.ts`), scenarios `right-panel` (browser and real app) and `links` |
| Change how the tree shows names, or the folding of `foldText` | The tree filter (`app/ui/src/treefilter.ts`, `displayName` and `foldName`) matches the displayed name; `docs/specs/tree-filter.md` | UI tests (`treefilter.test.ts`), scenario `treefilter` |
| Change the file tree (rows, folder state, `Sidebar` internals) or the vault change sequence of the app | The tree filter (`docs/specs/tree-filter.md`); the scenarios that read `expanded`, `flatten`, `rows`, `treeEl` (`app/ui/tools/scenarios/scale.json`, `app/ui/tools/app/it-x20.json`) or `filterInput` (`treefilter`, `tf-x20`); `resetFilter` must stay before the first `await` of `openVault` | UI tests, scenarios `scale` and `treefilter` |
| Change link resolution | `app/CONTRACT.md` (Links); `app/crates/rocksy-core/src/tags/graph.rs` (`LinkResolver`); the UI resolver `app/ui/src/resolve.ts` (`FileIndex`, `resolveLink`, `percentDecode`: a twin implementation that must give the same answers); `app/testdata/link_resolution_cases.json`, played by `app/crates/rocksy-core/tests/link_resolution_cases.rs` and `app/ui/tests/linkcases.test.ts`; `docs/specs/vault-index.md`; the move engine (`app/crates/rocksy-core/src/moves/`) resolves with the same `LinkResolver` and its candidates follow the rule: the rewrite cases of `docs/specs/link-update.md`; a change of rule is an ADR (it amends ADR 0009 and ADR 0028) | core tests (including `app/crates/rocksy-core/tests/moves.rs`), UI tests |
| Change link extraction (what counts as a link, its target or its position) | `app/crates/rocksy-core/src/tags/parse.rs`, `links.rs`, `frontmatter.rs` (one scanner feeds the index and `link_spans`); `docs/specs/vault-index.md` ("Link extraction", VI-7, VI-21 to VI-23); bump `VERSION` in `app/crates/rocksy-core/src/tags/persist.rs` (stored links would otherwise stay stale until each note changes, see "Persisted data"); the mock link scanner in `app/ui/src/mock/index.ts` if the mock should follow; the move engine rescans notes with `link_spans` and finds frontmatter quotes with `quote_around` (`frontmatter.rs`): a link it cannot read back is left and reported, so check the rewrite cases | core tests (`link_tests`, `linear_tests`, `perf_pathological`, `moves`), UI tests |

## Safety

| Change | Also update | Run |
|---|---|---|
| Anything that writes in a vault, or a new write path | Do not add one without a spec: the allowed writes are `save_file` on `.md`/`.markdown` and the file operations of `docs/specs/tree-operations.md` and `docs/specs/link-update.md` (`docs/decisions/0027-file-operations-in-the-vault.md`). A file operation takes the `OperationLock` and goes through the access policy and `VaultGuard`. Update `app/CONTRACT.md` hard rules, `docs/specs/saving.md`, `docs/decisions/` (new ADR), `app/crates/rocksy-core/tests/no_unwanted_writes.rs`; the extension rule is `WRITABLE_EXTENSIONS` in `app/crates/rocksy-core/src/files.rs` | core tests (`no_unwanted_writes`, `files_integrity`) and the real-app integrity scenario (`a5-integrity`) |
| Change a primitive or a guard of the file operations (`app/crates/rocksy-core/src/fsops/`) or the retry loop of `app/crates/rocksy-core/src/atomic.rs` it shares | `docs/specs/tree-operations.md` (E1 section and its invariants); `app/crates/rocksy-core/tests/fsops.rs`; the system dependencies are in both `Cargo.lock` files | core tests, clippy for the host and `x86_64-pc-windows-gnullvm`, the cross-compiled `fsops` tests run on Windows (junctions, case, locks are only tested there) |
| Change the move engine (`app/crates/rocksy-core/src/moves/`: plan, apply, journal, undo) | `docs/specs/link-update.md` (F section, MV invariants, rewrite rules); `app/crates/rocksy-core/tests/moves.rs` (rewrite cases, generated vaults, fault injection at every `Step`, fingerprints) and `app/crates/rocksy-core/tests/no_unwanted_writes.rs`; a new `Step` must be added to the fault-injection loop (it counts the steps of a clean run) | core tests, clippy for the host and `x86_64-pc-windows-gnullvm`, the cross-compiled `moves` tests run on local NTFS (case-insensitive volume) |
| Change who may read or write a path (access policy, `add_vault`, `asset:` scope) | `app/crates/rocksy-core/src/access.rs`; `app/CONTRACT.md` (File access); `app/src-tauri/tauri.conf.json` (asset scope); `docs/specs/file-access.md`; the mock backend, which applies the same refusals | core tests (`access_policy`), UI tests, real-app scenario `a5-security` |
| Change the CSP or what the UI injects as HTML or inline style | `app/src-tauri/tauri.conf.json` (the `style-src` choice is explained in `docs/decisions/0011-page-access-policy-and-csp.md`); `docs/specs/ui-safety.md`; `app/CONTRACT.md` section on the content security policy | UI tests (`security.test.ts`), real-app scenarios `a5-csp` and `a5-security` (zero CSP violation expected) |
| Capability or permission change | `app/src-tauri/capabilities/default.json` and `app/src-tauri/build.rs`; `docs/specs/file-access.md` (FA-14) | `python3 tools/check-consistency.py` |
| Cargo release profile (`panic`, `lto`) | both `app/Cargo.toml` and `app/src-tauri/Cargo.toml` must stay aligned (`panic = "unwind"`, `docs/decisions/0014-panic-unwind-and-index-rebuild.md`) | core tests, a Windows build, exe size noted in the run |

## Persisted data

| Change | Also update | Run |
|---|---|---|
| Persisted formats: tags and links file (`RKTAGIDX`, `VERSION` in `app/crates/rocksy-core/src/tags/persist.rs`), tree snapshot (`app/crates/rocksy-core/src/tree.rs`), search index (`app/crates/rocksy-core/src/search/engine.rs`) | Bump the version or the manifest so an old file is ignored and rebuilt (a damaged or other-version file must be ignored, see the persistence tests); state the rebuild cost in `docs/status.md` and in the release notes (`release/README.md`); remember that reverting to an older exe forces a full reindex | core tests (`persist_tests`, `index_engine`), then a real-app run on x1 and x20 copies noting reindex time |
| Journal of the move engine (`ops/<fnv1a64 of the vault key>.jsonl` and its backup folder, `app/crates/rocksy-core/src/moves/journal.rs`) | `docs/specs/link-update.md` ("Journal": header `v`, line kinds, states); keep reading older journals or bump `v` and treat an unknown `v` as unreadable (dismiss only); `purge_vault_data` in `app/crates/rocksy-core/src/appdata.rs` deletes it | core tests (`moves`, the journal reader of `app/crates/rocksy-core/src/moves/tests.rs`) |
| Data folder layout (`vaults.json`, `session.json`, `opened.json`, `timings.jsonl`, `trees/`, `tags/`, `search/`, `ops/`) | `app/CONTRACT.md` (Application data); `app/crates/rocksy-core/src/appdata.rs`; `remove_vault` must purge any new derived folder; `docs/decisions/0010-derived-data-local-folders.md` | core tests, `vaults.rs` tests |

## Shared code zones

Where several concerns meet. From the audit analysis (`docs/archive/audits/2026-11-23_coherence.md`, part 3: finding identifiers are historical and defined there). Do not give two agents the same zone in parallel.

| Zone | Concerns |
|---|---|
| `app/src-tauri/src/main.rs`: commands `read_file`, `save_file`, `startup_info`, `set_session`, `open_vault`, `build_tags`, `search`, `open_external`, setup, handler | access checks, startup order, close handshake, refresh worker, own writes, poller, index persistence. The shell has no Linux unit tests: put new logic in the core |
| `app/crates/rocksy-core/src/tags/index.rs`, `tags/store.rs`, `search/engine.rs` | persistence, deferred commit, damaged index, cancellation, memory |
| `app/crates/rocksy-core/src/tree.rs` | snapshot, listing threads (a panic must fail the listing, never give a partial one), cancellation |
| `app/crates/rocksy-core/src/files.rs`, `atomic.rs` | save conflicts, retries, extension rule, symlinks, size limit |
| `app/crates/rocksy-core/src/watch.rs`, `own_writes.rs`, `refresh.rs` | batches, own saves, shared listing |
| `app/crates/rocksy-core/src/vaults.rs`, `session.rs`, `access.rs` | registry, purge of derived data, opened-files list |
| `app/ui/src/app.ts` | save, reload, load, close of documents and panes, tabs, vault open and close, tree updates, events; `app/ui/src/main.ts` for startup order |
| `app/ui/src/sidebar.ts` | virtual tree, tree filter, tag panel; inline `style=` attributes depend on the CSP choice |
| `app/ui/src/rightpanel.ts`, `app/ui/src/rightpanelmodel.ts`, `app/ui/src/linkspanel.ts`, `app/ui/src/rightpanelprefs.ts` | right panel: what is computed and when, escaping of file text, lazy chunk (only `rightpanelprefs.ts` is startup code), no inline `style=` |
| `app/ui/src/canvas.ts` | hostile canvas data, file references, dispose |
| `app/ui/src/editor/syntax.ts`, `app/ui/src/editor/livepreview.ts` | inline rendering limits, table and Mermaid blocks, `style` attributes |
| `app/ui/src/backend.ts`, `app/ui/src/types.ts`, `app/ui/src/mock/` | every contract change, done in one go after the contract |
| `app/src-tauri/tauri.conf.json`, `app/src-tauri/capabilities/default.json` | CSP, asset scope, permissions: change last, after the UI is final |
| `app/ui/tools/app/*.json`, `app/ui/tools/scenarios/*.json` | any visible fix needs its scenarios adapted |
| `app/CONTRACT.md` | one editor at a time |

## Release

| Change | Also update | Run |
|---|---|---|
| Version bump | the places listed in `docs/runbooks/release.md` (four manifests and `release/README.md`) | core tests, UI tests, Windows build |
| New unverified item, known defect or owner-only measurement | `docs/status.md` | `python3 tools/check-consistency.py` |
| Move or rename a document | `docs/README.md` and every backticked path in `AGENTS.md`, `docs/` and `app/CONTRACT.md` | `python3 tools/check-consistency.py` |
