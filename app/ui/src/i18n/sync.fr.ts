import type { Entry } from "./types";

const fr = {
  "sync.openTooLarge": "Fichier trop volumineux : Rocksy n'ouvre pas les fichiers de plus de 50 Mo",
  "sync.openNetwork": "Chemin réseau refusé : ce fichier n'est pas chargé",
  "sync.openNotAllowed": "Ouverture refusée : ce fichier n'est ni dans un vault enregistré, ni un fichier que vous avez ouvert, ni à côté d'un tel fichier",
  "sync.openRefused": "Ouverture refusée",
  "sync.openNotFound": "Fichier introuvable",
  "sync.openNotUtf8": "Ce fichier n'est pas en UTF-8 : il n'est pas ouvert (aucune conversion silencieuse)",
  "sync.openFailed": "Erreur de lecture",
  "sync.saveReadOnly": "Enregistrement refusé : ce fichier est en lecture seule ({message})",
  "sync.saveNotAllowed": "Enregistrement refusé : ce fichier n'est ni dans un vault enregistré, ni un fichier que vous avez ouvert ({message})",
  "sync.saveRefused": "Enregistrement refusé : {message}",
  "sync.saveFailed": "Échec de l'enregistrement : {message}",
  "sync.reloadFailed": "Rechargement impossible : {message}",
  "sync.reloaded": "« {name} » rechargé (modifié sur le disque)",
} satisfies Record<`sync.${string}`, Entry>;

export default fr;
