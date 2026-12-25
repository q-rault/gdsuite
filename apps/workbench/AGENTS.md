# Travailler sur GDSuite Workbench

Les chemins et les commandes partent de `apps/workbench/`.

## Vérifier un changement

Utilisez `check.sh`, pas les commandes Cargo ou `platformer.sh` une par une.
Chaque commande n’affiche qu’un résumé. Les journaux complets restent dans
`.build/check/` : lisez seulement celui d’une commande qui échoue.

- `./check.sh unit` et `./check.sh lint` après chaque changement du host.
- `./check.sh e2e <mode…>` pour les modes touchés, puis `./check.sh e2e`
  pour tous les modes avant un commit. Ils tournent quatre à la fois, sans prendre le focus.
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
