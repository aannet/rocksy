import type { Translation } from "./types";
import type fr from "./sync.fr";

const en: Translation<typeof fr> = {
  "sync.openTooLarge": "File too large: Rocksy does not open files over 50 MB",
  "sync.openNetwork": "Network path refused: this file is not loaded",
  "sync.openNotAllowed": "Opening refused: this file is not in a registered vault, not a file you opened, and not next to such a file",
  "sync.openRefused": "Opening refused",
  "sync.openNotFound": "File not found",
  "sync.openNotUtf8": "This file is not UTF-8: it is not opened (no silent conversion)",
  "sync.openFailed": "Read error",
  "sync.saveReadOnly": "Save refused: this file is read-only ({message})",
  "sync.saveNotAllowed": "Save refused: this file is not in a registered vault and not a file you opened ({message})",
  "sync.saveRefused": "Save refused: {message}",
  "sync.saveFailed": "Saving failed: {message}",
  "sync.reloadFailed": "Cannot reload: {message}",
  "sync.reloaded": "“{name}” reloaded (modified on disk)",
};

export default en;
