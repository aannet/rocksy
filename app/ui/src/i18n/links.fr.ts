import type { Entry } from "./types";

const fr = {
  "links.cmdShow": "Afficher les liens de la note (entrants et sortants)",
  "links.cmdUnresolved": "Liens non résolus",
  "links.title": "Liens de la note",
  "links.noteNotFound": "Note introuvable : {target}",
  "links.networkRefused": "Lien vers un chemin réseau : non ouvert ({target})",
  "links.notOpened": "Lien non ouvert : {detail}",
  "links.noVault": "Aucun vault ouvert : les liens sont calculés dans un vault.",
  "links.noNote": "Aucune note active.",
  "links.outside": "Fichier hors vault : ses liens ne sont pas indexés.",
  "links.unavailable": "Liens indisponibles : {message}",
  "links.incoming": "Liens entrants",
  "links.outgoing": "Liens sortants",
  "links.preparing": "Index en préparation…",
  "links.noIncoming": "Aucune note ne pointe vers celle-ci.",
  "links.noOutgoing": "Cette note ne contient aucun lien.",
  "links.unresolvedCount": { one: "{count} non résolu", other: "{count} non résolus" },
  "links.unresolved": "non résolu",
  "links.targetMissing": "Cible introuvable dans le vault",
  "links.embed": "embed",
  "links.count": { one: "{count} lien", other: "{count} liens" },
  "links.pickerNoVault": "Aucun vault ouvert",
  "links.pickerFailed": "Liens non résolus indisponibles : {message}",
  "links.pickerPlaceholder": { one: "Liens non résolus ({count} cible)…", other: "Liens non résolus ({count} cibles)…" },
  "links.pickerPlaceholderTop": "Liens non résolus (les {count} cibles les plus citées)…",
  "links.pickerEmpty": "Aucun lien non résolu",
  "links.pickerFooter": "Entrée : ouvrir la première note source",
} satisfies Record<`links.${string}`, Entry>;

export default fr;
