# Right panel (lot C2) — 2026-11-25

Spec: `docs/specs/right-panel.md`. Branch `feat/lot-c2`.

Executables, built with `tools/build-win.sh --skip-ui` into the lot's folder of the Windows test area (`wt-lot-c2`), version 0.2.1 in the manifests:

| Name | Sources | sha256 | Used for |
|---|---|---|---|
| final | this branch | `4915ce5d…5063` (14,073,344 bytes) | every real-app scenario below, the closed-panel latency pairs |
| first | this branch before one last change in `App.closeDoc` (the panel notification only when the last tab of a pane closes) | `18ab2abf…b121` | the latency tables "run 1" and "run 2" |
| before | commit `e423f43` (base of the branch) | `d3296d72…5c5c` (14,067,200 bytes) | comparison |

Conditions: synthetic vaults on the local disk (`C:`), no Drive, warm cache, isolated profile (`ROCKSY_DATA_DIR`), driven over CDP, one real-app or bench run at a time (lock), other agents working on the same machine. Vaults were copies of the reference vaults `x1` and `x20` made into the lot's folder. User paths in the result files are replaced by `<test area>`.

## Browser bench (headless Edge, mock backend), `browser/`

- No error: `right-panel`, `links`, `reload`, `i18n`, `shell` (on the final bundle); `treefilter`, `edit`, `search`, `misc`, `readonly`, `security`, `perf` (final bundle); `scale`, `mermaid`, `f1`, `f1b`, `f2`, `smoke` (bundle before the last change).
- `close`: steps 5, 32, 36, 38, 39 time out, on this branch and identically on the base sources (`browser/close-before.json`). Cause not established.
- `right-panel`: closed at first start with no `backlinks`, `outgoing_links` or `file_tags` call; shortcut keeps the editor focus; outline, tags and counts follow unsaved text (unchanged 120 ms after the edit); clicks reach duplicate and setext headings, also right after an edit; outside the vault the tag click selects "This file"; canvas, image, text file, failed load; last tab closed, split, focus change, pane removal; hostile text shown literally; width clamped to 180 and 600; width and folding kept after a reload.
- `reload`: five `index-ready` of the same generation ask nothing.

## Real app, `real-app/`

| Scenario | Result |
|---|---|
| `right-panel` | no error. Panel closed at start: chunk not requested, no link request. `Ctrl+Shift+B` (injected key) to rows shown: 32 ms. Outline clicks, unsaved text, save (date updated, no new link request), tag clicks in and outside the vault, canvas, image, pane cases, restart with the panel open (width 360 and folded section kept; chunk requested at 200 ms, editor painted at 195 ms), restart closed (no chunk, no request). Vault fingerprint (4,660 files): only the note that was typed in changed. No CSP violation recorded |
| `a5-csp`, `a5-links`, `is-f7`, `is-w1`, `i18n-fr`, `i18n-en`, `k-shortcuts`, `is-x20` | no error reported by the driver; the saved values were not all reviewed one by one |
| `a5-integrity` | vault unchanged in the read-only session, one file changed by the one save; one console error "Viewport failed to stabilize" (see below) |

`is-w1` needs notes that exist only in an earlier work folder (`Recherche LF.md` and its two siblings): a first pass on a plain copy of `x1` failed at the search clicks; the pass recorded here is on a copy with those three synthetic notes added.

"Viewport failed to stabilize": logged while the large note is scrolled to an image, before the panel is ever opened in that scenario. A cut of the tour reduced to that step logs it 3 times out of 3 on the final exe and 3 times out of 3 on the base exe.

### Large note (about 310,000 characters, 216 headings)

| Measure (final exe, 3 openings) | Values |
|---|---|
| Open the note (`openPath` resolved) | 29, 22, 21 ms |
| From the start of the opening to the complete outline | 147, 143, 141 ms (3 to 4 slices) |
| Extraction of the complete outline | 3.8, 2.3, 2.4 ms |
| Click on the last outline row (handler) | 22 ms |
| Tags section unfolded to rows shown (`file_tags` on the whole text, 15 ms polling) | 5.8 to 6.5 ms |

On `x20` (`is-x20`): closing and reopening the panel on the large note until both link sections are filled (35 incoming, 446 outgoing) took 107, 102, 48, 49, 54 ms; typing with the panel open: median 2.8 ms, p95 4.1, max 10.1 (151 keys).

### Typing latency on the large note, before and after

Keystroke to editor update, `x1` copy, autosave on, 119 characters per pass at 30 ms intervals; "paced": 30 characters at 450 ms, so the panel computes between keystrokes. "Open" is the Links tab of the sidebar before, the right panel after. Median / p95 / max in ms.

Run 2 (`latency-before.json`, `latency-after.json`; exe "first"):

| Pass | before | after |
|---|---|---|
| closed 1 | 2.8 / 4.0 / 7.6 | 3.3 / 4.7 / 10.5 |
| closed 2 | 2.2 / 3.3 / 3.8 | 3.5 / 4.8 / 5.3 |
| closed 3 | 2.4 / 3.2 / 4.0 | 4.2 / 5.0 / 5.7 |
| closed paced | 2.4 / 3.2 / 3.6 | 3.8 / 4.5 / 5.6 |
| open 1 | 2.5 / 3.8 / 9.1 | 2.6 / 5.1 / 13.2 |
| open 2 | 2.4 / 3.1 / 5.8 | 2.1 / 2.8 / 3.4 |
| open 3 | 2.6 / 4.0 / 5.2 | 2.3 / 3.6 / 4.4 |
| open paced | 2.8 / 5.0 / 5.3 | 2.7 / 4.0 / 8.1 |

Run 1 (same scenario without the paced passes, files overwritten, medians noted at the time): closed before 2.6, 2.3, 2.4, after 2.6, 3.4, 3.8; open before 2.4, 2.4, 2.5, after 2.7, 2.3, 2.8.

Runs 1 and 2 showed higher closed-panel values after, although the closed panel loads no code. Closed passes were then repeated, alternating the two executables three times (`latency-closed-<round>-<before|after>.json`, exe "final"):

| Round | before, medians (closed 1, 2, 3, paced) | after, medians |
|---|---|---|
| 1 | 2.4, 2.2, 2.5, 2.2 | 2.9, 2.5, 2.8, 2.3 |
| 2 | 2.5, 2.2, 2.4, 3.2 | 2.6, 2.4, 3.1, 2.4 |
| 3 | 4.7, 3.4, 2.9, 2.9 | 2.6, 2.9, 2.8, 2.2 |

The ranges overlap (before 2.2 to 4.7, after 2.2 to 3.1): the gap of runs 1 and 2 did not reproduce. A difference of less than about 1 ms cannot be told apart from the noise of this machine.

## Not verified

Physical keyboard, a resize by hand (synthetic mouse events only), the editor not moving at startup with the panel open, a narrow window, the real vault, Drive, cold start, startup time compared before and after.
