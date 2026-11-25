// File tree filter (docs/specs/tree-filter.md): name matching and row building, apart from the DOM.
// Works on the nodes the sidebar already holds: no backend call, no file read.
import { foldText } from "./excerpt";
import { extname } from "./paths";

export interface FilterNode<N> {
  path: string;
  name: string;
  children: N[] | null;
  /** Folded displayed name, computed at the first filtering of this tree and kept with the node. */
  folded?: string;
}

export interface FilterResult<N> {
  /** Rows to show, in tree order. */
  rows: N[];
  /** Paths of the folders open: meaningful for the listed ones. */
  open: Set<string>;
  /** Number of matching files and folders, those hidden by a folder the user closed included. */
  matches: number;
  /** First matching file in tree order, or null. */
  first: N | null;
}

/** The name of a file as the tree shows it: without the extension for a `.md` file. */
export function displayName(name: string): string {
  return extname(name) === "md" ? name.slice(0, -3) : name;
}

/** Comparison form of a name or of a query word: case, accents (composed or not) and ligatures are ignored. */
export function foldName(s: string): string {
  return foldText(s.normalize("NFC")).replace(/œ/g, "oe").replace(/æ/g, "ae");
}

/** Folded words of a query; none for an empty or blank query. */
export function queryWords(query: string): string[] {
  const q = query.trim();
  return q ? q.split(/\s+/).map(foldName) : [];
}

export const noResult = <N>(): FilterResult<N> => ({ rows: [], open: new Set(), matches: 0, first: null });

/**
 * Matches and their ancestor folders. A folder with a matching descendant is open, any other is closed, unless
 * `folds` (the folders the user opened or closed while filtering) says otherwise. An opened folder without a
 * matching descendant shows all its children.
 */
export function filterTree<N extends FilterNode<N>>(roots: N[], words: string[], folds: ReadonlyMap<string, boolean> = new Map()): FilterResult<N> {
  const out = noResult<N>();
  const { rows, open } = out;
  const matches = (n: N) => {
    const name = (n.folded ??= foldName(n.children ? n.name : displayName(n.name)));
    for (const w of words) if (!name.includes(w)) return false;
    return true;
  };
  const showAll = (list: N[]) => {
    for (const n of list) {
      rows.push(n);
      if (n.children && folds.get(n.path)) {
        open.add(n.path);
        showAll(n.children);
      }
    }
  };
  /** Appends the matches of `list` and their ancestors; true when there is at least one. */
  const walk = (list: N[]): boolean => {
    let any = false;
    for (const n of list) {
      const self = matches(n);
      if (self) out.matches++;
      if (!n.children) {
        if (self) {
          rows.push(n);
          out.first ??= n;
          any = true;
        }
        continue;
      }
      const at = rows.length;
      rows.push(n);
      const below = walk(n.children);
      if (!self && !below) {
        rows.length = at;
        continue;
      }
      any = true;
      if (folds.get(n.path) ?? below) {
        open.add(n.path);
        if (!below) showAll(n.children);
      } else rows.length = at + 1;
    }
    return any;
  };
  walk(roots);
  return out;
}

/** The query and the temporary folder state. Neither is stored. */
export class TreeFilter {
  private words: string[] = [];
  private folds = new Map<string, boolean>();

  get active(): boolean {
    return this.words.length > 0;
  }

  /** Takes the text of the field; true when the words changed, which forgets the folders opened or closed. */
  set(query: string): boolean {
    const words = queryWords(query);
    if (words.length === this.words.length && words.every((w, i) => w === this.words[i])) return false;
    this.words = words;
    this.folds.clear();
    return true;
  }

  /** Opens or closes a folder until the query changes. */
  fold(path: string, open: boolean): void {
    this.folds.set(path, open);
  }

  apply<N extends FilterNode<N>>(roots: N[]): FilterResult<N> {
    return filterTree(roots, this.words, this.folds);
  }
}
