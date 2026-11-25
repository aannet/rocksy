import type { Translation } from "./types";
import type fr from "./search.fr";

const en: Translation<typeof fr> = {
  "search.cmdShow": "Search the vault",
  "search.cmdClear": "Clear search highlighting",
  "search.shortcut": "Ctrl+Shift+F",
  "search.ribbon": "Search the vault ({keys})",
  "search.placeholder": "Search the vault…",
  "search.syntax": "Syntax: words (all required), \"exact phrase\", -word, path:folder, tag:project/alpha",
  "search.highlight": "Highlight terms in the note",
  "search.failed": "Search failed: {message}",
  "search.noVault": "No vault open: search covers the notes of a vault.",
  "search.preparing": "Preparing the search index…",
  "search.preparingWait": "Preparing the search index… The search will run as soon as it is ready.",
  "search.helpAll": "All words are required; the last word matches the start of a word.",
  "search.helpPhrase": "\"exact phrase\"",
  "search.helpExcludeSyntax": "-word",
  "search.helpExclude": "{syntax} to exclude",
  "search.helpPathSyntax": "path:folder",
  "search.helpPath": "{syntax} to limit to paths",
  "search.helpTagSyntax": "tag:project/alpha",
  "search.helpTag": "{syntax} to limit to a tag",
  "search.fileCount": { one: "{count} file", other: "{count} files" },
  "search.duration": "{ms} ms",
  "search.shownCount": { one: "first {count} shown", other: "first {count} shown" },
  "search.noResult": "No result for “{query}”",
};

export default en;
