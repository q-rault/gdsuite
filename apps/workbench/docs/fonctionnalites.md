# Fonctionnalités de l’éditeur

Cette page liste ce que l’éditeur Rust/GPUI sait faire aujourd’hui. Chaque démo est un GIF enregistré pendant un test de bout en bout réussi sur une copie du Platformer officiel de Godot. Le disque blanc montre l’endroit des clics. La [feuille de route](feuille-de-route.md) décrit les étapes suivantes. Le [README de l’éditeur](../README.md) détaille chaque geste et ses limites.

**État** : ✅ fait et testé · 🟡 partiel · ⬜ prévu

| Domaine | Fonction | État | Démo | Test |
| --- | --- | :---: | --- | --- |
| Ouvrir | Ouvrir une scène 3D d’un projet Godot, depuis l’app **Ouvrir GDSuite Workbench** ou `open.sh` | ✅ | [inspector](#inspecteur-et-transformations) | tous |
| Ouvrir | Projets récents, recherche, ouvrir un projet sur sa dernière scène ou sa scène principale | ✅ | [start](#ouvrir-et-créer-un-projet) | `start` + tests unitaires |
| Ouvrir | Créer un projet : nom, moteur de rendu, première scène, fichiers pour Git | ✅ | [start](#ouvrir-et-créer-un-projet) | `start` + tests unitaires |
| Ouvrir | Rouvrir un projet sans refaire l’import quand rien de ce qu’il produit n’a changé | ✅ | — | `reopen` + tests unitaires |
| Ouvrir | Reprendre les fichiers modifiés par Git ou un autre programme au retour dans la fenêtre, et demander quoi faire des scènes ouvertes et des modifications non enregistrées | ✅ | [external](#suivre-les-changements-extérieurs) | `external` + tests unitaires |
| Ouvrir | Relancer seul l’aperçu Godot qui s’arrête, avec la scène non enregistrée, la sélection et les caméras ; proposer de relancer celui qui ne répond plus | ✅ | [crash](#survivre-à-un-plantage) | `crash` + tests unitaires |
| Ouvrir | Proposer après un plantage de Workbench le travail non enregistré : scènes, ressources et script | ✅ | [crash](#survivre-à-un-plantage) | `crash` + tests unitaires |
| Ouvrir | Ouvrir une autre scène dans une nouvelle fenêtre depuis **Fichiers** | 🟡 | — | essai manuel |
| Interface | Disposition Godot 4.8, Focus 3D, dispositions personnelles enregistrées | ✅ | [inspector](#inspecteur-et-transformations) | `inspector` + tests unitaires |
| Interface | Glisser un panneau vers un côté d’un autre ou un bord de la fenêtre, avec la place montrée avant de lâcher ; onglets, agrandissement temporaire, réinitialisation | ✅ | [docking](#panneaux) | `docking`, `inspector` + tests unitaires |
| Interface | Fermer le côté gauche ou droit en glissant son bord, le rouvrir d’un clic, avec **⌃⌘B** et **⌥⌘B** | ✅ | [docking](#panneaux) | `docking` + tests unitaires |
| Interface | Barre de menus Scène, Édition, Vue, Fenêtre tirée de la liste des commandes, avec leurs raccourcis ; les raccourcis ne prennent pas les touches d’un champ en cours de saisie | ✅ | — | `rename` + tests unitaires |
| Interface | Couleurs Workbench, Godot (lues dans Godot 4.8), Blender, Linear et Catppuccin, en sombre, en clair ou comme macOS, gardées au lancement suivant | ✅ | — | `inspector` avec `WORKBENCH_THEME=godot` + tests unitaires |
| Interface | Recherche de commandes avec **F3** ou **⌘⇧P**, sans accents ni majuscules à respecter, avec les raccourcis | ✅ | [rename](#renommer) | `rename` + tests unitaires |
| Interface | Menu au clic droit dans l’arbre de scène, tiré de la liste des commandes, qui reste dans son panneau | ✅ | [duplicate](#dupliquer) | `duplicate` + tests unitaires |
| Interface | Styles Workbench, Godot, Blender et Linear, avec n’importe quelle disposition et n’importe quelles couleurs ; préréglages personnels, chacun dessiné dans le menu avec ses panneaux et ses couleurs | ✅ | [presets](#zones-duo-documents-linear-et-autour-de-lobjet) | `presets` + tests unitaires |
| Interface | Taille du texte, densité, et vos propres couleurs à partir d’un accent et d’un fond | ✅ | [comfort](#zones-duo-documents-linear-et-autour-de-lobjet) | `comfort` + tests unitaires |
| Interface | Préréglages Godot et Workbench (disposition, style, couleurs, raccourcis), chaque partie réglable seule et gardée au lancement suivant | ✅ | — | `create` (⌘A), `level` (⇧A après changement par le menu) + tests unitaires |
| Scène | Nouvelle scène vide (**⌘N**) avec choix de la racine, dialogue **Créer un nouveau Node** comme celui de Godot, nom demandé à l’enregistrement | ✅ | [new-scene](#nouvelle-scène) | `new-scene` + tests unitaires |
| Interface | Cinq autres interfaces : **Zones** (chaque zone choisit son éditeur, se divise et se ferme), **Duo** (la vue, le code ou les deux avec **⌘E**), **Documents** (scènes et fichiers dans une seule rangée d’onglets), **Linear** (les mêmes onglets, avec une barre latérale sans cadre), **Autour de l’objet** (le code, les signaux et les animations du nœud choisi) | ✅ | [presets](#zones-duo-documents-linear-et-autour-de-lobjet) | `presets` + tests unitaires |
| Scripts | Dans ces cinq interfaces, un seul éditeur pour les scripts, les shaders, `project.godot`, les `.md`, `.json` et les scènes vues comme texte, avec un chemin cliquable et les lignes qui entourent le code gardées en haut | ✅ | [presets](#zones-duo-documents-linear-et-autour-de-lobjet) | `presets` + tests unitaires |
| Interface | Menus dans les en-têtes de panneau, comme dans Blender : Vue, Ajouter, Objet dans la vue 3D, Nœud dans l’arbre | ✅ | [modal](#au-pointeur) | `modal` + tests unitaires |
| Scripts | Panneau Script en onglet à côté de la vue 3D, couleurs de Godot, édition, annulation propre, **⌘S** ; Attacher un script ; erreurs et avertissements de gdanalyzer pendant la frappe ; Formater avec gdtidy ; Chercher, Remplacer, Aller à la ligne, à la fonction, à la définition ; complétion, avec les nœuds après `$` et `%` et les actions | ✅ | [script](#scripts) | `script` + tests unitaires |
| Scripts | Plusieurs scripts ouverts, en onglets qui reviennent à la prochaine ouverture | ✅ | [scripts](#plusieurs-scripts) | `scripts` + tests unitaires |
| Scripts | Dans l’interface Godot, un éditeur de scripts disposé comme celui de Godot : menus et raccourcis, liste des fichiers et des méthodes, repli et régions, signets, points d’arrêt, avertissements listés, minicarte, zoom, flèches **<** et **>** | ✅ | [script-editor](#éditeur-de-scripts-de-linterface-godot) | `script-editor` + tests unitaires |
| Scène | Changer le type des nœuds, enregistrer une branche comme scène, choisir une autre racine, renommer en lot, nom unique, montrer le fichier d’une instance | ✅ | [tree](#transformer-larbre) | `tree` + tests unitaires |
| Scripts | Renommer un nœud met à jour ses chemins dans les scripts : `$Nom`, `%Nom`, `get_node("Nom")` | ✅ | [scripts](#plusieurs-scripts) | `scripts` + tests de GDSuite |
| Structure | Un nœud renommé, déplacé ou coupé puis collé est suivi dans les autres scènes qui le modifient | ✅ | [follow](#suivre-un-nœud-dans-les-autres-scènes) | `follow` + tests unitaires |
| Scripts | Changer le parent d’un nœud met à jour ses chemins dans les scripts, et ceux du script qu’il porte | ✅ | [scripts](#plusieurs-scripts) | `scripts` + tests de GDSuite |
| Scripts | Une classe `class_name` ajoutée, déplacée ou supprimée est connue sans rouvrir le projet | ✅ | [classes](#nouvelles-classes) | `classes` + tests unitaires |
| Scripts | Une variable `@export` ajoutée apparaît dans l’inspecteur dès l’enregistrement du script, ici ou par un autre programme | ✅ | [classes](#nouvelles-classes) | `classes` |
| Scripts | Chercher et remplacer dans tous les fichiers, puis annuler le remplacement | ✅ | [scripts](#plusieurs-scripts) | `scripts` + tests unitaires |
| Vue 2D | Choisir ce qui est dessiné au clic ou plusieurs nœuds dans un cadre, puis les déplacer, tourner et redimensionner ensemble, avec la grille et le magnétisme intelligent de Godot | ✅ | [canvas-edit](#éditer-en-2d) | `canvas-edit`, `canvas` + tests unitaires |
| Shaders | Ouvrir un `.gdshader` dans le panneau Script, couleurs de l’éditeur de shaders de Godot ; erreurs de compilation de Godot pendant la frappe ; à l’enregistrement, la vue montre le nouveau code tout de suite et les erreurs vont dans Sortie | ✅ | [shader](#shaders) | `shader` + tests unitaires |
| Shaders | Dans l’interface Godot, un **Éditeur de shader** sous la vue 3D, disposé comme celui de Godot : menus et raccourcis, liste filtrée, repli, signets, minicarte, zoom. La scène reste visible pendant qu’on écrit, et un script peut rester ouvert à côté | ✅ | [shader-bottom](#éditeur-de-shader) | `shader-editor` + tests unitaires |
| Son | Panneau **Audio** : ajouter, nommer, dupliquer, déplacer et supprimer des bus, volume, solo, muet, contournement, envoi et effets, dont les réglages s’ouvrent dans l’inspecteur, vumètres en direct, autres dispositions ; Godot écrit le fichier | ✅ | [audio-buses](#bus-audio) | `audio` + tests unitaires |
| Aperçus | Images des matériaux, meshs et textures dessinées par Godot, dans l’inspecteur et dans Fichiers ; elles suivent les modifications et leur annulation | ✅ | [previews](#aperçus-des-ressources) | `previews` + tests unitaires |
| Matériaux | Paramètres d’un shader dans l’inspecteur, avec leurs groupes, leurs listes et leurs valeurs par défaut ; **Nouveau shader…** crée le fichier depuis le modèle de Godot et l’ouvre | ✅ | [materials](#paramètres-de-shader-dégradés-et-courbes) | `materials` + tests unitaires |
| Matériaux | Dégradés et courbes dessinés dans l’inspecteur : ajouter, glisser, colorer et retirer des points, tangentes, préréglages de Godot | ✅ | [materials](#paramètres-de-shader-dégradés-et-courbes) | `materials` + tests unitaires |
| Interface | Interface Godot : mêmes tailles, police, icônes, arbres et inspecteur que l’éditeur Godot 4.8, raccourcis de macOS vérifiés un par un, outils propres à Workbench dans leur menu | ✅ | [interface Godot](#comparaison-avec-godot) | `interface` + tests unitaires |
| Interface | Comparaison de l’interface Godot avec l’éditeur Godot 4.8, couleurs vérifiées à l’image des deux côtés | ✅ | [interface Godot](#comparaison-avec-godot) | `profiles`, `tests/godot_shot.sh` |
| Interface | Panneau **Fichiers** du projet | ✅ | [inspector](#inspecteur-et-transformations) | `inspector` |
| Interface | Plusieurs scènes en onglets, chacune avec sa sélection, son historique, son enregistrement et sa caméra ; un `.tres` partagé montre la même version partout ; les onglets reviennent au lancement suivant, et un onglet se glisse dans la vue 3D ou l’arbre pour instancier sa scène | ✅ | [tabs](#plusieurs-scènes) | `tabs` + tests unitaires |
| Vue 3D | Une, deux ou quatre vues de la scène (perspective, dessus, face, droite), le gizmo affiché dans toutes les vues, l’aperçu caméra dans n’importe laquelle | ✅ | [views](#plusieurs-vues) | `views` + tests unitaires |
| Vue 3D | Menu « Perspective » : les six côtés, perspective ou orthogonale, retour à l’origine avec **O** | ✅ | [perspective](#tourner-la-vue) | `perspective` + tests unitaires |
| Vue 3D | Grille et axes de l’origine calculés comme dans Godot, dans chaque vue, masqués ou affichés par le menu de la vue ou **#** | ✅ | [grid](#grille-et-axes) | `grid` + tests unitaires |
| Scénario | Monter un petit niveau (cube, matériau, instance, surcharge, placement) et le rouvrir dans Godot à l’identique | ✅ | [level](#un-petit-niveau) | `level` |
| Interface | Panneau **Sortie** avec filtre des diagnostics | ✅ | — | tests unitaires |
| Vue 3D | Rendu par Godot 4.8 dans le moteur du projet, redémarrage après un changement de moteur, orbite, zoom, **Cadrer** | ✅ | toutes | `shader`, `shader-mobile`, `shader-compatibility` |
| Sélection | Clic, Maj-clic, Échap dans la vue 3D et l’arbre | ✅ | [selection](#sélection) | `selection` |
| Sélection | Rectangle de sélection | ✅ | [box](#rectangle-de-sélection) | `box` |
| Transformer | Inspecteur : position, rotation, échelle, visibilité | ✅ | [inspector](#inspecteur-et-transformations) | `inspector` |
| Transformer | Gizmos Déplacer, Tourner, Échelle | ✅ | [gizmos](#gizmos) | `gizmos` |
| Transformer | Magnétisme : **Y** l’active, **⌘** maintenu l’inverse, **⇧** affine le pas, et les trois pas se règlent | ✅ | [magnet](#accrochage) | `magnet`, `snapping` + tests unitaires |
| Transformer | Poser la sélection au sol avec **Page suivante**, accrocher un sommet à un autre avec **B** maintenu, voir le tracé et les points des `Path3D` et `Path2D` | ✅ | [placing](#poser-et-accrocher) | `placing` |
| Transformer | Poignées dans la vue : côtés d’une forme de collision ou d’un volume, points d’un tracé ou d’un polygone, bout d’un rayon | ✅ | [handles-3d](#poignées-dans-la-vue) | `handles` + tests unitaires |
| Vue 3D | Soleil et environnement d’aperçu : allumés, éteints, réglés, puis ajoutés à la scène | ✅ | [daylight](#soleil-et-environnement-daperçu) | `daylight` + tests unitaires |
| Transformer | Axes globaux | ✅ | [global](#axes-globaux) | `global` |
| Transformer | Déplacement sur un plan | ✅ | [planes](#plans) | `planes`, `global-planes` |
| Transformer | Déplacer, tourner et mettre à l’échelle au pointeur, comme G, R et S dans Blender, avec X/Y/Z et une valeur tapée, sur un nœud ou plusieurs | ✅ | [modal](#au-pointeur) | `modal`, `modal-group` + tests unitaires |
| Transformer | Gizmos sur une sélection multiple | ✅ | [group](#groupe) | `group` |
| Structure | Dupliquer | ✅ | [duplicate](#dupliquer) | `duplicate` |
| Structure | Copier, couper et coller des nœuds d’une scène à l’autre, avec leurs ressources ; les monter et les descendre dans leur parent | ✅ | [daily](#gestes-de-tous-les-jours) | `daily` + tests unitaires |
| Ouvrir | Enregistrer sous, tout enregistrer, ouverture rapide d’un fichier par son nom | ✅ | [daily](#gestes-de-tous-les-jours) | `daily` + tests unitaires |
| Structure | Verrouiller des nœuds (**⌘L**) et regrouper les enfants d’un nœud (**⌘G**), comme dans Godot, en 2D et en 3D | ✅ | [lock-group](#verrou-et-regroupement) | `groups` + tests unitaires |
| Structure | Panneau **Groupes** : les groupes de la scène et du projet, cochés, créés, renommés, supprimés | ✅ | [node-groups](#groupes-de-nœuds) | `groups` + tests unitaires |
| Structure | Panneau **Historique** : un clic revient à n’importe quelle modification | ✅ | [history](#historique) | `groups` |
| Structure | Renommer, avec mise à jour des chemins de la scène | ✅ | [rename](#renommer) | `rename` |
| Structure | Supprimer | ✅ | [delete](#supprimer) | `delete` |
| Structure | Créer et placer un nœud dans la vue 3D | ✅ | [create](#créer) | `create` |
| Structure | Changer le parent d’un nœud en gardant sa transformation globale | ✅ | [reparent](#changer-le-parent) | `reparent` |
| Propriétés | Lumières : énergie, ombres, couleur, portée, angle | ✅ | [optics](#lumières-et-caméras) | `optics` |
| Propriétés | Caméras : projection, champ, plans, aperçu | ✅ | [optics](#lumières-et-caméras) | `optics` |
| Propriétés | Inspecteur générique : toutes les propriétés simples exposées par Godot, classées par classe | ✅ | [properties](#inspecteur-générique) | `properties` + tests unitaires |
| Propriétés | Variables exportées des scripts (`@export`), sans exécuter le script | ✅ | [properties](#inspecteur-générique) | `properties` |
| Propriétés | Calculer dans un champ (`2*3`, `(1,5+2)/4`), angles en degrés | ✅ | [sliders](#nombres-couleurs-et-valeurs-par-défaut) | `sliders` + tests unitaires |
| Propriétés | Calques en grille : clic, glisser sur plusieurs cases, **⌘** clic pour un seul, noms du projet | ✅ | [layer-names](#calques) | `layers` + tests unitaires |
| Propriétés | Glisser un nombre dans ses bornes, choisir une couleur avec sa transparence, revenir à la valeur par défaut ; la vue suit le geste et Échap l’annule | ✅ | [sliders](#nombres-couleurs-et-valeurs-par-défaut) | `sliders` + tests unitaires |
| Propriétés | Ressources intégrées à la scène : créer un matériau, l’ouvrir dans l’inspecteur et modifier ses propriétés | ✅ | [resources](#ressources-et-matériaux) | `resources` + tests unitaires |
| Propriétés | Créer une ressource dans un emplacement qui accepte beaucoup de classes, comme le maillage d’un `MeshInstance3D` : les classes de Godot dans son ordre, avec un filtre | ✅ | | `new-resource` |
| Propriétés | Chemins de nœuds et variables de script typées par un nœud, à saisir ou par glisser-déposer depuis l’arbre | ✅ | [collections](#chemins-de-nœuds-et-tableaux) | `collections` + tests unitaires |
| Propriétés | Tableaux typés, non typés et compactés, tableaux de nœuds (`Array[Node3D]`) et tableaux imbriqués : taille, éléments, remonter, retirer | ✅ | [collections](#chemins-de-nœuds-et-tableaux) | `collections` + tests unitaires |
| Propriétés | Dictionnaires typés ou non, imbriqués, avec des clés de tout type (`Vector2i`, `bool`…) : valeurs, nouvelle clé, retirer | ✅ | [collections](#chemins-de-nœuds-et-tableaux) | `collections` |
| Propriétés | Textures et ressources des fichiers du projet, par glisser-déposer depuis **Fichiers** ; vider un emplacement | ✅ | [assets](#fichiers-du-projet-dans-linspecteur) | `assets` + tests unitaires |
| Propriétés | Rendre unique une ressource partagée, enregistrer une ressource intégrée dans un fichier `.tres` | ✅ | [assets](#fichiers-du-projet-dans-linspecteur) | `assets` + tests unitaires |
| Propriétés | Ouvrir et modifier une ressource du projet (`.tres`), y déposer un fichier ou y créer une ressource, enregistrée avec la scène | ✅ | [assets](#fichiers-du-projet-dans-linspecteur) | `assets` + tests unitaires |
| Cellules | Peindre un `TileMapLayer` : pinceau, rectangle, remplissage, pipette, gomme, motifs, rotations et miroirs | ✅ | [cells](#tilemap-et-gridmap) | `cells` + tests unitaires |
| Cellules | Tracer une ligne de tuiles, choisir des cellules, les déplacer, les copier d’une couche à l’autre, poser des tuiles au hasard | ✅ | [cells-edit](#sélection-de-tuiles) | `cells-edit` + tests unitaires |
| Cellules | Modifier un `TileSet` : images, tuiles, versions, terrains, collisions, données. Poser un terrain qui se raccorde | ✅ | [tileset](#tileset) | `tileset` + tests unitaires |
| Sprites | Animer un `AnimatedSprite2D` ou 3D : images, planche découpée, ordre, durées, vitesse, répétition, lecture automatique, copier et coller | ✅ | [sprites](#spriteframes) | `sprites` + tests unitaires |
| Particules | Voir les particules 2D bouger dans la vue, les relancer, calculer leur zone visible, les faire partir des pixels d’une image, les convertir entre GPU et CPU | ✅ | [particles](#particules-2d) | `particles` + tests unitaires |
| Sprites | Choisir la région d’une texture sur son image, avec une grille ou d’après ses dessins ; marges d’un `NinePatchRect` | ✅ | [region](#région-dune-texture) | `region` + tests unitaires |
| Cellules | Peindre une `GridMap` : meshes de la bibliothèque, rotations, étages | ✅ | [cells](#tilemap-et-gridmap) | `cells` |
| Vue 2D | Redimensionner un sprite ou un `Control` par ses huit poignées, avec **⇧** et **⌥**, ou changer la région d’un sprite | ✅ | [resize](#redimensionner-en-2d) | `resize` |
| Comparaison | Comparer la scène ouverte avec un commit Git, dans une liste, dans l’arbre et dans la vue 2D ou 3D | ✅ | [compare](#comparer-avec-git) | `compare` + tests unitaires |
| Agent | Laisser un agent local lire la scène, la modifier ou proposer un changement, que l’on voit avant de l’accepter ou de le refuser | ✅ | [agent](agent.md) | `agent` + tests unitaires, `tests/agent_window.py` |
| Projet | Chercher des nœuds dans toutes les scènes, voir l’effet d’une nouvelle valeur, l’écrire partout et tout annuler d’un seul ⌘Z | ✅ | [batch](#nœuds-du-projet) | `batch` + tests unitaires |
| Instances | Instancier une scène en la glissant depuis Fichiers dans la vue 3D ou sur un parent dans l’arbre | ✅ | [instances](#instances) | `instances` + tests unitaires |
| Instances | Déplacer la racine d’une instance et surcharger ses propriétés | ✅ | [instances](#instances) | `instances` + tests unitaires |
| Instances | Créer et ouvrir une scène héritée, surcharger les propriétés et transformations, ajouter des enfants locaux | ✅ | [instances](#instances) | `inherited` + tests unitaires |
| Instances | Modifier les nœuds à l’intérieur d’une instance (enfants modifiables) | ✅ | [editable](#enfants-modifiables) | `editable` + tests unitaires |
| Animation | Panneau Animation, règle, pistes, lecture, aperçu sans effet de bord | ✅ | [animation](#animation) | `animation` |
| Animation | Sélectionner sur plusieurs pistes, glisser, supprimer et insérer des clés | ✅ | [keys](#clés-danimation) | `keys` |
| Animation | Modifier le temps et la valeur d’une clé, champ par champ | ✅ | [values](#valeur-des-clés) | `values` |
| Animation | Ajouter, supprimer, réordonner, activer des pistes, interpolation et boucle | ✅ | [tracks](#pistes-danimation) | `tracks` |
| Animation | Créer, renommer, dupliquer, supprimer une animation, durée, pas et boucle | ✅ | [clips](#gérer-les-animations) | `clips` |
| Animation | Piste pour n’importe quelle propriété animable, avec filtre | ✅ | [tracks](#pistes-danimation) | `tracks` |
| Animation | Nouvel `AnimationPlayer` et sa bibliothèque par défaut | ✅ | [player](#nouveau-lecteur) | `player` |
| Animation | Courbes de Bézier : création, poignées et modes | ✅ | [bezier](#courbes-de-bézier) | `bezier` |
| Animation | Appeler une méthode avec ses arguments, poser des sons, les couper et les entendre | ✅ | [calls](#méthodes-et-sons) | `calls` + tests unitaires |
| Animation | Éditeur graphique des courbes (glisser les poignées) | ✅ | [curves](#éditeur-de-courbes) | `curves` + tests unitaires |
| Projet | Fichiers : créer un dossier, une scène, un script ou un shader ; renommer, déplacer par glisser-déposer, mettre à la corbeille | ✅ | [files](#gérer-les-fichiers) | `files` + tests unitaires |
| Projet | Agir sur plusieurs fichiers (⌘ clic, ⇧ clic), annuler un déplacement avec ⌘Z, grandes vignettes | ✅ | [files](#gérer-les-fichiers) | `files` + tests unitaires |
| Projet | Liens vers un fichier déplacé mis à jour, scripts compris | ✅ | [files](#gérer-les-fichiers) | `files` + tests unitaires |
| Projet | Réglages d’import des textures, modèles, sons, polices et traductions : préréglages, valeur par défaut, annulation, réimportation sans rouvrir la scène | ✅ | [import](#réglages-dimport) | `import` + tests unitaires |
| Projet | Contenu d’un modèle 3D : réglages de chaque nœud, maillage, matériau et animation ; les fichiers que l’import crée arrivent dans le projet | ✅ | [model](#contenu-dun-modèle) | `model` + tests unitaires |
| Débogueur | Points d’arrêt qui suivent leur ligne, pas à pas, pause, pile d’appels, variables et objets du jeu, arrêt sur les erreurs, reprise d’un script enregistré, calcul d’une expression, arbre du jeu modifiable, profileur | ✅ | [debugger](#débogueur) | `debugger` + tests unitaires |
| Projet | Export : préréglages des sept plateformes, recherche, secrets préservés, modèles d’export, export du jeu et du pack | ✅ | [export](#export) | `export` + tests unitaires |
| Projet | Réglages de `project.godot` : catégories, recherche, avancés, valeur par défaut, annulation | ✅ | [project](#réglages-du-projet) | `project` + tests unitaires |
| Projet | Fichiers : favoris partagés avec l’éditeur Godot, tri par nom, type ou date, retour aux endroits déjà vus | ✅ | [file-places](#retrouver-un-fichier) | `file-places` + tests unitaires |
| Projet | Actions du jeu : touches, souris, manette, zone morte, renommer | ✅ | [project](#réglages-du-projet) | `project` |
| Projet | Autoloads : ajouter, ordre, accès par le nom, retirer | ✅ | [project](#réglages-du-projet) | `project` + tests unitaires |
| Historique | Annuler, Rétablir, Enregistrer, conflit si le fichier a changé | ✅ | toutes | tous |
| Fidélité | Le fichier enregistré ne change que sur les lignes modifiées | ✅ | — | tous + Godot relit la scène |

## Détails des démos

### Inspecteur et transformations

Sélection dans l’arbre, saisie de la position, rotation et échelle, changement de disposition, agrandissement d’un panneau, panneau Fichiers, annulation, rétablissement et enregistrement.

![Inspecteur](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/inspector.gif)

### Gizmos

Poignées de déplacement, rotation et échelle. Échap annule un glissement en cours.

![Gizmos](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/gizmos.gif)

### Au pointeur

Raccourcis Workbench : **G**, **R** ou **S**, puis la sélection suit le pointeur. **X**, **Y** ou **Z** garde un axe, des chiffres donnent la valeur exacte. Ici : G X 2, R Z 90, S 2, puis un déplacement annulé au clic droit et un autre validé au clic.

![Au pointeur](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/modal.gif)

### Accrochage

Mêmes règles que Godot : **Y** ou l’aimant active le magnétisme, **⌘** maintenu l’inverse pendant le geste, et **⇧** divise le pas par 10 en déplacement, 3 en rotation et 2 en échelle. **Transformation > Régler le magnétisme…** change les pas. Le test glisse une poignée dans chaque cas, puis règle un pas de 1,5 m.

![Magnétisme](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/snap-keys.gif)

Dans l’interface Workbench, Maj seule suffit aussi, avec un pas de 0,25 unité, 15° ou 10 %.

![Accrochage avec Maj](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/snapping.gif)

### Poser et accrocher

Mêmes gestes que Godot. **Page suivante** descend la sélection sur la première forme de collision sous elle, en une seule annulation. **B** maintenu marque en jaune le sommet le plus proche de la sélection ; glissez-le vers un sommet d’un autre objet, marqué en vert. **⇧** passe aux formes de collision, et un clic droit annule. Les `Path3D` et `Path2D` montrent leur courbe, et leurs points quand ils sont sélectionnés.

![Poser et accrocher](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/placing.gif)

### Poignées dans la vue

Le nœud sélectionné montre sa forme et ses poignées. Glisser un côté d’une boîte garde le côté opposé en place, et **⌥** bouge les deux : la taille et la position s’annulent en un seul **⌘Z**. En 3D, le magnétisme donne des mesures entières.

Pour un tracé ou un polygone, trois outils s’ajoutent à la barre : modifier, ajouter et supprimer des points, plus la fermeture de la courbe. Un clic sur un bord le coupe sans changer le dessin de la courbe, un clic droit supprime un point, **⇧** sort les tangentes d’un point et **⌥** les sépare.

![Poignées en 3D](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/handles-3d.gif)

![Poignées en 2D](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/handles-2d.gif)

### Soleil et environnement d’aperçu

Comme dans Godot, une scène sans lumière reçoit un soleil, et une scène sans environnement reçoit un ciel. Deux boutons les éteignent, un troisième ouvre leurs réglages : hauteur, direction, couleurs, énergie, ombres, lueur, tonalité, occlusion et éclairage global. **Ajouter à la scène** crée les vrais nœuds avec ces réglages, et **⇧** clic ajoute les deux.

![Soleil et environnement d’aperçu](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/daylight.gif)

### Axes globaux

Les poignées suivent les axes du monde sur un nœud tourné.

![Axes globaux](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/global.gif)

### Plans

Les carrés entre les axes déplacent le nœud sur un plan XY, XZ ou YZ.

![Plans](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/planes.gif)

### Sélection

Ajout, retrait, remplacement et effacement de la sélection dans la vue 3D.

![Sélection](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/selection.gif)

### Groupe

Les trois gizmos sur deux nœuds autour d’un pivot partagé.

![Groupe](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/group.gif)

### Verrou et regroupement

**⌘L** verrouille la boîte : un clic dans la vue ne la prend plus. **⌘G** regroupe les enfants de la tour : un clic sur son mur prend la tour entière. Un clic sur le cadenas de l’arbre retire le verrou.

![Verrou et regroupement](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/lock-group.gif)

### Groupes de nœuds

Un groupe se coche pour toute la sélection. Le test en crée un, en renomme un autre dans toute la scène, puis le propose à tout le projet.

![Groupes de nœuds](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/node-groups.gif)

### Historique

La dernière modification est en haut. Un clic sur une ligne annule ou rétablit tout ce qui l’en sépare, étape par étape.

![Historique](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/history.gif)

### Rectangle de sélection

Remplacement, ajout avec Maj et annulation avec Échap.

![Rectangle](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/box.gif)

### Dupliquer

⌘D copie la sélection avec ses sous-arbres. Comme dans Godot, `Lampe` donne `Lampe2`, juste après l’original. L’annulation retire le groupe en une fois.

![Dupliquer](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/duplicate.gif)

### Gestes de tous les jours

**⌘C** puis **⌘V** dans une autre scène : le nœud arrive avec son mesh. **⌘↑** et **⌘↓** changent sa place dans son parent. Ensuite, tout enregistrer, enregistrer sous un autre nom, et ouvrir des fichiers par leur nom.

![Gestes de tous les jours](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/daily.gif)

### Renommer

F2 renomme le nœud. Un nom déjà pris reçoit un numéro. Les chemins relatifs et les connexions de la scène suivent.

![Renommer](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/rename.gif)

### Transformer l’arbre

Le test renomme deux lampes d’un coup, avec l’aperçu des nouveaux noms, puis leur donne un autre type. Il change le type d’une voiture, qui garde son script, l’enregistre dans sa propre scène et donne un nom unique à un nœud. Chaque changement s’annule en une fois.

![Transformer l’arbre](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tree-tools.gif)

### Changer le parent

Glisse un nœud 3D local sur un autre dans l’arbre. Le nœud garde sa transformation globale et reste sélectionné. Ici, `ExtraFloor1` devient un enfant d’`ExtraFloor2`.

![Changer le parent](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/reparent.gif)

### Supprimer

Suppression d’une sélection multiple, de ses enfants et de ses connexions, puis restauration.

![Supprimer](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/delete.gif)

### Créer

Palette **Ajouter 3D**, puis clic dans la vue pour placer un cube.

![Créer](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/create.gif)

### Lumières et caméras

Énergie, ombres et couleur d’une lumière. Projection et champ d’une caméra avec aperçu.

![Lumières et caméras](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/optics.gif)

### Inspecteur générique

Sous les transformations, l’inspecteur liste les propriétés que Godot expose pour le nœud, rangées par classe. La classe du nœud est ouverte, les autres sont repliées. Le test passe l’ombre de `ExtraFloor1` à Désactivée, règle la marge de découpe à 2,5 puis remet l’ombre à sa valeur par défaut. Il modifie ensuite deux variables exportées du script du nœud, `speed` et `mood`. Annulation, rétablissement et enregistrement.

![Inspecteur générique](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/properties.gif)

### Chemins de nœuds et tableaux

Le test saisit un chemin dans une variable du script, puis glisse `Reflection2` depuis l’arbre sur le champ `skeleton` : Godot écrit le chemin relatif. Il agrandit un tableau `Array[Vector3]`, modifie un de ses éléments, change le texte d’un `PackedStringArray`, puis retire un élément. Il glisse `GridMap` sur une variable `Node3D`, et ajoute une clé à un dictionnaire. Il agrandit un `Array[Node3D]` et y glisse `GridMap`, change une valeur d’un tableau rangé dans un tableau, et ajoute la clé `Vector2i(1, 2)` à un `Dictionary[Vector2i, String]`. Annulation, rétablissement et enregistrement. Godot rouvre la scène et la réenregistre à l’identique.

![Chemins de nœuds et tableaux](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/collections.gif)

### Ressources et matériaux

`ExtraFloor1` n’a pas de matériau. **Nouveau** propose les matériaux possibles. Le test crée un `StandardMaterial3D`, qui s’ouvre dans l’inspecteur, le passe en rouge puis règle sa métallicité à 0,5. Annulation, rétablissement et enregistrement.

![Ressources et matériaux](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/resources.gif)

### Fichiers du projet dans l’inspecteur

`coin_material.tres` glisse depuis Fichiers sur **Material Override**, puis **×** vide l’emplacement. Le test crée ensuite un matériau, y dépose la texture `tiles_albedo.webp`, puis l’enregistre dans `stage/floor_material.tres`. Il rend unique un matériau partagé par deux sols. Le matériau enregistré reste ouvert : sa couleur passe au rouge, `tiles_rough.webp` glisse sur sa **Roughness Texture**, et un nouveau matériau se crée dans son **Next Pass**. C’est le fichier `floor_material.tres` qui change, pas la scène. Annulation, rétablissement et enregistrement des deux fichiers. Godot réenregistre la scène et le matériau : chaque fichier est celui qu’il aurait écrit, références externes dans le même ordre.

![Fichiers du projet dans l’inspecteur](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/assets.gif)

### Instances

`coin.tscn` glisse depuis Fichiers jusqu’à la vue 3D et devient l’instance `Coin`. Le test surcharge `input_ray_pickable`, puis remet la valeur de la scène de la pièce : la surcharge disparaît du fichier. Le test dépose aussi la pièce sur `ExtraFloor1` dans l’arbre. Elle devient `Coin2` et garde la transformation de sa scène. Annulation, rétablissement et enregistrement.

Pour partir d’une scène existante, choisir **Nouvelle scène héritée** dans **Fichiers**. L’arbre marque les nœuds hérités. On peut surcharger leurs propriétés et leur transformation, ou ajouter un enfant local sous un nœud hérité. Revenir à la valeur de la scène de base retire la surcharge.

![Instances](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/instances.gif)

### Enfants modifiables

Une pièce instanciée dans le stage passe en **Enfants modifiables**, comme dans Godot. Le test change une valeur de son nœud `Circle` et le masque : le stage reçoit une section de surcharge avec l’index et l’identifiant que Godot écrit. Remettre les valeurs de la pièce retire la section. Le test déplace aussi `Circle` puis le ramène à sa place : la transformation, calculée par Godot par rapport à la pièce, disparaît de la même façon. Annulation, rétablissement et enregistrement. Godot rouvre la scène et la réenregistre ligne pour ligne.

![Enfants modifiables](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/editable.gif)

### Plusieurs scènes

Avec une modification non enregistrée dans `stage.tscn`, le test ouvre `coin.tscn` dans un onglet, y masque un nœud et l’enregistre. Il revient au stage, qui retrouve sa sélection, sa modification et son historique, puis ferme la pièce modifiée en deux clics. Entre-temps, l’onglet de la pièce modifie `coin_material.tres` sans l’enregistrer : le stage montre cette version, mais ne peut pas modifier le fichier tant que l’autre onglet ne l’a pas enregistré. Fermer la pièce sans enregistrer rend au fichier sa version enregistrée. Le test démarre avec une session où la pièce était déjà ouverte : son onglet revient. À la fin, il rouvre la pièce, revient au stage et glisse l’onglet de la pièce sur `ExtraFloor1` dans l’arbre, ce qui l’instancie.

![Plusieurs scènes](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tabs.gif)

### Plusieurs vues

Le test clique deux fois sur **1 vue** dans l’en-tête de la vue 3D : la scène s’affiche dans deux vues, perspective et dessus, puis dans quatre, avec la face et la droite. Il clique dans la vue de dessus, qui devient active, y sélectionne `ExtraFloor1` vérifie que les trois autres vues montrent aussi le gizmo, puis le déplace sur X avec la poignée rouge. Seule l’origine X du nœud change. La vue de dessus regarde ensuite par une caméra de la scène, et la garde quand la vue en perspective redevient active. Il revient à une vue et enregistre.

![Plusieurs vues](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/views.gif)

### Calques

Les calques de collision, de rendu, de navigation et d’évitement sont des cases numérotées, comme dans Godot. Un clic change une case, glisser donne le même état aux suivantes en une seule annulation, et **⌘** clic garde un calque seul, puis tous les autres. Un clic droit nomme le calque dans `project.godot`. Le bouton à droite liste les calques nommés et mène à leurs réglages.

![Calques en grille](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/layer-names.gif)

### Tourner la vue

Le menu porte le nom de la vue active : **Perspective**, **Dessus**, **Face**… Le test choisit les six côtés et relit à chaque fois où regarde la caméra de Godot. Glisser avec le bouton droit repart de ce côté, en perspective. En **Orthogonale**, la projection reste la même quand la vue tourne. **O** ramène l’origine du monde au centre.

![Menu Perspective](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/view-menu.gif)

### Grille et axes

Le test masque la grille avec **#**, puis les axes avec le menu **Affichage**, et compare les pixels de Godot avant et après : au moins 95 % de ceux qui changent sont sur une ligne de la grille ou sur un axe. Il recommence dans quatre vues, chacune avec sa grille. Une vue qui regarde par une caméra de la scène ne change pas. Enfin, il arrête Godot : le nouvel aperçu garde la grille masquée.

![Grille et axes](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/grid.gif)

### Un petit niveau

Le scénario de fin de L2 : un cube créé depuis la palette, un matériau rouge, une pièce glissée depuis Fichiers, une surcharge et un placement au clavier, puis l’enregistrement. Godot rouvre le niveau et le réenregistre : le fichier est celui qu’il aurait écrit, dans le même ordre. Ce test a trouvé deux écarts, corrigés : un nœud créé écrivait `position` au lieu de `transform`, et un nouveau matériau n’était pas rangé à la place que Godot lui donne.

![Un petit niveau](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/level.gif)

### Animation

Choix de l’animation `walk`, déplacement de la tête de lecture, lecture, pause et arrêt. La pose d’origine revient exactement.

![Animation](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/animation.gif)

### Clés d’animation

Suppression d’une clé, glissement d’une autre d’un pas, insertion à la tête de lecture, glissement de deux clés sur deux pistes, puis annulation, rétablissement et enregistrement. Seules les lignes des clés de ces deux pistes changent dans le fichier.

![Clés](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/keys.gif)

### Valeur des clés

Une clé sélectionnée affiche son temps et sa valeur. Le test change Y en 0,75, déplace la clé à 0,05 s, puis annule, rétablit et enregistre.

![Valeur des clés](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/values.gif)

### Pistes d’animation

Ajout d’une piste de position pour `RayFloor`, première clé, interpolation Proche, déplacement vers le haut, suppression d’une autre piste, puis annulation et rétablissement. Ensuite, piste `target_position` choisie avec le filtre `target pos`, première clé et enregistrement.

![Pistes](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tracks.gif)

### Gérer les animations

Création de `saut`, durée de 0,5 s, boucle, renommage en `bond`, copie de `walk` en `marche`, suppression de `idle`, puis annulation, rétablissement et enregistrement.

![Animations](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/clips.gif)

### Méthodes et sons

Le test ajoute une piste de méthode au héros, choisit `hop` dans la liste et tape ses arguments : un texte illisible et un argument de trop sont refusés. Il ajoute une piste de son, choisit un fichier, coupe son début, puis en glisse un autre depuis **Fichiers** à l’instant voulu. Il lit l’animation : chaque son part à son heure. Il la duplique enfin avec ses sons, et Godot la joue dans une vraie partie.

![Méthodes et sons](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/calls.gif)

### Nouveau lecteur

Ajout d’un AnimationPlayer dans une scène qui n’en a pas, puis de sa première animation avec la bibliothèque par défaut. Annulation, rétablissement et enregistrement.

![Nouveau lecteur](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/player.gif)

### Courbes de Bézier

Courbe sur `target_position:y` de `RayFloor`, première clé, poignée de sortie allongée, mode Miroir puis hauteur de la poignée. Godot recalcule la poignée d’entrée. Annulation, rétablissement et enregistrement.

![Courbes de Bézier](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/bezier.gif)

### Éditeur de courbes

**Courbes** remplace les pistes par le tracé des courbes de Bézier, sur le même axe de temps que la règle. Le test pose deux clés, glisse la seconde d’un pas vers la droite et vers le haut, passe la clé en mode Miroir puis glisse sa poignée d’entrée. Godot fait suivre la poignée de sortie. Échap annule un glissement en cours. Annulation, rétablissement et enregistrement.

![Éditeur de courbes](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/curves.gif)

### Scripts

Le test attache un script à `ExtraFloor1`, ouvre celui de la racine de la scène, tape une ligne `print(…)` après `func _ready() -> void:` et l’enregistre. Le panneau Script prend la place de la vue 3D, en onglet, comme l’écran Script de Godot. Godot relit ensuite les deux scripts sans erreur. Dans le nouveau script, une ligne fausse prend l’erreur de Godot, trouvée par gdanalyzer, puis une ligne est formatée par gdtidy avec **⌥⇧F**.

![Scripts](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/script.gif)

### Plusieurs scripts

Le test cherche un nom dans tous les scripts, ouvre un résultat à sa ligne, puis remplace le nom partout : le script fermé est écrit, le script ouvert attend un enregistrement. **Annuler le remplacement** remet les deux comme avant. Il ouvre ensuite trois scripts en onglets, en modifie deux, les enregistre et les ferme. Puis il complète un chemin après `$` dans le script d’une scène fermée, puis dans celui de la scène ouverte, et le nom d’une action. Il renomme ensuite la lumière de la scène en « Grand soleil » : `stage.gd` s’ouvre avec ses deux chemins changés, suit l’annulation, et s’enregistre avec la scène. Il place enfin cette lumière sous `ExtraFloor1` : les deux chemins suivent de la même façon, et Godot les retrouve.

![Plusieurs scripts](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/scripts.gif)

### Suivre un nœud dans les autres scènes

Une pièce est instanciée dans une scène ouverte dans un autre onglet, et une troisième scène, fermée, en hérite. Le test renomme son `Body` en `Corps` et enregistre : le script, les nœuds ajoutés dessous, les chemins et les connexions des deux autres scènes suivent, et Godot retrouve tout. Il annule et enregistre : chaque fichier redevient identique. Puis il coupe la lampe et la colle dans `Group` : tout suit encore, mais pas après un second collage, qui est une copie.

![Suivre un nœud](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/follow.gif)

### Nouvelles classes

Le test écrit deux scripts comme le ferait un autre programme : une classe `Plateforme` et un script qui en hérite. Il attache ce script à un nœud pas encore enregistré, et l’inspecteur montre les variables des deux. Il enregistre ensuite une classe `Tapis` dans Workbench, déplace le script de `Plateforme`, annule, puis supprime une classe. Le nœud et la sélection restent à chaque fois. Godot établit enfin sa propre liste des classes : c’est la même.

![Nouvelle classe](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/new-class.gif)

Le test ajoute aussi une variable `@export` à un script dans Workbench, puis une autre à un second script par un autre programme. L’inspecteur montre chacune dès l’enregistrement, et le nœud non enregistré reste là.

![Nouvelle variable exportée](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/new-export.gif)

### Shaders

Le test ouvre une scène où une boîte utilise `shader/tint.gdshader`, un shader rouge sans éclairage, et lit la couleur au centre de la vue. Il ouvre le shader dans le panneau Script et tape une erreur : Godot la trouve sur la bonne ligne, avec son message, sans que la boîte change. Il corrige la ligne en bleu : la vue reste rouge tant que rien n’est enregistré, puis passe au bleu dès **⌘S**. Il enregistre ensuite une erreur volontaire, qui arrive dans Sortie, puis l’annule et enregistre de nouveau. `platformer.sh` vérifie qu’une seule ligne du shader a changé, que la scène n’a pas changé, et que Godot charge la scène sans erreur.

![Shaders](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/shader.gif)

### Aperçus des ressources

Le test ouvre une scène où une sphère a un matériau rouge. L’inspecteur reçoit l’image du matériau, une sphère rouge, et celle du mesh. Dans le dossier `preview` de Fichiers, une texture verte et un matériau bleu ont leur image, la scène n’en a pas. Le test passe ensuite le matériau au bleu : son image devient bleue, puis redevient rouge après l’annulation. Le test lit les couleurs dans les PNG que Godot envoie.

![Aperçus des ressources](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/previews.gif)

### Éditeur de scripts de l’interface Godot

Le test ouvre un script depuis les fichiers, va à une méthode par sa liste et la filtre. Il commente et duplique des lignes par le menu puis au clavier, crée une région et la replie, replie tout, puis cherche un mot caché : son bloc s’ouvre. Il pose deux points d’arrêt et passe de l’un à l’autre, ouvre la liste des avertissements, revient au script précédent et avance de nouveau. Il glisse enfin un fichier dans la liste, le ferme et le rouvre.

![Éditeur de scripts de l’interface Godot](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/script-godot.gif)

### Éditer en 2D

Le test clique dans un triangle, puis à côté de lui dans sa boîte : c’est le carré derrière qui est choisi. Il prend trois nœuds dans un cadre et les déplace d’un geste, d’abord au pixel, puis le long de la grille, puis avec un pas de 20 tapé dans les réglages. Il approche ensuite un carré du bord d’un autre : une ligne rouge montre où il s’aligne, et **⌘** l’en empêche. Il tourne enfin deux nœuds de 45° et les agrandit de moitié. Chaque geste s’annule en une fois.

![Éditer en 2D](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/canvas-edit.gif)

### Redimensionner en 2D

Le test tire un sprite par un côté, puis par un coin avec **⇧** pour garder ses proportions, puis avec **⌥** pour garder son centre. Il fait de même avec un sprite tourné et un `ColorRect`. Il active enfin le bouton de région : le côté tiré montre une plus grande partie de l’image, sans l’étirer.

![Redimensionner en 2D](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/resize-2d.gif)

### Éditeur de shader

Le test ouvre **Éditeur de shader** depuis la barre du bas de l’interface Godot, puis un shader depuis les fichiers : la vue 3D reste affichée. Il passe la couleur au bleu, enregistre, et lit le bleu au centre de la vue. Il ouvre ensuite un script dans la zone centrale et passe de l’un à l’autre : chacun garde son texte, son annulation et sa barre Chercher. Puis il se sert des menus et des raccourcis de Godot : commenter, dupliquer, déplacer et supprimer une ligne, convertir l’indentation, replier un bloc, poser un signet. Il change le zoom, fait défiler un long texte avec la minicarte, filtre la liste, enregistre une copie, ferme et rouvre un shader. Dans l’interface Workbench, le shader rejoint les onglets de **Script**, sauf si le panneau est ouvert.

![Éditeur de shader](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/shader-bottom.gif)

### Bus audio

Le test ouvre **Audio** depuis la barre du bas de l’interface Godot. Il ajoute deux bus, les nomme, envoie l’un vers l’autre et renomme la destination : l’envoi suit. Il glisse un volume, puis le tape. Il ajoute deux effets, change un réglage dans l’inspecteur, les glisse dans la liste et sur l’autre bus, en éteint un et glisse un bus à la fin. Un son joué par l’aperçu fait monter le vumètre de son bus seul, qui redescend ensuite. **⌘D** et **⌘⌫** dupliquent et suppriment un bus. **⌘Z** ramène le fichier de départ, au caractère près, et **⌘⇧Z** refait tout. Un nom changé par un autre programme apparaît à la réouverture du panneau. La disposition s’enregistre sous un autre nom, puis celle du projet revient. Enfin, Godot ouvre le projet, retrouve ces bus et réenregistre le même fichier.

![Bus audio](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/audio-buses.gif)

### Paramètres de shader, dégradés et courbes

Le test ouvre une scène avec trois boîtes. Sur la première, il passe la couleur du shader au bleu : l’image du matériau devient bleue, et l’annulation rend le fichier d’origine. Il change une composante d’un `Vector4`, ouvre le shader avec le bouton de l’inspecteur, y ajoute une variable `uniform` et enregistre : le nouveau paramètre apparaît dans l’inspecteur et prend une valeur. Sur la deuxième, **Nouveau shader…** crée `plain.gdshader` et l’ouvre. Sur la troisième, il crée une `GradientTexture1D` et son `Gradient`, ajoute un point en glissant, tape sa position et sa couleur, annule un glissement avec Échap, retire un point au clic droit puis le rétablit. Il finit par une `CurveTexture` : préréglage linéaire, nouveau point, valeurs tapées et valeur maximale. Godot rouvre la scène, vérifie les valeurs et la réenregistre : le fichier est celui qu’il aurait écrit, dans le même ordre.

![Paramètres de shader, dégradés et courbes](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/materials.gif)

### Nombres, couleurs et valeurs par défaut

Le test glisse un paramètre de shader borné, puis un nombre sans bornes, et tape une valeur trop grande : elle est ramenée au maximum. Les flèches remettent les valeurs par défaut, et la scène redevient celle d’origine. Il ouvre ensuite le sélecteur de couleur et glisse la teinte vers le bleu : la boîte devient bleue avant même de lâcher le bouton, et Échap lui rend son rouge. Il choisit une teinte, une nuance et une transparence, puis fait glisser un point de dégradé que la boîte suit aussi. Il finit par une variable et un tableau d’un script, remis à leurs valeurs par défaut puis annulés. Enfin, il tape `(1+2)*2` dans un nombre et `90/2` dans un angle : le champ montre 45°, le fichier garde des radians. Une clé d’animation d’une rotation se modifie aussi en degrés.

![Nombres, couleurs et valeurs par défaut](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/sliders.gif)

### TileMap et GridMap

Le test pose une tuile, peint un trait rapide sans trou, l’annule et le rétablit. Il remplit un rectangle, change toutes ses tuiles d’un clic, en gomme deux dans le trait, puis pose un motif de quatre tuiles et un motif tourné. Il prend une tuile dans la vue et abandonne un trait avec Échap. Il ouvre ensuite une `GridMap`, pose un mesh, le même tourné d’un quart de tour, puis un rectangle à l’étage du dessus.

![TileMap et GridMap](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/cells.gif)

### Sélection de tuiles

Le test trace une ligne, puis une autre avec **⇧**. Il choisit des cellules, en ajoute et en retire, puis déplace la sélection et l’annule. Il coupe les cellules, les colle, passe à la couche suivante et les y colle encore.

![Sélection de tuiles](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tile-selection.gif)

### TileSet

Le test crée un `TileSet` et y glisse une image depuis **Fichiers** : ses tuiles se créent, sans les cases vides. Il ajoute une couche de collision et une donnée nommée, puis peint un terrain sur deux tuiles d’un seul geste. Il donne une collision à deux tuiles, déplace un point et en retire un autre. Il ajoute une version en miroir et remplace quatre tuiles par une grande. Il ouvre ensuite une autre scène et pose un terrain d’herbe : les bords se dessinent seuls, même autour d’un trou.

![TileSet](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/tileset.gif)

### SpriteFrames

Le test crée un `SpriteFrames`, puis y glisse une planche avec **⌘** : une fenêtre devine ses cases, et un glissement en prend six. Il joue l’animation, qui se voit aussi dans la vue. Il ajoute une seconde animation avec une image et deux cases, prises de droite à gauche, change leur ordre et une durée, puis renomme la première : le nœud suit.

![SpriteFrames](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/sprite-frames.gif)

### Région d’une texture

Le test trace une région sur l’image d’un sprite, déplace son coin, l’annule et tape une largeur. Il prend ensuite un dessin d’un clic, avec son contour exact. Sur un `NinePatchRect`, il suit une grille et déplace une marge.

![Région d’une texture](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/texture-region.gif)

### Particules 2D

Le test donne un matériau à des particules, qui se mettent à tomber dans la vue, et calcule leur zone visible. Il glisse ensuite une image : les particules partent du bord du dessin, vers l’extérieur, avec ses couleurs.

![Particules 2D](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/particles-2d.gif)

### Comparer avec Git

Le test compare une cour avec son dernier commit : une tour déplacée et tournée, une caisse renommée, une lampe plus forte, une marche ajoutée et un mur supprimé. L’ancienne place se dessine en rouge dans la vue. Il modifie la lampe, annule, puis choisit un commit plus ancien qui utilisait une scène supprimée depuis. Il ouvre enfin une scène 2D modifiée depuis la liste.

![Comparer avec Git](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/compare.gif)

### Nœuds du projet

Le test cherche les personnages de quatre scènes avec leur masque de collision, valeurs par défaut et valeurs héritées comprises. Il essaie une nouvelle valeur, une valeur refusée, puis l’écrit partout. Un seul ⌘Z remet les quatre scènes, et ⇧⌘Z la rétablit. Il multiplie ensuite par 1,5 la vitesse des nœuds d’une classe du projet, sauf celle des instances qui la prennent de leur scène.

![Nœuds du projet](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/batch.gif)

### Ouvrir et créer un projet

Le test cherche un projet dans la liste, essaie d’en créer un dans un dossier qui contient déjà des fichiers, puis choisit un autre nom, le rendu Compatibilité et une scène 2D. L’éditeur s’ouvre ensuite sur cette scène.

![Ouvrir et créer un projet](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/start.gif)

### Suivre les changements extérieurs

![Suivre les changements extérieurs](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/external.gif)

Un autre programme modifie une scène instanciée, un script et ajoute une image : tout est repris sans question. Il modifie ensuite des scènes ouvertes : la boîte propose de recharger, d’ignorer ou d’annuler.

### Survivre à un plantage

![Survivre à un plantage](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/crash.gif)

Workbench vient de s’arrêter avec deux scènes et un script non enregistrés. À l’ouverture suivante, un bandeau propose de les récupérer. Le test les reprend, annule, rétablit, puis enregistre.

### Réglages du projet

Le test cherche la gravité, la change, annule et rétablit. Il passe la fenêtre en plein écran, remet l’anticrénelage à sa valeur par défaut et choisit une autre scène principale. Il crée ensuite une action, lui donne la touche K, F5, un clic et une gâchette de manette, retire le clic, règle la zone morte et renomme l’action. Il finit par deux autoloads : un nom déjà pris est refusé, puis le second passe devant le premier.

![Réglages du projet](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/project.gif)

### Gérer les fichiers

Le test crée un dossier, y glisse le dossier des pièces, renomme une texture puis la scène ouverte : la vue 3D et la sélection ne bougent pas. Il crée un script, annule sa suppression, puis le met à la corbeille. Il crée une nouvelle scène 2D, ouverte dans un onglet. Avec les grandes vignettes, il choisit enfin deux fichiers avec **⇧** et **⌘**, les glisse vers le dossier parent, annule, rétablit et annule encore, puis met deux autres fichiers à la corbeille d’un coup.

![Gérer les fichiers](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/files.gif)

### Retrouver un fichier

Le test met le dossier `coin` en favori par son menu, puis y glisse un script trouvé avec le filtre, et le retire. Il visite trois dossiers, revient deux fois en arrière puis avance avec les flèches, et trie par nom décroissant, puis par type. Il retrouve enfin le même favori dans l’interface Workbench.

![Retrouver un fichier](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/file-places.gif)

### Réglages d’import

Le test compresse la texture du sol pour la carte graphique et la limite à 48 pixels, annule, rétablit, puis réimporte : le sol change dans la vue 3D. Il passe un son en mono à 22 050 Hz et double la taille d’un modèle ; chaque fichier garde ses propres modifications. Une image abîmée est refusée sans toucher au projet, et une image ajoutée entre-temps est importée.

![Réglages d’import](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/import.gif)

### Contenu d’un modèle

Le test ouvre le contenu d’un modèle. Il donne une boîte de collision au corps et un fichier à son maillage, remplace un matériau par celui d’un autre fichier, fait repartir une animation en sens inverse et découpe une autre. Il annule et rétablit : le panneau revient à l’élément concerné. Après la réimportation, le modèle change dans la vue 3D et le fichier du maillage apparaît dans **Fichiers**.

![Contenu d’un modèle](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/model.gif)

### Débogueur

Le test clique à gauche d’une ligne, lance le jeu avec F5, et le jeu s’arrête sur cette ligne. Il entre dans la fonction appelée, regarde la fonction appelante, ressort, puis ouvre un dictionnaire et un nœud dans les variables. Il change les points d’arrêt pendant l’arrêt, met le jeu en pause, puis enregistre un script modifié : le jeu en cours l’utilise. Une expression se calcule pendant l’arrêt. Il ouvre ensuite l’arbre du jeu en cours et y change des valeurs, puis mesure des images avec le profileur. Enfin, une erreur du script arrête le jeu sur sa ligne.

![Débogueur](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/debugger.gif)

### Export

Le test ajoute un préréglage Linux. Il refuse des modèles d’export d’une autre version de Godot, puis installe les bons. Il renomme le préréglage, annule, rétablit, choisit une seule scène à exporter, et cherche des options. Il copie et supprime des préréglages dont les secrets suivent. Il exporte le jeu, puis le pack seul, et montre la Sortie quand Godot refuse un export.

![Export](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/export.gif)

### Comparaison avec Godot

La même scène, `stage.tscn`, avec `ExtraFloor1` sélectionné. En haut, l’éditeur Godot 4.8 ; en bas, GDSuite Workbench avec l’interface Godot, dans une fenêtre de la même taille. Le fond, les panneaux et les champs ont exactement les mêmes couleurs, vérifiées à l’image des deux côtés.

![L’éditeur Godot 4.8](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/godot-editor.png)

![GDSuite Workbench, interface Godot](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/profile-godot.png)

Les panneaux, les lignes des arbres et les sections de l’inspecteur ont les tailles de Godot. Différences qui restent : la barre d’outils de la vue a moins de boutons et la vue n’a pas de boussole. La liste complète est dans les [limites](limites.md#interface-godot).

Le test filtre les nœuds, replie une branche, cache puis montre un nœud, ouvre les signaux et les panneaux du bas, passe à Script puis revient à la vue 3D, ouvre une scène depuis l’arbre des fichiers, la ferme et la rouvre. Il ouvre enfin les outils du menu Workbench.

![Interface Godot](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/interface.gif)

La démo suivante passe de l’interface Godot à l’interface Workbench :

![Les deux interfaces](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/profiles.gif)

### Zones, Duo, Documents, Linear et Autour de l’objet

**Zones** : le nom en haut à gauche d’une zone choisit son éditeur. Le test change les propriétés en fichiers, ouvre un script, va à une fonction par le chemin, ouvre `project.godot` et un `.md` au même endroit, puis divise, échange et ferme des zones.

![Zones](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-zones.gif)

**Duo** : la vue et le code. **⌘E** passe de l’un à l’autre, et l’arbre, les fichiers ou l’inspecteur viennent sur demande.

![Duo](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-duo.gif)

**Documents** : les scènes et les fichiers sont des onglets de la même rangée, et deux se placent côte à côte.

![Documents](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-documents.gif)

**Linear** : l’arbre et les fichiers forment une barre latérale posée sur la fenêtre. Les onglets et l’inspecteur sont des cartes.

![Linear](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-linear.gif)

**Autour de l’objet** : le nœud choisi montre ses propriétés, son code, ses signaux et ses animations.

![Autour de l’objet](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-object.gif)

Le menu dessine chaque préréglage et replie leurs parties sous **Personnaliser**. Le test mélange ensuite des dispositions avec le style et les couleurs d’autres préréglages, puis montre un préréglage enregistré :

![Mélanges](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/preset-looks.gif)

La taille du texte et la densité changent toutes les lignes :

![Taille du texte et densité](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/text-size.gif)

Avec **Vos couleurs**, le test choisit un accent et un fond. Les autres couleurs se calculent et restent lisibles :

![Vos couleurs](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/own-colors.gif)

## Panneaux

Le test glisse un panneau par son onglet : la place qu’il prendra s’allume, sur un côté d’un autre panneau ou au bord de la fenêtre. Il ferme ensuite un côté en glissant son bord, et le rouvre d’un clic.

![Panneaux](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/docking-godot.gif)

La même chose dans l’interface Workbench :

![Panneaux, interface Workbench](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/docking-workbench.gif)

## Nouvelle scène

**⌘N** ouvre une scène vide, et l’arbre propose sa racine : 2D, 3D, interface ou un autre nœud. **⌘A** ouvre **Créer un nouveau Node**, avec la recherche, les favoris, les récents et la description de chaque classe. Le fichier n’existe qu’à l’enregistrement.

![Nouvelle scène](https://github.com/q-rault/gdsuite/releases/download/workbench-demos/new-scene.gif)

## Refaire les démos

```sh
./tests/demos.sh /chemin/vers/godot-demo-projects/3d/platformer
./tests/demos.sh /chemin/vers/godot-demo-projects/3d/platformer keys animation
```

Le script compile une variante `demo` de l’éditeur et lance chaque test dans une fenêtre de 1 240 × 760 points. Il écrit un GIF par test réussi dans `docs/demos`. Un test qui échoue ne laisse pas de GIF et le script le signale à la fin.
