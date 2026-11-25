# Interface in French and English (lot A) — 2026-11-25

Spec: `docs/specs/i18n.md`. Branch `feat/lot-a`.

Executable: built from this branch with `tools/build-win.sh --skip-ui` into a work folder of the Windows test area (`wt-lot-a`), version 0.2.1 in the manifests, 14,061,056 bytes, sha256 `44e4411b…5651a`.

Conditions: Windows 11, isolated instances (`ROCKSY_DATA_DIR` under the work folder), driven over CDP, a three-note synthetic vault written by the scenarios on the local disk `C:` (warm cache; no Google Drive, no cold start, no real or reference vault). Real-app runs taken under the shared lock. JSON results have the Windows user folder replaced by `<user>`.

## Real app

| Result | Check | Observed |
|---|---|---|
| `real-app/i18n-en.json` | `app.lang` = `en`, no stored choice | `navigator.language` `en-US`, page `lang` `en`, nothing stored; English ribbon, status bar, search, links, tags, tree footer, find panel, palette |
| same | Errors from the real core (non-UTF-8 file, path outside the vaults) | English sentence chosen from the code, backend message kept as the detail |
| same | External change with an unsaved document, then French chosen in the selector | Banner in English; message in French; same page; document and dirty flag unchanged; interface still English |
| same | Close request, quit without saving, relaunch | Dialog in English; process exited; vault fingerprint unchanged by the quit; next start in French, `rocksy.lang` = `fr` |
| `real-app/i18n-fr.json` | `app.lang` default, no stored choice | `navigator.language` `fr`, French interface |
| same | English chosen, window closed normally, relaunch | Next start in English; fingerprint of the whole vault unchanged over the scenario |
| `real-app/close-right-after-choice.json` | Same, closing without any pause after the choice (a variant of the previous scenario, not committed) | The choice was kept (the one result file kept, of three launches of the variant) |

So WebView2 applies `--lang` to `navigator.language`: the fallback described in the spec was not needed.

A first version of `i18n-fr` relaunched by killing the process (`restart` step) a moment after the choice: the stored choice was then lost (`rocksy.lang` null at the next start). The WebView writes `localStorage` with a delay. A normal close kept it. Recorded in `docs/status.md`. That first result file was overwritten by the later runs.

No CSP violation, no process left running (`ourPidsStillAlive` empty).

## Browser bench

All sixteen existing scenarios were played on the base sources (commit `5e47467`) and on this branch, with the same driver port and private folders. No error on the base; on the branch no error in one full pass except the `links` scenario, which logged the CodeMirror warning "Viewport failed to stabilize" once in that pass. Repeats of `links`: the warning appeared in 2 of 12 runs of the branch and 0 of 12 on the base. It is listed in `docs/status.md` since 0.2.1; whether this branch makes it more frequent is not established.

Saved values compared between the two passes: identical apart from timings, and one text that changed on purpose (canvas badge "1 liens" is now "1 lien").

`browser/i18n.json` (new scenario `i18n`): no error; no French interface text found by the scenario's filter on any English view (user content removed); selector, no reload, next start, French checks.

## Bundle size (as printed by `npm run build`)

Main chunk 437.13 kB (144.02 kB gzipped) on the base, 466.34 kB (151.40 kB gzipped) on this branch. No startup timing was compared.

## Not covered

Existing real-app scenarios (`it-*`, `is-*`, `a5-*`) were not replayed. A Windows display language other than the one pinned by `--lang`. Startup timings. Drive. Native dialogs. Proofreading of the English texts.
