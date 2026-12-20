# Maquette de l'interface d'Oxcad — notes (v2, simplifiée)

*21/12/2026, agent (Claude Opus 5.5). La v1 (commit a748ca4) était « beaucoup trop complexe » : elle montrait le texte de la pièce partout. La v2 garde le texte comme format de fichier et comme porte d'entrée de l'IA, mais **il n'apparaît plus nulle part à l'écran**.*

## Ouvrir la maquette

- Ouvrir `maquette/index.html` dans un navigateur récent. Pas de serveur.
- La vue 3D a besoin d'Internet (three.js r147 depuis un CDN). Sans Internet, un message remplace la vue ; le reste marche.
- Raccourci : `index.html#bracket` ouvre directement l'équerre.
- **Non vérifié dans un navigateur, ni exécuté** : sur ma machine, seul `node --version` était autorisé, pas l'exécution de scripts. Le code a été relu (par moi et par un second agent). J'ai écrit un test sans navigateur, `maquette/verif/smoke.js` (faux DOM, une trentaine de vérifications, et une recherche de « code qui dépasse » dans tout ce qui s'affiche) : **à lancer par Main** depuis la racine : `node maquette/verif/smoke.js maquette fr`, puis `… maquette en`.

## Ce qui a été retiré

- L'éditeur de texte (colonne de droite), le bouton « Texte » et Ctrl+E, les numéros de ligne.
- Le bloc « Dans le fichier : lignes 33 à 36 » et l'aperçu du bloc lors d'une création.
- Le panneau du bas : le compte rendu détaillé, le « Texte brut (lu par l'IA) », l'onglet Assistant IA (ce que l'agent voit, diff, journal, configuration MCP).
- Le nom du champ du texte à côté de chaque libellé (`radius`, `edges`…).
- Toutes les références et expressions : `edge_between(...)`, `base.side(c)`, `inner_r + t`, `leg / 2 - 8`, `[(…)]`, `new "rib"`, `export_bodies`.
- Les noms internes (`inner_round`, `fillet1`, `main`), les codes d'erreur (E0507), les numéros de révision.
- Le bouton Enregistrer et le point orange « non enregistré ».
- Les traits de l'esquisse dans l'arbre (a…f) et leur tableau.
- La pastille « Agent connecté (MCP) » en haut, remplacée par un petit indicateur dans la barre d'état.

## Comment c'est affiché maintenant

| Avant (v1) | Maintenant (v2) |
|---|---|
| `inner_round · Congé · R6` | **Congé 1** · R 6 |
| `leg_holes` | **Trous 1** · 2 × M5 |
| `base.side(c)` | Face latérale 3 de Extrusion 1 |
| `edge_between(base.side(c), base.side(d))` | Arête entre les faces latérales 3 et 4 de Extrusion 1 |
| `base.edges(start) + base.edges(end)` | Tour des faces de début et de fin de Extrusion 1 |
| `radius: inner_r` (champ texte) | Rayon **6** mm · 🔗 lié au paramètre « Rayon intérieur » |
| `radius: inner_r + t` | Rayon **10** mm · 🔗 calculé : Rayon intérieur + Épaisseur |
| `t = 4 // thickness` | **Épaisseur = 4 mm** (liste, nom modifiable) · Utilisé par : Extrusion 1… |
| `at: [(leg / 2 - 8, -8), …]` | Petit tableau : n°, Le long (mm), En travers (mm), + Ajouter un trou |
| `main`, `new "rib"` | Morceau principal, Renfort |
| `E0507 radius 50 too large… try radius: 46` | Congé 1 : Rayon de 50 mm trop grand : au plus 46 mm ici. — essayez 46 mm |
| Compte rendu permanent en bas | **✓ Pièce reconstruite** dans la barre d'état ; clic = « Propriétés de la pièce » |

## Écran de modélisation

- **Barre du haut** : Accueil, Fichier, Annuler/Rétablir, projet › pièce, FR/EN, thème, menu « Maquette » (en pointillés, pour la démonstration seulement).
- **Barre d'outils** à onglets : Esquisse, Fonctions, Morceaux, Évaluer, Exporter.
- **À gauche, côte à côte** : l'arbre (Pièce, Morceaux, Paramètres, Origine et plans, puis les fonctions) et le panneau des réglages de la fonction choisie (libellé à gauche, valeur à droite, en groupes comme SolidWorks).
- **Au centre** : la vue 3D. Survol = nom en mots de la face ; clic = sélection (carte en haut à gauche, « créée par Congé 1 ») ; deux faces = mesure ; double-clic = ouvre la fonction.
- **Barre d'état fine** : ✓ Pièce reconstruite (ou l'erreur en rouge, cliquable), la face sélectionnée, l'aide souris, la matière, « Enregistré », ● Assistant connecté.
- **Sur demande** : Évaluer ▸ Propriétés de la pièce (volume 10,73 cm³, masse 13,6 g, surface, encombrement, paroi la plus fine, avertissements) ; Évaluer ▸ Mesurer.

## Décisions de Bryan appliquées

1. **Fonction existante : modification en direct**, Ctrl+Z pour revenir. **Nouvelle fonction : ✓ / ✗** (rien n'est ajouté avant ✓).
2. **Trous mesurés depuis le milieu** de la face (le long du trait) et depuis le milieu de la largeur. L'équerre a maintenant ses trous à (0 ; ±8) sur les deux ailes : ils sont symétriques (centres à 27 mm de l'angle extérieur sur chaque aile). Le moteur de la maquette (`model.js`) a été changé en conséquence.
3. **Souris** : bouton du milieu = tourner (Ctrl+milieu = déplacer), comme SolidWorks. Clic gauche glissé **dans le vide** = tourner ; commencé **sur la pièce**, il ne tourne pas (le clic gauche sert à sélectionner). Clic droit glissé = déplacer (gardé de la v1). Molette = zoom vers le curseur. F = tout voir.
4. **Enregistrement automatique** : plus de bouton ni de point « non enregistré » ; « Enregistré » dans la barre d'état ; Ctrl+S affiche juste que c'est automatique.
5. **Choix d'export retenu dans la pièce** : la question « fusionner ou pièces séparées » n'est posée qu'une fois par pièce ; ensuite l'export est direct. Le choix se change dans Fichier ▸ Réglages de la pièce (Demander / fusionner / pièces séparées).

## Ce qui est gardé de la v1

Accueil et projets (le fichier `.part` n'est plus montré : on voit le nom de la pièce), nouvelle pièce, vue 3D de l'équerre (rotation, zoom, faces qui s'éclairent), modification d'un champ qui met la pièce à jour, question « changer le paramètre partout ou seulement ici » quand on tape un nombre sur une valeur liée, onglet Morceaux, boîte « morceaux séparés à l'export », suppression refusée si d'autres fonctions s'appuient dessus, thèmes sombre (par défaut) et clair, FR/EN.

## Comment le texte reste la vérité (pour Main, invisible pour l'utilisateur)

- Le texte est toujours le modèle interne (`S.text` dans `app.js`) ; chaque action reste une petite modification du texte, puis tout est recalculé.
- **Noms affichés** : « Congé 1 » est calculé (type + rang). Si l'utilisateur renomme, le nom est écrit dans le texte en `label: "Congé intérieur"` ; le nom interne (`inner_round`), utilisé par les références, ne change jamais.
- **Noms des paramètres** : c'est le commentaire de la ligne (`t = 4  // Épaisseur`). Le renommer réécrit ce commentaire.
- Nouveaux fichiers ajoutés : `maquette/verif/smoke.js` (test sans navigateur). Retouches : `partdoc.js` (nom de paramètre, `label`, retrait d'un réglage de pièce), `model.js` (trous depuis le milieu), `viewer.js` (souris).

## Limites (inchangées)

Pas d'esquisse à la souris. Le petit moteur JS ne calcule que : esquisses en traits droits, extrusions, congés parallèles à l'extrusion, trous sur une face latérale, fusion de morceaux. Chanfreins, enlèvement, révolution, Creuser et Garder le commun : ajoutés mais pas dessinés. Export simulé.

## Questions pour Bryan

1. **Noms des paramètres** : je les écris en commentaire dans le texte (`t = 4  // Épaisseur`). Ça te va, ou faut-il une vraie syntaxe (par ex. `t = 4 "Épaisseur"`) ?
2. **Faces** : « Face latérale 3 de Extrusion 1 » (numéro du trait dans l'esquisse). Assez parlant, ou préfères-tu un nom par direction (« Face du dessus ») ?
3. **Renommer une fonction** ne change que le nom affiché (« Congé intérieur »), pas le nom interne que lit l'IA. OK ?
4. **Souris** : en plus du milieu et du glisser dans le vide, j'ai gardé « clic droit glissé = déplacer ». À garder ?
5. **Valeur calculée** (« calculé : Rayon intérieur + Épaisseur ») : suffisant, ou faut-il pouvoir taper un calcul dans un champ ?
