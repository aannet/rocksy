# Spec: rename and move with link update

Status: normative
Last verified at: branch feat/lot-g, 2026-11-25: F after its write review (core tests on Linux, and the cross-compiled `moves`, `no_unwanted_writes`, `fsops` tests on local NTFS); G part 1 (commands, shell, interface state, palette commands; core and UI tests on Linux, real-app run on a synthetic vault on local NTFS, `runs/2026-11-25_0400_lot-g-rename/`). G part 2 (tree menu entries, cut row, sidebar retargeting; UI tests with the mock and a real-app run on a synthetic vault on local NTFS, `runs/2026-11-25_0435_lot-g-tree-menu/`). Write review of G (RN-18, RN-19 added; core and UI tests on Linux, replays of `g-rename` and `g-treemenu` on local NTFS, `runs/2026-11-25_0451_lot-g-write-review/`). H (editable title: UI tests with the mock, a browser scenario and real-app runs on a synthetic vault on local NTFS after the merge with lot I, `runs/2026-11-25_1215_lot-h-title/`; write review: TI-11 added and files opened from outside abandon an edit, UI tests and browser bench checks)

## Scope

Renaming and moving a file or folder of the open vault, from the tree (rename, cut and paste) and from the editable title of a note, with the rewrite of the links that point to what moved. The move engine plans the operation, keeps the plan in the backend, applies it, records it in a journal outside the vault, and can undo it. Recovery from an interrupted operation is a rollback (undo); there is no resume.

Rationale: `docs/decisions/0028-link-fidelity-and-rewrite-on-rename.md` (amends `docs/decisions/0009-link-resolution-obsidian-style.md`) and `docs/decisions/0027-file-operations-in-the-vault.md`. Shared rules (names, guards, no-clobber primitives, error codes, flush and block, retargeting, mock): `docs/specs/tree-operations.md`. Input: `docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md` (sections 5.1 and 5.2).

F (the move engine, `app/crates/rocksy-core/src/moves/`) is implemented. G is implemented (the five commands, the shell wiring, the contract, the interface state of `app/ui/src/fileops.ts`, the dialogs, the palette commands, the tree menu entries Renommer, Couper and Coller of `app/ui/src/moveactions.ts`, the cut row dimmed in the tree). H is implemented in the interface (the block widget form; no new command). The contract text of G below is in `app/CONTRACT.md`.

| Lot | Content | Depends on |
|---|---|---|
| F | Move engine in the core, no IPC: link sites, simulation, rewrite, plan, apply, journal, undo | E1, lot D |
| G | IPC and interface: `plan_move`, `apply_plan`, journal commands; rename, cut and paste in the tree; preview; journal dialog; undo command | D, E, F |
| H | Editable title above the note | G |

## Owner decisions applied

- Rename ships only with link rewrite: there is no rename or move without it.
- A preview is shown only when the plan has warnings.
- Rename and move are refused while the index is not reconciled.
- The content of a `.canvas` file is never rewritten: a canvas that references a moved file is a warning.
- Title: a field above the frontmatter that scrolls with the note; validation while typing; rename on Enter or when the field loses focus; Escape cancels.

## Prerequisites from lot D

G is not merged, and rename and move stay unavailable, until the index sees every link the rewrite must update and resolves them with one rule. Lot D (link fidelity) is expected to deliver this; whatever D leaves out, F adds in `app/crates/rocksy-core/src/tags/` before G starts:

1. Notes with the `.markdown` extension are indexed like `.md` notes (finding 1 of the handoff).
2. Links in the frontmatter are indexed, with their positions (finding 2).
3. A link nested in an outer link is found (finding 3).
4. One resolution rule, used by backlinks, by the move engine and by in-note navigation, kept identical in the core (`app/crates/rocksy-core/src/tags/graph.rs`) and the UI (`app/ui/src/resolve.ts`) by a shared case file (finding 5).
5. Link sites (below): the exact place of each link target in the note text.
6. A resolver that can run on a hypothetical file set (the files of the vault after the move) without rereading any note.

### Link sites

The index keeps, per link, its line and the UTF-16 column of its first character (`app/crates/rocksy-core/src/tags/parse.rs`), not enough for a rewrite (finding 4). F does not persist more: at plan time it rereads each note to rewrite and rescans it with `link_spans` of lot D (`docs/specs/vault-index.md`, "Core API for link rewriting"), which returns, for every link, in document order, its line and column as in the index, the byte range of the whole link and of its target as written (`target_start..target_end` below: `LinkSpan.path`), its syntax, whether it is an embed, whether a Markdown destination is written `<...>` (`angle`) and whether it is in the frontmatter. For a frontmatter link the quote of its value (`'` or `"`) is found on its line by `quote_around` (`app/crates/rocksy-core/src/tags/frontmatter.rs`), with the rule the scanner uses to find quoted values; an unquoted value holds no link.

The rescan must find exactly the links the index holds for that note (target, syntax, embed), at the same lines and columns, else the note changed since it was indexed and the plan is refused (`index_not_ready`).

## Index reconciled

Rename and move need an index that matches the disk. The shell (`app/src-tauri/src/main.rs`) keeps a "synced" mark for the current vault:

- set when a reconciliation of the current vault ends with a result (`index_reconcile`, `Ok(Some(report))`), `report.pending == 0`, against a listing (not a snapshot);
- cleared when the refresh worker starts a listing (a request it skips because the batch holds only the app's own saves, `docs/decisions/0015-own-saves-and-shared-listing.md`, does not clear it), when a reconciliation starts, and when the vault is closed or switched.

The index is reconciled when the mark is set for the current vault and no reconciliation is running (`TagIndex::is_reconciling`). Otherwise `plan_move` and `apply_plan` return `index_not_ready`. The mark is also cleared after every apply and undo (the index does not list the moved files until the next reconciliation), and after an apply that failed once its journal header was written.

Implementation (G): `MoveService` in `app/crates/rocksy-core/src/moves/service.rs` keeps the mark, the plan and a gate. A plan, an apply and an undo hold the gate for their whole run; the index worker of the shell takes it before each reconciliation, so no reconciliation starts while the vault is being changed or while a plan reads the index. A command waits at most 2 s (`GATE_WAIT`) for a running reconciliation, then answers `index_not_ready`. Each plan, apply and undo builds its `VaultGuard` from a listing made for it (`list_tree`), never from the tree the shell keeps: a file the watcher has not reported yet is seen, and F refuses an index that does not list the same files (`index_not_ready`; the shell then posts a refresh so that a later try can succeed). Cost: one listing of the vault per command, not measured on Drive. A request still queued, or a change made by another program less than the watcher window ago (up to 3 s), is not waited for: each note the plan rewrites is checked against the index (size and mtime) at plan time and against its content hash at apply time, and `apply_plan` refuses a plan when the links generation moved (`plan_stale`; `TagIndex::links_generation` moves when a note is added, dropped or its links change, and when the list of other files changes, so a file created since the plan also makes it stale), but a note not yet indexed that just gained a link to the moved file is not seen (residual risk, to state in `docs/status.md`).

## The guarantee

Let M map every moved file to its new path (one file, or every file under a moved folder). For every link L of every indexed note S (S' = M(S) after the move):

- if L resolved to a file T before the move, it resolves to M(T) after the move (T itself when T did not move);
- if L did not resolve before and resolves after the move, it is left as written and reported (`now_resolved`);
- only the bytes between `target_start` and `target_end` of a link may change, and only in these two cases:
  - T moved, or S moved, and the preferred text of L differs from what is written, ignoring case. The preferred text is the first candidate of "Rewrite rules" that resolves to M(T) from S'. So `[[a/Note]]` becomes `[[b/Note]]` when the note moves to `b/`, even if the old text would still resolve through a fallback of the resolver; `[[Note]]` stays as it is when only the folder changes; a case-only rename changes no link; a relative Markdown link inside a moved note keeps its relative form (case 13) even when its old text would still resolve by path suffix. Exception: L is left as written when its text unchanged still resolves to M(T) from S' through the same step of the resolution order as before the move (from the root, from the folder of the note, or by path suffix; a target starting with `./` or `../` is always "from the folder", one starting with `/` "from the root"): it means the same thing in the same way, so `[[sub/y]]` and `[t](sub/y.md)` between two notes of a moved folder, or `[[x/Note]]` that found its target by suffix before and after, stay as written (decision of the write review of lot F: without it a folder move rewrote every folder-relative or partial-path wikilink of its notes to a full path);
  - T did not move, but L would resolve elsewhere after the move with its text unchanged (a link inside a moved note whose relative path no longer works, or a link that would switch to a moved file with the same name, by the shortest-path rule). Then L gets the first candidate that resolves to T.

The plan checks this by simulation: it resolves every link of the vault against the file set after the move (prerequisite 6), from the note's new location, with the text unchanged and with the candidate texts. A link that needs a new text and has no candidate resolving to its expected target is left unchanged and reported (`not_rewritable`); when its unchanged text still resolves to the expected target it is left unchanged without a warning. Resolution depends on the file set, not on other links, so links are rewritten independently.

A candidate is used only if it reads back as itself in its syntax: parsed alone as a wikilink path or a Markdown destination (inside `<...>` when the link was written so), it gives the target it was built for, without heading, alias or cut (a path component holding `#`, `|`, `[`, `]`, `\`, a line break or, for a Markdown destination, an unbalanced parenthesis inside `<...>` cannot be written; the next candidate is tried). Finally the plan applies every replacement of a note to its text in memory and rescans it: the same links must come back in the same order, with the same syntax, kind and heading, each rewritten link resolving (from S') to its expected file and every other link keeping its target. If not, the note is left as it is and its links to rewrite are reported `not_rewritable`.

## Rewrite rules

Only the target substring is replaced. `!`, brackets, heading or block (`#...`), alias (`|...`, also `\|` in a table), Markdown link text and title, line endings and BOM stay as they are.

Wikilink, old target `w`:

- Extension: the candidate keeps the extension when `w` ends with the extension of the expected target (case-insensitive), and omits it otherwise (only possible for `.md`).
- `w` without `/`: candidates are the file name of the target; then the shortest path suffix of the target (one more folder at a time) that resolves to it; then its full vault-relative path.
- `w` with `/`, starting with `./` or `../`: the path relative to the folder of S' (written with `./` in front when `w` started with `./` and the path does not climb, so it stays a relative-only target), then the full vault-relative path.
- Any other `w` with `/`: the full vault-relative path.
- Separators are `/`; nothing is percent-encoded.

Markdown link, old destination `d`:

- Mode: `relative` when, before the move, `d` resolved through the folder of S, `root` when it resolved from the vault root (the order of `docs/specs/vault-index.md`), `suffix` when it resolved by path suffix only.
- Candidate: the path from the folder of S' to the target with `../` segments, with `./` in front when `d` started with `./` and the path does not climb (`relative`), or the vault-relative path (`root`); then the other mode. In `suffix` mode, as a wikilink: when `d` has no `/`, the file name, then the shortest path suffix that resolves, up to the full path, then the relative path; when `d` has a `/`, the vault-relative path, then the relative path. (Decision of lot F: the spec gave no mode for a destination found by suffix; this one keeps a bare `[t](Note.md)` bare.)
- Extension: kept when `d` had it, omitted otherwise (only for `.md`).
- Encoding: inside `<...>` the path is written as is. Otherwise `%`, `(`, `)` are written `%25`, `%28`, `%29`, and a space is written `%20`, unless `d` held a raw space, in which case spaces stay raw.

Frontmatter: the same rules; and the link is not rewritten (`not_rewritable`) when the value is single-quoted and the new target text contains `'`, or when the value is unquoted and the new target text contains any of `,` `{` `}` `&` `*` `!` `|` `>` `'` `"` `%` `@` or a backtick (they can change how YAML reads an unquoted value). In a double-quoted value the YAML-special characters `"` and `\` cannot appear in a valid name.

Never rewritten: links with an empty target (a heading or block of the same note, `[[#Heading]]`, `[t](#heading)`), links in `.canvas` files, in files that are not indexed notes (`.txt` and others, and notes the index cannot read: not UTF-8, over 50 MiB), in code spans and code blocks (they are not links), and in files under `.obsidian/` or other dot folders.

### Cases the core tests must cover

Vault: `a/Note.md`, `b/x.md`, `y.md`, `b/sub/img.png`, `c/d/New.md` (case 11 only). Rename `a/Note.md` to `a/New.md` unless stated.

| # | Link, in note | Becomes |
|---|---|---|
| 1 | `[[Note]]` in `b/x.md` | `[[New]]` |
| 2 | `[[Note\|alias]]` | `[[New\|alias]]` |
| 3 | `[[Note#Heading]]`, `[[Note#^block]]` | `[[New#Heading]]`, `[[New#^block]]` |
| 4 | `![[Note]]` | `![[New]]` |
| 5 | `[[a/Note]]` | `[[a/New]]` |
| 6 | `[[Note.md]]` | `[[New.md]]` |
| 7 | `[t](../a/Note.md)` in `b/x.md` | `[t](../a/New.md)` |
| 8 | `[t](a/Note.md)` in `y.md` | `[t](a/New.md)` |
| 9 | `[t](<../a/Note.md>)` in `b/x.md` | `[t](<../a/New.md>)` |
| 10 | rename to `New note`: `[t](../a/Note.md)`, `[[Note]]` | `[t](../a/New%20note.md)`, `[[New note]]` |
| 11 | with `c/d/New.md` present: `[[New]]` that resolved to `c/d/New.md` | `[[d/New]]` (it would otherwise switch to the renamed note); `[[Note]]` becomes `[[New]]` |
| 12 | move folder `a` into `z/`: `[[a/Note]]`, `[[Note]]` | `[[z/a/Note]]`, unchanged |
| 12b | move `a/Note.md` to `b/Note.md`: `[[a/Note]]`, `[[Note]]`, `[t](../a/Note.md)` in `b/x.md` | `[[b/Note]]`, unchanged, `[t](Note.md)` |
| 13 | move `b/x.md` to `c/x.md`: `[t](sub/img.png)`, `[t](../a/Note.md)` inside it | `[t](../b/sub/img.png)`, unchanged |
| 14 | `[[New]]` unresolved before the rename | unchanged, warning `now_resolved` |
| 15 | frontmatter `up: "[[Note]]"`; rename to `l'été` with `up: '[[Note]]'` | `up: "[[New]]"`; unchanged, warning `not_rewritable` |
| 16 | case-only rename to `note` | no note rewritten |
| 17 | a canvas with a file node `a/Note.md` | canvas unchanged, warning `canvas` |
| 18 | `` `[[Note]]` `` in inline code, a fenced block | unchanged (not links) |
| 19 | CRLF note with a BOM | only the target bytes differ |

## Warnings

| `kind` | Meaning | Rewritten |
|---|---|---|
| `not_rewritable` | links whose target cannot be kept (no candidate resolves to it, or a quoting rule forbids it) | no |
| `now_resolved` | links that did not resolve and will resolve after the move | no |
| `canvas` | a canvas has file nodes that reference a moved file (its `file` field equals, ignoring case, the old vault-relative path of a moved file) | never |
| `canvas_unchecked` | canvases not checked: over 5 MiB, unreadable, not valid JSON, or beyond the first 200 canvases of the vault | never |

Canvases are found in the known tree and read at plan time (one read each).

## Caps

At most 10 000 moved files, 1 000 rewritten notes, 20 000 rewritten links per operation; beyond, `too_many` and nothing is done.

## F: move engine (core, no IPC)

Core module `app/crates/rocksy-core/src/moves/` (`rocksy_core::moves`), using `VaultGuard`, the no-clobber primitives and `content_hash` of E1, the index of `app/crates/rocksy-core/src/tags/index.rs` and atomic writes of `app/crates/rocksy-core/src/atomic.rs`. `ops_dir` is the `ops/` folder of the local data folder (`moves::OPS_DIR`).

```rust
pub struct MoveRequest { pub source: String, pub dest_parent: String, pub name: String }   // absolute paths; name: full name
pub struct Plan { /* private: id, vault, source, dest, case_only, moved files, edits, warnings, links generation, created */ }
impl Plan { id, vault, source, dest, is_dir, case_only, moved_files, edits, rewritten_links, warnings,
            links_generation, created_ms, touched }                     // accessors; a Plan is not Clone: applied at most once
pub struct Edit { pub path_before: PathBuf, pub path_after: PathBuf, pub before: ContentHash,
                  pub mtime_ms: u64, pub replacements: Vec<(usize, usize, String)> }  // byte ranges in the text read
pub struct MoveWarning { pub kind: WarningKind, pub path: Option<PathBuf>, pub count: usize }
pub enum WarningKind { NotRewritable, NowResolved, Canvas, CanvasUnchecked }          // as_str(): the kinds below
pub fn plan_move(index: &TagIndex, guard: &VaultGuard, req: &MoveRequest) -> Result<Plan>;
pub fn apply(plan: Plan, index: &TagIndex, guard: &VaultGuard, ops_dir: &Path, hooks: &mut dyn Hooks) -> Result<Outcome>;
pub fn journal_info(ops_dir: &Path, vault: &str) -> Option<JournalInfo>;
pub fn undo(ops_dir: &Path, guard: &VaultGuard, hooks: &mut dyn Hooks) -> Result<Outcome>;
pub fn dismiss(ops_dir: &Path, vault: &str) -> Result<()>;
pub fn journal_paths(ops_dir: &Path, vault: &str) -> (PathBuf, PathBuf);              // journal file, backup folder
pub fn tombstone_moved(t: &Tombstones, files: &[(PathBuf, PathBuf)], is_open: &dyn Fn(&Path) -> bool);
pub struct Outcome { pub moved: bool, pub source: PathBuf, pub dest: PathBuf, pub edited: Vec<EditedNote>,
                     pub skipped: Vec<Skipped>, pub moved_files: Vec<(PathBuf, PathBuf)>,
                     pub ended: bool, pub error: Option<ApiError> }
pub struct EditedNote { pub path: PathBuf, pub text: String, pub size: u64, pub mtime_ms: u64 }
pub struct Skipped { pub path: PathBuf, pub reason: SkipReason }                      // Changed | Failed
pub struct JournalInfo { pub id, pub state: JournalState, pub phase: JournalPhase, pub source, pub dest,
                         pub created_ms, pub edits: usize, pub can_undo: bool }
pub enum Step { Backup(i), Header, Move, MoveLine, Edit(i), EditRename(i), EditLine(i), End,
                UndoStart, UndoEdit(i), UndoEditRename(i), UndoEditLine(i), UndoMove, UndoMoveLine, UndoEnd }
pub trait Hooks {
    fn before_step(&mut self, step: Step) -> Result<()>;   // before each disk or journal change; an error stops the run as a crash would (tests); a no-op in the app
    fn moved(&mut self, from: &Path, to: &Path, files: &[(PathBuf, PathBuf)]);  // after a move step that succeeded (apply or undo), with every file moved: the shell re-keys `watched` and adds tombstones here
}
pub struct NoHooks;
```

`Outcome` carries what `ApplyResult` needs (below), plus the moved paths and the rewritten texts so the shell can retarget and feed the index. `ended` says the journal got its end line; `error` is set when an undo could not put the item back (the journal then stays interrupted). `tombstone_moved` adds the old paths with the open documents last (`Tombstones::add_batch`), so that a batch beyond the 4096 entries of the tombstones drops other paths first. The error codes `busy`, `plan_stale` and `too_many` are in the core `ErrorCode` enum; they reach `app/CONTRACT.md` with E2 and G.

### Plan

1. Guards (`docs/specs/tree-operations.md`): the source is a visible entry, the destination folder is the root or a visible folder not inside the source, the name passes the shared rules, the extension is unchanged, the new path and its longest descendant fit the length limit, and no other entry of the destination folder has the name (case-insensitive). Same parent and same name: `invalid_target`. Same parent, name equal ignoring case: a case-only rename.
2. The index must not be reconciling, must hold this vault, and must list exactly the files of the tree behind the guard (`index_not_ready` otherwise). Build M from the known tree. Check the caps.
3. Simulate (section "The guarantee") over every link of the index; collect the links to rewrite, grouped by note, and the warnings. A case-only rename skips the simulation: resolution ignores case, so no link changes its target and none is rewritten or reported.
4. Read each note to rewrite (the 50 MiB limit of `read_file` applies): its size and mtime must equal the index's, its rescan must match the index's links (`index_not_ready` otherwise). Record its `ContentHash`, its mtime and the replacements; check that each range still holds the old target text.
5. Read the canvases (warnings only).
6. Return the plan. Nothing is written by a plan, in the vault or elsewhere.

### Apply

1. The plan must be the one kept by the shell (same id), less than 120 s old, for the current vault, and the index reconciled with the same links generation as at plan time; otherwise `plan_stale` (or `index_not_ready`). The shell checks the id and the synced mark; `apply` checks the age, the vault, that the index is not reconciling and its links generation. Guards run again; the destination must still be absent (`exists`). The index must still list exactly the files of the tree behind the guard, as in plan step 2 (`index_not_ready`): a file created, moved or deleted since the plan, which the index has not seen yet, would make the simulation wrong (a rewritten bare name could resolve to the new file). The journal folder must not be inside the vault (`protected`). An ended journal of the vault is deleted; an interrupted or unreadable one gives `busy`. Backups left without a journal (a run stopped before its header) are deleted.
2. For each edit, read the note at its current path: if its hash differs from the plan's, if it is gone or if the guard refuses it, the edit is marked `changed` and will be skipped; if its path before or after is not a name `save_file` accepts, or a replacement does not fit the text (out of range, overlapping, not on a character boundary), it is marked `failed`. Otherwise its bytes are kept as the backup and the new bytes are computed.
3. Write and sync each backup, then write the journal header (below) and sync it: the synced header is the commit point, and a header never names a backup that is not on disk. Nothing in the vault has changed yet.
4. Move: `rename_no_replace(source, dest)`, or `rename_case_only` for a case-only rename. When it returns an error, the disk is looked at ("Where the item is", below): item at the source, nothing changed, the journal and its backups are deleted and the error is returned; item at the destination (the call failed after doing its work), apply goes on to step 5; anything else, the journal is left interrupted and the error is returned.
5. Rewrite each note not marked `changed`, at its path after the move: read it again; its hash must still be the plan's (else `changed`); write the new bytes with the atomic write of `atomic.rs` (user-file retry policy), whose check before the rename compares the size and mtime with those just read (else `changed`). The extension rule of `save_file` is checked again (`.md` or `.markdown`, not under `.obsidian`) and `VaultGuard::recheck` runs on the note path, with the guard of the tree as it is after the move, in the check before every attempt of the rename. An `io` error after the retries, or a guard refusal, marks the note `failed`. Each result is appended to the journal before the next note.
6. Append the end line (`done`, or `done_with_issues` when a note was skipped or failed).

A failure after step 4 never undoes the move by itself: the result lists what was not rewritten and the operation can be undone by the user. An error returned once the header is written (a journal line that cannot be written, or a hook) leaves the journal interrupted and the item possibly moved: the caller then reads `journal_info` and posts a refresh rather than assuming nothing changed.

### Journal

- Location: the local application data folder (ADR 0010), `ops/` subfolder, one journal per vault: `<fnv1a64 of the vault path key, hex>.jsonl`, with the backups in a folder of the same name. Never in the vault. `remove_vault` deletes them with the other derived data (`purge_vault_data`, `app/crates/rocksy-core/src/appdata.rs`). They hold paths and note text, like the indexes.
- Format: JSON lines. The header is written whole (temporary file, sync, rename) after the backups it names are synced; each later line is appended and synced. A line that is incomplete or not valid JSON is ignored, wherever it is; before appending, a line cut by a crash is closed with a line break so the new line stands alone. A journal whose first line is not a header of this vault is unreadable: it is reported interrupted, cannot be undone, and only dismiss clears it.
  - Header: `{"v":1,"id","vault","kind":"move","createdMs","source","dest","caseOnly","edits":[{"i","path","before":{"len","fnv"},"after":{"len","fnv"},"backup"}]}` (paths absolute; `path` after the move; edits marked `changed` in apply step 2 are not listed).
  - Progress: `{"move":"done"}`, `{"edit":i,"r":"done"|"changed"|"failed"}`, `{"end":"done"|"done_with_issues"}`.
  - Undo: `{"undo":"start"}`, `{"undoEdit":i,"r":"done"|"changed"|"failed"}`, `{"undoMove":"done"|"failed"}`, `{"undoEnd":"done"|"done_with_issues"}`.
- States: no `end` (or `undo` without `undoEnd`): interrupted. `end` present: done or done_with_issues, undoable until undone. `undoEnd` present: undone. The progress lines are information for the dialog and the result; undo never relies on them (a crash can fall between a disk change and its line).
- One journal per vault: a new operation deletes an ended journal first; an interrupted one makes every mutating command return `busy` (`docs/specs/tree-operations.md`).
- Where the item is: at the destination when the destination exists and the source does not; at the source when the source exists and the destination does not; unknown otherwise. For a case-only rename both paths always "exist" on a case-insensitive volume, so the parent folder is read instead and the item is where the single entry that matches ignoring case is spelled exactly.
- Undo (an ended journal, an interrupted apply, or an interrupted undo; the same rules each time, so running it again is safe): first, where the item is. Unknown: nothing is done (no line, no note restored) and the outcome carries the error. At the destination: the way back is checked first (the guards on the source, its folder and the destination of the way back, which must lead to the source and be free); if it is refused, nothing is done either, so the notes are never restored towards a source path that another entry has taken (their links would go to it). Then every edit of the header, whatever its progress line, in reverse order: hash equal to `after`, the backup is checked against `before` and restored with the atomic write of `atomic.rs`, whose check before the rename compares the size and mtime with those read with the hash; hash equal to `before`, nothing to do; note missing or any other hash, `changed` (never recreated, never overwritten); when the item is at the source, an edit whose path is under the destination was never written and is skipped silently (no line, not reported). Then the move: item at the destination, the guards (source, folder and destination of the way back, which must lead to the source) and `rename_no_replace(dest, source)` (or `rename_case_only` back), the guards running again before every attempt; item at the source, nothing to do (`undoMove: done`); unknown, `failed`. `undoEnd` is appended only when the item is at the source at the end; when the move back failed (`io`, `failed`) the journal stays interrupted, so the user can try again later or dismiss it. Undo needs no index and no plan; it builds its `VaultGuard` from a listed tree (not a snapshot, else `index_not_ready`) and runs the guards on both paths and on each restored note.
- Dismiss: deletes the journal and its backups; the vault stays as it is. No note text is lost by dismissing: after an interrupted apply, edits are written only after the move, so a rewritten link points to where the item is and the links not yet rewritten are broken; after an interrupted undo, restored links point to the source while the item may still be at the destination. The dialog says that some links may be broken.

| # | Invariant | Enforced by |
|---|---|---|
| MV-1 | A plan writes nothing, in the vault or in the data folders | `run` (every case test) and `plans_are_refused_when_the_index_does_not_match_or_beyond_the_caps` in `app/crates/rocksy-core/tests/moves.rs`; `a_rename_changes_only_the_item_and_the_planned_notes_and_undo_restores_them` in `app/crates/rocksy-core/tests/no_unwanted_writes.rs` |
| MV-2 | After a successful apply, every link that resolved before resolves to the moved target or to its unchanged target (the guarantee), checked on the cases of "Rewrite rules" and on a generated vault | the `case_*` tests and `every_link_keeps_its_target_through_random_renames_and_moves` (four generated vaults, random renames and moves, every link checked after each apply) in `app/crates/rocksy-core/tests/moves.rs` |
| MV-3 | Apply changes only the moved item and the planned notes, and in a note only the planned target ranges (fingerprint, byte comparison) | `run` (whole-vault fingerprint after every case test: only the item moved, only the planned ranges changed) in `app/crates/rocksy-core/tests/moves.rs`; `a_rename_changes_only_the_item_and_the_planned_notes_and_undo_restores_them` in `app/crates/rocksy-core/tests/no_unwanted_writes.rs` |
| MV-4 | Apply never replaces an existing entry; a move is a rename, never a copy and delete | `apply_never_replaces_and_moves_by_renaming` (destination taken before apply and at the last moment; same inode on Unix) in `app/crates/rocksy-core/tests/moves.rs` |
| MV-5 | A note whose content changed since the plan is never written (hash check before the write, mtime check right before the rename) and is reported `changed` | `a_note_changed_since_the_plan_is_never_written` (before apply, before the rewrite, right before the rename) in `app/crates/rocksy-core/tests/moves.rs` |
| MV-6 | No `.canvas`, no file under a dot folder, no file other than `.md` or `.markdown` is ever written by apply or undo | `files_that_are_not_indexed_notes_are_never_written`, `case_17_canvases_are_warned_never_written` in `app/crates/rocksy-core/tests/moves.rs`; `a_tampered_plan_never_writes_a_canvas_or_a_dot_file` in `app/crates/rocksy-core/src/moves/tests.rs` |
| MV-7 | The journal header and backups are synced before the first change in the vault, and each step is recorded before the next one starts | `the_journal_is_synced_before_the_first_change_and_each_step_before_the_next` in `app/crates/rocksy-core/tests/moves.rs` (the order of the syncs; that a sync reaches the disk is the file system's) |
| MV-8 | With a fault injected before or after any step of apply or undo (hooks), including between a write and its journal line, undo (run again as often as needed) restores the vault to its state before the operation, byte for byte, for the files whose hash still matches; an undo run twice changes nothing the second time | `a_fault_at_any_step_of_apply_or_undo_is_undone_byte_for_byte` (every step of apply, each followed by an undo with a fault at every step of its own), `a_line_cut_by_a_crash_is_ignored_and_closed`, `apply_writes_a_journal_that_undo_reverses_byte_for_byte` in `app/crates/rocksy-core/tests/moves.rs`; journal reader in `app/crates/rocksy-core/src/moves/tests.rs` |
| MV-9 | Undo never writes a note whose hash is not the `after` value of its edit, and never recreates a missing note | `undo_never_writes_a_note_changed_since_nor_recreates_a_missing_one`, `a_note_changed_since_the_plan_is_never_written` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-10 | A failed move (step 4) whose item is still at its source leaves the vault unchanged and no journal; when the place of the item is unknown (both paths, or neither, exist) the journal stays interrupted and nothing is overwritten | `a_failed_move_leaves_the_vault_unchanged_and_no_journal` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-11 | Plans are refused when the index is not reconciled (F refuses a reconciling index or one that does not list the files of the tree; the synced mark is the shell's, G), when a rescanned note does not match the index, and beyond the caps; nothing is written then | `plans_are_refused_when_the_index_does_not_match_or_beyond_the_caps` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-12 | The journal and backups are never written in a vault, and are deleted by `remove_vault` and by dismiss | `the_journal_never_lives_in_the_vault_and_goes_with_it`, `an_interrupted_journal_blocks_the_next_operation_until_undone_or_dismissed` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-13 | Line endings, BOM and every byte outside the rewritten ranges are preserved | `case_19_bom_and_crlf_stay` and `run` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-14 | Case-only rename rewrites no note and ends with the new case on disk, whatever the links inside a renamed folder | `case_16_case_only_rename_rewrites_nothing`, `review_case_only_folder_rename_with_paths_inside` in `app/crates/rocksy-core/tests/moves.rs` (case-sensitive ext4 and case-insensitive NTFS runs) |
| MV-15 | Undo changes nothing in the vault when the item cannot be put back (its place is unknown, or the way back is refused or taken): no note is restored first; a tampered journal never makes undo write outside the vault | `review_undo_restores_no_link_when_the_way_back_is_taken`, `review_a_tampered_journal_never_writes_outside_the_vault` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-16 | Apply refuses a plan when the index no longer lists the files of the tree (a plan made before another operation, or before a change the index has not seen) | `review_a_plan_made_before_another_apply_is_refused` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-17 | Links that still resolve to their target through the same step of the resolution order are left as written, including inside a moved folder; a `./` relative target keeps its `./` | `review_folder_move_leaves_links_that_still_resolve_the_same_way` in `app/crates/rocksy-core/tests/moves.rs` |
| MV-18 | The outcome of an undo names the restored and skipped notes at their path after the run: a note inside the item is reported at the source it went back to, never at the destination it left (the shell feeds the index and the `watched` stamps from these paths, the interface reloads the open documents found there) | `apply_writes_a_journal_that_undo_reverses_byte_for_byte` in `app/crates/rocksy-core/tests/moves.rs`; the index after an undo: `an_undo_leaves_no_note_of_the_item_at_its_old_place_in_the_index` in `app/crates/rocksy-core/tests/move_commands.rs`; the reload of the open note: real-app scenario `sv-fixes` (`runs/2026-12-13_1630_fixes/notes.md`) |
| MV-19 | The index names each note with the spelling of the listing: at a reconciliation, an entry found by its key (case folded on Windows) under another spelling takes the listing's path, without reading the note again, and a dropped entry that comes back takes the spelling it is given. After a case-only rename of a note or a folder, or a note deleted and created again with another case, the next pass leaves an index that lists the files of the tree, so later plans are not refused with `index_not_ready`. A path sent by the page (`save_file`) never changes the spelling of a present entry | `an_entry_adopts_another_spelling_of_its_path`, `a_dropped_entry_comes_back_under_the_given_spelling` (`app/crates/rocksy-core/src/tags/store.rs`); `a_case_only_rename_leaves_the_index_in_step_with_the_tree` (`app/crates/rocksy-core/tests/move_commands.rs`, Windows only: compiled out elsewhere, run on local NTFS on 2026-12-13, never on Drive); real-app scenario `sv-fixes` (`runs/2026-12-13_1630_fixes/notes.md`) |

## G: rename, cut and paste

### Commands

| Command | Arguments | Return | Errors |
|---|---|---|---|
| `plan_move` | `source`, `destParent`, `name` | `MovePlan` | `invalid_name`, `exists`, `protected`, `invalid_target`, `busy`, `index_not_ready`, `too_many` |
| `apply_plan` | `planId` | `ApplyResult` | `plan_stale`, `index_not_ready`, `exists`, `protected`, `busy`, `io` |
| `file_op_journal` | `vault` | `FileOpJournal \| null` | `not_allowed` (not the open vault) |
| `undo_file_op` | `vault` | `ApplyResult` | `busy`, `protected` (also: not the open vault), `index_not_ready` (a reconciliation still running after 2 s), `not_found` (nothing to undo); an undo that cannot put the item back is an error (its code, or `io`) |
| `dismiss_file_op` | `vault` | `void` | `busy`, `protected` (not the open vault), `io` |

- Rename: `plan_move(source, folder of source, new name)`. Move (cut and paste): `plan_move(source, target folder, name of source)`.
- The shell keeps one plan (the latest), for 120 s. It is dropped when another plan is made, when it is applied (whatever the result, also an apply refused with `busy`), on undo, and when the vault is closed or switched. The page only gets its id and summary.
- `apply_plan` runs F's apply, then the shell retargeting of `docs/specs/tree-operations.md` ("Retargeting"): in `Hooks::moved`, right when the move step succeeds, `watched` is re-keyed to the new paths and the old paths are tombstoned (`tombstone_moved`, open documents last); after the run the rewritten notes are recorded as own writes and fed to the index from the text written, the moved notes leave their old path in the index (the reconciliation that follows reads them at the new one), the `watched` stamps of the rewritten open notes are updated, and a refresh is posted whenever the vault may have changed, also after an error. `undo_file_op` does the same with its outcome. Every mutating command (`create_note`, `create_folder`, `plan_move`, `apply_plan`) answers `busy` while the journal of the open vault is interrupted or unreadable.
- After an `Err` of F's apply, the shell reads `journal_info`: a journal of this plan means the header was written and the item may have moved (refresh posted, mark cleared). F's undo may return `Ok` with `error` set and `ended: false` (the journal stays interrupted): the command returns that error after settling what the undo restored. The page reads `file_op_journal` again after every apply and undo.
- `save_file` refuses a tombstoned path that no longer exists (`conflict`, `gone`), forced or not (`Tombstones::check_save`).
- `save_file` waits while an apply or an undo runs: `MoveService` keeps a lock that apply and undo hold for writing during their disk work and that each `save_file` holds for reading, taken before its tombstone check and its write. A save of a document the interface did not hold (opened during the operation, or outside the vault) therefore never lands between the last check and the rename of a note the operation writes (the rewrite would replace it), nor between its tombstone check and a move. Decision of the write review of lot G. Cost: a save made during a long apply answers when the apply ends.

### Interface

- Renommer (tree menu, on a folder or a file): the name dialog of E (`askName`; a file: the stem only, its extension shown beside; a folder: the whole name), validated while typing with the shared rules, the path length and the names of the folder, the entry itself excluded so that a case-only rename is accepted, then the sequence below. An unchanged name does nothing; a dialog whose vault is no longer open sends nothing; an entry the tree no longer lists, or a rename asked while an operation runs, gives a toast.
- The three entries are registered by `app/ui/src/moveactions.ts` in the menu registry (orders 30 Couper, 50 Coller, 60 Renommer). Couper and Renommer are offered on folders and files; Coller on the root, folders and files, only while the clipboard holds a cut entry or, since lot I, a copied one (`docs/specs/tree-operations.md`, I). Coller goes into the folder clicked (the vault root included), or into the folder of the file clicked.
- Couper: puts `{ mode: "cut", path }` in the in-app clipboard (shared with I); the row is shown dimmed until the clipboard changes. Only the row of the cut entry is dimmed (not the rows under a cut folder); the clipboard follows a move of its entry (or of a folder above it) and is emptied when the vault changes. Coller with a cut entry: the sequence below with the target folder and the same name; after success the clipboard is emptied. Pasting into the entry's own folder does nothing. A name taken in the target gives `exists`: no automatic renaming for a move.
- Sequence (in app/ui/src/fileops.ts): flush and block (`docs/specs/tree-operations.md`, steps 1 to 3); `plan_move`; abort if a touched open document is unsaved (step 4); no warning: `apply_plan` at once; warnings: preview dialog with the counts (notes and links rewritten) and the warnings, grouped by kind, at most 20 lines each with "and N more", buttons Annuler (default) and Appliquer quand même; then retargeting and reload of rewritten open notes (step 5; a document holding unsaved text is not reloaded but put in the `external` conflict); toast with the number of links updated.
- Errors: `index_not_ready`, "the index is updating, try again in a moment"; `plan_stale`, "the vault changed during the preparation, try again"; the others by their code. Nothing is retried automatically.
- Partial result (`skipped` not empty): a dialog lists the notes not updated and why, with a button to undo the operation.
- Journal: after the tree of a vault arrives, `file_op_journal`. An interrupted journal opens a dialog that says the last rename or move was interrupted: Annuler l'opération (default: restores the state before it), Oublier (asks for confirmation: the files stay as they are, some links may not be updated). Escape closes it without a decision; mutating commands then get `busy`, and a palette command reopens the dialog.
- Palette command "Annuler le dernier renommage ou déplacement" when the journal is undoable: runs flush and block for the touched documents (the journal's source, destination and edited notes; the interface holds every open document of the vault, a superset, since `FileOpJournal` does not list the edited notes), then `undo_file_op`, then retargeting.
- Palette command "Renommer la note active" when the active document is a Markdown note of the open vault listed in the tree: the name dialog (stem only, extension shown beside, validated while typing with the shared rules, the path length and the names of the folder, the note itself excluded so that a case-only rename is possible), then the sequence above. It is the same flow as Renommer of the tree (`App.renameEntry`).
- Palette commands are offered only when they apply. After a failed apply whose journal is interrupted, or after a dismiss, the open documents follow the item when it is found at the destination and no longer at the source (`read_file` on both paths).
- Strings in the file-operations catalogues (`docs/specs/i18n.md`).

### Editor path

The note path given to the editor (`lpConfig.of({ host, path })` in `app/ui/src/editor/editor.ts`) is set once when the state is created (finding 9). G puts it in a compartment and reconfigures it on retargeting, so the open state, its selection and its undo history survive a rename or move.

### Contract text to add (G)

Commands table:

```markdown
| `plan_move` | `source`, `destParent`, `name` | `MovePlan`: plans the rename (same `destParent`) or move of a visible file or folder of the open vault, with the rewrite of the links that point to it (`docs/specs/link-update.md`). Writes nothing. `index_not_ready` while the index is not reconciled; at most 10 000 moved files, 1 000 rewritten notes, 20 000 links (`too_many`). The backend keeps the latest plan for 120 s |
| `apply_plan` | `planId` | `ApplyResult`: applies the plan kept by the backend; `plan_stale` if it expired, was replaced, or the vault changed since. Notes changed since the plan are not rewritten and are listed in `skipped`. The operation is journaled outside the vault and can be undone |
| `file_op_journal` | `vault` | `FileOpJournal \| null`: the journal of the last rename or move of the open vault, if any |
| `undo_file_op` | `vault` | `ApplyResult`: undoes the last rename or move (also an interrupted one); notes changed since are left as they are and listed in `skipped` |
| `dismiss_file_op` | `vault` | `void`: forgets the journal; the files stay as they are |
```

`save_file` row, appended: "`conflict` with code `gone` also when the path was moved away or put in the trash by the app less than 60 s ago, even without `expectedMtimeMs`; a save sent while a rename, move or undo runs waits for its end before any check" (the last clause: write review of lot G).

"File operations" section, new bullets:

```markdown
- Rename and move rewrite the links that point to what moved, so that every link resolves to the same file as before (`docs/decisions/0028-link-fidelity-and-rewrite-on-rename.md`); a link that cannot be kept, a link that would start to resolve, and a canvas that references a moved file are warnings shown before applying. The content of a `.canvas` is never rewritten.
- They are refused while the index is not reconciled (`index_not_ready`): the last listing of the vault was followed by a reconciliation that ended with nothing pending, and no reconciliation is running.
- The journal of the last rename or move lives in the local data folder (`ops/`), never in the vault. While an interrupted journal exists, every file operation gets `busy` until it is undone or dismissed.
```

"Application data", local folder: add `ops/` (journal and backups of the last rename or move of each vault). `remove_vault` deletes it.

Types:

```ts
type MoveWarning = {
  kind: "not_rewritable" | "now_resolved" | "canvas" | "canvas_unchecked";
  path: string | null;         // note or canvas concerned, absolute, before the move; null for canvas_unchecked
  count: number;               // links, canvas references, or unchecked canvases
};
type MovePlan = {
  planId: string;
  source: string;              // absolute
  dest: string;                // absolute, after the move
  isDir: boolean;
  movedFiles: number;          // files under the moved item (1 for a file)
  editedNotes: number;         // notes whose links will be rewritten
  rewrittenLinks: number;
  touched: string[];           // absolute paths, before the move, of every file moved or rewritten
  warnings: MoveWarning[];     // at most 200; empty: no preview
};
type SkippedFile = { path: string; reason: "changed" | "failed" };
type ApplyResult = {
  moved: boolean;              // the item is now at `dest` (false: the move step did not happen)
  source: string;              // where the item was (for an undo: the destination of the original move)
  dest: string;                // where the item is
  edited: string[];            // absolute paths, after the operation, of the notes rewritten or restored
  skipped: SkippedFile[];
};
type FileOpJournal = {
  id: string;
  state: "interrupted" | "done" | "done_with_issues" | "undone";
  phase: "apply" | "undo";     // the last run, interrupted or ended
  source: string;
  dest: string;
  createdMs: number;
  edits: number;
  canUndo: boolean;
};
```

Errors table: rows for `plan_stale` and `too_many` as in `docs/specs/tree-operations.md`; `ApiError.code` gets them.

What the page cannot do, new bullet: "`plan_move`, `apply_plan` and the journal commands move only visible entries of the open vault and rewrite only links in its Markdown notes; the journal is never readable by the page beyond `FileOpJournal`".

### Other documents (G)

`docs/specs/vault-index.md` (link sites, the synced mark), `docs/specs/saving.md` (tombstones, new SV invariant), `docs/specs/external-changes.md` (a file operation posts a refresh; EC-6 unchanged), `docs/specs/file-access.md` (FA-14), `docs/impacts.md` (the "Change link resolution" row also names the move engine and its rewrite cases; a new row for the journal format), `docs/status.md` (Drive, junctions, residual risk of "Index reconciled", reread cost after a folder move), `release/README.md` (rename, move, undo, limits).

| # | Invariant | Enforced by |
|---|---|---|
| RN-1 | Rename and move are not available without link rewrite: no command moves an entry without going through a plan | not covered by a test (code review: the shell's only renames are `MoveService::apply` and `undo`; `tools/check-consistency.py` keeps the command surface) |
| RN-2 | `apply_plan` applies only the plan the backend kept, at most once, within 120 s, for the same vault and links generation; anything else is `plan_stale` | `only_the_kept_plan_is_applied_once_and_it_is_dropped_whatever_the_result` (`app/crates/rocksy-core/tests/move_commands.rs`); age and links generation: F's apply (MV-16 and the plan tests of `app/crates/rocksy-core/tests/moves.rs`); mock: `refuses like the core: stale plans, case and names, the vault root, busy, a save to a moved-away path (RN-2, RN-8)` (`app/ui/tests/fileops.test.ts`) |
| RN-3 | A plan without warnings is applied without preview; a plan with warnings is applied only after the user confirms the preview | `renames a note, rewrites its links and applies at once when the plan has no warning (RN-3)`, `shows the preview only with warnings, and applies only when the user confirms (RN-3)` (`app/ui/tests/fileops.test.ts`) |
| RN-4 | Before the plan, every open document of the vault is saved or the operation does not start; a forced autosave retry pending at that moment never runs afterwards | `saves every open document of the vault before the plan, locks the editors meanwhile and gives them back (RN-4, RN-5)`, `aborts before any change when a touched document stays unsaved, and a forced retry pending at that moment never runs (RN-4)` (`app/ui/tests/fileops.test.ts`); real app: R5 and R6 of `runs/2026-11-25_0400_lot-g-rename/` |
| RN-5 | No keystroke reaches a note between the flush and the end of the operation (editors locked) | the lock and its release: `saves every open document of the vault before the plan, locks the editors meanwhile and gives them back (RN-4, RN-5)`; that a locked state refuses changes: SV-11 (`docs/specs/saving.md`). Typing during an operation in the real app: not covered by a test |
| RN-6 | After a move, open documents, tabs, session, expanded folders, active highlight and clipboard follow the new paths; no tab points to the old path | `retargets the open documents of a moved folder and reloads the rewritten ones without the reloaded toast (RN-6, RN-7)`, `the clipboard follows a move of its entry and is emptied when the vault changes`, `moves paths and stored folders under the moved item only` (`app/ui/tests/fileops.test.ts`); real app: R1 and R3. `dims the row of the cut entry until the clipboard changes`, `keeps a renamed folder open and stores it` (listing before and after the answer), `accepts a case-only change, of a file and of a folder, and refuses a taken name` (`app/ui/tests/treemenu.test.ts`); real app: scenario `g-treemenu` |
| RN-7 | The poller reports no deletion for a moved open file; a rewritten open note is reloaded without the "reloaded" toast | `retargets the open documents of a moved folder and reloads the rewritten ones without the reloaded toast (RN-6, RN-7)`; `watched_paths_follow_a_move_by_key` (`app/crates/rocksy-core/tests/move_commands.rs`); real app: R3 (an open note inside a renamed folder) |
| RN-8 | A save to a moved-away path within 60 s is refused (`gone`), even forced | `a_save_to_a_tombstoned_path_that_is_gone_is_refused` (`app/crates/rocksy-core/src/fsops/tombstones.rs`); mock: the RN-2 test above. The shell call in `save_file`: code review |
| RN-9 | Retargeting keeps the editor state, selection and undo history of an open note (path compartment) | `a new note path keeps the selection and the undo history (RN-9)` (`app/ui/tests/fileops.test.ts`) |
| RN-10 | An interrupted journal is offered at vault open; until undone or dismissed, mutating commands get `busy` | `an_interrupted_journal_makes_every_mutating_command_busy_until_undone_or_dismissed` (`app/crates/rocksy-core/tests/move_commands.rs`); `offers an interrupted journal, refuses every mutating command until a decision, and undoes it (RN-10)`, `dismisses an interrupted journal: the files stay as they are, the documents follow the item` (`app/ui/tests/fileops.test.ts`); real app: R7 (app killed during an apply) |
| RN-11 | Undo after a success restores the item's place and the rewritten notes byte for byte when they did not change since | `an_apply_feeds_the_index_records_own_writes_and_needs_a_new_pass` (`app/crates/rocksy-core/tests/move_commands.rs`) and MV-8; `undoes the last operation: the notes and the place as they were (RN-11)` (`app/ui/tests/fileops.test.ts`); real app: R2, R3 and R4 (whole-vault fingerprints without modification times) |
| RN-12 | Cut and paste into the same folder does nothing; a taken name gives `exists` and nothing moves | `does nothing into the entry's own folder, moves into another one and empties the clipboard (RN-12)`, `gives exists for a taken name and moves nothing (RN-12)` (`app/ui/tests/fileops.test.ts`); `offers Paste while the clipboard holds a cut or a copied entry, on the root, a folder and a file`, `cuts and renames the entry clicked, pastes into the folder clicked or the folder of a file, never across vaults` (`app/ui/tests/treemenu.test.ts`); real app: scenario `g-treemenu` |
| RN-13 | The mock answers the five commands with the same refusals and shapes, and emits `tree-updated` after a move | the `mock parity (RN-13)` tests of `app/ui/tests/fileops.test.ts`; the mock rewrites wikilinks only (Markdown links are reported `not_rewritable`) |
| RN-14 | No reconciliation starts while a plan, an apply or an undo runs; each builds its guard from a listing made for it, so a file the index has not seen refuses the plan | `a_plan_needs_the_synced_mark_and_no_reconciliation`, `a_plan_is_made_on_a_fresh_listing` (`app/crates/rocksy-core/tests/move_commands.rs`). The shell holding the gate around each reconciliation: code review |
| RN-15 | After an apply or an undo the index has the written notes and no longer the moved notes' old paths, they are own writes, and no plan is accepted before the next reconciliation | `an_apply_feeds_the_index_records_own_writes_and_needs_a_new_pass` (`app/crates/rocksy-core/tests/move_commands.rs`) |
| RN-16 | An undo that cannot put the item back is an error for the page and changes nothing; the journal stays undoable | `an_undo_that_cannot_put_the_item_back_is_an_error_and_changes_nothing` (`app/crates/rocksy-core/tests/move_commands.rs`) |
| RN-17 | The journal commands act only on the open vault; a page path the access policy refuses is `protected` | `journal_commands_act_only_on_the_open_vault` (`app/crates/rocksy-core/tests/move_commands.rs`) |
| RN-18 | After an apply or an undo, an open document whose file was rewritten or restored and that holds unsaved text is never replaced by the reload: its text stays and it is in the `external` conflict | `never replaces unsaved text when it reloads a rewritten or restored note: the document goes to the external conflict (RN-18)` (`app/ui/tests/fileops.test.ts`) |
| RN-19 | No save writes while an apply or an undo runs: `save_file` waits for its end, then checks the tombstones and the mtime | `a_save_waits_for_a_running_apply_or_undo` (`app/crates/rocksy-core/tests/move_commands.rs`, the lock of `MoveService`); that the shell's `save_file` takes it before its checks: code review |
| RN-20 | A rename or move is refused, before the apply and with a message naming the tab, when an open document already sits at the destination or below it (other than the documents of the moved item itself, as in a case-only rename). The plan refuses a destination that exists, so such a tab is one left for a file that is gone; without the refusal two tabs would share the path and the "Recreate" of the stale one (a forced save) would write its old text over the moved note | `refuses a destination where a tab is still open, so its Recreate can never overwrite the moved note (RN-20)` (`app/ui/tests/fileops.test.ts`); real-app scenario `sv-fixes` (`runs/2026-12-13_1630_fixes/notes.md`: the refusal; the "Recreate" button was not clicked) |

## H: editable title

### Behaviour

- A field above the first line of a Markdown note (`.md` or `.markdown`; other text files have none), so above its frontmatter, that scrolls with the note. It is not part of the note text and is never saved. It is a CodeMirror block widget at position 0, before the first line, whose events the editor ignores (`app/ui/src/editor/titlewidget.ts`). The fallback foreseen before the real-app check (a fixed header above the editor) did not ship.
- Value: the file name without its extension, on one line. Editable only for a loaded Markdown note of the open vault, listed in the tree, not read-only, not outside a vault, not in conflict, while no rename, move or undo of this window runs. A creation or a copy does not disable it: a rename committed while the backend holds its operation lock is refused (`busy`, `docs/specs/tree-operations.md`) like any failure (not covered by a test). Otherwise shown as plain text, with the reason as a tooltip; the note being renamed through its title shows the field disabled with the typed value.
- While typing: the shared name rules, the path length, and the names of the other entries of the folder (case-insensitive, the note itself excluded so a case-only rename is possible). A refused name is marked and its reason is shown under the field. An unchanged value is never marked.
- An edit starts when the field gets the keyboard and is bound to the document, and its path, shown at that moment.
- Enter: commits. Unchanged value: focus moves to the editor. Refused value: focus stays, reason shown. The Enter or Escape that belongs to an input method composition is left to it.
- Focus leaving the field: commits only when focus moved elsewhere inside the window (`document.hasFocus()` true at that moment) and the value changed and is valid; the document renamed is the one of the edit, also when the focus change shows another one (another tab, another note opened). A refused value is reverted with a toast. When the window itself loses focus, nothing is committed or reverted and the field keeps its value; the edit goes on when the field gets the keyboard again, and is dropped if the editor removes the field first.
- Not a focus change made by the user, so the edit is abandoned with a toast and nothing is renamed: the note is closed; the editor removes the field of the note still shown because it was scrolled out of the rendered part of the note (CodeMirror keeps it rendered while the caret is near the start); an application dialog takes the focus; files opened from outside the window (another launch of the app, a file dropped on the window) are about to be shown, since the window takes the keyboard back before showing them.
- Closing the window renames nothing: a typed title that was not committed is lost.
- Escape: reverts and returns focus to the editor.
- Commit: the rename sequence of G (`plan_move` in the note's folder with the new stem and the unchanged extension, preview only with warnings, `apply_plan`). The field is disabled meanwhile, and one edit sends at most one rename. Success: the field and the tab (and the path in the status bar) show the new name; the window title is the product name and does not change (`docs/specs/i18n.md`). Failure (`index_not_ready`, `exists`, `plan_stale`, cancel of the preview): the field shows the current name again and a toast says why. After Enter, whatever the outcome, focus goes to the editor with its previous selection, unless a dialog is open, another document is shown, or the keyboard was moved elsewhere during the rename (a search field, the tree filter, the text itself: what is typed there must not land in the note); after a focus change it is not moved.
- A rename by another path (tree, undo), a conflict (a file removed or changed by another program), or a file operation updates the field when it is not being edited; while it is being edited, the edit is abandoned with a toast and the current name shown.
- Strings in the file-operations catalogues; the two keys of the field are in the shortcut list (`docs/specs/keyboard-shortcuts.md`).

| # | Invariant | Enforced by |
|---|---|---|
| TI-1 | The title is never written into the note: a rename through the title changes the file name only (and links through G), the note bytes stay the same | `renames the file on Enter, rewrites the links and leaves the note bytes unchanged (TI-1, TI-6)`, `the widget reads isComposing and the key code 229, ignores the editor and reads the window focus` (`app/ui/tests/title.test.ts`); real app: scenario `h-title` |
| TI-2 | A rename starts only on Enter, or on a focus change inside the window, with a changed and valid value; never on window focus loss, Escape, or an unchanged value | the `title: the rename` tests and `marks a forbidden character while typing; Enter stays in the field, leaving it reverts with a toast (TI-2, TI-5)` (`app/ui/tests/title.test.ts`); browser: scenario `title` (window focus loss simulated). A real loss of the window focus: not covered by a test |
| TI-3 | Validation while typing gives the same verdict as the backend for the shared cases, the path length and the folder's names | `gives the verdict of the shared cases, the path length and the folder's names (TI-3)` (`app/ui/tests/title.test.ts`), over `app/testdata/name_cases.json`, which the core also plays |
| TI-4 | The field is not editable for read-only notes, notes outside a vault or not in the tree, notes in conflict, and during a file operation | `is plain text with the reason for a note that cannot be renamed`, `abandons an edit when the note gets into conflict or an operation starts` (`app/ui/tests/title.test.ts`) |
| TI-5 | Escape and any failure leave the file name unchanged and show the current name | `Escape restores the name, goes to the editor and starts nothing, even followed by the focus change (TI-2, TI-5)`, `says that a cancelled preview renamed nothing`, `shows the current name again after a refused plan` (`app/ui/tests/title.test.ts`); real app: scenario `h-title` |
| TI-6 | The extension is never edited or changed through the title | `keeps the extension, whatever is typed (TI-6)` (`app/ui/tests/title.test.ts`) |
| TI-7 | The field does not change the positions of search results, tag and link navigation, or scroll restore | positions: the widget holds no text (`the widget reads isComposing and the key code 229, ignores the editor and reads the window focus`, `app/ui/tests/title.test.ts`); navigation and scroll restore: not covered by a test; compared with a build without the title in `runs/2026-11-25_1215_lot-h-title/` (scroll restore of a long note drifts with and without it, by a different amount at one position) |
| TI-8 | An edit renames only the document it was started on; a closed note, a field scrolled away, a dialog or files opened from outside the window abandon it | the `title: bound to the note it was typed for (TI-8)` tests and `follows a rename made elsewhere, abandoning the edit in progress` (`app/ui/tests/title.test.ts`); real app: tab switch of scenario `h-title`. The call of `Titles.abandonAll` by `App.openFiles` is not covered by a test (checked in the browser bench during the write review) |
| TI-11 | After Enter, the keyboard is given to the editor only if it was not moved elsewhere during the rename: what the user types elsewhere meanwhile never lands in the note | `leaves the keyboard where the user moved it during the rename (TI-11)` (`app/ui/tests/title.test.ts`). The reading of `document.activeElement` in `app/ui/src/app.ts` is not covered by a test (checked in the browser bench during the write review) |
| TI-9 | One edit sends at most one rename, whatever follows Enter or the focus change | the `title: one rename at most (TI-9)` tests (`app/ui/tests/title.test.ts`) |
| TI-10 | The keys of an input method composition neither commit nor revert | the `title: input method composition (TI-10)` tests (`app/ui/tests/title.test.ts`). A real input method: not covered by a test |

## Tests and gates

- Core (F): the rewrite cases above; a generated vault (`tools/gen-vault.py` or a test builder) where every link is resolved before and after random renames and moves (MV-2); fault injection at every step through `Hooks` (MV-8); fingerprint tests in `app/crates/rocksy-core/tests/no_unwanted_writes.rs`.
- UI (G, H): Vitest with the mock for the sequence (flush, plan, preview only with warnings, apply, retargeting), the forced retry case of RN-4, title commit rules (TI-2, TI-8 to TI-11), name verdicts (TI-3).
- Real app: a synthetic vault copy, isolated instance; fingerprint of the whole vault before and after; rename of a note with backlinks, of a folder, a case-only rename, cut and paste, undo; a run note under `runs/`.
- Write review gate of `docs/handoffs/2026-11-25_night-run.md`, with the fault injection tests of MV-8 run before the review.
- Owner only: the Drive volume, Windows junctions, a large real vault (plan and reread times).

## Code

G: `app/crates/rocksy-core/src/moves/service.rs`, `app/crates/rocksy-core/tests/move_commands.rs`, `app/ui/src/fileops.ts`, `app/ui/src/movedialogs.ts`, `app/ui/src/moveactions.ts`, `app/ui/tests/fileops.test.ts`, `app/ui/tests/treemenu.test.ts` (menu entries, rename flow, sidebar), `app/ui/tools/app/g-rename.json`, `app/ui/tools/app/g-treemenu.json`. H: `app/ui/src/title.ts`, `app/ui/src/editor/titlewidget.ts`, `app/ui/tests/title.test.ts`, `app/ui/tools/scenarios/title.json`, `app/ui/tools/app/h-title.json`, `app/ui/tools/app/h-latency.json`, `app/ui/tools/app/h-scroll.json`. Existing: `app/crates/rocksy-core/src/tags/parse.rs`, `app/crates/rocksy-core/src/tags/links.rs`, `app/crates/rocksy-core/src/tags/graph.rs`, `app/crates/rocksy-core/src/tags/index.rs`, `app/crates/rocksy-core/src/atomic.rs`, `app/crates/rocksy-core/src/appdata.rs`, `app/src-tauri/src/main.rs`, `app/ui/src/app.ts`, `app/ui/src/docsync.ts`, `app/ui/src/editor/editor.ts`, `app/ui/src/resolve.ts`, `app/ui/src/mock/mock.ts`. The sidebar follows a move through `Sidebar.retargetPaths`.
