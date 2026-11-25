# ADR 0026: French and English interface, chosen at start

Status: accepted
Date: 2026-11-25

Amends: ADR 0023, on the language of the UI strings only. ADR 0023 stays accepted for everything else.

## Context

ADR 0023 states that UI strings stay French. The repository is public, and an English interface is wanted for 0.3.0 without losing the French one. The close handshake (ADR 0013) forbids leaving the page without saving, and startup time is a target (ADR 0004).

## Decision

- The interface exists in French and English. First start follows the system language (`fr*` gives French, otherwise English); the user can choose, and the choice is kept in `localStorage` (`rocksy.lang`).
- A choice applies at the next start. No live switch, no page reload.
- Own catalogues in the UI sources, one file per feature per language plus an index, keys `feature.element`, French as the reference type. No i18n library.
- Errors are translated from `kind` and `code`; backend messages stay English.
- Documents of the repository stay in English, as in ADR 0023.

## Consequences

- Every new interface string needs both languages; a missing English key fails the build.
- Tests and scenarios must pin the language.
- All catalogues ship in the startup path; the cost is to be measured.
- A user of 0.2.1 whose system is not French sees English after upgrading, until a choice is made.
- Behaviour and rules are in `docs/specs/i18n.md`.

## Sources

The text proposed in the appendix of `docs/specs/i18n.md` (before implementation). Created as accepted during the unattended run of 2026-11-25 (`docs/handoffs/2026-11-25_night-run.md`, "Decisions taken without the owner").
