// What the tree says about a name being typed (docs/specs/tree-operations.md, "Names"): the shared rules, the
// path length and the sibling names. Pure logic; the backend checks the disk again.
import { type EntryKind, extensionOf, type NameReason, validateName } from "./names";
import { joinAbs } from "./paths";
import type { Tree } from "./types";

/** Longest absolute path a file operation may create, in UTF-16 units (as in the core). */
export const MAX_PATH_UNITS = 259;

export type NameProblem = NameReason | "path_too_long" | "exists";

/** The name an entry gets on disk: a note takes `.md`. */
export const leafName = (name: string, kind: EntryKind): string => (kind === "file" ? `${name}.md` : name);

/** Names of the entries of a folder (`""`: the vault root), lowercased. */
export function siblingNames(tree: Tree, parentRel: string): Set<string> {
  const prefix = parentRel ? parentRel + "/" : "";
  const out = new Set<string>();
  for (const e of tree.entries) {
    if (e.path.startsWith(prefix) && e.path.indexOf("/", prefix.length) < 0) out.add(e.path.slice(prefix.length).toLowerCase());
  }
  return out;
}

/** First problem of a new entry named `name` in `parentRel`, in the order of the core: rules, length, free. */
export function newNameProblem(root: string, siblings: ReadonlySet<string>, parentRel: string, name: string, kind: EntryKind): NameProblem | null {
  const reason = validateName(name, kind);
  if (reason) return reason;
  const leaf = leafName(name, kind);
  if (joinAbs(root, parentRel ? `${parentRel}/${leaf}` : leaf).length > MAX_PATH_UNITS) return "path_too_long";
  return siblings.has(leaf.toLowerCase()) ? "exists" : null;
}

/** `base` if it is free in the folder, otherwise the first free "base 1", "base 2"… */
export function firstFreeName(siblings: ReadonlySet<string>, base: string, kind: EntryKind): string {
  for (let i = 0; ; i++) {
    const name = i ? `${base} ${i}` : base;
    if (!siblings.has(leafName(name, kind).toLowerCase())) return name;
  }
}

/**
 * The name a paste (`keepIfFree`) or a duplicate gives to the copy of the entry `name` in a folder that holds
 * `siblings` (lowercased): the name itself if it may be kept and is free, else the first free "<stem> 1",
 * "<stem> 2"… (extension kept; a folder has none). Not validated: the backend does that. Twin of `free_copy_name`
 * of the core; both play testdata/copy_name_cases.json.
 */
export function freeCopyName(name: string, kind: EntryKind, siblings: ReadonlySet<string>, keepIfFree: boolean): string {
  if (keepIfFree && !siblings.has(name.toLowerCase())) return name;
  const extension = kind === "file" ? extensionOf(name) : "";
  const stem = name.slice(0, name.length - extension.length);
  for (let i = 1; ; i++) {
    const candidate = `${stem} ${i}${extension}`;
    if (!siblings.has(candidate.toLowerCase())) return candidate;
  }
}
