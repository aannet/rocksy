# Handoff — acceptance feedback on 0.2.1: impact evaluation and plan

Status: living
Last verified at: release 0.2.1 (evaluation by code and doc reading, no test run)

Written on 2026-11-25. Scope: the changes requested after acceptance testing of Rocksy 0.2.1. It carries over the plan approved by the owner (kept outside the repository) and adds findings read in the code. Nothing requested here is implemented. Line numbers are those of 2026-11-25 and will drift. "Core tests", the real-app scenarios and the builds were not run for this evaluation.

## 1. Requested changes

The request has no item 3.

| Item | Request |
|---|---|
| 1 | Editable note title (renames the file) |
| 2 | Right panel: links, and a heading outline (H1 to H6) |
| 4 | Interface in French and English |
| 5.1 | Context menu in the file tree (file operations) |
| 5.2 | Filter of the file tree |

Main finding: items 1 and 5.1 change the nature of the product. Today the only write the app makes in a vault is `save_file` on a Markdown file. Items 2, 4 and 5.2 are interface work with no new write.

## 2. Owner decisions

- Links are rewritten from the first version of rename.
- Deletion goes to the system recycle bin (Windows first, portable later).
- File operations apply to every visible item; `.obsidian/` stays untouchable.
- The Links tab moves to the right panel.
- A language change applies at the next start.
- The live HTML progress report lives in `out/suivi/`, untracked; the archived one stays intact.

Decided on 2026-11-25. These close the matching open questions of the interface specs:

- The right panel stacks its sections and is closed by default.
- In 0.3.0 the right panel also shows the properties, tags and file information of the note.
- The language selector is in the command palette only.
- Shortcuts: `Ctrl+Shift+H` for the tree filter, `Ctrl+Shift+B` for the right panel.
- The list of keyboard shortcuts is accessible from the command palette (new request, `docs/specs/keyboard-shortcuts.md`, lot K).

Still pending with the owner:

- Authorisation to use a throwaway Google Drive folder for spike 0.
- Commits and worktrees, needed before W1 (section 8).

Proposal for the title (item 1): a field above the frontmatter that scrolls with the note (fallback: a fixed header). It holds the file name without extension. Validation while typing; rename on Enter or when the field loses focus; Escape cancels. Rejected: `< > : " / \ | ? *`, control characters, a leading dot, a trailing dot or space, Windows reserved names, `# ^ [ ]`, a name already taken. Disabled for read-only documents and for files outside a vault.

## 3. Why spec first

Writing code first and documenting afterwards is ruled out:

- `AGENTS.md` requires a spec change before a behaviour change.
- The vault holds the owner's real data.
- Items 1 and 5.1 contradict normative rules and `docs/decisions/0003-vault-read-only-own-registry.md`.
- Documentation written afterwards would freeze bugs as expected behaviour.

The effort is proportionate to the risk:

| Kind of change | Before the code |
|---|---|
| Vault writes | Full spec: contract, invariants, ADR, tests, then code |
| Interface only | One-page spec |
| Technical unknowns | Throwaway spike, then spec |

A spec written before its code is marked "not implemented", and its invariants "not covered by a test".

## 4. Impacts

| Change | Code | Documents and rules | Risk |
|---|---|---|---|
| 4, i18n | About 180 to 220 strings (estimate, not counted), mostly in `app/ui/src/app.ts`; the `fr-FR` locale is hard-coded; French assertions in tests and scenarios; errors translated by `code` | i18n spec; ADR 0026 amending `docs/decisions/0023-english-knowledge-base.md` on the interface language only; `AGENTS.md` and `CLAUDE.md` when lot A is merged | Low, spread out |
| 5.2, tree filter | `app/ui/src/sidebar.ts` (`flatten`), `foldText` in `app/ui/src/excerpt.ts` (substring match, `app/ui/src/fuzzy.ts` is not used); expanded folders must be preserved | Short spec, READMEs | Low |
| 2, right panel | Fourth CSS column; `app/ui/src/linkspanel.ts` reused; pure outline extractor; debounce | Spec, READMEs, `docs/impacts.md`, scenarios that click `#rb-links` | Low to medium |
| 5.1, context menu | No mutation command and no context menu exist today; a plain rename replaces the destination; guards for `.obsidian/`, the vault root and junctions; tree, index and tabs to update; recycle bin | `app/CONTRACT.md`, rule 2 of `AGENTS.md`, ADR 0027, `docs/specs/file-access.md`, `docs/specs/saving.md`, `docs/specs/external-changes.md`, `app/crates/rocksy-core/tests/no_unwanted_writes.rs`, `docs/status.md`, `release/README.md` | High |
| 1, title and link update | Link positions are incomplete (see section 5); frontmatter and `.markdown` files not indexed; nested links missed; Rust and UI resolvers differ; a persisted format change forces a full reindex | ADR 0028 amending `docs/decisions/0009-link-resolution-obsidian-style.md`; "link update" spec | Very high |

Every new IPC command touches the places listed in `docs/impacts.md`. Clipboard access and "show in the file explorer" go through commands of the app (invariant FA-14 of `docs/specs/file-access.md`).

## 5. Findings checked in the code

All read in the source on 2026-11-25. None was reproduced by running the app or a test.

### 5.1 Link index and resolution (lot D, then G)

1. **The index covers `.md` only, not `.markdown`.** `has_md_extension` accepts `.md` alone (`app/crates/rocksy-core/src/tags/store.rs:153-156`, used at `store.rs:361-364` and `app/crates/rocksy-core/src/tags/index.rs:204`). A `.markdown` file goes to the "other files" list: its tags and links are never read, although it can be saved (`app/crates/rocksy-core/src/files.rs:102`) and the UI treats it as Markdown (`app/ui/src/paths.ts:105`). It can still be a link target, by its full name.
2. **Frontmatter links are not indexed.** The block pass starts after the closing line of the frontmatter, from which only tags are taken (`app/crates/rocksy-core/src/tags/parse.rs:56`, `parse.rs:862-865`, `parse.rs:898`). A rename would leave such links stale.
3. **A link nested in an outer link is not scanned.** After an outer `[text](dest)` the scanner jumps to its end (`app/crates/rocksy-core/src/tags/parse.rs:355-366`, `parse.rs:293-308`), including when the outer destination is a URL and yields no hit. An image inside a link is such a case. The unit test at `parse.rs:1176` expects only the outer link.
4. **Positions are partial.** Each link stores its line and the UTF-16 column of its first character (`app/crates/rocksy-core/src/tags/parse.rs:44-46`, persisted by `app/crates/rocksy-core/src/tags/persist.rs`). It stores no end offset and no span of the target in the source line; `range` refers to the excerpt. A rewrite needs more than this, or must rescan the file.
5. **The Rust and UI resolvers differ.** Rust: `app/crates/rocksy-core/src/tags/graph.rs:91-176`. UI: `app/ui/src/resolve.ts:64-111`.

| Point | Rust (backlinks) | UI (navigation) |
|---|---|---|
| Wikilink, relative to the note's folder | Not tried | Tried after the exact path from the root |
| Several files with the same name | Shortest path in bytes, then alphabetical | Same folder first, then fewest segments, then locale order |
| `.md` completion | Always tries the name with `.md`, then as written | Only as written when the name looks like it has an extension (`resolve.ts:87`), which includes names such as a version number with a dot |
| Folder part that matches nothing (wikilink) | Falls back to the file name alone | Unresolved |
| Percent escapes in a wikilink | Kept as written | Decoded |
| Markdown link | Relative to the note, then from the root, exact paths only | Same function as wikilinks: root first, then relative, then by name |

A rewrite based on the Rust graph could therefore miss, or change, a link that navigation follows elsewhere.

### 5.2 Writes and open documents (lots E to J)

6. **`rename_with_retry` replaces an existing destination.** It calls `std::fs::rename` (`app/crates/rocksy-core/src/atomic.rs:104-128`, `atomic.rs:144`; the module comment at `atomic.rs:4-7` states the replacement). It is private and meant for atomic saves. File moves need a no-replace primitive. The behaviour on Windows, on directories and on the Drive volume is not verified.
7. **`save_file` without `expectedMtimeMs` overwrites.** Without it there is no conflict check, and a missing file is created (`app/crates/rocksy-core/src/files.rs:274-276`, `files.rs:316-332`; shell command at `app/src-tauri/src/main.rs:367`). "New file" must not rely on it without an exclusive-create guard.
8. **A pending forced autosave retry must be cancelled before any file operation.** After an `io` failure, the retry keeps the `force` flag (`app/ui/src/docsync.ts:182-186`). A forced save skips the dirty and conflict checks (`docsync.ts:138`) and sends no mtime (`docsync.ts:153`). By code reading, such a retry firing after a rename or a deletion would recreate the file at the old path, if the folder still exists. The operation must wait for the save in flight (`settle`, `docsync.ts:125-127`) and then cancel the timer (`cancelTimer`, `docsync.ts:113-116`), in that order because a finishing save can schedule a new retry. The watcher's deletion notice also cancels it (`docsync.ts:248-253`), but arrives too late to be relied on.
9. **The note path facet of the editor is not in a compartment.** `lpConfig.of({ host, path })` is set once when the state is created (`app/ui/src/editor/editor.ts:170-175`); the compartments are only preview, extras and lock (`editor.ts:104-106`). Renaming an open note needs a new compartment, or a new editor state, which would lose the undo history unless handled.

### 5.3 Not verified

- Whether a Recycle Bin exists on the Google Drive volume, and what a deletion there does. Spike 0 must answer before lot J.
- Rename without replacement, case-only rename and junction behaviour on NTFS and on a Drive folder (spike 0).
- The string count of item 4.

## 6. Lots and dependencies

| Lot | Content | Depends on |
|---|---|---|
| 0 | Spike: recycle bin, rename without replacement, case-only rename, junctions (NTFS and a throwaway Drive folder) | Owner authorisation for Drive |
| A | i18n and language selector | none |
| B | Tree filter | A |
| C | Right panel (C1 outline extractor, C2 integration) | C2 after B |
| D | Link fidelity (no new write) | none |
| E | New file, new folder, reveal, copy path | contract change (ADR 0027 spec, after G1; junction guards from spike 0) |
| F | Move engine: plan, journal, recovery | D, spike 0 (no-replace and case-only rename), primitives of E merged, G2 |
| G | Rename, cut and paste with link update | D, E, F |
| H | Editable title | G |
| I | Copy and paste, duplicate | E |
| J | Delete to the recycle bin | 0, E |
| K | Keyboard shortcuts list in the palette | A |

Suggested versions: 0.3.0 = lots A to C and K; 0.4.0 = D to H; 0.5.0 = I and J.

## 7. Waves, models and Opus gates

| Wave | In parallel (model) | Opus gate (advisor) |
|---|---|---|
| W0, documents | This evaluation and four interface specs (Sonnet); HTML report (main session) | G0: review of the specs and of ADR 0026, then the owner's |
| W1 | A (Sonnet), D (Opus), spike 0 (Sonnet), specs and ADRs 0027 and 0028 (Opus). A and D both touch `app/ui/src/mock/` (serial zone: the first one done merges, the other rebases) | G1: spike result, go or no-go on J, choice of the no-replace primitive. Then G2: invariants |
| W2 | B (Sonnet, owns `app/ui/src/sidebar.ts`), C1 (Sonnet, new files only), K (Sonnet), core of E in two steps (Sonnet): E1, core primitives without IPC (exclusive create, no-replace rename, case-only rename, guards), merged first; then E2, IPC commands (owns the contract zone). F (Opus) starts once E1 is merged. K touches `app/ui/src/app.ts`: one owner at a time there | G3: before merging E2 (first write path) |
| W3 | C2, then the interface of E, one after the other on `app/ui/src/sidebar.ts` (Sonnet); F continues | G5: 0.3.0 can be cut after C2 merges |
| W4 | G (Opus) with the core of I in parallel, then H (Sonnet) | G4: fault injection tests |
| W5 | Interfaces of I and J (Sonnet, contract and `app/ui/src/sidebar.ts` one after the other) | G5: before each version |

ADR numbers 0026, 0027 and 0028 are reserved for this work.

## 8. Parallelisation rules

- One owner per shared zone (`docs/impacts.md`). Edited one at a time: `app/CONTRACT.md`, `app/src-tauri/src/main.rs`, `app/src-tauri/build.rs`, the capabilities file, `app/ui/src/backend.ts`, `app/ui/src/types.ts`, the mock. One agent at a time on `app/ui/src/sidebar.ts`.
- Also one at a time: the i18n index (lot A only), `app/ui/tools/drive.py`, and any scenario JSON file touched by two lots.
- One i18n catalogue file per feature; one CSS section per lot.
- Code: one worktree and one branch per lot, from a dedicated base branch. Distinct `CARGO_TARGET_DIR`, `ROCKSY_DATA_DIR`, CDP port, `--dest` folder and run name for each.
- Copy `.private-terms` into every worktree. Without it the privacy check is skipped: the script prints a "skipped" line and can still exit 0.
- Worktrees and merges need commits: ask the owner before W1.

## 9. Default assumptions (to be corrected by the owner if wrong)

- "Paste" is added to the context menu.
- The clipboard is internal to the app.
- Single selection, no drag and drop.
- A preview of link changes appears only when there are warnings.
- Rename is blocked while the index is not ready.
- `.canvas` files are never rewritten (a warning is shown).
- If the recycle bin is unavailable, deletion is refused.
- The first launch uses the system language.

## 10. Verification

| When | Checks |
|---|---|
| W0 | `python3 tools/check-consistency.py` exits 0; `git status` shows only documents and `.gitignore` (a change to `docs/status.md` predates this work and stays as it is); the HTML report opens in a browser |
| Every code lot | Core tests and clippy with no warning; `npm run build` and `npx vitest run`; the consistency check; a real run as an isolated instance on a synthetic vault, with a note under `runs/` |
| Lots E to J | Fingerprint of the vault before and after; the `a5-integrity` and `a5-security` scenarios extended |
