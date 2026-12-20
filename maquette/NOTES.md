# Maquette de l'interface d'Oxcad — notes

*20/12/2026, agent (Claude Opus 5.5). But : une maquette que Bryan ajuste, puis que la vraie interface (egui + wgpu) respecte.*

## Ouvrir la maquette

- Ouvrir `maquette/index.html` dans un navigateur récent (Firefox, Chrome). Pas de serveur nécessaire.
- La vue 3D a besoin d'Internet : three.js (r147) vient d'un CDN (jsdelivr, puis unpkg en secours). Sans Internet, tout le reste marche et un message remplace la vue 3D.
- Raccourci : `index.html#bracket` ouvre directement l'écran de l'équerre.
- **Non vérifié dans un navigateur** : je n'en avais pas. Le code a été relu (par moi et par un second agent), mais c'est à Main de l'ouvrir et de regarder la console.

## Ce qu'on peut cliquer

| Où | Quoi |
|---|---|
| Accueil | Nouvelle pièce (boîte : nouveau projet / rattacher / passer → « Sans titre »), projets récents dépliables, dossier des projets. Seul `bracket.part` s'ouvre. |
| Barre du haut | Fichier, enregistrer, annuler/rétablir, fil d'Ariane (cliquer sur le projet pour le renommer), pastille « Agent connecté (MCP) », Texte (afficher/masquer, Ctrl+E), FR/EN, thème clair/sombre, menu **Maquette** (états à simuler). |
| Barre d'outils | 5 onglets : Esquisse, Fonctions, Morceaux, Évaluer, Exporter. Chaque onglet a une phrase d'explication à droite. |
| Arbre | Pièce, Morceaux, Paramètres, Origine et plans, puis les fonctions avec leur nom, leur type et la valeur clé (« inner_round · Congé · R6 »). L'esquisse se déplie : ses traits a…f. Clic droit : modifier, voir le texte, renommer (F2), supprimer (Suppr). Double-clic : renommer. |
| Panneau de champs | Les champs de la fonction sélectionnée, groupés comme une boîte SolidWorks. Chaque champ affiche le **nom du champ dans le texte** (`radius`) à droite. En bas : les lignes exactes du fichier. |
| Vue 3D | Équerre calculée depuis le texte (esquisse évaluée, congés exacts, trous). Survol : nom stable de la face. Clic : sélection (carte en haut à gauche, avec « copier le nom »). Ctrl+clic : ajouter. Double-clic : ouvre la fonction qui a créé la face. |
| Texte | Éditable, coloré. Le bloc de la fonction sélectionnée est surligné, la ligne modifiée clignote, les lignes qui citent la face sélectionnée sont teintées en orange. Cliquer dans un bloc sélectionne la fonction. |
| Compte rendu | Vue lisible (pièce, fonctions, contrôles, avertissements) ou **texte brut** exact que lit l'IA. Les erreurs sont cliquables (vont à la ligne). |
| Assistant IA | État de la connexion MCP, ce que l'agent voit (`get_selection`), proposition en attente avec diff, journal. Pas de chat. |

**Scénarios à essayer** :
1. Sélectionner `inner_round`, taper `8` dans Rayon puis Entrée → la maquette demande : « Changer inner_r = 8 » (affecte aussi `outer_round`) ou « Valeur fixe 8 ici seulement ». La ligne change dans le texte, la pièce se reconstruit.
2. Dans le texte, remplacer `radius: inner_r` par `radius: 3` → le panneau et la 3D suivent.
3. Paramètres → `leg = 70` : toute l'équerre s'allonge, les noms de faces restent.
4. Menu Maquette → « Simuler une erreur » : rayon 50 → erreur E0507 avec la piste « essayez radius: 46 », la vue garde la dernière version valide.
5. Menu Maquette → « Simuler une proposition de l'agent » : renfort fantôme vert dans la vue, diff dans l'onglet Assistant IA, Accepter/Refuser.
6. Menu Maquette → « État : morceaux séparés à l'export » : ajoute un renfort en morceau à part (`body: new "rib"`, en orange) et ouvre la boîte « fusionner ou pièces séparées (assemblage) ».
7. Onglet Fonctions → Congé, puis cliquer deux faces voisines dans la vue : le champ Arêtes s'écrit `edge_between(…)` ; ✓ ajoute le bloc au texte.
8. Onglet Évaluer → Mesurer, cliquer `base.side(c)` et `base.side(a)` → distance 4 mm.

## Choix d'ergonomie (et pourquoi)

1. **Arbre et panneau côte à côte, pas l'un à la place de l'autre.** Dans SolidWorks, la boîte de la fonction cache l'arbre (PropertyManager). Ici les deux sont visibles : on garde le contexte, et on voit quelle fonction on modifie.
2. **Le nom du champ du texte est écrit à côté de chaque libellé** (`Rayon … radius`). C'est le lien visible entre le panneau et le texte : on apprend le langage en cliquant.
3. **Modifications appliquées en direct**, avec Ctrl+Z, pour une fonction existante. Pas de ✓/✗ : le texte est la vérité, chaque changement est une révision. **Pour une nouvelle fonction**, au contraire, ✓/✗ comme SolidWorks : rien n'est écrit dans le texte avant de valider (aperçu du bloc en bas du panneau).
4. **Une valeur qui vient d'un paramètre n'est jamais écrasée en silence** (étude §2.8.3) : la maquette demande « changer le paramètre » ou « valeur fixe ici ».
5. **Arbre plus parlant que SolidWorks** : nom choisi (`inner_round`) + type (« Congé ») + valeur clé (« R6 »), au lieu de « Congé3 ». Les erreurs sont en rouge dans l'arbre, avec le message au survol.
6. **Noms de faces partout** : au survol, dans la carte de sélection, dans la barre d'état, dans ce que voit l'IA. Le tableau des traits de l'esquisse montre quelle face chaque trait nomme (`c → base.side(c)`).
7. **Le compte rendu a deux vues** : lisible en français, et le texte brut anglais que lit l'IA. Bryan voit exactement ce que l'agent reçoit.
8. **Erreur = on garde la dernière pièce valide**, avec un bandeau rouge et le message traduit depuis le code (E0507). Le moteur ne devine jamais.
9. **Suppression refusée si d'autres fonctions en dépendent**, avec la liste (étude §2.8). Sinon suppression directe + Ctrl+Z, sans boîte de confirmation.
10. **Souris proche de SolidWorks** : molette = zoom vers le curseur, bouton du milieu = rotation (Ctrl+milieu = déplacement). En plus, pour un portable : glisser avec le bouton gauche = rotation, clic droit glissé = déplacement. F = tout voir.
11. **Zones de sélection actives en rose** (comme les cases de sélection SolidWorks) : on voit quelle case attend un clic dans la vue.
12. **Couleurs par morceau seulement quand il y en a plusieurs** : un seul morceau = gris ; un morceau à part = orange. Cela rend visible la notion de morceau.
13. **Pas de chat** (décision de Bryan) : la pastille en haut dit si un agent est branché ; l'onglet Assistant IA montre ce qu'il voit et ses propositions (Accepter/Refuser), comme `get_selection` / `propose_edit` de l'étude §4.5.
14. **Menu « Maquette » séparé, en pointillés** : tout ce qui sert seulement à la démonstration y est rangé, pour ne pas le confondre avec la vraie interface.
15. **Traduction** : toutes les chaînes affichées passent par `t('clé')` (fichier `i18n.js`, français + anglais). Le bouton FR/EN le prouve. Dans le vrai logiciel : fichiers Fluent.

## Limites de la maquette (volontaires)

- Pas d'esquisse à la souris (les outils Esquisse affichent un message).
- La « géométrie » est calculée par un petit moteur JS (`model.js`) qui ne sait faire que : esquisses en traits droits, extrusions, congés sur arêtes parallèles à l'extrusion, trous dans le repère d'une face latérale, fusion de morceaux. Les chanfreins de 0,6 mm ne sont pas dessinés (comptés dans le compte rendu seulement). Enlèvement, révolution, Creuser et Garder le commun : le bloc est écrit, la forme n'est pas calculée (avertissement).
- Volume, masse, paroi mini : calculés pour de vrai sur cette géométrie (équerre : 10,73 cm³, 13,6 g en PETG à 1,27 g/cm³ ; l'étude disait 11,62 cm³ à titre d'illustration).
- Export : simulé (message avec les fichiers qui seraient produits).

## Questions pour Bryan

1. **Disposition** : arbre + panneau côte à côte à gauche, texte à droite. Préfères-tu le panneau **à la place de l'arbre** (comme SolidWorks), ou le texte **sous** la vue 3D ?
2. **Valider** : modifications en direct pour une fonction existante (Ctrl+Z), ✓/✗ pour une nouvelle. Ou veux-tu ✓/✗ partout, comme SolidWorks ?
3. **Repère des trous** : avec `u` mesuré depuis le **début du trait**, `leg / 2 - 8` met les trous de l'aile horizontale à 17 mm du bout, et ceux de l'aile verticale à 21 mm du bas. Les deux ailes ne sont pas symétriques. Faut-il mesurer `u` depuis le **milieu** du trait, ou depuis l'**angle** de la pièce ?
4. **Souris** : garder aussi « clic gauche glissé = rotation » (pratique sur portable), ou strictement comme SolidWorks (bouton du milieu seulement) ?
5. **Mot « morceau »** dans l'interface (et `body` dans le texte) : OK ? Et les trois outils « Fusionner / Creuser / Garder le commun » ?
6. **Enregistrement** : manuel (Ctrl+S, point orange « non enregistré ») comme ici, ou automatique à chaque révision (le texte est déjà versionné) ?
7. **Choix d'export retenu dans la pièce** : la maquette propose d'écrire `export_bodies: merge` dans le texte. Bonne idée, ou réglage du projet plutôt que de la pièce ?
8. **Nom du serveur MCP** : la maquette écrit `oxcad-mcp`. Les crates restent-elles en `cad-` ou passent-elles en `oxcad-` ?
9. **Noms automatiques** des nouvelles fonctions : `fillet1`, `hole1`, `merge1`… (anglais, comme le code). OK, ou faut-il un nom français à l'écran ?
10. **Thème par défaut** : sombre (comme ici) ou clair (comme SolidWorks) ?
