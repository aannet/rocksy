import type { Entry } from "./types";

const fr = {
  "canvas.unreadable": "Canvas illisible",
  "canvas.imageMissing": "Image non chargée (introuvable dans le vault) : {file}",
  "canvas.refused": "Chemin refusé (hors du vault) : fichier non chargé.",
  "canvas.zoomOut": "Zoom arrière",
  "canvas.zoomIn": "Zoom avant",
  "canvas.fit": "Ajuster",
  "canvas.zoom": "{value} %",
  "canvas.readOnly": "Canvas en lecture seule",
  "canvas.nodeCount": { one: "{count} nœud", other: "{count} nœuds" },
  "canvas.edgeCount": { one: "{count} lien", other: "{count} liens" },
  "canvas.droppedCount": { one: "{count} élément invalide ignoré", other: "{count} éléments invalides ignorés" },
  "canvas.fileMissingVault": "Fichier du canvas introuvable dans le vault : {file}",
  "canvas.fileMissingFolder": "Fichier du canvas introuvable dans son dossier : {file}",
} satisfies Record<`canvas.${string}`, Entry>;

export default fr;
