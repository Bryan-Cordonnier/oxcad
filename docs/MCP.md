# L'accès pour l'IA (`oxcad-mcp`)

C'est un petit programme qui sert de guichet entre un agent (Claude Code par exemple) et **un seul dossier** de pièces.
MCP est la prise standard sur laquelle l'agent se branche. L'agent peut lister, lire et écrire des `.part`, obtenir le
compte rendu (volume, cotes, erreurs avec ligne et colonne, noms des faces et des arêtes) et sortir un STL ou un 3MF.

- Il ne touche à rien hors du dossier, ne suit aucun lien et n'ouvre rien sur le réseau.
- Il n'écrase pas un fichier que tu as modifié entre-temps : l'agent doit le relire.
- Un texte qui ne se lit pas n'est pas enregistré. Un texte lisible mais qui ne se construit pas l'est, et c'est dit.
- Une pièce en plusieurs morceaux n'est exportée que si tu dis oui.
- Le moteur tourne à part : s'il plante ou dépasse 60 s, tu as une erreur et le guichet reste ouvert.

## Le brancher

Compiler sur la VM puis récupérer le programme (depuis le dépôt d'Oxcad) :

```sh
python3 tools/vm/compil.py cargo build --release -p oxcad-mcp
python3 ~/projets/atmosphere/base/projet/outils-agents/compil-distant.py --debian recuperer release/oxcad-mcp ~/.local/bin/oxcad-mcp
chmod +x ~/.local/bin/oxcad-mcp
```

Puis le déclarer à Claude Code, avec ton dossier de pièces :

```sh
claude mcp add --scope user oxcad -- ~/.local/bin/oxcad-mcp ~/pieces
```

`--scope user` : disponible dans tous tes projets (sans lui, seulement dans le dossier courant).

Dans le terminal, sans IA : `oxcad check piece.part` donne le compte rendu ou les erreurs, sans rien écrire.
