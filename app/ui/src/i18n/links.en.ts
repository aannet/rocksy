import type { Translation } from "./types";
import type fr from "./links.fr";

const en: Translation<typeof fr> = {
  "links.cmdShow": "Show the links of the note (incoming and outgoing)",
  "links.cmdUnresolved": "Unresolved links",
  "links.title": "Links of the note",
  "links.noteNotFound": "Note not found: {target}",
  "links.networkRefused": "Link to a network path: not opened ({target})",
  "links.notOpened": "Link not opened: {detail}",
  "links.noVault": "No vault open: links are computed inside a vault.",
  "links.noNote": "No active note.",
  "links.outside": "File outside the vault: its links are not indexed.",
  "links.unavailable": "Links unavailable: {message}",
  "links.incoming": "Incoming links",
  "links.outgoing": "Outgoing links",
  "links.preparing": "Preparing the index…",
  "links.noIncoming": "No note links to this one.",
  "links.noOutgoing": "This note contains no link.",
  "links.unresolvedCount": { one: "{count} unresolved", other: "{count} unresolved" },
  "links.unresolved": "unresolved",
  "links.targetMissing": "Target not found in the vault",
  "links.embed": "embed",
  "links.count": { one: "{count} link", other: "{count} links" },
  "links.pickerNoVault": "No vault open",
  "links.pickerFailed": "Unresolved links unavailable: {message}",
  "links.pickerPlaceholder": { one: "Unresolved links ({count} target)…", other: "Unresolved links ({count} targets)…" },
  "links.pickerPlaceholderTop": "Unresolved links (the {count} most cited targets)…",
  "links.pickerEmpty": "No unresolved link",
  "links.pickerFooter": "Enter: open the first source note",
};

export default en;
