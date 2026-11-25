import type { Translation } from "./types";
import type fr from "./editor.fr";

const en: Translation<typeof fr> = {
  "editor.cmdPreview": "Toggle Live Preview / source mode",
  "editor.cmdFind": "Find in note",
  "editor.imageRemote": "Remote image not loaded: {src}",
  "editor.imageNetwork": "Image: network path not loaded: {src}",
  "editor.imageMissing": "Image not found: {src}",
  "editor.imageUnreadable": "Unreadable image: {src}",
  "editor.fold": "Fold",
  "editor.unfold": "Unfold",
  "editor.properties": "Properties",
  "editor.unfoldProperties": "Unfold properties",
  "editor.mermaidRendering": "Rendering the diagram…",
  "editor.mermaidInvalid": "Invalid Mermaid diagram: {message}",
  "editor.mermaidInvalidAt": "Invalid Mermaid diagram (line {line}, column {column}): {message}",
  "editor.cmFind": "Find",
  "editor.cmReplace": "Replace",
  "editor.cmNext": "next",
  "editor.cmPrevious": "previous",
  "editor.cmAll": "all",
  "editor.cmMatchCase": "match case",
  "editor.cmRegexp": "regexp",
  "editor.cmByWord": "by word",
  "editor.cmReplaceAction": "replace",
  "editor.cmReplaceAll": "replace all",
  "editor.cmClose": "close",
  "editor.cmCurrentMatch": "current match",
  "editor.cmReplacedMatches": "replaced $ matches",
  "editor.cmReplacedOnLine": "replaced match on line $",
  "editor.cmOnLine": "on line",
  "editor.cmGoToLine": "Go to line",
  "editor.cmGo": "go",
  "editor.cmCompletions": "Completions",
  "editor.cmSelectionDeleted": "Selection deleted",
};

export default en;
