# Rocksy 0.3.0 — installation and getting started

Status: living
Last verified at: release 0.2.1 (branch kb-restructure); version and 0.3.0 notes updated on branch feat/0.3-base, 2026-12-13

Rocksy 0.3.0 is a fast Markdown editor for Windows 11. It opens any `.md` (with or without a vault) and reads an Obsidian vault without converting it. It is not yet a replacement for Obsidian: see "Limits".

**0.3.0 is a pre-release.** It is the first version that changes a vault beyond saving notes (create, rename, move, copy). These operations were tested on synthetic vaults on a local disk only, never on Google Drive nor on a real vault: try it on a copy of a vault first. The last stable version is 0.2.2.

## Contents

| File | Role |
|---|---|
| `rocksy.exe` | The application |
| `WebView2Loader.dll` | Keep it **next to** `rocksy.exe` (the app does not start without it) |
| `install.ps1` | Install for the current user, no administrator rights |

Requirements: Windows 11 (WebView2 is included). The binaries are produced by `tools/build-win.sh` and dropped in `C:\Users\<you>\rocksy-test\bin\`; they are not versioned.

## Try without installing

```powershell
C:\Users\<you>\rocksy-test\bin\rocksy.exe "C:\path\to\a note.md"
```

## Install

```powershell
cd C:\Users\<you>\rocksy-test\bin
# copy install.ps1 from the repository's release/ folder into this folder, then:
powershell -ExecutionPolicy Bypass -File .\install.ps1 -AddToPath
```

The script copies the app to `%LOCALAPPDATA%\Programs\Rocksy`, creates a Start menu shortcut and adds Rocksy to "Open with" for `.md` and `.markdown`, without touching the entries of other applications (Obsidian, VS Code...). It writes only to the user registry (`HKCU`), without administrator rights.

With `-AddToPath`, the folder is added to the user PATH (only once, even if the script is rerun; existing entries, including `%VARIABLE%` ones, are kept as they are): `rocksy file.md` works in a new terminal.

**Update**: rerun `install.ps1` with the new binaries. If the installed Rocksy is open, the script asks it to close, like a click on the close button, and waits 10 s (`-CloseTimeoutSec <seconds>` changes this delay). If it is still open, the script stops without changing anything: save (Ctrl+S), close Rocksy, rerun the script. `-ForceClose` kills the process; unsaved changes are then lost. To be safe, save before starting an update. A Rocksy launched from another folder (for example `rocksy-test\bin`) is not closed.

**Double-click on a `.md`**: Windows 11 does not let a script change the default application. Once: right-click a `.md` > Open with > Choose another app > Rocksy > Always.

**Uninstall**: `powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall`. The script closes Rocksy the same way, then removes the installation folder, the shortcut, Rocksy's registry keys (its only "Open with" entry, not those of other applications) and its PATH entry, the others staying unchanged. The data in `%APPDATA%\dev.rocksy.app` (vault list, session) and `%LOCALAPPDATA%\dev.rocksy.app` (indexes, hence the text of the notes) is kept: delete these two folders by hand to erase everything.

The script has still never been run on a machine (0.3.0 included): only its syntax and its PATH handling were checked. At first use, check the result ("Open with" on a `.md`, `rocksy` in a new terminal).

## Interface language

From 0.3.0.

The interface exists in French and English. At first start it follows the system language: French if it starts with `fr`, English otherwise. To change it: Ctrl+P > "Change language (langue)…" ("Changer de langue (language)…"), then "Français" or "English". The new language applies at the next start: close Rocksy and open it again.

Not translated: your notes, names, paths and tags; the Windows dialogs (they follow the Windows language); the technical detail that may follow an error message (in English); the messages of `install.ps1` (in French).

## Use

Commands and labels are given in English, followed by the French label in parentheses.

| Action | How |
|---|---|
| Open a file | Command-line argument, "Open with", drag and drop, or Ctrl+P > "Open a Markdown file…" ("Ouvrir un fichier Markdown…") |
| Second file | A second launch opens a tab in the existing window (single instance) |
| Add a vault | Ctrl+P > "Add a vault…" ("Ajouter un vault…"), choose the folder in the Windows dialog |
| Remove a vault | Vault picker ("Switch vault…", "Changer de vault…") > "Remove this vault from the list" ("Retirer ce vault de la liste"): the vault disappears from the list and its indexes are deleted; no file of the vault is touched |
| Go to a note | Ctrl+O |
| Commands | Ctrl+P |
| Keyboard shortcuts | Ctrl+P > "Keyboard shortcuts" ("Raccourcis clavier"): read-only list of the shortcuts of the application, of the main ones of the editor and of those of lists, fields and dialogs |
| Save | Ctrl+S, and autosave 2 s after the last keystroke (can be turned off in the status bar) |
| Search the vault | Ctrl+Shift+F or the magnifier: search as you type, case and accents ignored, words combined with AND. `"exact phrase"`, `-word` to exclude, `path:text`, `tag:a/b` |
| Details of a note (from 0.3.0) | Right panel, Ctrl+Shift+B (Ctrl+Maj+B) or Ctrl+P > "Note panel…" ("Panneau de la note…"): outline (click to jump to a heading), properties (read-only), tags (click to see their fragments), incoming and outgoing links, file path, word and character counts, modification date |
| Links of a note | Link button of the left bar, or Ctrl+P > "Show the links of the note (incoming and outgoing)" ("Afficher les liens de la note (entrants et sortants)"): incoming links (backlinks) and outgoing links, in the right panel; Ctrl+P > "Unresolved links" ("Liens non résolus") |
| Filter the file tree (from 0.3.0) | Field above the tree, or Ctrl+Shift+H (Ctrl+Maj+H), or Ctrl+P > "Filter the files of the tree" ("Filtrer les fichiers de l'arborescence"): part of a name, case and accents ignored, several words combined with AND (folder names too, not paths). Enter opens the first matching file; Esc clears, then returns to the note |
| File tree menu (from 0.3.0) | Right click on a file, a folder, the empty area of the tree or the vault name: "New note" ("Nouvelle note") and "New folder" ("Nouveau dossier") on a folder or the vault, "Cut" ("Couper"), "Copy" ("Copier"), "Rename" ("Renommer") and "Duplicate" ("Dupliquer") on a file or a folder, "Paste" ("Coller") once something is cut or copied (into the folder clicked, or the folder of the file clicked), "Copy path" ("Copier le chemin"), "Copy relative path" ("Copier le chemin relatif"), "Show in file explorer" ("Afficher dans l'Explorateur"). A creation or a copy never replaces an existing file or folder: a copy takes the next free name ("Note 1", "Note 2"...). Links are not rewritten in copies, and a copy with the same name as another note can take over the links that point to that name |
| Rename from the title (from 0.3.0) | Click the title above the note, type the new name, Enter (or click elsewhere in the window). Esc cancels |
| Tags | Tag panel: filter, click a tag to see its fragments, click a fragment to open the note at the exact spot |
| Canvas, `.txt` and other non-Markdown files | Read-only (padlock on the tab) |
| Close | The close button first saves everything that is modified. If a save is impossible, or if autosave is turned off, Rocksy asks: save, quit without saving, or cancel |

## What's new in 0.3.0 (pre-release)

- **Menu of the file tree** (right click): new note, new folder, rename, cut, copy and paste, duplicate, copy path, show in file explorer. Besides saving notes, Rocksy only changes a vault when you ask for one of these: it adds empty notes and folders, adds copies, and renames or moves what you chose.
- **Right panel** (Ctrl+Shift+B): outline, properties, tags, links and file information of the active note. The "Links" tab of the left panel moves there.
- **Filter field above the file tree** (Ctrl+Shift+H), to narrow the tree to the files and folders whose name matches.
- **English interface**, next to the French one, chosen from the command palette (see "Interface language").
- **List of keyboard shortcuts**, from the command palette.
- **Shortcuts need their exact keys.** An extra modifier no longer triggers a shortcut: Ctrl+Shift+E no longer toggles Live Preview, Ctrl+Shift+S, Ctrl+Shift+O, Ctrl+Shift+W and Ctrl+Shift+P no longer run the command of the shorter combination.
- **Rename a note with its links updated** (command palette, "Renommer la note active"): every link that pointed to the note keeps pointing to it, in every note of the vault. When some links or canvases cannot follow, a preview lists them before anything changes. "Annuler le dernier renommage ou déplacement" puts everything back. If Rocksy is stopped in the middle of one, it offers to undo it at the next opening of the vault. Renaming and moving a file or a folder from the file tree (right click: "Rename", or "Cut" then "Paste") does the same; a cut entry is dimmed until it is pasted.
- **Title above a note**: the file name, without its extension, above the first line. Edit it and press Enter (or click elsewhere in the window) to rename the note, with the same link update; Esc restores the name. The title is not part of the note text. It is not editable for a read-only note, a note outside the open vault, a note in conflict, or while a rename, a move or its undo runs (hover it to see why). Switching to another window renames nothing; closing Rocksy drops a title you did not confirm.
- **After an upgrade from 0.2.x the system language decides**, even with an existing session: on a system that is not in French, the interface switches to English until you choose French.
- **Hidden entries of a vault are read-only.** A note in a folder whose name starts with a dot (`.trash`, `.git`), or whose own name does (`.hidden.md`), opens read-only inside a vault and is never saved, also when it is reached through a link or a junction. Earlier versions refused `.obsidian` only.
- **No text lost around tabs.** The 0.2.2 fix is included (showing the open note again no longer brings back an older text), and a note whose tab is closed is never saved again by a late autosave or retry.
- **Fixes to rename and move, found by a review before this release.** Undoing a move of a folder reloads the open notes that went back with it. A rename that only changes the case of a name no longer blocks the next renames and moves. A rename or move onto a path where a tab is still open (a tab left for a note deleted by another tool) is refused: close that tab first.

## What's new in 0.2.2

Fix release. No new feature.

- **No more text lost when showing the open note again.** In 0.1.0 to 0.2.1, activating the note already on screen (a click on its tab, in the tree, in the quick switcher, on a link or a search result leading to it) could bring back an older text, which autosave then wrote to the file.

## What's new in 0.2.1

Fix release, from three audits (security, robustness, performance). No new feature.

- **Security.** A booby-trapped canvas or note can no longer run code in the application. The page only reaches registered vaults and the files you opened yourself (command line, "Open with", dialog, drag and drop); around a file opened outside a vault, neighbouring notes and images are readable but not editable. A folder becomes a vault only if it was chosen in the Windows dialog. No network connection is possible from the page; remote images and those on a network share are not loaded (a message replaces them).
- **No more text loss on close.** Closing the window right after typing saves before quitting. A save that fails (file locked by Drive or an antivirus) is retried and reported; a file modified or deleted by another tool while you edit it is never overwritten without asking you.
- **Read-only for non-Markdown files.** Rocksy only saves `.md` and `.markdown`. A `.txt`, a canvas or a file reached by a link from a note outside a vault opens read-only.
- **Line endings.** A file with mixed line endings (LF and CRLF) keeps its own: only the modified lines change.
- **Index data in `%LOCALAPPDATA%`.** The indexes (which contain the text of the notes) leave the roaming profile. Those of a previous version are moved at first launch, without reindexing.
- **Removing a vault purges its indexes** (tree, tags, links, search).
- **Safer index.** A damaged search index is rebuilt by itself instead of crashing the application. If some notes could not be read or indexed (busy file), the status bar says so ("Index: N notes to reread...") and Rocksy retries on its own.
- Saving a large note is faster (the search index is updated with a delay, within 2 s), and a save no longer triggers a full walk of the vault.
- The exe goes from 11.6 to 14.1 MB.

## What's new in 0.2.0

- Full-text search across the whole vault, as you type, with highlighted excerpts; a click opens the note at the spot found.
- Incoming (backlinks) and outgoing links of the active note, including links to images; list of unresolved links. Resolution follows Obsidian's rules.
- One index per vault: each new or modified note is read only once for tags, links and search. After the first indexing, everything is available as soon as the vault opens.
- The exe goes from 6.7 to 11.6 MB. On disk, the search index takes roughly the size of the vault's text.

## What's new in 0.1.2

- Tracking of external changes: when another tool (Drive, AI cleaner, file explorer) creates, modifies, renames or deletes notes while Rocksy is open, the tree and the tags update, about half a second later on a local disk. Bursts are grouped and only modified notes are reread. Dot-folders are ignored.
- Safety net: when returning to the window, the vault is rechecked if the last check is older than 30 s (in case Google Drive does not report every change).

## What's new in 0.1.1

- Persisted tag index: after a first indexing, tags are available as soon as the vault opens. The tag panel shows "index saved, checking..." then "up to date".
- To change version: replace `rocksy.exe` (or rerun `install.ps1`). The application data is kept.

## What Rocksy writes, and where

- In a vault or next to a file: **only** the `.md` or `.markdown` you save (atomic write: a temporary file `.<name>.…rocksy-tmp` in the same folder, renamed immediately). Never in `.obsidian/` or another entry of a vault whose name starts with a dot, never in a `.canvas`, never in any other file type.
- From 0.3.0, the file tree menu and the title add the commands that create an empty note or an empty folder in the open vault, without ever replacing anything, the copy and duplicate of files and folders, which only add entries, and the rename with link update: the item is renamed in place (never copied, never replacing anything) and only the links that point to it are rewritten, in Markdown notes only (never a `.canvas`). The journal of the last rename and the original text of the notes it rewrote are kept in `%LOCALAPPDATA%\dev.rocksy.app\ops\`, never in the vault.
- The only possible deletion in a vault: when it opens, the `…rocksy-tmp` temporary files left by an interrupted save of Rocksy itself, if they are more than one hour old.
- `%APPDATA%\dev.rocksy.app\` (follows a roaming profile): vault list, last session, list of files opened outside a vault (`opened.json`), timings log (`timings.jsonl`, no note content).
- `%LOCALAPPDATA%\dev.rocksy.app\` (stays on the machine): tree snapshots, tag and link indexes, search index. The search index contains the text of your notes: treat this folder like your notes if you back it up or share it.
- Deleting these two folders resets the app without touching the notes. Removing a vault from the list deletes its indexes.
- Nothing is sent over the network.

## Limits

- The **first** tag indexing of a vault reads all the notes in the background. On Google Drive when cold, this can take in the order of a minute; the editor and the tree stay usable meanwhile. Later openings reload the saved index without reading any note, then only reread the notes whose size or date changed.
- A note modified by another tool without a change of size or date is not seen again by the tag index before its next modification.
- Copy and duplicate: files are copied byte for byte as they are on disk (save first if autosave is off), hidden entries (names starting with a dot) are left out, at most 10,000 items and 2 GiB. If a copy stops part way, a message says so and what was copied stays. A copy that has the same name as another note elsewhere in the vault can take over the links that point to that name (the shortest path wins): Rocksy does not detect it or warn you.
- No graph, tag renaming, note creation from an unresolved link, nor deletion of files from the tree. A rename waits while the index is being updated, and is limited to 10,000 files, 1,000 rewritten notes and 20,000 links. A note changed by another tool and not yet seen by the index when you rename can keep an old link. A rename, a move or its undo first saves every modified note of the vault, even when autosave is off; a note you type in while it runs and that it rewrites is not replaced: Rocksy shows it as changed on disk and lets you choose.
- Search: no OR, no stemming ("budget" does not find "budgetary", but "budg" at the end of the input does). The last word typed is a prefix only if it ends the query.
- No mods and no store. No automatic import of Obsidian's vaults (manual add).
- Tracking of external changes has not been verified on Google Drive: if it receives no notification, the update waits for the return to the window or for the vault to be reopened. A rename is seen as a deletion and an addition.
- UTF-8 only. Files larger than 50 MB are refused.
- 0.3.0 changes the format of the link index (more links are found: `.markdown` notes, links in properties, links inside links): at its first opening each vault rereads all its notes once, in the background as for a first indexing. Going back to 0.2.x afterwards does the same.
- Going back to an earlier exe after running 0.2.1 causes a full reindexing: the old version looks for its indexes in `%APPDATA%`, from where 0.2.1 moved them. Nothing is lost, but the first opening of the vault rereads all the notes.
- Images of a note outside a vault are only displayed if they are in the note's folder or below it. Images of a vault located on a network share are not displayed.
- Right after copying or syncing a large number of files, the first indexing can be slowed down and the search index completed in two steps (a few seconds): the status bar says so.
- `install.ps1` has never been run (see "Install").
- 0.3.0, rename, move, copy and create: tested on synthetic vaults on a local disk, in an isolated profile, driven without a physical keyboard or mouse (`runs/` notes of 2026-11-25 and 2026-12-13). Never tried on Google Drive, on a real vault, with Obsidian running on the same vault, or with a note being edited on another machine at the same time. Known defects of this version are listed in `docs/status.md`: among them, a save can replace a change made by another tool when that change left the modification time of the file as it was (conflict detection compares modification times only), a rename that fails can make the previous one impossible to undo, and a reference-style link definition (`[r]: Note.md`) is not rewritten by a rename.
- Not tested so far on the real Google Drive vault nor cold after a restart: see `docs/archive/m2-resultats.md`. The 0.2.1 tests (the integration-audits runs of 2026-11-23 under `runs/`) used synthetic vaults, on a local disk, in an isolated profile: the second launch (single instance), the Windows dialogs, drag and drop and the move of the indexes between the two real folders are not covered.
