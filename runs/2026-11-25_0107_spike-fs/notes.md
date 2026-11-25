# Spike: file operations on Windows (lot P) - 2026-11-25

Kit: `tools/spike-fs/` (standalone console program, outside the app workspace). It answers the questions of lot 0 in `docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md`.

## Conditions

- Microsoft Windows [version 10.0.26200.9711]. Local NTFS volume `C:`, work folder under `%USERPROFILE%\rocksy-test\wt-lot-p\`. Drive cache state: not applicable (nothing on Google Drive).
- Exe: 695808 bytes, sha256 `8330431dc350da932113ae36b61be7dbaa91934545d442afe642eff5bbc5804a`.
- Run **without** `--trash`: no deletion call was made and nothing was sent to the Recycle Bin. The whole Recycle Bin code is compiled and **has never been executed**.
- Full output: `runs/2026-11-25_0107_spike-fs/local-c-report.txt` (user folder replaced by `%USERPROFILE%`; system messages are in French).

## What the program does

It creates `rocksy-spike-fs-<ms>-<pid>` inside the folder given as argument, works only there, and never deletes or cleans up anything (except the two items it creates for the `--trash` test). It refuses a missing folder, any folder inside a vault (an ancestor holds `.obsidian`), and a subfolder that exists and is not empty. `--name rocksy-spike-fs-<suffix>` chooses the subfolder name (used to try the refusal). Exit code: 0 no FAIL, 1 at least one FAIL, 2 refused to run.

## Local results (C:, NTFS): 22 PASS, 0 FAIL

### 1. `MoveFileExW` with flags 0

| Case | Result |
|---|---|
| File or folder to a free name | moved, content kept |
| Destination exists: file onto file, onto empty folder, onto full folder; folder onto file, empty folder, full folder | refused, Win32 error 183, both sides untouched |
| Destination exists with another case (`a.md` onto `B.MD`, `a.md` onto `Target.MD`) | refused, error 183, untouched |
| Folder into its own subfolder | refused, error 87 |
| Destination parent missing | refused, error 3, parent not created |
| File onto itself (identical path) | succeeds, nothing changes |
| File opened by another handle that shares deletion (Rust `File::open`) | moved |
| Folder containing an open file | refused, error 5 (access denied) |
| Contrast: `std::fs::rename` onto an existing file | succeeds and **replaces** the destination |

### 2. Case-only rename

A single `MoveFileExW` with flags 0 changes the case of a file, a file with accented capitals, an extension and a non-empty folder; the directory listing shows the new case. No temporary name is needed on this volume. Lookup ignores case.

### 3. Reparse points

| Entry | Reparse flag | Tag | Rust `file_type().is_symlink()` |
|---|---|---|---|
| Ordinary file, empty file, folder, hard link | no | none | false |
| Junction (`mklink /J`) | yes (attributes 0x410) | mount point | true |
| File reached **through** the junction | **no** | none | false |
| Symbolic links (file and folder) | not tested: creation refused, error 1314 | - | - |

Renaming a junction moves the link and leaves the target. `canonicalize` on a path through the junction resolves to the target.

Refusals checked on the same exe: non-empty subfolder, vault root and subfolder of a vault, invalid `--name`, missing folder, no argument: all exit 2.

## Recommendation for the core adapters

### Rename and move

- `MoveFileExW` with flags 0 (no `MOVEFILE_REPLACE_EXISTING`, no `MOVEFILE_COPY_ALLOWED`). Never `std::fs::rename` for user file operations. Do not rely on an `exists()` check first: it races, and on a case-insensitive volume it would block a case-only rename.
- Map error 183 to "destination exists" and error 5 to "in use or access denied" (both observed). Mapping 80 and 32 the same way is precaution: neither was observed. A same-path rename must be rejected or ignored by the caller.
- A raw API call needs the verbatim `\\?\` form for long paths (not tried by this spike; `std` does that conversion itself, a direct call does not).

### Junction and symlink guard

Test **every component** between the vault root and the target with `symlink_metadata` (attribute `FILE_ATTRIBUTE_REPARSE_POINT`), not only the last one: a file behind a junction carries no flag. The choice between "refuse any reparse point" and "refuse name surrogates only" (junction, symlink) depends on what Drive flags: see the open question below.

### Recycle Bin: own `IFileOperation` adapter, not the `trash` crate

`trash` 5.4.0 (latest on crates.io on this date, source read) does **not** guarantee the absence of permanent deletion:

| Evidence | Meaning |
|---|---|
| `src/windows.rs:331`: flags are `FOF_NO_UI \| FOF_ALLOWUNDO \| FOF_WANTNUKEWARNING`; no `FOFX_RECYCLEONDELETE` | `FOF_NO_UI` includes `FOF_NOCONFIRMATION` ("Yes to All"); Microsoft documents that `FOF_WANTNUKEWARNING` "partially overrides" it and sends a warning. What happens to that warning under `FOF_NO_UI` is left to the shell |
| `src/windows.rs:184-186`: `PreDeleteItem` returns `Ok(())` and ignores its flags | no veto before a permanent deletion |
| `src/windows.rs:187-196` and `105-110`: `PostDeleteItem` ignores the new item and records failures only | a successful permanent deletion (null new item) is reported as `Ok` |
| `src/windows.rs:326`: the entry point is crate-private and takes no sink | the guard cannot be added from outside |

Also: `src/windows.rs:583-585` panics if COM initialisation fails; `src/lib.rs:327-331` canonicalizes the parent, so a junction in the path is followed silently. Line 69 of `src/windows.rs` names `COPYENGINE_E_RECYCLE_FORCE_NUKE` only to word an error. This is a statement about guarantees: no permanent deletion by the crate was reproduced.

Microsoft documentation used (read on this date):

- `PreDeleteItem`: "In the case of an error value, the delete operation and all subsequent operations pending from the call to IFileOperation are canceled."
- `PostDeleteItem`, `psiNewlyCreated`: the deleted item in the Recycle Bin; "If the item was fully deleted, this value is NULL."
- `FOFX_RECYCLEONDELETE` (Windows 8): "send it to the Recycle Bin rather than permanently deleting it."

Adapter shape (reference: `tools/spike-fs/src/win/trash.rs`):

1. A trait in the core with a fake for tests; the Windows implementation behind `cfg(windows)`; other systems return "unsupported". No code path from it to `remove_file` or `remove_dir_all`.
2. Path guards first (inside the vault, not the root, not `.obsidian`, reparse check on every component). Plain absolute path for `SHCreateItemFromParsingName` (no `\\?\` prefix).
3. One item per operation, on a dedicated STA thread; COM errors returned, never a panic.
4. Flags `FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOFX_EARLYFAILURE | FOF_NOERRORUI | FOF_SILENT | FOF_NOCONFIRMATION`.
5. `Advise` the sink before queuing; if it fails, do not perform.
6. `PreDeleteItem`: return `E_ABORT` unless `dwFlags` holds `TSF_DELETE_RECYCLE_IF_POSSIBLE`.
7. Success only if `PerformOperations` succeeded, nothing aborted, `PreDeleteItem` was called, every `PostDeleteItem` succeeded with a non-null new item, and the path is gone. Item still there: "recycle bin unavailable". Item gone without that proof: a distinct, loud error.

Residual risk: the flag says "if possible". If the shell announced a recycle and then destroyed the item, step 7 would only report it afterwards. Only the owner runs below can show how the real volumes behave. Lot J should not ship before runs A and B give the expected result.

## Procedure for the owner

Use a new, empty, throwaway folder, **outside any vault**. The program only touches the subfolder it creates.

### Build (WSL, repository root)

```bash
export PATH=$HOME/.cargo/bin:$HOME/rocksy-toolchain/llvm-mingw/bin:$PATH
export CARGO_TARGET_DIR=~/.cache/rocksy-target/wt-lot-p
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
(cd tools/spike-fs && cargo build --release --target x86_64-pc-windows-gnullvm)
cp $CARGO_TARGET_DIR/x86_64-pc-windows-gnullvm/release/spike-fs.exe /mnt/c/Users/<you>/rocksy-test/wt-lot-p/
```

### A. Google Drive (PowerShell)

Create an empty folder `G:\Mon Drive\RocksySpikeTest` first.

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$exe = "$env:USERPROFILE\rocksy-test\wt-lot-p\spike-fs.exe"
& $exe "G:\Mon Drive\RocksySpikeTest" | Tee-Object "$env:USERPROFILE\rocksy-test\wt-lot-p\drive-no-trash.txt"
# Read the report, then:
& $exe "G:\Mon Drive\RocksySpikeTest" --trash | Tee-Object "$env:USERPROFILE\rocksy-test\wt-lot-p\drive-trash.txt"
```

Note whether Drive streams or mirrors files. Some PASS lines may become FAIL on Drive: that is a result, keep the report.

### B. Local disk, including the refusal case

```powershell
New-Item -ItemType Directory "$env:USERPROFILE\rocksy-test\wt-lot-p\target" -Force
& $exe "$env:USERPROFILE\rocksy-test\wt-lot-p\target" --trash | Tee-Object "$env:USERPROFILE\rocksy-test\wt-lot-p\c-trash.txt"
```

Then, the test that matters most: in the Recycle Bin properties, select `C:`, note the current setting, choose "Don't move files to the Recycle Bin", run the same command again, and **restore the setting**. Expected: both `guarded-recycle-*` lines say REFUSED and the two items are still in the work folder.

### Reading the `--trash` section

| Line | Expected | If not |
|---|---|---|
| `veto-probe-file`, `veto-probe-folder` | PASS: item still at its path (nothing is meant to be deleted here) | the veto does not protect: lot J is blocked. The program stops deleting |
| `guarded-recycle-*` "RECYCLED" | find both `rocksy-spike-recycle-*` items in the Recycle Bin (on Drive, also check the Drive web trash) and restore one | RECYCLED but absent from any bin: report it, lot J is blocked |
| `guarded-recycle-*` "REFUSED by the guard" | normal where there is no usable bin | - |
| "DANGER" | never | lot J is blocked |

Keep the `PreDeleteItem flags` values: they show what the shell announced. Before copying a report into the repository, replace your user folder by `%USERPROFILE%` and any real folder name by a placeholder. Delete the work folders by hand afterwards.

## Not verified

- Everything under `--trash`: veto honoured, flags announced, new item returned, folder recycling, volume without a bin, bin disabled, item too large for the bin, path too long for the bin.
- All three other questions on Google Drive (rename refusal, case-only rename, folder rename, reparse flags). `SHQueryRecycleBinW` succeeding on `C:` says nothing about a deletion there or on Drive.
- Whether Drive files, in particular online-only ones, carry the reparse flag. The program only inspects files it has just created; check an existing Drive file without changing it with `(Get-Item -LiteralPath <file>).Attributes`.
- Symbolic links (creation needs developer mode or elevation), network shares, non-NTFS volumes, paths over 260 characters, per-folder case sensitivity.
- Renaming a folder while the running app watches the vault (only an open file inside the folder was tried).
