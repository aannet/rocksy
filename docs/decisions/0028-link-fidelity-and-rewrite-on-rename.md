# ADR 0028: Link fidelity and rewrite on rename

Status: accepted
Date: 2026-11-25

## Context

The owner decided that rename ships only with link rewrite, from its first version. ADR 0009 left link update on rename for later. A rewrite is only as good as the index it starts from, and the evaluation of 2026-11-25 found gaps (`docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md`, section 5.1): `.markdown` notes and frontmatter links are not indexed, a link nested in an outer link is missed, positions do not give the span of a target, and the core resolver (backlinks) and the UI resolver (navigation) disagree on several points. A rewrite computed with the core could miss, or change, a link that navigation follows differently. Obsidian, which must keep opening the vault, also rewrites links on rename and resolves bare names to the shortest path.

## Decision

1. One resolution rule. Backlinks, in-note navigation and the move engine resolve links with the same rule, the core one as amended by the link fidelity lot (D) in `docs/specs/vault-index.md`; the core and the UI implementations are kept identical by a shared case file, as for `tags_list`.
2. The index sees every link a rewrite must update: in `.md` and `.markdown` notes, in the body and in the frontmatter, nested links included, with the exact span of each target obtainable by rescanning the note. Rename and move stay unavailable until this holds.
3. Rename and move always rewrite links; there is no rename or move without it.
4. The guarantee: after a rename or move, every link that resolved to a file resolves to the same file, at its new place if it moved; no other link changes its target. This is checked by simulating resolution on the file set after the move before anything is written. Links that would otherwise switch to a moved file with the same name are rewritten to keep their target.
5. Minimal rewrite: only the target text of a link changes, in the form the user wrote (bare name, shortest suffix or full path for wikilinks; relative or from the root for Markdown links; extension written or omitted; angle brackets, percent escapes, heading, block, alias, title kept). Line endings, BOM and every other byte stay.
6. What cannot be kept is shown before applying, and the user decides: a link no form can keep, a link that did not resolve and would start to resolve (left as written), a canvas that references a moved file. The content of a `.canvas` is never rewritten. Without such a warning no preview is shown.
7. A note changed since the plan is not rewritten: content hash at apply time, modification time right before the write; the result lists it.

Amended sentence of `docs/decisions/0009-link-resolution-obsidian-style.md` (not edited; this ADR prevails): "Not done in this stage: creating a note from an unresolved link, and updating links on rename (they are vault writes, to be specified and tested separately)." now reads: not done: creating a note from an unresolved link. Updating links on rename and move is done, as specified in `docs/specs/link-update.md`. The resolution order of ADR 0009 stands, except where lot D amends it in `docs/specs/vault-index.md` under point 1 of this ADR.

## Consequences

- Lot G (rename, cut and paste) depends on lot D; whatever D leaves out of point 2, the move engine (F) adds before G starts.
- A plan rereads each note it rewrites and each canvas of the vault; a folder move costs one reread per moved note at the next reconciliation. These costs are not measured on Google Drive (`docs/status.md`).
- Links in non-Markdown files other than canvases (`.txt` and others) are not seen and not rewritten.
- A link added by another program a few seconds before a rename may not be indexed yet and then is not rewritten; this residual risk is stated in `docs/status.md`.
- Creating, copying or deleting a file can still change the target of a link that resolves by name (ADR 0027).

## Sources

Owner decisions of 2026-11-25 (`docs/handoffs/2026-11-25_acceptance-feedback-0.2.1.md`, sections 2 and 5.1); `docs/specs/link-update.md`; `docs/specs/vault-index.md`.
