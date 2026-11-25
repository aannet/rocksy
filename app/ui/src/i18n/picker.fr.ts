import type { Entry } from "./types";

const fr = {
  "picker.ribbonQuickOpen": "Ouvrir une note (Ctrl+O)",
  "picker.ribbonPalette": "Palette de commandes (Ctrl+P)",
  "picker.quickPlaceholder": "Ouvrir une note…",
  "picker.quickPlaceholderNoVault": "Aucun vault ouvert : onglets ouverts, ou Entrée pour choisir un fichier",
  "picker.quickEmpty": "Aucun fichier ne correspond",
  "picker.noVault": "Aucun vault ouvert",
  "picker.fileCount": { one: "{count} fichier", other: "{count} fichiers" },
  "picker.palettePlaceholder": "Exécuter une commande…",
  "picker.paletteEmpty": "Aucune commande",
  "picker.vaultEmpty": "Aucun vault",
  "picker.navigate": "naviguer",
  "picker.open": "ouvrir",
  "picker.close": "fermer",
  "picker.keyEnter": "Entrée",
  "picker.keyEscape": "Échap",
} satisfies Record<`picker.${string}`, Entry>;

export default fr;
