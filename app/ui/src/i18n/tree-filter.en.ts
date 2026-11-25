// Filter field above the file tree (lot B).
import type { Translation } from "./types";
import type fr from "./tree-filter.fr";

const en: Translation<typeof fr> = {
  "tree-filter.placeholder": "Filter files…",
  "tree-filter.tooltip": "Filter the file tree by name ({keys})",
  "tree-filter.command": "Filter the files of the tree",
  "tree-filter.shortcut": "Ctrl+Shift+H",
  "tree-filter.empty": "No matching file or folder",
  "tree-filter.count": { one: "{count} match", other: "{count} matches" },
};

export default en;
