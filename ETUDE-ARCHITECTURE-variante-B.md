# Étude d'architecture — VARIANTE B (non retenue comme référence)

> **À lire d'abord.** Ce document est une **variante** écrite en parallèle, par erreur, par une deuxième session d'agent. **La référence est `ETUDE-ARCHITECTURE.md`**, qui suit la règle « code en anglais ». Ses corrections, tirées de la même recherche, sont dans l'annexe B de la référence.
>
> Cette variante est gardée comme matière à comparer :
> - mots-clés **en français** ;
> - style « appels de fonctions » (le 7.4-B de la référence) ;
> - exemples différents : support de tube avec révolution, boîtier avec lèvre ;
> - noms d'arêtes `arête(A, B)` et plan d'étapes avec « l'accès IA avant l'interface ».
>
> Si un point contredit la référence ou son annexe B, la référence l'emporte.

*Rédigée le 20/12/2026 par un agent (Claude Opus), pour Bryan. Pas de code : une étude.*

**Comment lire ce document.**
- **[vérifié]** = fait trouvé en ligne le 20/12/2026, avec la source.
- **[estimation]** = mon jugement ou un souvenir non revérifié.
- Les décisions déjà prises par Bryan (noyau OpenCascade derrière notre interface, pièces/morceaux, IA d'abord, etc.) sont **appliquées, pas rediscutées**.
- Les sections 1 à 4 expliquent les choix. Les sections 5 à 7 sont le plan d'action.
- Petit lexique en fin de document.

---

## 0. Résumé en une page

1. **La pièce est un fichier texte** (`.piece`) écrit dans un **langage à nous**. Il est déclaratif : une liste d'opérations nommées, dans l'ordre, comme l'arbre de création de SolidWorks.
   - Chaque ligne ressemble à `corps = extrusion(profil, longueur: 30)`.
   - Ce n'est **pas** un langage de programmation complet : pas de boucles ni de fonctions dans la v1. C'est ce qui rend possible la synchronisation texte ↔ interface. Aucun outil existant ne la réussit dans les deux sens (voir §1).
2. **Les noms de faces et d'arêtes viennent de l'esquisse.** Le segment `dessus` d'une esquisse donne la face `corps.côté.dessus` de l'extrusion `corps`. Une arête se désigne par ses deux faces : `arête(corps.côté.dessus, corps.fin)`.
   - Les noms suivent l'historique que fournit le noyau (« telle face a été générée ou modifiée par telle opération »).
   - Si un nom devient ambigu ou introuvable, le moteur **le dit** dans le compte rendu. Il ne devine jamais.
   - C'est la synthèse de ce qui marche chez Onshape, KCL (Zoo) et FreeCAD 1.0.
3. **Briques recommandées** (toutes compatibles GPL-3, licences vérifiées) :
   - OpenCascade 7.8/8.0, par un **petit pont C++ ↔ Rust à nous**, avec `cadrum` en plan B ;
   - solveur d'esquisse **ezpz** (Rust, MIT, celui de Zoo), plus tard ;
   - interface **egui + wgpu** ;
   - rendu sans carte graphique par **lavapipe** (Vulkan logiciel de Mesa) ;
   - MCP avec **rmcp**, le SDK officiel ;
   - 3MF avec **threemf**.
4. **Le logiciel est découpé en 11 crates** autour d'un **moteur sans écran**. L'interface et l'accès IA (MCP et terminal) sont deux clients égaux du moteur.
5. **Plan : environ 13 étapes, soit 15 à 25 sessions d'agent [estimation]** jusqu'à une première version utilisable : esquisse cotée → extrusion/enlèvement/révolution → congés/chanfreins → morceaux → STL/3MF, pilotable par l'IA et par l'interface. Chaque étape a son test sur la VM.
6. **Sept décisions attendent Bryan** (§7). La plus urgente : **mots-clés en français ou en anglais** dans le langage.

---

## 1. Les langages de CAO existants

### 1.1 Tableau de synthèse

| | **OpenSCAD** | **CadQuery** | **build123d** | **KCL (Zoo)** | **FeatureScript (Onshape)** |
|---|---|---|---|---|---|
| Nature | Langage à lui, fonctionnel | Bibliothèque Python, méthodes enchaînées | Bibliothèque Python | Langage à lui, fonctionnel | Langage à lui (proche du JS) |
| Noyau | Maillage (CGAL, puis Manifold) | OpenCascade | OpenCascade | Serveur distant de Zoo | Parasolid (Siemens) |
| Licence | GPL-2+ | Apache-2.0 | Apache-2.0 | MIT (langage et appli) ; moteur hébergé | Propriétaire |
| Niveau | Bas (CSG : cubes, cylindres, union/différence) | Moyen (esquisse, extrusion, congés, trous lamés) | Moyen | Moyen à haut (esquisses contraintes, congés) | Haut (fonctions métier, tôlerie) |
| Désignation des faces | Aucune (pas de faces) | Sélecteurs géométriques (`">Z"`) | Filtres et tris géométriques | **Tags sur l'esquisse** et faces voisines | **Requêtes par historique** (`qCreatedBy`) |
| Sync interface → texte | Non | Non | Non | **Oui** (le clic écrit du KCL) | Oui, mais texte en lecture seule |
| Sync texte → interface | Oui (on relance) | Oui (on relance) | Oui (on relance) | Oui | Non (on ne peut pas éditer le texte) |
| Facilité pour une IA | Bonne pour des formes simples ; pas de congés natifs | **La meilleure aujourd'hui** (cible de la recherche) | Bonne | Moyenne (langage récent, 3 syntaxes successives) | Faible (fermé) |

### 1.2 Fiche par langage

**OpenSCAD**
- **Faits [vérifié]** :
  - fonctionnel, les variables sont des constantes (« la dernière valeur l'emporte ») — [manuel](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/The_OpenSCAD_Language) ;
  - GPL-2+, dernière version stable 2021.01 — [Wikipedia](https://en.wikipedia.org/wiki/OpenSCAD) ;
  - Manifold a remplacé CGAL comme moteur par défaut des versions de développement en août 2025 — [liste OpenSCAD](https://lists.openscad.org/empathy/thread/WC6UVRBYPBFHCXY5Z4BFBUOXWMTDSYAN).
- **Ce qu'on reprend** :
  - « la pièce est un texte » ;
  - la popularité chez les makers de l'impression 3D ;
  - les paramètres en tête de fichier.
- **Ce qu'on évite** :
  - le maillage au lieu de vraies surfaces : pas de congés exacts, pas de faces nommables ;
  - la logique CSG : on pense « cube moins cylindre » au lieu de « plaque percée », très loin de la façon de penser d'un chaudronnier.

**CadQuery**
- **Faits [vérifié]** :
  - Python, OpenCascade, Apache-2.0 — [dépôt](https://github.com/CadQuery/cadquery) ;
  - sélecteurs `>Z` (le plus haut en Z), `|Z` (parallèle à Z), `%Plane`, combinables avec and/or/not — [doc sélecteurs](https://cadquery.readthedocs.io/en/latest/selectors.html) ;
  - esquisses contraintes « currently experimental » — [doc Sketch](https://cadquery.readthedocs.io/en/latest/sketch.html) ;
  - **langage cible de la recherche texte→CAO** : CADPrompt / CADCodeVerify ([ICLR 2025](https://arxiv.org/abs/2410.05340)), CAD-Coder ([NeurIPS 2025](https://arxiv.org/abs/2505.19713)), Text-to-CadQuery ([arXiv](https://arxiv.org/html/2505.06507v1)), CADTestBench ([2026](https://arxiv.org/html/2605.07807v1)).
- **Extrait** (doc officielle) :
  ```python
  result = (cq.Workplane("XY").box(height, width, thickness)
      .faces(">Z").workplane().hole(diameter)
      .edges("|Z").fillet(10.0))
  ```
- **Ce qu'on reprend** :
  - les **trous normalisés comme opération** (`cboreHole` = trou lamé) ;
  - les **sélecteurs géométriques comme confort d'écriture pour l'IA** (« la face du dessus »).
  - Leçon de la recherche : ce qui fait réussir une IA, c'est une **boucle « j'écris → j'exécute → je lis le résultat → je corrige »**. CADCodeVerify le montre. C'est exactement notre compte rendu texte.
- **Ce qu'on évite** :
  - un vrai Python : boucles, conditions, n'importe quel code. L'interface ne pourrait jamais réécrire le texte proprement.
  - **les sélecteurs comme seule désignation** : `>Z` change de face dès qu'on ajoute un bossage plus haut. C'est le problème du nommage, sous une autre forme.

**build123d**
- **Faits [vérifié]** :
  - Python, OpenCascade, Apache-2.0 — [dépôt](https://github.com/gumyr/build123d) ;
  - sélection par listes filtrées et triées (`filter_by(Axis.Z)`, `sort_by`, `group_by`) — [doc](https://build123d.readthedocs.io/en/latest/topology_selection.html) ;
  - le projet dit éviter le nommage topologique en **ne nommant jamais** rien et en sélectionnant toujours par la géométrie — [concepts clés](https://build123d.readthedocs.io/en/latest/key_concepts.html).
- **Ce qu'on reprend** :
  - l'idée de **sélectionner « ce que la dernière opération a créé »** (`Select.NEW`), c'est-à-dire par l'historique ;
  - les filtres lisibles.
- **Ce qu'on évite** : se passer complètement de noms. Avec une interface où l'on clique une face, il **faut** un nom stable à écrire dans le texte.

**KCL — Zoo Design Studio** (le plus proche de notre projet)
- **Faits [vérifié]** :
  - Langage à lui, écrit en Rust, licence MIT — [modeling-app](https://github.com/KittyCAD/modeling-app), [kcl-lib](https://docs.rs/crate/kcl-lib/latest/source/Cargo.toml.orig). L'affichage 3D est **un flux vidéo venant du serveur de Zoo** : le noyau ne tourne pas chez l'utilisateur.
  - **Trois syntaxes successives** : versions 1.0, 2.0 et 3.0, la 3.0 étant celle des nouveaux programmes — [réglages KCL](https://zoo.dev/docs/kcl-lang/settings).
  - Esquisses contraintes (`coincident`, `horizontal`, `distance`, `tangent`…) résolues par **ezpz**, leur solveur Rust (MIT), annoncé en mai 2026 — [billet](https://zoo.dev/blog/announcing-solver).
  - **Arête désignée par ses faces voisines** : `edges = [{ sideFaces = [region.tags.line1, endCap] }]`. La face de bout se nomme avec `extrude(..., tagEnd = $endCap)` — [doc fillet](https://zoo.dev/docs/kcl-std/functions/std-solid-fillet).
  - **Synchronisation** : les actions à la souris écrivent du KCL. On peut éditer les paramètres d'une opération dans l'arbre, mais **les sélections de géométrie y sont en lecture seule** : pour les changer, il faut éditer le code ou recréer l'opération — [doc arbre](https://zoo.dev/docs/zoo-design-studio/features/workspace/feature-tree).
  - Leur IA s'appelle « Zookeeper » ; aucun chiffre de réussite publié — [text-to-cad](https://zoo.dev/text-to-cad).
- **Extrait** (KCL 3, doc officielle, coupé) :
  ```
  square = sketch(on = XY) {
    line1 = line(start = [width / 2, -width / 2], end = [width / 2, width / 2])
  }
  extrudeCube = extrude(regionCube, length = width, tagEnd = $endCap)
  filletCube = fillet(extrudeCube,
    edges = [{ sideFaces = [regionCube.tags.line1, endCap] }], radius = 0.2)
  ```
- **Ce qu'on reprend** (beaucoup) :
  - nommer les segments d'esquisse, et en déduire les faces ;
  - désigner une arête par ses deux faces ;
  - arguments nommés (`longueur: 30`) ;
  - le texte est la seule vérité, l'interface écrit dedans.
- **Ce qu'on évite** :
  - le noyau sur serveur distant (nous : local et libre) ;
  - les changements de syntaxe à répétition, qui cassent les fichiers et ce que l'IA a appris. **On versionne notre langage dès le premier jour.**
  - des fonctions de bas niveau (`region`, `segments`) quand une notion métier suffit.

**Onshape FeatureScript**
- **Faits [vérifié]** :
  - chaque fonction de l'arbre est un appel FeatureScript ; l'interface écrit du code visible par « Show code » — [intro FS](https://cad.onshape.com/FsDoc/intro.html) ;
  - **ce code est en lecture seule** et ne s'exporte pas — [forum](https://forum.onshape.com/discussion/6508/export-import-of-featurescript-for-a-part-studio) ;
  - requêtes par historique `qCreatedBy(id + "extrude1", EntityType.BODY)` — [tutoriel](https://cad.onshape.com/FsDoc/tutorials/create-a-slot-feature.html) ;
  - noyau Parasolid sous licence — [Siemens](https://www.siemens.com/parasolid).
- **Ce qu'on reprend** :
  - **l'identifiant d'une opération est la racine de tous les noms qu'elle crée** (`extrude1` → ses faces) ;
  - le niveau « fonction métier » (tôlerie : une tôle = chemin + épaisseur + rayon) ;
  - la réévaluation des requêtes à chaque reconstruction, avec une erreur si l'élément a disparu.
- **Ce qu'on évite** : un texte que l'humain ne peut pas modifier. Chez nous, le texte s'édite à la main **et** à la souris.

**Autres pistes, regardées rapidement**
- **Manifold** : booléens sur maillage très robustes, Apache-2.0 — [dépôt](https://github.com/elalish/manifold). Utile plus tard pour l'analyse d'imprimabilité, pas comme noyau principal (pas de congés exacts).
- **Replicad** : OpenCascade en JavaScript dans le navigateur — [site](https://replicad.xyz/).
- **Text2CAD** : réseau de neurones qui produit des séquences esquisse/extrusion, pas un langage lisible — [arXiv](https://arxiv.org/abs/2409.17106).
- **Fornjot** (noyau Rust) : **arrêté** (« This project has been shut down ») — [dépôt](https://github.com/hannobraun/fornjot).

### 1.3 Ce qu'on en retient pour notre langage

1. **Aucun outil existant n'a une synchronisation complète texte ↔ interface.** KCL va le plus loin, et même lui ne sait pas réécrire une sélection depuis l'interface. Pour y arriver, **le langage doit rester déclaratif et limité**.
2. **Désignation : noms issus de l'esquisse et arêtes par leurs faces** (KCL, Onshape). Les sélecteurs géométriques (CadQuery) restent permis comme **raccourci d'écriture**, que le moteur convertit en nom stable sur demande.
3. **IA [estimation, appuyée sur la recherche CADCodeVerify]** :
   - Un langage neuf n'existe pas dans les données d'entraînement des IA. Il doit donc :
     - être **petit et régulier** : toute la spécification doit tenir dans le contexte de l'IA (environ 10 pages) ;
     - **ressembler à ce qu'elles connaissent** (style Python/Rust/KCL) ;
     - **répondre par des erreurs précises** : ligne, colonne, cause, suggestion.
   - La boucle « écrire → reconstruire → lire le compte rendu » compense largement le manque de données.

---

## 2. Premier jet de notre langage

*Nom provisoire du langage : « Forme ». Extension : `.piece` pour une pièce, `.assemblage` pour un assemblage.*

### 2.1 Choix de fond

| Question | Choix proposé | Pourquoi |
|---|---|---|
| Déclaratif ou impératif ? | **Déclaratif ordonné** : une liste d'opérations nommées, dans l'ordre de construction | C'est l'arbre de création de SolidWorks, en texte. L'interface peut insérer, déplacer ou supprimer une opération sans comprendre un programme. |
| Format maison ou RON/TOML/Rust ? | **Format maison**, avec une syntaxe proche de Python/Rust/KCL | **TOML** : pas d'expressions (`aile - ep`), illisible pour des esquisses imbriquées. **RON** : pensé pour Rust, verbeux, sans unités. **Du vrai Rust** : il faudrait compiler la pièce, impossible à réécrire depuis l'interface. Un format maison permet les unités (`4 mm`, `30°`), les expressions, les commentaires conservés et des messages d'erreur clairs. |
| Boucles, fonctions, conditions ? | **Non dans la v1.** Les répétitions sont des **opérations** (`réseau_linéaire`, `réseau_circulaire`, `symétrie`). | Garantit que l'interface peut tout éditer. Des « fonctions métier » maison, comme les « custom features » d'Onshape, pourront venir plus tard dans des fichiers à part. |
| Unités | mm et degrés par défaut ; `4`, `4 mm`, `0.5 in`, `30°` acceptés | L'impression 3D est en mm. |
| Mots-clés | **Français** (`esquisse`, `extrusion`, `congé`…) — **décision D1 pour Bryan** (§7) | Lisibilité pour Bryan. L'IA s'en sort, puisque la spécification est dans son contexte. |
| Versionnage | Première ligne : `forme 1` | Évite le piège KCL (1.0 → 2.0 → 3.0) : un vieux fichier reste lisible, et le moteur sait le migrer. |

**Règles de syntaxe (toutes)**
- `nom = opération(argument_principal, option: valeur, …)` : une opération nommée. **Le nom est l'identifiant stable** de l'opération et la racine de tous les noms de faces qu'elle crée.
- `{ … }` : le contenu d'une esquisse ou d'un bloc.
- `// …` : commentaire. Il est conservé à la réécriture.
- `a.b.c` : accès à un nom (`corps.côté.dessus`).
- `[x, y, …]` : liste. `(x, y)` : point.
- Expressions : `+ - * /`, parenthèses, paramètres, quelques fonctions (`min`, `max`, `racine`).

### 2.2 Les esquisses : contour coté « à la règle »

Un chaudronnier décrit un profil comme on le trace : « je pars de là, 40 à droite, je monte de 4… ». On en fait la forme principale :

```
profil = esquisse(plan: XZ) {
  contour depuis (0, 0) {
    bas    = droite(40)
    bout   = haut(4)
    dessus = gauche(36)
    ...
    fermer()
  }
}
```

- `droite`, `gauche`, `haut`, `bas`, `ligne(longueur: 20, angle: 30°)`, `ligne(vers: (x, y))`, `arc(rayon: 5, angle: 90°)`, `arc_tangent(…)`, `fermer()`.
- Chaque segment **peut** recevoir un nom (`dessus = …`). Sinon, le moteur l'appelle `s1`, `s2`… et l'interface propose de le renommer.
- Formes toutes faites : `rectangle(centre: …, largeur: …, hauteur: …, rayon_coins: …)` (côtés nommés automatiquement `haut`, `bas`, `gauche`, `droite`), `cercle(centre: …, diamètre: …)`, `oblong(…)`, `polygone(…)`.
- **Pourquoi ça suffit pour démarrer.** Un contour « droite 40, haut 4 » **est** une esquisse contrainte, mais déjà résolue : chaque segment porte sa contrainte (horizontal, vertical) et sa cote. Il ne faut un vrai solveur que pour les contraintes « en boucle » : tangences multiples, distance entre deux éléments éloignés, symétries. Le solveur arrive à l'étape 10 du plan, avec un bloc `contraintes { … }` (décision D3).

### 2.3 Exemple 1 — Équerre percée avec congés

```
forme 1
// Équerre de fixation 40 × 40, imprimée couchée sur une aile.

pièce "Équerre 40" {

  paramètres {
    ep    = 4 mm      // épaisseur des ailes
    aile  = 40 mm     // longueur extérieure de chaque aile
    larg  = 30 mm     // largeur de l'équerre
    r_int = 4 mm      // congé intérieur (renfort du pli)
    r_ext = 3 mm      // arrondi des bouts d'aile
    ø_vis = 5.5 mm    // passage de vis M5
  }

  // Profil en L dans le plan de face, depuis l'angle extérieur.
  profil = esquisse(plan: XZ) {
    contour depuis (0, 0) {
      dessous = droite(aile)
      bout_h  = haut(ep)
      dessus  = gauche(aile - ep)
      intérieur = haut(aile - ep)
      bout_v  = gauche(ep)
      dos     = fermer()
    }
  }

  corps = extrusion(profil, longueur: larg, sens: symétrique)

  renfort = congé(arête(corps.côté.dessus, corps.côté.intérieur), rayon: r_int)

  bouts = congé(rayon: r_ext, arêtes: [
    arête(corps.côté.bout_h, corps.début),
    arête(corps.côté.bout_h, corps.fin),
    arête(corps.côté.bout_v, corps.début),
    arête(corps.côté.bout_v, corps.fin),
  ])

  trou_h = perçage(sur: corps.côté.dessus, diamètre: ø_vis, traversant,
                   positions: [((aile + ep) / 2, 0)])
  trou_v = perçage(sur: corps.côté.intérieur, diamètre: ø_vis, traversant,
                   positions: [(0, (aile + ep) / 2)])
}
```

Points à noter :
- **Aucune coordonnée 3D de face** : les faces se désignent par **le segment d'esquisse qui les a créées**.
- `corps.début` / `corps.fin` sont les deux faces planes de bout de l'extrusion.
- Positions d'un perçage sur une face plane : coordonnées 2D dans le **repère de la face**. Origine = projection de l'origine générale. Axes = les deux axes généraux contenus dans le plan (pour une face de normale Z : X, Y ; normale X : Y, Z ; normale Y : X, Z). Simple et prévisible pour les faces alignées, qui sont l'immense majorité en impression 3D. Pour une face inclinée, on donnera un repère explicite.

### 2.4 Exemple 2 — Boîtier avec couvercle et logements d'inserts M3

Un dossier de projet :
```
boitier-capteur/
  commun.param          ← cotes partagées
  boitier.piece
  couvercle.piece
  ensemble.assemblage
```

`commun.param` :
```
forme 1
paramètres {
  L      = 60 mm     // longueur extérieure
  l      = 40 mm     // largeur extérieure
  H      = 25 mm     // hauteur du boîtier (sans couvercle)
  paroi  = 2 mm
  r_coin = 4 mm
  jeu    = 0.2 mm    // jeu d'emboîtement pour l'impression
  lèvre  = 3 mm      // hauteur de la lèvre du couvercle
  ép_couv = 2 mm
  plot_ø = 7 mm
  plot_pos = 5.5 mm  // centre des plots depuis le bord extérieur
}
```

`boitier.piece` :
```
forme 1
pièce "Boîtier" {
  utilise "commun.param" comme c

  base = esquisse(plan: XY) {
    tour = rectangle(centre: (0, 0), largeur: c.L, hauteur: c.l, rayon_coins: c.r_coin)
  }
  bloc  = extrusion(base, longueur: c.H)
  creux = coque(bloc, épaisseur: c.paroi, ouvrir: [bloc.fin])   // enlève le dessus

  // Quatre plots dans les coins, posés sur le fond intérieur.
  // Ils s'arrêtent sous la lèvre du couvercle.
  plots_esq = esquisse(plan: XY, décalage: c.paroi) {
    p = cercle(centres: coins(largeur: c.L - 2 * c.plot_pos, hauteur: c.l - 2 * c.plot_pos),
               diamètre: c.plot_ø)
  }
  plots = extrusion(plots_esq, jusqu_à: c.H - c.lèvre - c.jeu)
          // touche le fond → fusion automatique dans le même morceau

  inserts = logement_insert(M3, sur: plots.fin)   // un logement au centre de chaque face de plot
  pied    = chanfrein(arêtes_de(bloc.début), distance: 0.4)   // anti « patte d'éléphant »
}
```

`couvercle.piece` :
```
forme 1
pièce "Couvercle" {
  utilise "commun.param" comme c

  plaque_esq = esquisse(plan: XY) {
    tour = rectangle(centre: (0, 0), largeur: c.L, hauteur: c.l, rayon_coins: c.r_coin)
  }
  plaque = extrusion(plaque_esq, longueur: c.ép_couv)

  // Lèvre qui rentre dans le boîtier, avec un jeu de chaque côté.
  lèvre_esq = esquisse(plan: XY) {
    ext = rectangle(centre: (0, 0), largeur: c.L - 2 * (c.paroi + c.jeu),
                    hauteur: c.l - 2 * (c.paroi + c.jeu), rayon_coins: c.r_coin - c.paroi)
    int = rectangle(centre: (0, 0), largeur: c.L - 2 * (c.paroi + c.jeu + 1.2),
                    hauteur: c.l - 2 * (c.paroi + c.jeu + 1.2), rayon_coins: 1)
  }
  lèvre = extrusion(lèvre_esq, longueur: c.lèvre, sens: inverse)   // sous la plaque, fusion auto

  vis = perçage(sur: plaque.fin, vis: M3, tête: fraisée, traversant,
                positions: coins(largeur: c.L - 2 * c.plot_pos, hauteur: c.l - 2 * c.plot_pos))
}
```

`ensemble.assemblage` (minimal dans la v1 : une position, pas encore de contraintes d'assemblage) :
```
forme 1
assemblage "Boîtier capteur" {
  utilise "commun.param" comme c
  boîtier   = pièce("boitier.piece")                                  // fixe
  couvercle = pièce("couvercle.piece", position: (0, 0, c.H), retourné: non)
}
```

Notes :
- `logement_insert(M3)` et `perçage(vis: M3, tête: fraisée)` lisent une **table de normes** (`biblio/inserts.toml`, `biblio/vis.toml`). Exemple : insert thermique M3 court → Ø 4,0 mm, profondeur 5,7 mm + 1 mm. **Ces valeurs sont à faire valider par Bryan [estimation]**, chaque marque d'inserts ayant les siennes.
- Les cotes vérifiées en tête (plots à 5,5 mm du bord, lèvre de 1,2 mm, jeu 0,2 mm) sont cohérentes entre elles : la lèvre occupe 2,2 à 3,4 mm depuis le bord, le trou de vis 3,8 à 7,2 mm. **[estimation] : pas encore reconstruites par un moteur, évidemment.**

### 2.5 Exemple 3 — Support de tube : deux morceaux fusionnés

```
forme 1
// Support pour tube Ø 20, vissé sur une planche. Deux morceaux construits
// séparément, puis fusionnés, puis raccordés par un congé.

pièce "Support tube 20" {

  paramètres {
    tube_ø = 20 mm
    jeu    = 0.25 mm
    paroi  = 2.75 mm
    long   = 20 mm      // longueur du collier
    ép     = 5 mm       // épaisseur de la semelle
    enfonce = 1 mm      // le collier rentre de 1 mm dans la semelle
  }

  semelle_esq = esquisse(plan: XY) {
    s = rectangle(centre: (0, 0), largeur: 50, hauteur: long + 10, rayon_coins: 3)
  }
  semelle = extrusion(semelle_esq, longueur: ép)

  // Collier : révolution d'un rectangle autour d'un axe parallèle à X.
  axe_h = ép + tube_ø / 2 + jeu + paroi - enfonce
  collier_esq = esquisse(plan: XZ) {
    contour depuis (-long / 2, axe_h - tube_ø / 2 - jeu - paroi) {
      extérieur = droite(long)
      bord_d    = haut(paroi)
      alésage   = gauche(long)
      bord_g    = fermer()
    }
    axe = axe(depuis: (-long / 2, axe_h), vers: (long / 2, axe_h))
  }
  collier = révolution(collier_esq, autour: collier_esq.axe, fusion: non)
            // fusion: non → reste un morceau séparé, volontairement

  liaison = fusionner(semelle, collier)            // lien vérifié : recouvrement de 1 mm
  raccord = congé(liaison.jonction, rayon: 2)      // arêtes créées par la fusion

  fixations = perçage(sur: semelle.fin, vis: M4, tête: cylindrique, traversant,
                      positions: [(-19, 0), (19, 0)])
}
```

- `fusion: non` crée un morceau séparé. `fusionner(a, b)` les réunit. Le moteur **vérifie le lien** (décision n° 2) : recouvrement ou contact par une face → accepté ; contact par une arête ou un point → **refusé avec un message**.
- `liaison.jonction` = les arêtes nées de l'intersection des deux morceaux. OpenCascade les fournit : `SectionEdges()` et l'historique « Generated » des booléens, disponible depuis OCCT 7.3 — [doc 8.0](https://dev.opencascade.org/doc/occt-8.0.0/refman/html/class_b_rep_algo_a_p_i___builder_algo.html), [notes 7.3](https://old.opencascade.com/sites/default/files/documents/release_notes_7.3.0.pdf). **[vérifié pour l'existence de l'API ; comportement exact à confirmer à l'étape 4.]**
- Si l'on supprime la ligne `liaison`, la pièce finit avec **2 morceaux**. La reconstruction réussit, mais le compte rendu dit : « 2 morceaux : une pièce doit n'en avoir qu'un à la fin. Fusionner, ou exporter en pièces séparées ? »

### 2.6 Le compte rendu (ce que reçoit l'IA après chaque reconstruction)

```
RECONSTRUCTION support-tube.piece (forme 1) : OK en 0,21 s
morceaux : 1
volume : 9 842 mm³ — masse PLA (1,24 g/cm³) ≈ 12,2 g
encombrement : X 50,0 × Y 30,0 × Z 30,5 mm
opérations :
  semelle     extrusion     OK   6 faces
  collier     révolution    OK   4 faces   (morceau séparé : fusion: non)
  liaison     fusionner     OK   lien : recouvrement 1,0 mm
  raccord     congé r=2     OK   2 arêtes (liaison.jonction)
  fixations   perçage M4    OK   2 trous
contrôles :
  étanche (manifold) : oui
avertissements :
  ligne 28 · collier.côté.extérieur : surplomb à 90° sur 6 mm sous le collier
             (impression sans support risquée — imprimer semelle en bas ? collier couché ?)
```

En cas d'erreur, la forme est fixe et précise :
```
ERREUR ligne 31, colonne 22 · congé(liaison.jonction, rayon: 8)
  le congé de 8 mm ne tient pas : la paroi du collier ne fait que 2,75 mm.
  rayon maximal possible ≈ 2,7 mm. Suggestion : rayon: 2.5
ERREUR ligne 12 · « corps.côté.dessu » : nom inconnu. Vouliez-vous dire « corps.côté.dessus » ?
```

L'image de vérification n'est produite **que sur demande** (outil `image`, avec un angle de vue au choix).

### 2.7 Désigner une face sélectionnée

- L'humain clique une face. Le moteur renvoie son **nom stable** et un résumé géométrique :
  `corps.côté.dessus — plane, normale +Z, 26 × 30 mm, à Z = 4`.
- L'assistant de l'interface reçoit ce texte, pas une image. Si Bryan dit « un trou M3 ici », l'IA écrit :
  `trou_m3 = perçage(sur: corps.côté.dessus, vis: M3, traversant, positions: [(22, 0)])`,
  avec comme position le point cliqué, projeté dans le repère de la face.
- Une face peut avoir **plusieurs noms valables** (par exemple après une fusion). L'interface écrit le plus court ; le moteur accepte tous les autres.
- L'IA peut aussi écrire un **sélecteur** : `face(corps, la_plus_haute: +Z)`. Le compte rendu indique ce qu'il désigne (`→ corps.côté.dessus`). La commande « figer les sélecteurs » le remplace par le nom stable.

### 2.8 Comment l'interface réécrit le texte proprement (diffs minimaux)

Principe : **l'interface ne réécrit jamais tout le fichier**. Elle produit des *intentions* que le moteur traduit en remplacements de petits morceaux de texte.

1. **Arbre de syntaxe « sans perte »**. Le texte est analysé en un arbre qui garde **tout** : espaces, commentaires, retours à la ligne, ordre des arguments. Technique éprouvée de rust-analyzer, avec la crate `rowan` **[estimation : pas revérifié ce soir, mais très connu]**. Propriété testée en permanence : analyser puis réimprimer donne **exactement** le texte d'origine.
2. **Intentions** que l'interface peut émettre :
   - `changer_valeur(opération, argument, nouvelle valeur)` → remplace un seul nombre ;
   - `ajouter_opération(après: X, texte)` → insère un bloc formaté, sans toucher au reste ;
   - `renommer(ancien, nouveau)` → remplace partout où le nom est cité ;
   - `supprimer`, `déplacer`, `désactiver` (mise en commentaire).
3. **Les expressions sont protégées.** Si on glisse une cote dont la valeur est `aile - ep`, l'interface ne remplace pas l'expression par un nombre en silence. Elle propose : « modifier le paramètre `aile` » (choix par défaut) ou « remplacer l'expression par une valeur ».
4. **Une seule vérité.** Le moteur garde le texte et un numéro de version. Chaque modification, qu'elle vienne de l'IA, de l'interface ou d'un éditeur externe, est un « patch » fait sur une version donnée.
   - Si deux patchs se croisent, le moteur fusionne s'ils touchent des opérations différentes, sinon il refuse le second avec un message.
   - Le fichier sur disque est surveillé, donc l'édition dans un autre éditeur marche aussi.
5. **Annuler / Refaire = l'historique du texte.** C'est gratuit et fiable.
6. **L'aperçu de l'assistant** (accepter/refuser) : le moteur reconstruit une *copie* du texte avec le patch de l'IA. L'interface affiche le résultat en transparence et le diff en texte. « Accepter » applique le patch, « Refuser » jette la copie.

---

## 3. Les noms stables (nommage topologique)

### 3.1 Le problème, simplement

Une congé est posée sur « l'arête 12 ». On modifie une cote plus haut dans l'arbre. Le noyau renumérote ses arêtes, et « l'arête 12 » est maintenant une autre arête : le congé part ailleurs, ou casse. C'est la grande faiblesse historique de FreeCAD.

### 3.2 Ce que font les autres

- **FreeCAD 1.0** (nov. 2024) a intégré l'algorithme de « realthunder » **[vérifié]** — [annonce 1.0](https://freecad.github.io/Website/news/freecad-version-1-0-released/), [explication de l'auteur](https://github.com/realthunder/FreeCAD_assembly3/wiki/Topological-Naming).
  - Chaque face reçoit un nom construit à partir de l'**historique fourni par OpenCascade** : « générée par l'élément g1 de l'esquisse », « modifiée par telle opération ».
  - Exemple de codes : `;:G` (généré), `;:M` (modifié), `#7` (abrégé) — [code source](https://raw.githubusercontent.com/FreeCAD/FreeCAD/main/src/App/ElementNamingUtils.h).
  - Limites reconnues par l'auteur : noms très longs ; ils dépendent de la version de l'algorithme et d'OpenCascade ; le copier-coller les casse.
  - FreeCAD parle d'**atténuation**, pas de solution. Les congés et chanfreins insérés en milieu d'arbre restent fragiles ([Hackaday](https://hackaday.com/2024/11/20/freecad-version-1-0-released)).
  - FreeCAD 1.1 (mars 2026) annonce seulement des « améliorations continues » ([annonce 1.1](https://blog.freecad.org/2026/03/25/freecad-version-1-1-released/)).
  - Leçon : c'est très difficile à **ajouter après coup** sur un logiciel conçu sans.
- **Onshape** **[vérifié]**
  - Chaque opération a un identifiant hiérarchique (`id + "extrude1"`). On sélectionne par **requête d'historique** (`qCreatedBy`), réévaluée à chaque reconstruction — [doc FeatureScript](https://cad.onshape.com/FsDoc/library.html).
  - Une erreur est levée si l'élément a disparu ou est ambigu, au lieu de deviner — [explication d'un employé Onshape](https://forum.onshape.com/discussion/28627/please-explain-externally-disambiguated-transient-robust-tracked-unstable-ids-etc).
  - Les identifiants « transitoires » (numéros internes) ne servent **jamais** à stocker une référence.
  - **[estimation]** C'est robuste parce qu'on stocke une **recette** (« la face créée par tel segment dans telle opération ») et non un numéro, et que Parasolid fournit un historique très complet.
- **KCL (Zoo)** **[vérifié]** : tags posés sur les segments d'esquisse ; arête = paire de faces voisines (`sideFaces`) — [doc fillet](https://zoo.dev/docs/kcl-std/functions/std-solid-fillet).
- **CadQuery / build123d** : sélecteurs géométriques, aucun nom ([CadQuery](https://cadquery.readthedocs.io/en/latest/selectors.html), [build123d](https://build123d.readthedocs.io/en/latest/key_concepts.html)). Simple, mais une modification de forme peut faire viser une autre face.
- **OpenCascade fournit les briques** **[vérifié]** :
  - `BRepBuilderAPI_MakeShape::Generated / Modified / IsDeleted` et `BRepTools_History` disent, pour chaque opération, quelle face de sortie vient de quelle entité d'entrée — [doc](https://dev.opencascade.org/doc/refman/html/class_b_rep_tools___history.html) ;
  - OCAF/`TNaming` est un système de nommage complet mais lourd — [doc TNaming_Selector](https://dev.opencascade.org/doc/refman/html/class_t_naming___selector.html). FreeCAD ne l'utilise pas et a construit son propre système sur l'historique.
- **Recherche** **[vérifié pour les références]** :
  - Kripac 1997, graphe d'historique des faces — [CAD 29(2)](https://scilit.com/publications/27dcc93055f03e680baf99c7fedc3a5f) ;
  - Capoyleas, Chen & Hoffmann 1996, « generic naming » : historique + voisinage + désambiguïsation explicite — [PDF](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Capoyleas-Computer_aided_design-1996-Generic_naming_in_generative.pdf) ;
  - Marcheix & Pierra 2002, état de l'art (doi 10.1145/566282.566288) ;
  - Bidarra et al. 2005 : référencer les faces **de la fonction** plutôt que celles du solide final — [TU Delft](https://publications.graphics.tudelft.nl/papers/626) ;
  - travaux 2023-2024 sur le nommage persistant ne suivant **que les entités réellement référencées** — [CGVC 2023](https://diglib.eg.org/bitstream/handle/10.2312/cgvc20231193/061-063.pdf).

### 3.3 Stratégie recommandée pour nous

Six règles, à poser **dès l'étape 4 du plan**, avant les congés :

1. **Le nom d'une entité est une recette lisible**, pas un numéro.
   - Exemples : `corps.côté.dessus`, `corps.fin`, `renfort.face`, `liaison.jonction`.
   - Racine = nom de l'opération (écrit dans le texte, donc stable). Suite = **rôle** de l'entité, défini par l'opération.

   | Opération | Noms créés |
   |---|---|
   | extrusion | `début`, `fin`, `côté.<segment>` |
   | révolution | `côté.<segment>` (+ `début`/`fin` si moins d'un tour) |
   | congé, chanfrein | `<op>.face` ou `<op>.face(<arête d'origine>)` |
   | coque | `intérieur.<face d'origine>` |
   | perçage | `<op>.paroi`, `<op>.fond`, `<op>.lamage` |
   | booléens | `<op>.jonction` (arêtes d'intersection) |

2. **Les noms se propagent par l'historique du noyau.**
   - Une face *modifiée* (rognée, percée) **garde son nom**.
   - Une face *coupée en deux* reçoit `#1`, `#2`, triés par un critère géométrique déterministe (position du centre le long d'un axe fixe), **avec un avertissement d'ambiguïté** dans le compte rendu.
   - Deux faces *fusionnées* : la face porte les deux noms.
   - Le noyau doit donc fournir l'historique Generated/Modified/Deleted **à chaque opération** : c'est une exigence de l'interface « noyau » (§5).
3. **Les arêtes et les sommets ne sont jamais stockés** : ils sont **définis par leurs faces**. `arête(A, B)` = l'arête commune aux faces A et B ; un sommet = trois faces. C'est l'approche KCL et « generic naming ». Elle évite d'avoir à suivre séparément l'historique des arêtes. S'il y a plusieurs arêtes communes à A et B : `#1`/`#2` et un avertissement.
4. **Jamais de devinette silencieuse.**
   - Nom introuvable ou ambigu → **erreur claire** dans le compte rendu, avec les candidats les plus proches.
   - Dans l'interface : l'opération passe en rouge et propose « re-sélectionner », comme la réparation de SolidWorks.
5. **Le texte ne stocke que des noms-recettes.** La table « nom → face du noyau » est recalculée à chaque reconstruction et jamais sauvegardée : rien ne peut se désynchroniser.
6. **Les noms sont indépendants du noyau.** Les règles ci-dessus ne dépendent que de l'historique, pas d'OpenCascade. Le futur noyau Rust devra fournir le même historique. Les tests de comparaison entre les deux noyaux vérifieront **les mêmes noms**, pas seulement le même volume.

**Banc d'essai dédié** : une vingtaine de pièges classiques, à exécuter à chaque modification du moteur. Chaque fois : on modifie une cote en amont, puis on vérifie que les noms en aval visent toujours la bonne face. Exemples de pièges :
- allonger une extrusion sous un congé ;
- ajouter un bossage plus haut que la face percée ;
- faire passer un perçage de 1 à 2 trous ;
- couper une face en deux par un enlèvement ;
- inverser l'ordre de deux opérations.

**Honnêteté** : aucun logiciel n'a **résolu** ce problème, Onshape s'en approche le plus. Notre avantage : on le traite dès la fondation, sur un langage où les noms sont **écrits et lisibles**. L'humain ou l'IA peut donc réparer une référence cassée en modifiant un mot.

---

## 4. Le choix des briques Rust

*Toutes les licences ci-dessous sont compatibles GPL-3 **[vérifié]** : la FSF indique que la LGPL-2.1 et Apache-2.0 sont compatibles GPLv3 ([liste FSF](https://www.gnu.org/licenses/license-list.en.html)). MIT et BSD le sont aussi.*

### 4.1 Liaison avec OpenCascade (OCCT)

**Licence d'OCCT [vérifié]** : LGPL-2.1 + « Open CASCADE exception » ([texte](https://raw.githubusercontent.com/Open-Cascade-SAS/OCCT/master/OCCT_LGPL_EXCEPTION.txt)). Compatible avec notre GPL-3. Obligations à la distribution **[estimation]** :
- mentionner OCCT ;
- fournir (ou indiquer) les sources d'OCCT utilisées.

**Versions [vérifié]** :
- OCCT **8.0** est sorti en 2026, la 8.0.2 est la dernière ([annonce](https://dev.opencascade.org/content/open-cascade-technology-800-release)) ;
- Debian 13 (trixie) fournit la **7.8.1** en paquets (`libocct-*-7.8`) ([packages.debian.org](https://packages.debian.org/trixie/libocct-ocaf-7.8)).

| Option | État [vérifié] | Licence | Pour | Contre |
|---|---|---|---|---|
| **opencascade-rs** (bschwind) | crate `opencascade` 0.3.0 (08/2026), dernier commit 11/2026, lent ; OCCT ≥ 7.8 ; congés, chanfreins, booléens, coque, STEP, STL, maillage. Doc 0.3.0 non générée sur docs.rs — [dépôt](https://github.com/bschwind/opencascade-rs) | LGPL-2.1 | Le plus connu, bonne source d'inspiration | **Pas d'historique Generated/Modified** dans l'API publique (non trouvé) ; peu actif |
| **cadrum** (lzpel) | 0.9.3, OCCT **8.0.2** en statique, OCCT téléchargé tout compilé ; extrusion, révolution, balayage, coque, **congé, chanfrein**, booléens, maillage, STEP, STL, PNG ; **`id()` sur faces/arêtes et `iter_history()`** — [dépôt](https://github.com/lzpel/cadrum) | MIT | Le plus complet ; **seul à exposer un historique** ; zéro compilation d'OCCT | Projet d'une personne, jeune ; finesse de l'historique **non vérifiée** ; télécharge un binaire au build |
| **occt-wasm** | 8.7.0 (12/2026) : OCCT compilé en WebAssembly, exécuté par wasmtime ; 170+ fonctions, avec suivi d'historique — [docs.rs](https://docs.rs/crate/occt-wasm/latest) | MIT/Apache + OCCT LGPL | Pas de C++ du tout chez nous ; isolé (un plantage d'OCCT ne tue pas le logiciel) | Plus lent **[estimation]** ; dépend de wasmtime |
| **occt-rs** | « Early development », 38 commits — [dépôt](https://github.com/occt-rs/occt-rs) | **AGPL-3 + CLA** | — | **À écarter** : licence et maturité |
| **Notre propre pont** (cxx.rs) | n'existe pas ; ce que font déjà opencascade-rs et le fork de jneem ([Codeberg](https://codeberg.org/jneem/opencascade-rs)) | GPL-3 (le nôtre) | On expose **exactement** ce dont on a besoin, **surtout l'historique de chaque opération** ; petit (quelques centaines de lignes C++ **[estimation]**) | À écrire et maintenir ; compilation C++ sur la VM |

**Recommandation** :
- **Notre propre pont mince** (crate `cao-noyau-occt`), lié à l'**OCCT 7.8 de Debian** (`apt install`, rien à compiler, rapide sur la VM).
- Il ne contient que : primitives, extrusion, révolution, booléens, congés, chanfreins, coque, perçage ; **historique Generated/Modified/IsDeleted à chaque appel** ; maillage ; écriture STL et STEP.
- On **lit le code de cadrum et d'opencascade-rs** pour aller vite (licences MIT et LGPL : réutilisation permise sous GPL-3).
- **Plan B** : si au début de l'étape 2 l'historique de `cadrum` s'avère suffisant (un test d'une session : extrusion + congé + booléen, on regarde ce que `iter_history()` renvoie), on prend cadrum directement et on économise une étape.
- Ce choix reste réversible : tout est **derrière notre interface `Noyau`**.

### 4.2 Solveur de contraintes d'esquisse

| Option | État [vérifié] | Licence | Avis |
|---|---|---|---|
| **ezpz** (Zoo) | 0.2.29 (08/2026), Rust, solveur de KCL — [dépôt](https://github.com/KittyCAD/ezpz) | MIT | **Recommandé** : Rust natif, utilisé en production chez Zoo pour exactement notre usage |
| **slvs** (SolveSpace) | crate 0.6.0 de 2023, enveloppe la bibliothèque C de SolveSpace — [dépôt](https://github.com/thekakkun/rust_slvs) | GPL-3 | Plan B : solveur éprouvé, mais crate abandonnée et compilation C |
| **planegcs** (FreeCAD) | version WebAssembly/JS — [dépôt](https://github.com/Salusoft89/planegcs) | LGPL-2.1 | Pas pour Rust sans gros travail |
| **laman** | 0.4.0 (11/2026), Rust pur, détecte les degrés de liberté restants — [crates.io](https://crates.io/crates/laman) | MIT/Apache | Jeune ; à surveiller (la détection de « sous-contraint » est précieuse pour l'interface) |
| **Le nôtre** (Newton / Levenberg-Marquardt avec `levenberg-marquardt` ou `argmin`) | — | — | Seulement si ezpz déçoit. Ce n'est pas un petit travail [estimation : 3 à 5 sessions] |

**Recommandation** : **pas de solveur dans les premières étapes** (les contours cotés suffisent, §2.2), puis **ezpz** à l'étape 10, derrière notre petite interface `Solveur` pour pouvoir changer.

### 4.3 Interface graphique

| Option | État [vérifié] | Licence | Avis |
|---|---|---|---|
| **egui / eframe** | 0.38.1 (12/2026) ; vue 3D wgpu intégrée par `egui_wgpu::CallbackTrait`, avec un exemple officiel `custom3d_wgpu` — [doc](https://docs.rs/egui-wgpu/latest/egui_wgpu/trait.CallbackTrait.html) ; tests d'interface avec images de référence via `egui_kittest` — [doc](https://docs.rs/egui_kittest) | MIT/Apache | **Recommandé** : le plus utilisé pour les outils techniques, simple, testable sur la VM |
| **iced** | 0.14.0 (12/2025), widget `shader` pour la 3D — [doc](https://docs.rs/iced/latest/iced/widget/shader/index.html) | MIT | Plus joli, plus structuré, mais pas de version depuis un an |
| **Slint** | triple licence, dont GPLv3 — [prix](https://slint.dev/pricing) | GPL-3 OK | Très bon pour des écrans fixes, moins pour un outil dense comme la CAO **[estimation]** |
| **Bevy** | 0.20.1 (10/2026) | MIT/Apache | Moteur de jeu : la 3D est facile, mais l'interface dense (arbre, panneaux, champs) est pénible **[estimation]** |
| **wgpu seul** | 31.0.1 (12/2026) | MIT/Apache | Il faudrait tout faire à la main |

**Recommandation** : **egui + wgpu**. La vue 3D (notre code wgpu) est **la même** que celle du rendu hors écran de la VM : une seule crate `cao-rendu` sert aux deux.

### 4.4 Rendu hors écran sur la VM (sans carte graphique)

- **Recommandé : wgpu sur lavapipe** (le Vulkan logiciel de Mesa).
  - Paquet Debian `mesa-vulkan-drivers`. wgpu l'utilise dans sa propre intégration continue **[vérifié]** — [wgpu-py](https://wgpu-py.readthedocs.io/en/latest/start.html).
  - Les images de référence des tests doivent être **produites sur la VM elle-même** : de petites différences de pixels apparaissent d'une machine à l'autre.
- **Plan B** : backend OpenGL de wgpu sur llvmpipe **[estimation]**.
- OSMesa est à éviter (retiré de Mesa) **[estimation]**.
- Pour les tests automatiques, **on ne compare pas des images pixel par pixel** pour la géométrie : on compare des **chiffres** (volume, surfaces, encombrement, nombre de faces) et des **noms**. Les images ne servent qu'aux tests d'affichage, avec une tolérance.

### 4.5 MCP (accès IA)

- **rmcp**, SDK officiel Rust : 3.16.0 (12/2026), Apache-2.0, spécification MCP 2026-07-28 **[vérifié]** — [dépôt](https://github.com/modelcontextprotocol/rust-sdk).
- Transports : **stdio** (Claude Code lance notre programme) et **HTTP « streamable »** (l'interface ouverte expose le même serveur).
- Outils MCP proposés :

| Outil | Rôle |
|---|---|
| `ouvrir_projet`, `lister_pièces` | navigation |
| `lire_piece` | renvoie le texte et sa version |
| `ecrire_piece(texte, version)` | remplace tout le texte (usage « de A à Z ») → renvoie le compte rendu |
| `modifier_piece(patch, version)` | patch ciblé (usage assistant) → compte rendu |
| `reconstruire` | compte rendu seul |
| `mesurer(nom1, nom2)` | distance, angle, épaisseur |
| `sélection_courante` | ce que l'humain a sélectionné dans l'interface, avec noms et résumé géométrique |
| `image(vue, taille)` | PNG, sur demande seulement |
| `exporter(format, options)` | STL / 3MF |
| ressource `langage` | la spécification complète du langage, pour le contexte de l'IA |

- Le **terminal** (crate `cao-cli`) offre les mêmes commandes : `cao reconstruire boitier.piece`, `cao image …`, `cao exporter …`. C'est aussi l'outil de test principal sur la VM.

### 4.6 Export STL / 3MF

- **STL** : par OCCT (`StlAPI_Writer`) ou par la crate `stl_io` 0.11.1 (MIT) **[vérifié]**.
- **3MF** : OCCT ne l'écrit pas nativement (non trouvé). On écrit le maillage OCCT avec **`threemf`** 0.8.1, licence 0BSD **[vérifié]** — [dépôt](https://github.com/hannobraun/3mf-rs). Plan B : lib3mf (C++, BSD-2).
- **Recommandation** : **notre propre export pour les deux formats**, depuis le maillage. Ainsi l'export ne dépend pas du noyau et marchera tel quel avec le futur noyau Rust.

### 4.7 Noyaux Rust à surveiller (pour le futur noyau 100 % Rust)

- **Truck** : actif sur le dépôt, mais dernière publication en 09/2024, pas de congés robustes **[vérifié / estimation]** — [dépôt](https://github.com/ricosjp/truck).
- **Fornjot** : arrêté en 2026 **[vérifié]**.
- **Manifold** (booléens de maillage, via `manifold-csg`) **[vérifié]** — [dépôt](https://github.com/zmerlynn/manifold-csg). Excellent pour l'**analyse d'imprimabilité** plus tard, pas comme noyau B-rep.
- Conclusion : **personne n'a encore réussi un noyau B-rep Rust complet** (Fornjot vient d'abandonner). Notre noyau maison devra viser petit : plans, cylindres, cônes, tores, peut-être sphères, et les congés simples. Ce sont les surfaces de 90 % des pièces imprimées **[estimation]**. On basculera opération par opération, comme Bryan l'a prévu.

---

## 5. Le découpage du logiciel en crates

```
                  ┌──────────────────┐     ┌──────────────────┐     ┌────────────┐
                  │  cao-interface   │     │     cao-mcp      │     │  cao-cli   │
                  │ (egui, chat IA)  │     │ (serveur rmcp)   │     │ (terminal) │
                  └────────┬─────────┘     └────────┬─────────┘     └─────┬──────┘
                           └────────────────┬───────┴─────────────────────┘
                                   ┌────────▼────────┐
                                   │   cao-moteur    │  ← sans écran, API unique
                                   └─┬──────┬──────┬─┘
             ┌───────────────────────┘      │      └────────────────────┐
     ┌───────▼───────┐  ┌──────────▼───────┐  ┌───────────▼───┐  ┌─────▼──────┐
     │ cao-langage   │  │   cao-noms       │  │  cao-rendu    │  │ cao-export │
     └───────────────┘  └────────┬─────────┘  └───────────────┘  └────────────┘
                        ┌────────▼─────────┐   ┌───────────────┐
                        │   cao-noyau      │◄──┤ cao-esquisse  │
                        │ (interface seule)│   └───────────────┘
                        └──┬────────────┬──┘
               ┌───────────▼──┐   ┌─────▼─────────────┐
               │cao-noyau-occt│   │ cao-noyau-rust    │ (plus tard)
               └──────────────┘   └───────────────────┘
```

| Crate | Responsabilité | Dépend de | Test sur la VM |
|---|---|---|---|
| `cao-langage` | Analyse du texte en arbre sans perte, réimpression exacte, formatage, **intentions → patchs de texte**, messages d'erreur avec ligne et colonne, version du langage | rien (pur Rust) | Aller-retour exact sur des centaines de fichiers ; tests d'intentions |
| `cao-esquisse` | Géométrie 2D : contours, formes toutes faites, repères de plans ; plus tard le solveur (ezpz) | `cao-langage` (types) | Coordonnées attendues des contours |
| `cao-noyau` | **L'interface « noyau »** : types neutres (`Solide`, `Face`, `Arête`, identifiants transitoires), opérations, **`Historique`** (généré, modifié, supprimé) obligatoire pour chaque opération. Contient aussi un **noyau factice** pour tester le reste sans OCCT | rien | Tests du noyau factice |
| `cao-noyau-occt` | Implémentation par OpenCascade (pont C++ via cxx) : opérations, historique, maillage | `cao-noyau`, OCCT | Volumes et surfaces connus (cube, cylindre…), cohérence de l'historique |
| `cao-noms` | **Nommage stable** (§3.3) : propagation des noms par l'historique, résolution `arête(A, B)`, ambiguïtés | `cao-noyau` | Banc des pièges, avec le noyau factice **et** OCCT |
| `cao-moteur` | Le chef d'orchestre : ouvre un projet, évalue le texte (paramètres, unités), appelle le noyau, morceaux et règles de fusion, contrôles, **compte rendu**, versions et patchs, aperçus | tout ce qui précède | Fichiers d'exemples → comptes rendus de référence |
| `cao-export` | STL, 3MF (depuis le maillage) ; plus tard STEP | `cao-noyau` | Relecture des fichiers produits, étanchéité, volume |
| `cao-rendu` | Rendu wgpu : affichage de la pièce, surbrillance, sélection (renvoie l'identifiant de la face cliquée). **Même code pour la vue de l'interface et pour les images hors écran** | wgpu | Images sur lavapipe, tolérance |
| `cao-cli` | Commandes terminal (`reconstruire`, `image`, `exporter`, `vérifier`) | `cao-moteur`, `cao-rendu`, `cao-export` | C'est l'outil de test lui-même |
| `cao-mcp` | Serveur MCP (stdio + HTTP) | `cao-moteur` | Session MCP scriptée : écrire une pièce, lire le compte rendu |
| `cao-interface` | Fenêtre egui : vue 3D, arbre, panneau de propriétés, éditeur de texte, chat assistant | `cao-moteur`, `cao-rendu` | `egui_kittest` sur la VM ; **essais réels par Bryan sur son PC** |
| *(plus tard)* `cao-noyau-rust` | Notre noyau | `cao-noyau` | Comparaison automatique avec OCCT : volume, surfaces, encombrement, **noms**, distance entre maillages |

Règles d'architecture :
- **Seul `cao-noyau-occt` contient du C++.** Aucune autre crate ne connaît OpenCascade.
- **L'interface n'a aucun privilège** : tout ce qu'elle fait passe par l'API de `cao-moteur`, la même que celle du MCP. Si l'IA ne peut pas faire une chose, l'humain non plus, et inversement.
- 11 crates, c'est beaucoup pour démarrer **[estimation]**. On peut commencer à 6 (`langage`, `noyau`, `noyau-occt`, `moteur`, `cli`, `export`) et séparer les autres au moment où elles apparaissent dans le plan.

---

## 6. Plan des premières étapes (en temps d'agent)

**Unité** : une « session » = une nuit de travail d'un agent comme celle-ci. **Toutes les durées sont des estimations.** Elles supposent que la VM compile sans encombre ; la première compilation liée à OCCT est l'inconnue principale.

| # | Étape | Contenu | Test sur la VM | Sessions |
|---|---|---|---|---|
| 0 | **Socle** | Espace de travail Cargo, licence GPL-3, crates vides, OCCT de Debian installé sur la VM, `compil-distant.py` qui passe | `cargo test` vide qui passe ; un appel C++ « bonjour OCCT » qui renvoie la version | 1 |
| 1 | **Langage v0** | Analyse sans perte, arbre, erreurs avec ligne et colonne, formatage, paramètres et unités. Aucune géométrie. | Aller-retour exact ; 30 fichiers d'erreurs → messages attendus ; tests de propriétés (texte aléatoire → jamais de plantage) | 2 |
| 2 | **Noyau v0** | Interface `cao-noyau` + noyau factice + `cao-noyau-occt` : boîte, extrusion d'un polygone, booléens, **historique**, maillage. Début : test d'une session sur l'historique de cadrum (décision du §4.1). | Volumes connus à 1e-6 près ; historique d'une extrusion = une face latérale par segment | 2-3 |
| 3 | **Esquisse cotée + extrusion / enlèvement / révolution + export STL** | Contours, rectangle, cercle, plans, extrusion (longueur, symétrique, jusqu'à), enlèvement, révolution ; compte rendu texte ; `cao reconstruire` et `cao exporter stl` | Pièces de référence → comptes rendus de référence (volume, encombrement) ; STL relu, étanche, même volume | 2 |
| 4 | **Noms stables v1** | `cao-noms` : noms d'extrusion et de révolution, propagation, `arête(A, B)`, erreurs d'ambiguïté | **Banc des pièges** (§3.3), d'abord 10 cas ; tous verts | 2-3 |
| 5 | **Congés, chanfreins, perçages** | Sur arêtes nommées ; tables M3/M4/M5 et inserts ; erreurs claires (« rayon trop grand ») | Les 3 exemples du §2 se reconstruisent ; volumes vérifiés à la main sur des cas simples ; pièges du banc avec congés | 2 |
| 6 | **Morceaux** | Fusion automatique (et `fusion: non`), Fusionner / Creuser / Garder le commun, contrôle du lien (face oui, arête ou point non), règle « un seul morceau à la fin », coque | Cas de contact par face, par arête, par point, sans contact → résultats attendus ; exemple 3 complet | 1-2 |
| 7 | **Export 3MF + contrôles** | 3MF avec unités en mm ; choix à l'export « fusionner ou pièces séparées » ; contrôle d'étanchéité | 3MF relu par `threemf` ; **[à décider]** ouverture par PrusaSlicer ou OrcaSlicer en ligne de commande sur la VM | 1 |
| 8 | **Accès IA : MCP + terminal** | `cao-mcp` (stdio), outils du §4.5, ressource « langage » ; spécification du langage rédigée pour l'IA | Session MCP scriptée ; puis **vrai essai** : un agent modélise les 3 exemples de A à Z à partir de leur seule description, mesure du nombre d'allers-retours | 1-2 |
| 9 | **Rendu hors écran** | `cao-rendu` (wgpu), image sur demande, vues standard, noms affichés au survol plus tard | PNG produits sur lavapipe, comparés avec tolérance ; `cao image` | 1-2 |
| 10 | **Solveur d'esquisse** | Bloc `contraintes { … }` avec ezpz ; état sous-contraint / sur-contraint dans le compte rendu | Esquisses classiques (rectangle tangent à un cercle…) → coordonnées attendues | 2 |
| 11 | **Interface v1** | egui : vue 3D, sélection → nom stable, arbre des opérations, panneau de cotes qui écrit des intentions, éditeur de texte synchronisé, export | `egui_kittest` sur la VM (clic simulé → texte attendu) ; **Bryan teste sur son PC** | 3-4 |
| 12 | **Assistant dans l'interface** | Chat ; la sélection courante est envoyée à l'IA ; aperçu en transparence ; accepter / refuser | Faux modèle scripté sur la VM ; vrai essai par Bryan (« un trou M3 ici ») | 1-2 |

**Total ≈ 21 à 29 sessions [estimation]**. Le résumé dit « 15 à 25 » si l'on fait les crates en 6 et si cadrum suffit, ce qui retire 3 à 4 sessions.

Ordre et logique :
- **Le moteur et l'accès IA sont prêts (étape 8) avant l'interface (étape 11).** C'est voulu : à partir de l'étape 8, Bryan peut déjà faire modéliser des pièces imprimables par l'IA dans un terminal et les imprimer. L'interface suit.
- **Les noms stables (étape 4) passent avant les congés (étape 5)**, sinon on referait l'erreur de FreeCAD.
- À chaque étape, un fichier d'exemples grossit (`exemples/*.piece`) avec ses comptes rendus de référence. C'est le filet de sécurité principal.
- **Pour que le projet reste petit** : chaque étape se termine par un commit propre et un rapport. On peut s'arrêter après n'importe quelle étape avec quelque chose qui marche.

---

## 7. Risques et points à décider par Bryan

### Décisions

**D1 — Langue des mots-clés du langage**
- a) **Français** (`esquisse`, `extrusion`, `congé`, `perçage`) avec accents ;
- b) Anglais (`sketch`, `extrude`, `fillet`) ;
- c) Les deux acceptés, le français affiché.
- **Recommandation : a)**. C'est l'outil de Bryan, la lisibilité prime, et l'IA lit la spécification dans son contexte. Les accents sont acceptés partout, et une écriture sans accent (`conge`) est tolérée et corrigée par le formatage. Le c) double tout pour peu de gain. Le b) n'aurait de sens que pour viser une communauté internationale dès le départ.

**D2 — Liaison OpenCascade**
- a) **Notre pont mince (cxx) + OCCT de Debian** ;
- b) cadrum tel quel ;
- c) occt-wasm.
- **Recommandation : a)**, avec un **test d'une session de b)** au début de l'étape 2 : si l'historique de cadrum suffit, on prend b). Le c) garde l'intérêt d'isoler les plantages d'OCCT ; à garder en réserve.

**D3 — Esquisses**
- a) **Contours cotés d'abord, solveur ezpz à l'étape 10** ;
- b) Solveur dès l'étape 3 ;
- c) Pas de solveur du tout (contours seulement).
- **Recommandation : a)**. Pour l'impression 3D, la plupart des profils sont des contours droits cotés. Le solveur est indispensable à l'interface (dessiner à main levée puis coter), donc il viendra, mais il ne doit pas bloquer l'accès IA.

**D4 — Puissance du langage**
- a) **Déclaratif sans boucles ni fonctions (v1)** ;
- b) Avec boucles et conditions ;
- c) Déclaratif, plus des « fonctions métier » maison dans des fichiers séparés (plus tard).
- **Recommandation : a) maintenant, c) ensuite.** Le b) ruinerait la synchronisation avec l'interface, comme chez CadQuery.

**D5 — Quel modèle d'IA pour le chat de l'interface ?**
- a) **API Claude avec la clé de Bryan**, derrière une petite interface pour en changer ;
- b) Pas de chat interne : l'interface montre seulement ce que fait un agent externe (Claude Code via MCP) ;
- c) Modèle local.
- **Recommandation : a) avec b) gratuit.** De toute façon, le MCP fonctionne avec n'importe quel client. Le c) : les modèles locaux sont aujourd'hui faibles sur ce genre de tâche **[estimation]**.

**D6 — Où vit l'assemblage dans la v1**
- a) **Positionnement simple** (position, rotation) ;
- b) Contraintes d'assemblage (coïncidence, coaxialité) dès la v1 ;
- c) Pas d'assemblage dans la v1 : export en pièces séparées seulement.
- **Recommandation : a)**. La décision n° 2 de Bryan (2e pièce → assemblage automatique) est respectée. Les contraintes d'assemblage sont un chantier à part.

**D7 — Validation par un vrai slicer sur la VM**
- a) **Oui** : installer PrusaSlicer ou OrcaSlicer (en ligne de commande) sur la VM et découper chaque exemple ;
- b) Non, nos contrôles suffisent ;
- c) Plus tard, avec l'onglet Impression.
- **Recommandation : a)**. Coût faible, et c'est la seule preuve que le 3MF est réellement imprimable. **Attention** : c'est une installation sur la VM, que Bryan doit autoriser.

### Risques

| Risque | Gravité | Parade |
|---|---|---|
| **Nommage stable plus dur que prévu** (faces coupées, congés qui fusionnent des faces) | Haute | Pris en premier (étape 4), banc de pièges, erreurs explicites plutôt que devinettes ; les noms sont lisibles, donc réparables à la main ou par l'IA |
| **OCCT plante ou échoue** sur certains congés ou booléens (connu dans FreeCAD) **[estimation]** | Moyenne | Messages clairs (« rayon trop grand ») ; option D2-c (wasm) pour isoler les plantages ; banc de cas difficiles |
| **Compilation OCCT / C++ sur la VM** longue ou fragile | Moyenne | Paquets Debian (rien à compiler) ; plan B cadrum (binaire précompilé) |
| **L'IA écrit mal un langage qu'elle n'a jamais vu** | Moyenne | Langage petit et régulier, spécification et exemples dans le contexte (ressource MCP), erreurs avec suggestions ; mesuré dès l'étape 8 |
| **Synchronisation texte ↔ interface** qui dérive (l'interface casse la mise en forme ou les expressions) | Moyenne | Arbre sans perte, intentions, tests « aller-retour exact » permanents ; langage limité (D4) |
| **Dérive de périmètre** : un logiciel de CAO peut avaler des années | **Haute** (Atmosphere passe avant) | Plan par étapes livrables, s'arrêter après chacune ; v1 = impression 3D uniquement ; tôlerie, assemblage avancé et noyau Rust explicitement **hors v1** |
| **Licences** | Faible | Toutes les briques retenues sont compatibles GPL-3 [vérifié] ; occt-rs (AGPL + CLA) écarté ; fichier `LICENCES-TIERS.md` dès l'étape 0 |
| **Rendu logiciel lent sur la VM** | Faible | Les tests portent sur des chiffres, pas des images ; images petites |
| **Bibliothèques jeunes** (cadrum, ezpz, laman) qui changent d'API ou s'arrêtent (cf. Fornjot) | Moyenne | Toujours derrière nos interfaces (`Noyau`, `Solveur`) ; versions figées dans `Cargo.lock` |

---

## Lexique

- **Noyau géométrique** : la bibliothèque qui calcule vraiment les formes (extrusions, congés, booléens). OpenCascade en est un, libre.
- **B-rep** : représentation par les bords. Une pièce = des faces exactes (plans, cylindres…) reliées par des arêtes. C'est ce qu'utilisent SolidWorks et OpenCascade, par opposition au maillage en triangles (STL).
- **Booléen** : fusionner, creuser, garder le commun.
- **Historique (Generated/Modified/Deleted)** : ce que le noyau dit après chaque opération : « cette face vient de ce segment », « cette face a été rognée », « celle-ci a disparu ».
- **Crate** : un module Rust, une brique du logiciel.
- **MCP** : protocole standard qui permet à une IA (Claude Code, etc.) d'utiliser les outils d'un logiciel.
- **Arbre sans perte** : représentation interne du texte qui garde absolument tout (espaces, commentaires), pour pouvoir modifier un seul mot sans déranger le reste.
- **lavapipe** : carte graphique « simulée » par le processeur, pour faire des images sur une machine qui n'en a pas.
- **cxx** : outil qui permet à Rust d'appeler du C++ proprement.

## Sources principales

- Langages :
  - [OpenSCAD manuel](https://en.wikibooks.org/wiki/OpenSCAD_User_Manual/The_OpenSCAD_Language)
  - [CadQuery](https://github.com/CadQuery/cadquery), [sélecteurs](https://cadquery.readthedocs.io/en/latest/selectors.html)
  - [build123d](https://github.com/gumyr/build123d)
  - [KCL réglages](https://zoo.dev/docs/kcl-lang/settings), [fillet KCL](https://zoo.dev/docs/kcl-std/functions/std-solid-fillet), [arbre Zoo](https://zoo.dev/docs/zoo-design-studio/features/workspace/feature-tree), [solveur ezpz](https://zoo.dev/blog/announcing-solver)
  - [FeatureScript intro](https://cad.onshape.com/FsDoc/intro.html)
- Recherche IA : [CADCodeVerify](https://arxiv.org/abs/2410.05340), [CAD-Coder](https://arxiv.org/abs/2505.19713), [Text-to-CadQuery](https://arxiv.org/html/2505.06507v1), [CADTestBench](https://arxiv.org/html/2605.07807v1), [Text2CAD](https://arxiv.org/abs/2409.17106)
- Nommage :
  - [FreeCAD TNP (realthunder)](https://github.com/realthunder/FreeCAD_assembly3/wiki/Topological-Naming), [FreeCAD 1.0](https://freecad.github.io/Website/news/freecad-version-1-0-released/), [FreeCAD 1.1](https://blog.freecad.org/2026/03/25/freecad-version-1-1-released/)
  - [Onshape forum ids](https://forum.onshape.com/discussion/28627/please-explain-externally-disambiguated-transient-robust-tracked-unstable-ids-etc)
  - [OCCT BRepTools_History](https://dev.opencascade.org/doc/refman/html/class_b_rep_tools___history.html)
  - [Capoyleas et al.](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Capoyleas-Computer_aided_design-1996-Generic_naming_in_generative.pdf), [Bidarra et al.](https://publications.graphics.tudelft.nl/papers/626)
- Briques :
  - [opencascade-rs](https://github.com/bschwind/opencascade-rs), [cadrum](https://github.com/lzpel/cadrum), [occt-wasm](https://docs.rs/crate/occt-wasm/latest), [occt-rs](https://github.com/occt-rs/occt-rs)
  - [exception OCCT](https://raw.githubusercontent.com/Open-Cascade-SAS/OCCT/master/OCCT_LGPL_EXCEPTION.txt), [compatibilités FSF](https://www.gnu.org/licenses/license-list.en.html)
  - [ezpz](https://github.com/KittyCAD/ezpz), [slvs](https://github.com/thekakkun/rust_slvs), [laman](https://crates.io/crates/laman)
  - [egui_wgpu](https://docs.rs/egui-wgpu/latest/egui_wgpu/trait.CallbackTrait.html), [egui_kittest](https://docs.rs/egui_kittest), [Slint licences](https://slint.dev/pricing)
  - [rmcp](https://github.com/modelcontextprotocol/rust-sdk), [threemf](https://github.com/hannobraun/3mf-rs), [Fornjot](https://github.com/hannobraun/fornjot), [manifold-csg](https://github.com/zmerlynn/manifold-csg)

**Limites de cette étude** :
- Les faits « [vérifié] » ont été vérifiés par recherche web le 20/12/2026, parfois via des extraits de pages et non la page entière.
- Rien n'a été compilé ni testé : les durées, les tailles et le comportement exact de l'historique OCCT/cadrum sont des estimations, à confirmer aux étapes 0 et 2.
- Les cotes des exemples (inserts, jeux) sont à faire valider par Bryan, qui est du métier.
