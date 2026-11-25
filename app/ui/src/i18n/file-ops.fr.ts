// File operations: move, rename, create, delete (lots E to J).
import type { Entry } from "./types";

const fr = {
  "file-ops.newNote": "Nouvelle note",
  "file-ops.newFolder": "Nouveau dossier",
  "file-ops.copyPath": "Copier le chemin",
  "file-ops.copyRelativePath": "Copier le chemin relatif",
  "file-ops.reveal": "Afficher dans l'Explorateur",
  "file-ops.untitled": "Sans titre",
  "file-ops.untitledFolder": "Nouveau dossier",
  "file-ops.create": "Créer",
  "file-ops.cancel": "Annuler",
  "file-ops.pathCopied": "Chemin copié dans le presse-papiers.",
  "file-ops.relativePathCopied": "Chemin relatif copié dans le presse-papiers.",
  "file-ops.nameEmpty": "Saisissez un nom.",
  "file-ops.nameTooLong": "Nom trop long (255 caractères au plus, extension comprise).",
  "file-ops.nameControl": "Le nom contient un caractère de contrôle.",
  "file-ops.nameForbidden": "Caractères interdits : < > : \" / \\ | ? *",
  "file-ops.nameLinkChar": "Caractères interdits, car ils cassent les liens : # ^ [ ]",
  "file-ops.nameLeadingDot": "Le nom ne peut pas commencer par un point.",
  "file-ops.nameEdgeSpace": "Le nom ne peut pas commencer ni finir par une espace.",
  "file-ops.nameTrailingDot": "Le nom ne peut pas finir par un point.",
  "file-ops.nameReserved": "Ce nom est réservé par Windows.",
  "file-ops.namePathTooLong": "Chemin complet trop long (259 caractères au plus).",
  "file-ops.nameExists": "Ce nom est déjà pris dans ce dossier.",
  "file-ops.errNotListed": "La liste des fichiers n'est pas encore à jour : réessayez dans un instant.",
  "file-ops.errBusy": "Une autre opération sur les fichiers est en cours : réessayez dans un instant.",
  "file-ops.errProtected": "Rocksy n'agit pas sur cet élément (élément masqué, lien, hors du vault ouvert ou liste pas encore à jour).",
  "file-ops.errTarget": "Cet élément ne convient pas pour cette opération.",
  "file-ops.errName": "Nom refusé : {message}",
  "file-ops.errGone": "Cet élément n'existe plus sur le disque.",
  "file-ops.noteFailed": "Impossible de créer la note : {message}",
  "file-ops.folderFailed": "Impossible de créer le dossier : {message}",
  "file-ops.copyFailed": "Impossible de copier le chemin : {message}",
  "file-ops.revealFailed": "Impossible d'ouvrir l'Explorateur de fichiers : {message}",
} satisfies Record<`file-ops.${string}`, Entry>;

export default fr;
