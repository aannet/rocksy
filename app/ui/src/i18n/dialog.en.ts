import type { Translation } from "./types";
import type fr from "./dialog.fr";

const en: Translation<typeof fr> = {
  "dialog.cancel": "Cancel",
  "dialog.unsavedTitle": "“{name}” has unsaved changes",
  "dialog.whyDeleted": "The file was deleted or moved on disk.",
  "dialog.whyConflict": "The file has changed on disk (conflict).",
  "dialog.whyFailed": "Saving failed.",
  "dialog.whyAutosaveOff": "Autosave is off.",
  "dialog.discardClose": "Close without saving",
  "dialog.saveClose": "Save and close",
  "dialog.tabKept": "“{name}” could not be saved: the tab stays open",
  "dialog.issue": "{name} — {reason}",
  "dialog.issueDeleted": "file deleted or moved on disk",
  "dialog.issueConflict": "conflict with the version on disk",
  "dialog.issueFailed": "saving failed",
  "dialog.issueManual": "unsaved changes (autosave is off)",
  "dialog.quitTitle": { one: "One document is not saved", other: "{count} documents are not saved" },
  "dialog.quitOnlyConflicts": "These documents conflict with the disk: they cannot be saved automatically. Cancel to choose in the banner of each document, or quit without saving them.",
  "dialog.quitLoses": "Quitting now would lose these changes.",
  "dialog.quitKeepsConflicts": "“Save and quit” does not overwrite the documents in conflict.",
  "dialog.discardQuit": "Quit without saving",
  "dialog.saveQuit": "Save and quit",
};

export default en;
