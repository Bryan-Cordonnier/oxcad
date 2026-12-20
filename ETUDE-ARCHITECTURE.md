# Étude d'architecture — logiciel de CAO libre « IA d'abord »

*Rédigée le 20/12/2026 par un agent (Claude Opus 5.5) pour Bryan. Aucune ligne de code du logiciel n'a été écrite : c'est une étude.*

**Comment lire ce document.** Chaque affirmation importante est marquée :
- **[vérifié]** : je l'ai lu dans une source citée (lien en fin de section) ;
- **[connu]** : connaissance générale solide du domaine, mais je ne l'ai pas revérifiée ce soir ;
- **[estimation]** : mon avis ou une estimation, à confirmer par la pratique.

Les mots de code (langage de modélisation, noms de crates, de fonctions) sont **en anglais**, comme demandé. Le texte explicatif est en français.

---

## 0. Résumé en une page

1. **Le langage** : un texte maison, **déclaratif**, organisé comme l'arbre de création de SolidWorks : une suite de **fonctions nommées** (`sketch`, `extrude`, `fillet`, `hole`…), chacune écrite comme **un bloc de champs**, exactement comme la boîte de dialogue de la fonction dans SolidWorks. Ce n'est **pas** un langage de programmation (pas de boucles au départ), et c'est voulu : c'est ce qui permet à l'interface de réécrire le texte proprement.
2. **Les noms stables** : on ne stocke **jamais** de numéro de face dans le texte. On désigne une face par **qui l'a créée et à partir de quoi** : `base.side(c)` = « la face latérale de l'extrusion `base` née du trait `c` de l'esquisse ». C'est la méthode d'Onshape et de KCL, appuyée par l'historique des opérations d'OpenCascade. Quand une référence devient ambiguë, le moteur **refuse et le dit** au lieu de deviner.
3. **Les briques** : OpenCascade via **une petite couche C++ à nous** (une « façade » d'une cinquantaine de fonctions) branchée à Rust par `cxx` ; solveur d'esquisse **écrit en Rust** derrière une interface, avec planegcs (FreeCAD) en réserve ; interface **egui + wgpu** ; rendu sans écran **wgpu + lavapipe** sur la VM ; MCP avec **rmcp** (le SDK Rust officiel).
4. **Le découpage** : 12 crates, dont un **moteur sans écran** (`cad-engine`) et trois clients égaux : interface (`cad-ui`), serveur MCP (`cad-mcp`), terminal (`cad-cli`).
5. **Le plan** : environ **18 à 22 sessions d'agent** (une session ≈ une nuit de travail d'agent) jusqu'à une première version utilisable [estimation]. Tout se teste sur la VM sauf l'interface, testée sur le PC de Bryan.
6. **Neuf décisions à prendre par Bryan** (section 7), chacune avec une recommandation.

---

## 1. Les langages de CAO existants

### 1.1 OpenSCAD
- **Principe** : on décrit la pièce par des opérations ensemblistes sur des primitives (cube, cylindre, union, différence). Le résultat est un **maillage** (triangles), pas un vrai volume mathématique (B-rep). [connu]
- **Niveau d'abstraction** : bas. Pas de congés natifs (on les fabrique à la main avec `minkowski` ou des astuces), pas de notion de face : impossible de dire « cette face-là ». [connu]
- **Lisibilité** : bonne pour des pièces simples, mauvaise dès qu'il y a des congés ou des positions calculées.
- **Pour une IA** : très connu des IA (énormément d'exemples en ligne), facile à générer. Mais l'IA doit calculer elle-même toutes les positions, ce qui est la source d'erreurs n°1. [estimation]
- **Synchronisation avec une interface** : quasi impossible. C'est un programme : l'interface ne peut pas « cliquer » sur une face et réécrire le texte.
- **État** : le moteur de géométrie Manifold (rapide) est devenu le moteur par défaut des versions de développement en août 2025 ; certaines fonctions (minkowski) dépendent encore de l'ancien moteur CGAL. [vérifié]
- **On reprend** : la simplicité, le « customizer » (des paramètres en tête de fichier que l'on règle avec des curseurs).
- **On évite** : le maillage comme modèle, l'absence de faces nommées, le calcul manuel de tout.

### 1.2 CadQuery (Python, sur OpenCascade)
- **Principe** : bibliothèque Python « en chaîne » : `Workplane("XY").box(…).faces(">Z").workplane().hole(…)`. Vrai B-rep (OpenCascade). Licence Apache-2.0. [connu]
- **Sélection des faces** : par **sélecteurs textuels** : `">Z"` = la face la plus haute selon Z, `"%Line"` = les arêtes droites. Pratique mais **fragile** : si la pièce change, « la face la plus haute » peut devenir une autre face. Les arêtes non droites ne sont pas renvoyées par la plupart des sélecteurs. [vérifié]
- **Pour une IA** : c'est aujourd'hui le langage le plus étudié pour la génération par IA : *Text-to-CadQuery* (2025, ~170 000 couples texte/code), *CAD-Recode*, *CAD-Coder*, et des bancs d'essai 2026 (Text2CAD-Bench, CADTestBench) qui ajoutent des **tests exécutables sur la géométrie produite**. [vérifié] Leçon pour nous : un retour **vérifiable en texte** (cotes, volumes, contrôles) est exactement ce que la recherche utilise pour juger l'IA.
- **Synchronisation interface** : non (c'est du Python arbitraire).
- **On reprend** : OpenCascade, les sélecteurs comme **aide de secours**, l'idée de « plan de travail sur une face ».
- **On évite** : Python arbitraire comme format de pièce ; les sélecteurs positionnels comme mécanisme principal.

### 1.3 build123d (Python, sur OpenCascade)
- **Principe** : successeur moderne de CadQuery, deux styles : « builder » (blocs `with BuildPart():`) et « algèbre » (`part = Box(…) - Cylinder(…)`). Licence Apache-2.0. [connu]
- **Sélection** : par listes filtrées et triées (`edges().filter_by(GeomType.CIRCLE)`, `sort_by(Axis.Z)`), plus `Select.LAST`/`Select.NEW` (« les arêtes créées par la dernière opération »). La doc reconnaît que `Select.NEW` ne renvoie rien après un congé dans certains cas et n'existe pas en mode algèbre. [vérifié]
- **On reprend** : l'idée « **les éléments créés par telle opération** » (c'est la bonne idée, la même qu'Onshape) ; le filtrage par type (`circle`, `line`).
- **On évite** : deux styles concurrents dans un même langage.

### 1.4 KCL (Zoo, ex-KittyCAD)
- **Principe** : langage conçu exprès pour la CAO, **écrit en Rust** (`kcl-lib`), avec l'interface Zoo Design Studio qui **écrit dans le texte** quand on modélise à la souris. C'est le projet le plus proche de ce que veut Bryan. [vérifié]
- **Noms de faces** : par **étiquettes** : on écrit `$myTag` sur un segment d'esquisse, et la face latérale née de ce segment porte ce nom après extrusion ; `START`/`END` désignent toujours les faces de début/fin. `faceOf(extrude001, face = …)` pour esquisser sur une face. KCL 2.0 ajoute des **blocs d'esquisse avec solveur de contraintes**. [vérifié]
- **Licence / limite majeure** : l'application et `kcl-lib` sont sous MIT, mais **le moteur de géométrie est propriétaire et tourne chez Zoo** ; l'application reçoit une **vidéo** du modèle. Inutilisable tel quel pour un logiciel libre hors ligne. [vérifié, sources secondaires]
- **Niveau d'abstraction** : moyen. On reste au niveau « esquisse + extrusion + congé », pas au niveau « tôle avec rayon et jeu ».
- **On reprend** : **les étiquettes sur les segments d'esquisse qui nomment les faces** (cœur de notre stratégie de noms), START/END, l'écriture du texte par l'interface.
- **On évite** : le style « tuyau » (`|>`) qui enchaîne tout sur une ligne et rend les diffs illisibles ; le moteur distant ; la syntaxe qui change entre versions (la doc mélange KCL 1.0 et 2.0, signe d'instabilité). [vérifié]

### 1.5 Onshape FeatureScript
- **Principe** : langage dans lequel **sont écrites les fonctions** d'Onshape (extrusion, congé…). L'utilisateur ne voit pas un texte de sa pièce : il voit la liste des fonctions avec leurs boîtes de dialogue. [connu]
- **Noms de faces** : pas de numéros. On désigne la géométrie par des **requêtes** évaluées à chaque reconstruction, en particulier `qCreatedBy(id)` = « ce qu'a créé l'opération `id` ». Les identifiants « transitoires » sont explicitement instables, même pour un simple changement de cote ; Onshape demande de toujours passer par des requêtes. [vérifié]
- **On reprend** : **deux niveaux bien séparés** — (1) la *définition* d'une fonction (code, écrit par nous en Rust), (2) la *pièce* = une liste d'appels de fonctions avec des champs (le texte de Bryan) ; les requêtes « créé par ».
- **On évite** : faire écrire du code de bas niveau à l'utilisateur.

### 1.6 Tableau de synthèse [estimation, sur la base des sources ci-dessus]

| Langage | Abstraction | Lisibilité | Facile pour une IA | Synchro interface | Noms de faces |
|---|---|---|---|---|---|
| OpenSCAD | bas (maillage) | bonne si simple | oui, mais calculs manuels | non | aucun |
| CadQuery | moyen | moyenne | oui (le plus étudié) | non | sélecteurs fragiles |
| build123d | moyen | bonne | oui | non | « créé par la dernière op » |
| KCL | moyen | bonne | oui | **oui** | **étiquettes** |
| FeatureScript | haut côté utilisateur | (invisible) | — | **oui** (liste de fonctions) | **requêtes « créé par »** |
| **Le nôtre** | **haut** (fonctions métier) | visée : très bonne | visée : oui | **oui, par construction** | étiquettes + requêtes + historique |

**Sources** : [OpenSCAD — Manifold par défaut](https://lists.openscad.org/empathy/thread/WC6UVRBYPBFHCXY5Z4BFBUOXWMTDSYAN) · [CadQuery — sélecteurs](https://cadquery.readthedocs.io/en/latest/selectors.html) · [build123d — sélection](https://build123d.readthedocs.io/en/latest/topology_selection.html) · [Text-to-CadQuery](https://arxiv.org/abs/2505.06507) · [Text2CAD-Bench](https://arxiv.org/pdf/2605.18430) · [CADTestBench](https://arxiv.org/html/2605.07807v1) · [KCL — esquisse sur face](https://zoo.dev/docs/kcl-book/sketch_on_face.html) · [KCL — types/étiquettes](https://zoo.dev/docs/kcl-lang/types) · [Zoo — solveur KCL 2.0](https://docs.zoo.dev/blog/announcing-solver) · [kcl-lib](https://docs.rs/crate/kcl-lib/latest) · [Zoo — présentation de KCL](https://docs.zoo.dev/research/introducing-kcl) · [Onshape — requêtes et identifiants](https://forum.onshape.com/discussion/28627/please-explain-externally-disambiguated-transient-robust-tracked-unstable-ids-etc) · [Onshape — architecture API](https://onshape-public.github.io/docs/api-intro/architecture)

---

## 2. Premier jet de notre langage

### 2.1 Les choix, et pourquoi

| Question | Choix proposé | Raison |
|---|---|---|
| Déclaratif ou impératif ? | **Déclaratif** : une liste ordonnée de fonctions, comme l'arbre de création | L'interface doit pouvoir modifier une fonction sans comprendre un programme. L'ordre = l'historique. |
| Format | **Texte maison, d'allure Rust** (accolades, `name: value`) | RON/TOML : pas de vraie notation pour les cotes calculées (`leg - 12`), pour les références de faces, ni pour les esquisses → illisible. Du vrai Rust : il faudrait compiler, et l'interface ne pourrait pas le réécrire. |
| Forme d'une fonction | **Un bloc de champs** = la boîte de dialogue SolidWorks | Pour l'interface, changer un rayon = remplacer **un seul nombre**. Pour l'IA, chaque champ a un nom explicite. Pour Bryan, c'est ce qu'il connaît. |
| Programmation (boucles, fonctions) | **Non au départ** : paramètres + expressions + fonctions « répétition » (`pattern`) | Garde le texte réécrivable par l'interface. Les « fonctions maison » viendront plus tard (décision 7.5). |
| Unités | `mm` par défaut, unités explicites acceptées (`2 in`, `30 deg`) | Impression 3D = mm. |
| Langue | Mots-clés et noms **en anglais** ; libellés de l'interface traduits | Règle du 20/12. |
| Extension de fichier | à choisir (décision 7.9), ci-dessous `.part` | — |

**Règles de base du langage :**
- Un fichier = **une pièce** (`part`). Un assemblage = un autre fichier (`assembly`) qui place des pièces.
- Chaque fonction a un **nom unique** choisi par l'auteur (`base`, `inner_round`). L'IA et l'interface en génèrent un par défaut (`extrude1`) que l'on peut renommer ; le renommage met à jour toutes les références (comme dans un éditeur de code).
- `params { … }` : les cotes pilotantes, réglables depuis l'interface (curseurs, comme le *customizer* OpenSCAD et la table de paramètres SolidWorks).
- Les **morceaux** s'appellent `body` dans le code. Chaque fonction qui crée de la matière a un champ `body:` : `auto` (par défaut : fusion si contact, sinon nouveau morceau), `new`, ou le nom d'un morceau existant.
- Des **fonctions métier** : `hole` (avec `size: M3`, `fit: clearance`/`tap`/`heat_insert`), plus tard `sheet` (tôle : chemin, épaisseur, rayon, jeu). La forme exacte (diamètre de perçage, profondeur de l'insert) vient d'une **table du logiciel**, pas du texte.

### 2.2 Comment on désigne une face (aperçu, détail en section 3)

| Écriture | Signifie |
|---|---|
| `base.start`, `base.end` | face de départ / d'arrivée de l'extrusion `base` |
| `base.side(c)` | face latérale née du trait `c` de l'esquisse |
| `edge_between(base.side(c), base.side(d))` | l'arête commune à ces deux faces |
| `base.edges(start)` | toutes les arêtes de la face de départ |
| `pocket.floor`, `pocket.walls` | fond et parois d'un enlèvement |
| `hole1.bore` | la paroi cylindrique du trou |
| `face(base.side(c), near: (40, 0, 4))` | secours : si `side(c)` a été coupée en deux, celle qui est la plus proche de ce point |

### 2.3 Les esquisses : deux écritures pour une même chose

- **Écriture « cotée »** (celle que l'IA préfère) : on trace un chemin avec des coordonnées calculées à partir des paramètres. L'esquisse est entièrement définie d'office.
- **Écriture « contrainte »** (celle que l'interface produit quand on dessine à la souris) : des entités avec leurs positions approximatives + des contraintes (`horizontal`, `coincident`, `distance`…). Le solveur calcule les positions exactes.

Les deux peuvent se mélanger dans une même esquisse. Chaque segment a un **nom court** (`a`, `b`, `c`… ou un nom parlant `floor`, `wall`) : c'est lui qui nommera les faces.

### 2.4 Exemple 1 — Équerre percée avec congés

Équerre en L de 50 × 50 mm, épaisseur 4, largeur 30, deux trous de vis M5 par aile, congé intérieur R6, petits chanfreins sur les bords.

```
// bracket.part — L bracket, 2 x M5 holes per leg
part "Bracket" {
    units: mm
    material: PETG

    params {
        t = 4          // thickness
        w = 30         // width
        leg = 50       // leg length (outside)
        inner_r = 6    // inner fillet radius
    }

    // L profile drawn in the side plane (XZ), extruded along Y
    sketch profile {
        plane: XZ
        path {
            start (0, 0)
            line a to (leg, 0)        // underside of horizontal leg
            line b to (leg, t)        // end of horizontal leg
            line c to (t, t)          // top of horizontal leg
            line d to (t, leg)        // inner face of vertical leg
            line e to (0, leg)        // top end of vertical leg
            line f close              // back of vertical leg
        }
    }

    extrude base {
        profile: profile
        distance: w
        direction: symmetric
    }

    fillet inner_round {
        edges: edge_between(base.side(c), base.side(d))
        radius: inner_r
    }

    fillet outer_round {
        edges: edge_between(base.side(a), base.side(f))
        radius: inner_r + t
    }

    // Two holes in the horizontal leg, positioned in the face frame:
    // u runs along segment c, v runs across the width (0 = mid-plane)
    hole leg_holes {
        face: base.side(c)
        at: [(leg / 2 - 8, -8), (leg / 2 - 8, 8)]
        size: M5
        fit: clearance
        depth: through
    }

    hole wall_holes {
        face: base.side(d)
        at: [(leg / 2 - 8, -8), (leg / 2 - 8, 8)]
        size: M5
        fit: clearance
        depth: through
    }

    chamfer soft_edges {
        edges: base.edges(start) + base.edges(end)
        distance: 0.6
    }
}
```

Points à noter :
- Aucune coordonnée 3D de trou n'est calculée à la main : chaque trou est placé **dans le repère de sa face** (`u` le long du trait générateur, `v` en travers). Le repère de chaque type de face est **documenté et fixe** (c'est une règle du langage).
- `size: M5` + `fit: clearance` → le logiciel choisit 5,5 mm (table ISO de perçage, type « normal ») [connu]. On peut forcer `diameter: 5.8` pour compenser l'impression.
- Changer `leg` de 50 à 70 : toutes les références (`side(c)`, `side(d)`) restent valables, car elles ne dépendent pas des numéros de faces.

### 2.5 Exemple 2 — Boîtier avec couvercle et logements d'inserts M3

Deux pièces dans le même projet, qui partagent leurs cotes.

```
// box.part — electronics enclosure, 4 heat-set M3 inserts
part "Box" {
    units: mm

    params {
        inner_l = 80
        inner_w = 50
        inner_h = 30
        wall = 2
        floor_t = 2
        corner_r = 4
        boss_d = 7       // boss around each insert
    }

    sketch outline {
        plane: XY
        rect r {
            center: (0, 0)
            size: (inner_l + 2 * wall, inner_w + 2 * wall)
            corner_radius: corner_r
        }
    }

    extrude shell_block {
        profile: outline
        distance: inner_h + floor_t
    }

    // Hollow out from the top, keep the floor
    shell hollow {
        open_faces: [shell_block.end]
        thickness: wall
    }

    // Corner bosses: one sketch, four circles, added to the same body
    sketch boss_spots {
        plane: offset(XY, floor_t)
        repeat grid {
            item circle s { center: (0, 0), diameter: boss_d }
            at: [(-(inner_l / 2 - 4), -(inner_w / 2 - 4)),
                 ( (inner_l / 2 - 4), -(inner_w / 2 - 4)),
                 (-(inner_l / 2 - 4),  (inner_w / 2 - 4)),
                 ( (inner_l / 2 - 4),  (inner_w / 2 - 4))]
        }
    }

    extrude bosses {
        profile: boss_spots
        up_to: shell_block.end    // stop at the rim
        body: auto                // touches the shell by a face -> merged
    }

    hole inserts {
        face: bosses.end
        at: centers_of(bosses.end)
        size: M3
        fit: heat_insert           // table: diameter 4.0, depth 6 (to check per insert brand)
    }

    // USB cut-out on the front wall
    sketch usb {
        plane: face(shell_block.side(r.bottom))
        rect u { center: (0, inner_h / 2), size: (12, 7), corner_radius: 1 }
    }

    cut usb_port {
        profile: usb
        depth: through_next
    }
}
```

```
// lid.part — lid with a locating lip, screws into the box inserts
part "Lid" {
    units: mm
    use "box.part" as box          // reads box params, read-only

    params {
        t = 2.5
        lip_h = 3
        clearance = 0.2            // fit gap for printing
    }

    sketch plate {
        plane: XY
        rect p {
            center: (0, 0)
            size: (box.inner_l + 2 * box.wall, box.inner_w + 2 * box.wall)
            corner_radius: box.corner_r
        }
    }

    extrude top { profile: plate, distance: t }

    sketch lip_outline {
        plane: face(top.start)
        rect l {
            center: (0, 0)
            size: (box.inner_l - 2 * clearance, box.inner_w - 2 * clearance)
            corner_radius: box.corner_r - box.wall
        }
    }

    extrude lip { profile: lip_outline, distance: lip_h, body: auto }

    shell lip_hollow {
        open_faces: [lip.end]
        thickness: 1.2
        only_bodies_of: lip        // only hollow the lip, not the plate
    }

    hole screws {
        face: top.end
        at: box.insert_positions   // exported by box.part (see below)
        size: M3
        fit: clearance
        head: countersunk
        depth: through
    }
}
```

Points à noter :
- `fit: heat_insert` : les dimensions viennent d'une **table modifiable** (par marque d'insert), pas du texte. Les valeurs 4,0 × 6 sont **une estimation courante**, à vérifier pour les inserts de Bryan.
- `use "box.part" as box` : le couvercle lit les cotes du boîtier. Pour `box.insert_positions`, le boîtier devrait **exporter** une valeur (`export insert_positions = centers_of(bosses.end)`). Détail de syntaxe à figer en étape 2.
- Créer `lid.part` « dans le contexte » de `box.part` depuis l'interface créerait **automatiquement** `enclosure.assembly` qui place les deux pièces (décision déjà prise).

### 2.6 Exemple 3 — Pièce avec deux morceaux fusionnés

Support de bobine : une semelle + un axe, modélisés comme deux morceaux séparés puis fusionnés explicitement.

```
// spool_holder.part — base plate + axle, built as two bodies then merged
part "Spool holder" {
    units: mm

    params {
        plate_t = 5
        axle_d = 30
        axle_l = 70
    }

    sketch foot {
        plane: XY
        rect r { center: (0, 0), size: (90, 60), corner_radius: 8 }
    }
    extrude plate { profile: foot, distance: plate_t, body: new "plate" }

    sketch axle_section {
        plane: XZ
        circle c { center: (0, axle_d / 2 + plate_t), diameter: axle_d }
    }
    extrude axle {
        profile: axle_section
        distance: axle_l
        direction: symmetric
        body: new "axle"           // auto-merge disabled for this one
    }

    // Body tools: union / subtract / intersect
    combine merge_axle {
        op: union                  // "Fusionner" in the French UI
        target: plate
        tools: [axle]
    }

    fillet axle_root {
        edges: intersection_edges(merge_axle)   // where the axle meets the plate
        radius: 3
    }
}
```

Ici l'axe **touche la semelle par une ligne** (un cylindre posé sur un plan). Le compte rendu du moteur dirait :

```
error E0412 at spool_holder.part:33 (combine merge_axle)
  bodies "plate" and "axle" touch only along an edge (line contact, length 70.0 mm)
  union requires overlap or face contact
  hint: lower the axle by at least 0.1 mm, e.g. center: (0, axle_d / 2 + plate_t - 2)
```

C'est la règle décidée (recouvrement ou contact par face ; arête/point refusés), et l'erreur donne **une correction concrète** que l'IA peut appliquer directement.

### 2.7 Le compte rendu de reconstruction (ce que l'IA lit)

Après chaque modification, le moteur renvoie un texte court et stable. Exemple pour l'équerre :

```
build ok in 0.21 s — Bracket (bracket.part, revision 14)
bodies: 1  [main] volume 11.62 cm3, mass 14.4 g (PETG 1.24 g/cm3)
bbox: 50.0 x 30.0 x 50.0 mm  (X x Y x Z)
features:
  profile       ok  closed, 6 segments, fully defined
  base          ok  +12.00 cm3
  inner_round   ok  1 edge, R6
  outer_round   ok  1 edge, R10
  leg_holes     ok  2 holes, d 5.5 through
  wall_holes    ok  2 holes, d 5.5 through
  soft_edges    ok  16 edges, 0.6
checks:
  watertight    yes
  min wall      2.6 mm (between leg_holes and edge)   [>= 1.2 ok]
  overhangs     none over 45 deg if printed on base.side(a)
warnings: none
```

Une **image de vérification** n'est produite que sur demande (`render` via MCP ou `cad render bracket.part --view iso`).

### 2.8 Comment l'interface réécrit le texte proprement (diffs minimaux)

Principe : **le texte est la seule vérité**. L'interface ne garde pas sa propre copie du modèle ; elle envoie au moteur des **commandes d'édition**, le moteur modifie le texte, puis reconstruit.

1. **Analyse « sans perte »** : le texte est lu dans un arbre qui garde **tout** : espaces, retours à la ligne, commentaires (technique utilisée par rust-analyzer, crate `rowan`) [connu]. Réécrire l'arbre sans le modifier redonne **exactement** le même fichier, octet pour octet (c'est un test automatique).
2. **Commandes d'édition** (exemples) :
   - `SetField { feature: "inner_round", field: "radius", value: "8" }` → on remplace **un seul jeton** ; le diff fait une ligne.
   - `InsertFeature { after: "outer_round", text: … }` → on insère un bloc **mis en forme selon le style standard** ; le reste du fichier n'est pas touché.
   - `RenameFeature { from, to }` → toutes les références sont mises à jour.
   - `DeleteFeature` → refusée (avec explication) si d'autres fonctions en dépendent, sauf confirmation.
3. **Si la valeur est une expression** (`radius: inner_r + t`) et que l'utilisateur tire sur la poignée : l'interface **propose** de modifier le paramètre `inner_r` plutôt que d'écraser l'expression (comme SolidWorks avec les équations).
4. **Modifications concurrentes IA / humain** : chaque version du texte a un numéro de révision. Une commande basée sur une ancienne révision est **refusée** et l'interface la rejoue sur la nouvelle (ou demande à l'utilisateur en cas de conflit).
5. **L'IA, elle, envoie le texte entier** (ou un diff) ; le moteur le valide, l'enregistre et répond par le compte rendu. Dans l'interface, une proposition de l'IA s'affiche en **aperçu** (pièce fantôme + diff du texte) avec Accepter / Refuser.

---

## 3. Les noms stables (« nommage topologique »)

### 3.1 Le problème, en une phrase
Après une reconstruction, OpenCascade renumérote les faces. Si le texte disait « congé sur l'arête n° 7 », et qu'un trou a été ajouté avant, l'arête n° 7 est peut-être devenue une autre : le congé saute ailleurs ou casse. C'est le défaut historique de FreeCAD.

### 3.2 Ce qui existe

- **FreeCAD 1.0 (novembre 2024)** : intègre l'algorithme de *realthunder* : une **table de correspondance** (« element map ») qui suit chaque face/arête à travers les opérations (modifiée, générée, supprimée) et lui donne un nom dérivé de son histoire. Les sources s'accordent à dire que cela **atténue** le problème sans le supprimer ; le wiki FreeCAD recommande encore des plans de référence pour des modèles robustes, et annonce des réparations assistées dans des versions futures. [vérifié]
- **Onshape** : pas de noms stockés ; des **requêtes** réévaluées à chaque reconstruction (`qCreatedBy`, etc.). Les identifiants transitoires sont déclarés instables même pour un simple changement géométrique. Limite connue : une répétition (pattern) = une seule opération, donc un seul identifiant. [vérifié]
- **KCL (Zoo)** : étiquettes posées par l'auteur sur les segments d'esquisse, qui nomment les faces extrudées ; START/END. [vérifié]
- **Recherche** : Kripac (1997, *Computer-Aided Design* 29(2)) — graphe d'historique des faces ; Capoyleas, Chen & Hoffmann (1996) — « nommage générique » ; Marcheix & Pierra (2002) — état de l'art ; Farjana & Han (2018) — revue qui classe les approches en **topologiques**, **géométriques** et **mixtes**. [vérifié, sources secondaires : je n'ai pas lu les articles complets]
- **OpenCascade** fournit l'information de base : chaque opération sait dire quelles faces de sortie sont **générées** ou **modifiées** à partir de quelles faces d'entrée, et lesquelles sont **supprimées** (`Generated`, `Modified`, `IsDeleted` des classes `BRepBuilderAPI_MakeShape`). [connu] OCCT a aussi un module de nommage (TNaming/OCAF) [vérifié], que je **déconseille** d'utiliser : il nous lierait à OCCT, ce qui empêcherait la bascule vers notre noyau Rust. OCCT 8.0 ajoute un suivi d'historique dans son nouveau graphe `BRepGraph` [vérifié, détail non étudié].

### 3.3 Stratégie recommandée : quatre couches

**Couche 1 — Les noms viennent de l'auteur.** Les fonctions (`base`) et les segments d'esquisse (`c`) ont des noms écrits dans le texte. Ils ne changent jamais tout seuls.

**Couche 2 — Chaque face reçoit un « nom généré » à partir de son origine.** À chaque opération, le noyau doit renvoyer **l'historique** (quelle face vient de quoi). Le moteur calcule pour chaque face un nom du type :
- `base/side(c)` — née de l'extrusion `base`, à partir du segment `c` ;
- `base/end` — face d'arrivée ;
- `leg_holes/bore[1]` — paroi du 2e trou (indexé selon l'ordre de la liste `at:` du texte, donc stable) ;
- après un enlèvement qui **coupe** `base/side(c)` en deux : `base/side(c)~split{1,2}`, numérotés selon une **clé géométrique stable** (ordre le long de l'axe `u` du repère de face).
Les **arêtes** sont nommées par leurs deux faces voisines (`edge_between`), les **sommets** par leurs trois faces. Un congé « reporte » le nom : la nouvelle face de congé s'appelle `inner_round/face(edge_between(...))`.

C'est l'idée de l'element map de FreeCAD et de `qCreatedBy` d'Onshape, mais **construite dès le départ dans le contrat du noyau** : **toute opération du noyau doit renvoyer son historique**, sinon elle n'est pas acceptée dans l'interface « noyau ». Notre futur noyau Rust devra donc produire le même historique qu'OCCT — et la comparaison des deux noyaux portera aussi sur cet historique.

**Couche 3 — Le texte ne contient que des requêtes, jamais de numéros.** `base.side(c)` est une requête que le moteur résout à chaque reconstruction. Résultat :
- **1 élément** trouvé → normal ;
- **0** (la face a disparu) → **erreur claire** dans le compte rendu, avec la liste des candidats proches ;
- **plusieurs** (la face a été coupée) → **erreur claire** + suggestion d'écriture précise (`face(base.side(c), near: (…))` ou `base.side(c).split(1)`).
**Le moteur ne devine jamais en silence.** Un congé qui disparaît avec un message vaut mieux qu'un congé posé au mauvais endroit.

**Couche 4 — Sélection à la souris → meilleure requête.** Quand Bryan clique une face, le moteur trouve son nom généré et écrit **la requête la plus courte et la plus solide** : d'abord une requête par origine (`base.side(c)`), sinon par relation (`edge_between`), et seulement en dernier recours un indice géométrique (`near:`). Si le segment d'esquisse n'a pas de nom parlant, il garde le nom automatique (`l3`), que l'on peut renommer.

**Tests dédiés (sur la VM)** : une « batterie de stabilité » — pour chaque pièce d'exemple, on fait varier les paramètres (±20 %, ajout d'un trou en amont, suppression d'une fonction intermédiaire) et on vérifie que chaque référence désigne **la même face au sens géométrique attendu** (normale, position relative), ou produit l'erreur attendue.

**Sources** : [FreeCAD — wiki TNP](https://wiki.freecad.org/Topological_naming_problem) · [realthunder — Topological Naming](https://github.com/realthunder/FreeCAD_assembly3/wiki/Topological-Naming) · [FreeCAD 1.0 publié](https://hackaday.com/2024/11/20/freecad-version-1-0-released) · [Onshape — identifiants](https://forum.onshape.com/discussion/28627/please-explain-externally-disambiguated-transient-robust-tracked-unstable-ids-etc) · [Onshape — qCreatedBy](https://forum.onshape.com/discussion/18223/how-to-get-the-feature-that-created-an-entity) · [Revue Farjana & Han 2018](https://doaj.org/article/bf42fdae16584d0ba2d824137aba6599) · [Revue « Mechanisms of persistent identification »](https://researchers.mq.edu.au/en/publications/mechanisms-of-persistent-identification-of-topological-entities-i/) · [KAIST — identification et nommage](https://koreascience.kr/article/JAKO200503018236985.pub) · [OCCT — TNaming](https://dev.opencascade.org/doc/occt-7.9.0/refman/html/class_t_naming.html) · [OCCT 8.0 — BRepGraph](https://dev.opencascade.org/content/brepgraph-new-topology-geometry-graph-coming-occt-80)

---

## 4. Le choix des briques Rust

### 4.1 Liaison avec OpenCascade (OCCT)

**État d'OCCT** : version 8.0.0 publiée le 07/05/2026 (C++17 minimum), puis 8.0.1 (maintenance). Licence **LGPL-2.1 avec exception**. Debian fournit un paquet 7.9.2. [vérifié]

| Projet | Ce que c'est | Licence | État | Avis |
|---|---|---|---|---|
| **opencascade-rs** (bschwind) | liaison `cxx` + API sûre | LGPL-2.1 | dernière version publiée 0.2.0 (août 2023) ; forks actifs (mkovaxx « gros chantier en cours », jneem, brocct sur OCCT 8.0.1) [vérifié] | bonne **source d'inspiration**, dépendance risquée |
| **cadrum** (ex-chijin) | liaison minimale, OCCT compilé en statique, sans écran, même en wasm | MIT (OCCT reste LGPL) | très actif : 0.4 → 0.8.16, OCCT 7.9.3 → 8.0.0 [vérifié] | intéressant pour **compiler OCCT** ; API « minimale », l'**historique** des opérations n'est probablement pas exposé [à vérifier] |
| **occt-rs** | liaison annoncée sur le forum OCCT | « libre » annoncé | statut inconnu [vérifié : seulement l'annonce] | non retenu |
| **occt-wasm** | OCCT en WebAssembly | MIT/Apache + LGPL pour le binaire | actif (3.3.0) [vérifié] | pour le web, pas pour nous |

**Compatibilité GPL-3.0** : la LGPL-2.1 est compatible avec la GPL-3.0 (la LGPL-2.1 autorise à passer le code sous GPL) ; MIT aussi. [connu — à faire confirmer, ce n'est pas un avis juridique]. Notre logiciel étant entièrement sous GPL-3.0 et son code source publié, l'édition de liens statique avec OCCT ne pose pas de problème pratique. [estimation]

**Recommandation : écrire notre propre « façade » C++ minimale** (≈ 40 à 60 fonctions : primitives, extrusion d'un contour, révolution, booléens, congés, chanfreins, coque, maillage, mesures, **et l'historique de chaque opération**), exposée à Rust par **`cxx`**, en compilant contre le **paquet OCCT de la distribution** sur la VM.
- Pourquoi : nous ne dépendons de personne pour l'**historique** (indispensable aux noms stables) ; la façade a exactement la forme de notre interface « noyau » ; on peut **s'inspirer** du code d'opencascade-rs (LGPL, compatible) et de la recette de compilation de cadrum.
- Coût : environ 1 à 2 sessions d'agent pour une première version [estimation].

### 4.2 Solveur de contraintes d'esquisse

| Option | Licence | État | Avis |
|---|---|---|---|
| **planegcs** (extrait de FreeCAD, C++) | LGPL-2.1+ | mûr (celui de FreeCAD) ; extraits autonomes existants (Python, wasm, C++ `libplanegcs`) [vérifié] | fiable, mais encore du C++ à relier |
| **SolveSpace / `slvs`** | GPL-3.0 (crate) | liaison Rust peu maintenue : 0.6.0 en juin 2023 [vérifié] | compatible GPL, maintenance faible |
| **Écrire le nôtre en Rust** | GPL-3.0 | à faire | cohérent avec le « 100 % Rust » à terme |

**Recommandation : écrire notre solveur en Rust** (méthode de Newton / Levenberg-Marquardt sur les contraintes courantes : coïncidence, horizontal/vertical, parallèle, perpendiculaire, tangence, distance, rayon, angle, égalité, symétrie), **derrière une interface `SketchSolver`**, avec analyse des degrés de liberté (pour afficher « esquisse entièrement définie » comme SolidWorks). Raisons : les esquisses de pièces imprimables sont petites ; l'IA écrit surtout des esquisses **cotées** (déjà définies) ; c'est un premier morceau « 100 % Rust » facile à tester. **Plan B** : si la convergence pose problème (esquisses de 50+ contraintes), brancher planegcs derrière la même interface et s'en servir comme **référence de test**, comme OCCT pour le noyau. [estimation]

### 4.3 Interface graphique

| Option | Licence | Points forts | Points faibles |
|---|---|---|---|
| **egui** (+ wgpu) | MIT/Apache | le plus simple ; vue 3D wgpu intégrée facilement ; plusieurs outils « type CAO » 3D déjà faits avec [vérifié, témoignages] | aspect « outil » ; mise en page avancée plus laborieuse ; montées de version fréquentes [vérifié] |
| **iced** | MIT | architecture propre, rendu wgpu natif [vérifié] | vue 3D personnalisée plus complexe ; moins d'exemples CAO |
| **Slint** | GPL-3.0 (ou licences maison) — **compatible avec notre GPL** [vérifié] | interface jolie, langage de description d'interface ; choisi par un projet de slicer [vérifié] | intégration d'une vue 3D wgpu moins documentée [non vérifié] |
| **Bevy** | MIT/Apache | moteur de jeu, rendu 3D complet | trop lourd ; l'interface classique (menus, champs) y est faible |
| **wgpu seul** | MIT/Apache | contrôle total | il faudrait tout écrire (boutons, champs…) |

**Recommandation : egui + wgpu** pour la première version. C'est le chemin le plus court vers « une vue 3D + un arbre + des panneaux de fonctions + un éditeur de texte + un chat ». Le code de rendu 3D est **séparé** (crate `cad-render`) : on pourra changer de boîte à outils d'interface plus tard sans refaire le rendu.

**Traduction de l'interface** : **Fluent** (projet de Mozilla, crate `fluent`) [connu], avec des fichiers `en.ftl` et `fr.ftl` dès le premier jour. Le moteur renvoie des **codes d'erreur** (`E0412`) + message anglais ; l'interface traduit à partir du code. Les noms de champs du langage restent anglais (`radius`), leurs **libellés** dans l'interface sont traduits (« Rayon »).

### 4.4 Rendu hors écran (VM sans carte graphique)

**wgpu + lavapipe** (pilote Vulkan **logiciel** de Mesa) : sur une machine sans GPU, installer les pilotes Vulkan de Mesa suffit en général ; wgpu choisit lavapipe automatiquement, et l'on peut le forcer par variable d'environnement (`VK_DRIVER_FILES` vers `lvp_icd.json`). On rend dans une **texture hors écran** que l'on relit pour écrire un PNG. [vérifié, sources tierces] C'est **le même code** que la vue 3D de l'interface : ce qui est testé sur la VM est ce que Bryan verra.

Tests : images de référence comparées **avec tolérance** (le rendu logiciel et le rendu GPU diffèrent de quelques pixels) [estimation].

### 4.5 Serveur MCP

**rmcp**, le SDK Rust **officiel** de MCP (version 3.12.1 vue ce soir ; transports stdio et HTTP « streamable »). [vérifié] On démarre en **stdio** (c'est ce qu'utilisent Claude Code et la plupart des clients).

Outils MCP proposés (noms en anglais) :

| Outil | Rôle |
|---|---|
| `list_projects`, `open_part`, `new_part` | naviguer dans le dossier de projets |
| `read_part` | renvoie le texte + la révision |
| `write_part` | remplace le texte **d'un coup**, renvoie le compte rendu |
| `apply_edit` | commande d'édition ciblée (comme l'interface) |
| `query` | « quelle est la distance entre X et Y ? », « liste les faces de `base` » |
| `render_view` | image PNG **sur demande** (vue, zoom, faces surlignées) |
| `export` | STL / 3MF |
| `get_selection` | ce que l'humain a sélectionné dans l'interface (mode assistant) |
| `propose_edit` | envoie un aperçu à l'interface (Accepter / Refuser) |

### 4.6 Autres briques

- **Export 3MF** : crates `threemf` (hannobraun), `threemf2` (fork avec écriture), `lib3mf` (Rust pur, mais « largement écrit par IA » selon son auteur). [vérifié] **Recommandation** : `threemf2` ou écrire notre propre écrivain : le 3MF de base est un ZIP contenant un XML simple [connu]. STL : trivial, écrit par nous.
- **Analyse de texte** : `rowan` (arbre sans perte) + analyseur écrit à la main [connu].
- **Tests** : `insta` (instantanés de textes : comptes rendus, formatage) [connu].
- **Noyau Rust futur — leçon** : *Fornjot*, noyau B-rep en Rust, a été **archivé le 19/06/2026** (« plus en développement »). *Truck* existe (statut 2026 non vérifié), *brepkit* annonce des booléens stables. [vérifié] Écrire un noyau est un très gros travail : il faut le faire **opération par opération**, comme prévu, et garder OCCT longtemps.

**Sources** : [OCCT 8.0.0](https://dev.opencascade.org/content/open-cascade-technology-800-release) · [OCCT 8.0.1](https://github.com/Open-Cascade-SAS/OCCT/discussions/1415) · [OCCT — Wikipédia](https://en.wikipedia.org/wiki/Open_Cascade_Technology) · [OCCT — licence](https://dev.opencascade.org/doc/overview/html/occt_public_license.html) · [Debian — OCCT 7.9.2](https://sources.debian.org/src/opencascade/7.9.2%2Bdfsg-4/README.md) · [opencascade-rs](https://github.com/mkovaxx/opencascade-rs) · [opencascade-sys 0.2.0](https://docs.rs/crate/opencascade-sys/0.2.0/source/Cargo.toml) · [lib.rs opencascade-sys](https://lib.rs/crates/opencascade-sys) · [brocct](https://codeberg.org/GrandChaman/brocct) · [cadrum 0.8.16](https://docs.rs/crate/cadrum/0.8.16) · [cadrum 0.4.4](https://docs.rs/crate/cadrum/0.4.4/source/README.md) · [occt-rs (forum)](https://dev.opencascade.org/content/rust-bindings-bridge-and-safe-api-support-my-cad-app) · [occt-wasm](https://docs.rs/crate/occt-wasm/latest) · [planegcs](https://pypi.org/project/planegcs/) · [libplanegcs](https://www.github.com/marcuswu/libplanegcs) · [slvs](https://lib.rs/crates/slvs) · [comparatif GUI Rust](https://www.pistack.xyz/posts/2026-12-10-rust-gui-frameworks-egui-iced-slint-comparison/) · [Slicer — choix de Slint](https://zff.dev/SoulCrafted/Slicer/issues/5) · [Slint — licence](https://raw.githubusercontent.com/slint-ui/slint/HEAD/LICENSE.md) · [retour d'expérience GUI Rust](https://tritium.legal/blog/desktop) · [Rendu CPU sans GPU](https://motrixsim.readthedocs.io/en/latest/user_guide/render/headless_cpu.html) · [LearnWebGPU — headless](https://eliemichel.github.io/LearnWebGPU/advanced-techniques/headless.html) · [rmcp](https://docs.rs/crate/rmcp/3.12.1) · [threemf2](https://docs.rs/threemf2) · [lib3mf](https://docs.rs/crate/lib3mf/latest) · [Fornjot](https://github.com/hannobraun/fornjot) · [Truck](https://github.com/ricosjp/truck) · [brepkit](https://github.com/andymai/brepkit)

---

## 5. Le découpage du logiciel en crates

```
                 ┌────────────┐   ┌────────────┐   ┌────────────┐
   clients  →    │  cad-ui    │   │  cad-mcp   │   │  cad-cli   │
   (égaux)       └─────┬──────┘   └─────┬──────┘   └─────┬──────┘
                       └────────────────┼────────────────┘
                                        ▼
                               ┌─────────────────┐
   moteur sans écran →         │   cad-engine    │──→ cad-render (image hors écran)
                               └───┬───┬───┬─────┘──→ cad-export (STL/3MF)
                                   │   │   │
               ┌───────────────────┘   │   └──────────────┐
               ▼                       ▼                  ▼
          cad-lang               cad-sketch           cad-naming
   (texte ↔ arbre, édition)     (solveur 2D)        (noms stables)
                                       │
                                       ▼
                                  cad-kernel  (interface « noyau », sans OCCT)
                                   ▲        ▲
                     cad-kernel-occt        cad-kernel-rs (plus tard)
                                   ▲        ▲
                                   └ cad-kernel-compare (tests croisés)
```

| Crate | Responsabilité | Dépend de |
|---|---|---|
| `cad-lang` | Lire le texte en arbre **sans perte** ; vérifier la syntaxe ; formateur ; **commandes d'édition** (SetField, InsertFeature, Rename…) ; messages d'erreur avec position | rien (pur Rust) |
| `cad-model` | Le sens du texte : liste des fonctions, paramètres, expressions, unités, dépendances entre fonctions, table des fonctions métier (tailles de trous, inserts) | `cad-lang` |
| `cad-kernel` | **L'interface « noyau »** : types (`Shape`, `Profile`, `History`…), le *trait* `Kernel`, erreurs. **Aucune** trace d'OCCT ici | rien |
| `cad-kernel-occt` | Implémentation du noyau avec OCCT : façade C++ + `cxx` | `cad-kernel`, OCCT |
| `cad-kernel-compare` | Lance la même opération sur deux noyaux, compare volume, aire, boîte englobante, nombre de faces, distance entre maillages, **historique** | les deux noyaux |
| `cad-sketch` | Entités 2D, contraintes, solveur, degrés de liberté, détection des contours fermés | rien |
| `cad-naming` | Noms générés à partir de l'historique, résolution des requêtes, proposition de la meilleure requête pour une sélection | `cad-kernel` |
| `cad-engine` | **Le moteur** : reconstruction (avec cache par fonction : on ne refait que ce qui a changé), morceaux et fusion automatique, contrôles (étanchéité, épaisseur mini…), **compte rendu texte**, gestion des projets et révisions | tout ce qui précède |
| `cad-render` | Rendu 3D wgpu : vue de l'interface **et** images hors écran (même code) | `cad-kernel` (maillages) |
| `cad-export` | STL, 3MF (plus tard STEP via le noyau) | `cad-kernel` |
| `cad-ui` | Interface egui : vue 3D, arbre, panneaux de fonctions, éditeur de texte, chat, traductions Fluent | `cad-engine`, `cad-render` |
| `cad-mcp` | Serveur MCP (rmcp, stdio) | `cad-engine`, `cad-render` |
| `cad-cli` | Terminal : `cad build`, `cad render`, `cad export`, `cad check` | `cad-engine`, `cad-render` |

Le *trait* noyau, pour donner une idée (premier jet) :

```rust
/// Every operation must return the resulting shape AND its history,
/// so that stable names can be computed regardless of the kernel.
pub struct OpResult<S> {
    pub shape: S,
    pub history: History, // generated / modified / deleted, per input element
}

pub trait Kernel {
    type Shape: Clone;

    fn extrude(&self, profile: &Profile, frame: &Frame, extent: Extent)
        -> Result<OpResult<Self::Shape>, KernelError>;
    fn revolve(&self, profile: &Profile, axis: &Axis, angle: f64)
        -> Result<OpResult<Self::Shape>, KernelError>;
    fn boolean(&self, op: BoolOp, target: &Self::Shape, tools: &[Self::Shape])
        -> Result<OpResult<Self::Shape>, KernelError>;
    fn fillet(&self, shape: &Self::Shape, edges: &[EdgeRef], radius: f64)
        -> Result<OpResult<Self::Shape>, KernelError>;
    fn chamfer(&self, shape: &Self::Shape, edges: &[EdgeRef], distance: f64)
        -> Result<OpResult<Self::Shape>, KernelError>;
    fn shell(&self, shape: &Self::Shape, open_faces: &[FaceRef], thickness: f64)
        -> Result<OpResult<Self::Shape>, KernelError>;

    fn topology(&self, shape: &Self::Shape) -> Topology; // faces, edges, adjacency, geometry summary
    fn contact(&self, a: &Self::Shape, b: &Self::Shape) -> Contact; // Overlap | Face | Edge | Point | None
    fn tessellate(&self, shape: &Self::Shape, tolerance: Tolerance) -> Mesh;
    fn mass_properties(&self, shape: &Self::Shape) -> MassProperties;
}
```

---

## 6. Plan des premières étapes (en temps d'agent)

**Unité** : une *session* = une nuit de travail d'un agent comme moi, compilation et tests sur la VM compris. Les durées sont des **estimations** ; les deux premières sessions permettront de les recaler.

| # | Étape | Sessions [estim.] | Comment on la teste sur la VM |
|---|---|---|---|
| 0 | **Fondations** : dépôt en *workspace* Cargo, licence GPL-3.0, installation d'OCCT et de Mesa/lavapipe sur la VM, script de test, premier essai « une boîte OCCT → STL » | 1 | Le STL est relu et son volume vaut 60 000 mm³ à 0,01 % près |
| 1 | **Noyau** : `cad-kernel` + façade OCCT (extrusion, révolution, booléens, congé, chanfrein, coque, maillage, mesures, contact) **avec historique** | 2 | Volumes/aires comparés à des valeurs calculées à la main (cylindre, boîte percée…) ; historique vérifié sur des cas simples ; test de contact face/arête/point |
| 2 | **Langage** : analyseur sans perte, formateur, modèle (paramètres, expressions, unités), erreurs positionnées ; les 3 exemples de cette étude doivent être **lus sans erreur** | 2 | Aller-retour texte → arbre → texte **identique à l'octet** sur des centaines de fichiers (dont des fichiers générés aléatoirement) ; instantanés des messages d'erreur |
| 3 | **Esquisse** : entités, contraintes, solveur Rust, degrés de liberté, contours fermés ; écritures « cotée » et « contrainte » | 2 | Cas connus (rectangle contraint, triangle, arc tangent) : positions attendues à 1e-9 près ; esquisses sur/sous-contraintes détectées |
| 4 | **Moteur v1** : reconstruction, `extrude`, `cut`, `revolve`, plans et esquisse sur face, compte rendu texte, `cad-cli build` + **export STL** | 2 | Pièces de référence : volume, boîte englobante, nombre de faces ; compte rendu comparé à un instantané |
| 5 | **Noms stables** : `cad-naming`, requêtes `side()`, `start`, `edge_between`, erreurs 0/plusieurs, proposition de requête | 2 | **Batterie de stabilité** (section 3.3) : variation des paramètres, ajout/suppression de fonctions en amont |
| 6 | **Congés, chanfreins, trous métier, coque** + tables (M2 à M8, inserts) | 2 | Équerre et boîtier de cette étude construits ; diamètres mesurés ; congé qui échoue → message clair |
| 7 | **Morceaux** : `body:` auto/new/nom, fusion automatique, `combine` (union/soustraction/commun), règle du contact par face, **export 3MF**, question « fusionner ou pièces séparées » à l'export | 2 | Exemple 3 : l'erreur de contact linéaire apparaît, puis disparaît après correction ; 3MF relu par un second lecteur (par ex. PrusaSlicer en ligne de commande si installable sur la VM) [à vérifier] |
| 8 | **Rendu hors écran + MCP + CLI** : `cad render`, serveur `cad-mcp` (stdio), outils de la section 4.5 | 2 | Images comparées à des références avec tolérance ; **scénario IA scripté** : un client MCP de test écrit l'équerre, lit le compte rendu, corrige une erreur, exporte |
| 9 | **Interface v1** : vue 3D, arbre de fonctions, panneau de champs, éditeur de texte synchronisé, sélection → requête, édition avec diffs minimaux, traductions fr/en | 3 à 4 | Sur la VM : tests de la logique d'interface sans écran (commandes d'édition, diffs attendus), éventuellement captures logicielles ; **sur le PC de Bryan** : essai réel |
| 10 | **Assistant dans l'interface** : panneau de chat, sélection courante transmise, aperçu, Accepter/Refuser | 1 à 2 | Scénario « un trou M3 ici » rejoué avec une réponse d'IA enregistrée (pas besoin d'IA en ligne pour le test) |
| | **Total jusqu'à une première version utilisable** | **≈ 21 à 24** | |

*Remarque* : les étapes 2–3 (langage, esquisse) ne dépendent pas d'OCCT et peuvent avancer **en parallèle** de l'étape 1, avec deux agents sur deux branches. Le chemin critique descend alors à **≈ 16–18 sessions** [estimation].

**Ce que veut dire « utilisable » à la fin** : Bryan, ou une IA par MCP, peut créer l'équerre, le boîtier et le support de bobine de cette étude, les modifier par l'interface **ou** par le texte, et obtenir des STL/3MF qui s'impriment.

---

## 7. Risques et points à décider par Bryan

### 7.1 Liaison OpenCascade
- **A.** Notre façade C++ minimale + `cxx` (**recommandé**) : contrôle de l'historique, peu de code, pas de dépendance fragile.
- **B.** Utiliser cadrum : très actif, OCCT compilé tout seul ; mais API « minimale », mainteneur unique, historique probablement absent.
- **C.** Reprendre opencascade-rs : large, mais dernière version publiée en 2023, forks dispersés.

### 7.2 Solveur d'esquisse
- **A.** Le nôtre en Rust, planegcs en réserve comme référence (**recommandé**).
- **B.** planegcs dès le départ (fiable, mais C++ supplémentaire).
- **C.** SolveSpace (`slvs`) : liaison peu entretenue.

### 7.3 Interface graphique
- **A.** egui + wgpu (**recommandé**) : le plus rapide à obtenir, rendu 3D séparé donc remplaçable.
- **B.** Slint : plus joli, compatible GPL, mais vue 3D moins documentée.
- **C.** iced : propre, mais plus de travail pour la vue 3D.

### 7.4 Forme du langage
- **A.** Texte maison « bloc de champs » d'allure Rust, comme dans cette étude (**recommandé**).
- **B.** Style « appels de fonctions » à la KCL (`fillet(edges: …, radius: 6)`) : plus compact, un peu moins proche des boîtes de dialogue.
- **C.** Format de données (RON/TOML) : facile à lire par programme, pénible à écrire et à lire pour un humain.

### 7.5 Jusqu'où va la programmation dans le langage ?
- **A.** Rien au départ : paramètres, expressions, répétitions (`pattern`, `repeat`) (**recommandé**).
- **B.** Plus tard, des **fonctions maison** (`define feature`) pour créer ses propres fonctions métier, dans des fichiers à part — comme FeatureScript.
- **C.** Langage complet avec boucles et conditions dans la pièce : puissant, mais l'interface ne pourra plus réécrire le texte de façon sûre.

### 7.6 Le chat d'assistant dans l'interface
- **A.** Première version : **pas d'IA intégrée** ; l'assistant est un agent externe (Claude Code, etc.) branché en MCP, qui voit la sélection et envoie des aperçus (**recommandé** : rien à payer, rien à maintenir).
- **B.** Chat intégré qui appelle une API d'IA avec une clé de l'utilisateur.
- **C.** IA locale (modèle sur le PC) : libre et hors ligne, mais bien moins bonne en CAO aujourd'hui [estimation].

### 7.7 Version d'OCCT
- **A.** Celle du paquet de la distribution (7.9.x sur Debian) pour démarrer vite, passage à 8.0 ensuite (**recommandé**).
- **B.** OCCT 8.0 compilé par nous dès le départ (plus récent, compilation longue sur la VM).

### 7.8 Distribution du logiciel (plus tard)
- **A.** Flatpak (une seule archive pour toutes les distributions, OCCT inclus) (**recommandé**).
- **B.** Paquet .deb seulement.
- **C.** AppImage.

### 7.9 Nom du logiciel et extension des fichiers
À choisir par Bryan. Dans cette étude : préfixe de crates `cad-` et extensions `.part` / `.assembly` (provisoires). Un nom court et unique facilitera aussi les recherches et le nom du serveur MCP.

### 7.10 Risques principaux (sans décision immédiate)
| Risque | Gravité [estim.] | Parade |
|---|---|---|
| Le projet grossit et prend le temps d'Atmosphere | forte | Plan figé ci-dessus ; pas de nouvelle fonction avant la version utilisable ; tôlerie après |
| Noms stables encore cassés dans des cas tordus | moyenne | Jamais de choix silencieux ; batterie de stabilité ; messages avec correction proposée |
| L'interface « noyau » trop calquée sur OCCT → noyau Rust impossible | moyenne | Aucun type OCCT dans `cad-kernel` ; tests croisés dès qu'un 2e noyau existe |
| Congés d'OCCT qui échouent (cas connus de fragilité) | moyenne | Message clair + suggestion (rayon plus petit, ordre des congés) ; congés d'esquisse quand c'est possible |
| Montées de version egui/wgpu qui cassent l'interface | faible à moyenne | Versions figées ; rendu séparé |
| Compilation d'OCCT longue sur la VM | faible | Paquet système d'abord ; cache de compilation |
| Le langage change trop souvent et casse les fichiers | moyenne | Numéro de version du langage dans chaque fichier + outil de mise à jour automatique |

---

## Annexe — Ce qui n'a pas été vérifié ce soir

- Le contenu complet des articles de recherche (Kripac, Marcheix & Pierra, Farjana & Han) : je cite d'après des résumés.
- L'activité 2026 du dépôt principal opencascade-rs et de Truck.
- Le fait que cadrum expose ou non l'historique des opérations.
- La facilité réelle d'intégrer une vue wgpu dans Slint.
- La compatibilité LGPL-2.1 / GPL-3.0 : position courante de la FSF, mais pas un avis juridique.
- Les dimensions des logements d'inserts M3 (dépendent de la marque).
- La version exacte d'OCCT disponible sur la VM (non regardée : pas de commande lancée sur la VM ce soir, la mission excluait le code).

---

## Annexe B — Corrections et compléments (deuxième recherche, même soir)

*Une deuxième session d'agent a fait, en parallèle et par erreur, la même recherche. Ses résultats complètent l'annexe ci-dessus. **Le texte principal n'a pas été modifié** : quand un point ci-dessous le contredit, c'est ce point qui est le plus récent. Vérifié par recherche web le 20/12/2026.*

**Corrections**

| Section | Dans le texte | En fait [vérifié] | Conséquence |
|---|---|---|---|
| 4.1, 7.1 | cadrum : « l'historique n'est probablement pas exposé » | cadrum **0.9.3**, OCCT **8.0.2** en statique, OCCT téléchargé tout compilé (rien à compiler). Fait extrusion, révolution, balayage, coque, **congé, chanfrein**, booléens, maillage, STEP, STL, PNG. Expose **`id()` sur faces/arêtes et `iter_history()`**. C'est le seul binding qui montre un historique. La finesse de cet historique (générée / modifiée par entité d'entrée) **reste à tester**. — [dépôt](https://github.com/lzpel/cadrum) | Garder la recommandation 7.1-A (notre façade), mais **commencer l'étape 1 par un test d'une session de cadrum** : extrusion + congé + booléen, puis lecture de `iter_history()`. Si l'historique suffit, 7.1-B fait gagner 1 à 2 sessions. |
| 4.1, 7.1 | opencascade-rs : « dernière version publiée 0.2.0 (août 2023) » | La crate `opencascade` **0.3.0** est publiée le 24/08/2026. Dernier commit le 03/11/2026, avancement lent. Doc docs.rs de la 0.3.0 non générée. Aucun historique Generated/Modified trouvé dans l'API publique. — [dépôt](https://github.com/bschwind/opencascade-rs), [crates.io](https://crates.io/crates/opencascade) | Avis inchangé : bonne source d'inspiration. |
| 4.1, 7.7 | « Debian fournit un paquet 7.9.2 » | La 7.9.2 est dans les branches de développement de Debian. **Debian 13 (trixie), la version stable, fournit 7.8.1** (`libocct-*-7.8`) — [packages.debian.org](https://packages.debian.org/trixie/libocct-ocaf-7.8), [tracker](https://tracker.debian.org/pkg/opencascade). | Si la VM est en Debian 13, on démarre sur la **7.8.1**. Ce n'est pas bloquant : les API d'historique existent depuis 7.3. Version de la VM toujours à regarder à l'étape 0. |
| 4.1 | occt-rs : « statut inconnu » | Licence **AGPL-3.0 avec CLA** (le mainteneur peut relicencier en propriétaire), « Early development ». — [dépôt](https://github.com/occt-rs/occt-rs) | **À écarter** pour sa licence. |
| 4.1 | occt-wasm « pour le web » | Version 8.7.0 (12/2026), exécuté **en local par wasmtime**, plus de 170 fonctions, dont le suivi d'historique. — [docs.rs](https://docs.rs/crate/occt-wasm/latest) | Option de réserve intéressante : un plantage d'OCCT ne fait plus tomber le logiciel. Plus lent [estimation]. |
| 4.1, annexe | Compatibilité LGPL-2.1 / GPL-3 « [connu] » | La FSF écrit pour la LGPL 2.1 : « compatible with GPLv2 and GPLv3 ». L'exception OCCT est publique. — [liste FSF](https://www.gnu.org/licenses/license-list.en.html), [exception OCCT](https://raw.githubusercontent.com/Open-Cascade-SAS/OCCT/master/OCCT_LGPL_EXCEPTION.txt) | Passe en [vérifié]. Ce n'est toujours pas un avis juridique. |
| 4.5 | rmcp 3.12.1 | **3.16.0** (17/12/2026), spécification MCP 2026-07-28 — [dépôt](https://github.com/modelcontextprotocol/rust-sdk) | Aucune. |
| 1.4 | KCL « 2.0 » | KCL en est à la **3.0** : les versions 1.0, 2.0 et 3.0 coexistent via `@settings(kclVersion)`. En KCL 3, **une arête se désigne par ses faces voisines** : `edges = [{ sideFaces = [region.tags.line1, endCap] }]`, ce qui conforte notre `edge_between`. Dans l'arbre de Zoo, **les sélections de géométrie sont en lecture seule** : il faut passer par le code. — [réglages](https://zoo.dev/docs/kcl-lang/settings), [fillet](https://zoo.dev/docs/kcl-std/functions/std-solid-fillet), [arbre](https://zoo.dev/docs/zoo-design-studio/features/workspace/feature-tree) | Notre ambition (réécrire aussi les sélections depuis l'interface) va **plus loin que Zoo**. C'est l'étape 9 qu'il faut surveiller. |
| 1.5 | FeatureScript « invisible » | Le « Show code » d'Onshape est **en lecture seule et non exportable**. — [forum](https://forum.onshape.com/discussion/6508/export-import-of-featurescript-for-a-part-studio) | Confirme qu'aucun outil n'a de synchronisation complète dans les deux sens. |
| annexe | Truck : statut 2026 non vérifié | Le dépôt est actif, mais surtout pour des mises à jour de dépendances. Dernière publication `truck-modeling` 0.6.0 en **09/2024**. — [dépôt](https://github.com/ricosjp/truck) | Pas prêt à remplacer OCCT. |

**Compléments utiles**

- **Solveur d'esquisse (7.2)** : option D, non citée dans le texte : **ezpz**, le solveur Rust de Zoo pour KCL. Licence MIT, version 0.2.29 (08/2026), en production chez Zoo depuis mai 2026 — [dépôt](https://github.com/KittyCAD/ezpz), [annonce](https://zoo.dev/blog/announcing-solver). Autre candidat : **laman** 0.4.0, Rust pur, MIT/Apache, qui détecte les degrés de liberté restants — [crates.io](https://crates.io/crates/laman). **Avis [estimation]** : avant d'écrire notre solveur (7.2-A), essayer ezpz derrière l'interface `SketchSolver`, en une session. Si ezpz convient, l'étape 3 descend à une session.
- **Arêtes de jonction d'une fusion** (`intersection_edges` de l'exemple 3) : OCCT donne les arêtes nées d'un booléen par `SectionEdges()`, et l'historique « Generated » des booléens existe depuis OCCT 7.3 — [doc 8.0](https://dev.opencascade.org/doc/occt-8.0.0/refman/html/class_b_rep_algo_a_p_i___builder_algo.html), [notes 7.3](https://old.opencascade.com/sites/default/files/documents/release_notes_7.3.0.pdf), [historique](https://dev.opencascade.org/doc/refman/html/class_b_rep_tools___history.html). Le comportement exact est à confirmer à l'étape 1.
- **FreeCAD 1.1** (25/03/2026) annonce seulement des « continued improvements » sur le nommage, sans détail — [annonce](https://blog.freecad.org/2026/03/25/freecad-version-1-1-released/). Les codes de nommage (`;:G` généré, `;:M` modifié, `;:H` tag) sont dans `src/App/ElementNamingUtils.h` — [source](https://raw.githubusercontent.com/FreeCAD/FreeCAD/main/src/App/ElementNamingUtils.h). Leçon de l'auteur : **versionner l'algorithme de nommage**, car le changer casse les références existantes. À ajouter aux règles de `cad-naming`.
- **Tests d'interface sur la VM (étape 9)** : `egui_kittest` simule des clics et compare des images de référence rendues par wgpu — [doc](https://docs.rs/egui_kittest). Cela renforce le choix 7.3-A (egui). Rendu sans GPU : paquet Debian `mesa-vulkan-drivers` (lavapipe), utilisé par l'intégration continue de wgpu — [wgpu-py](https://wgpu-py.readthedocs.io/en/latest/start.html).
- **3MF** : je n'ai trouvé aucun export 3MF natif dans OCCT. La crate `threemf` 0.8.1 est sous licence 0BSD — [dépôt](https://github.com/hannobraun/3mf-rs). Avis inchangé : exporter nous-mêmes depuis le maillage, ce qui reste indépendant du noyau.
- **Recherche texte→CAO** : CADCodeVerify (ICLR 2025, [arXiv](https://arxiv.org/abs/2410.05340)) et CAD-Coder (NeurIPS 2025, [arXiv](https://arxiv.org/abs/2505.19713)) montrent que la boucle « l'IA écrit → on exécute → on lui renvoie un retour vérifiable » améliore nettement les résultats. Cela soutient le compte rendu texte du §2.7.
- **CADmium** (application de CAO en Rust) est archivé depuis 09/2025, sous licence Elastic (non libre). Avec Fornjot, cela fait deux projets de CAO en Rust arrêtés. C'est un argument de plus pour garder ce projet petit et par étapes.

**Une variante complète de l'étude** (écrite par la deuxième session : autres exemples, mots-clés en français, 11 crates `cao-*`) est conservée dans `ETUDE-ARCHITECTURE-variante-B.md`. Elle sert de matière à comparer, **ce n'est pas la référence**. Différence principale à trancher par Bryan : la variante propose des mots-clés **en français**, alors que ce document suit la règle « code en anglais » donnée le 20/12.
