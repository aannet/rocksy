# Lot D (link fidelity): real-app check on a synthetic x20 copy, 2026-11-25

Exe: `<test area>\wt-lot-d\bin\rocksy.exe`, branch `feat/lot-d` at commit `fb2f4f3`, 14 089 728 bytes, sha256 `ca7ab55b…cdd8f60a`. Comparison: the base commit `5e47467` (0.2.1 sources) built the same way into `<test area>\wt-lot-d\bin-base\` (14 056 960 bytes). Both are work builds, not the released or installed exe.

Conditions: Windows 11, isolated instances (`ROCKSY_DATA_DIR` under `<test area>\wt-lot-d\it\`), driven over DevTools by `app/ui/tools/drive.py` (own copy of the tools under `<test area>\wt-lot-d\tools\`), runs serialised with `flock` on the shared lock. Vault: a **copy** of a synthetic x20 vault generated in WSL by `tools/gen-vault.py --scale 20` (9 760 notes, 22 765 files), plus 4 fixture files in `ZZ_LOTD/` (a `.markdown` note with frontmatter links and an image inside a link, a target note, a source note, a PNG). Copied to `C:` (pax tar, extracted by the Windows `tar.exe`, then `robocopy` per scenario): **local disk, warm cache**, not Google Drive, not a cold start. The reference vaults were not opened. Raw values: `resultats/<scenario>.json` (Windows user paths replaced by `<test area>`).

A first attempt used a plain (ustar) tar: the Windows `tar.exe` mangled the UTF-8 names of the copy (`é` became `├®`), which made thousands of links unresolved for reasons unrelated to the product. Those results were discarded; the pax format keeps the names (file lists compared identical, 22 769 files).

## Results

| Scenario | Exe | Index event | Notes | Links | Unresolved targets | Reread | Index `ms` |
|---|---|---|---|---|---|---|---|
| `d-lotd-0-base`, first indexing | base (0.2.1 sources) | `index-ready`, not from cache, search ready | 9 762 | 19 262 | 399 | 9 762 | 16 650 |
| `d-lotd-1-first`, first indexing | lot D | `index-ready`, not from cache, search ready | 9 763 | 19 266 | 400 | 9 763 | 15 946 |
| `d-lotd-2-bump`, reopen after the version field of the tags file was overwritten (stands for a 0.2.x file of version 2) | lot D | `index-ready`, not from cache, search ready | 9 763 | 19 266 | 400 | **9 763** | **2 999** (event 3.4 s after page start) |
| `d-lotd-3-warm`, plain reopen | lot D | from cache at 0.48 s, then reconciled | 9 763 | 19 266 | 400 | 0 | 95 (cache), 107 (reconcile) |

Reindex cost of the format bump on this vault: every note read again once, about 3.0 s on a warm local disk with the search index already in place (the first indexing, which also fills the search index, took about 16 s for both exes). On Google Drive cold it was not measured (`docs/status.md`).

The differences between base and lot D on the same vault are the fixtures: the `.markdown` note is a note (+1 note; its 4 links, +4 links), and `[[nulle/part/Cible D]]` is unresolved under the new rule (+1 unresolved; the base resolved it to `Cible D.md` by the file-name fallback). The generated notes resolve identically (same 399 unresolved targets apart from that one, same link count).

Lot D fixtures, as returned by `outgoing_links`, `backlinks`, `tags_list` and `search` (identical in scenarios 1, 2 and 3):

- `Lecture.markdown` outgoing: `[[Cible D]]` (frontmatter, line 1 col 9), `[[ZZ_LOTD/Source D]]` (frontmatter list item, line 3 col 5), `[...](<Cible D.md>)` (line 8 col 0) and the image inside its text `![couv](couv.png)` (embed, line 8 col 1). Base: no outgoing links (the file was not indexed).
- `Cible D.md` backlinks: the two links of `Lecture.markdown` and `[[./Cible D]]` of `Source D.md` (base: `[[nulle/part/Cible D]]` and `[[./Cible D]]`).
- `couv.png` backlinks: the nested embed (base: none).
- `Source D.md` outgoing: `[[Lecture.markdown]]` and `[voir](Lecture.markdown)` resolve to the `.markdown` note, `[[Lecture]]` does not (only `.md` is added), `[[nulle/part/Cible D]]` unresolved, `[[./Cible D]]` resolves relative to the folder.
- Tag `#lotd` of the `.markdown` note listed; full-text search finds the note (base: neither).

## Not covered

- The real vault, Google Drive, cold start; Obsidian itself (no comparison of which file each link reaches).
- A real 0.2.1 data folder: the version-2 file is simulated by overwriting the version field (the code path is the same: any other version is ignored).
- The interface parts of lot D (navigation by `resolveLink`) were exercised by unit tests only; no click on a link was scripted in this run.
- Timings on a machine loaded by other builds (other agents compiled during the run): the index durations are indicative.
