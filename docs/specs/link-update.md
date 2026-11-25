# Spec: rename and move with link update

Status: normative
Last verified at: not implemented yet (target 0.4.0; no invariant has been verified, every invariant is not covered by a test yet)

## Scope

Renaming and moving a file or folder of the open vault, from the tree (rename, cut and paste) and from the editable title of a note, with the rewrite of the links that point to what moved. The move engine plans the operation, keeps the plan in the backend, applies it, records it in a journal outside the vault, and can undo it. Recovery from an interrupted operation is a rollback (undo); there is no resume.

Rationale: `docs/decisions/0028-link-fidelity-and-rewrite-on-rename.md` (amends `docs/decisions/0009-link-resolution-obsidian-style.md`) and `docs/decisions/0027-file-operations-in-the-vault.md`. Shared rules (names, guards, no-clobber primitives, error codes, flush and block, retargeting, mock): `docs/specs/tree-operations.md`. Input: `docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md` (sections 5.1 and 5.2).

Nothing here is implemented. `app/CONTRACT.md` is not changed by this spec: lot G adds the contract text given below in the same commit as its code.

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

The index keeps, per link, its line and the UTF-16 column of its first character (`app/crates/rocksy-core/src/tags/parse.rs`), not enough for a rewrite (finding 4). F does not persist more: at plan time it rereads each note to rewrite and rescans it with the same scanner, which returns, for every link, in document order:

```rust
pub struct LinkSite {
    pub line: u32, pub col: u32,          // as in the index
    pub start: usize, pub end: usize,     // byte range of the whole link in the file text (BOM included)
    pub target_start: usize,              // byte range of the target as written: without `!`, brackets,
    pub target_end: usize,                //   heading, alias, title or angle brackets, percent escapes kept
    pub syntax: LinkSyntax,               // Wiki or Markdown
    pub embed: bool,
    pub angle: bool,                      // Markdown destination written `<...>`
    pub frontmatter_quote: Option<Option<char>>, // None: body; Some(None): unquoted frontmatter value; Some(Some('\'' | '"'))
}
```

The rescan must find exactly the links the index holds for that note, at the same lines and columns, else the note changed since it was indexed and the plan is refused (`index_not_ready`).

## Index reconciled

Rename and move need an index that matches the disk. The shell (`app/src-tauri/src/main.rs`) keeps a "synced" mark for the current vault:

- set when a reconciliation of the current vault ends with a result (`index_reconcile`, `Ok(Some(report))`), `report.pending == 0`, against a listing (not a snapshot);
- cleared when the refresh worker starts a listing (a request it skips because the batch holds only the app's own saves, `docs/decisions/0015-own-saves-and-shared-listing.md`, does not clear it), when a reconciliation starts, and when the vault is closed or switched.

The index is reconciled when the mark is set for the current vault and no reconciliation is running (`TagIndex::is_reconciling`). Otherwise `plan_move` and `apply_plan` return `index_not_ready`. A request still queued, or a change made by another program less than the watcher window ago (up to 3 s), is not waited for: each note the plan rewrites is checked against the index (size and mtime) at plan time and against its content hash at apply time, and `apply_plan` refuses a plan when the links generation moved (`plan_stale`; `TagIndex::links_generation` moves when a note is added, dropped or its links change, and when the list of other files changes, so a file created since the plan also makes it stale), but a note not yet indexed that just gained a link to the moved file is not seen (residual risk, to state in `docs/status.md`).

## The guarantee

Let M map every moved file to its new path (one file, or every file under a moved folder). For every link L of every indexed note S (S' = M(S) after the move):

- if L resolved to a file T before the move, it resolves to M(T) after the move (T itself when T did not move);
- if L did not resolve before and resolves after the move, it is left as written and reported (`now_resolved`);
- only the bytes between `target_start` and `target_end` of a link may change, and only in these two cases:
  - T moved, and the preferred text of L differs from what is written, ignoring case. The preferred text is the first candidate of "Rewrite rules" that resolves to M(T). So `[[a/Note]]` becomes `[[b/Note]]` when the note moves to `b/`, even if the old text would still resolve through a fallback of the resolver; `[[Note]]` stays as it is when only the folder changes; a case-only rename changes no link;
  - T did not move, but L would resolve elsewhere after the move with its text unchanged (a link inside a moved note whose relative path no longer works, or a link that would switch to a moved file with the same name, by the shortest-path rule). Then L gets the first candidate that resolves to T.

The plan checks this by simulation: it resolves every link of the vault against the file set after the move (prerequisite 6), from the note's new location, with the text unchanged and with the candidate texts. A link that needs a new text and has no candidate resolving to its expected target is left unchanged and reported (`not_rewritable`). Resolution depends on the file set, not on other links, so links are rewritten independently.

## Rewrite rules

Only the target substring is replaced. `!`, brackets, heading or block (`#...`), alias (`|...`, also `\|` in a table), Markdown link text and title, line endings and BOM stay as they are.

Wikilink, old target `w`:

- Extension: the candidate keeps the extension when `w` ends with the extension of the expected target (case-insensitive), and omits it otherwise (only possible for `.md`).
- `w` without `/`: candidates are the file name of the target; then the shortest path suffix of the target (one more folder at a time) that resolves to it; then its full vault-relative path.
- `w` with `/`, starting with `./` or `../`: the path relative to the folder of S', then the full vault-relative path.
- Any other `w` with `/`: the full vault-relative path.
- Separators are `/`; nothing is percent-encoded.

Markdown link, old destination `d`:

- Mode: `relative` when, before the move, `d` resolved through the folder of S, `root` when it resolved from the vault root (the order of `docs/specs/vault-index.md`).
- Candidate: the path from the folder of S' to the target with `../` segments (`relative`), or the vault-relative path (`root`); then the other mode.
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

New core module app/crates/rocksy-core/src/moves/ (to be created), using `VaultGuard`, the no-clobber primitives and `content_hash` of E1, the index of `app/crates/rocksy-core/src/tags/index.rs` and atomic writes of `app/crates/rocksy-core/src/atomic.rs`.

```rust
pub struct MoveRequest { pub source: String, pub dest_parent: String, pub name: String }   // absolute paths
pub struct Plan { /* id, vault, source, dest, case_only, moved files, edits, warnings, links generation, created */ }
pub struct Edit { pub path_before: PathBuf, pub path_after: PathBuf, pub before: ContentHash,
                  pub mtime_ms: u64, pub replacements: Vec<(usize, usize, String)> }  // byte ranges in the text read
pub fn plan_move(index: &TagIndex, guard: &VaultGuard, req: &MoveRequest) -> Result<Plan>;
pub fn apply(plan: Plan, guard: &VaultGuard, journal_dir: &Path, hooks: &mut dyn Hooks) -> Result<Outcome>;
pub fn journal_info(journal_dir: &Path, vault: &str) -> Option<JournalInfo>;
pub fn undo(journal_dir: &Path, guard: &VaultGuard, hooks: &mut dyn Hooks) -> Result<Outcome>;
pub fn dismiss(journal_dir: &Path, vault: &str) -> Result<()>;
pub trait Hooks {
    fn before_step(&mut self, step: Step) -> Result<()>;   // fault injection in tests; a no-op in the app
    fn moved(&mut self, from: &Path, to: &Path);          // after a move step that succeeded (apply or undo): the shell re-keys `watched` and adds tombstones here
}
```

`Outcome` carries what `ApplyResult` needs (below), plus the moved paths and the rewritten texts so the shell can retarget and feed the index.

### Plan

1. Guards (`docs/specs/tree-operations.md`): the source is a visible entry, the destination folder is the root or a visible folder not inside the source, the name passes the shared rules, the extension is unchanged, the new path and its longest descendant fit the length limit, and no other entry of the destination folder has the name (case-insensitive). Same parent and same name: `invalid_target`. Same parent, name equal ignoring case: a case-only rename.
2. Build M from the known tree. Check the caps.
3. Simulate (section "The guarantee") over every link of the index; collect the links to rewrite, grouped by note, and the warnings.
4. Read each note to rewrite (the 50 MiB limit of `read_file` applies): its size and mtime must equal the index's, its rescan must match the index's links (`index_not_ready` otherwise). Record its `ContentHash`, its mtime and the replacements; check that each range still holds the old target text.
5. Read the canvases (warnings only).
6. Return the plan. Nothing is written by a plan, in the vault or elsewhere.

### Apply

1. The plan must be the one kept by the shell (same id), less than 120 s old, for the current vault, and the index reconciled with the same links generation as at plan time; otherwise `plan_stale` (or `index_not_ready`). Guards run again; the destination must still be absent (`exists`).
2. For each edit, read the note at its current path: if its hash differs from the plan's, the edit is marked `changed` and will be skipped. Otherwise its bytes are kept as the backup and the new bytes are computed.
3. Write and sync each backup, then write the journal header (below) and sync it: the synced header is the commit point, and a header never names a backup that is not on disk. Nothing in the vault has changed yet.
4. Move: `rename_no_replace(source, dest)`, or `rename_case_only` for a case-only rename. When it returns an error, the disk is looked at ("Where the item is", below): item at the source, nothing changed, the journal and its backups are deleted and the error is returned; item at the destination (the call failed after doing its work), apply goes on to step 5; anything else, the journal is left interrupted and the error is returned.
5. Rewrite each note not marked `changed`, at its path after the move: read it again; its hash must still be the plan's (else `changed`); write the new bytes with the atomic write of `atomic.rs` (user-file retry policy), whose check before the rename compares the mtime with the one just read. The extension rule of `save_file` is checked again (`.md` or `.markdown`, not under `.obsidian`) and `VaultGuard::recheck` runs on the note path. An `io` error after the retries marks the note `failed`. Each result is appended to the journal before the next note.
6. Append the end line (`done`, or `done_with_issues` when a note was skipped or failed).

A failure after step 4 never undoes the move by itself: the result lists what was not rewritten and the operation can be undone by the user.

### Journal

- Location: the local application data folder (ADR 0010), `ops/` subfolder, one journal per vault: `<fnv1a64 of the vault path key, hex>.jsonl`, with the backups in a folder of the same name. Never in the vault. `remove_vault` deletes them with the other derived data (`purge_vault_data`, `app/crates/rocksy-core/src/appdata.rs`). They hold paths and note text, like the indexes.
- Format: JSON lines, each appended and synced. A last line that is incomplete or not valid JSON is ignored.
  - Header: `{"v":1,"id","vault","kind":"move","createdMs","source","dest","caseOnly","edits":[{"i","path","before":{"len","fnv"},"after":{"len","fnv"},"backup"}]}` (paths absolute; `path` after the move; edits marked `changed` in apply step 2 are not listed).
  - Progress: `{"move":"done"}`, `{"edit":i,"r":"done"|"changed"|"failed"}`, `{"end":"done"|"done_with_issues"}`.
  - Undo: `{"undo":"start"}`, `{"undoEdit":i,"r":"done"|"changed"|"failed"}`, `{"undoMove":"done"|"failed"}`, `{"undoEnd":"done"|"done_with_issues"}`.
- States: no `end` (or `undo` without `undoEnd`): interrupted. `end` present: done or done_with_issues, undoable until undone. `undoEnd` present: undone. The progress lines are information for the dialog and the result; undo never relies on them (a crash can fall between a disk change and its line).
- One journal per vault: a new operation deletes an ended journal first; an interrupted one makes every mutating command return `busy` (`docs/specs/tree-operations.md`).
- Where the item is: at the destination when the destination exists and the source does not; at the source when the source exists and the destination does not; unknown otherwise. For a case-only rename both paths always "exist" on a case-insensitive volume, so the parent folder is read instead and the item is where the single entry that matches ignoring case is spelled exactly.
- Undo (an ended journal, an interrupted apply, or an interrupted undo; the same rules each time, so running it again is safe): every edit of the header, whatever its progress line, in reverse order: hash equal to `after`, the backup is checked against `before` and restored with the atomic write of `atomic.rs`, whose check before the rename compares the mtime with the one read with the hash; hash equal to `before`, nothing to do; note missing or any other hash, `changed` (never recreated, never overwritten); when the item is at the source, an edit whose path is under the destination was never written and is skipped silently. Then the move: item at the destination, `rename_no_replace(dest, source)` (or `rename_case_only` back); item at the source, nothing to do; unknown, `failed`. `undoEnd` is appended only when the item is at the source at the end; when the move back failed (`io`, `failed`) the journal stays interrupted, so the user can try again later or dismiss it. Undo needs no index and no plan; it builds its `VaultGuard` from a listed tree (not a snapshot, else `index_not_ready`) and runs the guards on both paths and on each restored note.
- Dismiss: deletes the journal and its backups; the vault stays as it is. No note text is lost by dismissing: after an interrupted apply, edits are written only after the move, so a rewritten link points to where the item is and the links not yet rewritten are broken; after an interrupted undo, restored links point to the source while the item may still be at the destination. The dialog says that some links may be broken.

| # | Invariant | Enforced by |
|---|---|---|
| MV-1 | A plan writes nothing, in the vault or in the data folders | not covered by a test yet |
| MV-2 | After a successful apply, every link that resolved before resolves to the moved target or to its unchanged target (the guarantee), checked on the cases of "Rewrite rules" and on a generated vault | not covered by a test yet |
| MV-3 | Apply changes only the moved item and the planned notes, and in a note only the planned target ranges (fingerprint, byte comparison) | not covered by a test yet |
| MV-4 | Apply never replaces an existing entry; a move is a rename, never a copy and delete | not covered by a test yet |
| MV-5 | A note whose content changed since the plan is never written (hash check before the write, mtime check right before the rename) and is reported `changed` | not covered by a test yet |
| MV-6 | No `.canvas`, no file under a dot folder, no file other than `.md` or `.markdown` is ever written by apply or undo | not covered by a test yet |
| MV-7 | The journal header and backups are synced before the first change in the vault, and each step is recorded before the next one starts | not covered by a test yet |
| MV-8 | With a fault injected before or after any step of apply or undo (hooks), including between a write and its journal line, undo (run again as often as needed) restores the vault to its state before the operation, byte for byte, for the files whose hash still matches; an undo run twice changes nothing the second time | not covered by a test yet |
| MV-9 | Undo never writes a note whose hash is not the `after` value of its edit, and never recreates a missing note | not covered by a test yet |
| MV-10 | A failed move (step 4) leaves the vault unchanged and no journal | not covered by a test yet |
| MV-11 | Plans are refused when the index is not reconciled, when a rescanned note does not match the index, and beyond the caps; nothing is written then | not covered by a test yet |
| MV-12 | The journal and backups are never written in a vault, and are deleted by `remove_vault` and by dismiss | not covered by a test yet |
| MV-13 | Line endings, BOM and every byte outside the rewritten ranges are preserved | not covered by a test yet |
| MV-14 | Case-only rename rewrites no note and ends with the new case on disk | not covered by a test yet |

## G: rename, cut and paste

### Commands

| Command | Arguments | Return | Errors |
|---|---|---|---|
| `plan_move` | `source`, `destParent`, `name` | `MovePlan` | `invalid_name`, `exists`, `protected`, `invalid_target`, `busy`, `index_not_ready`, `too_many` |
| `apply_plan` | `planId` | `ApplyResult` | `plan_stale`, `index_not_ready`, `exists`, `protected`, `busy`, `io` |
| `file_op_journal` | `vault` | `FileOpJournal \| null` | `not_allowed` (not the open vault) |
| `undo_file_op` | `vault` | `ApplyResult` | `busy`, `protected`, `index_not_ready` (tree from a snapshot), `not_found` (nothing to undo) |
| `dismiss_file_op` | `vault` | `void` | `busy` |

- Rename: `plan_move(source, folder of source, new name)`. Move (cut and paste): `plan_move(source, target folder, name of source)`.
- The shell keeps one plan (the latest), for 120 s. It is dropped when another plan is made, when it is applied, and when the vault is closed or switched. The page only gets its id and summary.
- `apply_plan` runs F's apply, then the shell retargeting of `docs/specs/tree-operations.md` ("Retargeting": `watched` re-keyed, tombstones, own writes, index fed with the rewritten notes, refresh posted). `undo_file_op` does the same with its outcome.
- `save_file` refuses a tombstoned path that no longer exists (`conflict`, `gone`), forced or not.

### Interface

- Renommer (tree): the name dialog of E (stem only for a file), then the sequence below.
- Couper: puts `{ mode: "cut", path }` in the in-app clipboard (shared with I); the row is shown dimmed until the clipboard changes. Coller with a cut entry: the sequence below with the target folder and the same name; after success the clipboard is emptied. Pasting into the entry's own folder does nothing. A name taken in the target gives `exists`: no automatic renaming for a move.
- Sequence (in app/ui/src/fileops.ts): flush and block (`docs/specs/tree-operations.md`, steps 1 to 3); `plan_move`; abort if a touched open document is unsaved (step 4); no warning: `apply_plan` at once; warnings: preview dialog with the counts (notes and links rewritten) and the warnings, grouped by kind, at most 20 lines each with "and N more", buttons Annuler (default) and Appliquer quand même; then retargeting and reload of rewritten open notes (step 5); toast with the number of links updated.
- Errors: `index_not_ready`, "the index is updating, try again in a moment"; `plan_stale`, "the vault changed during the preparation, try again"; the others by their code. Nothing is retried automatically.
- Partial result (`skipped` not empty): a dialog lists the notes not updated and why, with a button to undo the operation.
- Journal: after the tree of a vault arrives, `file_op_journal`. An interrupted journal opens a dialog that says the last rename or move was interrupted: Annuler l'opération (default: restores the state before it), Oublier (asks for confirmation: the files stay as they are, some links may not be updated). Escape closes it without a decision; mutating commands then get `busy`, and a palette command reopens the dialog.
- Palette command "Annuler le dernier renommage ou déplacement" when the journal is undoable: runs flush and block for the touched documents (the journal's source, destination and edited notes), then `undo_file_op`, then retargeting.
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

`save_file` row, appended: "`conflict` with code `gone` also when the path was moved away or put in the trash by the app less than 60 s ago, even without `expectedMtimeMs`".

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
| RN-1 | Rename and move are not available without link rewrite: no command moves an entry without going through a plan | not covered by a test yet |
| RN-2 | `apply_plan` applies only the plan the backend kept, at most once, within 120 s, for the same vault and links generation; anything else is `plan_stale` | not covered by a test yet |
| RN-3 | A plan without warnings is applied without preview; a plan with warnings is applied only after the user confirms the preview | not covered by a test yet |
| RN-4 | Before the plan, every open document of the vault is saved or the operation does not start; a forced autosave retry pending at that moment never runs afterwards | not covered by a test yet |
| RN-5 | No keystroke reaches a note between the flush and the end of the operation (editors locked) | not covered by a test yet |
| RN-6 | After a move, open documents, tabs, session, expanded folders, active highlight and clipboard follow the new paths; no tab points to the old path | not covered by a test yet |
| RN-7 | The poller reports no deletion for a moved open file; a rewritten open note is reloaded without the "reloaded" toast | not covered by a test yet |
| RN-8 | A save to a moved-away path within 60 s is refused (`gone`), even forced | not covered by a test yet |
| RN-9 | Retargeting keeps the editor state, selection and undo history of an open note (path compartment) | not covered by a test yet |
| RN-10 | An interrupted journal is offered at vault open; until undone or dismissed, mutating commands get `busy` | not covered by a test yet |
| RN-11 | Undo after a success restores the item's place and the rewritten notes byte for byte when they did not change since | not covered by a test yet |
| RN-12 | Cut and paste into the same folder does nothing; a taken name gives `exists` and nothing moves | not covered by a test yet |
| RN-13 | The mock answers the six commands with the same refusals and shapes, and emits `tree-updated` after a move | not covered by a test yet |

## H: editable title

### Behaviour

- A field above the first line of a Markdown note, so above its frontmatter, that scrolls with the note. It is not part of the note text and is never saved. Primary form: a CodeMirror block widget at position 0, before the first line, whose events the editor ignores. Fallback, if the real-app check shows lost keystrokes, a caret that jumps to the editor, or broken scroll restore: a fixed header above the editor in the pane, with the same behaviour. The run note says which form shipped.
- Value: the file name without its extension. Editable only for a loaded Markdown note of the open vault, listed in the tree, not read-only, not outside a vault, not in conflict, while no file operation runs. Otherwise shown as plain text, with the reason as a tooltip.
- While typing: the shared name rules, the path length, and the names of the other entries of the folder (case-insensitive, the note itself excluded so a case-only rename is possible). A refused name is marked and its reason is shown under the field.
- Enter: commits. Unchanged value: focus moves to the editor. Refused value: focus stays, reason shown.
- Focus leaving the field: commits only when focus moved elsewhere inside the window (`document.hasFocus()` true at that moment) and the value changed and is valid. A refused value is reverted with a toast. When the window itself loses focus, nothing is committed or reverted and the field keeps its value.
- Escape: reverts and returns focus to the editor.
- Commit: the rename sequence of G (`plan_move` in the note's folder with the new stem and the unchanged extension, preview only with warnings, `apply_plan`). The field is disabled meanwhile. Success: the field, the tab and the window title show the new name; after Enter, focus goes to the editor with its previous selection. Failure (`index_not_ready`, `exists`, `plan_stale`, cancel of the preview): the field shows the current name again and a toast says why.
- A rename by another path (tree, undo, an external program seen by the poller) updates the field when it is not being edited; while it is being edited, the edit is abandoned and the new name shown.
- Strings in the file-operations catalogues.

| # | Invariant | Enforced by |
|---|---|---|
| TI-1 | The title is never written into the note: a rename through the title changes the file name only (and links through G), the note bytes stay the same | not covered by a test yet |
| TI-2 | A rename starts only on Enter, or on a focus change inside the window, with a changed and valid value; never on window focus loss, Escape, or an unchanged value | not covered by a test yet |
| TI-3 | Validation while typing gives the same verdict as the backend for the shared cases, the path length and the folder's names | not covered by a test yet |
| TI-4 | The field is not editable for read-only notes, notes outside a vault or not in the tree, notes in conflict, and during a file operation | not covered by a test yet |
| TI-5 | Escape and any failure leave the file name unchanged and show the current name | not covered by a test yet |
| TI-6 | The extension is never edited or changed through the title | not covered by a test yet |
| TI-7 | The field does not change the positions of search results, tag and link navigation, or scroll restore | not covered by a test yet |

## Tests and gates

- Core (F): the rewrite cases above; a generated vault (`tools/gen-vault.py` or a test builder) where every link is resolved before and after random renames and moves (MV-2); fault injection at every step through `Hooks` (MV-8); fingerprint tests in `app/crates/rocksy-core/tests/no_unwanted_writes.rs`.
- UI (G, H): Vitest with the mock for the sequence (flush, plan, preview only with warnings, apply, retargeting), the forced retry case of RN-4, title commit rules (TI-2), name verdicts (TI-3).
- Real app: a synthetic vault copy, isolated instance; fingerprint of the whole vault before and after; rename of a note with backlinks, of a folder, a case-only rename, cut and paste, undo; a run note under `runs/`.
- Write review gate of `docs/handoffs/2026-11-25_night-run.md`, with the fault injection tests of MV-8 run before the review.
- Owner only: the Drive volume, Windows junctions, a large real vault (plan and reread times).

## Code

Existing: `app/crates/rocksy-core/src/tags/parse.rs`, `app/crates/rocksy-core/src/tags/links.rs`, `app/crates/rocksy-core/src/tags/graph.rs`, `app/crates/rocksy-core/src/tags/index.rs`, `app/crates/rocksy-core/src/atomic.rs`, `app/crates/rocksy-core/src/appdata.rs`, `app/src-tauri/src/main.rs`, `app/ui/src/app.ts`, `app/ui/src/docsync.ts`, `app/ui/src/editor/editor.ts`, `app/ui/src/resolve.ts`, `app/ui/src/mock/mock.ts`. To be created: app/crates/rocksy-core/src/moves/, app/ui/src/fileops.ts.
