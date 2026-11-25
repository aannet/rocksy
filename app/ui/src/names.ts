// The name rules of the file operations (docs/specs/tree-operations.md, "Names" and "Extensions").
// The core implements the same rules (crates/rocksy-core/src/fsops/names.rs); both play
// testdata/name_cases.json. The path length and the sibling names are not part of these rules.

export type EntryKind = "file" | "folder";

export type NameReason =
  | "empty"
  | "too_long"
  | "control"
  | "forbidden_char"
  | "link_char"
  | "leading_dot"
  | "edge_space"
  | "trailing_dot"
  | "reserved";

/** Longest full name (stem plus extension), in UTF-16 code units. */
export const MAX_NAME_UNITS = 255;

// Windows device names. The superscript digits are part of the list.
const RESERVED = /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(COM|LPT)[0-9¹²³])$/;
// The Unicode White_Space property: not `\s`, which also matches U+FEFF.
const EDGE_SPACE = /^\p{White_Space}|\p{White_Space}$/u;

/** ASCII upper case only: `toUpperCase` would also turn "ı" into "I". */
function asciiUpper(s: string): string {
  return s.replace(/[a-z]+/g, (c) => c.toUpperCase());
}

/**
 * The first rule broken by what the user typed (the stem of a note, whose `.md` counts in the
 * length, or the whole name of a folder), or `null`. The name is not trimmed or normalised.
 */
export function validateName(name: string, kind: EntryKind): NameReason | null {
  const extension = kind === "file" ? ".md" : "";
  if (name === "") return "empty";
  if (name.length + extension.length > MAX_NAME_UNITS) return "too_long";
  if (/[\u0000-\u001f\u007f-\u009f]/.test(name)) return "control";
  if (/[<>:"/\\|?*]/.test(name)) return "forbidden_char";
  if (/[#^[\]]/.test(name)) return "link_char";
  if (name.startsWith(".")) return "leading_dot";
  if (EDGE_SPACE.test(name)) return "edge_space";
  if (name.endsWith(".")) return "trailing_dot";
  const base = name.split(".", 1)[0].replace(/ +$/, "");
  return RESERVED.test(asciiUpper(base)) ? "reserved" : null;
}

/** The extension of a file name, dot included, or `""`. A leading dot starts no extension. */
export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot) : "";
}
