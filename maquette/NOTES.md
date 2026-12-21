# Maquette de l'interface d'Oxcad — notes (v4 : « une seule chose à la fois »)

*21/12/2026, agent (Claude Opus 5.5). La v1 (commit a748ca4) était « beaucoup trop complexe » : elle montrait le texte de la pièce partout. La v2 (69c06c7) garde le texte comme format de fichier et comme porte d'entrée de l'IA, mais **il n'apparaît plus nulle part à l'écran**. La v3 (ce013da, 961ea5e) changeait la disposition avec 4 essais R1 à R4. La v4 applique la disposition proposée par Bryan : les bandeaux prenaient trop de place, **on fait une seule chose à la fois**. Tout ce qui a été décidé avant reste (aucun code visible, mots humains, FR/EN, thèmes, accueil, vue 3D, sélection de face, mise à jour en direct, Morceaux, export).*

## v4 — la disposition

- **Barre du haut, fine** : Accueil (logo), Fichier, ⚙ Réglages d'Oxcad (langue, thème, unités, souris), Annuler / Rétablir, fil d'Ariane projet › pièce, FR/EN, thème. Plus le menu « Maquette » en pointillés (démonstration seulement). Plus de bouton « arbre ».
- **À gauche, la colonne de la pièce** (260 px, repliable par ‹ en une bande de 34 px) :
  - **en haut, l'arbre** : la pièce, **Matière** (clic → petit menu des matières : on change la matière ici), Morceaux, Paramètres, Origine et plans, puis les fonctions ;
  - **en bas, l'assistant** : replié en une ligne « Assistant » tant qu'on ne s'en sert pas ; ouvert, il se glisse sous l'arbre, hauteur réglée par le **séparateur** (glisser), retenue dans le navigateur. Il s'ouvre aussi par « ● Assistant connecté » dans la barre d'état.
    - **mode discussion** : on écrit une demande. Exemple joué : « Ajoute un congé de 3 mm sur les arêtes du haut ». L'assistant répond que la face du haut ne fait que 4 mm (3 mm sur les deux arêtes ne passe pas, au plus 2 mm chacune), arrondit l'arête extérieure du haut, propose l'intérieure à 1 mm ; **Congé 3 apparaît dans l'arbre** (surligné un instant), boutons « Ouvrir » et « Annuler (Ctrl+Z) ». C'est un vrai changement de la pièce (le moteur de la maquette le calcule).
    - **mode suivi** : ce que fait l'agent externe branché (MCP), en lignes courtes horodatées (« Lit la pièce », « Regarde le haut : Face latérale 5 de Extrusion 1, 4 mm de large », « Ajoute Congé 3 », « Pièce reconstruite »), avec « Simuler » et « Interrompre ».
    - Le choix entre les deux se fait dans **Maquette ▸ Assistant (à décider)**.
- **Au centre : la vue 3D seule.**
- **À droite, la barre d'action (300 px)**, la barre principale, **un niveau à la fois** :
  - **Outils** (repos) : Esquisse (Nouvelle esquisse), Fonctions, Morceaux, Évaluer, Exporter ; icône + nom complet, explication dans l'infobulle ; bouton « Chercher / » en haut.
  - **Esquisse** : seulement Ligne, Rectangle, Cercle, Arc, Cote, Relations, le plan, et **« Terminer l'esquisse »** en bas. (« Modifier l'esquisse » d'Esquisse 1 y mène aussi.)
  - **Un outil d'esquisse** : seulement ses réglages (enchaîner les traits, coins arrondis, diamètre, type d'arc, relations), OK / Annuler en bas.
  - **Une fonction ou un outil en cours** (nouvelle fonction, fonction modifiée, Paramètres, Pièce, Morceaux, Mesurer, Propriétés) : **seulement ses réglages**, avec en bas ✓ / ✗ (Ajouter / Annuler pour une nouvelle ; Terminé / Annuler les changements pour une existante ; Fermer pour ce qui ne change rien).
  - **En haut de la barre, un fil de retour** : « ← Outils », « ← Esquisse », ou « ← Congé 1 » quand on a ouvert Mesurer par-dessus Congé 1. **Échap remonte d'un niveau** (outil d'esquisse → esquisse → outils ; fonction → outils ou esquisse ; une arête à moitié choisie est d'abord oubliée).
  - Après ✓ d'une nouvelle fonction, on revient au niveau d'où l'on venait ; la fonction reste surlignée dans l'arbre et éclairée dans la vue.
- **Recherche d'outil** : `/` (hors d'un champ) ou **Ctrl+K** (partout) ouvre une petite palette au-dessus de la vue : on tape « congé », « trou », « mesurer »… (accents facultatifs), flèches + Entrée. Elle donne aussi Paramètres, Matière, Réglages de la pièce, Assistant, et « Terminer l'esquisse » en esquisse. Elle appelle un outil sans remonter les niveaux.
- **Sélection active pendant les réglages** : dès qu'une fonction ou un outil a un champ Face ou Arêtes (Trous, Congé, Chanfrein), ce champ est **actif tout de suite** (rose) : cliquer une face dans la vue le remplit ; pour une arête, deux faces voisines. Il **reste actif** : un autre clic remplace. Un clic sur le champ le désactive. Pendant ce temps le double-clic dans la vue n'ouvre pas une autre fonction.
- **Bug v3 corrigé** : le double-clic sur une fonction de l'arbre ouvrait aussi le renommage. Maintenant **double-clic = modifier** ; **renommer = F2 ou clic droit ▸ Renommer** (ou le bouton Renommer en haut des réglages).
- **Retiré** : le sélecteur R1–R4, les bandeaux haut/bas, la fenêtre flottante, la barre d'outils à icônes seules.

## v4 — à juger par Bryan

Essayer sur l'équerre (`index.html#bracket`) : Nouvelle esquisse → Ligne → Échap → Échap ; double-clic sur Congé 1, cliquer deux faces voisines dans la vue ; Trous 1 (le tableau des trous dans 300 px) ; `/` puis « cong » ; Matière dans l'arbre ; ouvrir l'Assistant et cliquer la suggestion ; Maquette ▸ Assistant ▸ Suivi.

1. **Assistant : discussion ou suivi** (ou les deux, avec un petit bouton pour passer de l'un à l'autre) ?
2. **« Paramètres » dans la barre du haut** : je l'ai compris comme les **réglages d'Oxcad** (⚙ : langue, thème, unités, souris), puisque les paramètres de la pièce sont dans l'arbre. Bon choix ? Et la **barre d'état** fine du bas (✓ Pièce reconstruite, sélection, matière, Enregistré, assistant), je l'ai gardée : à garder ?
3. **Clic simple dans l'arbre** : il ouvre toujours les réglages (comme en v3 ; le double-clic aussi). Faut-il qu'un clic simple **sélectionne seulement** (faces éclairées) et que seul le double-clic ouvre, pour respecter « une seule chose à la fois » ?

## v4 — fichiers touchés

`index.html` (barre du haut, colonne gauche arbre + séparateur + assistant, barre d'action à droite contenant `#panel`, palette ; scripts et style en `?v=4`), `app.js` (`barLevel` / `barParent` / `barBack` / `renderBar`, `runTool`, mode esquisse, `openOver` / `closeOver` pour Mesurer et Propriétés, `renderAssist` et le scénario de l'assistant, palette, réglages d'Oxcad, menu Matière, double-clic corrigé, Échap par niveaux ; tout le code R1–R4 retiré), `style.css`, `i18n.js` (textes FR/EN, mêmes clés dans les deux langues), `verif/smoke.js` (scénarios v4). `viewer.js`, `model.js`, `partdoc.js` : inchangés (`Viewer.screenPos` ne sert plus).

**Vérification : non exécutée.** La liste blanche de cette machine refuse `node` (même `node --check`) et il n'y a pas de navigateur. J'ai relu tout le code modifié et cherché les restes de la v3 (aucun appel à une fonction retirée). `verif/smoke.js` est complété (niveaux de la barre, esquisse et ses outils, Échap/retour, Mesurer par-dessus une fonction, création depuis une esquisse, palette, double-clic de l'arbre sans renommage, matière, assistant discussion + suivi + déconnecté, réglages, repli de la colonne). **À lancer par Main** : `node maquette/verif/smoke.js maquette fr` puis `… en`, et ouvrir `maquette/index.html#bracket` dans Chrome (console sans erreur ? séparateur, palette, barre de 300 px lisibles ?). Le rendu visuel n'est vérifié par rien.

---

*Ci-dessous : notes de la v3 (historique ; sa disposition est remplacée par la v4 ci-dessus).*

## v3 — la disposition

- **En haut, une barre fine** : Accueil, bouton « arbre » (afficher / replier), Fichier, Annuler / Rétablir, projet › pièce, FR/EN, thème, menu « Maquette » (pointillés, démonstration). **Le ruban à onglets a disparu.**
- **À gauche : l'arbre de construction, vertical.** Il se replie d'un clic (bouton ‹ dans son titre, ou bouton « arbre » de la barre du haut) : la vue 3D prend alors presque tout l'écran. Retenu d'une fois sur l'autre.
- **Au centre : la vue 3D.**
- **À droite : la barre d'outils, toujours visible**, en 5 groupes titrés (Esquisse, Fonctions, Morceaux, Évaluer, Exporter), deux colonnes d'icônes avec un libellé court ; nom complet et explication dans l'infobulle. L'outil en cours est allumé. Variante dans le menu Maquette : **icônes seules** (barre plus étroite, 84 px au lieu de 142 px ; STL/3MF/STEP gardent leur texte).
- **Au repos** (rien en édition) : seuls l'arbre, la vue 3D et la barre d'outils. Les réglages n'apparaissent que pendant une édition : fonction ouverte depuis l'arbre ou par double-clic sur une face, nouvelle fonction, Paramètres, Pièce, Morceaux, Mesurer, Propriétés.
- **Fermer les réglages** : ✓ ou ✗ au bout des réglages, ou Échap (hors d'un champ ; Échap enlève d'abord les faces sélectionnées).
  - Nouvelle fonction : ✓ ajoute, ✗ abandonne (inchangé).
  - Fonction existante (toujours modifiée en direct) : ✓ = terminé ; **✗ = nouveau** : revient à l'état d'ouverture et ferme (Ctrl+Z retrouve les changements).
  - Morceaux, Mesurer, Propriétés : seulement ✕ (rien à valider).

## v3 — les 4 dispositions des réglages (menu Maquette ▸ Disposition des réglages, retenue dans le navigateur)

| | Où | Ce qui la distingue |
|---|---|---|
| **R1** | Bandeau horizontal **en haut** de la vue 3D | Champs en ligne (libellé au-dessus de la valeur), ✓ ✗ au bout à droite ; la vue 3D raccourcit un peu pendant l'édition. |
| **R2** | Bandeau horizontal **en bas** de la vue 3D | Pareil, mais près de la barre d'état ; le haut de la vue (sélection, boutons de vue) reste libre. |
| **R3** | **À la place de l'arbre**, colonne de gauche | Lecture verticale comme en v2, sans perdre de largeur en plus ; mais l'arbre disparaît pendant l'édition (✓ ou ✗ le ramène), même s'il était replié. |
| **R4** | **Fenêtre flottante** au-dessus de la vue 3D | S'ouvre à côté des faces de la fonction modifiée (à droite si la place le permet, sinon à gauche), se déplace par son titre ; la vue 3D garde toute sa taille. |

Défaut : R1. Tout marche dans les quatre (champs, sélection de faces dans la vue, choix « paramètre partout ou ici seulement », tableau des trous, Paramètres, Pièce, Morceaux, Mesurer, Propriétés).

## v3 — à juger par Bryan

1. **Laquelle des 4 dispositions** (R1 à R4) pour les réglages ? Essayer sur l'équerre : ouvrir Congé 1, Trous 1 (le tableau des trous est le cas le plus large), un nouveau Congé, et Paramètres.
2. **Bandeau R1/R2 trop haut ?** Estimation (non mesurée) : environ 180 px pour Trous 1 (le tableau des trous), 90 px pour un Congé. La vue 3D se recadre à chaque ouverture/fermeture : gênant ou pas ?
3. **R4** : la fenêtre doit-elle se replacer près de chaque nouvelle fonction ouverte (c'est le cas), ou rester là où on l'a posée ?
4. **Barre d'outils** : libellés courts ou icônes seules ? Deux colonnes, ou une seule colonne plus haute (il faudrait alors faire défiler sur un portable) ?
5. **✗ sur une fonction existante** = « revenir à l'état d'ouverture » : utile, ou un seul bouton « Fermer » suffit (Ctrl+Z restant le moyen de revenir) ?

## v3 — fichiers touchés

`index.html` (nouvelle structure : colonne gauche, centre avec 4 emplacements de réglages, barre d'outils droite), `app.js` (barre d'outils `renderRail`, `applyLayout` qui déplace `#panel` dans l'emplacement choisi, fenêtre flottante, ✓/✗ d'édition, repli de l'arbre, menu), `style.css`, `i18n.js` (textes FR/EN), `viewer.js` (`Viewer.screenPos` : position à l'écran des faces, pour R4), `verif/smoke.js` (scénarios v3 ajoutés).

**Vérification : non exécutée.** Ni navigateur ni `node` autorisés sur cette machine (liste blanche). Code relu entièrement par moi ; `verif/smoke.js` complété (barre d'outils dessinée, repos sans réglages, les 4 dispositions sur fonction / paramètres / création / propriétés / mesure, ✗ qui restaure, ✓ qui garde, repli de l'arbre). **À lancer par Main** : `node maquette/verif/smoke.js maquette fr` puis `… en`. Le rendu visuel (CSS des bandeaux, fenêtre flottante) n'est vérifié par rien : à regarder dans Chrome.

---

*Ci-dessous : notes de la v2, toujours valables sauf la section « Écran de modélisation » (remplacée par la disposition v3 ci-dessus).*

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

## Écran de modélisation (v2 — remplacé par la disposition v3, voir en haut)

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
