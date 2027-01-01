# Couverture de Godot 4.8

<!-- Page écrite par tools/godot_tools.py. Modifiez godot-tools.toml. -->

GDSuite Workbench a **582 des 1420 éléments** de l’éditeur de Godot, soit **41 %**. Ils sont rangés en 113 outils : 21 faits, 49 partiels et 43 absents. 35 autres éléments sont écartés, avec une raison, et ne comptent pas.

Un élément est un menu, un bouton, un raccourci, un panneau ou un éditeur spécialisé. La liste vient de Godot lui-même : son éditeur, lancé sans fenêtre, dit ce qu’il affiche, et son code donne les éditeurs spécialisés et les raccourcis. Le classement est dans [godot-tools.toml](../godot-tools.toml).

Ce que ce chiffre ne dit pas :

- Tous les éléments comptent pareil, un éditeur entier comme une case à cocher. Une fonction qui a un bouton et un raccourci compte deux fois ici, et une seule dans le compte par fonctions.
- Un test prouve qu’un outil marche, pas que chaque détail est identique à Godot.
- Le contenu des fenêtres de Godot, comme ses réglages, n’est pas compté élément par élément.
- Ce que Workbench fait en plus n’est pas ici : voir [Différences avec Godot](differences.md).

| Domaine | Éléments de Godot | Nous les avons | |
| --- | ---: | ---: | ---: |
| Scènes et fichiers | 75 | 50 | 67 % |
| Fenêtre | 53 | 37 | 70 % |
| Arbre de scène | 72 | 57 | 79 % |
| Inspecteur | 52 | 21 | 40 % |
| Vue 3D | 204 | 55 | 27 % |
| Nœuds 3D | 79 | 11 | 14 % |
| Vue 2D | 128 | 32 | 25 % |
| Nœuds 2D | 113 | 56 | 50 % |
| Interface du jeu | 39 | 2 | 5 % |
| Animation | 160 | 29 | 18 % |
| Scripts | 131 | 105 | 80 % |
| Shaders | 39 | 22 | 56 % |
| Tuiles | 97 | 42 | 43 % |
| Son | 20 | 17 | 85 % |
| Jeu et débogage | 104 | 28 | 27 % |
| Projet | 45 | 10 | 22 % |
| Aide | 9 | 8 | 89 % |

## Compté en fonctions

Une fonction est ce qu’une personne fait, comme « verrouiller », quel que soit le nombre de menus, de boutons et de raccourcis qui y mènent. La liste, en anglais, est dans [actions.toml](../host/src/actions.toml). Elle n’est complète, et vérifiée comme telle, que dans ces domaines. Un [test lisible](../tests/features/LISEZMOI.md) fait faire la même chose au vrai Godot et compare les deux scènes : le mode `features` échoue si le résultat n’est plus celui de ce tableau.

| Domaine | Fonctions de Godot | ✅ Identiques | ↔️ Avec un écart | ☑️ Testées sans Godot | ❔ Sans test | ⬜ Absentes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Arbre de scène | 43 | 19 | 2 | 10 | 4 | 8 |
| Inspecteur | 21 | 1 | 0 | 9 | 0 | 11 |

### Arbre de scène, fonction par fonction

« Nos accès » sont ceux que le mode `features` essaie un par un, avec le même résultat. Les autres accès de Godot sont comptés plus bas, par éléments.

| | Fonction | Nos accès, vérifiés | Preuve, ou écart |
| :---: | --- | --- | --- |
| ✅ | Add a node | commande, raccourci, clic droit, bouton | Créer un nœud |
| ✅ | Instantiate a scene | souris | Déposer une scène sur un nœud |
| ✅ | Cut | commande, raccourci | Couper et coller |
| ✅ | Copy | commande, raccourci | Copier et coller |
| ✅ | Paste as child | commande, raccourci | Copier et coller |
| ✅ | Delete | commande, raccourci, clic droit | Supprimer un nœud, ses enfants et leurs connexions |
| ✅ | Rename | commande, raccourci, clic droit, bouton | Renommer un nœud |
| ✅ | Access as unique name | commande, clic droit | Donner un nom unique |
| ✅ | Move up | commande, raccourci | Monter un nœud |
| ✅ | Move down | commande, raccourci | Descendre un nœud |
| ✅ | Reparent | souris | Changer de parent à la souris |
| ✅ | Change type | commande, clic droit | Changer le type |
| ✅ | Make scene root | commande, clic droit | Prendre un nœud comme racine |
| ✅ | Save branch as scene | commande | Enregistrer une branche comme scène |
| ✅ | Show or hide | commande, raccourci | Cacher un nœud |
| ✅ | Lock | commande, raccourci, clic droit | Verrouiller un nœud |
| ✅ | Unlock | commande, raccourci, clic droit | Déverrouiller un nœud |
| ✅ | Group the children | commande, raccourci, clic droit | Regrouper les enfants d’un nœud |
| ✅ | Ungroup the children | commande, raccourci, clic droit | Dégrouper les enfants d’un nœud |
| ↔️ | Paste as sibling | commande, raccourci | Coller à côté : le nœud collé va à la fin, et non juste après le nœud choisi |
| ↔️ | Duplicate | commande, raccourci, clic droit | Dupliquer un nœud : la copie s’appelle « LampeCopy », et non « Lampe2 » |
| ☑️ | Choose the root of a new scene |  | `new-scene` |
| ☑️ | Show favorite nodes |  | `new-scene` |
| ☑️ | Batch rename |  | `tree` |
| ☑️ | Editable children |  | `editable` |
| ☑️ | Show in the file system |  | `tree` |
| ☑️ | Attach a script |  | `script` |
| ☑️ | Show the scene tree |  | `interface` |
| ☑️ | Groups of a node and of the project |  | `groups` |
| ☑️ | Connect and disconnect a signal |  | `signals` |
| ☑️ | Go back to an action of the history |  | `groups` |
| ❔ | Paste in an empty scene |  |  |
| ❔ | Copy the node path |  |  |
| ❔ | Open the scene of an instance |  |  |
| ❔ | Open the options of the tree |  |  |
| ⬜ | Paste as replacement |  |  |
| ⬜ | Reparent to a new node |  |  |
| ⬜ | Detach a script |  |  |
| ⬜ | Extend a script |  |  |
| ⬜ | Filter by type or by group |  |  |
| ⬜ | Tree options: expand, center, warnings |  |  |
| ⬜ | Expand or collapse a whole branch |  |  |
| ⬜ | Rename or delete a group with the keyboard |  |  |

### Inspecteur, fonction par fonction

« Nos accès » sont ceux que le mode `features` essaie un par un, avec le même résultat. Les autres accès de Godot sont comptés plus bas, par éléments.

| | Fonction | Nos accès, vérifiés | Preuve, ou écart |
| :---: | --- | --- | --- |
| ✅ | Change a property |  | Changer une propriété |
| ☑️ | Options of the properties |  | `interface` |
| ☑️ | New resource |  | `resources` |
| ☑️ | Load a resource |  | `resources` |
| ☑️ | Save a resource |  | `resources` |
| ☑️ | Make the resources unique |  | `resources` |
| ☑️ | Empty a resource |  | `resources` |
| ☑️ | Preview a material, a mesh or a texture |  | `previews` |
| ☑️ | Edit a curve or a gradient |  | `materials` |
| ☑️ | Choose the region of a texture |  | `region` |
| ⬜ | Go back to the object edited before |  |  |
| ⬜ | Expand or collapse all the sections |  |  |
| ⬜ | Copy the path of a property |  |  |
| ⬜ | Copy and paste a value |  |  |
| ⬜ | Copy and paste all the values |  |  |
| ⬜ | Open the documentation of a property |  |  |
| ⬜ | Copy and paste a resource |  |  |
| ⬜ | Put a resource back in the scene |  |  |
| ⬜ | Show a resource in the file system |  |  |
| ⬜ | Preview the other resources |  |  |
| ⬜ | Preload resources |  |  |

## Scènes et fichiers

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Ouvrir, créer, enregistrer et fermer une scène | 22 / 22 |  | `new-scene`, `tabs`, `daily`, `inherited` |
| ✅ | Ouverture rapide | 6 / 6 |  | `daily` |
| 🟡 | Système de fichiers | 18 / 30 | Dupliquer un fichier, créer une ressource ou un fichier texte, ouvrir dans le Finder ou un terminal, copier l’UID, diviser le panneau | `files`, `file-places` |
| 🟡 | Réglages d’import | 4 / 6 | Plusieurs fichiers à la fois, changer le type d’import, réglages avancés des polices, animation jouée avant l’import | `import`, `model` |
| ⬜ | Scènes récentes, fermer toutes les scènes, recharger la scène enregistrée | 0 / 7 |  |  |
| ⬜ | Exporter la scène en glTF | 0 / 2 |  |  |
| ⬜ | Dépendances d’un fichier et ressources orphelines | 0 / 2 |  |  |

## Fenêtre

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Changer de vue : 2D, 3D, Script, Jeu | 10 / 10 |  | `interface` |
| ✅ | Palette de commandes | 3 / 3 |  | `rename`, unitaire |
| ✅ | Plein écran et mode sans distraction | 3 / 3 |  | `interface` |
| 🟡 | Panneaux : montrer, déplacer, enregistrer une disposition | 19 / 32 | Un raccourci pour chaque panneau, et les détacher dans leur propre fenêtre | `docking`, `interface` |
| 🟡 | Réglages de l’éditeur | 2 / 2 | Une fenêtre de réglages : seuls la disposition, le style, les couleurs, la taille du texte, la densité et un des deux jeux de raccourcis se choisissent | `presets`, `profiles`, `comfort` |
| ⬜ | Vue suivante et précédente au clavier | 0 / 2 |  |  |
| ⬜ | Masquer des fonctions de l’éditeur (profils) | 0 / 1 |  |  |
| ➖ | Capture d’écran de l’éditeur | 2 | macOS le fait déjà avec ⇧⌘4 |  |

## Arbre de scène

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Créer un nœud, avec le choix de la racine | 8 / 8 |  | `new-scene` |
| ✅ | Copier, couper, coller, dupliquer et supprimer des nœuds | 8 / 8 |  | `daily`, `duplicate`, `delete` |
| ✅ | Instancier une scène et modifier ses enfants | 5 / 5 |  | `instances`, `editable` |
| ✅ | Montrer ou cacher, verrouiller et grouper | 13 / 13 |  | `interface`, `groups` |
| ✅ | Historique des actions | 4 / 4 |  | `groups` |
| 🟡 | Renommer, ordonner et changer de parent | 5 / 6 | La fenêtre de choix du parent (on glisse le nœud), l’ordre à la souris, tout replier | `rename`, `daily`, `reparent` |
| 🟡 | Attacher un script | 2 / 6 | Détacher et étendre un script | `script` |
| 🟡 | Transformer l’arbre : changer le type, nouvelle racine, enregistrer la branche, renommer en lot | 6 / 8 | Mettre des nœuds sous un nouveau parent, coller à la place d’un nœud, expressions régulières et styles de noms en lot | `tree` |
| 🟡 | Filtrer l’arbre et ses options | 1 / 7 | Filtrer par type ou par groupe, montrer les avertissements d’accessibilité, déplier jusqu’à la sélection | `interface` |
| 🟡 | Groupes d’un nœud et du projet | 3 / 5 | Renommer et supprimer dans toutes les scènes, écrire la description, **F2** et **Suppr** dans la liste | `groups` |
| 🟡 | Signaux et connexions | 2 / 2 | Options avancées d’une connexion : arguments ajoutés, différée, une seule fois | `signals` |

## Inspecteur

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Dégradés et courbes | 2 / 2 |  | `materials` |
| ✅ | Région d’une texture | 2 / 2 |  | `region`, `resize` |
| 🟡 | Inspecteur | 2 / 13 | Copier et coller une valeur, aller à l’objet précédent, ouvrir la documentation d’une propriété, tout déplier | `properties`, `collections`, `layers`, `sliders`, `interface` |
| 🟡 | Ressources : créer, ouvrir, rendre unique, enregistrer | 12 / 20 | Copier et coller une ressource, la montrer dans les fichiers, une nouvelle ressource sans nœud | `resources`, `materials` |
| 🟡 | Aperçu des matériaux, meshs et textures | 3 / 3 | Tourner l’objet, changer sa forme ou son éclairage | `previews` |
| ⬜ | Aperçus et poignées d’autres ressources | 0 / 7 |  |  |
| ⬜ | Préchargement de ressources | 0 / 5 |  |  |
| ➖ | Boutons d’un script d’outil (@export_tool_button) | 1 | Workbench n’exécute pas les scripts du projet dans l’éditeur |  |

## Vue 3D

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Déplacer, tourner, mettre à l’échelle | 13 / 23 | Outils Sélectionner et Transformer, rotation libre, liste des nœuds sous le pointeur | `gizmos`, `global`, `planes`, `modal`, `modal-group` |
| 🟡 | Magnétisme, pose au sol et accroche aux sommets | 10 / 12 | Accrocher l’origine, ou les sommets d’une collision | `magnet`, `placing`, `snapping` |
| 🟡 | Vues de face, de côté, orthogonales et cadrage | 14 / 29 | Les raccourcis du pavé numérique, tourner la vue par pas au clavier | `perspective`, `grid` |
| 🟡 | Une, deux ou quatre vues | 6 / 12 | Trois vues, et les dispositions verticales | `views` |
| 🟡 | Grille et axes | 7 / 9 | Régler la taille et le pas de la grille, le champ et les plans de la vue | `grid` |
| 🟡 | Naviguer dans la vue | 0 / 6 | Voler dans la scène (vue libre), changer le champ de la vue, verrouiller la rotation | `views`, `perspective` |
| 🟡 | Soleil et environnement d’aperçu | 3 / 5 | Sphère de direction, réglages par scène, cacher l’environnement d’une seule vue | `daylight` |
| 🟡 | Symboles des nœuds dans la vue, et leur visibilité | 0 / 42 | Seuls les tracés et la forme du nœud sélectionné sont dessinés ; rien pour les lumières, les caméras, les os, et aucun choix de ce qu’on voit | `placing`, `gizmos` |
| 🟡 | Aperçu d’une caméra | 2 / 5 | Déplacer la caméra depuis son aperçu | `optics`, `views` |
| ⬜ | Transformation tapée, remise à zéro, alignement sur la vue | 0 / 11 |  |  |
| ⬜ | Modes d’affichage : fil de fer, normales, tampons du rendu | 0 / 36 |  |  |
| ⬜ | Informations, écoute audio et aperçu cinématique dans la vue | 0 / 10 |  |  |
| ⬜ | Mesurer une distance | 0 / 4 |  |  |

## Nœuds 3D

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Points d’un Path3D | 8 / 14 | Vider la courbe, inclinaison des points, poser un point sur une collision | `handles` |
| 🟡 | Polygones 3D : collisions, CSG | 3 / 7 | Menu CSG : figer en maillage ou en collision | `handles` |
| ⬜ | Menu Mesh : créer une collision, un contour, un UV2 | 0 / 9 |  |  |
| ⬜ | Particules 3D | 0 / 13 |  |  |
| ⬜ | Éclairage et occlusion précalculés | 0 / 9 |  |  |
| ⬜ | Navigation 3D | 0 / 10 |  |  |
| ⬜ | Squelettes 3D | 0 / 14 |  |  |
| ⬜ | MultiMesh : remplir une surface | 0 / 3 |  |  |

## Vue 2D

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Sélectionner, déplacer, tourner, mettre à l’échelle en 2D | 6 / 17 | Pivot, mode panoramique, liste des nœuds sous le pointeur, déplacer ou agrandir sur un seul axe, remise à zéro au clavier | `canvas`, `canvas-edit`, `resize` |
| 🟡 | Grille et magnétisme 2D | 23 / 32 | S’aimanter aux guides, au centre ou aux ancres d’un nœud, changer le pas au clavier | `canvas-edit` |
| 🟡 | Cadrage et zoom 2D | 3 / 19 | Les zooms fixes au clavier, centrer sans changer le zoom | `canvas` |
| ⬜ | Règles, guides et repères 2D | 0 / 33 |  |  |
| ⬜ | Poser des scènes en peignant | 0 / 9 |  |  |
| ⬜ | Clés d’animation depuis la vue | 0 / 18 |  |  |

## Nœuds 2D

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Formes de collision et rayons à la poignée | 2 / 2 |  | `handles` |
| ✅ | SpriteFrames : animations image par image | 30 / 30 |  | `sprites` |
| 🟡 | Polygones 2D : collision, occulteur, ligne, texture | 6 / 33 | Panneau Polygone (UV, os, couleurs), centre de gravité | `handles` |
| 🟡 | Points d’un Path2D | 7 / 11 | Vider la courbe, options des tangentes (⌥ les sépare) | `handles` |
| 🟡 | Particules 2D | 11 / 11 | Le contour de la forme d’émission et de la zone visible dans la vue | `particles` |
| ⬜ | Conversions d’un Sprite2D, limites d’une caméra, parallaxe | 0 / 12 |  |  |
| ⬜ | Squelettes 2D | 0 / 9 |  |  |
| ⬜ | Navigation 2D | 0 / 5 |  |  |

## Interface du jeu

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Ancres et placement d’un Control | 2 / 4 | Réglages de taille des enfants d’un conteneur, déplacer les ancres avec le nœud | `canvas` |
| ⬜ | Thèmes et StyleBox | 0 / 35 |  |  |

## Animation

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Animations : créer, renommer, dupliquer, supprimer | 15 / 25 | Gérer plusieurs bibliothèques, les transitions, la lecture automatique | `animation`, `clips`, `player` |
| 🟡 | Lecture d’une animation | 4 / 10 | Lire à l’envers, lire depuis le début ou la fin | `animation` |
| 🟡 | Pistes et clés | 8 / 61 | Copier et coller des clés ou des pistes, aller de clé en clé, RESET, mise à l’échelle, optimiser et nettoyer, pistes 3D compactes | `keys`, `tracks`, `values`, `calls` |
| 🟡 | Courbes de Bézier | 2 / 5 | Zoomer sur une partie du graphe, tout sélectionner au clavier | `bezier`, `curves` |
| ⬜ | Marqueurs d’animation | 0 / 4 |  |  |
| ⬜ | Pelure d’oignon | 0 / 10 |  |  |
| ⬜ | AnimationTree : machines à états et mélanges | 0 / 45 |  |  |

## Scripts

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Fichiers de scripts : ouvrir, enregistrer, fermer, ordonner | 43 / 43 |  | `script-editor`, `scripts` |
| ✅ | Écrire du code : lignes, commentaires, retraits, casse, régions | 20 / 20 |  | `script-editor` |
| ✅ | Se déplacer dans le code : ligne, fonction, définition, signets | 7 / 7 |  | `script-editor`, `script` |
| ✅ | Points d’arrêt | 4 / 4 |  | `debugger`, `script-editor` |
| 🟡 | Chercher et remplacer dans un script | 20 / 24 | Mots entiers, recherche dans la sélection seulement | `script`, `script-editor` |
| 🟡 | Chercher dans les fichiers | 11 / 13 | Choisir les types de fichiers et le dossier | `scripts` |
| 🟡 | Fichiers texte et JSON dans l’éditeur | 0 / 2 | Les ouvrir dans l’interface Godot, et en créer | `presets` |
| ⬜ | Renommer un symbole dans le projet | 0 / 1 |  |  |
| ⬜ | Petites commandes de texte : évaluer, retrait automatique, infobulle, lignes finales | 0 / 4 |  |  |
| ⬜ | Panneau de scripts détaché et thèmes de l’éditeur | 0 / 13 |  |  |
| ➖ | Exécuter du code du projet dans l’éditeur | 5 | Workbench ouvre les scènes sans exécuter les scripts du projet |  |
| ➖ | Serveurs pour un éditeur externe (LSP, DAP) | 4 | GDSuite a son propre serveur de langage, et Workbench est l’éditeur |  |

## Shaders

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Éditeur de shader | 22 / 22 | Complétion, éditeur visuel, shaders intégrés à une scène | `shader-editor`, `shader` |
| ⬜ | Aperçus dans un shader | 0 / 4 |  |  |
| ⬜ | Shaders GLSL de calcul | 0 / 13 |  |  |

## Tuiles

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Peindre un TileMapLayer | 27 / 40 | Motifs enregistrés, effacer au clic droit, mettre la couche choisie en valeur, liste des couches | `cells`, `cells-edit`, `tileset` |
| 🟡 | TileSet | 7 / 18 | Occlusion et navigation des tuiles, remplacements, fusion d’atlas, tri des sources | `tileset` |
| 🟡 | GridMap | 8 / 29 | Peindre sur les plans X et Z, sélectionner, copier et remplir une zone | `cells` |
| ⬜ | MeshLibrary | 0 / 10 |  |  |

## Son

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Bus audio et effets | 17 / 17 |  | `audio` |
| ⬜ | Écouter et composer des flux audio | 0 / 3 |  |  |

## Jeu et débogage

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| ✅ | Lancer et arrêter le jeu | 4 / 4 |  | `launch`, `debugger` |
| ✅ | Arbre du jeu en cours | 2 / 2 |  | `debugger` |
| 🟡 | Débogueur : pas à pas, pile, expressions, profileur, moniteurs | 21 / 35 | Liste d’erreurs à part, profileur visuel, courbes des moniteurs, mémoire vidéo, export en CSV | `debugger` |
| 🟡 | Sortie | 1 / 3 | Regrouper les messages identiques, effacer au clavier | `launch`, `inspector` |
| ⬜ | Lancer une autre scène, plusieurs parties, mode film | 0 / 2 |  |  |
| ⬜ | Photos de la mémoire (ObjectDB) | 0 / 2 |  |  |
| ⬜ | Jeu dans l’éditeur : sélection, caméra, vitesse | 0 / 32 |  |  |
| ⬜ | Options de lancement : collisions, chemins, navigation visibles | 0 / 16 |  |  |
| ⬜ | Lancer sur un appareil | 0 / 8 |  |  |

## Projet

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Réglages du projet et actions du jeu | 3 / 3 | Traductions, variables globales de shader, valeur propre à une plateforme | `project` |
| 🟡 | Exporter le jeu | 3 / 3 | Télécharger les modèles, saisir les mots de passe et les clés, exporter tous les préréglages | `export` |
| 🟡 | Projets : ouvrir, créer | 4 / 10 | Renommer un projet, le retirer de la liste, étiquettes | `start` |
| 🟡 | Git dans l’éditeur | 0 / 5 | Commiter et voir l’historique ; on compare déjà une scène avec un commit | `compare` |
| ⬜ | Recharger, vider le cache et mettre à jour les fichiers du projet | 0 / 7 |  |  |
| ⬜ | Réseau : synchroniser des propriétés | 0 / 6 |  |  |
| ⬜ | Actions OpenXR | 0 / 1 |  |  |
| ⬜ | Asset Store | 0 / 10 |  |  |
| ➖ | Outils de compilation, Android, FBX, archive du projet | 7 | À faire une fois par projet, dans l’éditeur Godot |  |

## Aide

| | Outil | Éléments | Ce qui manque, ou la raison | Tests |
| :---: | --- | ---: | --- | --- |
| 🟡 | Documentation de Godot | 8 / 9 | L’aide n’est pas intégrée : elle s’ouvre en ligne | unitaire |
| ➖ | Liens de Godot : communauté, bugs, dons, à propos | 16 | Ils concernent le projet Godot |  |

✅ Fait · 🟡 Partiel · ⬜ Absent · ➖ Écarté
