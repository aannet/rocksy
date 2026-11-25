import type { Translation } from "./types";
import type fr from "./picker.fr";

const en: Translation<typeof fr> = {
  "picker.ribbonQuickOpen": "Open a note ({keys})",
  "picker.ribbonPalette": "Command palette ({keys})",
  "picker.quickPlaceholder": "Open a note…",
  "picker.quickPlaceholderNoVault": "No vault open: open tabs, or Enter to choose a file",
  "picker.quickEmpty": "No matching file",
  "picker.noVault": "No vault open",
  "picker.fileCount": { one: "{count} file", other: "{count} files" },
  "picker.palettePlaceholder": "Run a command…",
  "picker.paletteEmpty": "No command",
  "picker.vaultEmpty": "No vault",
  "picker.navigate": "navigate",
  "picker.open": "open",
  "picker.close": "close",
  "picker.keyEnter": "Enter",
  "picker.keyEscape": "Esc",
};

export default en;
