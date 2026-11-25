# ADR 0027: File operations in the vault, system trash only

Status: accepted
Date: 2026-11-25

## Context

After acceptance testing of 0.2.1 the owner asked for a context menu in the file tree (new note, new folder, rename, move, copy, delete, reveal, copy path) and for an editable note title that renames the file (`docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md`, items 1 and 5.1). Until now the only write Rocksy makes in a vault is `save_file` on a Markdown file, and the only deletion is that of its own orphaned temporary files. The vault is the owner's real data, synced by Google Drive, and must stay usable in Obsidian. The code has no primitive that refuses to replace an existing entry (`rename_with_retry` in `app/crates/rocksy-core/src/atomic.rs` replaces its destination), and a pending forced autosave retry could recreate a moved or deleted file (`app/ui/src/docsync.ts`). Owner decisions of 2026-11-25: rename ships only with link rewrite; delete goes to the system trash of the operating system, Windows first, behind a portable interface, never with a permanent-delete fallback; operations apply to every visible item; `.obsidian/` and dot entries are untouchable; the content of a `.canvas` is never rewritten; cut, copy and paste use a clipboard internal to the app; single selection.

## Decision

Rocksy may change a vault through these operations, and no others:

1. `save_file` on a `.md` or `.markdown` file, unchanged (`docs/specs/saving.md`).
2. Creating an empty note (`.md`) or an empty folder.
3. Renaming or moving a file or folder, with the rewrite of the links that point to it (ADR 0028), as a rename on the same volume, journaled outside the vault, undoable.
4. Copying a file or folder (byte-identical copies, links not rewritten).
5. Moving a file or folder to the system trash.
6. At `open_vault`, deleting its own orphaned atomic-write temporary files older than one hour, unchanged.

Rules for 2 to 5:

- Only in the vault open in the tree, only on the vault root (as a destination) and on entries of the tree the backend listed. Never on a dot entry (`.obsidian/` included), on a folder that holds `.obsidian` at any depth, on a symbolic link or a junction, or on the vault root as a source.
- Never replace or merge into an existing entry; never turn a move into a copy and a delete. Names follow one rule set shared by the core and the interface, valid on Windows and in Obsidian. Extensions never change through rename.
- Never delete permanently. A delete goes to the system trash through a `Trash` interface of the core; on Windows the implementation vetoes any item the shell does not announce as recycled and reports, as an error and never as a success, an item that left without proof it reached the Recycle Bin; every other platform answers "trash unavailable" until it has its own implementation. When the trash is unavailable the item stays in place and the user is told.
- The content of a `.canvas` and of any non-Markdown file is never written; such files can be moved, renamed, copied or trashed as whole files. Content writes are limited to `save_file`, the link rewrite of ADR 0028 in Markdown notes, the bytes of a copy, and the undo of a link rewrite.
- Every operation is an app-owned command checked by the backend (access policy, then a vault guard). No Tauri plugin permission is granted to the page for this work: no fs or clipboard plugin, no JavaScript API of the opener plugin (`reveal_path` calls its Rust function from the shell; `copy_path` writes a path the backend computes, never text from the page).
- One operation at a time. Open documents concerned are saved and their saving suspended before the operation, and the backend refuses for 60 s a save to a path it moved away or trashed.
- Derived data of these operations (journal, backups of rewritten notes) lives in the local application data folder (ADR 0010), never in the vault, and is purged with the vault.

What the page gains: it can now ask for recoverable but visible changes to the files of the open vault (create, rename, move, copy, trash), never for a permanent deletion, never for a write outside the open vault or into `.obsidian/`, and it obtains no new read or write right on any path.

Amended sentences of accepted ADRs (those ADRs are not edited; this ADR prevails where they differ):

- `docs/decisions/0003-vault-read-only-own-registry.md`, Decision: "The only write Rocksy makes in a vault is `save_file` on a `.md` or `.markdown` (atomic: temporary file in the same folder, then rename)." now reads: the writes Rocksy makes in a vault are `save_file` on a `.md` or `.markdown` and the file operations of this ADR. "The one deletion allowed is Rocksy's own orphaned temporary files older than one hour, at `open_vault`." now reads: the only permanent deletions allowed are that one and the removal of an atomic-write temporary file the app has just created when its write fails (saves, link rewrites, copies); every other removal is a move to the system trash. The title of ADR 0003 ("The vault is read-only") no longer describes the rule; its registry, no-conversion and own-data decisions stand. Its consequence "Any feature that writes in a vault (note creation, link update on rename, tag rename) needs its own spec and tests first" is applied, not amended: `docs/specs/tree-operations.md` and `docs/specs/link-update.md` are those specs; tag rename still has none.
- `docs/decisions/0012-markdown-only-saves-and-line-endings.md`, Decision: "`.obsidian/` and `.canvas` stay forbidden also through links or Windows short names." now applies to content writes: `.obsidian/` stays untouchable for every operation; a `.canvas` file may be moved, renamed, copied or trashed as a whole, its content is never written. "`save_file` accepts only `.md` and `.markdown`" is unchanged.
- `docs/decisions/0011-page-access-policy-and-csp.md` is not amended: the capability still lists only the app's own commands and event listen and unlisten, and no command widens a right. `docs/decisions/0015-own-saves-and-shared-listing.md` is not amended: a file operation posts a normal refresh, it never uses the own-save skip. `docs/decisions/0020-functional-scope-v1.md` ("Canvas is read-only in v1") is not amended: moving a canvas file does not edit it.
- Rule 2 of `AGENTS.md` is replaced, by the first lot that merges a vault write (E2), with: "2. The app writes in a vault only through `save_file` on a `.md` or `.markdown` file and through the file operations of `docs/specs/tree-operations.md` and `docs/specs/link-update.md` (create, rename and move with link rewrite, copy, move to the system trash). Never in `.obsidian/` or another dot entry, never into the content of a `.canvas`, never a permanent deletion (exceptions: the app's own atomic-write temporary files). Derived data (indexes, snapshots, file operation journals) lives in the app data folders, never in the vault. See `docs/specs/saving.md`, `docs/specs/file-access.md` and `docs/decisions/0027-file-operations-in-the-vault.md`."

## Consequences

- New core primitives (no-replace rename, exclusive create, one-step case-only rename checked by reading the folder, vault guard, tombstones, trash interface), new commands and stable error codes; the contract text is given in the two specs and added by each implementing lot.
- `app/crates/rocksy-core/tests/no_unwanted_writes.rs` gains a fingerprint test per operation: only the planned entries change.
- Delete is merged only if a review shows no code path of Rocksy can delete permanently, and only after the owner ran the spike kit with `--trash` on `C:` (including with its Recycle Bin disabled) and on the Drive volume: Microsoft does not document that the shell withholds the recycle flag from an item it is going to destroy, so the Windows veto is a safeguard, not a proof. The real Recycle Bin, Windows junctions and the Google Drive volume are not tested by agents; they are owner checks listed in `docs/status.md`. On a volume without a recycle bin (possibly the Drive volume), delete is refused.
- Creating, copying or deleting a file can change the target of a link that resolves by name (shortest path first, ADR 0009); this is not detected in this version and is stated in `docs/status.md` and `release/README.md`.
- Recovery from an interrupted rename or move is a rollback (undo, idempotent); there is no resume.
- A compromised page can now trash, move or copy visible files of the open vault. Trash and move are recoverable (system trash, journal and undo); a permanent loss needs the user to empty the trash.

## Sources

Owner decisions of 2026-11-25 (`docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md`, section 2; brief of the night run, `docs/handoffs/2026-11-25_night-run.md`); findings 6 to 9 of the same handoff; `docs/specs/tree-operations.md`; `docs/specs/link-update.md`; spike of lot P, runs/2026-11-25_0107_spike-fs/notes.md on branch feat/0.3-base (local NTFS: no-replace rename, one-step case-only rename, junctions); Microsoft Learn pages of `IFileOperation`, `IFileOperation::SetOperationFlags`, `IFileOperationProgressSink::PreDeleteItem` and `PostDeleteItem`, `TRANSFER_SOURCE_FLAGS` and `SHQueryRecycleBinW`, read on 2026-11-25 (independent review of gate G2).
