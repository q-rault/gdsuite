# Ce que GDSuite Workbench apporte par rapport à Godot

GDSuite Workbench ne cherche pas à recopier l’éditeur Godot. Cette page liste les différences **voulues** : ce qu’on fait autrement, pourquoi, et comment on sait que Godot ne le fait pas. Ce qui manque encore est dans [limites.md](limites.md).

## L’intention

L’éditeur est [parti de quatre idées](feuille-de-route.md) :

1. **Le projet reste un projet Godot.** On passe d’un éditeur à l’autre à tout moment, sans conversion.
2. **Trouver ce qui compte, voir l’effet, appliquer, annuler.** Un changement large se prévisualise et s’annule d’un seul coup.
3. **L’espace de travail s’adapte à la tâche**, pas l’inverse.
4. **L’éditeur ne dépend pas du moteur pour rester debout.** Godot dessine la scène dans un autre processus.

## Règle pour ajouter une différence

Une différence n’entre ici que si elle a les trois :

- **l’intention** qu’elle sert ;
- **une vérification dans Godot 4.8** : une ligne de son code, ou une mesure avec le vrai Godot. On cherche aussi si un raccourci sans touche, un menu ou une extension connue le fait déjà ;
- **une démo**, enregistrée par un test qui a réussi.

Les vérifications ci-dessous datent du 23 décembre 2026 et portent sur Godot 4.8 stable. Il faut les refaire à chaque nouvelle version de Godot.

## Les différences

### Chercher et modifier des nœuds dans tout le projet

Une recherche comme `type:CharacterBody3D prop:collision_mask` trouve les nœuds de toutes les scènes, ouvertes ou non. On voit l’ancienne et la nouvelle valeur avant d’écrire, puis un seul **⌘Z** remet tout. *(Idée 2)*

![Modifier en lot](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/batch.gif)

- **Dans Godot** : on modifie plusieurs nœuds à la fois, mais seulement ceux de la scène affichée. `MultiNodeEdit` part toujours de `get_edited_scene()` ([multi_node_edit.cpp](https://github.com/godotengine/godot/blob/4.8-stable/editor/inspector/multi_node_edit.cpp), ligne 45).
- **Autrement** : un script `@tool` ou `EditorScript` écrit pour l’occasion, sans aperçu.

### Comparer la scène avec un commit Git

Les nœuds ajoutés, supprimés et modifiés se voient dans l’arbre et dans la vue, avec l’ancienne position. *(Idée 2)*

![Comparer avec Git](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/compare.gif)

- **Dans Godot** : le panneau de versions montre des différences de texte, et demande une extension Git (`version_control_editor_plugin.cpp`).
- **Autrement** : [Backstitch](https://www.inkandswitch.com/project/backstitch/notebook/), un projet de recherche d’Ink & Switch, montre aussi les objets modifiés dans la vue de Godot. L’idée n’est donc pas unique, mais Godot seul ne l’a pas.

### Renommer un nœud met à jour les scripts

`$DirectionalLight3D` devient `$"Grand soleil"` dans les scripts qui visent ce nœud. L’annulation reprend la scène et les scripts ensemble. *(Idée 2)*

![Renommer dans les scripts](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/rename-scripts.gif)

- **Dans Godot** : le renommage suit dans les chemins de la scène et dans les animations, pas dans le texte des scripts (`SceneTreeDock::perform_node_renames`, `scene_tree_dock.cpp`, ligne 2277).
- **Autrement** : les noms uniques (`%Nom`) évitent une partie du problème quand un nœud change de place, pas quand il change de nom.

### Changer le parent d’un nœud met à jour les scripts

Un nœud glissé sous un autre parent reste trouvé : `$"Grand soleil"` devient `$"ExtraFloor1/Grand soleil"`. Les chemins du script que porte le nœud suivent aussi, comme `$"../Son"`. Ce qui ne peut pas être tranché va dans **Sortie**. *(Idée 2)*

![Changer le parent dans les scripts](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/move-scripts.gif)

- **Dans Godot** : les chemins des propriétés et des animations de la scène suivent, pas le texte des scripts. `SceneTreeDock::_do_reparent` (`scene_tree_dock.cpp`, ligne 2514) passe par le même `perform_node_renames` que le renommage.
- **Autrement** : un nom unique (`%Nom`) reste valable quand le nœud change de parent dans sa scène.

### Changer de racine sans casser les chemins

Quand un autre nœud devient la racine, les propriétés `NodePath`, les connexions et les pistes d’animation de la scène suivent.

![Changer de racine](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tree-root.gif)

- **Dans Godot** : « Make Scene Root » déplace les nœuds et leur propriétaire, sans toucher aux chemins ni aux animations (`TOOL_MAKE_ROOT`, `scene_tree_dock.cpp`, ligne 1102).
- **Autrement** : corriger les chemins un par un après le changement.

### Les autres scènes suivent un nœud renommé ou déplacé

Une scène qui instancie ou hérite de la vôtre peut modifier un de ses nœuds, ou lui ajouter des enfants. Quand ce nœud change de nom ou de place, ces modifications le suivent à l’enregistrement, que la scène soit ouverte ou non. Couper puis coller un nœud dans la même scène compte comme un déplacement. *(Idée 2)*

![Les autres scènes suivent](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/follow.gif)

- **Dans Godot** : `perform_node_renames` ne parcourt que la scène éditée. À l’ouverture de l’autre scène, la modification est perdue, avec l’avertissement « was modified from inside an instance, but it has vanished » (`packed_scene.cpp`, ligne 383). `SceneTreeDock::paste_nodes` (`scene_tree_dock.cpp`) colle une copie et ne fait suivre aucun chemin.
- **Autrement** : rien d’intégré. Il faut corriger le texte des scènes à la main avant de les rouvrir.

### Annuler un remplacement dans tous les fichiers

*(Idée 2)*

![Annuler un remplacement](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/undo-replace.gif)

- **Dans Godot** : la fenêtre prévient elle-même que « "Replace all" can't be undone. » (`find_in_files.cpp`, ligne 692).

### Annuler un déplacement de fichiers, et suivre les chemins dans les scripts

**⌘Z** remet les fichiers à leur place, avec leurs liens. Les chemins `res://` écrits dans les scripts suivent aussi. *(Idée 2)*

![Annuler un déplacement](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/undo-move.gif)

- **Dans Godot** : les liens des scènes et des ressources suivent, mais le déplacement ne passe pas par l’historique (`FileSystemDock::_move_operation_confirm`, `filesystem_dock.cpp`, ligne 2059). Les chemins dans un script GDScript ne sont pas réécrits : son chargeur n’a pas de `rename_dependencies`.
- **Autrement** : `preload("uid://…")` garde le lien dans un script.

### Garder son travail quand quelque chose plante

Godot dessine dans un autre processus. S’il s’arrête, l’aperçu redémarre avec la scène non enregistrée. S’il se fige, un bandeau propose d’attendre ou de le relancer. *(Idée 4)*

![L’aperçu qui se fige](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preview-stops.gif)

Si c’est Workbench qui s’arrête, la prochaine ouverture propose de reprendre le travail non enregistré.

![Récupérer son travail](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/crash.gif)

- **Dans Godot** : l’éditeur et la scène sont dans le même processus. Un script `@tool` ou une extension qui plante l’arrête, et les scènes non enregistrées sont perdues. Le « mode de récupération » de Godot sert à rouvrir un projet qui plante, pas à retrouver un travail. L’enregistrement automatique concerne les scripts seulement.
- **Autrement** : des extensions comme [AutoBackup](https://godotengine.org/asset-library/asset/4977) enregistrent tout à intervalles réguliers, donc aussi ce qu’on ne voulait pas encore garder.

### N’écrire que ce qui a changé

Workbench modifie le texte de la scène. Godot, lui, la réécrit en entier. *(Idée 1)*

Mesuré avec Godot 4.8 sur une scène de quatre lignes écrite sans l’éditeur, en changeant seulement `omni_range` de 7 à 8 :

```diff
 # GDSuite Workbench : une ligne
-omni_range = 7.0
+omni_range = 8.0
```

```diff
 # Godot 4.8 : cinq lignes
-; un commentaire du projet
-[node name="Root" type="Node3D"]
+[node name="Root" type="Node3D" unique_id=1610606069]
-[node name="Light" type="OmniLight3D" parent="."]
-light_energy = 1.0 ; valeur choisie
-omni_range = 7.0
+[node name="Light" type="OmniLight3D" parent="." unique_id=1506407060]
+omni_range = 8.0
```

- **Quand ça compte** : une scène générée, écrite à la main ou venue d’une version plus ancienne. Sur une scène que Godot 4.8 vient d’enregistrer, sa réécriture ne change presque rien non plus.

### Disposer les panneaux librement

N’importe quel panneau, vue 3D et script compris, se place à côté d’un autre, s’agrandit un instant ou se met en onglet. *(Idée 3)*

![Panneaux](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/docking-godot.gif)

- **Dans Godot** : on enregistre aussi des dispositions, on déplace les docks et on les détache. Mais la 2D, la 3D et les scripts n’ont que deux places possibles : la zone centrale, une à la fois, ou une fenêtre à part (`DOCK_LAYOUT_MAIN_SCREEN | DOCK_LAYOUT_FLOATING`, `node_3d_editor_plugin.cpp`, ligne 3378).
- **Autrement** : Godot sait détacher un dock dans sa propre fenêtre. Pas nous.

### Une interface Godot, ou une des nôtres

Le menu **Fenêtre** passe d’une interface proche de Godot 4.8 à l’interface Workbench, avec ses raccourcis inspirés de Blender, ou à **Zones**, **Duo**, **Documents** et **Autour de l’objet**. *(Idée 3)*

![Les deux interfaces](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/profiles.gif)

- **Dans Godot** : le thème et les raccourcis se règlent, mais séparément.

### Mélanger disposition, style et couleurs

Un préréglage réunit une disposition, un style, des couleurs et des raccourcis. Chacun se change seul, et on enregistre ses propres mélanges. Le menu dessine chaque préréglage, y compris les vôtres. *(Idée 3)*

![Des dispositions avec d’autres styles et couleurs](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-looks.gif)

- **Dans Godot** : les réglages proposent un style (`interface/theme/style`, Modern ou Classic), des couleurs (`interface/theme/color_preset`) et le mode du système (`interface/theme/follow_system_theme`), dans `editor_settings.cpp`. La disposition des docks et les raccourcis se choisissent ailleurs. Rien ne réunit le tout sous un nom.
- **Autrement** : les thèmes de la communauté changent le style et les couleurs ensemble, avec un fichier `.tres` choisi dans `interface/theme/custom_theme`.

### Garder la vue à côté du code

Les interfaces **Zones**, **Duo**, **Documents** et **Autour de l’objet** ouvrent le code à côté de la vue. Dans **Autour de l’objet**, il suit le nœud choisi. *(Idée 3)*

![Le code suit le nœud choisi](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-object.gif)

- **Dans Godot** : la 3D et les scripts sont des onglets de la même zone centrale, une à la fois (`EditorMainScreen`, `editor_main_screen.cpp`).
- **Autrement** : l’éditeur de scripts se détache dans une fenêtre à part (« Make Floating », `script_editor_plugin.cpp`, ligne 4759), à placer soi-même à côté.

### Un seul éditeur pour tous les fichiers texte

Dans ces quatre interfaces, un script, un shader, `project.godot`, un `.md`, un `.json` ou une scène vue comme texte s’ouvrent au même endroit. Le chemin au-dessus du texte mène aux autres fichiers et aux fonctions. Les lignes qui entourent le code affiché restent en haut. *(Idée 3)*

![Zones](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-zones.gif)

- **Dans Godot** : les fichiers `txt`, `md`, `cfg`, `json` et quelques autres s’ouvrent dans l’éditeur de scripts (`editor_settings.cpp`, ligne 734). Les shaders ont leur propre panneau. Une scène ne s’y ouvre pas comme texte.
- **Lignes qui restent en haut** : l’arbre de scène de Godot 4.8 le fait (`max_sticky_tree_items`), pas son éditeur de code : rien de tel dans `code_edit.cpp` ni `text_edit.cpp`.
- **Autrement** : un éditeur externe.

### Voir ce qu’un agent propose avant de l’accepter

Un agent lancé sur le même ordinateur peut modifier la scène ouverte, ou proposer un changement. La vue montre le résultat sans toucher à la scène, avec une bascule **Avant / Après**, puis la personne accepte ou refuse. La connexion est éteinte tant qu’elle ne l’allume pas. Voir [agent.md](agent.md).

- **Dans Godot** : deux serveurs acceptent un programme extérieur, l’un pour [les scripts](https://github.com/godotengine/godot/blob/6b1d9928d/modules/gdscript/language_server/gdscript_language_server.cpp), l’autre pour [le débogage](https://github.com/godotengine/godot/blob/6b1d9928d/editor/debugger/debug_adapter/debug_adapter_server.cpp). Aucun ne modifie la scène ouverte.
- **Autrement** : un greffon peut ouvrir sa propre connexion, mais rien ne montre le résultat à part avant de l’appliquer.
- **Pas encore de démo.**

### Éditer une scène sans lancer ses scripts

L’aperçu lit les propriétés exportées, puis retire les scripts des nœuds avant de les afficher, même les `@tool`. Un script qui plante ou qui boucle n’empêche donc pas de modifier sa scène. *(Idée 4)*

- **Dans Godot** : un script `@tool` tourne dans l’éditeur dès que sa scène s’ouvre. C’est utile quand on compte dessus ; ici, ces scènes n’affichent pas ce que le script dessine.
- **Ce n’est pas une protection** contre un projet malveillant : Godot charge encore les extensions natives du projet et peut évaluer des ressources de script.
- **Pas de démo** : il n’y a rien à voir.

## Ce qui ressemble à une différence, mais n’en est pas une

Ces fonctions existent aussi dans Godot 4.8. On les a parce qu’elles sont utiles, pas pour se distinguer.

| Fonction | Dans Godot |
| --- | --- |
| **G**, **R**, **S** au pointeur, avec X/Y/Z et une valeur tapée | « Begin Translate / Rotate / Scale Transformation », sans touche par défaut (`node_3d_editor_viewport.cpp`, ligne 7113) |
| Recherche de commandes | Palette de commandes |
| Dispositions enregistrées, panneaux détachables | Menu **Éditeur > Disposition** |
| Plusieurs vues 3D, avec le gizmo dans chacune | Oui |
| Compléter les chemins de nœuds après `$` | Oui |
| Demander quoi faire d’un fichier modifié ailleurs | Oui ; notre fenêtre suit la sienne |
| Erreurs d’un script ou d’un shader pendant la frappe | Oui |
| Modifier l’arbre du jeu en cours, calculer une expression | Oui |

### Convertir des particules sans perdre leur masque

Passer de `GPUParticles2D` à `CPUParticles2D`, ou l’inverse, garde les points d’où partent les particules, leurs directions et leurs couleurs.

![Convertir des particules](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/particles-convert.gif)

- **Dans Godot** : la conversion recopie la forme d’émission et ses rayons, mais pas les points. La forme reste « Points », sans aucun point. [`CPUParticles2D::convert_from_particles`](https://github.com/godotengine/godot/blob/6b1d9928d/scene/2d/cpu_particles_2d.cpp#L1400) et [`GPUParticles2D::convert_from_particles`](https://github.com/godotengine/godot/blob/6b1d9928d/scene/2d/gpu_particles_2d.cpp#L524).
- **Autrement** : recharger le masque après la conversion.

### Changer de moteur de rendu en gardant la scène ouverte

Quand le réglage change, Workbench relance le processus d’aperçu. La scène non enregistrée, sa sélection et son historique restent dans l’éditeur. *(Idée 4)*

![Changer de moteur de rendu](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/renderer-restart.gif)

- **Dans Godot** : le sélecteur propose **Save & Restart**. La confirmation enregistre les réglages et toutes les scènes, puis relance l’éditeur. [`EditorNode::_set_renderer_name_save_and_restart`](https://github.com/godotengine/godot/blob/6b1d9928d/editor/editor_node.cpp#L8005-L8020)
