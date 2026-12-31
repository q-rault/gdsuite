# Refaire les mesures du spike

Code jetable, à ne pas fusionner. Les critères (`criteres.md`) ont été écrits avant les mesures.
Mesuré sous Windows avec Godot 4.8 et le projet Platformer (`3d/platformer` de godot-demo-projects).

## Préparer

- `GODOT_APP` : Godot 4.8 rangé comme un `Godot.app`. `WORKBENCH_PLATFORMER` : le projet, jamais modifié (`check.sh` en fait des copies).
- `SPIKE_WORK` : un dossier de travail. `$SPIKE_WORK/fixture` est une copie de Platformer avec les ajouts
  `EXPORTS_FIXTURE` et `PY_EXPORTS` de `tests/platformer.sh`, à appliquer à la main.
- `./check.sh build test` construit le prototype dans `.build`.
- Pour l'éditeur sans prototype : construire de même `main`, puis copier `.build/demo`, `.build/Godot.app` et
  `target-demo/release/engine.dll` dans `.build/base`.

## Mesurer

| Commande | Mesure |
| --- | --- |
| `SPIKE_CACHE=.build/base spike/modes.sh 5` | les modes `reparent`, `properties`, `daily` tels quels |
| `python spike/tests.py verbs 5` | leurs vérifications par la session d'aujourd'hui |
| `python spike/tests.py actions 5` | les mêmes par actions |
| `spike/mutants.sh modes` (ou `verbs`, `actions`) | les défauts plantés que chacun remarque |
| `python spike/window.py` | une vraie fenêtre, sur le bureau caché |
| `spike/m.sh ÉTIQUETTE < script` | un appel d'agent, noté dans `$SPIKE_WORK/calls.tsv` |

Les tâches d'agent sont dans `taches.md`. `defect.py` plante le défaut de la troisième, `verify_task.gd` juge les scènes dans Godot.
`./check.sh leftovers` doit répondre `none` à la fin.
