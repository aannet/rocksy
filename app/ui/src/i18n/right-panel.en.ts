// Right panel: outline, properties, tags, links and file information of the active document.
import type { Translation } from "./types";
import type fr from "./right-panel.fr";

const en: Translation<typeof fr> = {
  "right-panel.cmdToggle": "Note panel (outline, properties, tags, links)",
  "right-panel.close": "Close the panel ({keys})",
  "right-panel.noDocument": "No active document.",
  "right-panel.waiting": "Loading…",
  "right-panel.failed": "The document could not be opened.",
  "right-panel.outline": "Outline",
  "right-panel.properties": "Properties",
  "right-panel.tags": "Tags",
  "right-panel.info": "File",
  "right-panel.noOutline": "No outline for this kind of file.",
  "right-panel.noHeading": "No heading.",
  "right-panel.incomplete": "Incomplete outline: still reading…",
  "right-panel.moreHeadings": { one: "{count} more heading not shown", other: "{count} more headings not shown" },
  "right-panel.noProperties": "No property (no frontmatter).",
  "right-panel.unclosed": "The frontmatter is not closed.",
  "right-panel.emptyFrontmatter": "No property in the frontmatter.",
  "right-panel.moreProperties": { one: "{count} more property not shown", other: "{count} more properties not shown" },
  "right-panel.noTag": "No tag.",
  "right-panel.tagsError": "Tags unavailable: {message}",
  "right-panel.moreTags": { one: "{count} more tag not shown", other: "{count} more tags not shown" },
  "right-panel.path": "Path",
  "right-panel.vaultPath": "In the vault",
  "right-panel.words": "Words",
  "right-panel.chars": "Characters",
  "right-panel.modified": "Modified",
};

export default en;
