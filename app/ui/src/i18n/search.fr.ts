import type { Entry } from "./types";

const fr = {
  "search.cmdShow": "Rechercher dans le vault",
  "search.cmdClear": "Effacer le surlignage de recherche",
  "search.shortcut": "Ctrl+Maj+F",
  "search.ribbon": "Rechercher dans le vault ({keys})",
  "search.placeholder": "Rechercher dans le vault…",
  "search.syntax": "Syntaxe : mots (tous requis), \"expression exacte\", -mot, path:dossier, tag:projet/alpha",
  "search.highlight": "Surligner les termes dans la note",
  "search.failed": "Recherche impossible : {message}",
  "search.noVault": "Aucun vault ouvert : la recherche porte sur les notes d'un vault.",
  "search.preparing": "Index de recherche en préparation…",
  "search.preparingWait": "Index de recherche en préparation… La recherche se lancera dès qu'il sera prêt.",
  "search.helpAll": "Tous les mots sont requis ; le dernier mot est un début de mot.",
  "search.helpPhrase": "\"expression exacte\"",
  "search.helpExcludeSyntax": "-mot",
  "search.helpExclude": "{syntax} pour exclure",
  "search.helpPathSyntax": "path:dossier",
  "search.helpPath": "{syntax} pour restreindre aux chemins",
  "search.helpTagSyntax": "tag:projet/alpha",
  "search.helpTag": "{syntax} pour restreindre à un tag",
  "search.fileCount": { one: "{count} fichier", other: "{count} fichiers" },
  "search.duration": "{ms} ms",
  "search.shownCount": { one: "{count} premier affiché", other: "{count} premiers affichés" },
  "search.noResult": "Aucun résultat pour « {query} »",
} satisfies Record<`search.${string}`, Entry>;

export default fr;
