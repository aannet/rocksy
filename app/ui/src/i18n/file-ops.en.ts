// File operations: move, rename, create, delete (lots E to J).
import type { Translation } from "./types";
import type fr from "./file-ops.fr";

const en: Translation<typeof fr> = {
  "file-ops.newNote": "New note",
  "file-ops.newFolder": "New folder",
  "file-ops.copyPath": "Copy path",
  "file-ops.copyRelativePath": "Copy relative path",
  "file-ops.reveal": "Show in file explorer",
  "file-ops.untitled": "Untitled",
  "file-ops.untitledFolder": "New folder",
  "file-ops.create": "Create",
  "file-ops.cancel": "Cancel",
  "file-ops.pathCopied": "Path copied to the clipboard.",
  "file-ops.relativePathCopied": "Relative path copied to the clipboard.",
  "file-ops.nameEmpty": "Enter a name.",
  "file-ops.nameTooLong": "Name too long (255 characters at most, extension included).",
  "file-ops.nameControl": "The name contains a control character.",
  "file-ops.nameForbidden": "Forbidden characters: < > : \" / \\ | ? *",
  "file-ops.nameLinkChar": "Forbidden characters, because they break links: # ^ [ ]",
  "file-ops.nameLeadingDot": "The name cannot start with a dot.",
  "file-ops.nameEdgeSpace": "The name cannot start or end with a space.",
  "file-ops.nameTrailingDot": "The name cannot end with a dot.",
  "file-ops.nameReserved": "This name is reserved by Windows.",
  "file-ops.namePathTooLong": "Full path too long (259 characters at most).",
  "file-ops.nameExists": "This name is already taken in this folder.",
  "file-ops.errNotListed": "The file list is not up to date yet: try again in a moment.",
  "file-ops.errBusy": "Another file operation is running: try again in a moment.",
  "file-ops.errProtected": "Rocksy does not act on this item (hidden item, link, outside the open vault, or list not up to date yet).",
  "file-ops.errTarget": "This item is not suitable for this operation.",
  "file-ops.errName": "Name refused: {message}",
  "file-ops.errGone": "This item is no longer on disk.",
  "file-ops.noteFailed": "Cannot create the note: {message}",
  "file-ops.folderFailed": "Cannot create the folder: {message}",
  "file-ops.copyFailed": "Cannot copy the path: {message}",
  "file-ops.revealFailed": "Cannot open the file explorer: {message}",
};

export default en;
