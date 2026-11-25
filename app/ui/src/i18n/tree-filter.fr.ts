// Filter field above the file tree (lot B).
import type { Entry } from "./types";

const fr = {} satisfies Record<`tree-filter.${string}`, Entry>;

export default fr;
