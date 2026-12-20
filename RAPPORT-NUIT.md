# Rapport de nuit — 20/12 — Étude d'architecture CAO

- Démarrage : dépôt vide (README seul). Cahier des charges « cerveau » introuvable sur le disque : je m'appuie sur la mission.
- Attention : **deux sessions** ont reçu la même mission (cao-04 et celle-ci). cao-04 a créé ce fichier et lancé 3 recherches ; cette session a refait la recherche web (briques Rust, KCL, FreeCAD/Onshape, MCP, solveurs, rendu sans GPU, 3MF, recherche académique) et rédigé l'étude. Coordination par message : cao-04 est invitée à s'arrêter et à transmettre seulement ce qui manque.
- **ETUDE-ARCHITECTURE.md rédigée** : langages existants, premier jet du langage (3 exemples), noms stables, briques Rust, découpage en crates, plan en sessions d'agent, 9 décisions pour Bryan.
- Aucune compilation (mission sans code). Rien n'a été lancé sur la VM ; la version d'OCCT disponible sur la VM n'est pas vérifiée.
- Points non vérifiés listés en annexe de l'étude.

## Suite (session cao-04)

- **Incident** : par manque de coordination, cao-04 a écrit sa propre étude par-dessus le fichier. La version de l'autre session était déjà commitée (2b45833) : **rien n'a été perdu**. Elle a été rétablie à l'identique (vérifié par `git diff --stat` : seulement des ajouts).
- **Référence = ETUDE-ARCHITECTURE.md** (version commitée), complétée d'une **annexe B** qui corrige et complète l'étude. Points principaux :
  - cadrum (0.9.3, OCCT 8.0.2) **expose un historique** (`iter_history()`), à tester en une session au début de l'étape noyau ;
  - Debian 13 stable a **OCCT 7.8.1**, pas 7.9.2 ;
  - opencascade-rs a publié une **0.3.0 en 08/2026** ;
  - occt-rs est sous **AGPL + CLA**, à écarter ;
  - la FSF confirme la compatibilité **LGPL-2.1 / GPL-3** ;
  - le solveur **ezpz** (Rust, MIT, Zoo) est une option à essayer avant d'écrire le nôtre ;
  - KCL est en version **3.0** ;
  - **egui_kittest** permet de tester l'interface sur la VM.
- La variante complète de cao-04 est gardée dans **ETUDE-ARCHITECTURE-variante-B.md**, marquée « non retenue ». Elle propose des mots-clés en français : **à trancher par Bryan**, la référence suit la règle « code en anglais ».
- **Pas commité** : la liste blanche a refusé `git add` et `git commit` dans la session cao-04. Les trois fichiers sont prêts mais non commités : annexe B, variante B et ce rapport.
- Aucune compilation, rien lancé sur la VM. Toutes les recherches sont faites par web, les sources sont citées dans les deux documents.

---

# Rapport de nuit — 20/12 — Maquette web de l'interface (branche `maquette-ui`)

- Branche locale `maquette-ui` créée depuis `main`. Commits locaux seulement, pas de push.
- **`maquette/`** : `index.html` + `style.css` + 5 scripts (`i18n.js`, `partdoc.js`, `model.js`, `viewer.js`, `app.js`). three.js r147 depuis un CDN.
- Le texte `.part` est la seule vérité, comme dans l'étude (§2.8) : arbre, panneau, vue 3D et compte rendu sont recalculés depuis le texte. Les modifications du panneau remplacent un seul jeton dans le texte.
- Petit moteur JS de maquette : évalue l'esquisse, l'extrusion, les congés (exacts en 2D), les trous dans le repère de face, la fusion de morceaux. Il donne les noms stables (`base.side(c)`, `inner_round.face`, `leg_holes.bore[1]`), le volume, la masse, la paroi mini, des erreurs codées (E0507…).
- Écrans : accueil (nouvelle pièce, projets récents, dossier), modélisation (barre à 5 onglets, arbre, panneau de champs, vue 3D, texte synchronisé, compte rendu, assistant IA), boîte « morceaux séparés à l'export ».
- FR/EN, thème sombre et clair.
- `maquette/NOTES.md` : choix d'ergonomie, limites, **10 questions pour Bryan**.
- **Non vérifié dans un navigateur** (pas de navigateur ni de Node ici, liste blanche). Code relu par moi et par un second agent. À ouvrir par Main : console sans erreur ? vue 3D correcte ?
- Rien n'a été compilé : pas de Rust dans cette mission, donc pas d'utilisation de la VM.

---

# Rapport de nuit — 21/12 — Maquette v2, beaucoup plus simple (branche `maquette-ui`)

- Retour de Bryan : « beaucoup trop complexe, le code ne doit pas être vu ». Le texte reste le format interne, **il n'est plus affiché nulle part**.
- Retirés : éditeur de texte, bouton Texte, numéros de ligne, « lignes 33 à 36 », compte rendu détaillé, texte brut de l'IA, onglet Assistant IA, noms de champs, références (`base.side(c)`…), expressions, noms internes, codes d'erreur, bouton Enregistrer.
- Tout en mots : « Congé 1 », « Trous 1 », « Face latérale 3 de Extrusion 1 », « Arête entre les faces latérales 3 et 4 de Extrusion 1 », « Rayon 6 mm · lié au paramètre Rayon intérieur », paramètres en liste « Épaisseur = 4 mm ».
- Écran : barre d'outils à onglets, arbre et réglages côte à côte, vue 3D, barre d'état fine (« ✓ Pièce reconstruite », « Enregistré », « ● Assistant connecté »). Propriétés de la pièce sur demande (Évaluer, ou clic sur ✓).
- Décisions appliquées : direct + Ctrl+Z / ✓✗ pour une nouvelle fonction ; trous mesurés depuis le milieu (moteur modifié, trous de l'équerre maintenant symétriques) ; souris milieu + glisser dans le vide ; enregistrement automatique ; choix d'export retenu dans la pièce.
- `maquette/NOTES.md` réécrit : retiré/simplifié, tableau avant/après, **5 questions pour Bryan**.
- **Non vérifié par exécution** : la liste blanche refuse `node` (seul `node --version` passe) et il n'y a pas de navigateur. Vérification par relecture (moi + un second agent). J'ai ajouté `maquette/verif/smoke.js` (faux DOM, scénarios, recherche de code visible à l'écran) : **à lancer par Main** : `node maquette/verif/smoke.js maquette fr` puis `en`, et ouvrir `index.html#bracket` (console).
- Pas de Rust, pas de VM.
