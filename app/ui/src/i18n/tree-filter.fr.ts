// Filter field above the file tree (lot B).
import type { Entry } from "./types";

const fr = {
  "tree-filter.placeholder": "Filtrer les fichiers…",
  "tree-filter.tooltip": "Filtrer l'arborescence par nom ({keys})",
  "tree-filter.command": "Filtrer les fichiers de l'arborescence",
  "tree-filter.shortcut": "Ctrl+Maj+H",
  "tree-filter.empty": "Aucun fichier ni dossier ne correspond",
  "tree-filter.count": { one: "{count} résultat", other: "{count} résultats" },
} satisfies Record<`tree-filter.${string}`, Entry>;

export default fr;
