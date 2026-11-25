@AGENTS.md

# Claude Code notes

- Reply to the owner in the language they use (French so far). Documents in the repository are written in English, except `docs/archive/`. Interface strings exist in French and English (`docs/specs/i18n.md`).
- The RTK hook truncates command output: prefix with `rtk proxy` to get the raw output. Never pipe `curl` into a shell.
