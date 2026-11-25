import type { Entry } from "./types";

const fr = {
  "dialog.cancel": "Annuler",
  "dialog.unsavedTitle": "« {name} » a des modifications non enregistrées",
  "dialog.whyDeleted": "Le fichier a été supprimé ou déplacé sur le disque.",
  "dialog.whyConflict": "Le fichier a changé sur le disque (conflit).",
  "dialog.whyFailed": "L'enregistrement a échoué.",
  "dialog.whyAutosaveOff": "L'enregistrement automatique est désactivé.",
  "dialog.discardClose": "Fermer sans enregistrer",
  "dialog.saveClose": "Enregistrer et fermer",
  "dialog.tabKept": "« {name} » n'a pas pu être enregistré : l'onglet reste ouvert",
  "dialog.issue": "{name} — {reason}",
  "dialog.issueDeleted": "fichier supprimé ou déplacé sur le disque",
  "dialog.issueConflict": "conflit avec la version du disque",
  "dialog.issueFailed": "échec de l'enregistrement",
  "dialog.issueManual": "modifications non enregistrées (enregistrement automatique désactivé)",
  "dialog.quitTitle": { one: "Un document n'est pas enregistré", other: "{count} documents ne sont pas enregistrés" },
  "dialog.quitOnlyConflicts": "Ces documents sont en conflit avec le disque : ils ne peuvent pas être enregistrés automatiquement. Annulez pour choisir dans le bandeau de chaque document, ou quittez sans les enregistrer.",
  "dialog.quitLoses": "Quitter maintenant perdrait ces modifications.",
  "dialog.quitKeepsConflicts": "Les documents en conflit ne seront pas écrasés par « Enregistrer et quitter ».",
  "dialog.discardQuit": "Quitter sans enregistrer",
  "dialog.saveQuit": "Enregistrer et quitter",
} satisfies Record<`dialog.${string}`, Entry>;

export default fr;
