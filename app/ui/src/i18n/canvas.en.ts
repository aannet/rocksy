import type { Translation } from "./types";
import type fr from "./canvas.fr";

const en: Translation<typeof fr> = {
  "canvas.unreadable": "Unreadable canvas",
  "canvas.imageMissing": "Image not loaded (not found in the vault): {file}",
  "canvas.refused": "Path refused (outside the vault): file not loaded.",
  "canvas.zoomOut": "Zoom out",
  "canvas.zoomIn": "Zoom in",
  "canvas.fit": "Fit",
  "canvas.zoom": "{value}%",
  "canvas.readOnly": "Read-only canvas",
  "canvas.nodeCount": { one: "{count} node", other: "{count} nodes" },
  "canvas.edgeCount": { one: "{count} link", other: "{count} links" },
  "canvas.droppedCount": { one: "{count} invalid item ignored", other: "{count} invalid items ignored" },
  "canvas.fileMissingVault": "Canvas file not found in the vault: {file}",
  "canvas.fileMissingFolder": "Canvas file not found in its folder: {file}",
};

export default en;
