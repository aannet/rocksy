// Right panel: outline, properties, tags, links and file information of the active document.
import type { Entry } from "./types";

const fr = {
  "right-panel.cmdToggle": "Panneau de la note (plan, propriétés, tags, liens)",
  "right-panel.close": "Fermer le panneau ({keys})",
  "right-panel.noDocument": "Aucun document actif.",
  "right-panel.waiting": "Chargement…",
  "right-panel.failed": "Le document n'a pas pu être ouvert.",
  "right-panel.outline": "Plan",
  "right-panel.properties": "Propriétés",
  "right-panel.tags": "Tags",
  "right-panel.info": "Fichier",
  "right-panel.noOutline": "Pas de plan pour ce type de fichier.",
  "right-panel.noHeading": "Aucun titre.",
  "right-panel.incomplete": "Plan incomplet : analyse en cours…",
  "right-panel.moreHeadings": { one: "{count} titre de plus non affiché", other: "{count} titres de plus non affichés" },
  "right-panel.noProperties": "Aucune propriété (pas de frontmatter).",
  "right-panel.unclosed": "Le frontmatter n'est pas fermé.",
  "right-panel.emptyFrontmatter": "Aucune propriété dans le frontmatter.",
  "right-panel.moreProperties": { one: "{count} propriété de plus non affichée", other: "{count} propriétés de plus non affichées" },
  "right-panel.noTag": "Aucun tag.",
  "right-panel.tagsError": "Tags indisponibles : {message}",
  "right-panel.moreTags": { one: "{count} tag de plus non affiché", other: "{count} tags de plus non affichés" },
  "right-panel.path": "Chemin",
  "right-panel.vaultPath": "Dans le vault",
  "right-panel.words": "Mots",
  "right-panel.chars": "Caractères",
  "right-panel.modified": "Modifié le",
} satisfies Record<`right-panel.${string}`, Entry>;

export default fr;
