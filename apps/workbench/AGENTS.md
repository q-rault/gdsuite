# Travailler sur GDSuite Workbench

Les chemins et les commandes partent de `apps/workbench/`.

## Vérifier un changement

Utilisez `check.sh`, pas les commandes Cargo ou `platformer.sh` une par une.
Chaque commande n’affiche qu’un résumé. Les journaux complets restent dans
`.build/check/` : lisez seulement celui d’une commande qui échoue.

- `./check.sh unit` et `./check.sh lint` après chaque changement du host.
- `./check.sh e2e --changed` avant un commit : les modes qui portent le nom d’un fichier
  modifié. Ajoutez vous-même ceux que touchent les fichiers partagés qu’il liste.
- Pour tous les modes, ouvrez la PR : le job `modes` les lance sur Linux. `./check.sh e2e` les lance
  tous sur un Mac, seulement dans les cas donnés plus bas. Si des modes y échouent, corrigez puis
  lancez `./check.sh e2e --failed`, pas toute la suite. Relancez tout seulement si la correction
  touche du code partagé. Trois modes tournent à la fois pour quatre cœurs, les plus longs
  d’abord : `-j` change ce nombre, `--shuffle N` change l’ordre.
- `./check.sh e2e --isolated` ne garde rien d’un mode à l’autre et attend des temps fixes,
  comme avant. Lancez-le avant une release, ou quand un mode échoue sans raison claire.
- Dans `host/src/verify/`, n’attendez pas un temps fixe après une action : `verify::turn` attend
  que Godot ait fini tout ce qui précède, avec l’image qui le montre. `tools/e2e_times.py .build/check <mode…>` montre
  où passe le temps des modes de la dernière suite.
- Les modes tournent sans fenêtre. `./check.sh e2e --window` les lance dans de vraies
  fenêtres, avec l’application que les gens utilisent : c’est la référence avant une release,
  ou quand un changement touche la fenêtre elle-même.
- L’utilisateur écrit pendant que les tests tournent. Aucun processus de test ne doit prendre le
  focus ni une icône du Dock, ni faire de bruit : lancez Godot avec `shared::in_background` et
  `shared::SILENT`, ou avec `--headless`. Un mode échoue si un Godot lancé
  avec `in_background` signale « Godot took a Dock icon » : le message en donne la cause. Un jeu lancé doit s’arrêter avec son test.
- La première compilation d’un nouveau worktree clone celle d’un autre (`tools/seed_build.py`).
  Elle recompile tout le code de ce dépôt, et ne reprend que les dépendances extérieures : environ
  une minute et demie par version, au lieu de six et demie.
- Les tests et les sessions retrouvent leurs imports par le contenu des fichiers, dans `.build/imports-tests`.
  Les contrôles de Godot gardent les leurs, faits sans Workbench, dans `.build/imports-checks`, et les
  shaders compilés sont dans `.build/shaders-tests`. Supprimez ces dossiers pour repartir de zéro.
  `reopen` vérifie le cache de l’utilisateur.
- Chaque PR lance aussi tous les modes sur Linux, sans carte graphique : le job `modes` de
  `workbench.yml` nomme ceux qui échouent, et leurs journaux et images sont dans les fichiers `modes-N` du run.
  Un mode qui ne peut pas y passer est dans `tests/linux-known.txt`, avec sa raison. N’en ajoutez pas
  un qui échoue au hasard : cherchez la cause. Retirez-en un dès qu’il passe, sinon le job échoue.
- Avant chaque push qui touche au code Rust, lancez `./check.sh lint` : il compile aussi l’application
  ordinaire. `./check.sh build test` ne compile que celle des tests, et peut réussir quand l’autre ne compile plus.
- Le workflow `workbench macos` compile et lance les tests unitaires sur macOS : chaque nuit si Workbench a
  changé, et sur les PR qui touchent `engine/`, `shared/`, `launcher/`, `host/src/system/`, `host/src/keys.rs`
  ou les dépendances. Si une PR met un `cfg` de macOS ailleurs, lancez-le sur sa branche :
  `gh workflow run workbench-macos.yml --ref <branche>`.
- Le job `modes` sur Linux et ce workflow suffisent, sauf pour ce qu’ils ne prouvent pas.
  Lancez alors sur un Mac, avant la fusion :
  - la suite complète, si la PR touche le code propre à macOS (`system/macos.rs`, les fichiers `*_macos.rs`,
    un `cfg` de macOS), la fenêtre, un script lancé sur Mac, ou le dessin par la carte graphique : Linux
    dessine avec le processeur. Lancez-la aussi avant chaque release ;
  - `./check.sh layout`, si la PR change ce que l’interface montre : le job `layout` le lance sur Linux,
    où les polices sont autres. Les tailles du Mac ne se vérifient que sur un Mac ;
  - au moins les modes concernés, si la PR touche `keys.rs` ou les touches d’une commande : Linux teste
    les raccourcis avec Ctrl, pas ceux avec ⌘ ;
  - les modes de `tests/linux-known.txt` que la PR peut toucher.
- `./check.sh leftovers` doit répondre `none` à la fin.
- `./check.sh demo <mode…>` pour refaire des GIF dans `docs/demos/`, que Git ignore. Les pages
  montrent ceux de la release `workbench-demos` : après accord, envoyez-les avec
  `gh release upload workbench-demos docs/demos/<nom>.gif --clobber`.

- `./check.sh godot` après avoir ajouté, retiré ou renommé un outil, une commande
  ou un test.

Un nouveau mode de bout en bout s’ajoute à la ligne d’usage de
`tests/platformer.sh` : `check.sh` y lit la liste des modes. Ses contrôles finissent par
`passed`, jamais par `exit 0` : sans cela, `check.sh` compte le mode comme arrêté avant sa fin.

## Piloter l’éditeur sans fenêtre

Pour voir l’effet d’un changement, ouvrez une session plutôt que d’écrire un nouveau mode.
C’est le vrai éditeur : mêmes commandes, mêmes clics, mêmes touches. Chaque action prend
0,1 à 0,2 s et répond en JSON.

```sh
./check.sh session open                     # compile, ouvre le Platformer, donne un nom : Ab12Cd
./check.sh session open PROJET [SCENE]      # un autre projet, sur sa scène principale ou sur SCENE
./check.sh session do Ab12Cd select ExtraFloor1
./check.sh session do Ab12Cd run Duplicate
./check.sh session do Ab12Cd shot /tmp/vue.png
./check.sh session close Ab12Cd
```

- `commands [texte]` liste les commandes, et `run COMMANDE` en lance une. Elle est refusée si un dialogue ou un
  champ ouvert la garde pour lui. Une commande de l’arbre de scène qui ne change ni n’ouvre rien l’est aussi, sauf si
  `host/src/actions.toml` la marque `quiet`, et de même `Undo` ou `Redo` sans rien à rendre.
- `elements [texte]` donne le nom et la place des contrôles dessinés. `press NOM` y clique, et
  `menu NOM` fait un clic droit. Un contrôle caché ou couvert est refusé, comme pour une main.
- `select CHEMIN…` choisit des nœuds. `key cmd-s` envoie un raccourci, `type TEXTE` écrit.
- `do ACTIONS` fait une liste d’[actions en JSON](docs/actions.md), comme
  `do '[{"action": "rename", "node": "Mur", "name": "Porte"}]'`, en une seule étape d’annulation.
  Avec `--plan` après la liste, il dit seulement ce qu’elles changeraient.
- `state` redonne l’état : statut, sélection, historique, panneaux, et le dialogue ouvert dans `dialog` (`create`,
  `newer-files`, `rename`, `cutter`, `search` ou `quit`), sinon `null`. Les actions le renvoient aussi.
- `return` relit le projet, comme quand on revient d’une autre application : après avoir changé
  un fichier de la copie, dans `/private/tmp/swb-session.NOM/project`.
- `drag A B` prend un contrôle à la souris et le lâche sur un autre, comme `drag row:Mur row:Maison`.
  `save_branch FICHIER` enregistre la branche choisie sans le dialogue du système.
- `hold A B` fait pareil sans lâcher, et donne la place où `drop X Y` lâche. `press_view` clique au milieu de la vue,
  et `picture FICHIER.png` enregistre ce que Godot y a dessiné, sans l’interface.
- `run AgentAccess` allume [la connexion d’un agent](docs/agent.md) : le client s’essaie alors sur la session,
  avec le dossier `home` de la copie dans `HOME` et `USERPROFILE`.
- `text` donne le texte de la scène, `resize LARGEUR HAUTEUR` change la taille, `shot FICHIER.png`
  photographie la fenêtre avec la vue 3D.
- Une commande ou une modification refusée (`error`), ou une erreur de Godot (`errors`), sort avec le code 1.
  La session continue, sauf si la réponse contient `ended`. Dans le code, annoncez un refus avec `refuse`, ou avec
  `refuse_edit` s’il doit aussi faire échouer un mode de bout en bout : `status` seul ne se remarque pas.

La session travaille sur une copie du projet : enregistrer ne touche jamais l’original. Plusieurs
sessions peuvent tourner à la fois. L’interface est celle de Godot, sauf avec
`WORKBENCH_INTERFACE=workbench` devant `session open`. `session list` donne celles de ce worktree. Une session oubliée
s’arrête après 15 minutes sans commande (`WORKBENCH_SESSION_IDLE`, en secondes). Son journal reste
dans `.build/check/session-NOM.log`. Après un changement du code, ouvrez une nouvelle session.

`run RunProject` lance le vrai jeu, sans le son : arrêtez-le ensuite avec `run StopRun`. Il s’arrête
de toute façon avec la session, ou après deux minutes. N’ouvrez qu’une session à la fois quand un
autre worktree teste.

Pour qu’un contrôle soit cliquable par `press`, donnez-lui un nom avec `point_of` ou `hit_box`.

## Sur Windows

`check.sh` et `open.sh` se lancent dans Git Bash, avec Rust, Python (`python`) et Perl, que Git
fournit. Les scripts gardent les mêmes chemins que sur macOS : placez Godot 4.8 dans
`Godot.app/Contents/MacOS/Godot.exe` (le programme normal, pas celui en `_console`), puis donnez
ce `Godot.app` à `GODOT_APP`.

- `e2e`, `layout` et `session open` tournent sur un bureau Windows à part, que l’écran ne montre
  jamais (`tools/hidden_desktop.py`) : ni un jeu, ni l’aperçu n’y prend le focus.
- `./check.sh e2e --window` et `demo` ouvrent de vraies fenêtres, qui prennent le focus : ne les
  lancez pas sans demander.
- `tools/shims/windows` remplace les commandes de macOS qui manquent, et `tools/system.sh` donne
  les dossiers.

## Vérifier la mise en page

`./check.sh layout` ouvre une session sans fenêtre et visite les panneaux, les menus, les listes
et les dialogues à trois tailles de fenêtre. Il échoue si un contrôle ou un texte est coupé, couvert,
hors de l’écran ou hors d’atteinte. Lancez-le quand un changement touche l’interface.

Sur une PR qui change Workbench, le job `layout` le lance aussi, sur Linux. Il reste vert s’il trouve
un problème : c’est `modes` qui échoue. Son résumé donne les problèmes, et l’artefact `layout` contient
le journal, `layout-found.json` et `layout-screens.json`.

- Il commence par des petites interfaces au défaut connu (`host/src/layout_check/planted.rs`) : il
  prouve ainsi qu’il voit encore chaque sorte de problème.
- Les problèmes connus sont dans `tests/layout-known.json`, chacun avec sa raison. Un nouveau problème
  fait échouer le contrôle, et une entrée qui ne se produit plus aussi : la liste ne fait que raccourcir.
  Corrigez d’abord. `.build/check/layout-found.json` est la liste telle qu’elle serait maintenant.
- `tests/layout-screens.json` donne les écrans visités et leurs contrôles nommés. Le contrôle échoue,
  avec le nom, si l’un d’eux disparaît ; un contrôle nouveau est seulement compté. Après un changement
  voulu, copiez `.build/check/layout-screens.json`.
- À 1240×760, chaque menu ou dialogue s’ouvre comme à la main : par un clic sur son bouton, ou par sa
  commande s’il n’en a pas. Les noms donnés dans `shows` doivent alors apparaître.
- Un contrôle sous un autre est signalé, même si l’autre est nommé ou dessiné dans le premier. Une
  partie qui prend ses propres clics s’excuse dans `own_part`.
- Il ne voit que ce qui porte un nom, donné avec `point_of` ou `hit_box`, et les textes. Un dialogue, un
  menu ou une liste qui s’ouvre se nomme `floating:NOM`. Ajoutez son ouverture à `surfaces`, dans
  `host/src/layout_check/visit.rs`.
- Il clique sur les deux flèches de chaque rangée (`strip:NOM:left` et `right`) jusqu’à ses bouts, une fois
  par interface : la molette amène aussi un onglet caché, et ne prouve rien des flèches.
- `python3 tools/unnamed_controls.py list` donne les contrôles cliquables sans nom.
- Un texte du projet, comme un nom de fichier, peut être raccourci : `own_text` les reconnaît. Le nom d’une propriété et l’indication d’un champ vide aussi, comme dans Godot, s’ils sont entiers dans une infobulle : `name:` ne se dessine qu’avec elle, et `hint:` seulement dans un champ vide. Le détail d’un en-tête (`detail:`) aussi, tant qu’il en reste quelque chose.
- Il réduit aussi les panneaux dont l’en-tête a un détail ou un menu, jusqu’à 72 px : les boutons doivent être ceux d’un en-tête large, rester entiers, et le détail se voir s’il a la place, sans passer sur eux.
- À 820×480, il ouvre aussi l’Inspecteur à côté de Recherche placée à droite, puis dans une fenêtre assez haute pour en voir la fin.
  Il regarde aussi la barre du haut à chaque taille de texte, avec le bouton **Agent**, puis la fiche d’une proposition : aucun bouton ne doit en toucher un autre, ni sortir de la fiche.
- Un nom ou un nombre qui n’a de sens qu’entier se dessine avec `Fit` (`host/src/fit.rs`) : il se montre en entier, dans une forme plus courte, ou pas du tout.

## Documenter

À chaque étape, ajoutez ses limites connues à `docs/limites.md` dans le même commit,
avec le nom de l’étape, et rayez une limite quand elle est levée. La section **Par où
commencer** donne l’ordre : ce qui fait perdre du travail passe avant tout le reste.

Quand une étape ajoute ou complète un outil de Godot, changez son état dans
`godot-tools.toml`, puis lancez `python3 tools/godot_tools.py page`.
Chaque commande a sa ligne dans `host/src/actions.toml`, avec ses éléments de Godot et ses raccourcis.
Une action qui change la scène a un test lisible dans `tests/features/`, que le vrai Godot refait :
voir [ses explications](tests/features/LISEZMOI.md). Il n’y en a encore que pour l’arbre de scène et le changement d’une propriété.

`docs/couverture.md` ne s’écrit pas à la main. L’ordre des outils à faire part de cette page.

Quand une étape ajoute quelque chose que Godot ne fait pas, ajoutez-le à
`docs/differences.md` avec son intention, sa vérification dans le code de Godot et sa démo.
Un test enregistre une démo à part avec `demo::clip` et `demo::clip_end`.
