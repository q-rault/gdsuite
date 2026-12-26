# Travailler sur GDSuite Workbench

Les chemins et les commandes partent de `apps/workbench/`.

## Vérifier un changement

Utilisez `check.sh`, pas les commandes Cargo ou `platformer.sh` une par une.
Chaque commande n’affiche qu’un résumé. Les journaux complets restent dans
`.build/check/` : lisez seulement celui d’une commande qui échoue.

- `./check.sh unit` et `./check.sh lint` après chaque changement du host.
- `./check.sh e2e --changed` avant un commit : les modes qui portent le nom d’un fichier
  modifié. Ajoutez vous-même ceux que touchent les fichiers partagés qu’il liste.
- `./check.sh e2e` pour tous les modes, une fois, avant d’ouvrir la PR. Si des modes
  échouent, corrigez puis lancez `./check.sh e2e --failed`, pas toute la suite. Relancez
  tout seulement si la correction touche du code partagé. Les modes tournent quatre à la fois ;
  `-j` change ce nombre, mais trop de modes à la fois ralentissent la suite et font échouer `sprites`.
- L’utilisateur écrit pendant que les tests tournent. Aucun processus de test ne doit prendre le
  focus ni une icône du Dock : lancez Godot avec `shared::in_background`, ou `--headless`.
- La première compilation d’un nouveau worktree clone celle d’un autre (`tools/seed_build.py`).
  Elle prend environ une minute, au lieu de six et demie.
- Les tests retrouvent leurs imports par le contenu des fichiers, dans `.build/imports-tests` :
  supprimez ce dossier pour repartir de zéro. `reopen` vérifie le cache de l’utilisateur.
- `./check.sh leftovers` doit répondre `none` à la fin.
- `./check.sh demo <mode…>` pour refaire des GIF dans `docs/demos/`, que Git ignore. Les pages
  montrent ceux de la release `workbench-demos` : après accord, envoyez-les avec
  `gh release upload workbench-demos docs/demos/<nom>.gif --clobber`.

- `./check.sh godot` après avoir ajouté, retiré ou renommé un outil, une commande
  ou un test.

Un nouveau mode de bout en bout s’ajoute à la ligne d’usage de
`tests/platformer.sh` : `check.sh` y lit la liste des modes.

## Documenter

À chaque étape, ajoutez ses limites connues à `docs/limites.md` dans le même commit,
avec le nom de l’étape, et rayez une limite quand elle est levée. La section **Par où
commencer** donne l’ordre : ce qui fait perdre du travail passe avant tout le reste.

Quand une étape ajoute ou complète un outil de Godot, changez son état dans
`godot-tools.toml`, puis lancez `python3 tools/godot_tools.py page` :
`docs/couverture.md` ne s’écrit pas à la main. L’ordre des outils à faire part de cette page.

Quand une étape ajoute quelque chose que Godot ne fait pas, ajoutez-le à
`docs/differences.md` avec son intention, sa vérification dans le code de Godot et sa démo.
Un test enregistre une démo à part avec `demo::clip` et `demo::clip_end`.
