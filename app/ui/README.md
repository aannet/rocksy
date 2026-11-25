# Rocksy — interface (spike A, base de la 0.1)

Frontend Vite + TypeScript + CodeMirror 6, sans framework (DOM direct). Il parle au cœur Rust uniquement par `src/backend.ts`, qui suit `../CONTRACT.md`.

## Commandes

```sh
npm install
npm run dev      # navigateur ordinaire, backend simulé
npm run build    # vérification TypeScript puis build dans dist/ (chemins relatifs)
npm test         # tests unitaires (vitest)
tools/run.sh perf scale shell   # scénarios dans Edge headless (voir plus bas)
```

Sous Tauri, l'interface utilise l'API globale (`withGlobalTauri`) : `window.__TAURI__.core.invoke`, `event.listen`, `core.convertFileSrc`. Rien de `@tauri-apps/api` n'est embarqué. Le backend simulé est choisi quand `window.__TAURI_INTERNALS__` n'existe pas ; il vit dans un chunk séparé, jamais chargé dans l'app.

## Architecture

| Fichier | Rôle |
|---|---|
| `src/main.ts` | Ordre de démarrage : `startup_info`, ouverture du fichier (premier `argFiles`, sinon `session.activeTab` ; `StartupInfo.firstFile` évite le `read_file` quand il correspond), `log_timing("editor-ready")`, puis seulement `open_vault` et `build_tags` (lancés ensemble), panneaux et extensions |
| `src/backend.ts` | Interface `Backend`, implémentation Tauri, sélection du backend |
| `src/mock/` | Backend simulé : vault en mémoire, note d'environ 320 Ko, arbre de taille réglable, tags, délais, images fabriquées |
| `src/app.ts` | Coque : volets, onglets, session, vaults, commandes, barre d'état, bandeaux |
| `src/docsync.ts` | Sans DOM, testé : enregistrement (attente de l'enregistrement en cours, nouvelles tentatives après une erreur `io` : 2 s, 5 s, 15 s puis 30 s), rechargement, conflits (`save`, `external`, `deleted`), lecture seule, séquence de fermeture (`close-requested` → `close_ack` → enregistrements attendus → dialogue si besoin → `quit`) |
| `src/eol.ts` | Fins de ligne et BOM : fichier homogène réécrit tel quel ; fichier mixte conservé ligne par ligne (lignes inchangées en tête et en queue : fin d'origine ; lignes modifiées ou ajoutées : fin majoritaire) |
| `src/names.ts` | Règles de noms des opérations sur les fichiers (partagées avec le cœur) |
| `src/dialog.ts` | Dialogues de l'application (fermeture avec modifications non enregistrées, saisie d'un nom) ; jamais `window.confirm` |
| `src/contextmenu.ts` | Menu contextuel de l'arborescence : registre des entrées (chaque lot ajoute les siennes) et élément de menu |
| `src/moveactions.ts` | Entrées « couper », « coller », « renommer » du menu et dialogue de renommage (sans DOM) |
| `src/title.ts`, `src/editor/titlewidget.ts` | Titre éditable au-dessus d'une note : règles (sans DOM, testées) et widget de l'éditeur qui dessine le champ ; le renommage est celui de `src/fileops.ts` |
| `src/copyactions.ts` | Entrées « copier » et « dupliquer » du menu, collage d'une copie, dialogue de copie incomplète (sans DOM) |
| `src/treeactions.ts`, `src/newname.ts` | Entrées « nouvelle note », « nouveau dossier », « copier le chemin », « afficher dans l'Explorateur » ; contrôle d'un nom saisi contre l'arborescence (sans DOM) |
| `src/shortcuts.ts` | Déclarations des raccourcis de l'application, correspondance clavier, noms de touches traduits |
| `src/shortcutsview.ts` | Liste des raccourcis (`view.shortcuts`), en lecture seule, chargée à la première ouverture |
| `src/treefilter.ts` | Filtre de l'arborescence : correspondance des noms et construction des lignes (sans DOM) |
| `src/vaultevents.ts` | Filtre des événements d'index par vault |
| `src/i18n/` | Langues de l'interface (français, anglais) : un catalogue par fonction et par langue, `index.ts` pour le choix, la recherche, les pluriels et les nombres (voir « Langues ») |
| `src/editor/mdlang.ts` | Grammaire : `@lezer/markdown` + GFM + frontmatter, wikilinks, embeds, `==surligné==`, tags |
| `src/editor/livepreview.ts` | Live Preview : décorations en ligne limitées au viewport (plugin de vue) et blocs (tableaux, frontmatter et callouts repliés, Mermaid) dans un champ d'état |
| `src/editor/syntax.ts` | Logique pure du Live Preview (callouts, tableaux, Markdown en ligne des cellules, listes) |
| `src/editor/editor.ts` | Fabrique d'état CM6, raccourcis, coloration |
| `src/editor/extras.ts` | Chargé après le premier rendu : recherche/remplacement, autocomplétion `[[` et `#` |
| `src/editor/langs.ts` | Langages des blocs de code, chacun derrière un import dynamique |
| `src/sidebar.ts` | Arbre virtualisé et panneau des tags (chargé après l'éditeur) |
| `src/searchpanel.ts` | Recherche plein texte (Ctrl+Maj+F), dans le même chunk paresseux que le panneau latéral |
| `src/rightpanel.ts`, `src/rightpanelmodel.ts`, `src/linkspanel.ts` | Panneau de droite (plan, propriétés, tags, liens, informations du fichier), chunk paresseux ; le modèle, sans DOM et testé, décide quoi calculer et quand |
| `src/rightpanelprefs.ts` | Ouverture et largeur du panneau de droite (chargé au démarrage pour réserver la colonne) |
| `src/outline.ts`, `src/noteinfo.ts` | Logique pure : titres, propriétés, tags, comptage des mots (partagé avec la barre d'état) |
| `src/excerpt.ts` | Logique pure : segments surlignés depuis des plages UTF-16, repli casse/accents, analyse de requête, groupement |
| `src/editor/termhl.ts` | Surlignage des termes de la dernière recherche dans la note ouverte |
| `src/picker.ts` | Sélecteur flou : Ctrl+O, Ctrl+P, choix du vault |
| `src/canvas.ts` | Visionneuse `.canvas` en lecture seule |
| `src/resolve.ts`, `fuzzy.ts`, `tagtree.ts`, `paths.ts` | Logique pure testée : liens et images, recherche floue, arbre des tags, chemins |

Choix à connaître :

- La grammaire est construite sur `@lezer/markdown` directement, pas sur `@codemirror/lang-markdown`, pour ne pas embarquer les grammaires HTML/CSS/JS au démarrage. La continuation des listes (Entrée) est donc réécrite ici.
- Un fichier passé en ligne de commande s'ouvre seul : le vault de la session n'est pas chargé (il reste noté dans la session et se charge si l'on active un de ses onglets).
- Les images distantes (`http…`) ne sont pas chargées : aucun appel réseau.
- Le correcteur orthographique du WebView est désactivé dans l'éditeur.
- Préférences d'interface (ouverture, largeur et repli des panneaux, repli des dossiers, enregistrement automatique, langue `rocksy.lang`) dans `localStorage`, jamais dans le vault.

## Langues

Règles : `../../docs/specs/i18n.md`. Pour ajouter une chaîne : l'écrire dans `src/i18n/<fonction>.fr.ts` (clé `fonction.element`) puis dans `<fonction>.en.ts` (un oubli fait échouer `npm run build`), et la lire avec `t(clé, { nom })`, ou `tn(clé, nombre)` pour une chaîne comptée (formes `one` et `other`). Les nombres passent par `formatNumber`. Dans du HTML, la chaîne est échappée. Aucune chaîne n'est lue au niveau d'un module. Les phrases CodeMirror sont dans le catalogue `editor`, reliées par `PHRASE_KEYS` (`src/editor/extras.ts`). La langue choisie (`rocksy.lang`) s'applique au démarrage suivant ; commande de palette `view.language`. Les tests partent en français (`tests/setup.ts`).

## Raccourcis

Ctrl+S enregistrer · Ctrl+Maj+F rechercher dans le vault · Ctrl+Maj+H filtrer l'arborescence · Ctrl+Maj+B panneau de droite · Ctrl+O ouvrir une note · Ctrl+P palette · Ctrl+W fermer l'onglet · Ctrl+Tab onglet suivant · Ctrl+E Live Preview / source · Ctrl+\ deux volets · Ctrl+F rechercher · Ctrl+B / Ctrl+I gras / italique · Ctrl+clic sur un tag : panneau des tags. La liste complète est dans l'application : palette, « Raccourcis clavier ».

Règles : `../../docs/specs/keyboard-shortcuts.md`. Un raccourci d'application se déclare en une ligne dans `APP_SHORTCUTS` (`src/shortcuts.ts`) sous l'identifiant de sa commande ; il est sans effet et non listé tant que la commande n'existe pas. Les modificateurs sont exacts. Raccourcis d'éditeur de Rocksy : `ROCKSY_EDITOR_KEYS` (`src/editor/editor.ts`). Touches d'une liste, d'un champ ou d'un dialogue : ajouter leurs lignes à `FIELD_KEYS` (`src/shortcutsview.ts`), un test compare avec les sources.

## Tests dans Edge headless

Il n'y a pas de navigateur sous WSL. `tools/run.sh <scénario>…` copie `dist/` et `tools/` dans `C:\Users\aleca\rocksy-test\ui\`, puis `tools/drive.py` (Python de Windows, bibliothèque standard) pilote Edge headless par le protocole DevTools : vraies frappes clavier, clics, captures. Les résultats sont dans `C:\Users\aleca\rocksy-test\ui\shots\` (`<scénario>.json` et PNG).

| Scénario | Ce qu'il vérifie |
|---|---|
| `f1`, `f1b` | Live Preview en ligne, curseur dans un élément, sélection, case à cocher, recherche, callouts |
| `f2` | Frontmatter, tableau, code coloré, images, clic dans un tableau |
| `mermaid` | Rendu Mermaid (Pele), erreur de syntaxe, retour au source |
| `edit` | Flèches dans un tableau, continuation de liste, gras, Ctrl+S, lien vers un titre, enregistrement automatique désactivé |
| `shell` | Ctrl+O, Ctrl+P, autocomplétion, conflit, rechargement, `open-files`, clic milieu, deux volets, ajout de vault |
| `scale` | Arbre de ~19 000 entrées, Ctrl+O, panneau des tags, fragment surligné |
| `misc` | Fichier hors vault, canvas, premier lancement, mode source |
| `search` | Recherche : état « en préparation », résultats, navigation clavier, ouverture à la ligne, syntaxe, latence |
| `links` | Liens entrants et sortants dans le panneau de droite, mise à jour après enregistrement, image, fichier hors vault, liens non résolus |
| `right-panel` | Panneau de droite : raccourci, plan (texte non enregistré, clics, grande note), propriétés, tags, informations, hors vault, canvas, image, volets, dernier onglet fermé, texte hostile, largeur, persistance après rechargement |
| `perf` | Note de ~320 Ko : démarrage et latence de frappe à quatre endroits |
| `close` | Fermeture : `close_ack` immédiat, enregistrements attendus avant `quit`, dialogue si échec / conflit / enregistrement automatique désactivé, demandes répétées, fermeture d'onglet pendant un enregistrement, nouvelle tentative automatique |
| `readonly` | Lecture seule (`FileContent.readOnly`), chemin refusé, fichier trop gros, liens et images en chemin réseau |
| `reload` | Frappe pendant un rechargement, fichier supprimé, `tree-updated` sans changement de chemins, événements d'un autre vault, panneau des liens et `linksGeneration`, filtre des tags en cache, écouteurs du canvas, `close_vault`, `firstFile` |
| `security` | Canvas hostile, cellule de tableau pathologique |
| `treefilter` | Filtre de l'arborescence : frappe, dossiers, Échap, Entrée, Ctrl+Maj+H, palette, mise à jour de l'arbre, changement de vault, durée par frappe sur ~19 000 entrées |
| `treemenu` | Menu de l'arborescence : clic droit, clavier, fermetures, position, nouvelle note et nouveau dossier, refus de nom, copie et affichage (simulés), anglais |
| `title` | Titre éditable : au-dessus du frontmatter, nom refusé, Échap, Entrée, clic ailleurs, changement d'onglet, perte du focus de la fenêtre (simulée), longue note et défilement, hors vault |
| `i18n` | Les deux langues : textes de l'interface en anglais (aucun français hors contenu), sélecteur, application au démarrage suivant sans rechargement |

App réelle (WebView2 + cœur Rust) : `tools/run-app.sh <scénario>…` joue les scénarios de `tools/app/` (`it-*` pour la 0.1, `is-*` pour la recherche et les liens, `a5-*` pour les correctifs d'audit de la 0.2.1, `tf-x20` pour le filtre de l'arborescence, `e2-files` pour les commandes de création et leurs refus, `e-treemenu` pour le menu de l'arborescence (presse-papiers et explorateur remplacés dans la page), `g-rename` et `g-treemenu` pour le renommage et le déplacement avec réécriture des liens (palette et menu), `h-title` pour le titre éditable, `h-latency` pour la latence de saisie avec lui et `h-scroll` pour le défilement (restauration et saut à une ligne), `right-panel` pour le panneau de droite) avec un profil `ROCKSY_DATA_DIR` neuf sous le dossier d'essai ; résultats dans `...\ui\shots-app\`. L'exe joué est par défaut celui de `rocksy-test\wip` (jamais celui de `bin`, qu'Alec utilise). Variables (chemins Windows) : `ROCKSY_EXE` (exe à essayer), `ROCKSY_IT` (dossier d'essai : profils et copies de travail, par défaut `rocksy-test\it`), `ROCKSY_VAULTS` (dossier visé par `T.ref()` : y mettre des copies pour ne jamais ouvrir les vaults de référence). À la fin de chaque scénario, le pilote relève les violations de la politique de sécurité du contenu (`window.rocksyCsp`, aucune attendue ; `"allowCspLog": true` dans un scénario qui injecte volontairement du contenu hostile), les erreurs de console et les requêtes sorties de l'application.

Langue : le réglage de scénario `app.lang` (`fr` par défaut, ou `en`) fixe la langue système de la WebView (`--lang`) ; `i18n-en` et `i18n-fr` vérifient les deux langues, la détection et le changement.

Ce que ces scénarios ne couvrent pas, parce qu'un profil isolé est sa propre instance et que l'ajout de vault y est libre : le second lancement absorbé par l'instance en cours, le refus d'`add_vault` pour un dossier non choisi dans le dialogue (couvert par les tests du cœur et du backend simulé), les dialogues natifs, le glisser-déposer. Les fichiers hors vault qu'un scénario doit modifier sont passés en arguments de ligne de commande (`app.args`) : un fichier voisin ouvert par son chemin est en lecture seule.

Paramètres d'URL du backend simulé : `lang=fr|en` (écrit `rocksy.lang` à la création du backend ; le pilote ajoute `lang=fr` à toute navigation `{DIST}` sans `lang`), `panel=0|1` (panneau de droite fermé ou ouvert, largeur et replis par défaut ; le pilote ajoute `panel=0` à la première navigation d'un scénario), `tree=<entrées>`, `start=session|arg|fresh|novault`, `open=<chemin relatif au vault>`, `delay=<facteur>`, `bigkb=<Ko>`, `searchdelay=<ms>` (délai avant `searchReady`), `firstfile=0` (pas de `StartupInfo.firstFile`). Dans la console : `rocksy` (l'app), `rocksyMock` (journal des appels, `touch(path, texte)` pour simuler une modification externe, `remove(path)` une suppression, `setFile(path, texte, taille?)`, `textOf(path)`, `allowOpened(path)`, `failSaves` (erreurs injectées), `saveDelayMs`, `readDelayMs`, `emit(événement, charge)`, par exemple `emit('close-requested', null)` ; pour les opérations sur les fichiers : `indexReady`, `opDelayMs`, `revealed`, `copied`, sans presse-papiers ni explorateur réels).

Le backend simulé applique le contrat, refus compris : chemins hors des vaults enregistrés et des fichiers ouverts explicitement (`invalid`), `readOnly`, enregistrement des seuls `.md` / `.markdown`, 50 Mio, `limit` plafonné à 1000, `vault` dans les événements d'index, ordre de `tags_list` identique à celui du cœur.

## Écarts et points ouverts par rapport au contrat

- Liens externes : `open_external(url)` (http, https, mailto) sous Tauri ; `window.open` en mode navigateur seulement.
- Recherche : l'appel `search` part 80 ms après la dernière frappe ; `unresolved_links` est appelé avec `limit: 5000` ; les positions (`line`, `col`, `len`) comptent le BOM, que l'éditeur retire (compensé sur la ligne 0).
- Liens du panneau de droite : redemandés seulement quand le vault, la note ou `linksGeneration` changent (après un enregistrement qui modifie des liens, `index-ready` apporte la nouvelle génération) ; le DOM n'est remplacé que si le résultat diffère.
- Filtre des tags : la liste complète (`tags_list("")`) est mise en cache et filtrée en mémoire avec la règle du cœur (`filterTagLibrary`, test de parité) ; elle est invalidée par `tags-ready`, `index-ready`, un enregistrement et un changement de vault.
- `unresolved_links` est appelé avec `limit: 1000` (plafond du contrat) : dans un vault qui a plus de 1000 cibles non résolues, seules les plus citées sont listées.
- Fins de ligne et BOM : l'interface renvoie à `save_file` le texte avec les fins de ligne d'origine et le BOM s'il y en avait un. Vérifié dans l'app réelle (version 0.2.0) sur des fichiers LF, CRLF, avec BOM, et sans saut de ligne final : seule la ligne modifiée change sur disque. Fichier aux fins de ligne mixtes : conservé tel quel, les lignes modifiées ou ajoutées prennent la fin majoritaire (`src/eol.ts`, tests unitaires ; pas encore vérifié dans l'app réelle).
- `log_timing("editor-ready", ms)` : `ms` est compté depuis `processStartMs`. Deux jalons en plus : `editor-ready-since-navigation`, `editor-painted-since-navigation`, puis `tree-ready`. Jalons fins, en ms depuis la navigation, envoyés en un lot après la première image peinte : `ui-script-start`, `ui-backend-ready`, `ui-startup-info`, `ui-file-read`, `ui-state-created`, `ui-events-wired`, `ui-vault-requested`, `ui-first-frame`, `ui-nav-response-end`, `ui-nav-dom-content-loaded`, `ui-tree-received`, `ui-tree-applied` ; `ui-first-file-prefetched` vaut 1 quand `firstFile` a servi, 0 sinon (ce n'est pas une durée).
