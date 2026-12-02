# Spec: file operations in the tree

Status: normative
Last verified at: branch feat/lot-e, 2026-11-25, E1, E2 and E (core and UI tests on Linux; E2 refusals and creations, `runs/2026-11-25_0237_lot-e2-file-commands/`, and the menu of E, `runs/2026-11-25_0324_lot-e-tree-menu/`, in the real app on a synthetic vault on local NTFS; the core tests of fsops on local NTFS at E1). I (branch feat/lot-i, 2026-11-25): core, command, mock and interface, core and UI tests on Linux and a real-app scenario on a synthetic vault on local NTFS (`runs/2026-11-25_0516_lot-i-copy/`). the core part of J on branch feat/lot-j, 2026-11-25 (core tests on Linux; the fake-trash tests also on local NTFS; the Windows adapter compiled and linted, never executed), merged into feat/0.3-base without a new run. The commands and interface of J are not implemented (target 0.5.0)

## Scope

The vault writes started from the file tree: new note, new folder, show in the file explorer, copy path, copy and duplicate, move to the system trash, and the context menu that offers them. It also holds the rules shared with rename and move (`docs/specs/link-update.md`): names, guards, no-clobber primitives, error codes, flushing open documents, retargeting the interface, and the mock backend.

Rationale: `docs/decisions/0027-file-operations-in-the-vault.md` (which amends `docs/decisions/0003-vault-read-only-own-registry.md` and `docs/decisions/0012-markdown-only-saves-and-line-endings.md`) and `docs/decisions/0028-link-fidelity-and-rewrite-on-rename.md`. Input: `docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md` (sections 2, 5.2, 9).

E1 (core primitives and the UI name rules), E2 (the four commands), E (the tree menu, the name dialog and the actions that call them), G (rename, cut and paste with link rewrite: commands, shell, interface state in `app/ui/src/fileops.ts`, tree menu entries in `app/ui/src/moveactions.ts`, and with it the shared "Open documents" and "Retargeting" rules, using `DocSync.suspend` and `DocSync.resume` in `app/ui/src/docsync.ts` and the shell hooks of `app/src-tauri/src/main.rs`) and I (copy and duplicate: the command `copy_entry`, the entries of `app/ui/src/copyactions.ts`) are implemented; the core part of J (no command, no interface; not merged before the owner's Recycle Bin runs) is implemented too, the rest of J is not. Each lot adds the contract text given in its section to `app/CONTRACT.md`, in the same commit as its code. E2, the first lot with a vault write, replaced rule 2 of `AGENTS.md` with the text of ADR 0027.

## Lots

| Lot | Content | Depends on | Spec |
|---|---|---|---|
| E1 | Core primitives, no IPC: name rules, guards, exclusive create, no-replace rename, case-only rename, content hash, tombstones | this spec | here |
| E2 | IPC: `create_note`, `create_folder`, `reveal_path`, `copy_path` | E1 | here |
| E | Interface: context menu of the tree, name dialog, new note, new folder, reveal, copy path | E2 | here |
| F | Move engine in the core: plan, apply, journal, undo | E1, lot D | `docs/specs/link-update.md` |
| G | IPC and interface: rename, cut and paste, journal dialog | D, E, F | `docs/specs/link-update.md` |
| H | Editable title above the note | G | `docs/specs/link-update.md` |
| I | Copy and paste, duplicate | E (G for the clipboard) | here |
| J | Move to the system trash, with confirmation | E | here |

Keep each lot to what its section lists. A lot that finds its section wrong fixes this file in the same commit and says so in its report.

## Owner decisions applied

- Rename ships only with link rewrite (`docs/specs/link-update.md`).
- Delete goes to the system trash of the operating system: Windows first, behind a portable interface. There is never a fallback to permanent deletion.
- Operations apply to every visible item of the tree, files of any type and folders. `.obsidian/` and every entry whose name starts with `.` are untouchable.
- The content of a `.canvas` file is never written. A canvas can be moved, renamed, copied or trashed as a whole file.
- Cut, copy and paste use a clipboard internal to the app. Single selection, no drag and drop.
- No agent tests on Google Drive or with the real Recycle Bin: trash behaviour is tested with a fake (`docs/handoffs/2026-11-25_night-run.md`, rule 5).

## Common rules

### Where operations apply

- Only in the vault open in the tree (the backend's current vault, same string as `Tree.root`). A path in another registered vault, an explicitly opened file outside a vault, or anything else is refused with `protected`.
- Only on entries of the tree the backend listed itself: the backend's known tree must come from a listing, not from a snapshot (`fromSnapshot: false`), otherwise `index_not_ready`. A source must be an entry of that tree (exact relative path); a destination folder must be the vault root or a folder entry. The tree never lists dot entries or symbolic links (`app/crates/rocksy-core/src/tree.rs`), so this alone excludes them; the disk checks below are repeated anyway because the tree can be stale.
- One operation at a time, for the whole app: a second mutating command while one runs gets `busy`. While an interrupted journal exists (`docs/specs/link-update.md`, "Journal"), every mutating command of this spec and of the link-update spec gets `busy` until the journal is undone or dismissed. `reveal_path` and `copy_path` are not mutating. When the window is closed while an operation runs, the shell lets the operation end before the process exits: `quit` and the 5 s close guard wait for the operation lock (E2 adds this step to `docs/specs/shutdown.md`), so an interrupted journal comes only from a crash, a forced kill or a power loss. Since that wait has no time limit and the end of the event loop runs it on the main thread, an operation never waits for the main thread while it holds the lock (no `run_on_main_thread` round trip, no dialog), or closing would hang for good.
- Commands are the app's own (`#[tauri::command]` in `app/src-tauri/src/main.rs`, listed in `app/src-tauri/build.rs` and `app/src-tauri/capabilities/default.json`). No Tauri plugin permission is granted to the page: no fs plugin, no clipboard plugin, and the JavaScript API of the opener plugin stays ungranted (FA-14 of `docs/specs/file-access.md`).

### Names

One rule set, implemented twice (core, UI) and kept identical by a shared case file, `app/testdata/name_cases.json`, played by a core test and a Vitest test, the same way as `app/testdata/tags_list_cases.json`. Case format: `{ "name": string, "kind": "file" | "folder", "ok": boolean, "reason"?: string }`, where `reason` is one of the reason identifiers below.

The name checked is what the user types: for a file, the stem (name without its extension, see "Extensions"); for a folder, the whole name. Rules, checked in this order, first failure wins:

| Reason | Refused |
|---|---|
| `empty` | the empty string |
| `too_long` | more than 255 UTF-16 code units for the full name (stem plus extension) |
| `control` | any character U+0000 to U+001F or U+007F to U+009F |
| `forbidden_char` | any of `< > : " / \ \| ? *` |
| `link_char` | any of `# ^ [ ]` (they break wikilinks) |
| `leading_dot` | a first character `.` (hidden entries, `.obsidian`) |
| `edge_space` | a first or last character with the Unicode `White_Space` property (Rust `char::is_whitespace`; in the UI `/\p{White_Space}/u`, not `\s`, which also matches U+FEFF) |
| `trailing_dot` | a last character `.` |
| `reserved` | Windows reserved device names: `CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, `COM¹`, `COM²`, `COM³`, `LPT¹`, `LPT²`, `LPT³`, `CONIN$`, `CONOUT$`, compared without ASCII case on the part of the name before its first `.`, with trailing spaces removed |

No other normalisation: the name is used exactly as typed (no trimming, no Unicode normalisation, no case change). The rules do not depend on the platform: a vault must stay valid on Windows and in Obsidian whatever machine runs the test.

Path length (core and UI, outside the case file because it needs the vault root): the absolute path of every entry the operation creates or moves, written with the vault root as given in `Tree.root`, must be at most 259 UTF-16 code units, else `invalid_name` (reason `path_too_long` in the UI). For a folder rename, move or copy, the longest descendant path counts.

Sibling collision (outside the case file): a name is taken when an entry of the destination folder on disk, dot entries included, has the same name after Unicode lowercasing (`str::to_lowercase` in Rust, `toLowerCase()` in the UI), except the source itself in a case-only rename. The UI checks the tree while typing; the backend checks the disk, then relies on the no-clobber primitive, which is the last word (NTFS case folding differs from Unicode lowercasing for a few characters).

Cases the file must contain at least (kind `file` unless stated):

| Name | Expected |
|---|---|
| `Note` | ok |
| `Réunion 2026-11-25` | ok |
| `v1.2 notes` | ok |
| `a` | ok |
| `Note (brouillon)` | ok |
| `l'été` | ok |
| `emoji 🌿` | ok |
| `100%` | ok |
| `console` | ok |
| `COM10` | ok |
| `NULL` | ok |
| `con-notes` | ok |
| `` (empty) | `empty` |
| 256 times `a` | `too_long` |
| `a\tb` | `control` |
| `a\u007fb` | `control` |
| `a<b`, `a>b`, `a:b`, `a"b`, `a/b`, `a\b`, `a\|b`, `a?b`, `a*b` | `forbidden_char` |
| `a#b`, `a^b`, `a[b`, `a]b` | `link_char` |
| `.hidden` | `leading_dot` |
| `.obsidian` (folder) | `leading_dot` |
| ` lead` | `edge_space` |
| `trail ` | `edge_space` |
| `a ` | `edge_space` |
| `trail.` | `trailing_dot` |
| `...` | `leading_dot` |
| `CON`, `con`, `Nul`, `COM1`, `lpt9`, `COM0`, `COM¹`, `CONIN$` | `reserved` |
| `con.notes` | `reserved` |
| `CON .x` | `reserved` |
| `aux` (folder) | `reserved` |

The `too_long` case counts the `.md` extension for a note: the UI and the core append it before measuring.

### Extensions

- A new note is always `<stem>.md`.
- Rename and title edit never change an extension. The UI edits the stem only and shows the extension as fixed text; the backend refuses a new name whose extension differs from the old one, byte for byte, with `invalid_name`. The extension is the text after the last `.` of the name, when that dot is not the first character; a name without such a dot has no extension and keeps none.
- A folder name has no extension rule.

### Guards

Run by the backend on every source, destination folder and new path, after the access policy check of `app/crates/rocksy-core/src/access.rs` (`check_write`, origin page), and again right before each disk change:

1. The path is absolute, well formed, under the current vault. A source is never the vault root (`protected`).
2. No component of the path relative to the vault root is empty or starts with `.` once trailing dots and spaces are removed (the rule of `forbidden_reason` in `app/crates/rocksy-core/src/files.rs`); on Windows no component ends with a dot or a space or contains `:`; a verbatim path (`\\?\`) is refused (`protected`). On Windows also, no component looks like an 8.3 short name (`~` followed by a digit) unless it is spelled exactly as in the listed tree (`protected`). For such a component, "as listed" means: the relative path is exactly that of a tree entry, and the listing of its parent folder on disk still has that name (case aside), so a listed name that has since become the 8.3 alias of another entry is refused. The short-name part applies to existing components only: the name being created or given by a rename is checked by "Names" alone (so the interface and the backend agree on `draft~2`), and a new name that happens to be the short name of another entry is refused by the no-clobber primitive (`exists`).
3. Walk from the vault root to the item (the root itself, chosen by the user, may be a link), one component at a time, with `symlink_metadata`: no component, the item included, is a symbolic link, and on Windows no component is a junction or mount point (`FileType::is_symlink` of Rust's standard library covers name-surrogate reparse points, which are symbolic links, junctions and mount points; cloud placeholders are not refused by this rule) (`protected`).
4. When the vault root canonicalises, the item (or, for a path not yet created, its parent) canonicalises to the canonical root joined with the relative components, compared with the path keys of `app/crates/rocksy-core/src/paths.rs` (case folded on Windows). When canonicalisation fails (some virtual drives), rule 3 alone applies; this fallback is to be verified on the Drive volume by the owner.
5. A folder source contains no entry named `.obsidian` (any case, trailing dots and spaces removed) at any depth: a nested vault is never moved, copied or trashed (`protected`). The check walks the disk, dot folders included, with `symlink_metadata`, and never follows a symbolic link or a junction. For a copy or a trash, a symbolic link or junction found at any depth also refuses the whole operation (`protected`): what a shell delete or a later emptying of the Recycle Bin does behind a junction is not verified. A move keeps it (a rename moves the junction, not its target: spike, section 3). Other dot entries inside a folder move or go to the trash with it; copy skips them (see I).
6. A destination folder is never the source or inside it (`invalid_target`).
7. The result of a write stays a name that the rules above accept: no operation creates a dot entry, a reserved name, or a path in `.obsidian/`.

### No-clobber primitives (E1)

The existing `rename_with_retry` of `app/crates/rocksy-core/src/atomic.rs` replaces its destination: it is for atomic saves only and must not be used by file operations. E1 adds, in the core module `app/crates/rocksy-core/src/fsops/`. All refuse a relative path, and on Windows a destination name that contains `:` (a data stream):

- `create_file_new(path) -> Result<FileStamp>`: creates an empty file with exclusive creation (`OpenOptions::create_new`), fails with `exists` if anything is there. Never truncates.
- `create_dir_new(path) -> Result<()>`: `fs::create_dir` (not `create_dir_all`), fails with `exists` if anything is there. Missing parents are not created.
- `rename_no_replace(from, to) -> Result<()>`: Windows `MoveFileExW(from, to, 0)` (no `MOVEFILE_REPLACE_EXISTING`, no `MOVEFILE_COPY_ALLOWED`); Linux `renameat2(..., RENAME_NOREPLACE)` (dependency `libc` for Linux, `windows-sys` for Windows, both target-specific, both already in the dependency tree through `notify`). Any other platform, or a file system that refuses the flag (`EINVAL`), returns `io`: there is no fallback to a replacing rename, to copy then delete, or to link then unlink. An existing destination gives `exists` (Windows error 183, observed by the spike; error 5 is access denied or in use). A rename across volumes fails (`io`) and is never turned into a copy. The raw Windows call receives the guarded absolute path as is; the 259-unit path limit of "Names" keeps it within `MAX_PATH`, so no `\\?\` prefix is added (a verbatim path would also bypass the normalisation the guards rely on). `from` equal to `to` byte for byte is refused (`invalid_target`), by the guard and again by the primitive: `MoveFileExW` reports success for it. Transient Windows errors (sharing and lock violations, as `is_transient_rename_error`) are retried with the user-file budget of `atomic.rs` (about 2 s); a callback runs before every attempt, the first included, and can abort.
- `rename_case_only(from, to, before_attempt) -> Result<()>`: when the two names differ only after Unicode lowercasing and share the parent: one `rename_no_replace(from, to, before_attempt)` (the callback runs before every attempt of its retry loop, so the caller reruns the guards there, as for any rename), then a read of the parent folder. Success only when exactly one entry of the parent equals the new name ignoring case and it is spelled exactly as `to`. Otherwise (the volume ignored the case change, refused it with `exists`, or spelled it differently) the result is `io` ("this volume does not support a case-only rename") and the message gives the name the item has now; there is no second attempt and no intermediate name. Another failure of the rename (`not_found`, `io`) is returned as it is; paths that are not two spellings of one name in one folder give `invalid_target`. On local NTFS a rename with flags 0 changes the case of a file or a non-empty folder in one step (spike note runs/2026-11-25_0107_spike-fs/notes.md on branch feat/0.3-base, section 2); on Linux test file systems the new name is simply absent. Why not two steps through a temporary name: a hidden intermediate name (`.x`) is invisible to the tree, the watcher, the guards (dot component) and Obsidian, so a process stopped between the two steps would make the item vanish from both apps, and the longer name can exceed the 255-unit name limit; one step has no intermediate state. The Drive volume is an owner check: there, the expected bad outcome is a refusal, never a loss.
- `copy_file_new(from, to, before_rename) -> Result<FileStamp>` (used by I): copies the bytes to an atomic-save temporary file (`.<name>.<pid>-<n>.rocksy-tmp`, the pattern of `atomic.rs`) in the destination folder, syncs it, then `rename_no_replace(tmp, to, before_rename)`: the caller reruns the guards in the callback, since copying a large file can take long after its own last check; on any failure the temporary file is removed (the name part of the temporary name is shortened so that the temporary path stays within 259 units when the folder leaves room for it). A source that is a symbolic link or not a regular file is refused (`protected`). The source is opened read-only and never changed. Timestamps are not copied.
- `content_hash(bytes) -> ContentHash { len: u64, fnv: u64 }`: length plus `fnv1a64` of `app/crates/rocksy-core/src/paths.rs`. It detects changes, not attacks.
- `Tombstones`: paths moved away or trashed by the app in the last 60 s, compared with Windows path keys, bounded to 4096 entries (oldest dropped; `add_batch` records several paths each newer than the one before, so the caller puts the paths to keep longest, open documents, last: lot F, `tombstone_moved`), same structure as `OwnWrites` in `app/crates/rocksy-core/src/own_writes.rs`. `save_file` checks it: a save to a tombstoned path that does not exist on disk is refused with `conflict`, code `gone`, even without `expectedMtimeMs` (finding 8 of the handoff: a forced autosave retry must not recreate a moved or trashed file). A path that exists again (a note created there since) is saved normally. Only the exact paths added are remembered, not what lies below them: the caller adds every file it removed. A case-only rename adds no tombstone: on Windows the old and the new spelling have the same key, and the new path exists. Wired in by G and J.
- `validate_name(name, kind) -> Result<(), NameReason>` and `check_extension_kept(old, new)`.
- `VaultGuard`: built from the current vault root and the known tree; runs the guards above and returns checked paths (API below). Every command of E2, F, G, I and J goes through it.

### Error codes

New stable codes (ADR 0016: the interface reacts to `code`, never to `message`). Each lot adds the codes it returns to the `ErrorCode` enum of the core, the Errors table and the `ApiError` type of `app/CONTRACT.md`, the mock and `app/ui/src/types.ts`.

| `code` | `kind` | Cause | Added by |
|---|---|---|---|
| `invalid_name` | `invalid` | the name breaks a rule of "Names", the path is too long, or the extension would change | E2 |
| `exists` | `conflict` | an entry with this name (case-insensitive) is already in the destination folder | E2 |
| `protected` | `invalid` | vault root as a source, dot entry, `.obsidian` inside, symbolic link or junction, outside the open vault, not an entry of the listed tree | E2 |
| `invalid_target` | `invalid` | destination folder is the source or inside it, is not a folder, or the operation would change nothing | E2 |
| `busy` | `conflict` | another file operation is running, or an interrupted journal waits for a decision | E2 |
| `index_not_ready` | `conflict` | the tree comes from a snapshot, or (rename and move) the index is not reconciled | E2 |
| `plan_stale` | `conflict` | the plan expired, was replaced, or the vault changed since it was computed | G |
| `too_many` | `invalid` | the operation exceeds a size cap of this spec or of the link-update spec | G (in the core `ErrorCode` since F; also returned by `copy_entry`, I) |
| `trash_unavailable` | `io` | no system trash for this item: unsupported platform, volume without a recycle bin, or the shell would have deleted it permanently | J |

J's core adds `trash_unavailable` to the core `ErrorCode` enum; it reaches the contract with the commands.

Existing codes keep their meaning; `gone` is also returned by `save_file` for a tombstoned path (E1, wired by G and J).

### Open documents (flush and block)

Shared by every operation that moves, rewrites or trashes an existing file (F, G, H, J; not create, not copy). It lives in a new UI module (app/ui/src/fileops.ts, to be created by G, or by J if J merges first) with no DOM, tested with the mock:

1. Lock every Markdown editor of the vault (the lock compartment of `app/ui/src/editor/editor.ts`, as for a read-only document), so no keystroke lands during the operation.
2. For every open document of the vault: wait for the save in flight (`DocSync.settle`); if it is unsaved and not in conflict, save it normally (with its mtime check, never forced) and wait; then wait for the save in flight again and cancel its timer (`DocSync.cancelTimer`). This order matters: a finishing save can schedule a forced `io` retry (`app/ui/src/docsync.ts`, finding 8 of the handoff).
3. Suspend saving for those documents: `DocSync.save` and `scheduleAutosave` do nothing for a suspended document until it is resumed.
4. After the backend says which files the operation touches (`MovePlan.touched`, or the trashed item and its descendants), any open document among them that is still unsaved or in conflict aborts the operation before any disk change, with a message naming it.
5. When the operation ends, in success or failure: retarget (below), reload from disk the open documents whose files were rewritten (without the "reloaded" toast), restore each editor's own read-only state, resume saving. A document that holds unsaved text at that moment (opened or loaded during the operation, so never locked; or whose save failed before an undo, which has no step 4) is never replaced by that reload: it goes to the `external` conflict, so the user chooses between the disk and the text typed.

### Retargeting the interface and the shell

After a successful move or rename (G, H), and after a trash (J):

- Shell (`app/src-tauri/src/main.rs`): the entries of the watched open files (`watched`) of moved files are re-keyed to their new paths as soon as the move step succeeds (a hook of the apply, under the `watched` lock), not at the end of the operation: the poller reports a deletion after two missed polls (about 4 s), and rewriting many notes can take longer; old paths go to the tombstones at the same moment; the `watched` stamp of each rewritten open note is updated right after its write, so the poller reports no change for it; edited files are recorded as own writes and their new size and mtime update `watched`, as `save_file` does; a refresh with unknown changes is posted (one listing, then `tree-updated` and index reconciliation, `docs/specs/external-changes.md`). Moved notes are reread by that reconciliation (cost: one read per moved note; not measured on Drive). Notes rewritten by the operation are fed to the index from the text written, as `save_file` does, and are not reread.
- Interface (`app/ui/src/app.ts`, `app/ui/src/sidebar.ts`): open documents whose path is the source or under it get the new path and name (tab, title, editor path facet, see `docs/specs/link-update.md` RN-9); the session is queued (`set_session`); the expanded folders stored in `localStorage` (`rocksy.tree.<root>`) and those the sidebar holds in memory (`Sidebar.retargetPaths`) have the moved prefix replaced; the active-file highlight follows; the in-app clipboard drops or follows its entry; the quick switcher caches are rebuilt by the `tree-updated` that follows.
- After a trash: open documents under the trashed path are closed without a prompt (they were flushed at step 2); the clipboard drops the entry.

### Mock backend

`app/ui/src/mock/mock.ts` implements every new command of this spec on its in-memory vault, with the same refusals: shared name rules (it imports the UI module that plays the case file), `exists` with case-insensitive siblings, `protected` for dot components and the vault root, `invalid_target`, `busy` while an operation is in flight, `index_not_ready` when `control.indexReady` is false (it sets it to false itself between `open_vault` and the listing). It emits `tree-updated` after each change, as the real backend does through its listing, and until then refuses (`protected`) the new entry as a path of a command. It records `reveal_path` calls and the text of `copy_path` in `control` (no real clipboard, no process started). Its trash moves entries into `control.trash` and refuses with `trash_unavailable` when `control.trashUnavailable` is set. Each lot extends the mock with its own commands (the command surface check of `tools/check-consistency.py` requires it).

## E1: core primitives (no IPC)

Status: implemented. Content: the "Names", "Extensions", "Guards" and "No-clobber primitives" sections above, in the core, with their tests. No command, no UI, no change to `app/CONTRACT.md`. The UI half of the name rules (`app/ui/src/names.ts`: `validateName`, `extensionOf`) and the shared case file are part of E1, so later UI lots import them.

Core API (module `app/crates/rocksy-core/src/fsops/`, exported from `app/crates/rocksy-core/src/lib.rs`):

```rust
pub enum EntryKind { File, Folder }
pub enum NameReason { Empty, TooLong, Control, ForbiddenChar, LinkChar, LeadingDot, EdgeSpace, TrailingDot, Reserved }  // as_str(): the identifiers of "Names"
pub fn validate_name(name: &str, kind: EntryKind) -> std::result::Result<(), NameReason>;  // what the user types; a file counts ".md"
pub fn check_extension_kept(old_name: &str, new_name: &str) -> Result<()>;           // invalid_name
pub struct ContentHash { pub len: u64, pub fnv: u64 }
pub fn content_hash(bytes: &[u8]) -> ContentHash;
pub enum SourceUse { Move, Copy, Trash }
pub struct Checked { /* private; path(), rel(), kind(), is_root() */ }
pub struct Destination { pub path: PathBuf, pub case_only: bool }
pub struct VaultGuard { /* root, canonical root if any, known tree, path style */ }
impl VaultGuard {
    pub fn new(root: &str, tree: &Tree) -> Result<Self>;                              // index_not_ready if tree.from_snapshot or tree.root is another root
    pub fn entry(&self, abs: &str) -> Result<Checked>;                                // root or visible entry, for what changes nothing
    pub fn source(&self, abs: &str, usage: SourceUse) -> Result<Checked>;             // visible entry, not the root; a folder is walked (rule 5)
    pub fn folder(&self, abs: &str) -> Result<Checked>;                               // root or visible folder
    pub fn new_child(&self, parent: &Checked, name: &str, kind: EntryKind) -> Result<PathBuf>;  // name: stem (file, gets ".md") or folder name; rules, length, free
    pub fn destination(&self, source: &Checked, parent: &Checked, name: &str) -> Result<Destination>;  // rename, move, copy; name: full name
    pub fn recheck(&self, checked: &Checked) -> Result<()>;                           // guards again, right before a disk change
    pub fn root(&self) -> &str;                                                       // as in Tree.root (added by F)
}
pub fn create_file_new(path: &Path) -> Result<FileStamp>;
pub fn create_dir_new(path: &Path) -> Result<()>;
pub fn rename_no_replace(from: &Path, to: &Path, before_attempt: &mut dyn FnMut() -> Result<()>) -> Result<()>;
pub fn rename_case_only(from: &Path, to: &Path, before_attempt: &mut dyn FnMut() -> Result<()>) -> Result<()>;
pub fn copy_file_new(from: &Path, to: &Path, before_rename: &mut dyn FnMut() -> Result<()>) -> Result<FileStamp>;
pub struct Tombstones { /* new(), with_limits(ttl, capacity), add(path), add_at, add_batch(paths), add_batch_at, contains(path), contains_at, len, is_empty */ }
```

- `Checked.path` is built from `Tree.root` and the listed relative path, never copied from the caller. A method that takes a `Checked` runs the disk guards again and refuses (`protected`) one that is not an entry of this guard's tree under this root.
- `destination` covers what `new_child` cannot: the extension (files), rules 6, "nothing would change" for a move (`invalid_target`), the longest descendant (`SourceUse::Move`: every descendant, dot entries included; `SourceUse::Copy`: those the copy takes), the sibling collision, and `case_only` (a move in the same folder to a name equal ignoring case: the caller uses `rename_case_only`). Its `parent` must come from `folder`. A `Trash` source has no destination (`invalid_target`).
- The name rules apply to the name a result gets, also when it does not change: moving or copying an entry whose existing name breaks a rule of "Names" (created by another program) is refused with `invalid_name`. A full file name is checked twice, stem then whole name, so that an extension cannot bring in a forbidden character, a trailing dot or a trailing space.
- A listed entry that is gone from disk, or is no longer of the listed kind, gives kind `not_found`.

The error codes these functions return (`invalid_name`, `exists`, `protected`, `invalid_target`, `index_not_ready`) are added to the core `ErrorCode` enum by E1 but only reach the contract with E2. The retry loop of `rename_no_replace` takes replaceable operations, as `RenameOps` does in `atomic.rs`, so transient errors are tested on Linux.

| # | Invariant | Enforced by |
|---|---|---|
| E1-1 | `validate_name` and the UI rule give the expected result and reason for every case of the shared case file | `shared_name_cases` in `app/crates/rocksy-core/src/fsops/names.rs`; `app/ui/tests/names.test.ts` |
| E1-2 | `create_file_new` and `create_dir_new` never truncate, replace or merge into an existing file or folder (`exists`), and never create a missing parent | `app/crates/rocksy-core/tests/fsops.rs` (`creation_never_truncates_replaces_or_merges`, race test, dangling link on Unix) |
| E1-3 | `rename_no_replace` never replaces an existing destination (file or folder, any case on a case-insensitive file system), never copies, and leaves both paths unchanged on failure | `app/crates/rocksy-core/tests/fsops.rs` (`rename_never_replaces_and_leaves_both_sides_on_failure`, race test, `a_rename_across_volumes_fails_and_copies_nothing` on Linux when /dev/shm is another volume); the any-case part runs only on a case-insensitive volume (Windows run); across volumes on Windows: not covered by a test |
| E1-4 | `rename_no_replace` retries transient errors within the user-file budget, runs its callback before every attempt, and stops at the first permanent error | unit tests of `app/crates/rocksy-core/src/fsops/ops.rs` |
| E1-5 | A case-only rename ends with exactly one entry, under the new case, same content, and never goes through an intermediate name; when the volume does not apply the new case (simulated by replaceable operations) the result is `io` and the item keeps a visible name | unit tests of `app/crates/rocksy-core/src/fsops/ops.rs`; `case_only_rename_on_disk`, `a_case_twin_is_never_the_target` (Linux) and `the_guards_run_again_inside_every_primitive_that_moves_an_entry` in `app/crates/rocksy-core/tests/fsops.rs` |
| E1-6 | `copy_file_new` leaves the source byte-identical, never replaces an existing destination, and leaves no temporary file after a failure | `copy_adds_one_identical_file_and_nothing_else`, `a_copy_into_a_vanished_folder_leaves_nothing`, `the_guards_run_again_inside_every_primitive_that_moves_an_entry` and the race test in `app/crates/rocksy-core/tests/fsops.rs`; failure and late destination: unit tests of `app/crates/rocksy-core/src/fsops/ops.rs` |
| E1-7 | `VaultGuard` refuses the vault root as a source, every dot component, a symbolic link at any depth, a path outside the vault, a path that is not an entry of the listed tree, a tree from a snapshot, a folder that holds `.obsidian` at any depth (also inside a dot folder), a folder that holds a symbolic link at any depth when the operation is a copy or a trash, and a destination inside the source | `app/crates/rocksy-core/tests/fsops.rs` (`guard_*`, `a_forged_tree_cannot_list_a_way_out`, `links_are_refused_wherever_they_are`, `a_folder_holding_a_vault_configuration_is_never_a_source`, `an_unreadable_subfolder_refuses_a_folder_source`, `destinations_stay_free_contained_and_outside_the_source`, `an_existing_bad_name_is_renamed_or_trashed_not_carried`); unit tests of `app/crates/rocksy-core/src/fsops/guard.rs`; junctions and 8.3 names: the `cfg(windows)` run only; a canonical path that leads elsewhere with no link on the way: only through `a_linked_vault_root_works` |
| E1-8 | `VaultGuard` refuses a new path longer than 259 UTF-16 units, including the longest descendant of a folder | `new_paths_stay_within_259_utf16_units`, `the_longest_descendant_counts_for_a_folder` in `app/crates/rocksy-core/tests/fsops.rs` |
| E1-9 | `Tombstones` expire after 60 s, are bounded (a batch drops its first paths before its last ones), and match Windows path keys whatever the case or separator | unit tests of `app/crates/rocksy-core/src/fsops/tombstones.rs` |
| E1-10 | Nothing in E1 is reachable from the page (no command added) | `tools/check-consistency.py` (command surface unchanged) |

The link tests of `app/crates/rocksy-core/tests/fsops.rs` use symbolic links on Unix and junctions (`mklink /J`) on Windows. The Windows tests exist but are run by hand (cross-compiled test executable, `docs/status.md`): nothing runs them automatically. File symbolic links on Windows and the Drive volume are not covered by a test (owner check).

What the guard cannot close: another process may change the disk between the last check and the change itself (for instance a folder swapped for a junction); the primitives still never replace.

## E2: IPC create, reveal, copy path

### Commands

| Command | Arguments | Return | Errors |
|---|---|---|---|
| `create_note` | `parent`, `name` | `CreatedEntry` | `invalid_name`, `exists`, `protected`, `invalid_target` (the parent is a file), `busy`, `index_not_ready`; kind `not_found` when the parent is gone |
| `create_folder` | `parent`, `name` | `CreatedEntry` | same as `create_note` |
| `reveal_path` | `path` | `void` | `protected`, `index_not_ready`, `not_found`, `io` (the explorer could not be asked) |
| `copy_path` | `path`, `relative` | `void` | `protected`, `index_not_ready`, `invalid_target` (relative path of the vault root), `not_found`, `io` (clipboard unavailable) |

Status: implemented. Logic in the core (`create_entry`, `reveal_target`, `clipboard_text`, `OperationLock`, in `app/crates/rocksy-core/src/fsops/`), played with the mock on the shared cases of `app/testdata/file_command_cases.json`.

- Order of the checks: the lock (`busy`, writing commands only), a vault open (`protected`), the access policy (`check_write` for the parent and the new path of a creation, `check_read` for `reveal_path` and `copy_path`; every refusal of the policy is `protected`), a listed tree (`index_not_ready`), the guards, the name.
- `reveal_path` and `copy_path` follow "Where operations apply" too: `index_not_ready` while the tree comes from a snapshot.
- Until the listing that follows a creation, the new entry is not in the tree the guards know: a command that names it (a note in the folder just created) gets `protected`. The interface waits for `tree-updated`.
- The listing posted after a creation never reuses the listing `open_vault` made, also when the shell merges it with the opening pass.
- `create_note`: `parent` is the vault root or a visible folder; `name` is the stem; creates `<parent>/<name>.md`, empty, with `create_file_new`. Records an own write with `created: true` (the listing that follows adds it to the tree), posts a refresh. The index learns the note from that listing (an empty note costs one read).
- `create_folder`: same, with `create_dir_new`.
- `reveal_path`: the vault root or a visible entry; opens the system file explorer with the item selected, through the Rust function `tauri_plugin_opener::reveal_item_in_dir` (opener plugin 2.7, already a dependency), called from the shell. The page gets no opener permission. The result of the explorer process is not awaited.
- `copy_path`: writes to the system clipboard either the absolute path (`relative: false`, native separators, as built from `Tree.root`) or the vault-relative path (`relative: true`, `/` separators, as in `TreeEntry.path`) of the vault root or a visible entry. The page never supplies the text: a compromised page cannot fill the clipboard with arbitrary content. Clipboard write in the shell with the `arboard` crate (3.x, cross-platform); if it does not cross-compile with `tools/build-win.sh`, the Win32 clipboard functions through `windows-sys` instead. The page never reads the clipboard.

### Contract text added (E2)

`app/CONTRACT.md` holds the text below, with the additions of the list above (`index_not_ready` and `protected` for the four commands, the wait at closing).

Commands table:

```markdown
| `create_note` | `parent`, `name` | `CreatedEntry`: creates the empty note `<parent>/<name>.md` in the open vault (`parent`: the vault root or a visible folder; `name`: without extension). Never replaces anything: `exists` if the name is taken (case-insensitive). See "File operations" |
| `create_folder` | `parent`, `name` | `CreatedEntry`: creates the folder `<parent>/<name>` in the open vault, same rules as `create_note` |
| `reveal_path` | `path` | `void`: shows the vault root or a visible entry of the open vault in the system file explorer |
| `copy_path` | `path`, `relative` | `void`: writes the absolute path (`relative: false`) or the vault-relative path with `/` (`relative: true`) of the vault root or a visible entry of the open vault to the system clipboard. The page never supplies the text |
```

Hard rules, replacing the first two bullets:

```markdown
- Never write into `.obsidian/`, into the content of a `.canvas`, or next to a file outside a vault. Writes into a vault: `save_file` on a `.md` or `.markdown` (atomic: temporary file in the same folder + rename; the temporary file starts with `.`, ends with `.rocksy-tmp` and is deleted on failure), and the file operations of the open vault (see "File operations"). Nothing in a vault is ever deleted permanently: a delete moves the item to the system trash, or is refused.
- Only exception to the previous point: when a vault is opened (`open_vault`), Rocksy may delete its own orphaned atomic-write temporary files (name starting with `.` and ending with `.rocksy-tmp`), older than one hour, in the visible folders of the vault.
```

New section, after "File access":

```markdown
## File operations

Rules shared by `create_note`, `create_folder` and the file operations added later; details and invariants in `docs/specs/tree-operations.md` and `docs/specs/link-update.md`.

- Only in the vault open in the tree, only on the vault root or entries of the tree the backend listed (not a snapshot: `index_not_ready`). Never on the vault root as a source, a dot entry, an entry that holds `.obsidian`, a symbolic link or a junction (`protected`).
- Names follow one rule set shared by the core and the interface (`docs/specs/tree-operations.md`, "Names"); a broken rule gives `invalid_name`. Extensions never change.
- Nothing is ever replaced: an existing name (case-insensitive) gives `exists`. A move is a rename on the same volume, never a copy followed by a delete.
- One operation at a time (`busy`).
```

What the page cannot do, new bullet:

```markdown
- `create_note`, `create_folder` and the other file operations act only on the visible entries of the open vault and never widen a right; `reveal_path` and `copy_path` only show or copy the path of such an entry, the page never supplies the clipboard text.
```

Types:

```ts
type CreatedEntry = { path: string };   // absolute path of the new note or folder
```

Errors table: rows for `invalid_name`, `exists`, `protected`, `invalid_target`, `busy`, `index_not_ready` as in "Error codes"; `ApiError.code` gets the same values.

| # | Invariant | Enforced by |
|---|---|---|
| E2-1 | `create_note` and `create_folder` create exactly one entry, empty, and change nothing else in the vault (fingerprint) | `create_note_adds_one_empty_note_and_nothing_else`, `create_folder_adds_one_empty_folder_and_nothing_else` (`app/crates/rocksy-core/tests/no_unwanted_writes.rs`); `shared_file_command_cases` (`app/crates/rocksy-core/tests/file_commands.rs`); real app: `app/ui/tools/app/e2-files.json` |
| E2-2 | They never replace an existing entry, whatever its case (`exists`) | `shared_file_command_cases`, `an_entry_created_since_the_listing_is_never_replaced`; E1-2 for the primitives |
| E2-3 | Every refusal of "Guards" and "Names" reaches the page with its stable code, and the mock refuses the same cases with the same codes | `shared_file_command_cases` and `app/ui/tests/filecommands.test.ts` (shared cases); `only_the_vault_open_in_the_tree_is_reached`, `a_tree_that_was_not_listed_refuses_every_command`, `an_entry_gone_since_the_listing_is_not_found`, `a_link_put_where_a_listed_folder_was_is_refused` (core, Unix), `error_and_payload_json_shapes`. The codes through the real IPC: scenario `e2-files`. The mock does not simulate links or 8.3 names |
| E2-4 | `create_note` always produces a `.md` file; the stem is used exactly as received | `shared_file_command_cases` (a stem that ends in `.md` gives `.md.md`), the same cases on the mock |
| E2-5 | `reveal_path` and `copy_path` accept only the vault root or a visible entry of the open vault and write nothing in the vault | `shared_file_command_cases`, `reveal_path_writes_nothing`, `copy_path_writes_nothing`; refusals in the real app: scenario `e2-files`. The call to the file explorer: not covered by a test (owner check) |
| E2-6 | `copy_path` writes exactly the absolute or vault-relative path of the entry, never text from the page | `shared_file_command_cases` (the text the core returns), the same cases on the mock. The clipboard write of the shell: not covered by a test (owner check) |
| E2-7 | A second mutating command while one runs gets `busy` | unit tests of `app/crates/rocksy-core/src/fsops/oplock.rs`; mock: `answers busy while a creation runs, and not for reveal and copy`. That the shell holds the lock around both creations: not covered by a test (code review) |
| E2-8 | No plugin permission is added to `app/src-tauri/capabilities/default.json`; the command surface is identical in the six places | `tools/check-consistency.py` for the surface; the permission list not covered by a test; real app: the plugin commands of the opener are refused (scenario `e2-files`) |
| E2-9 | A created note appears in the tree through the listing that follows (`tree-updated`) and in the index after its reconciliation | `a_created_entry_reaches_the_tree_and_the_index_through_the_listing`; real app: scenario `e2-files`. The merge with the opening pass in the shell: not covered by a test |

## E: interface, context menu

Status: implemented.

### Menu

- Opened by a right click on a tree row, or on the empty area below the rows or the vault name above them (the vault root). Single selection: it acts on the row clicked, which is highlighted while the menu is open. The row clicked is the entry shown under the pointer, also when a listing arrived since the last render (the rows not yet redrawn): the menu then acts on that entry if the new tree still lists it, and opens nothing if not. The browser's own menu is not shown on the tree, nor on the vault name; the filter field keeps it. A context menu event that is not a right click (menu key, `Shift+F10`) opens nothing. No menu while the tree shown is not the one of the current vault.
- An application element (not a native menu), escaped text only, positioned at the pointer and kept inside the window. Closes on Escape, a click outside, a scroll of the tree, the window losing focus, a vault change, and a `tree-updated` that no longer lists its entry; also when the focus moves elsewhere (a picker, a search field) and when another tab of the side panel is shown. Up and Down move between items (wrapping), Enter runs one; focus returns to the tree row afterwards (to the vault name when opened from it, to the tree when the row is gone), except after a click outside or a move of the focus, which keeps it. No new application shortcut is added; the keys of the menu and of the name dialog appear in the shortcut list (KS-3 of `docs/specs/keyboard-shortcuts.md`).
- Items are registered by each lot in the registry of `app/ui/src/contextmenu.ts`, so G, I and J add items without editing E's code paths: a module of the lot returns its entries (`id`, `order`, `label`, the kinds of target `on`, an optional `visible`, `run`), as `app/ui/src/treeactions.ts` (E), `app/ui/src/moveactions.ts` (G) and `app/ui/src/copyactions.ts` (I) do, and the sidebar adds them to the registry. The `order` values follow the table below, with gaps (New note 10, New folder 20, Copy path 80, Copy relative path 90, Show in the file explorer 100; Cut to Duplicate go between 30 and 70: Cut 30, Paste 50 and Rename 60 are used by G, Copy 40 and Duplicate 70 by I; Move to trash after 100). An item of a lot not merged is absent, not disabled, and so is Paste while the clipboard holds nothing to paste.

| Item (French label) | Root | Folder | File | Lot |
|---|---|---|---|---|
| Nouvelle note | yes | yes (inside) | no | E |
| Nouveau dossier | yes | yes (inside) | no | E |
| Couper | no | yes | yes | G |
| Copier | no | yes | yes | I |
| Coller | yes | yes (inside) | yes (into its folder) | G (cut), I (copy) |
| Renommer | no | yes | yes | G |
| Dupliquer | no | yes | yes | I |
| Copier le chemin | yes | yes | yes | E |
| Copier le chemin relatif | no | yes | yes | E |
| Afficher dans l'Explorateur | yes | yes | yes | E |
| Mettre à la corbeille | no | yes | yes | J |

Labels and every message come from the file-operations catalogues (app/ui/src/i18n/, one French and one English file for the feature, created empty by lot A; `docs/specs/i18n.md`). The English labels are New note, New folder, Cut, Copy, Paste, Rename, Duplicate, Copy path, Copy relative path, Show in file explorer, Move to trash.

### Name dialog

One application dialog with a text field (`askName` in `app/ui/src/dialog.ts`), used by new note, new folder and rename (G). It opens with the field selected. It validates while typing with the shared rules, the path length and the sibling names of the tree (`app/ui/src/newname.ts`), shows the reason under the field and disables OK ("Créer", "Create") while the name is refused. It checks again before sending, since the tree may have changed since the last keystroke. A name the backend refused with `exists` is not sent again until the field changes. Enter confirms (not the Enter that ends an input method composition), Escape cancels, Tab goes through the field and the buttons; while the command runs, nothing can be cancelled or sent twice. For a file it edits the stem and shows the extension beside the field.

### Actions of E

- New note: dialog prefilled with "Sans titre" (English "Untitled"), or the first free "Sans titre 1", "Sans titre 2"… of that folder; on OK `create_note`, then, once a listing holds the note (`tree-updated`), the tree reveals it and it opens in the focused pane.
- New folder: dialog prefilled with "Nouveau dossier" ("New folder") or the first free numbered variant; on OK `create_folder`, then, once a listing holds it, the parent is expanded and the folder revealed.
- Reveal after a creation: the "files" tab is shown, the tree filter is cleared (so that the new entry can be shown without changing the folder state during a filter, TF-5), the folders above the entry are expanded and the list scrolls to it.
- If no listing holds the entry after 15 s, a note is opened anyway (reading it needs no listing) and nothing is revealed. If the vault changes meanwhile, nothing more happens. A dialog whose vault is no longer open sends nothing.
- Copy path, copy relative path: `copy_path`, then a short toast.
- Show in the file explorer: `reveal_path`, without a toast.
- An error is shown as a toast chosen on its `code`, then its `kind` and the operation (`io` and unknown errors keep the backend `message` as detail); `exists` keeps the dialog open with its reason; any other error closes it.

| # | Invariant | Enforced by |
|---|---|---|
| EU-1 | The menu acts on the row clicked only, offers exactly the items of the table for its kind of row, and only those of merged lots | `offers exactly the items of the table for each kind of row, in its order, and none of a lot not merged`; the tests of `menu on the tree (EU-1, EU-4)` (`app/ui/tests/treemenu.test.ts`); scenarios `treemenu` and `e-treemenu` |
| EU-2 | The name dialog accepts and refuses exactly what the shared rules, the path length and the tree siblings say, and never sends a refused name | `new names against the tree (EU-2)`, `name dialog (EU-2, EU-3)`, `never sends a refused name` (`app/ui/tests/treemenu.test.ts`). The shared names are those of E1-1; the equality with the core on path length and Unicode lowercasing is not covered by a shared test |
| EU-3 | Names are escaped in the menu, the dialog and every message | `writes every text as text, never as markup (EU-3)` (text properties and a source check, `app/ui/tests/treemenu.test.ts`). Names are not shown by the menu; messages go to the status bar as text |
| EU-4 | The menu closes on Escape, click outside, scroll, focus loss, vault change, and when its entry leaves the tree; nothing runs after it is closed | the `closes on …` tests and `menu on the tree (EU-1, EU-4)` (`app/ui/tests/treemenu.test.ts`; the calls of the application on a vault change by a source check); scenarios `treemenu` and `e-treemenu`. A real loss of focus of the window: not covered by a test (the browser scenario sends the event) |
| EU-5 | A created note opens and is revealed in the tree; a created folder is revealed | `actions of the menu (EU-2, EU-5)`, `reveals a created entry` (`app/ui/tests/treemenu.test.ts`); scenarios `treemenu` and `e-treemenu` |
| EU-6 | Every string comes from the file-operations catalogues (I18N-10) | see I18N-10 in `docs/specs/i18n.md` |

Tests: Vitest with the mock (`app/ui/tests/treemenu.test.ts`: menu model, menu element, dialog validation, create flows); browser scenario `app/ui/tools/scenarios/treemenu.json`; real-app scenario `app/ui/tools/app/e-treemenu.json` on a synthetic vault (fingerprint before and after: only the created entries differ), where the clipboard and file explorer calls are replaced in the page.

## I: copy and paste, duplicate

Status: implemented (core `app/crates/rocksy-core/src/fsops/copy.rs`, command `copy_entry`, mock, interface `app/ui/src/copyactions.ts`).

### Command

| Command | Arguments | Return | Errors |
|---|---|---|---|
| `copy_entry` | `source`, `destParent`, `name` | `CopyResult` | `invalid_name`, `exists`, `protected`, `invalid_target`, `busy`, `index_not_ready`, `too_many`, `not_found`, `io` |

- `source`: a visible file or folder; `destParent`: the vault root or a visible folder, not the source nor inside it; `name`: the full name of the copy (for a file, stem plus the unchanged extension: `check_extension_kept` against the source name).
- A file is copied with `copy_file_new`. A folder: `create_dir_new` for the top folder, then, depth first, `create_dir_new` for each subfolder and `copy_file_new` for each file. Dot entries inside the folder are skipped and counted; a symbolic link or junction anywhere inside refuses the whole copy before anything is created (`protected`). Cap: 10 000 entries and 2 GiB in total, checked before anything is created (`too_many`).
- No journal and no undo: a copy only adds entries. A failure stops the copy; what was already copied stays, and `CopyResult.complete` is false. Nothing is ever deleted to clean up, except the atomic-save temporary file of the file being copied.
- Error or partial result: an error means that nothing was created (so `exists` reaches the interface as an error, for a file and for the top folder). Once an entry was created, the command succeeds with `complete: false` and `error`.
- A folder copy takes what is on disk when it starts, entries created since the listing included. The whole content is listed first (dot folders are not entered); what appears afterwards is not copied, and what disappears afterwards stops the copy (`not_found`).
- Caps: the entries counted are those the copy creates, the top folder included; skipped dot entries do not count. The byte cap also applies to a single file. It is checked again before each file (a file may have grown): going over it then stops the copy (`too_many`).
- Refused before anything is created, for an entry inside the folder: a `.obsidian` (`protected`), a symbolic link or junction (`protected`), something that is neither a file nor a folder (`protected`), a name that is not valid Unicode, a reserved name, a character Windows forbids or a control character, a trailing dot or white space, more than 255 units (`invalid_name`): the copy would not create that very entry, or rule 7 forbids it. A name with `#`, `^`, `[`, `]` or a leading space is copied as it is. A new path over 259 units is `invalid_name`.
- On Windows only, a file is copied only into a folder whose path is at most 226 UTF-16 units (259 minus the separator and the longest temporary name), `invalid_name` before anything is created: the final rename of `copy_file_new` refuses a longer temporary path, even when the destination fits.
- Guards run again before each change, for a file inside the callback before every attempt of the final rename. The top entry: source (rule 5 included for a folder) and destination folder. An entry inside a folder: the destination folder, then rules 2 to 4 on the source entry and on the folder that receives it; rule 5 is not repeated for each entry (it reads the whole source).
- A file whose size or modification time changed while it was read is not published (`io`).
- Not copied: timestamps (E1), alternate data streams, file attributes and permissions.
- Copied notes are not rewritten: a relative Markdown link in a copy placed in another folder may stop resolving, as in Obsidian.
- A copy whose name already exists elsewhere in the vault can take over links that resolve by name (shortest path first, `docs/decisions/0009-link-resolution-obsidian-style.md`). Not detected in this version; stated in `docs/status.md` and `release/README.md`.

### Core API

```rust
pub const MAX_COPY_ENTRIES: usize = 10_000;
pub const MAX_COPY_BYTES: u64 = 2 << 30;
pub struct CopyResult { pub path: String, pub files: u32, pub folders: u32, pub skipped: u32, pub complete: bool, pub error: Option<ApiError> }
pub fn copy_entry(vault: OpenVault<'_>, source: &str, dest_parent: &str, name: &str) -> Result<CopyResult>;
pub fn run_copy(ops: &OperationLock, ops_dir: &Path, vault: OpenVault<'_>, source: &str, dest_parent: &str, name: &str, refresh: &mut dyn FnMut(&str)) -> Result<CopyResult>;
pub fn free_copy_name<'a>(name: &str, kind: EntryKind, siblings: impl IntoIterator<Item = &'a str>, keep_if_free: bool) -> String;
```

The command runs `run_copy`: it takes the `OperationLock` around `copy_entry` and, like every mutating command, answers `busy` while an interrupted move journal exists ("Where operations apply"; `copy_entry` itself checks neither), then posts a refresh with unknown changes after any copy that created something, a partial one included, never after a refusal. It runs on a command thread, never waits for the main thread (a close waits for it, however long), and takes neither the save lock nor the reconciliation gate of the move service: saves go on during a long copy (a source saved meanwhile is not published, see above), and a reconciliation that runs meanwhile only sees part of the copy until the refresh that follows. No own write is recorded. Order of the checks in `copy_entry`: a vault open, `check_write` for the destination folder, a listed tree, `check_read` for the source, the guards of the source and of the destination folder, the name (rules, extension, target, length, free), `check_write` for the new path, then the content of a folder (caps, names and lengths inside). `free_copy_name` is the numbering rule below, for reference and tests: no command calls it, the interface chooses the name it sends with its twin `freeCopyName` (`app/ui/src/newname.ts`); both play `app/testdata/copy_name_cases.json`.

### Interface

- Copier puts `{ mode: "copy", path }` in the in-app clipboard (shared with Couper of G; cleared when the vault changes; it follows a rename or move of its entry). A copied entry is not marked in the tree.
- Coller with a copy: `copy_entry(source, target folder, name)`, where the name is the source name if free in the target folder, otherwise the first free "<stem> 1", "<stem> 2"… (extension kept; for a folder, "<name> 1"…), computed from the tree; on `exists` the next number is tried (the names refused count as taken, since the tree may not show them yet), at most 20 more times, then a message. Any other error stops at once with its message (`invalid_name` with the backend message as detail). The clipboard keeps the entry (several pastes are possible).
- Dupliquer: the same in the source's own folder, always numbered.
- Copy and duplicate flush no open document and retarget nothing ("Open documents"): the copy holds what is on disk, so text typed and not yet saved is not in it.
- Nothing is sent while a rename, move or undo of this window runs, for a source or a target folder that left the tree, or from a menu of a vault no longer open.
- After success the copy is revealed in the tree once a listing holds it (as a creation: nothing more after 15 s or if the vault changed); a duplicated note is not opened. An incomplete copy shows a dialog with the number of entries copied (files and folders), the reason chosen on the error code, and that what was copied stays; the partial copy is then revealed too.

### Contract text added (I)

`app/CONTRACT.md` holds the text below, with a paragraph on `copy_entry` in "File operations".

```markdown
| `copy_entry` | `source`, `destParent`, `name` | `CopyResult`: copies a visible file or folder of the open vault into the vault root or a visible folder, under `name` (extension unchanged). Never replaces anything (`exists`); dot entries inside a folder are skipped; a link or junction inside refuses the copy (`protected`); at most 10 000 entries and 2 GiB (`too_many`). Notes are copied as they are, links are not rewritten |
```

```ts
type CopyResult = {
  path: string;          // absolute path of the copy
  files: number;         // files copied
  folders: number;       // folders created, the top one included
  skipped: number;       // dot entries not copied
  complete: boolean;     // false: the copy stopped on an error, what was copied stays
  error?: ApiError;      // why it stopped, when complete is false
};
```

| # | Invariant | Enforced by |
|---|---|---|
| CP-1 | A copy leaves every source file byte-identical and changes nothing outside the new entries (fingerprint) | `a_file_of_any_kind_is_copied_byte_for_byte`, `a_folder_is_copied_whole_without_its_dot_entries`, `a_folder_is_duplicated_in_place_and_copied_to_the_root` (`app/crates/rocksy-core/tests/copy_entry.rs`); `copy_entry_adds_only_the_copy` (`app/crates/rocksy-core/tests/no_unwanted_writes.rs`) |
| CP-2 | A copy never replaces or merges into an existing entry, at the top or inside | `nothing_that_exists_is_replaced_or_merged`, `a_duplicate_takes_the_next_free_number_and_retries_on_exists` (`app/crates/rocksy-core/tests/copy_entry.rs`); entries appearing during the copy: `an_entry_that_appears_inside_the_copy_is_never_replaced_or_merged`, `a_top_name_taken_just_before_creates_nothing` (unit tests of `app/crates/rocksy-core/src/fsops/copy.rs`) |
| CP-3 | Dot entries are never copied; a link or junction inside a folder refuses the copy before anything is created | `a_folder_is_copied_whole_without_its_dot_entries`, `a_link_anywhere_inside_refuses_the_copy_before_anything_is_created`, `a_link_is_neither_a_source_nor_a_destination`, `a_nested_vault_refuses_the_copy`, `file_links_and_special_files_refuse_the_copy` (Unix) (`app/crates/rocksy-core/tests/copy_entry.rs`); junctions: the Windows run only |
| CP-4 | The caps are checked before anything is created | `more_than_10000_entries_create_nothing`, `more_than_2_gib_create_nothing` (Unix, sparse files) (`app/crates/rocksy-core/tests/copy_entry.rs`); `the_caps_are_checked_before_anything_is_created`, `a_file_grown_after_the_count_stops_the_copy_at_the_cap` (unit tests of `app/crates/rocksy-core/src/fsops/copy.rs`) |
| CP-5 | A failed copy leaves no temporary file and deletes nothing it copied | `a_failure_stops_the_copy_and_deletes_nothing` (unit test); an unreadable file: `an_unreadable_file_stops_the_copy_and_what_was_copied_stays` (Unix), `a_locked_file_stops_the_copy_and_what_was_copied_stays` (Windows). A full disk: not covered by a test (simulated in E1-6) |
| CP-6 | A copy never writes into the content of a note or a canvas (the copy is byte-identical to its source) | `a_file_of_any_kind_is_copied_byte_for_byte` (canvas, BOM and CRLF note, Latin-1, binary); `a_source_changed_during_its_copy_is_not_published` (unit test). A change that keeps size and modification time: not detected |
| CP-7 | Paste and duplicate choose a free name from the tree and retry on `exists`, at most 20 times | `gives the result of the core for every shared case`, `tries the next number on \`exists\`, at most 20 times` and the other tests of `copy, paste and duplicate against the mock` (`app/ui/tests/copy.test.ts`); the numbering rule in the core: `copy_names_are_the_first_free_number` (unit test), `shared_copy_name_cases` (`app/crates/rocksy-core/tests/copy_entry.rs`) |
| CP-8 | The command holds the operation lock, answers `busy` while a journal is interrupted, and asks for a refresh after any copy that created something, never after a refusal | `the_command_holds_the_operation_lock_and_asks_for_a_refresh`, `a_partial_copy_asks_for_a_refresh` (Unix) (`app/crates/rocksy-core/tests/copy_entry.rs`), `an_interrupted_journal_makes_every_mutating_command_busy_until_undone_or_dismissed` (`app/crates/rocksy-core/tests/move_commands.rs`). The shell wiring (`send_refresh`, command thread): not covered by a test (real-app scenario `i-copy`) |
| CP-9 | An incomplete copy is told to the user with the count and the reason; a duplicate is revealed and not opened; the clipboard keeps a copied entry | `shows a dialog for an incomplete copy, with the count and the reason, and reveals what was copied`, `duplicates a note under a numbered name, reveals it and does not open it`, `pastes a copied entry under its own name where it is free, numbered otherwise, and keeps the clipboard` (`app/ui/tests/copy.test.ts`); the incomplete dialog in the real app: not covered by a test |

The other refusals of this section are covered by `only_visible_entries_of_the_open_vault_are_copied_into_it`, `names_extensions_and_targets_are_checked`, `an_entry_gone_since_the_listing_is_not_found`, `new_paths_stay_within_259_units_or_nothing_is_created`, `a_folder_too_deep_for_the_temporary_file_is_refused_on_windows_only`, `a_name_inside_that_cannot_be_created_as_it_is_refuses_the_copy` (Unix) in `app/crates/rocksy-core/tests/copy_entry.rs`, and the guards run again before each change by `the_guards_run_again_before_every_change` (unit test).

## J: move to the system trash

Status: core implemented, not merged. The commands, their contract text, the shell and the interface are not implemented.

### Commands

| Command | Arguments | Return | Errors |
|---|---|---|---|
| `delete_info` | `path` | `DeleteInfo` | `protected`, `index_not_ready`, `not_found`, `io` |
| `trash_entry` | `path` | `void` | `protected`, `busy`, `index_not_ready`, `trash_unavailable`, `not_found`, `io` |

- `delete_info`: for the confirmation dialog. Counts files and folders under the item from the known tree, and the links from notes outside the item that resolve to the item or to an entry under it (`null` when the index is not reconciled, see `docs/specs/link-update.md` "Index reconciled"). Reads no file.
- `trash_entry`: guards, then moves the item to the system trash through the `Trash` interface; then the retargeting of "Retargeting" (tombstones, `watched`, refresh). Links to the item are not rewritten: they become unresolved.
- Core of both (module `app/crates/rocksy-core/src/fsops/`, implemented):
  - `delete_info(vault, path, index)` runs the guards of a trash source (a folder is walked, so what `trash_entry` would refuse as `protected` is refused here too) and counts from the listed tree. The shell passes `index` only when it is reconciled; `backlinks` is also `null` for an index that is reconciling or holds another vault.
  - `trash_entry(vault, path, trash, tombstones, is_open) -> Trashed` (`path`, `is_dir`, `files`): access policy, guards, names under the item, length limit of step 1, guards again, `Trash::trash`, then a look at the disk. Every file no longer at its place is added to `tombstones`, whatever the answer, those `is_open` answers for last. The disk overrides the answer: success only with the item gone; "done" with the item in place is `trash_unavailable`; "done" with part of it left, and `trash_unavailable` with something gone, are the "may have been deleted permanently" error.
  - On any error the shell must still list the vault again: something may have left. The shell holds the `OperationLock`.

### Trash interface

In the core (module app/crates/rocksy-core/src/fsops/, J):

```rust
pub trait Trash: Send + Sync {
    /// Moves `path` (file or folder) to the system trash. Never deletes permanently:
    /// when the item cannot be recycled, returns `trash_unavailable` and leaves it in place.
    fn trash(&self, path: &Path) -> Result<()>;
}
pub struct FakeTrash { /* moves into a folder outside the vault with rename_no_replace, can be told to refuse; compiled for tests only, never selected by the app */ }
#[cfg(windows)] pub struct WindowsTrash;   // not compiled into test builds
pub struct NoTrash;   // every other platform: always trash_unavailable
pub fn system_trash() -> Box<dyn Trash>;   // WindowsTrash on Windows, else NoTrash
```

"Tests only" means unit tests or the `test-trash` feature of the crate, which its own dev-dependency enables and the app never does. Such a build leaves the Windows adapter out altogether, so no test executable can ask the shell to delete anything; linting the adapter therefore needs `cargo clippy` for Windows without `--all-targets`.

Windows implementation, all of these, in this order (reference: the adapter of the spike kit, tools/spike-fs/src/win/trash.rs on branch feat/0.3-base, and its note, section "Recycle Bin"):

1. Guards first (section "Guards", including rule 5 for a folder). A plain absolute path, without the `\\?\` prefix, for `SHCreateItemFromParsingName`. Only a path of the form `X:\...` (no network share, no drive root, no component ending in a dot or a space or holding `: * ? " < > |`), and an item whose own path and every path below it are at most 259 UTF-16 units; anything else is `trash_unavailable` with nothing asked from the shell (`trash_entry` applies the length limit on every platform).
2. One item per operation, on a dedicated thread initialised as a single-threaded apartment (`CoInitializeEx` with `COINIT_APARTMENTTHREADED`): Microsoft documents that `IFileOperation` "can only be applied in a single-threaded apartment (STA) situation". Tauri command threads are not such a thread. COM failures are returned as errors, never a panic.
3. `SHQueryRecycleBinW` on the root of the item's volume; a failure gives `trash_unavailable`, nothing done. This is a cheap early refusal only: Microsoft documents it as returning the size and item count of a drive's Recycle Bin, and its success proves nothing about a given deletion.
4. `IFileOperation::SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOFX_EARLYFAILURE | FOF_NOERRORUI | FOF_SILENT | FOF_NOCONFIRMATION)`, one `DeleteItem`, a progress sink attached with `Advise` before `DeleteItem`; if `Advise` fails, nothing is performed (`trash_unavailable`). No `FOF_WANTNUKEWARNING` (it asks a question the user could answer "yes"); `FOF_NOCONFIRMATION` answers "Yes to All" to any dialog, which is why steps 5 and 6 exist.
5. In the sink, `PreDeleteItem` returns `E_ABORT` unless its flags contain `TSF_DELETE_RECYCLE_IF_POSSIBLE` (0x80). Microsoft documents that an error from `PreDeleteItem` cancels "the delete operation and all subsequent operations pending", that the flags are `TRANSFER_SOURCE_FLAGS`, and describes the flag only as "Recycle on file delete, if possible". It does not document that the shell clears the flag for an item it is going to destroy, and it documents for `PostDeleteItem` that "some values can be set or changed during the delete operation". So this veto stops the cases the shell announces, and is not a proof.
6. Outcome, computed by a pure function of the sink events and of the disk check, so that it is tested on Linux. Success only when all of this holds: `PerformOperations` succeeded; `GetAnyOperationsAborted` answered false; `PreDeleteItem` was called for the item (compared with `IShellItem::Compare`) and no call was vetoed; there is at least one `PostDeleteItem` and every one reported success with a non-null `psiNewlyCreated` (Microsoft: "the deleted item, now in the Recycle Bin. If the item was fully deleted, this value is NULL"); and the item is gone from its path. The disk check compares with the names read under the item before the operation.
   - Item still in place, with everything it held: `trash_unavailable`.
   - A folder partly gone, `PreDeleteItem` called for it and no success with a null new item: `io`, the message says that part of it went to the Recycle Bin and the rest is in place.
   - Anything else (item gone without the proof, folder partly gone with a sign of destruction or without `PreDeleteItem`, disk unable to answer): `io` with a distinct message saying the item may have been deleted permanently and must be looked for in the Recycle Bin. Never a success.

   After a `PostDeleteItem` that reports success with a null new item, the sink returns `E_ABORT` and vetoes whatever follows. A failure of the adapter thread after `PerformOperations` was called is judged by the same function; before it, nothing was performed (`trash_unavailable`). The two `io` messages have no `code`: the interface cannot tell them apart from another `io` error and must show the message.

The `trash` crate (5.x) is not used: its Windows code deletes with `FOF_NO_UI | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING`, ignores the flags in `PreDeleteItem` and reports a null new item as success (spike note, section "Recycle Bin").

Residual risk, not removable by code: Rocksy never calls a permanent delete, but the shell call of step 4 can still destroy an item if the shell announced a recycle and then could not do it; step 6 only reports it afterwards. This mechanism was never executed: agents never send a file to the real Recycle Bin. Therefore J is implemented and reviewed on its branch, but merged only after the owner ran the spike kit with `--trash` (runs A and B of the spike note, including the run with the Recycle Bin of `C:` disabled) and got the expected results. On the Drive volume, a refusal (`trash_unavailable`) is the expected outcome (the volume probably has no Windows Recycle Bin): J may then be unusable on the real vault until a Drive-specific way is specified.

### Interface

- Mettre à la corbeille: `delete_info`, then an application dialog (never `window.confirm`): title "Mettre « name » à la corbeille ?"; for a folder, the number of files and folders; the number of links that will stop working, or a line saying it is unknown while the index is updating; buttons Annuler (default, Escape) and Mettre à la corbeille (danger). Always asked, no "do not ask again".
- On confirm: flush and block (section "Open documents") for the open documents under the item, then `trash_entry`. On success: retargeting (tabs closed, clipboard cleared if it held the item), toast. On `trash_unavailable`: dialog saying the item stays in place and that Rocksy never deletes permanently.

### Contract text to add (J)

```markdown
| `delete_info` | `path` | `DeleteInfo`: what the confirmation of a move to the trash shows, for a visible entry of the open vault; reads no file |
| `trash_entry` | `path` | `void`: moves a visible file or folder of the open vault to the system trash. Never deletes permanently: `trash_unavailable` when the item cannot be recycled (unsupported platform, volume without a recycle bin), the item then stays in place |
```

```ts
type DeleteInfo = {
  isDir: boolean;
  files: number;               // files in the item (1 for a file)
  folders: number;             // folders under a folder, itself excluded
  backlinks: number | null;    // links from notes outside the item that resolve to it or under it; null while the index is not reconciled
};
```

Hard rules: no change beyond the E2 text (it already says nothing is deleted permanently). Errors: the `trash_unavailable` row.

| # | Invariant | Enforced by |
|---|---|---|
| TR-1 | No code path of `trash_entry` deletes permanently: there is no call to `remove_file`, `remove_dir`, `remove_dir_all` or a shell delete without the recycle guard on a vault item | `no_source_of_a_delete_holds_a_permanent_deletion` (`app/crates/rocksy-core/tests/trash.rs`: source scan of `delete.rs` and the `trash` module, one shell `DeleteItem`); what the shell does with that call: owner check |
| TR-2 | When the trash is unavailable or refuses the item, the item is left in place, byte-identical, and `trash_unavailable` is returned | `an_unavailable_trash_leaves_the_item_byte_identical` (`app/crates/rocksy-core/tests/trash.rs`); unit tests of `app/crates/rocksy-core/src/fsops/trash/mod.rs`; Windows adapter: owner check |
| TR-3 | Only the confirmed item leaves the vault; nothing else changes (fingerprint with `FakeTrash`) | `trash_entry_takes_the_confirmed_item_out_of_the_vault_and_nothing_else` (`app/crates/rocksy-core/tests/no_unwanted_writes.rs`); `a_trashed_file_or_folder_leaves_whole_and_is_tombstoned` (`app/crates/rocksy-core/tests/trash.rs`) |
| TR-4 | The confirmation is always shown, names the item, and gives the link count or says it is unknown | the counts: `delete_info_counts_the_listed_item_and_the_links_into_it` (`app/crates/rocksy-core/tests/trash.rs`); the dialog: not covered by a test yet |
| TR-5 | Open documents under the item are flushed before, and closed after a success; an unsaved one aborts the operation before any disk change | not covered by a test yet |
| TR-6 | A save to a trashed path within 60 s is refused (`gone`), even forced | the tombstones recorded: `a_trashed_file_or_folder_leaves_whole_and_is_tombstoned`, `open_documents_keep_their_tombstone_longest`, `the_disk_has_the_last_word_over_the_answer_of_the_trash` (`app/crates/rocksy-core/tests/trash.rs`); the refusal by `save_file`: not wired on this branch, not covered by a test yet |
| TR-7 | The vault root, dot entries, folders holding `.obsidian`, folders holding a symbolic link or junction at any depth, and links are refused (`protected`) | `protected_items_never_reach_the_trash`, `links_and_folders_holding_links_never_reach_the_trash` (`app/crates/rocksy-core/tests/trash.rs`; junctions on the Windows run) |
| TR-8 | The outcome function of the Windows adapter returns success only for the complete proof of step 6, `trash_unavailable` for an item in place, and the distinct "may have been deleted permanently" error for an item gone without proof (Linux test of the pure function) | unit tests of `app/crates/rocksy-core/src/fsops/trash/outcome.rs` (`no_other_report_is_ever_a_success` plays every combination of the report); `the_disk_has_the_last_word_over_the_answer_of_the_trash` (`app/crates/rocksy-core/tests/trash.rs`) |
| TR-9 | The Windows adapter runs `IFileOperation` on a dedicated STA thread, sets exactly the flags of step 4, and performs nothing when `Advise` fails | `the_windows_adapter_is_built_as_specified` (`app/crates/rocksy-core/tests/trash.rs`: source check only); behaviour: not covered by a test (code review, owner check) |

## Tests and gates

- Core: unit tests next to the primitives, an integration test file per lot under `app/crates/rocksy-core/tests/`, and fingerprint tests in `app/crates/rocksy-core/tests/no_unwanted_writes.rs` (only the planned entries change).
- UI: Vitest with the mock (`app/ui/tests/`), the shared name cases, the flush-and-block sequence (including a forced `io` retry pending when the operation starts).
- Real app: a synthetic vault copy, isolated instance, fingerprint of the whole vault before and after each scenario; `app/ui/tools/app/a5-integrity.json` and `app/ui/tools/app/a5-security.json` extended (refusals of dot entries, root, links, paths outside the vault).
- Write review gate of `docs/handoffs/2026-11-25_night-run.md` for E2, I, J.
- Owner only: Windows junctions, the real Recycle Bin, the Drive volume, the system clipboard and the file explorer.

## Code

I (core): `app/crates/rocksy-core/src/fsops/copy.rs`. E2: `app/crates/rocksy-core/src/fsops/commands.rs`, `app/crates/rocksy-core/src/fsops/oplock.rs`, `app/testdata/file_command_cases.json`. Existing: `app/crates/rocksy-core/src/atomic.rs`, `app/crates/rocksy-core/src/files.rs`, `app/crates/rocksy-core/src/access.rs`, `app/crates/rocksy-core/src/paths.rs`, `app/crates/rocksy-core/src/own_writes.rs`, `app/crates/rocksy-core/src/tree.rs`, `app/src-tauri/src/main.rs`, `app/ui/src/app.ts`, `app/ui/src/docsync.ts`, `app/ui/src/sidebar.ts`, `app/ui/src/dialog.ts`, `app/ui/src/editor/editor.ts`, `app/ui/src/mock/mock.ts`. E1: `app/crates/rocksy-core/src/fsops/`, `app/testdata/name_cases.json`, `app/ui/src/names.ts`. E: `app/ui/src/contextmenu.ts`, `app/ui/src/treeactions.ts`, `app/ui/src/newname.ts`. J (core): `app/crates/rocksy-core/src/fsops/delete.rs`, `app/crates/rocksy-core/src/fsops/trash/`. To be created: app/ui/src/fileops.ts.
