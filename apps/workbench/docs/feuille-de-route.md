# Feuille de route

Le but est un éditeur open source pour les projets Godot, pensé pour la performance dès le départ et 100 % compatible avec le moteur Godot. Les références sont la liberté d’organisation de GDStudio et l’ergonomie de Blender. On reprend des idées, jamais leur code.

L’interface est écrite en Rust avec GPUI. Le rendu et le chargement des scènes passent par Godot 4.8 officiel, sans modification, dans un processus séparé. Un « contrat moteur » de messages relie les deux. Plus tard, des briques du moteur pourront être réécrites en Rust derrière ce même contrat, en les validant par des tests de parité, comme gdanalyzer l’a fait pour l’analyse de GDScript.

Chaque étape doit livrer une version utilisable. La [liste des fonctionnalités](fonctionnalites.md) montre l’état détaillé, avec une démo par fonction.

## Étapes

| Étape | Contenu | État |
| --- | --- | :---: |
| **L0 · Preuves** | Affichage de la vue 3D de Godot dans une fenêtre Rust, aussi fluide que dans Godot. Les 397 scènes texte de 149 projets sont relues et réécrites à l’octet près. Cinq éditions qui donnent le même fichier que l’éditeur Godot. | ✅ |
| **L1 · Explorer** | Ouvrir une scène 3D, arbre, vue 3D, sélection, inspecteur, fichiers du projet, sortie, dispositions libres. | ✅ |
| **L2 · Éditer les scènes** | Transformations, gizmos, structure de la scène, propriétés, animation, historique et enregistrement fidèle. | ✅ |
| **U1 · Menus, thèmes et ergonomie** | Une liste unique de commandes pour les menus, la recherche de commandes, le clic droit et les raccourcis. Un thème lu comme une donnée. Des profils thème + disposition + raccourcis : « Godot », fidèle à l’éditeur Godot, et « Workbench », inspiré de l’ergonomie de Blender. | ✅ |
| **L3 · Code, signaux et tests** | Éditeur de scripts avec GDSuite (diagnostics, formatage, navigation), connexions de signaux, lancement du jeu et des tests. | ✅ |
| **L4 · Éditeurs spécialisés** | Scènes 2D et interfaces, matériaux et shaders, TileMap et GridMap, ressources. | ✅ |
| **L5 · Autonomie** | Débogueur, réglages d’import, export, gestion du projet. L’éditeur Godot n’est plus nécessaire au quotidien. | ✅ |
| **L6 · Moteur Rust** | Remplacer des briques du moteur une à une derrière le contrat, chacune validée par des tests de parité avec Godot. | ⬜ |

## L2 en détail

Fait :

- Transformations dans l’inspecteur et avec les gizmos, accrochage, axes globaux, plans, sélection multiple et rectangle.
- Dupliquer, renommer, supprimer, créer et placer des nœuds. Changer leur parent par glisser-déposer en gardant leur transformation globale.
- Visibilité, lumières et caméras.
- Panneau Animation avec aperçu sans effet de bord, puis édition des clés : sélectionner, glisser, supprimer, insérer, sur une ou plusieurs pistes, et modifier le temps et la valeur d’une clé. Ajout, suppression, ordre, activation et interpolation des pistes. Création, renommage, copie et suppression des animations, avec leur durée, leur pas et leur boucle. Pistes pour n’importe quelle propriété, nouvel `AnimationPlayer`, courbes de Bézier avec leurs poignées, et un éditeur graphique des courbes où l’on glisse les clés et les poignées.
- Inspecteur générique : toutes les propriétés simples exposées par Godot (booléens, nombres, textes, listes, vecteurs, couleurs), rangées par classe, les variables exportées des scripts, les chemins de nœuds et les variables typées par un nœud (à saisir ou en glissant un nœud de l’arbre), les tableaux, y compris de nœuds et imbriqués, les dictionnaires avec des clés de tout type, les ressources intégrées à la scène, comme un matériau que l’on crée puis modifie dans l’inspecteur, et les fichiers du projet, comme une texture glissée depuis Fichiers.
- Ressources et matériaux : vider un emplacement, rendre unique, enregistrer une ressource intégrée dans un fichier `.tres`, puis ouvrir ce fichier dans l’inspecteur pour le modifier, y déposer un fichier ou y créer une ressource. Un `.tres` partagé par plusieurs onglets montre partout la même version.
- Instancier une scène en la glissant depuis Fichiers dans la vue 3D ou sur un parent dans l’arbre, déplacer la racine d’une instance et surcharger ses propriétés, rendre ses enfants modifiables et les surcharger aussi. Créer une scène héritée depuis Fichiers, l’ouvrir, surcharger ses nœuds hérités et leur ajouter des enfants.
- Plusieurs scènes en onglets dans la même fenêtre, chacune avec sa sélection, son historique, son enregistrement et sa caméra. Les onglets reviennent au lancement suivant, et un onglet se glisse dans la vue 3D ou l’arbre pour instancier sa scène.
- Une, deux ou quatre vues de la scène, comme les vues de Godot : perspective, dessus, face et droite. Le gizmo apparaît dans toutes les vues et se saisit dans la vue cliquée. Chaque vue peut regarder par une caméra de la scène. La rotation et le zoom agissent sous le pointeur.
- Annuler, rétablir et enregistrer, avec un fichier qui ne change que sur les lignes concernées.

L2 est close. Son critère de fin est testé : le mode `level` monte un niveau 3D simple dans GDSuite Workbench, l’enregistre, et Godot le rouvre puis le réenregistre sans aucune différence, ordre des lignes compris. U1 est close à son tour. L3 est terminée. Workbench permet de modifier les scripts et les signaux, puis de lancer le jeu et ses tests depuis le menu **Jeu**.

## U1 en détail

U1 vient avant L3, car l’éditeur de scripts ajoutera beaucoup de commandes et d’interface. Elle se fait en cinq parties, chacune testée :

1. ✅ **Liste unique des commandes** : chaque action a un nom, un menu et ses raccourcis. La barre de menus (Scène, Édition, Vue, Fenêtre) et les raccourcis en sont tirés, et ne peuvent donc pas diverger. Un raccourci ne vole jamais une touche à un champ en cours de saisie.
2. ✅ **Thème lu comme une donnée** : chaque couleur de l’interface est un rôle (fond, panneau, contrôle, texte, accent, axes…) rempli par le thème choisi dans le menu Fenêtre et gardé d’un lancement à l’autre. Deux thèmes : « Workbench » et « Godot », dont les couleurs ont été lues dans l’éditeur Godot 4.8 lui-même (style Modern, préréglage par défaut). Les tailles de police et les espacements suivront avec les profils.
3. ✅ **Recherche de commandes** et menus au clic droit, tirés de la même liste. **F3**, comme dans Blender, ou **⌘⇧P** ouvre la recherche dans la barre du haut, sans accents ni majuscules à respecter, avec le raccourci de chaque commande. Un clic droit sur un nœud de l’arbre ouvre son menu, qui reste dans le panneau. Les autres panneaux auront le leur quand ils auront des commandes à proposer.
4. ✅ **Profils** thème + disposition + raccourcis, réglables séparément, appelés **interfaces** depuis que l’[interface Godot](../README.md#interface-godot) reprend aussi les panneaux de Godot. Fait : le menu Fenêtre choisit le **Profil Godot** (thème Godot, disposition Godot 4.8, raccourcis Godot : ⌘A, ⌘D, W/E/R, ⌘⇧P) ou le **Profil Workbench** (thème Workbench, disposition Focus 3D, raccourcis inspirés de Blender : ⇧A, ⇧D, X, F3), puis chaque partie se change seule. Menus, recherche, clic droit et barre d’état affichent les raccourcis choisis. Avec les raccourcis Workbench, **G**, **R** et **S** déplacent, tournent et mettent à l’échelle au pointeur, comme dans Blender, avec **X**, **Y** ou **Z** pour un axe et une valeur tapée pendant le geste. Les en-têtes de panneau ont leurs menus, comme dans Blender : **Vue**, **Ajouter** et **Objet** dans la vue 3D, **Nœud** dans l’arbre. Le menu s’ouvre en bande sous l’en-tête, car la vue 3D cacherait un menu flottant.
5. ✅ **Comparaison** : le mode `profiles` choisit chaque profil par le menu et compte les couleurs de la fenêtre à l’image : celles du thème choisi, et rien de l’autre. `tests/godot_shot.sh` prend une capture de l’éditeur Godot 4.8 sur la même scène et vérifie que son fond et ses panneaux ont les couleurs du thème Godot. Les deux captures sont côte à côte dans la [liste des fonctionnalités](fonctionnalites.md#comparaison-avec-godot).

Critère de fin : chaque action est accessible par un menu, par la recherche et par un raccourci, et un test change de profil puis vérifie les couleurs à l’image.

## L3 en détail

L3 doit permettre de finir un petit jeu sans ouvrir Godot. Elle se fait en cinq parties, chacune testée :

1. ✅ **Éditeur de scripts** : un panneau Script s’ouvre en onglet à côté de la vue 3D, comme l’écran Script de Godot. Un double-clic sur un `.gd` dans Fichiers ou **Ouvrir le script** sur un nœud l’ouvre. Coloration par gdsyntax aux couleurs de l’éditeur Godot, numéros de ligne, curseur, sélection, copier-coller, annulation propre au script, indentation automatique, **⌘S** enregistre. **Attacher un script** crée un `.gd` pour un nœud. Test : le mode `script` attache un script, en modifie un autre, l’enregistre, et Godot relit les deux sans erreur et charge la scène avec le nouveau script. Reste pour plus tard : plusieurs scripts ouverts, le défilement horizontal, les touches mortes et la police JetBrains Mono.
2. ✅ **GDSuite dans l’éditeur** : les erreurs et avertissements de Godot, trouvés par gdanalyzer pendant la frappe avec les réglages du projet, soulignés dans le texte, résumés dans la barre sous le script et écrits dans la Sortie à l’enregistrement ; **Formater le script** (**⌥⇧F**) avec gdtidy, en une étape d’annulation. Test : une erreur tapée apparaît à la bonne ligne, disparaît une fois corrigée, et le formatage donne le texte de gdtidy. Reste pour plus tard : les règles de style de `gdtidy lint`.
3. ✅ **Navigation** : chercher et remplacer dans le script (**⌘F**, **⌥⌘F**), aller à une ligne (**⌘L**), aller à une fonction (**⌃⌘J**), aller à la définition (**⌘clic**, même dans un autre script) et revenir (**⌃⌘←**) ; complétion des noms pendant la frappe, après un point avec les membres du type que trouve gdanalyzer.
4. ✅ **Signaux** : depuis l’inspecteur, afficher les signaux du nœud et de son script, choisir un nœud cible, puis connecter à une fonction existante ou créer la fonction. Les connexions de la scène peuvent être déconnectées. Le mode `signals` vérifie la connexion, la création du callback, l’annulation, le rétablissement et la déconnexion. Godot rouvre la scène et émet le signal connecté.
5. ✅ **Lancer**. **F5** lance le projet, **F6** ouvre la scène active et **F8** arrête le lancement. Le menu **Jeu** lance aussi les tests gdtest du projet. Les messages et les résultats s’affichent dans **Sortie**.

Les modes `script` et `signals` vérifient l’attache du script et le chargement de la connexion dans Godot. Le mode `launch` crée une connexion dans Workbench, arrête le projet lancé par **F5**, lance la scène par **F6**, lit le message émis par le script connecté et exécute un test gdtest.

## L4 en détail

- ✅ **Vue et inspecteur 2D**. Ouvrir les scènes dont la racine est `Node2D` ou `Control`, passer d’un onglet 2D à un onglet 3D, déplacer et zoomer la vue, cadrer, sélectionner et éditer les propriétés prises en charge par l’inspecteur. Le mode `canvas` vérifie la sélection après déplacement et zoom de la vue, l’historique, les onglets mixtes et la relecture dans Godot après modification d’une position et d’une couleur.
- ✅ **Transformations et ancres dans la vue 2D**. Déplacer, tourner et mettre à l’échelle les nœuds 2D, redimensionner les `Control` et déplacer leurs ancres sans faire bouger le rectangle. Le mode `canvas` vérifie les gestes, l’annulation, les offsets enregistrés et le comportement de la scène quand Godot redimensionne le parent.
- ✅ **Création et disposition 2D**. Placer des nœuds 2D et d’interface sous un parent local, instancier une scène en la déposant sur un nœud de l’arbre et appliquer les seize préréglages des `Control`. Le mode `canvas` vérifie la création, l’annulation, l’instanciation, la disposition d’un enfant de conteneur et le comportement de **Plein cadre** au redimensionnement dans Godot.
- ✅ **Matériaux, shaders et ressources**. Éditeurs dédiés au-delà de l’inspecteur générique, en trois parties :
  1. ✅ **Éditeur de shaders** : ouvrir un `.gdshader` dans le panneau Script, avec les couleurs de Godot, les erreurs de compilation de Godot pendant la frappe, et la vue qui prend le code enregistré tout de suite. Le mode `shader` vérifie l’erreur à la bonne ligne, la couleur de la vue avant et après l’enregistrement, et l’erreur enregistrée dans Sortie.
  2. ✅ **Aperçus** : la vignette d’un matériau, d’une texture et d’un mesh dans l’inspecteur et dans Fichiers, rendue par Godot. Le mode `previews` lit les couleurs des images, et vérifie qu’elles suivent une modification et son annulation.
  3. ✅ **Éditeurs dédiés** : les paramètres d’un `ShaderMaterial` et la création d’un shader depuis l’inspecteur, les dégradés (`Gradient`) et les courbes (`Curve`) à la souris. Le mode `materials` fait le tout avec de vrais clics, puis Godot réenregistre la scène à l’identique, ordre des sections compris.
- ✅ **Valeurs de l’inspecteur**. Glisser un nombre, choisir une couleur avec sa transparence, revenir à la valeur par défaut, pour toutes les propriétés listées. La vue suit le glissement. Le mode `sliders` lit la couleur de la boîte pendant le geste et après Échap, et retrouve la scène d’origine une fois les valeurs par défaut remises.
- ✅ **TileMap et GridMap**. Une palette de tuiles ou de meshes et la peinture des cellules dans la vue : pinceau, rectangle, remplissage, pipette, gomme, motifs, rotations et étages. Le mode `cells` peint deux scènes avec de vrais clics, puis Godot les réenregistre à l’identique.

## L5 en détail

- ✅ **Réglages du projet, touches et autoloads**. Le panneau **Projet** lit et modifie `project.godot`, une entrée à la fois, avec son annulation. Le mode `project` vérifie les valeurs dans un Godot indépendant, l’ordre des entrées et les lignes laissées intactes.
- ✅ **Ouvrir et créer un projet**. Une fenêtre de démarrage liste les projets récents, en ouvre un sur sa dernière scène ou sa scène principale, et en crée de nouveaux. Le mode `start` vérifie qu’un Godot indépendant réécrit les fichiers créés à l’identique.
- ✅ **Fichiers**. Créer, renommer, déplacer et mettre à la corbeille depuis le panneau **Fichiers**. Les liens suivent dans les scènes, les ressources, `project.godot` et les scripts. Le mode `files` vérifie que rien d’autre ne change et que Godot ouvre le projet.
- ✅ **Réglages d’import**. Le panneau **Import** modifie les réglages d’une texture, d’un modèle, d’un son, d’une police ou d’une traduction, puis réimporte : la vue 3D montre le résultat sans rouvrir la scène. Le mode `import` vérifie qu’un Godot indépendant lit chaque réglage et n’a rien à réécrire dans les `.import`.
- ✅ **Débogueur**. Le jeu lancé s’arrête aux points d’arrêt et sur ses erreurs. Le panneau **Débogueur** montre la pile d’appels et les variables, avance ligne par ligne et met en pause. Un script enregistré est repris par le jeu en cours. Le mode `debugger` le vérifie avec un vrai jeu, par le protocole de débogage de Godot.
- ✅ **Export**. Le panneau **Export** ajoute, règle, copie et supprime les préréglages des sept plateformes de Godot, installe ses modèles d’export, puis exporte le jeu ou son pack. Le mode `export` vérifie que le pack tourne dans un Godot indépendant, et que Godot réécrit `export_presets.cfg` à l’identique.

## Mesures à refaire à chaque étape

- **Fidélité** : chaque test de bout en bout relit la scène enregistrée dans un Godot indépendant et vérifie que seules les lignes attendues ont changé.
- **Performance** : délai entre un clic et l’image, fluidité, mémoire, comparés à l’éditeur Godot sur la même machine.
- **Démos** : un GIF par fonction, régénéré par `tests/demos.sh` à partir des tests réussis.

## Limites connues

Toutes les limites connues, par domaine, sont dans [limites.md](limites.md). Chaque étape y ajoute les siennes.
