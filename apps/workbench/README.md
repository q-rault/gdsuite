# GDSuite Workbench

An experimental editor for Godot 4.8 projects, written in Rust with GPUI. Godot draws the scenes in its own process. It runs on Macs with Apple Silicon only, is built from source, and its interface and documentation are in French.

- [Fonctionnalités](docs/fonctionnalites.md) : ce que l’éditeur sait faire, avec une démo animée par fonction.
- [Différences avec Godot](docs/differences.md) : ce que Workbench apporte, avec la vérification et une démo.
- [Couverture de Godot](docs/couverture.md) : ce que nous avons de chaque outil de l’éditeur Godot, et ce qui manque.
- [Limites](docs/limites.md) : ce qui manque encore, par priorité.
- [Feuille de route](docs/feuille-de-route.md) et [améliorations prévues](docs/ameliorations.md).

L’éditeur Rust/GPUI ouvre un projet Godot 4.8 existant. Il modifie ses scènes 2D et 3D, ses scripts, ses shaders, ses ressources et ses réglages, puis lance et exporte le jeu. Godot dessine les scènes dans un processus à part.

## Lancer

Sur macOS Apple Silicon, avec Rust et Godot 4.8, lancer depuis `apps/workbench`.

```sh
./open.sh                                            # la fenêtre des projets
./open.sh /chemin/vers/le/projet                     # sa dernière scène, ou sa scène principale
./open.sh /chemin/vers/le/projet scenes/niveau.tscn
```

Sans argument, une fenêtre propose les projets récents, d’en ouvrir un autre ou d’en créer un : voir [Ouvrir et créer un projet](#ouvrir-et-créer-un-projet). On peut aussi passer directement le chemin d’un fichier `.tscn` ou d’un `project.godot`. Sur macOS, `./launcher/install.sh` installe **Ouvrir GDSuite Workbench** dans `~/Applications`, qui ouvre cette fenêtre avec une barre de progression au lancement. Le premier lancement compile le pont et l’interface et prépare l’import. Godot est cherché dans `~/Projects/godot-builds/4.8/Godot.app` : la variable `GODOT_APP` donne un autre chemin. `WORKBENCH_CACHE` permet de choisir un autre dossier pour le cache de compilation.

`./package.sh DOSSIER` prépare pour macOS une application déjà compilée, **GDSuite Workbench**, et son archive. Elle s’ouvre sans Rust ni ce dépôt, mais demande encore Python 3 et Godot 4.8, qu’elle cherche dans les dossiers Applications. Elle n’est pas encore publiée : voir [ses limites](docs/limites.md#dépôt-et-distribution).

- L’**Arbre de scène** est à gauche, la **Vue 3D** au centre et l’**Inspecteur** à droite. À l’ouverture, le prototype sélectionne un premier maillage modifiable si la scène en contient. Un clic sur un autre nœud de l’arbre actualise l’inspecteur. Le clic dans la vue 3D sélectionne les maillages par leur boîte englobante.
- Faire glisser avec le bouton droit pour orbiter, utiliser la molette pour zoomer et **Cadrer** ou **F** pour cadrer la sélection ou revenir à une vue d’ensemble.
- **1 vue** dans l’en-tête de la vue 3D passe à deux vues, puis quatre, puis une, comme les vues de Godot. **⌘1**, **⌘2** et **⌘4** y vont directement. Deux vues montrent la perspective et le dessus ; quatre ajoutent la face et la droite, en orthographique. Chaque vue a sa caméra : la rotation et la molette agissent sur la vue sous le pointeur, et tourner une vue orthographique la passe en perspective, comme dans Blender. Un clic dans une vue la rend active : son nom passe en bleu et elle reçoit la sélection, le rectangle de sélection et la saisie du gizmo. Comme dans Godot, les autres vues montrent le même gizmo, qui suit le déplacement en cours et met en valeur l’axe saisi. L’aperçu par une caméra de la scène vaut pour la vue active seulement : les autres vues gardent leur caméra, et un clic dans l’une d’elles l’active sans quitter l’aperçu. La rotation et le zoom ne déplacent pas une vue qui regarde par une caméra de la scène. Godot dessine toutes les vues dans la même image partagée, d’un seul rendu.
- L’inspecteur affiche ensemble la **Position**, la **Rotation** et l’**Échelle** locales. Le mode du gizmo reste indépendant. Cliquer sur **X**, **Y** ou **Z** sélectionne la valeur. Saisir ou coller le nombre, puis valider avec **Entrée**. La rotation s’affiche en degrés et suit l’ordre d’Euler du nœud. Les boutons **−** et **+** utilisent le pas de la section, et **↶** réinitialise cette propriété. **Visibilité locale** masque ou réaffiche un nœud 3D local. Ce changement est prévisualisé, annulable et enregistrable dans la scène.
- **⌘D** ou **Dupliquer** copie la sélection au même endroit et sélectionne les copies. Les sous-arbres et les instances de scène sont conservés. Les ressources partagées restent partagées. Une sélection parent-enfant est copiée une seule fois. Comme dans Godot, les copies viennent juste après le dernier nœud choisi de leur parent, et prennent le numéro suivant : `Lampe` donne `Lampe2`, et `Sol9` donne `Sol10`. La duplication s’annule en une opération et la vue garde son cadrage. La racine, les nœuds hérités sélectionnés seuls et les sous-arbres contenant un nœud à nom unique dans son propriétaire restent en lecture seule pour cette action.
- **F2** ou **Renommer** dans l’inspecteur renomme le nœud 3D sélectionné. Saisis le nouveau nom, valide avec **Entrée** ou annule avec **Échap**. Si un nœud du même parent a déjà ce nom, il reçoit un numéro, comme dans Godot : `Arbre2`. Les chemins relatifs inscrits dans la scène et les connexions concernées sont mis à jour. Les scripts suivent aussi : voir [Renommer un nœud dans les scripts](#renommer-un-nœud-dans-les-scripts). La racine, les nœuds hérités et les noms uniques dans leur propriétaire restent en lecture seule. Les chemins ambigus dans les ressources bloquent le renommage. Les références dans les fichiers externes ne sont pas analysées.
- Un clic droit dans l’arbre transforme aussi les nœuds. **Changer le type…** ouvre la liste des classes, pour un ou plusieurs nœuds : leurs réglages communs, leurs enfants, leurs groupes et leur script restent. **Enregistrer la branche comme scène…** écrit le nœud et ses enfants dans un fichier, et met une instance à leur place. **Définir comme racine de la scène** place l’ancienne racine sous le nœud choisi, et les chemins suivent. **Nom unique dans la scène** permet d’écrire `%Nom` dans un script. **Montrer dans les fichiers** va au fichier d’une instance.
- Avec plusieurs nœuds choisis, **Renommer en lot…** (**⇧↩**, ou **⇧F2** avec les raccourcis Workbench) cherche et remplace dans les noms, ajoute un préfixe, un suffixe ou un numéro, et montre le résultat avant de l’appliquer. **Tab** passe d’un champ à l’autre.
- Pour **changer le parent** d’un nœud 3D local, glisse sa ligne dans l’arbre sur celle du nouveau parent, y compris la racine. Tu peux déplacer une instance déclarée dans la scène et son sous-arbre. La ligne éclairée indique la destination. Le nœud garde sa position, son orientation et son échelle dans le monde, et reste sélectionné. Un nom déjà pris sous le nouveau parent reçoit un numéro. **Échap** annule le glissement. **⌘Z** annule le déplacement et restaure les chemins de la scène en une fois. Les chemins ambigus et les pistes d’animations externes qui devraient changer bloquent le déplacement. Les fichiers externes ne sont pas modifiés. Les scripts suivent : voir [Renommer un nœud dans les scripts](#renommer-un-nœud-dans-les-scripts).
- **Supprimer** ou **⌫** retire les nœuds 3D sélectionnés et leurs enfants. **⌘Z** restaure le groupe et sa sélection en une fois. Les connexions aux nœuds supprimés sont retirées et les références relatives dans la scène ouverte sont vidées. Les ressources restent dans le projet. La racine et les nœuds hérités sélectionnés seuls restent en lecture seule. Les références ambiguës dans une ressource bloquent la suppression.
- **Ajouter 3D**, **⌘A** avec les raccourcis Godot ou **⇧A** avec les raccourcis Workbench, ouvre la palette. Choisis un cube, une sphère, un repère, une lumière, une caméra ou un Node3D, puis clique dans la vue 3D pour le placer sous la racine de la scène. Le clic vise le volume du maillage sous le curseur ou le plan du sol. Si le rayon ne coupe aucun de ces volumes, le placement se fait à la profondeur du point de cadrage. Le nouveau nœud devient la sélection active. **Échap** quitte le placement et **⌘Z** annule la création.
- La vue 3D montre la **grille** du sol et les **axes** de l’origine, calculés comme dans Godot : mêmes couleurs, mêmes pas de 1, 8 ou 64 unités selon la hauteur de la caméra. **Afficher l’origine** et **Afficher la grille** (**#** avec les raccourcis Godot et Workbench) sont dans le menu **Affichage** de la vue, ou **Vue** dans l’interface Workbench, et le choix reste au lancement suivant. Chaque vue a sa propre grille : les vues de dessus, de face et de droite montrent le plan qui leur fait face. Une vue qui regarde par une caméra de la scène montre le jeu, sans ces repères.
- Dans la **Vue 3D** et l’**Arbre de scène**, **Maj-clic** ajoute ou retire un nœud. Un clic simple remplace la sélection et **Échap** la vide. **Cadrer** centre tous les nœuds sélectionnés. Les gizmos déplacent, tournent et redimensionnent le groupe autour du centre des nœuds sélectionnés qui ne suivent pas déjà un parent sélectionné. En Local, les axes suivent le nœud actif. En Global, ils suivent le monde. Chaque glissement crée une seule entrée dans l’historique. Les champs numériques restent disponibles pour un seul nœud. Les sélections qui contiennent un nœud hérité ou un nœud à l’intérieur d’une instance restent en lecture seule.
- Dans la **Vue 3D**, fais glisser le bouton gauche hors d’une poignée de gizmo pour tracer un rectangle. Les maillages dont le volume projeté croise le rectangle sont sélectionnés, même s’ils sont derrière un autre objet. **Maj** ajoute les maillages à la sélection actuelle. **Échap** annule le rectangle en cours.
- Dans la **Vue 3D**, choisir **Déplacer**, **Tourner** ou **Échelle**, puis faire glisser une poignée colorée sur un axe. **Axes · Local** suit l’orientation du nœud. Clique sur ce bouton pour passer à **Axes · Global** et aligner les poignées sur le monde, autour du pivot du nœud. L’inspecteur continue d’afficher les coordonnées relatives au parent. Une échelle globale peut incliner la base d’un nœud tourné. GDSuite Workbench sauvegarde alors la base exacte sous forme de matrice `Transform3D`, y compris si le nœud utilisait jusque-là des propriétés séparées. Pour tourner, faire glisser dans la direction de l’anneau au point saisi. Dans **Déplacer**, les carrés entre les axes contraignent le déplacement à un plan. Bleu pour **XY**, vert pour **XZ**, rouge pour **YZ**. L’aimant de l’en-tête, ou **Y**, active le magnétisme pour tous les gestes ; **⌘** maintenu l’inverse, et **Transformation > Régler le magnétisme…** change les pas. Dans l’interface Workbench, maintenir **Maj** pendant leur glissement accroche aussi indépendamment les deux axes par pas de 0,25 unité. Pour les poignées simples, maintenir **Maj** pendant le glissement applique des pas de 0,25 unité, 15° ou 10 % de l’échelle de départ sur l’axe choisi. **Cadrer** centre le nœud sélectionné. Relâcher pour appliquer le glissement en une seule opération ou appuyer sur **Échap** pour revenir à la transformation de départ.
- La barre de menus de macOS reprend toutes les commandes avec leur raccourci : **Scène**, **Édition**, **Vue** et **Fenêtre**, où une coche indique les panneaux affichés et les choix d’apparence. `WORKBENCH_THEME=godot` impose des couleurs au lancement et `WORKBENCH_STYLE=blender` un style, par exemple pour un test ou une démo. Menus et raccourcis viennent de la même liste, `host/src/commands.rs`. Pendant la saisie d’un nom ou d’une valeur, les touches comme **⌫** ou **F** vont au champ, pas aux raccourcis.
- **F3**, comme dans Blender, ou **⌘⇧P** ouvre la recherche de commandes à la place de la barre du haut : la vue 3D, au-dessus des éléments de la fenêtre, cacherait une boîte flottante. Tape quelques lettres, sans te soucier des accents ni des majuscules : les commandes trouvées s’affichent avec leur raccourci. **←** et **→** choisissent, **Entrée** lance et **Échap** ferme.
- Un **clic droit** sur un nœud de l’arbre ouvre son menu : ajouter, dupliquer, renommer, supprimer, cadrer, ouvrir ou attacher un script, avec leurs raccourcis. Comme dans Godot, le clic droit garde la sélection si le nœud en fait partie, sinon il sélectionne ce nœud seul. Le menu reste dans le panneau de l’arbre, car la vue 3D le cacherait. **Échap** ou un clic ailleurs le ferme.
- La barre de menus choisit un **préréglage** : **Godot** reprend l’éditeur Godot 4.8, avec ses couleurs, ses panneaux et ses raccourcis (voir [Interface Godot](#interface-godot)) ; **Workbench** met ses couleurs, la disposition Focus 3D et des raccourcis inspirés de Blender. Le choix est dans le menu **Éditeur** de l’interface Godot, et dans le menu **Fenêtre** des autres. Chaque partie se change aussi seule (voir [Apparence](#apparence)) et reste au lancement suivant. Les raccourcis Godot : **⌘A** ajoute, **⌘D** duplique, **⌫** supprime, **W**, **E** et **R** choisissent Déplacer, Tourner et Échelle, **⌘⇧P** cherche une commande. Les raccourcis Workbench : **⇧A** ajoute, **⇧D** duplique, **X** supprime, **F3** cherche. **F2**, **F**, **⌘Z**, **⌘⇧Z**, **⌘S** et **⌘1/2/4** sont communs.
- Les en-têtes de panneau ont leurs menus, comme dans Blender : **Vue**, **Ajouter** et **Objet** dans la vue 3D, **Nœud** dans l’arbre de scène. Un clic ouvre le menu en bande sous l’en-tête, avec les raccourcis choisis ; les commandes impossibles sont grisées. **Échap** ou un second clic le ferme.
- Avec les raccourcis Workbench, **G**, **R** et **S** déplacent, tournent et mettent à l’échelle la sélection au pointeur, comme dans Blender, sans saisir de poignée. Sans axe, **G** déplace dans le plan de la vue, **R** tourne autour de l’axe de la vue et **S** agrandit sur les trois axes. **X**, **Y** ou **Z** garde un axe, global ou local selon le réglage des axes. Appuyer de nouveau libère l’axe. Pour l’échelle, l’axe suit toujours les axes du nœud, comme le gizmo Échelle de Godot. Des chiffres donnent la valeur exacte, en unités, en degrés ou en facteur : **G X 2 Entrée** avance de 2 sur X. **Maj** accroche comme avec les gizmos. **Entrée** ou un clic valide, **Échap** ou un clic droit annule. Le geste s’annule en une fois avec **⌘Z**. Ces commandes sont aussi dans le menu Édition, le menu Objet de la vue 3D et la recherche, quels que soient les raccourcis. Lancées par un menu, elles partent du centre de la vue si le pointeur n’y est pas.
- Utiliser **Annuler**, **Rétablir** et **Enregistrer**. Sur macOS, `⌘Z`, `⌘⇧Z` et `⌘S` sont aussi disponibles. **Quitter GDSuite Workbench** dans le menu de l’application ou `⌘Q` ferme la fenêtre et son processus Godot. Si une édition est en cours, une boîte de dialogue propose de continuer ou de quitter sans enregistrer.

### Apparence

Un **préréglage** réunit quatre choix indépendants. N’importe quelle disposition va avec n’importe quel style et n’importe quelles couleurs.

| Mot | Ce qu’il décide | Choix |
| --- | --- | --- |
| **Disposition** | où sont les panneaux et comment on passe de l’un à l’autre | Godot, Workbench, Linear, Zones, Duo, Documents, Autour de l’objet |
| **Style** | les formes : coins, espaces, hauteurs, boutons, onglets, champs | Workbench, Godot, Blender, Linear |
| **Couleurs** | les couleurs, chacune en sombre et en clair | Workbench, Godot, Blender, Linear, Catppuccin, ou les vôtres |
| **Raccourcis** | les touches | Godot, Blender |

Le **mode** est à part : **Sombre**, **Clair** ou **Comme macOS**. Changer de préréglage ne le change pas. On part en sombre.

Le menu dessine chaque préréglage : ses panneaux, avec son style et ses couleurs, en sombre ou en clair. Les quatre choix sont repliés sous **Personnaliser**.

**Personnaliser** règle aussi la **taille du texte** (petite, normale, grande, très grande) et la **densité** (compacte, normale, aérée). Avec **vos couleurs**, vous choisissez un accent et un fond, au sélecteur ou en tapant `#RRGGBB` ; les autres couleurs s’en déduisent et restent lisibles. Un préréglage enregistré garde le tout.

Tout se choisit dans le menu des dispositions, dont le bouton est au bout de la barre de titre (**⌘,** dans l’interface Godot), ou dans le sous-menu **Apparence** du menu **Fenêtre** (**Éditeur** dans l’interface Godot). Quand les choix en cours ne sont pas déjà un préréglage, **Enregistrer comme préréglage…** les garde sous un nom ; la croix d’un préréglage personnel le supprime.

Dans le code, `host/src/colors.rs` contient les couleurs, `host/src/design.rs` les styles, et `Look` dans `host/src/commands.rs` un préréglage. Ajouter des couleurs ou un style, c’est ajouter une ligne de données. Un test refuse les couleurs dont le texte se lit mal.

### Zones, Duo, Documents, Linear et Autour de l’objet

Cinq interfaces gardent la vue visible pendant qu’on écrit. On les choisit dans le menu **Fenêtre**, ou dans le menu des dispositions, à côté de **Godot** et **Workbench**. **Zones** arrive avec le style et les couleurs de Blender, **Linear** avec les siens, les trois autres avec ceux de Workbench.

- **Zones**, comme dans Blender : le nom en haut à gauche d’une zone ouvre la liste des éditeurs, puis **Diviser en colonnes**, **Diviser en rangées** et **Fermer la zone**. **Scène**, **Code**, **Animation** et **Débogage** sont des espaces prêts à l’emploi. Leurs changements sont gardés jusqu’à **Réinitialiser**.
- **Duo** : **Vue**, **Duo** ou **Code**. L’arbre, les fichiers et l’inspecteur s’affichent avec les boutons du bord et restent quand on change d’espace.
- **Documents** : scènes et fichiers partagent une rangée d’onglets. Le bouton au bout de la rangée met le code à côté de la vue.
- **Linear** : l’arbre et les fichiers sont dans une barre latérale posée sur la fenêtre, sans cadre. À côté, les onglets de **Documents** et l’inspecteur sont sur des cartes.
- **Autour de l’objet** : **Propriétés**, **Code**, **Signaux** et **Animations** du nœud choisi. Le code change avec la sélection.

**⌘E** passe à l’espace suivant, même pendant qu’on écrit. Dans ces interfaces, tous les fichiers texte s’ouvrent dans le même éditeur. Le chemin au-dessus du texte ouvre la liste des fichiers voisins et celle des fonctions, sections ou nœuds. Les lignes qui entourent le code affiché restent en haut ; un clic y ramène. **Ouvrir comme texte**, au clic droit sur une scène ou une ressource, montre son fichier.

### Interface Godot

C’est l’interface de départ. Elle reprend les tailles, la police Inter, les couleurs et les icônes de Godot 4.8, mesurées sur l’éditeur lui-même :

- **en haut**, le nom de la scène, **2D**, **3D**, **Script** et **Jeu**, puis les boutons de lancement ;
- **à gauche**, l’arbre de la scène avec son filtre, les flèches, les scripts et les yeux, puis les fichiers du projet en un seul arbre ;
- **au centre**, les onglets des scènes, la vue et, dessous, **Sortie**, **Débogueur**, **Audio**, **Animation** et **Éditeur de shader**, un à la fois ;
- **à droite**, l’inspecteur, rangé par classe et par groupe, avec son filtre et les onglets **Signaux** et **Groupes**. **Historique** est à côté des fichiers.

Ce que GDSuite Workbench fait en plus reste là sans prendre de place. Le menu **Workbench** de la barre de menus ouvre **Comparaison**, **Nœuds du projet**, **Placer un cube, une lumière…**, les gestes au clavier, les tests et la mise en forme des scripts. Ces panneaux s’ouvrent sous la vue, comme ceux de Godot. Les panneaux se déplacent par leur onglet ou par le bouton **⋮**, et **⌘,** ouvre les dispositions.

Les raccourcis sont ceux de Godot sur macOS, lus dans son code source :

| Où | Raccourcis |
| --- | --- |
| Scènes | **⌘S** enregistrer · **⌘O** ouvrir · **⌘N** nouvelle, vide jusqu’au choix de sa racine · **⌘W** fermer · **⇧⌘T** rouvrir · **⌃⇥** suivante |
| Jeu | **⌘B** lancer le projet · **⌘R** lancer la scène · **⌘.** arrêter · **⌃⌘Y** pause · **F10**, **F11**, **⌥F11**, **F12** pas à pas |
| Fenêtre | **⌃⌘1** à **⌃⌘4** 2D, 3D, Script, Jeu · **⌘J** panneau du bas · **⌃⌘B** et **⌥⌘B** côtés gauche et droit (ajoutés par Workbench) · **⇧⌘D** sans distraction · **⌃⌘F** plein écran · **⇧⌘P** palette · **⇧⌘,** réglages du projet |
| Arbre | **⌘A** créer un nœud · **⌘D** dupliquer · **⌫** supprimer · **↩** renommer · **⌘F** filtrer · **⇧⌘C** copier le chemin · **H** montrer ou cacher · **⌘L** verrouiller · **⌘G** regrouper les enfants, avec **⇧** pour l’inverse |
| Vue 3D | **W**, **E**, **R** outils · **T** axes locaux · **Y** magnétisme · **Page suivante** poser au sol · **B** maintenu accrocher un sommet · **F** cadrer · **O** origine · **#** grille · **⌘1**, **⌘2**, **⌘4** nombre de vues |
| Vue 2D | **W**, **E**, **R** outils · **⇧S** magnétisme intelligent · **⇧G** grille · **#** montrer la grille · **F** cadrer |
| Scripts | **⌘F** chercher · **⌥⌘F** remplacer · **⌘L** ligne · **⌃⌘J** fonction · **⇧⌘B** point d’arrêt · **⇧⌘F** et **⇧⌘R** dans les fichiers |
| Animation | **D** lire · **S** arrêter |

Un test unitaire compare chaque raccourci à celui de Godot. Le code et les textes écrivent toujours les raccourcis de macOS, comme `cmd-z` ou ⌘Z : `host/src/keys.rs` les donne aux autres systèmes, avec Ctrl à la place de ⌘. Les anciens raccourcis **F2**, **F3**, **F5** et **F6** marchent toujours. Les réglages d’avant sur la disposition « Godot 4.8 » passent à cette interface au premier lancement.

### Lumières et caméras

Sélectionner un nœud 3D local dans l’arbre. L’Inspecteur affiche les propriétés adaptées à son type.

- **Lumière** donne accès à l’énergie, aux ombres et à la couleur sRGB au format `#RRGGBB`. Les lumières ponctuelles et les spots ont une portée réglable. Les spots ont aussi un demi-angle. L’édition d’une couleur conserve l’alpha.
- **Caméra** permet de choisir la projection perspective, orthogonale ou frustum, ainsi que le champ de vision ou la taille selon la projection. Les plans proche et lointain sont réglables. **Aperçu** affiche la vue depuis cette caméra pendant les changements. **Échap** revient à la caméra de travail.

Valider un champ avec **Entrée**. Les propriétés utilisent le même historique et la même sauvegarde que les transformations. Une validation recharge la scène de prévisualisation en conservant la sélection. La racine d’une instance se modifie comme un nœud local : ses changements s’écrivent dans la scène ouverte comme des surcharges. Les nœuds hérités, et ceux d’une instance dont les enfants sont modifiables, s’écrivent en sections de surcharge. Les autres nœuds d’une instance affichent leurs valeurs en lecture seule.

### Inspecteur générique

Sous les transformations, l’Inspecteur liste toutes les propriétés que Godot expose pour le nœud sélectionné, rangées par classe, de la plus précise à la plus générale. La classe du nœud est ouverte. Cliquer sur le titre d’une autre classe l’ouvre ou la replie. Les propriétés déjà présentes dans d’autres sections, comme la position ou la visibilité, n’y figurent pas.

- Un clic sur **Oui** ou **Non** bascule un booléen.
- Une liste affiche la valeur choisie. Un clic montre les options.
- Un nombre, un texte, un vecteur ou une couleur se saisit champ par champ et se valide avec **Entrée**. Une couleur s’écrit `#RRGGBB`, ou `#RRGGBBAA` avec sa transparence.
- Un nombre se glisse aussi, vers la gauche ou la droite. S’il a des bornes, une barre montre où il en est, et le glissement et la saisie y restent. **Maj** rend le geste dix fois plus fin.
- Le carré d’une couleur ouvre le sélecteur : nuance, teinte et transparence.
- La vue suit ces glissements, et le fichier ne change que quand on lâche. **Échap** rend la valeur de départ.
- La flèche à côté d’un nom remet la valeur par défaut. Elle n’apparaît que si la valeur est différente.
- Un chemin de nœud, comme `skeleton`, se saisit en texte. Tu peux aussi glisser un nœud de l’arbre de scène sur le champ : Godot écrit le chemin relatif, par exemple `../GridMap`. Une variable de script typée par un nœud, comme `@export var cible: Node3D`, se règle de la même façon. Godot vérifie la classe du nœud, et GDSuite Workbench ajoute la variable à `node_paths=…` dans l’en-tête du nœud, comme Godot. Vider le champ retire la variable.
- Un tableau affiche son type et sa taille, par exemple `Array[Vector3] (2)`. Un clic l’ouvre : **Taille** l’agrandit ou le raccourcit, puis chaque élément se modifie comme une propriété simple. Les tableaux typés, non typés et compactés (`PackedStringArray`, `PackedVector3Array`…) sont pris en charge. **↑** remonte un élément et **×** le retire. Un tableau ou un dictionnaire rangé dans un tableau s’ouvre à son tour. Les éléments d’un tableau de nœuds, comme `Array[Node3D]`, se saisissent ou se glissent depuis l’arbre comme une variable `Node3D`. Un emplacement vide s’écrit `null`, comme dans Godot. Une ressource dans un tableau reste en lecture seule.
- Un dictionnaire s’ouvre de la même façon. Chaque valeur se modifie, **×** retire une entrée, et **Nouvelle clé** en ajoute une, avec la valeur par défaut de son type. Un texte ou un entier se saisit directement. Une clé d’un autre type se saisit comme Godot l’écrit : **Nouvelle clé (Vector2i)** attend par exemple `Vector2i(1, 2)`. Les sections ouvertes restent ouvertes pour chaque nœud, comme dans l’inspecteur de Godot : glisser un nœud depuis l’arbre le sélectionne, mais l’inspecteur garde le champ visé jusqu’à la fin du geste.
- Revenir à la valeur par défaut retire la ligne du fichier, comme dans Godot.

Si le nœud a un script, ses variables exportées (`@export`) apparaissent dans une section ouverte au nom du fichier, par exemple `player.gd`. L’aperçu n’exécute pas les scripts : GDSuite Workbench lit les valeurs données par la scène et les valeurs par défaut du script.

Godot convertit et vérifie chaque valeur, puis GDSuite Workbench n’écrit que la ligne de cette propriété, à la place que Godot lui donnerait : les propriétés de la classe avant `script`, les variables du script après. Pour un tableau ou un dictionnaire, Godot recalcule la valeur entière, et GDSuite Workbench remplace sa ligne, ou ses lignes pour un dictionnaire, que Godot écrit sur plusieurs lignes.

**Ressources.** Une ressource enregistrée dans la scène, comme un matériau, s’ouvre sur place avec ▸ : ses propriétés apparaissent en retrait et se modifient de la même façon. Un emplacement vide propose **Nouveau ▾** avec les classes possibles, par exemple `StandardMaterial3D` pour **Material Override**. Elles sont dans l’ordre de Godot. Au-delà de dix, un filtre s’ouvre au-dessus : tapez une partie du nom, puis **Entrée** prend la première classe et **Échap** ferme la liste. La nouvelle ressource s’ajoute à la scène et s’ouvre aussitôt. Une ressource tirée d’un fichier du projet, comme `floor.res`, affiche son nom de fichier. Un fichier texte `.tres` du projet s’ouvre aussi sur place avec ▸ : la ligne « Modifie stage/floor_material.tres » rappelle que ses modifications vont dans ce fichier, et donc dans toutes les scènes qui l’utilisent. La scène ne change pas. Godot calcule la ligne avant et après comme pour la scène, GDSuite Workbench l’écrit dans la section `[resource]` du fichier, ou dans une de ses `[sub_resource]`, puis Godot relit le fichier dans sa copie du projet pour l’aperçu. Ces modifications passent par **Annuler** et **Rétablir** avec celles de la scène, et **Enregistrer** écrit la scène et les fichiers modifiés ensemble, après avoir vérifié qu’aucun n’a changé sur disque. Dans un fichier ouvert, seules les valeurs se modifient pour l’instant : déposer un fichier ou créer une ressource dans un de ses emplacements reste à faire. Les fichiers `.res` et importés restent en lecture seule.

**Fichiers du projet.** Glisse un fichier depuis le panneau **Fichiers** sur un emplacement de ressource, par exemple `coin_material.tres` sur **Material Override**, ou une image sur **Albedo Texture** d’un matériau ouvert. Godot vérifie que le fichier convient et donne le type qu’il écrit, comme `Texture2D` pour une image. GDSuite Workbench ajoute alors la ligne `[ext_resource]`, ou réutilise celle du fichier s’il est déjà utilisé, à la place où Godot la range : dans l’ordre où il rencontre chaque ressource en parcourant la scène. **×** vide l’emplacement. Une ressource externe ou intégrée qui n’est plus utilisée nulle part disparaît du fichier, comme lorsque Godot enregistre.

Sous une ressource intégrée, **Enregistrer…** propose le nom que Godot donnerait, par exemple `stage/new_standard_material_3d.tres`. **Entrée** l’enregistre dans ce nouveau fichier : Godot écrit le fichier, avec son uid, et toutes les utilisations de la ressource dans la scène pointent vers lui. La ressource reste ouverte, et ses modifications vont désormais dans le fichier : valeurs, fichiers déposés et nouvelles ressources dans ses emplacements. Ce que la ressource contenait, comme une texture, part dans le fichier. L’annulation rétablit la scène mais garde le fichier, comme dans Godot. Si plusieurs propriétés partagent la ressource, **Unique** donne à celle-ci sa propre copie, à la place où Godot l’écrirait. Si plusieurs nœuds partagent une ressource de la scène, la modification les touche tous, comme dans Godot.

### Animation

**Animation** en bas de la fenêtre ouvre le panneau, en onglet avec **Sortie** comme dans Godot. Il liste les `AnimationPlayer` de la scène ouverte, y compris ceux des scènes instanciées. Sélectionner un lecteur dans l’arbre l’ouvre dans le panneau.

- Choisir un lecteur puis une animation. Sans choix précédent, le panneau ouvre l’animation d’autoplay, sinon la première autre que `RESET`.
- La règle et les pistes montrent les clés. Cliquer ou glisser dans la règle ou sur une piste déplace la tête de lecture et affiche la pose dans la vue 3D.
- **Lire** joue l’animation en temps réel, en boucle si elle est réglée ainsi. **⏮** revient au début. **Arrêter** rend la pose de la scène.
- Les pistes de valeur, de Bézier, de position, de rotation, d’échelle, d’os et de forme sont prévisualisées. Les sons s’entendent pendant la lecture. Les pistes de méthode et d’animation sont en grisé : l’aperçu ne les joue pas, pour éviter tout effet de bord.

L’aperçu ne modifie jamais la scène. Une sélection, une édition ou un clic dans la vue 3D l’arrête et rend d’abord la pose d’origine.

#### Modifier les clés

Les clés sont modifiables quand l’animation est enregistrée dans la scène ouverte, en `sub_resource`. Les animations d’un autre fichier `.tres`, `.res` ou importé restent en lecture seule.

- Cliquer sur une clé la sélectionne. **Maj**+clic ajoute ou retire une clé, sur n’importe quelle piste. Cliquer sur le nom d’une piste la choisit sans sélectionner de clé.
- Faire glisser une clé sélectionnée déplace toute la sélection, sur toutes ses pistes, en une seule opération d’historique. Les clés s’alignent sur le pas de l’animation. Une clé déposée sur une autre la remplace, comme dans Godot.
- **Supprimer** ou **⌫** supprime les clés sélectionnées. Quand aucune clé n’est sélectionnée, **⌫** supprime toujours les nœuds.
- **+ Clé** ajoute une clé à la tête de lecture sur la piste choisie, avec la valeur que la piste a à cet instant. Les pistes de valeur, de position, de rotation, d’échelle et de forme sont prises en charge.
- Quand une seule clé est sélectionnée, une barre affiche son **Temps** et sa valeur champ par champ : X, Y et Z pour une position ou une échelle, angles d’Euler en degrés pour une rotation, R, G, B et A pour une couleur, **Vrai** ou **Faux** pour un booléen. Cliquer sur un champ, saisir le nombre et valider avec **Entrée**. Godot ne change que ce champ et garde le type de la valeur. La clé reste sélectionnée après la modification. Une valeur sans champ numérique, comme une ressource, s’affiche en lecture seule.
- Pour une clé de courbe de Bézier, la barre affiche la **Valeur** et les deux poignées : **← t** et **← v** pour la poignée d’entrée, **→ t** et **→ v** pour celle de sortie, en décalage de temps et de valeur par rapport à la clé. **Libre**, **Linéaire**, **Équilibrée** et **Miroir** choisissent le mode des poignées. Godot recalcule alors l’autre poignée : en mode Miroir, la poignée d’entrée reste l’opposée de celle de sortie. Le mode est enregistré dans `handle_modes`, comme le fait l’éditeur Godot.

#### Méthodes et sons

- **Méthode.** Dans **+ Piste**, **Méthode** appelle une méthode du nœud sélectionné. **+ Clé** ouvre la liste : celles de son script d’abord, puis celles de Godot. Tapez pour filtrer, puis **Entrée**. La clé reçoit les arguments par défaut. Cliquez dessus pour les changer, écrits comme dans un script : `1.5, "saut", Vector2(1, 2)`. Un nombre d’arguments faux est refusé.
- **Son.** Pour un `AudioStreamPlayer`, `2D` ou `3D`, **Son** ajoute une piste. **+ Clé** liste les sons du projet. Vous pouvez aussi glisser un fichier depuis **Fichiers** sur la piste, à l’instant voulu. La règle montre la durée de chaque son. **Coupe au début** et **Coupe à la fin** le raccourcissent. **Mélange** suit le poids de l’animation dans un `AnimationTree`.

Cliquez sur le nom de la méthode ou du son, dans la barre de la clé, pour en choisir un autre.

#### Éditeur de courbes

**Courbes**, dans la barre d’outils du panneau, remplace les lignes des pistes par le tracé des courbes de Bézier de l’animation. Cliquer de nouveau revient aux pistes.

- L’axe horizontal est le temps de l’animation, aligné sur la règle. L’axe vertical s’adapte aux valeurs des clés et au bout de leurs poignées, avec une marge. Une courbe plate reçoit une unité de marge.
- La colonne de gauche liste les courbes. Cliquer sur un nom choisit la courbe, qui passe au premier plan. Les autres restent en gris.
- Chaque segment est la courbe de Bézier cubique que Godot évalue : de la clé, vers la poignée de sortie, puis la poignée d’entrée de la clé suivante, jusqu’à cette clé. Avant la première clé et après la dernière, la valeur reste constante.
- Cliquer sur une clé la sélectionne. La barre de la clé affiche alors sa **Valeur**, ses poignées et leur mode, comme dans la vue des pistes. Les deux poignées de la clé sélectionnée apparaissent, sauf en mode Linéaire.
- Glisser une clé change son temps et sa valeur. Le temps s’aligne sur le pas de l’animation. Glisser une poignée change son décalage. En mode Miroir ou Équilibrée, Godot recalcule l’autre poignée. **Maj** garde le glissement horizontal ou vertical. Le temps et la valeur s’affichent à côté du pointeur, et **Échap** annule le glissement en cours.
- Au relâchement, Godot applique le glissement en une seule modification, dans l’historique. Ailleurs dans la vue, un clic ou un glissement déplace la tête de lecture.

Les clés ne se glissent que si l’animation est modifiable. La vue fait environ 90 points de haut dans une fenêtre de 1 240 × 760. La flèche en haut à droite du panneau l’agrandit pour plus de précision.

#### Animations

Les animations du lecteur choisi forment une rangée d’onglets sous la barre d’outils. Elle défile sur le côté quand il y en a beaucoup. Quand aucune piste ni clé n’est sélectionnée, la barre **Animation** sous les onglets agit sur l’animation ouverte.

- **+ Nouvelle** crée une animation vide d’une seconde. **Renommer** et **Dupliquer** demandent un nom. Valider avec **Entrée** ou annuler avec **Échap**. Les caractères `/ : , [` sont interdits, comme dans Godot. L’animation créée, copiée ou renommée s’ouvre aussitôt.
- **Supprimer l’animation** la retire de sa bibliothèque et de la scène.
- **Durée**, **Pas** et le mode de boucle **Aucune**, **Boucle** ou **Ping-pong** s’appliquent à l’animation ouverte.

Les nouvelles animations vont dans la bibliothèque par défaut du lecteur si la scène l’enregistre, sinon dans la première bibliothèque enregistrée. Un lecteur sans bibliothèque reçoit sa bibliothèque par défaut avec sa première animation, comme dans Godot : une section `AnimationLibrary` après celle de l’animation, avant les nœuds, et la ligne `libraries/ = SubResource(…)` sous l’en-tête du lecteur. GDSuite Workbench ajoute la section `[sub_resource type="Animation"]` juste avant la bibliothèque et réécrit son dictionnaire `_data` trié par nom, comme Godot. Il modifie une bibliothèque seulement si son texte actuel correspond exactement à ce qu’il régénère. C’est le cas des 1 542 bibliothèques du corpus. Les réglages et le nom passent par le corps complet de l’animation, que Godot réécrit à l’identique pour les 3 492 animations intégrées du corpus. Un renommage met à jour l’autoplay du lecteur, et une suppression le retire s’il désignait cette animation. Les animations d’un fichier `.tres` ou `.res` restent en lecture seule. Les références dans un `AnimationTree` ou dans les scripts ne sont pas mises à jour.

#### Ajouter un AnimationPlayer

Dans une scène sans lecteur, le panneau Animation propose **+ AnimationPlayer**. Le lecteur s’ajoute vide à la racine de la scène et s’ouvre dans le panneau. **+ Nouvelle** lui crée ensuite sa première animation. La sélection de l’arbre ne change pas, car l’aperçu ne sélectionne que des nœuds 3D.

#### Pistes

- **+ Piste** propose les pistes possibles pour le nœud sélectionné dans l’arbre : **Position**, **Rotation**, **Échelle** et **Visibilité** pour un nœud 3D, **Énergie** et **Couleur** pour une lumière, **Champ de vision** pour une caméra. La piste s’ajoute à la fin, vide. **+ Clé** y pose une première clé avec la valeur actuelle du nœud.
- **Autre propriété…** liste toutes les propriétés que Godot affiche dans son inspecteur pour ce nœud et qu’une piste de valeur peut animer : nombres, booléens, vecteurs, couleurs, quaternions, textes. Tape un ou plusieurs mots pour filtrer, par exemple `target pos`, puis clique une propriété ou appuie sur **Entrée** pour prendre la première. Les propriétés des scripts n’apparaissent pas encore, car l’aperçu détache les scripts.
- **Courbe de Bézier** change la liste : elle propose les nombres et chaque composante des vecteurs et des couleurs, par exemple `target_position:y`. La piste créée est une courbe de Bézier, comme dans Godot.
- Cliquer sur le nom d’une piste affiche ses réglages : l’**interpolation** (Proche, Linéaire, Cubique, et pour les rotations et les valeurs les variantes d’angle), **↻ Boucle** pour l’interpolation entre la dernière et la première clé, **Activée**, **↑** et **↓** pour changer l’ordre, et **Supprimer la piste**. Une piste désactivée n’est plus prévisualisée.

Pour ces changements de structure, Godot renvoie tout le bloc `tracks/…` de l’animation, avant et après. GDSuite Workbench remplace ce bloc seulement si le fichier contient exactement le bloc d’avant. Sur les 3 492 animations intégrées du corpus sans référence à une ressource, Godot réécrit ce bloc à l’identique. Quand une piste utilise un fichier, comme un son ou une texture, GDSuite Workbench met l’identifiant que ce fichier a dans la scène, ajoute sa ligne `[ext_resource]` s’il est nouveau et retire celles qui ne servent plus.

Godot modifie une copie de la piste et renvoie ses clés dans le format qu’il écrit dans un `.tscn`. GDSuite Workbench ne remplace que la valeur `tracks/N/keys` de cette piste. Si le texte du fichier diffère de ce que Godot a chargé, la modification est refusée et le fichier reste intact. Sur les 1 302 scènes du corpus de test, Godot réécrit à l’identique les clés des 11 796 pistes d’animations intégrées. Chaque modification passe par **Annuler**, **Rétablir** et **Enregistrer**, et l’aperçu reprend à la même position. Si le script de l’aperçu échoue pendant une modification, Godot répond quand même par une erreur, détaillée dans **Sortie**, et l’éditeur reste utilisable.

Comme dans l’éditeur Godot, les `AnimationPlayer`, les `AnimationTree` et la physique restent immobiles dans la vue 3D, l’animation d’autoplay n’est pas appliquée au chargement, et les sons ne se lancent pas. Une scène sans `WorldEnvironment` s’affiche sur un fond neutre.

## Dispositions

**Godot 4.8** est la disposition du premier lancement. Elle place l’arbre et les fichiers à gauche, la vue 3D au centre et l’inspecteur à droite. **Focus 3D** agrandit la vue 3D. Tes changements y restent d’un lancement à l’autre. **Réinitialiser**, dans le menu des dispositions, revient à celle d’origine. La scène ouverte, la caméra, la sélection et l’historique d’annulation restent disponibles quand tu bascules.

- Glisse un panneau par son onglet ou son titre. Sa future place s’allume : un côté d’un autre panneau, son centre pour en faire un onglet, ou un bord de la fenêtre pour l’occuper en entier. **Échap** annule. Un clic sur la poignée du panneau ouvre les mêmes choix en menu.
- Glisse le bord du côté gauche ou droit pour le régler, jusqu’à le fermer. Les deux boutons de la barre de titre, **⌃⌘B** et **⌥⌘B** le ferment et le rouvrent à sa largeur.
- **Agrandir**, dans le menu d’un panneau, l’agrandit pour un temps. **Échap** rend la disposition et ses proportions.
- Le menu des dispositions, au bout de la barre de titre, permet de masquer ou rétablir les panneaux. **Enregistrer sous…** ajoute un onglet personnel. Les modifications d’une disposition personnelle sont enregistrées automatiquement. Au redémarrage, la dernière disposition choisie est restaurée. Les préférences sont locales à la machine et stockées dans `~/Library/Application Support/GDSuite Workbench/layouts.json`.

## Icônes

Les boutons, les nœuds de l’arbre et les fichiers utilisent les icônes de l’éditeur Godot 4.8 (licence MIT, copiée dans `host/icons/godot/LICENSE.txt`). Laisse le pointeur sur un bouton pour voir son nom et son raccourci. Quand Godot a un texte français pour ce bouton, l’infobulle le reprend, et le raccourci suit le profil choisi. Une classe sans icône prend celle de `Control`, `Node2D`, `Node3D` ou `Node`.

Toutes les apparences utilisent les icônes de Godot. En clair, elles prennent les couleurs que Godot leur donne sur fond clair (`editor_color_map.cpp`). Un autre jeu est un dossier de fichiers SVG dans `host/icons/`, avec les mêmes noms que ceux de Godot. Il peut ne contenir que les icônes qu’il change : les autres viennent de Godot. `host/src/icons.rs` liste celles des boutons. `WORKBENCH_ICONS` donne un autre dossier de jeux sans recompiler.

`host/icons/update-godot.sh 4.8-stable` copie à nouveau les icônes d’une version de Godot.

## Fichiers du projet

Le panneau **Fichiers** parcourt le projet source depuis `res://`. Clique sur un dossier pour y entrer. **↑** remonte au parent et **↻** relit le dossier après une modification sur disque. Un clic sur un fichier permet de copier son chemin `res://`. Un double-clic sur une scène `.tscn` ou **Ouvrir** l’ouvre dans un onglet de la même fenêtre. **Nouvelle fenêtre** la lance à part, avec sa propre copie de prévisualisation. L’édition reste limitée aux scènes 3D.

### Plusieurs scènes

Dès que deux scènes sont ouvertes, leurs onglets remplacent le titre en haut à gauche. Un point orange signale une scène modifiée. Cliquer sur un onglet affiche sa scène dans la même vue 3D, avec ses modifications non enregistrées, sa sélection, son historique et la caméra qu’elle avait. **⌘Z**, **⌘⇧Z** et **⌘S** agissent sur l’onglet affiché seulement. **×** ferme un onglet. Pour une scène modifiée, un premier clic prévient et un second ferme sans enregistrer. À la fermeture de la fenêtre, GDSuite Workbench demande confirmation si l’un des onglets n’est pas enregistré. Le changement d’onglet attend la fin de l’opération en cours. Un fichier `.tres` modifié dans un onglet sans être enregistré apparaît dans cette version partout. Seul cet onglet peut le modifier, jusqu’à ce qu’il l’enregistre ; s’il se ferme sans enregistrer, le fichier reprend sa version enregistrée.

Les onglets ouverts sont gardés pour chaque projet dans `~/Library/Application Support/GDSuite Workbench/sessions.json`. Au lancement suivant, les autres scènes reviennent en onglets, dans leur ordre, et Godot ne les charge que lorsqu’on les affiche. La scène lancée s’affiche, et va en dernier si la session ne l’avait pas. Les scènes supprimées depuis sont ignorées.

Glisser l’onglet d’une autre scène dans la vue 3D ou sur un nœud de l’arbre l’instancie, comme un fichier de **Fichiers**. Si cet onglet a des modifications non enregistrées, GDSuite Workbench demande de l’enregistrer d’abord : l’instance montrerait sinon le fichier enregistré et non ce que l’onglet affiche.

### Copier, coller et ordonner des nœuds

**⌘C**, **⌘X** et **⌘V** copient, coupent et collent les nœuds choisis, avec leurs enfants, dans la même scène ou dans une autre. **⌘V** colle sous le nœud choisi, ou sous la racine si rien n’est choisi ; **⇧⌘V** colle à côté, juste après le nœud choisi. Plusieurs nœuds collés à côté arrivent dans l’ordre inverse, comme dans Godot, et rien ne se colle à côté de la racine. Les fichiers et les ressources intégrées dont les nœuds ont besoin sont ajoutés à la scène. Dans la scène d’origine, les ressources sont partagées, comme dans Godot. Un nom déjà pris reçoit un numéro.

**⌘↑** et **⌘↓** montent ou descendent les nœuds parmi leurs frères. En 2D, c’est ce qui décide lequel passe devant.

### Enregistrer et ouvrir plus vite

**⇧⌘S** enregistre la scène sous un autre nom : l’onglet suit la nouvelle scène avec son historique, et l’ancienne reste comme elle était. **⌥⇧⌘S** enregistre toutes les scènes et tous les scripts ouverts.

**⌘P** ouvre un fichier par son nom : une scène dans un onglet, un script dans l’éditeur ; un autre fichier est choisi dans **Fichiers**. **⇧⌘O** ne propose que les scènes, **⌥⌘O** que les scripts. Plusieurs mots affinent la recherche, par exemple `player gd`.

### Instancier une scène

Faire glisser une scène `.tscn` depuis **Fichiers** et la lâcher dans la **Vue 3D**. Elle devient une instance sous la racine, posée sur la surface visée, ou sur le sol à défaut, et sélectionnée. Son nom vient du nœud racine de la scène, `Coin` puis `Coin2`. Le fichier reçoit une ligne `ext_resource` avec l’uid de la scène, réutilisée pour les instances suivantes, et une section `[node … instance=ExtResource(…)]` avec sa transformation. Une scène ne peut pas s’instancier elle-même. Tu peux aussi lâcher la scène sur un nœud de l’**Arbre de scène**. La ligne éclairée indique le parent, et l’instance garde la transformation de sa scène. Un nœud à l’intérieur d’une instance ou une dépendance qui créerait une boucle bloque le dépôt.

Dans **Fichiers**, sélectionner un `.tscn` puis **Nouvelle scène héritée**. Le nom proposé reprend celui du nœud racine en minuscules avec des traits de soulignement. Après validation, la scène s’ouvre dans un onglet. Les nœuds de la scène de base portent la mention **hérité** dans l’arbre. Une propriété ou une transformation modifiée devient une surcharge. Revenir à la valeur de base efface la ligne et retire la section si elle est vide. Pour placer un enfant local sous un nœud hérité, sélectionner ce parent puis utiliser **Ajouter** dans la vue 3D.

Une instance se modifie ensuite comme dans Godot. La racine se déplace avec les gizmos ou l’inspecteur, et ses propriétés se surchargent. La valeur de référence est celle de la scène instanciée, pas celle de la classe : remettre la valeur de la scène retire la surcharge du fichier.

**Enfants modifiables.** Quand une instance est sélectionnée, l’inspecteur affiche **Enfants modifiables : Non**. Un clic passe à **Oui** : la scène reçoit `[editable path="Coin"]` à la fin, comme dans Godot. Les nœuds de l’instance se modifient alors comme la racine : propriétés, visibilité, position avec les gizmos ou l’inspecteur. Chaque nœud modifié reçoit une section `[node name="Circle" parent="Coin" index="0" unique_id=…]` à la place où Godot l’écrit, avec les seules valeurs qui diffèrent de la scène instanciée. Pour une transformation, Godot calcule la valeur par rapport à la scène instanciée : ramener le nœud à sa place retire la ligne. Remettre toutes les valeurs de la scène retire la section. Les scènes héritées et les enfants modifiables partagent ce code d’écriture des surcharges : la place, l’index, l’identifiant et `parent_id_path` sont lus dans le fichier de la scène de base, comme Godot les écrit. Repasser à **Non** retire `[editable]` et ces sections, comme Godot quand il enregistre. Les nœuds d’une instance plus profonde, à l’intérieur de la pièce, restent en lecture seule.

Les dossiers et fichiers cachés, les liens symboliques et les fichiers auxiliaires `.import` et `.uid` sont omis de la liste.

Un clic droit dans **Fichiers**, ou le menu **Fichiers**, crée un dossier, une scène, un script ou un shader dans le dossier affiché, puis l’ouvre. Il renomme aussi un fichier ou un dossier, ou le met à la corbeille. Glissez un fichier ou un dossier sur un dossier, ou sur la flèche du dossier parent, pour le déplacer.

Les fichiers `.import` et `.uid` suivent, et les liens sont réécrits dans les scènes, les ressources, `project.godot` et les scripts. La barre d’état dit combien de fichiers ont été mis à jour. Un onglet ou un script ouvert suit son fichier. Avant la corbeille, Workbench nomme les fichiers qui perdraient leur lien.

**Plusieurs fichiers.** **⌘ clic** ajoute un fichier au choix ou l’en retire, **⇧ clic** prend tous ceux entre les deux. Glisser l’un d’eux les déplace ensemble, et la corbeille les prend tous. Si un seul ne peut pas être déplacé, aucun ne l’est.

**Annuler.** Après un clic dans **Fichiers**, **⌘Z** et **⇧⌘Z** annulent et rétablissent un déplacement ou un renommage, avec les liens. Dès que la scène change, ⌘Z revient à la scène.

**Favoris.** **Ajouter aux favoris**, dans le menu d’un fichier ou d’un dossier, le met en haut de l’arbre, sous **Favoris**. On peut aussi l’y glisser. Un double clic l’ouvre ou montre le dossier à sa place. Dans l’interface Workbench, l’étoile en donne la liste. Workbench lit et écrit le fichier de Godot, `.godot/editor/favorites` : les deux éditeurs ont les mêmes favoris.

**Tri et retour.** Le bouton de tri range les fichiers par nom, par type ou par date, dans les deux sens, comme dans Godot. Le choix reste d’une ouverture à l’autre. Les deux flèches ramènent aux vingt derniers endroits vus. Le filtre cherche chaque mot séparément : `player gd` trouve `player.gd`.

**Grandes vignettes.** Le bouton de la barre passe de la liste à une grille d’images de 64 pixels, comme dans Godot. Le choix reste d’une ouverture à l’autre.

## Réglages d’import

**Réglages d’import**, dans le menu d’un fichier, ouvre le panneau **Import** en onglet à côté de l’arbre de scène, comme dans Godot. Il suit ensuite le fichier choisi dans **Fichiers** : image, modèle 3D, son, police ou traduction. Les réglages et leurs choix sont ceux de Godot 4.8. Ceux qui n’ont pas d’effet sont masqués, et la flèche remet une valeur par défaut. Une texture a aussi les préréglages **2D**, **3D** et **Automatique**.

Les modifications attendent **Réimporter**, et chaque fichier garde les siennes. Après un clic dans le panneau, **⌘Z** et **⇧⌘Z** les annulent et les rétablissent. **Réimporter** lance un Godot séparé sur la copie de l’aperçu : la scène ouverte montre le résultat sans perdre ses modifications ni la sélection. Le `.import` du projet n’est écrit que si Godot a réussi. Un fichier ajouté depuis l’ouverture du projet s’importe avec **Importer**.

### Contenu d’un modèle

Pour un modèle 3D, **Contenu du modèle** liste ses nœuds, ses maillages, ses matériaux et ses animations, comme la fenêtre d’import avancée de Godot. Un clic montre les réglages d’un élément, **‹ Contenu** ramène à la liste. Un point marque un élément réglé, et un nœud écarté de l’import est grisé.

- **Nœud** : ne pas l’importer, lui donner un script ou un autre type. Un maillage peut recevoir une collision, un maillage de navigation, un occulteur, des ombres et une distance d’affichage.
- **Maillage** : niveaux de détail, ombres, lightmap, et un fichier à part.
- **Matériau** : le remplacer par un fichier du projet.
- **Animation** : boucle, découpage en plusieurs animations, et un fichier à part.
- **AnimationPlayer** et **Skeleton3D** : optimisation, compression, pose de repos et transfert vers un autre squelette avec un `BoneMap`.

**Enregistrer à part** donne d’un coup un fichier `.res` à chaque maillage ou animation. Un nom de fichier déjà pris est refusé. Après la réimportation, les fichiers que Godot a créés, textures et matériaux extraits compris, sont copiés dans le projet. Annuler ramène à l’élément que l’étape avait changé.

## Scripts

Le panneau **Script** s’ouvre en onglet à côté de la vue 3D, comme l’écran Script de Godot : un double-clic sur un `.gd` dans Fichiers, ou **Ouvrir le script** sur un nœud (clic droit, menu Nœud, menu Édition, recherche) y affiche le script. **Attacher un script** crée pour le nœud choisi un `.gd` à côté de la scène, nommé comme dans Godot (`ExtraFloor1` donne `extra_floor_1.gd`), à partir du modèle par défaut de Godot, le met dans la propriété `script` du nœud et l’ouvre. Le changement de la scène s’annule comme les autres ; le fichier reste, comme dans Godot.

Plusieurs scripts et shaders restent ouverts à la fois, en onglets au-dessus du texte. Chacun garde ses modifications, son historique d’annulation et son curseur, et un point marque ceux qui ne sont pas enregistrés. Un script s’ouvre à droite de celui qu’on voit. **⇧⌘.** et **⇧⌘,** passent au suivant et au précédent, et **⌘W** ferme, comme dans Godot. Fermer un script modifié demande un second clic sur **×**, comme pour une scène, et perd ses modifications. Les scripts ouverts reviennent à la prochaine ouverture du projet.

Le texte s’affiche dans l’éditeur de code de gpui-component, aux couleurs de l’éditeur de scripts de Godot 4.8, lues dans ses réglages, d’après les jetons de gdsyntax : numéros de ligne, ligne courante, sélection et fond rouge des lignes en erreur. La saisie passe par le gestionnaire de texte de macOS : les touches mortes (**^** puis **e** donne « ê ») et les méthodes de saisie comme le japonais fonctionnent. Les déplacements, la sélection à la souris et au clavier, le presse-papiers et l’historique d’annulation sont ceux du composant. **Entrée** garde l’indentation et en ajoute une après `:`. **⌘K** commente les lignes choisies. **⌘S** enregistre le script ; **Enregistrer la scène** enregistre aussi tous les scripts ouverts. Tant que le script a les touches, les raccourcis à une lettre comme **W**, **E**, **R** ou **⌫** écrivent dans le script, y compris après un passage par une autre application. Un clic ailleurs rend les touches aux raccourcis.

Pendant la frappe, gdanalyzer, l’analyseur de GDSuite, cherche les erreurs et avertissements que Godot donnerait, avec ses messages et les réglages d’avertissements du projet. Il tient compte des autres scripts du projet, de leurs `class_name` et des autoloads. Une ligne en erreur prend le fond rouge de Godot, et le mot en cause est souligné : en rouge pour une erreur, en jaune pour un avertissement. La barre sous le texte montre le message de la ligne du curseur, ou à défaut le premier, avec le nombre d’erreurs et d’avertissements. Un clic sur le message mène à sa ligne. À l’enregistrement, les erreurs et avertissements du script vont aussi dans **Sortie**, comme dans Godot.

**Formater le script** (**⌥⇧F**, menu Script du panneau, menu Édition ou recherche) passe le texte à gdtidy, le formateur de GDSuite, avec le `gdtidy.toml` du projet s’il y en a un. Le formatage s’annule en une fois avec **⌘Z**. Si le script a une erreur de syntaxe, il reste tel quel et la barre d’état dit pourquoi.

**⌘F** ouvre la barre **Chercher** sous le texte, avec le texte choisi s’il tient sur une ligne. Chaque lettre tapée choisit le premier résultat après le curseur. Tous les résultats sont encadrés, avec les couleurs de Godot, et la barre dit lequel est choisi : « 1 sur 2 ». **Entrée** ou **⌘G** passe au suivant, **⇧Entrée** ou **⌘⇧G** au précédent, en repartant de l’autre bout. **Aa** (**⌥⌘C**) respecte la casse. **⌥⌘F** ajoute le champ **Remplacer**, et **Tab** passe d’un champ à l’autre. Dans ce champ, **Entrée** remplace le résultat choisi puis choisit le suivant, et **⌘Entrée** remplace tous les résultats, en une seule étape d’annulation. **⌘L** ouvre **Aller à la ligne**. **Échap** rend les touches au texte, et la barre garde la recherche pour le prochain **⌘F**.

**⇧⌘F** ouvre le panneau **Recherche**, en bas, comme **Chercher dans les fichiers** de Godot. **Entrée** cherche le texte dans tous les scripts et shaders du projet, ou dans un dossier choisi, avec ou sans la casse, et par mots entiers si on le demande. Les scripts ouverts sont lus tels qu’ils sont dans l’éditeur. Un clic sur une ligne ouvre son script, le résultat choisi, et **⌃⌘←** ramène d’où l’on vient. **⇧⌘R** ajoute **Remplacer par** : partout, dans un fichier ou sur une ligne, après avoir retiré de la liste ce qui doit rester. Un script ouvert change dans l’éditeur et attend un enregistrement, les autres sont écrits tout de suite. Contrairement à Godot, **Annuler le remplacement** remet tous les fichiers comme avant, sauf ceux qui ont changé depuis.

**⌃⌘J** ouvre **Aller à la fonction** : la liste des fonctions du script, filtrée par les lettres tapées, celles qui commencent par elles d’abord. **↑**, **↓** et **Entrée**, ou un clic, y mènent. **⌘clic** sur un nom, comme dans Godot, ou **Aller à la définition**, mène à sa déclaration. gdanalyzer (`navigation::definition` de GDSuite) la trouve pour une variable locale, un paramètre ou un membre, même déclaré dans un autre script, et même quand le script a une erreur de syntaxe ailleurs. Pour un `class_name`, il mène à son nom dans son script, qui s’ouvre dans son onglet, et pour un autoload au début de son fichier. Un nom du moteur, comme `is_instance_valid`, n’a pas de définition dans le projet, et la barre d’état le dit. **⌃⌘←** (**Revenir**) ramène là où était le curseur avant chaque saut.

La complétion s’ouvre sous le curseur pendant la frappe d’un nom, ou après un point, et **⌃Espace** la demande n’importe où. Les noms viennent de GDSuite (`navigation::complete`), qui connaît les blocs du code : une variable d’un bloc fermé n’est plus proposée. Après un point, elle propose les membres du type de la valeur, que gdanalyzer connaît : ceux des classes du moteur, des types comme `Vector3`, et des scripts du projet. Ailleurs, elle propose d’abord les paramètres et variables locales de la fonction, puis les membres du script et de sa classe de base, les classes, les fonctions globales comme `print` et les mots-clés. Seuls les noms qui commencent par les lettres tapées sont proposés, les plus courts d’abord. **↑** et **↓** choisissent un nom, **Entrée** ou **Tab** le prend, et une méthode arrive avec ses parenthèses, le curseur entre elles si elle prend des arguments. **Échap** ferme la liste. Rien n’est proposé dans un commentaire ni dans une chaîne ordinaire. gdanalyzer cherche les noms dans son propre fil : la frappe ne l’attend pas, et la liste affichée garde ce qui convient encore jusqu’à sa réponse.

Après `$`, `%`, ou dans `get_node("…")`, la liste montre les nœuds que le script atteint, avec leur classe : ceux de chaque scène où un nœud porte ce script, scènes instanciées comprises. La scène affichée est lue telle qu’elle est, nœuds non enregistrés compris. Les enfants viennent d’abord ; `$"../` propose les autres. Un nom avec une espace arrive entre guillemets. Dans `Input.is_action_pressed("…")` et les autres méthodes qui attendent une action, la liste montre celles de `project.godot`, puis celles de Godot (`ui_accept`…).

### Classes globales

Une classe déclarée avec `class_name` est utilisable dès que son script est enregistré, dans Workbench ou par un autre programme. Godot ne lit la liste des classes qu’à son lancement : Workbench la récrit dans la copie de l’aperçu, comme le ferait l’éditeur Godot, puis relance l’aperçu. La scène revient avec ses modifications non enregistrées, la sélection et l’historique. Il attend pour cela la fin d’un geste ou d’une saisie. Déplacer ou supprimer le script d’une classe est suivi de la même façon.

Une variable `@export` ajoutée, retirée ou modifiée apparaît dans l’inspecteur dès que le script est enregistré, ici ou par un autre programme. L’aperçu relit alors le script sans redémarrer. Il ne recharge la scène que si les variables exportées ont changé. Les modifications non enregistrées de la scène sont gardées. Tant qu’un script contient une erreur, l’inspecteur garde ses anciennes variables, comme dans Godot.

### Renommer un nœud dans les scripts

Quand un nœud change de nom, GDSuite (`gdanalyzer::rename::node`) cherche les chemins qui mènent à lui dans tous les scripts : `$Nom/Enfant`, `%Nom`, `get_node("Nom")`, `^"Nom"`. Il suit chaque chemin depuis les nœuds qui portent le script, dans toutes les scènes, y compris celles qui instancient la scène modifiée. Un script concerné s’ouvre en onglet avec ses chemins changés, sans être écrit. **⌘Z** sur la scène remet les anciens chemins, et enregistrer la scène enregistre ces scripts. Un nom avec une espace reçoit des guillemets : `$"Grand soleil"`.

Ce que les scènes ne permettent pas de trancher n’est pas changé et va dans **Sortie**, avec le fichier et la ligne : un chemin pris depuis un nœud inconnu, le nom dans une chaîne, un chemin qui mène à un autre nœud dans une autre scène.

Quand un nœud change de parent par glisser-déposer, les scripts suivent de la même façon : `$Nom` devient `$Parent/Nom`, et les chemins du script que porte le nœud, comme `$"../Son"`, sont récrits depuis sa nouvelle place. `%Nom` reste tel quel. Ce qui utilise le parent lui-même, `get_parent()` ou `$".."`, n’est pas changé et va dans **Sortie**.

Couper un nœud puis le coller dans la même scène compte aussi comme un déplacement. Un second collage est une simple copie.

Les autres scènes du projet suivent quand vous enregistrez : celles qui instancient ou héritent de la scène et modifient ce nœud, ou un nœud placé dessous. Leurs sections, leurs connexions et leurs chemins prennent la nouvelle place, qu’elles soient ouvertes ou fermées. La barre d’état dit combien de scènes ont suivi. Pour revenir en arrière, annulez et enregistrez à nouveau.

Limite actuelle : pas de repli du code. La police est Menlo, en attendant JetBrains Mono, celle de Godot. Toutes les limites connues sont dans [docs/limites.md](docs/limites.md).

## Shaders

Un double-clic sur un `.gdshader` ou un `.gdshaderinc` dans **Fichiers** l’ouvre aux couleurs de l’éditeur de shaders de Godot : mots-clés et types, contrôle du flux, variables intégrées comme `ALBEDO`, appels de fonctions, nombres, commentaires et lignes `#include`. Entrée après `{` indente la ligne suivante.

Dans l’interface Godot, il s’ouvre en bas, dans **Éditeur de shader**, comme dans Godot : la vue 3D reste visible, et un script peut rester ouvert au centre. Le panneau a la disposition de Godot : les menus **Fichier**, **Édition**, **Rechercher** et **Atteindre**, avec les raccourcis de Godot, la liste des shaders ouverts et son filtre, les blocs qui se replient, la minicarte à droite, puis le zoom et la place du curseur sous le texte. Un clic droit dans la liste enregistre, ferme, déplace ou copie le chemin. Les raccourcis du code vont à l’éditeur où vous avez cliqué. Dans l’interface Workbench, il s’ouvre parmi les scripts. Pour le voir à part, ouvrez le panneau **Éditeur de shader** depuis les menus ; en le fermant, les shaders reviennent dans **Script**.

Pendant la frappe, l’aperçu fait compiler le texte par Godot lui-même, sans toucher à la scène affichée. La ligne fautive prend le fond rouge et la barre sous le texte montre le message de Godot. Cela marche pour les shaders `spatial`, `canvas_item` et `sky`. À l’enregistrement (**⌘S**), les matériaux de la scène qui utilisent ce shader prennent le nouveau code aussitôt dans la vue, comme dans Godot. Si le code enregistré a une erreur, elle va aussi dans **Sortie**, sous la forme `SHADER ERROR: res://…:LIGNE - message`. Les messages bruts que Godot écrit pendant ces compilations n’y vont pas.

Formater, la complétion et **Aller à la définition** restent réservés à GDScript : sur un shader, la barre d’état le dit.

Dans l’inspecteur, un `ShaderMaterial` ouvert montre les paramètres de son shader. Sans shader, **Nouveau shader…** demande un nom de fichier, le crée depuis le modèle de Godot, le met dans le matériau et l’ouvre. Le crayon à côté d’un shader l’ouvre aussi. Quand un shader est enregistré, l’inspecteur montre ses nouveaux paramètres.

## Bus audio

**Audio** montre les bus du projet comme Godot, un par colonne, de **Master** à gauche au dernier. Dans l’interface Godot, il est dans la barre du bas. Le fichier est celui des réglages du projet, `default_bus_layout.tres` d’habitude ; s’il n’existe pas, la première modification le crée.

- **Ajouter un bus** le crée à droite. Son nom se change en haut de la colonne, et les bus qui envoient vers lui suivent. Glissez une colonne pour déplacer son bus.
- **S** n’écoute que ce bus, **M** le coupe, **B** contourne ses effets.
- Glissez le volume ; avec **⌘**, il s’arrête sur des décibels entiers. Un double-clic permet de le taper.
- Les deux barres montrent le niveau du son joué par l’aperçu, avec un repère qui reste au plus haut.
- **⋮**, ou un clic droit, duplique le bus (**⌘D**), le supprime (**⌘⌫**) ou remet son volume à 0 dB.
- **Ajouter effet** liste ceux de Godot. La case d’un effet l’éteint. Il se glisse dans sa liste ou sur un autre bus, et **⌘⌫** le supprime. Un clic sur son nom montre ses réglages dans l’inspecteur, jusqu’à **✕** ou à la sélection d’un nœud.
- La liste du bas choisit le bus qui reçoit le son. Il doit être placé à gauche.

Le menu **⋮** du panneau crée une disposition, en charge une autre, revient à celle du projet ou enregistre sous un autre nom. Un double-clic sur une disposition dans **Fichiers** l’ouvre aussi.

Chaque geste est enregistré tout de suite, et s’entend dans les sons de l’aperçu. Après un clic dans le panneau, **⌘Z** et **⌘⇧Z** agissent sur les bus et non sur la scène.

## Dégradés et courbes

Un `Gradient` ou un `Curve` ouvert dans l’inspecteur se dessine sous sa ligne :

- cliquer dans le vide ajoute un point, et le glisser le déplace. Échap annule le glissement ;
- le clic droit retire un point. Sur la poignée d’une tangente, il la rend linéaire, puis libre à nouveau ;
- **Cmd** ou **Ctrl** accroche à la grille. **Maj** garde un point de courbe sur un axe, ou ne tourne qu’un côté d’une tangente ;
- les champs du point sélectionné sont dans la liste, pour taper une valeur exacte ou une couleur ;
- un dégradé s’inverse d’un bouton, et une courbe a les cinq préréglages de Godot.

L’éditeur envoie tous les points à Godot (`preview/ramps.gd`), qui répond avec les lignes à écrire. Le dessin est dans `host/src/ramps.rs`.

**Calculs et angles.** Un champ de nombre accepte un calcul, comme dans Godot : `2*3`, `(1,5+2)/4`, `sqrt(2)` ou `PI/2`. Une division garde ses décimales. Les propriétés que Godot enregistre en radians, comme la rotation d’un `Node2D` ou une variable `@export_range(…, "radians_as_degrees")`, s’affichent et se tapent en degrés, ainsi que leurs clés d’animation. Le code est dans `host/src/numbers.rs`.

Pendant un glissement, l’éditeur envoie `property_live`, et `preview/live_value.gd` retient les valeurs de la scène pour les rendre après Échap. Les bornes viennent des indications de Godot, lues par `preview/number_range.gd`. Le reste est dans `host/src/value_drag.rs`.

## Aperçus des ressources

Comme dans Godot, l’inspecteur montre une petite image à gauche d’un matériau, d’un mesh ou d’une texture, et **Fichiers** en montre une à la place de l’icône pour les textures et les ressources `.tres`, `.res`, `.material` ou `.mesh`. C’est Godot qui les dessine, dans l’aperçu, sans toucher à la scène : une sphère éclairée pour un matériau, le mesh cadré pour un mesh, l’image réduite pour une texture. Après une modification, son annulation ou son rétablissement, les images se redessinent, et l’ancienne reste affichée en attendant la nouvelle.

## Scènes 2D et interfaces

Ouvrez une scène avec une racine `Node2D` ou `Control` depuis **Fichiers** ou `open.sh`. La vue passe en 2D et conserve son cadrage par onglet pendant la session. Le clic sélectionne dans la vue, **Maj** ajoute ou retire un élément, le glisser droit déplace la vue, la molette zoome sous le pointeur et **F** cadre la sélection. L’inspecteur modifie les propriétés enregistrées de la scène, avec annulation et rétablissement.

Avec **Déplacer**, glissez un élément dans la vue. **Tourner** affiche une poignée au-dessus du pivot. **Échelle** affiche une poignée à droite du pivot pour un `Node2D`. Pour un `Control`, **Redimensionner** agit sur son coin inférieur droit. **Échap** annule le geste.

Un glissement depuis un endroit vide prend dans son cadre tous les nœuds entiers. Les gestes agissent ensuite sur toute la sélection, et un seul **⌘Z** les annule.

**⇧G** aimante à la grille et **⇧S** aux côtés des autres nœuds, comme dans Godot. **⌘** maintenu suspend le second. La flèche à côté de ces deux boutons ouvre les réglages : pas, décalages, rotation, échelle, arrondi au pixel. Dans l’interface Workbench, **⇧** pendant un geste aimante aussi à la grille ; dans l’interface Godot, il garde un seul axe.

Sélectionnez un `Control` local hors conteneur, puis **Ancres**. Les deux poignées règlent les coins du rectangle d’ancres par rapport au parent. L’inspecteur permet aussi de régler chacun des quatre côtés. Workbench ajuste les offsets avec les ancres pour garder le rectangle à sa place et enregistre le tout dans une seule opération d’annulation.

**Ajouter 2D** ouvre une palette de nœuds 2D et d’interface. Sélectionnez un parent local, choisissez le type, puis cliquez dans la vue pour placer le nœud au pixel le plus proche. La racine est utilisée si aucun nœud n’est sélectionné. Un `Container` dispose lui-même les `Control` ajoutés sous lui. Pour instancier une scène 2D existante, glissez-la depuis **Fichiers** sur un parent dans l’arbre.

**Disposition** propose les seize préréglages Godot pour un `Control` local hors conteneur. Les alignements conservent sa taille. Les préréglages étirés l’ajustent sur les axes concernés, et **Plein cadre** remplit le parent. Un seul **⌘Z** annule chaque préréglage.

### Redimensionner

Avec l’outil **Déplacer**, un sprite ou un `Control` seul dans la sélection a huit poignées. Un coin change deux côtés, un côté n’en change qu’un, et le côté opposé reste en place. **⇧** garde les proportions, **⌥** garde le centre, et **Échap** abandonne. Les bords suivent la grille et le magnétisme, comme un déplacement.

Un `Sprite2D` dont la région est active a un bouton de plus dans l’en-tête de la vue. Il fait changer la région au lieu de l’échelle : tirer un côté montre plus ou moins de l’image, par pixels entiers.

## Modifier un TileSet

Sélectionnez un `TileMapLayer`, puis cliquez sur **TileSet** dans la barre du bas. S’il n’en a pas encore, **Créer un TileSet** l’ajoute à la scène. Le bouton d’agrandissement du panneau donne toute la fenêtre à l’image.

- **Sources.** Glissez une image depuis **Fichiers** dans la colonne de gauche : une tuile se crée pour chaque partie qui montre quelque chose. Une scène glissée rejoint une collection de scènes.
- **Tuiles.** Cliquez sur une tuile ou entourez-en plusieurs pour les modifier ensemble. Un clic sur une case vide crée une tuile, et **⇧** avec un glissement en crée une seule grande. **Suppr** retire les tuiles choisies. Le **+** des versions ajoute une variante, qui peut être tournée ou mise en miroir.
- **Terrains.** Ajoutez un groupe et un terrain, puis peignez le centre et les bords des tuiles qui lui appartiennent. Le clic droit efface.
- **Collisions.** Un clic ajoute un point, un glissement le déplace, un clic droit le retire. **Toute la tuile** couvre la cellule. La même forme va à toutes les tuiles choisies.
- **Réglages.** La forme et la taille des cellules, les couches de collision et les données propres à chaque tuile.

Pour poser un terrain, ouvrez la palette des cellules et choisissez **Terrains**. **Raccorder** joint les cellules posées à celles d’à côté. **Chemin** ne joint que les cellules du même trait. Le pinceau, le rectangle, le remplissage et la gomme fonctionnent comme avec des tuiles.

Le `TileSet` se modifie dans la scène ou dans son propre fichier `.tres`, avec l’historique et l’enregistrement de la scène ouverte.

## Régler des particules 2D

Sélectionnez un `GPUParticles2D` ou un `CPUParticles2D` : ses particules bougent dans la vue. Le bouton des particules, dans l’en-tête de la vue, ouvre leurs outils.

- **Pause** et **Relancer** (**⌃R**).
- **Calculer la zone visible** suit les particules d’un `GPUParticles2D` pendant la durée indiquée, puis écrit `visibility_rect`. Godot ne dessine plus les particules quand cette zone sort de l’écran.
- **Émettre depuis une image** : glissez une image depuis **Fichiers**, ou cliquez pour la choisir. Les particules partent de tous ses pixels opaques, ou seulement du **bord**. Elles peuvent aller **vers l’extérieur** du dessin, ou suivre les directions **d’une image** (rouge et vert). **Couleurs de l’image** leur donne la couleur de leur pixel.
- **Convertir** change la classe du nœud, qui garde son nom, ses enfants, ses groupes et son masque.

Un `GPUParticles2D` sans matériau ne bouge pas : un bouton lui en crée un.

## Animer un sprite image par image

Sélectionnez un `AnimatedSprite2D` ou un `AnimatedSprite3D`, puis cliquez sur **SpriteFrames** dans la barre du bas. S’il n’en a pas encore, **Créer un SpriteFrames** l’ajoute.

- **Animations.** À gauche : ajouter, dupliquer, renommer, supprimer, jouer à l’ouverture de la scène, répéter ou faire l’aller-retour, et la vitesse. Un double-clic renomme, et les nœuds de la scène suivent.
- **Images.** Glissez-les depuis **Fichiers**. Glissez-les ensuite entre elles pour changer leur ordre ; **⇧** et **⌘** en choisissent plusieurs. **Durée ×** allonge ou raccourcit celles qui sont choisies.
- **Planche.** Avec **⌘**, ou par le bouton de la grille, une image s’ouvre dans une fenêtre qui devine ses cases. Glissez sur celles à prendre.
- **Lecture.** **D** joue, **A** joue à l’envers, **⇧** repart du début ou de la fin, **S** arrête. L’animation se voit dans le panneau et dans la vue.

**⌘C**, **⌘X**, **⌘V**, **⌘D** et **Suppr** agissent sur l’animation ou sur les images, selon le dernier clic.

## Choisir la région d’une texture

Dans l’inspecteur, le bouton à côté de **Region › Rect** ouvre l’image entière. Il existe pour un `Sprite2D`, un `Sprite3D`, un `NinePatchRect`, un `AtlasTexture` et un `StyleBoxTexture`. Tracez la région ou déplacez ses poignées : **⇧** garde ses proportions, **⌥** son centre. Elle s’aimante aux pixels, à une grille, ou aux **Dessins** : un clic prend alors le contour de l’un d’eux. Les marges d’un `NinePatchRect` ou d’un `StyleBoxTexture` se glissent au même endroit. **⌘Z** reste actif, et **Échap** ferme.

## Comparer avec Git

**Fenêtre › Comparaison** montre ce qui a changé dans la scène ouverte depuis son dernier commit, modifications non enregistrées comprises.

- **À gauche**, les commits qui ont modifié la scène. Cliquez sur un autre pour comparer avec lui. Les autres scènes modifiées du projet sont dessous : un clic les ouvre.
- **À droite**, chaque nœud ajouté (**A**), modifié (**M**) ou supprimé (**S**), avec ses valeurs avant et après. Un nœud renommé ou déplacé dans l’arbre reste le même nœud. Un clic le sélectionne.
- **Dans l’arbre**, les mêmes lettres au bout des lignes. Un **S** sur un parent dit qu’un de ses enfants a été supprimé.
- **Dans la vue**, l’ancienne place en rouge, ce qui est nouveau en vert et ce qui a changé en orange. **Dans la vue** les cache.

Rien n’est écrit, ni dans le projet ni dans Git.

## Nœuds du projet

**Fenêtre › Nœuds du projet** cherche dans toutes les scènes, ouvertes ou non. Tous les mots doivent correspondre :

| Écrire | Trouve |
| --- | --- |
| `lampe` | les nœuds dont le nom contient ce mot |
| `type:Light3D` | cette classe et celles qui en viennent, `class_name` compris |
| `light_energy>2` | une valeur, avec `=`, `!=`, `>`, `<`, `>=`, `<=` |
| `prop:collision_mask` | les nœuds qui ont cette propriété |
| `script:mob` `scene:hud` `group:enemies` | un script, une scène, un groupe |

Chaque ligne montre la valeur et d’où elle vient : écrite dans la scène, par défaut, ou prise d’une autre scène. Un clic ouvre la scène et sélectionne le nœud.

Pour modifier, écrivez une **Nouvelle valeur** puis **Entrée** : l’effet s’affiche sur chaque ligne. `x` est la valeur actuelle, donc `x * 1.5` augmente tout de moitié. Décochez ce qui ne doit pas changer, puis **Appliquer**. Les instances qui prennent la valeur de leur scène sont décochées au départ : modifier cette scène suffit.

Les scènes ouvertes changent dans leur onglet, les autres sur le disque. Un seul **⌘Z** annule tout, et **⇧⌘Z** le rétablit.

## Peindre des cellules

Sélectionnez un `TileMapLayer` ou une `GridMap`, puis cliquez sur le pinceau dans l’en-tête de la vue. La palette s’ouvre au-dessus de la vue : les tuiles du `TileSet`, ou les meshes de la `MeshLibrary` avec leur image. **Échap** termine.

Dans la palette, un clic choisit une tuile, et un glissement en choisit plusieurs pour peindre un motif. Une copie transparente montre ce que le prochain clic va poser. Les touches sont celles de l’éditeur de tuiles de Godot :

| Touche | Effet |
| --- | --- |
| **S** | Choisir des cellules d’un `TileMapLayer`, ou tourner le mesh d’une `GridMap` autour de Y |
| **D** | Peindre, au clic ou en glissant |
| **L** | Tracer une ligne de tuiles |
| **R** | Remplir un rectangle |
| **B** | Remplir les cellules voisines identiques, sans sortir de la zone déjà peinte |
| **P** | Prendre la tuile ou le mesh d’une cellule, ou un motif de tuiles en glissant |
| **E** | Gomme, avec chacun des outils |
| **Z**, **X** | Tourner les tuiles à gauche, à droite |
| **C**, **V** | Miroir horizontal, vertical |
| **Page ↑**, **Page ↓** | Passer à une autre couche avec le même pinceau |

Avec **Peindre**, **⇧** trace une ligne, **⌘⇧** un rectangle et **⌘** prend les tuiles.

Avec **Sélection**, un glissement choisit des cellules ; **⇧** en ajoute, **⌘** en retire. Glissez la sélection pour la déplacer. **⌘C**, **⌘X**, **⌘V** et **Suppr** agissent sur elle : après **⌘V**, un clic pose les cellules copiées, sur la même couche ou sur une autre. La sélection devient aussi le pinceau.

Le dé pose **au hasard** une des tuiles choisies dans chaque cellule, selon la probabilité que lui donne le `TileSet`. **Vide** règle combien de cellules restent libres pour une cellule posée. **⇧** ou **⌘** et un clic ajoutent une tuile au choix. Avec **Remplir**, **Partout** change aussi les mêmes tuiles qui ne se touchent pas.

Pour une `GridMap`, la barre d’outils tourne aussi le mesh autour de X ou de Z, et choisit l’étage. Une grille montre l’étage dans la vue.

Un trait, un rectangle ou un remplissage s’annule d’un seul **⌘Z**. **Échap** pendant le geste l’abandonne. Le fichier enregistré est celui que Godot écrirait, y compris le passage à `format=4` quand un `TileMapLayer` dépasse cinq cellules.

## Ouvrir et créer un projet

Lancé sans scène, GDSuite Workbench montre les projets, le dernier utilisé en premier : ceux qu’il a déjà ouverts, et ceux de la liste de Godot (`projects.cfg`), qu’il lit sans la modifier. Un projet dont le dossier a disparu n’apparaît pas. La version de Godot est en orange si ce n’est pas la 4.8.

- **Ouvrir** : tapez quelques lettres du nom ou du dossier, choisissez avec **↑** et **↓**, puis **Entrée**. Un double-clic ouvre aussi. **Ouvrir un projet…** (**⌘O**) prend un dossier, un `project.godot` ou une scène.
- **La scène ouverte** est la dernière affichée dans ce projet, sinon sa scène principale, sinon la première trouvée. Un projet sans scène propose d’en créer une.
- **Nouveau projet** (**⌘N**) demande un nom, un emplacement, un moteur de rendu, une première scène (3D, 2D ou interface) et les fichiers pour Git. Le dossier prend un nom simple, comme `mon-jeu`. Il doit être nouveau ou vide : aucun fichier n’est jamais remplacé. Le projet reçoit les réglages de départ de Godot 4.8 et son icône.

La fenêtre suit l’ouverture, puis se ferme quand l’éditeur est prêt. En cas d’échec, elle donne la raison et le journal. Dans l’éditeur, le menu **Scène** a aussi **Ouvrir un projet…** et **Nouveau projet…** : le projet s’ouvre dans une autre fenêtre.

### Rouvrir plus vite

La première ouverture d’un projet importe ses fichiers avec Godot. `open.sh` garde ensuite cet import dans `imports/`, dans le cache de Workbench, et la prochaine ouverture ne refait que le nécessaire :

- **Rien à importer** si le projet n’a pas changé, ou si seuls le contenu de scènes, de ressources, de scripts, de shaders ou de textes a changé.
- **Import des changements** si un fichier est ajouté ou supprimé, si une image, un modèle, un son ou `project.godot` change, ou si un script change de `class_name` ou de classe parente.
- **Import complet** si Godot 4.8 ou les fichiers de l’aperçu changent, ou si l’import gardé est illisible ou abîmé.

Chaque fenêtre travaille toujours sur sa propre copie temporaire. L’import est gardé avant que l’éditeur s’ouvre : une session, même interrompue, ne peut pas l’abîmer. Si l’éditeur s’arrête sur une erreur, l’import gardé de ce projet est effacé. Workbench garde ceux des 12 derniers projets et retire ceux des projets disparus. On peut effacer `imports/` sans rien perdre. `preview_cache.py` contient ces règles.

## Survivre à un plantage

**Si le Godot de l’aperçu s’arrête**, Workbench le relance et lui rend la scène telle qu’elle est, avec les modifications non enregistrées. La sélection, l’historique et les caméras reviennent aussi. Seule la modification que Godot calculait à cet instant est perdue, et la barre d’état le dit. Après trois arrêts en moins d’une minute, l’aperçu reste arrêté : la scène en est peut-être la cause. Un bandeau propose alors **Relancer l’aperçu**. En attendant, **⌘Z** et **⌘S** marchent toujours. Si l’aperçu ne répond plus pendant dix secondes sans s’être arrêté, un bandeau propose de le relancer. Il peut aussi préparer une scène lourde : dans ce cas, le bandeau part tout seul quand il répond. Le menu **Vue → Relancer l’aperçu** marche à tout moment.

**Si Workbench s’arrête**, le travail non enregistré est proposé à la prochaine ouverture du projet : les scènes de tous les onglets, leurs fichiers de ressource et le script ouvert. Le bandeau donne les noms des fichiers et l’heure. **Récupérer** les remet comme des modifications : **⌘Z** montre la version du disque, et rien n’est écrit dans le projet avant **⌘S**. **Supprimer cette copie** l’efface. Sans réponse, la proposition revient à la prochaine ouverture.

Les copies de secours sont dans `~/Library/Application Support/GDSuite Workbench/recovery/`, jamais dans le projet. Workbench les met à jour chaque seconde tant qu’il reste quelque chose à enregistrer, et les efface après un enregistrement ou une fermeture normale. `WORKBENCH_RECOVERY` donne un autre dossier.

## Suivre les changements extérieurs

Comme Godot, Workbench regarde le disque **quand sa fenêtre revient au premier plan**, après Git, un agent ou un autre éditeur. Il regarde aussi à l’ouverture.

**Sans question**, il reprend tout ce qui n’est pas en jeu : images, modèles et sons (réimportés), scènes instanciées, ressources, scripts, fichiers ajoutés ou supprimés. La scène ouverte est rechargée avec ses modifications. Un script ouvert mais non modifié est relu, comme avec le réglage par défaut de Godot.

**Une boîte de dialogue** bloque la fenêtre si une scène ouverte est plus récente sur le disque, ou si un script ou une ressource qui a des modifications non enregistrées a aussi changé. Elle nomme les fichiers et signale ceux qui ont des modifications :

- **Recharger depuis le disque** (**Entrée**) prend la version du disque pour les fichiers nommés. Leurs modifications non enregistrées et l’historique de ces scènes sont perdus. Les autres fichiers ouverts gardent les leurs.
- **Ignorer les changements extérieurs** écrit la version ouverte ici par-dessus celle du disque, comme dans Godot.
- **Annuler** (**Échap**) ne change rien. La question revient au prochain retour dans la fenêtre, ou avant un enregistrement.

Une scène ouverte puis supprimée du disque reste ouverte, et **⌘S** la recrée.

Une scène que Workbench ne peut pas lire, par exemple avec un conflit Git, n’est pas rechargée : celle qui est ouverte reste.

## Réglages du projet

Le menu **Fenêtre → Projet** ouvre les réglages du projet à la place de la vue 3D. Chaque modification est enregistrée tout de suite dans `project.godot`, comme dans Godot. Le panneau a sa propre annulation : ses flèches, ou **⌘Z** quand le dernier clic était dans le panneau.

- **Réglages** : choisissez une catégorie, ou cherchez des mots dans les noms anglais, comme `gravity 3d`. La recherche regarde aussi les réglages avancés ; **Avancés** les montre dans les catégories. Les champs sont ceux de l’inspecteur, avec la flèche qui remet la valeur par défaut. La scène principale et l’icône se glissent depuis **Fichiers**.
- **Touches** : tapez le nom d’une nouvelle action, puis **+** pour lui ajouter une touche. Appuyez sur la touche, ou cliquez dans le cadre avec un bouton de la souris. La liste **Manette, souris** propose les boutons d’une manette sans la brancher. Le nom et la zone morte se modifient dans la ligne. **Actions de Godot** montre les actions `ui_…`.
- **Autoloads** : glissez un script ou une scène depuis **Fichiers**, ou tapez son chemin. Le nom vient du fichier. **Global** permet aux scripts de l’appeler par son nom, et la flèche le charge plus tôt.

Une touche est enregistrée par sa place sur le clavier : un jeu réglé en ZQSD marche en WASD sur un clavier anglais. Workbench affiche la lettre de votre clavier.

Workbench ne change que l’entrée modifiée. Vos commentaires et les autres lignes restent, alors que Godot réécrit tout le fichier. Si un autre programme a changé le fichier pendant la modification, rien n’est écrit.

## Lancer le jeu et les tests

Le menu **Jeu** lance le projet (**F5**), la scène de l’onglet actif (**F6**) ou les tests gdtest. **F8** arrête le lancement en cours. Le jeu s’ouvre dans une fenêtre Godot indépendante. **Sortie** affiche les messages d’import, du jeu et de `gdsuite test`, ainsi que le résultat du lancement.

Workbench enregistre le script ouvert et la scène active avant de lancer. Enregistrez les autres scènes modifiées pour que le lancement utilise tous vos changements. Godot importe les ressources dans le projet d’origine avant de démarrer le jeu. Les tests utilisent les réglages `gdsuite.toml` et le Godot de Workbench. L’exécutable `gdsuite` est recherché dans `PATH`, puis dans `~/.cargo/bin`. `GDSUITE_BIN` permet de choisir un exécutable précis.

## Débogueur

Un clic à gauche d’un numéro de ligne ajoute ou retire un point d’arrêt, comme **⇧⌘B** ou **F9** sur la ligne du curseur. Un point d’arrêt suit sa ligne quand le script change. Il est gardé pour chaque projet dans `sessions.json`, hors des fichiers du projet.

Le jeu lancé par **F5** ou **F6** s’arrête aux points d’arrêt et sur les erreurs de script. Le panneau **Débogueur** s’ouvre alors en bas, et le script s’ouvre à la ligne en cours, surlignée. Un clic dans la pile d’appels montre une fonction appelante et ses variables. Les variables sont rangées en locales, membres et globales. ▸ ouvre un tableau, un dictionnaire ou un objet, et ce qui est ouvert le reste d’un pas au suivant.

| Commande | Raccourci |
| --- | --- |
| Avancer d’une ligne | **F10** |
| Entrer dans la fonction | **F11** |
| Sortir de la fonction | **⌥F11** |
| Continuer | **F12** |
| Mettre en pause | bouton du panneau ou menu **Jeu** |

Le panneau a trois onglets :

- **Arrêt** montre la pile d’appels et les variables. Le champ au-dessus des variables calcule une expression dans la fonction choisie, comme `health * 2`. Le résultat est refait à chaque pas.
- **Scène du jeu** montre l’arbre de la partie en cours et les propriétés du nœud choisi. Un nombre, un texte, une couleur, un vecteur ou une case se change pendant que le jeu tourne. Le changement ne touche ni la scène ni les fichiers.
- **Profileur** mesure le temps de chaque image et de chaque fonction une fois **Mesurer** activé. Un clic dans la courbe montre une image précise ; sinon le tableau donne la moyenne.

Ces raccourcis sont ceux de Godot. Un autre bouton fait ignorer tous les points d’arrêt. Quand un script est enregistré pendant le jeu, le jeu en cours l’utilise aussitôt, avec ses points d’arrêt à leur nouvelle place.

Workbench parle au jeu par le protocole de débogage de Godot (`--remote-debug`), sur un port libre de cette machine choisi à chaque lancement. Rien n’est ajouté au projet. Le code est dans `host/src/debugger/` : `variant.rs` lit le format binaire de Godot, `link.rs` tient la connexion, `breakpoints.rs` suit les lignes, `remote.rs` suit l’arbre du jeu, `profiler.rs` garde les mesures, `panel.rs` et `views.rs` dessinent. `tests/variants.gd` refait `variants.txt`, les valeurs écrites par Godot auxquelles un test unitaire compare la lecture.

## Export

Le menu **Jeu → Exporter le projet…** ouvre le panneau **Export** à la place de la vue 3D. Les préréglages sont à gauche, les réglages de celui qui est choisi à droite. Chaque modification est enregistrée tout de suite dans `export_presets.cfg`, le fichier de Godot. Le panneau a sa propre annulation, comme **Projet**.

- **Ajouter** propose les sept plateformes de Godot. Deux boutons dupliquent et suppriment le préréglage choisi.
- **Fichier exporté** se tape ou se choisit avec le dossier. Le chemin part du dossier du projet. S’il est vide, l’export le demande.
- **Contenu** choisit ce qui part dans le jeu : tout le projet, des scènes ou des ressources avec ce qu’elles utilisent, tout sauf une liste, ou un serveur dédié.
- **Rechercher** et **Avancés** marchent comme dans **Projet**. Une option sans effet reste cachée, comme dans Godot.
- **Exporter le jeu**, **Avec débogage** et **Pack seul (.pck)** enregistrent la scène et le script, puis lancent l’export. Les messages vont dans **Sortie**. **Montrer dans le Finder** ouvre le résultat.

Godot a besoin de ses modèles d’export, un fichier `.tpz` d’environ 1 Go. Quand ils manquent, le panneau ouvre la page de téléchargement et installe le fichier là où Godot l’attend. Ils servent alors aux deux éditeurs. Le pack seul n’en a pas besoin.

C’est votre propre Godot qui exporte (`GODOT_APP`), pas la copie utilisée par l’aperçu : il a vos modèles, vos certificats et le chemin de votre SDK Android. Les mots de passe et les clés restent dans `.godot/export_credentials.cfg`. Workbench ne les affiche pas et ne les envoie pas à l’aperçu. Il les déplace seulement avec leur préréglage.

La liste des options vient de Godot lui-même : `tests/export_options.sh` refait `preview/export_options.json`, puis compare les options cachées par `preview/export_settings.gd` à celles que Godot cache. À relancer pour une nouvelle version de Godot. Le code du host est dans `host/src/export/`.

## Sortie

Le bouton **Sortie** en bas de la fenêtre ouvre le journal du moteur d’aperçu. Il affiche aussi les avertissements et erreurs signalés par l’import initial. **Diagnostics** filtre les avertissements et erreurs, et **Copier** reprend les lignes du filtre actif. Le journal garde les 2 000 dernières lignes. Le panneau se déplace comme les autres panneaux.

Le lanceur conserve les journaux complets dans `~/Library/Logs/GDSuite Workbench`. Si le chargement échoue avant l’ouverture de la fenêtre, il propose d’ouvrir le journal correspondant.

## Périmètre

Le viewport utilise Godot 4.8 officiel dans un processus distinct. Godot lit le moteur du projet (Forward+, Mobile ou Compatibilité) et choisit le pilote avec les surcharges de la plateforme. Une modification de ces réglages dans `project.godot` redémarre l’aperçu une fois les opérations en cours terminées et restaure les modifications de scène non enregistrées. Les images passent par IOSurface. Sous Metal, Godot les copie sur le GPU. Les autres pilotes fournissent une image via la lecture du viewport.

Le lanceur importe une copie temporaire, ou y remet [l’import gardé](#rouvrir-plus-vite). Il désactive les autoloads et les addons d’éditeur de cette copie. Le viewport retire les scripts attachés avant d’ajouter les nœuds à l’arbre de prévisualisation. Le chargement Godot peut encore évaluer des ressources de script et charger les extensions du projet.

L’éditeur modifie les transformations et applique le renommage, ajoute les sections des nœuds créés ou dupliqués et retire celles des nœuds supprimés dans le texte source avec le parseur de gdsyntax. Pour les changements de structure et leur historique, Godot recharge un instantané dans la copie temporaire du projet en gardant la caméra en place. Il ne repack pas la scène et ne change ni les UID préexistants, ni les liens vers les ressources. Une édition de position touche uniquement à l’origine du transform. Pour une rotation ou un changement d’échelle, Godot calcule la base qui est prévisualisée puis enregistrée. Une sauvegarde sans édition ne déclenche aucune écriture. Si le fichier diffère de la version ouverte au moment du contrôle avant sauvegarde, l’éditeur signale un conflit. La sauvegarde remplace le fichier via un fichier temporaire dans le même dossier.

Les transformations des nœuds instanciés restent en lecture seule, sauf la racine d’une instance et ses enfants quand ils sont modifiables. L’éclairage de travail peut modifier le rendu des scènes sans environnement. Les bases cisaillées ou singulières sont en lecture seule pour la rotation et l’échelle. Une échelle est acceptée si ses trois axes sont non nuls et de même signe. La prévisualisation du gameplay et les autres plateformes restent à implémenter.

## Vérification de bout en bout

`check.sh` lance toutes les vérifications et n’affiche qu’un résumé court. Les journaux complets restent dans `.build/check/`, et `summary.txt` y donne le résultat de chaque mode.

```sh
./check.sh build        # compile une fois, comme open.sh
./check.sh build test   # la version qui tourne sans fenêtre
./check.sh unit         # tests unitaires de l’éditeur
./check.sh lint         # Clippy sur les deux versions : aucun avertissement accepté dans l’éditeur
./check.sh e2e          # tous les modes de bout en bout, trois à la fois pour quatre cœurs
./check.sh e2e shader previews   # quelques modes seulement
./check.sh e2e --changed  # les modes qui portent le nom d’un fichier modifié dans la branche
./check.sh e2e --failed   # les modes qui n’ont pas réussi la dernière fois
./check.sh e2e -j 2     # deux à la fois
./check.sh e2e --isolated  # sans rien garder d’un mode à l’autre : la référence, plus lente
./check.sh e2e --shuffle 1 # dans un autre ordre
./check.sh e2e --window # dans de vraies fenêtres, avec l’application des utilisateurs
./check.sh session open # un éditeur sans fenêtre, à piloter en ligne de commande
./check.sh layout       # ce qui est coupé, couvert ou hors d’atteinte, à trois tailles de fenêtre
./check.sh demo shader  # enregistre docs/demos/shader.gif
./check.sh leftovers    # éditeurs ou Godot laissés par les tests
./check.sh all          # build, unit, lint, layout, e2e puis leftovers
```

`WORKBENCH_PLATFORMER` donne le dossier `3d/platformer` de godot-demo-projects s’il n’est pas dans `~/Projects/gdanalyzer-corpus/godot-demo-projects`.

`check.sh e2e` compile une seule fois, puis lance chaque mode avec `WORKBENCH_STEP=prebuilt` : `open.sh` réutilise alors cette compilation au lieu de recompiler. Chaque mode a sa copie du projet, son socket, son dossier HOME temporaire et son propre groupe de processus. Au bout de 120 s, `check.sh` arrête tout le groupe. Le mode `script` mesure sa propre vitesse, il tourne donc seul, après les autres. Les plus longs commencent d’abord. Sur un Mac à 8 cœurs, les 124 modes prennent environ 3 min 30, contre 5 min 30 à 7 min 30 auparavant dans les mêmes conditions. Huit à la fois y sont plus lents que six, et des modes dépassent leurs limites de temps.

Les modes gardent deux choses les uns pour les autres, retrouvées par leur contenu. Les contrôles de Godot repartent de l’import du projet de départ, fait une fois par Godot seul : Godot n’importe ensuite que ce que le mode a changé (`tools/check_import.py`). Et Godot retrouve les shaders qu’il a déjà compilés (`tools/kept_shaders.py`). Après chaque action, un mode attend que Godot ait répondu, et non un temps fixe. `--isolated` retire tout cela. `tools/e2e_times.py` donne le temps de chaque partie d’un mode : copie, démarrage, scénario, contrôles.

Par défaut, les modes tournent sans fenêtre : `host/src/headless.rs` place l’interface sur la plateforme de test de GPUI, avec les polices et le rendu de macOS. Godot, l’analyseur et les fichiers restent les vrais. Ce code n’existe que dans la version de test, compilée à part avec la fonction Cargo `testing`. L’application des utilisateurs ne le contient pas. `check.sh session` garde un tel éditeur ouvert et le pilote par un socket : voir `AGENTS.md`.

Avec `--window`, la fenêtre s’ouvre derrière l’application active et ne prend pas le clavier : on peut continuer à travailler pendant les tests. macOS arrête de dessiner une fenêtre entièrement cachée. En test, l’éditeur dessine donc lui-même toutes les 50 ms tant que sa fenêtre est cachée.

Chaque mode attend ses conditions toutes les 50 ms et passe à l’étape suivante dès qu’elles sont remplies. Les durées de 30 à 40 s écrites dans les tests sont des limites, au-delà desquelles le test échoue, pas des attentes.

```sh
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer gizmos
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer snapping
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer global
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer planes
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer global-planes
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer selection
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer group
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer box
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer duplicate
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer rename
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer reparent
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer delete
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer create
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer optics
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer animation
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer keys
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer values
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer tracks
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer clips
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer player
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer bezier
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer curves
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer properties
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer resources
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer instances
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer inherited
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer tabs
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer level
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer collections
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer assets
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer editable
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer views
./tests/platformer.sh /chemin/vers/godot-demo-projects/3d/platformer launch
```

Le test utilise une copie du Platformer officiel. Il vérifie que le moteur de texte produit des pixels pour les libellés, puis que les trois zones restent distinctes dans une fenêtre de 820 points de large. Il attend des pixels rendus dans la vue 3D, clique sur `ExtraFloor1` dans l’arbre puis sur les boutons de l’inspecteur pour passer la position X de 19 à 19,25, tourner de 5° sur X et mettre l’échelle Y à 1,1. Après l’édition de position, il bascule en Focus puis revient à Godot 4.8 et vérifie que la sélection et la modification en cours sont conservées. Il agrandit ensuite l’inspecteur, restaure la disposition et glisse l’inspecteur dans l’arbre de scène en tant qu’onglet, puis vers le bord bas de la fenêtre, et revient à Godot 4.8. Il vérifie aussi la navigation dans les fichiers du projet. Il annule et rétablit les trois opérations, vérifie que la sauvegarde après annulation complète ne produit aucune écriture, puis enregistre. Il masque ensuite ce nœud depuis l’inspecteur et annule l’opération en conservant la sélection. Seule la ligne du transform de ce nœud doit changer dans la copie du projet. Le test ferme la fenêtre avec la commande Quitter. Un processus Godot indépendant recharge la scène sauvegardée et contrôle le transform complet du nœud ainsi que la présence de l’instance du GridMap.

Le mode `gizmos` vérifie les pixels de chaque poignée, clique et glisse dans le viewport, annule un glissement avec Échap et vérifie l’annulation unitaire des trois autres. Il contrôle ensuite les fichiers et la transformation rechargée dans Godot. Le mode `snapping` répète ce parcours avec **Maj** et vérifie les valeurs obtenues pour les trois pas. Le mode `perspective` choisit les six côtés et les deux projections dans le menu de la vue, et relit les caméras de Godot. Le mode `layers` clique, glisse et nomme des calques, puis compare la scène et `project.godot` avec les fichiers d’origine. Le mode `magnet` active le magnétisme avec **Y**, vérifie **⌘** et **⇧** pendant un glissement, règle un pas de 1,5 m et valide un geste au pointeur avec **Entrée**. Le mode `placing` pose une et deux boîtes sur un sol, accroche un sommet à un autre, une origine à un sommet, annule au clic droit, et compte les points des `Path3D` et `Path2D`. Le mode `global` démarre avec un nœud tourné et vérifie que les trois opérations suivent les axes du monde.

Les modes `planes` et `global-planes` testent les trois plans sur un nœud tourné, y compris l’accrochage des deux axes et l’annulation du glissement.

Le mode `selection` clique dans la vue 3D et vérifie l’ajout, le retrait, le remplacement et l’effacement d’une sélection, sans écriture sur le projet.

Le mode `group` vérifie les trois gizmos sur deux nœuds, le pivot partagé, l’annulation par geste et la réouverture dans Godot.

Le mode `box` contrôle les pixels du rectangle, les gestes de remplacement, d’ajout et d’annulation, ainsi que l’intersection des volumes avec un rectangle et le plan proche de la caméra.

Le mode `duplicate` ouvre le menu de l’arbre par un clic droit sur la sélection, vérifie qu’**Échap** le ferme sans toucher à la sélection, puis choisit **Dupliquer** dans ce menu. Il vérifie ensuite l’annulation et le rétablissement du groupe, puis la réouverture des copies, de leurs sous-arbres et de leurs références dans Godot.

Le mode `rename` ouvre la recherche avec **F3**, tape « renommer » et lance **Renommer** sur `ExtraFloor1`. Il appuie sur **⌫** dans le champ, qui doit le vider sans supprimer le nœud, annule avec **⌘Z**, puis rétablit par la commande **Rétablir** du menu Édition avant d’enregistrer.

Le mode `reparent` glisse `ExtraFloor1` sur `ExtraFloor2` dans l’arbre. Il vérifie Échap pendant le glissement, puis le nouveau parent, la transformation globale, l’annulation jusqu’au document d’origine, le rétablissement et la sauvegarde. Godot rouvre la scène et réenregistre le nœud à l’identique.

Le mode `delete` vérifie la suppression d’une sélection multiple, de ses enfants et de ses connexions, puis la restauration du groupe et la réouverture de la scène sauvegardée.

Un mode nommé `godot-<mode>` refait le même test dans l’interface Godot : `godot-create`, `godot-properties`, `godot-tileset`, etc. Le mode `interface` utilise l’interface Godot avec de vrais clics et ses raccourcis : filtres, flèches et yeux des arbres, signaux, panneaux du bas, onglets des scènes et outils du menu Workbench. Il démarre avec `WORKBENCH_INTERFACE=godot` ; les autres modes utilisent l’interface Workbench.

Le mode `profiles` choisit l’interface Godot puis l’interface Workbench par la barre de menus. Il vérifie à chaque fois les couleurs, la disposition et les raccourcis, puis compte les couleurs de la fenêtre à l’image : les barres doivent avoir la couleur choisie, et aucun pixel ne doit garder les couleurs de l’autre interface. Ce mode utilise la version démo, seule capable de rendre la fenêtre en image ; `platformer.sh` la choisit tout seul.

`tests/godot_shot.sh /chemin/vers/platformer sortie.png` ouvre l’éditeur Godot 4.8 sur la même scène, avec un HOME temporaire pour ne toucher ni ses réglages ni ses projets récents, sélectionne `ExtraFloor1` et enregistre une capture. Il vérifie que le fond et les panneaux de Godot ont les couleurs du thème Godot de GDSuite Workbench.

Le mode `script` attache un script à `ExtraFloor1`, ouvre celui de la racine `Stage`, clique à la fin de `func _ready() -> void:`, vérifie que le script garde les touches quand l’éditeur signale une perte de focus sans la perdre vraiment, comme au retour d’une autre application, puis tape **Entrée** et une ligne `print(…)`. Il vérifie que **W** écrit dans le script et que **⌫** n’y supprime pas de nœud, annule et rétablit avec **⌘Z** et **⌘⇧Z**, enregistre le script avec **⌘S** puis la scène. `platformer.sh` vérifie que `stage.gd` a gagné une seule ligne et que la scène n’a gagné que le script d’`ExtraFloor1`, puis Godot relit les deux scripts sans erreur et charge `ExtraFloor1` avec son script. Le test ouvre aussi le nouveau script d’`ExtraFloor1`. gdanalyzer y trouve l’avertissement de Godot sur `delta`. Le test tape ensuite `var speed: int = "fast"`, et l’erreur de Godot apparaît sur cette ligne. Il remplace cette ligne par `var count=1`, la formate avec **⌥⇧F** en `var count = 1`, annule puis rétablit le formatage et enregistre. Il vérifie enfin que la Sortie a reçu les avertissements du script, dont celui que le platformer active pour les variables sans type. Il va ensuite à la ligne 6 avec **⌘L**, cherche `pass`, vérifie que l’éditeur encadre les deux résultats, passe d’un résultat à l’autre dans les deux sens, remplace le premier par `return` avec **Entrée** puis le reste avec **⌘Entrée**. Il annule et rétablit, puis enregistre. Il va à `_process` avec **⌃⌘J** puis revient avec **⌃⌘←**. Dans `stage.gd`, un **⌘clic** sur `new_light` mène à sa déclaration. Dans `enemy.gd`, **Aller à la définition** sur `Bullet` ouvre `bullet.gd`, puis **Revenir** ramène à `enemy.gd`. Sur `is_instance_valid`, la barre d’état dit que le nom n’a pas de définition dans le projet. Enfin, dans `enemy.gd`, il tape `contact_n` et prend la variable locale `contact_normal`. Il tape ensuite `.norm` et prend `normalized()`, une méthode de `Vector3`. Il demande la liste avec **⌃Espace**, la ferme, puis annule tout : `enemy.gd` ne change pas.

Le mode `modal` passe aux raccourcis Workbench, puis tape G X 2, R Z 90 et S 2 et vérifie chaque pose. Il lance aussi **Déplacer au pointeur** depuis le menu Objet de l’en-tête de la vue 3D. Il annule un déplacement au pointeur par un clic droit, en valide un autre par un clic, enregistre, et Godot rouvre la scène avec la même transformation.

Le mode `modal-group` part d’`ExtraFloor1`, ajoute `ExtraFloor2` par ⇧clic dans la vue 3D, puis tape G X 2, R Z 90 et S 2. Il vérifie que les deux sols bougent ensemble, tournent et s’écartent autour de leur centre, puis qu’Échap annule un déplacement au pointeur. Il enregistre ensuite. Seules les deux lignes `transform` changent dans la scène, et Godot rouvre la scène avec les deux transformations.

Le mode `create` ouvre la palette avec **⌘A**, le raccourci Godot, sélectionne un cube et le place avec un clic dans la vue 3D. Comme Godot, le nœud créé reçoit une ligne `transform`, pas `position`. Il vérifie l’annulation, le rétablissement et la réouverture de la scène dans Godot.

Le mode `optics` modifie une lumière et une caméra depuis leurs contrôles, vérifie l’aperçu et l’annulation des ombres, puis recharge dans Godot la scène sauvegardée pour contrôler les propriétés.

Le mode `animation` ouvre `enemy/enemy.tscn`. Il vérifie que le panneau rejoint Sortie en onglet, choisit `walk` puis clique au milieu de la règle. Godot doit poser au moins une piste au milieu de l’animation. Le test lit et met en pause, puis arrête. Godot doit alors rendre exactement les valeurs d’origine. Il vérifie aussi qu’une sélection arrête l’aperçu, et qu’aucun fichier du projet n’a changé.

Le mode `keys` ouvre aussi `enemy/enemy.tscn`. Sur la première piste de `walk`, il supprime la quatrième clé, glisse la troisième d’un pas à sa place, puis insère une clé à l’instant libéré. Il sélectionne ensuite une clé sur chacune des deux premières pistes avec **Maj** et les glisse ensemble d’un pas. Il annule les trois opérations jusqu’au texte d’origine, les rétablit et enregistre. Seules les lignes `tracks/0/keys` et `tracks/1/keys` de `walk` doivent changer, et Godot doit relire les mêmes instants de clés.

Le mode `values` sélectionne la troisième clé de la même piste. Godot doit la décrire avec les champs X, Y et Z. Le test saisit 0,75 dans Y, puis 0,05 s dans Temps, et vérifie à chaque fois que la clé reste sélectionnée avec la nouvelle valeur. Il annule les deux opérations jusqu’au texte d’origine, les rétablit et enregistre. Godot doit relire les instants et la valeur de la clé déplacée.

Le mode `clips` crée l’animation `saut`, règle sa durée à 0,5 s et sa boucle, la renomme `bond`, duplique `walk` en `marche` puis supprime `idle`. Il annule les six opérations jusqu’au texte d’origine, les rétablit et enregistre. Les autres sections de la scène doivent rester identiques. Godot doit relire la liste des animations, les réglages de `bond`, les pistes de `marche` et l’autoplay.

Le mode `calls` ouvre une scène avec un script, deux lecteurs de son et une animation. Il ajoute une piste de méthode, choisit une méthode du script, tape des arguments faux puis justes. Il ajoute une piste de son, en coupe un, en dépose un autre depuis **Fichiers**, lit l’animation sans bruit et compte les sons, puis la duplique. Godot joue ensuite la scène : la méthode doit recevoir ses arguments et le son doit partir. Il l’enregistre à nouveau, ligne pour ligne.

Le mode `player` ouvre `stage/stage.tscn`, qui n’a pas de lecteur. Il ajoute un AnimationPlayer, puis lui crée l’animation `apparition`. Il annule les deux opérations jusqu’au texte d’origine, les rétablit et enregistre. Le fichier ne doit recevoir que des lignes ajoutées. Godot doit relire le lecteur avec sa bibliothèque par défaut et l’animation.

Le mode `bezier` sélectionne `RayFloor`, ajoute à `walk` une courbe de Bézier sur `target_position:y` et y pose une clé. Il allonge la poignée de sortie à 0,5 s, passe la clé en mode Miroir puis règle la hauteur de la poignée de sortie à 0,2. Godot doit alors placer la poignée d’entrée à (-0,5 ; -0,2). Le test annule les cinq opérations jusqu’au texte d’origine, les rétablit et enregistre. Godot doit relire la courbe, ses poignées et le mode Miroir.

Le mode `curves` ajoute la même courbe et y pose deux clés, à 0 s et à 0,8 s. Il ouvre **Courbes**, puis glisse la seconde clé avec de vrais événements de souris : d’un pas vers la droite et de 30 points vers le haut. Godot doit décrire la clé au temps aligné sur le pas et à la valeur que donne la vue. Le test passe la clé en mode Miroir. Il commence ensuite à glisser la poignée d’entrée et appuie sur **Échap** : aucune modification ne doit partir. Il glisse de nouveau la poignée, et Godot doit placer la poignée de sortie à l’opposé. Le test annule les six opérations jusqu’au texte d’origine, les rétablit et enregistre. Seul le bloc des pistes de `walk` doit changer. Godot doit relire les temps, les valeurs et les poignées des deux clés, et le mode Miroir. Des tests unitaires vérifient la conversion entre valeurs et pixels, le tracé des segments, la détection des clés et des poignées sous le pointeur et le calcul d’un glissement.

Le mode `properties` attache d’abord à `ExtraFloor1` un petit script avec des variables exportées, puis sélectionne ce nœud dans `stage/stage.tscn`. Godot doit lister les classes `MeshInstance3D` et `GeometryInstance3D`, avec `cast_shadow` en liste modifiable et `extra_cull_margin` en nombre, sans la position ni le transform. Le test choisit Désactivée pour l’ombre, saisit 2,5 dans la marge puis remet l’ombre à sa valeur par défaut, ce qui retire sa ligne. Dans la section du script, il saisit 3,5 dans `speed`, choisit `ANGRY` pour `mood` puis revient à `CALM`. Il annule les six opérations jusqu’au texte d’origine, les rétablit et enregistre. Seules les lignes `extra_cull_margin = 2.5` et `speed = 3.5` doivent s’ajouter, dans l’ordre de Godot. Godot doit relire la marge, l’ombre et les deux variables, et réenregistrer le nœud à l’identique.

Le mode `resources` sélectionne `ExtraFloor1`. Godot doit proposer `StandardMaterial3D` pour **Material Override**, montrer le maillage `floor.res` en lecture seule et ne pas confondre la surbrillance de la sélection avec un matériau de la scène. Le test crée le matériau, vérifie qu’il s’ouvre, saisit `#FF0000` dans sa couleur puis 0,5 dans sa métallicité. Il annule les trois opérations jusqu’au texte d’origine, les rétablit et enregistre. Le fichier ne doit recevoir que la section du matériau, avant les nœuds, et sa ligne dans `ExtraFloor1`. Godot doit relire le matériau rouge et métallique, et réenregistrer le nœud et le matériau à l’identique. Des tests unitaires vérifient l’écriture dans une ressource, la création d’une ressource dans un nœud ou dans une autre ressource, et l’affichage en retrait.

Le mode `new-resource` part d’un `MeshInstance3D` sans maillage. Les classes proposées pour **Mesh** doivent être celles du menu de Godot, dans le même ordre. Le test filtre la liste, la ferme avec Échap, puis crée un `BoxMesh` d’un clic. Il crée ensuite au clavier une `NoiseTexture3D` dans la correction des couleurs de l’`Environment` d’une caméra, qui accepte plus de 16 classes. Chaque création est annulée, rétablie, puis enregistrée. Une lumière ne doit pas proposer les textures que Godot lui refuse. Une variable de script de type `Resource` reçoit un `BoxMesh`, dont la taille change. Godot relit les deux ressources et réenregistre la scène à l’identique.

Le mode `sliders` ouvre une scène avec un shader borné, un dégradé et un script. Il glisse, choisit une couleur, lit la couleur de la boîte pendant le geste, et remet les valeurs par défaut. Sa scène ne doit pas changer.

Le mode `batch` cherche dans quatre scènes, essaie une valeur, l’écrit, l’annule et la rétablit au clavier, puis calcule une variable de script. À la fin, seules les lignes demandées doivent avoir changé dans les fichiers.

Le mode `compare` crée un dépôt Git de deux commits et change deux scènes. Avec de vrais clics, il vérifie chaque différence dans la liste et ce que Godot dessine, modifie et annule, puis remonte à un commit qui utilisait une scène supprimée. Le projet et le dépôt ne doivent pas changer.

Le mode `tileset` part d’un `TileMapLayer` vide. Avec de vrais clics, il crée un `TileSet`, y glisse une image depuis **Fichiers**, règle ses couches, peint un terrain sur ses tuiles, dessine et déforme une collision, modifie une tuile, sa version en miroir et une grande tuile. Il modifie ensuite un `TileSet` enregistré dans son propre fichier et pose son terrain sur une carte. Godot réenregistre enfin les deux scènes et le `TileSet` : les lignes doivent être les mêmes.

Le mode `sprites` crée les animations d’un sprite à partir d’une planche et d’une image, les joue, les réordonne, les copie et les renomme, puis modifie un `SpriteFrames` enregistré dans son propre fichier. Le mode `region` trace, tape et annule la région d’un sprite, prend un dessin d’un clic, puis règle les marges d’un `NinePatchRect` et la région d’un `AtlasTexture`. Dans les deux, Godot réenregistre les fichiers : les lignes doivent être les mêmes.

Le mode `tree` renomme deux nœuds ensemble, change le type de nœuds avec et sans script, enregistre une branche comme scène, donne un nom unique et change la racine. Godot réenregistre les deux scènes : les lignes doivent être les mêmes, et l’animation doit toujours viser le même nœud.

Le mode `resize` tire les poignées d’un sprite, d’un sprite tourné et d’un `ColorRect`, avec **⇧**, **⌥** et **Échap**, puis celles d’une région. Godot réenregistre la scène : les lignes doivent être les mêmes.

Le mode `particles` crée un matériau de particules, calcule leur zone visible pendant qu’elles bougent, les fait partir du bord d’une image, puis convertit chaque sorte dans l’autre. Il écrit aussi un masque dans le fichier d’un matériau. Godot réenregistre la scène et ce fichier : les lignes doivent être les mêmes.

Le mode `cells-edit` trace des lignes, choisit, déplace, coupe et colle des cellules sur deux couches, pose des tuiles au hasard, remplit partout et prend un motif dans la vue. Godot réenregistre la scène : les lignes doivent être les mêmes.

Le mode `cells` ouvre une scène avec un `TileMapLayer`, puis une autre avec une `GridMap` du Platformer. Avec de vrais clics, il peint, remplit, gomme, pose un motif, le tourne et prend une tuile dans la vue, puis pose des meshes sur deux étages. Godot rouvre les deux scènes, compte les cellules et les enregistre à nouveau : les fichiers doivent être les mêmes, ligne pour ligne.

Le mode `project` ouvre le panneau **Projet**. Il cherche des réglages, en modifie quatre, annule et rétablit, crée une action avec des touches, un clic et une gâchette, puis ajoute et déplace deux autoloads. Un Godot indépendant lance ensuite le projet et vérifie chaque valeur. Dans `project.godot`, seules trois lignes d’origine peuvent avoir changé, et les entrées doivent être dans l’ordre où Godot les écrit.

Le mode `files` gère des fichiers avec de vrais clics et glissers : un dossier créé, le dossier `coin` déplacé dedans, une texture et la scène ouverte renommées, un script créé puis mis dans une corbeille propre au test, et une scène créée. Ensuite, chaque fichier du projet est comparé à l’original : seuls les liens attendus ont changé. Un Godot indépendant importe le projet et charge le jeu avec les scènes déplacées.

Le mode `import` règle l’import de trois fichiers avec de vrais clics dans **Fichiers** et **Import** : une texture, un son et un modèle. Il vérifie que rien n’est écrit avant **Réimporter**, puis que le Godot de l’aperçu montre la texture à sa nouvelle taille. Une image abîmée doit laisser le projet intact, et une image ajoutée pendant le test doit être importée. Seuls les cinq fichiers attendus peuvent avoir changé. Un Godot indépendant importe ensuite le projet et vérifie la taille, la compression, le son et le modèle ; les `.import` doivent rester les mêmes, octet pour octet.

Le mode `model` règle les éléments de `enemy.glb` : collision, maillage, matériau, animations, avec annulation et rétablissement, puis réimporte deux fois. Seuls le `.import` et les cinq fichiers créés doivent changer dans le projet. Un Godot indépendant importe ensuite le projet, vérifie chaque réglage dans le modèle chargé et n’a rien à réécrire dans le `.import`. Il compare aussi les noms de la liste à ceux de son propre importateur, sur un modèle qui porte toutes les terminaisons spéciales (`-col`, `-rigid`, `-noimp`…).

Le mode `late` ouvre un aperçu qui répond 300 ms trop tard à chaque sélection, et agit sans attendre : dupliquer, supprimer, modifier dans l’inspecteur, après un clic dans l’arbre ou dans la vue. Il vérifie que l’action vise le dernier nœud choisi, même pendant un rechargement, un changement d’onglet ou un redémarrage de l’aperçu. Il enchaîne aussi, en 3D puis en 2D, des touches et des clics plus rapides que Godot : renommer, annuler, enregistrer, Échap, un autre clic, et une réponse perdue. `tests/late_answers.py` ajoute ce retard à la copie de l’aperçu du test : l’éditeur n’en contient aucun.

Le mode `external` écrit dans le projet comme le ferait Git : scène instanciée, script, nouvelle image, fichier supprimé, scènes ouvertes modifiées. Il répond à la boîte avec de vrais clics et touches, et vérifie les trois choix, un conflit Git et les fichiers du projet.

Le mode `classes` ajoute, déplace et supprime des classes `class_name`, par un autre programme et dans Workbench. Il vérifie que l’inspecteur montre leurs variables et qu’un nœud non enregistré survit à chaque relance. Il ajoute aussi des variables `@export` à des scripts déjà connus, qui doivent apparaître sans relance. Godot importe ensuite une copie du projet, et sa liste des classes doit être identique.

Le mode `daily` copie un nœud dans une autre scène, le monte, le descend, le coupe et le colle sous un nœud puis à côté. Il enregistre deux scènes d’un coup, puis une sous un autre nom, et ouvre trois fichiers par leur nom. Seules ces scènes doivent avoir changé, et un Godot indépendant y retrouve le nœud collé avec son mesh.

Le mode `scripts` travaille sur plusieurs scripts à la fois, avec de vrais clics et touches. Il cherche un nom dans tout le projet, ouvre un résultat, remplace le nom partout, puis reprend le remplacement. Il ouvre ensuite trois scripts, tape dans deux, en enregistre un puis tous, et les ferme. Dans le projet, seules les lignes enregistrées doivent s’être ajoutées.

Le mode `crash` tue trois fois le Godot de l’aperçu, puis Workbench lui-même, avec deux scènes et un script non enregistrés. Il vérifie que la scène, la sélection et les caméras reviennent, que le bandeau relance l’aperçu, et qu’une seconde ouverture retrouve le travail, l’annule, le rétablit et l’enregistre. Aucun autre fichier du projet ne change. Ses copies de secours vont dans un dossier temporaire.

Le mode `debugger` lance un vrai jeu dans une petite fenêtre qui ne prend pas le clavier. Avec de vrais clics et touches, il s’arrête à un point d’arrêt, entre dans une fonction et en sort, lit des variables, un dictionnaire et un nœud, change les points d’arrêt, met en pause et enregistre un script modifié. Il finit par une erreur de script, qui doit arrêter le jeu sur sa ligne. Le projet ne doit contenir aucun point d’arrêt, et la scène ne doit pas changer.

Le mode `export` part d’un HOME temporaire, sans modèle d’export. Il installe de petits faux modèles, règle des préréglages, les copie, les supprime et exporte pour Linux. Le script vérifie ensuite que le pack tourne dans un Godot indépendant, qu’il ne contient pas les scènes non choisies, que seul `export_presets.cfg` a changé dans le projet, et que Godot réécrit ce fichier à l’octet près.

Le mode `start` ouvre la fenêtre des projets avec un HOME à lui, qui contient un projet connu de Workbench, un projet sans scène connu de Godot seul et un dossier disparu. Avec de vrais clics, il parcourt et filtre la liste, essaie de créer un projet sur un dossier occupé, puis en crée un. L’éditeur qui s’ouvre vérifie la scène et rouvre la fenêtre depuis son menu. Le projet est aussi ouvert par son dossier seul. Un Godot indépendant le charge et réécrit `project.godot` et `main.tscn` : les fichiers doivent être les mêmes, octet pour octet.

Le mode `assets` sélectionne `ExtraFloor1`. Il ouvre le dossier `coin` dans Fichiers et glisse `coin_material.tres` sur **Material Override**, avec de vrais événements de souris : la scène doit recevoir sa ligne `[ext_resource]`. **×** vide ensuite l’emplacement, et la ligne du fichier doit disparaître avec lui. Le test crée un `StandardMaterial3D`, puis glisse `stage/tiles_albedo.webp` sur sa texture d’albédo. Il enregistre ce matériau dans `stage/floor_material.tres`. Une fixture fait partager à `ExtraFloor1` et `ExtraFloor2` un même matériau vert en `material_overlay` : le test le rend unique pour `ExtraFloor1`. `ExtraFloor1` garde aussi ce matériau en `surface_material_override/0` : avec le matériau du fichier en `material_override`, Godot 4.8 affiche « Parameter "material" is null » quand l’aperçu libère l’ancienne scène ([godotengine/godot#85817](https://github.com/godotengine/godot/issues/85817)). L’aperçu vide donc les emplacements de matériaux avant de libérer une scène, et le test échoue sans cela. Le matériau enregistré reste ouvert : le test saisit `#FF0000` dans sa couleur, glisse `stage/tiles_rough.webp` sur sa texture de rugosité et crée un `StandardMaterial3D` dans son **Next Pass**. Seul `floor_material.tres` doit changer, pas la scène. Il annule les neuf opérations jusqu’aux textes d’origine, les rétablit et enregistre. Seuls `stage.tscn` et le nouveau `floor_material.tres`, avec ses textures, sa couleur rouge et son next pass, doivent changer. Un Godot indépendant rouvre la scène et vérifie le fichier du matériau, ses textures, sa couleur, son next pass et la copie verte propre à `ExtraFloor1`. Il réenregistre le matériau : le fichier doit être ligne pour ligne ce que Godot écrit, aux identifiants et uid près (lancé comme un jeu, Godot ne connaît pas l’uid des images importées, que l’éditeur écrit). Comme pour le mode `level`, il réenregistre la scène et l’original : le fichier doit être ligne pour ligne, et dans le même ordre, ce que Godot écrit lui-même.

Le mode `collections` reprend le script du mode `properties`, avec en plus un tableau `waypoints: Array[Vector3]` vide, un tableau compacté `tags` qui contient `sol`, une variable `cible: Node3D` et un dictionnaire `stats: Dictionary[String, int]` vide. Il saisit `../Reflection1` dans la variable `target`, puis glisse `Reflection2` depuis l’arbre de scène sur le champ `skeleton`, avec de vrais événements de souris : Godot doit écrire `../Reflection2`. Il ouvre `waypoints`, passe sa taille à 2 et saisit 3 dans le Y du second élément. Il ouvre `tags` et remplace `sol` par `pont`. Il retire le premier élément de `waypoints` avec **×**, puis glisse `GridMap` sur `cible`. Il ouvre `stats`, ajoute la clé `vie`, qui vaut 0, puis la passe à 3. Il passe un `gardes: Array[Node3D]` à deux éléments et glisse `GridMap` sur le second. Il ouvre `grille`, un tableau qui contient `[1, 2]`, puis ce tableau intérieur, et remplace 2 par 5. Il ajoute la clé `Vector2i(1, 2)` à `points: Dictionary[Vector2i, String]`. Il annule les treize opérations jusqu’au texte d’origine, les rétablit et enregistre. Seule la section d’`ExtraFloor1` doit changer : son en-tête reçoit `node_paths=PackedStringArray("cible", "gardes")` à la fin, les lignes `skeleton` et `tags` sont remplacées, et `target`, `waypoints`, `cible`, `stats`, `gardes = [null, NodePath("../GridMap")]`, `grille = [[1, 5]]` et `points` s’ajoutent, dans l’ordre de Godot. Godot doit rouvrir la scène, résoudre les chemins, la variable `cible` et le tableau de nœuds, retrouver les tableaux et les dictionnaires, et réenregistrer le nœud à l’identique. Comme Godot, la fixture écrit `tags = PackedStringArray("sol")` dans la scène : Godot enregistre toujours un tableau compacté qu’un script remplit, car il ne sait pas le comparer à la valeur par défaut.

Le mode `instances` ouvre le dossier `coin` dans Fichiers et glisse `coin.tscn` jusqu’au milieu de la vue 3D avec de vrais événements de souris. La nouvelle instance `Coin` doit être sélectionnée et sa racine modifiable. La scène de la pièce met `input_ray_pickable` à Non, alors que la classe dit Oui : le test passe la propriété à Oui, ce qui ajoute une surcharge, puis revient à Non, ce qui doit la retirer. Il annule les trois opérations jusqu’au texte d’origine, les rétablit et enregistre. Il glisse aussi `coin.tscn` sur `ExtraFloor1` dans l’arbre. Le test vérifie la sélection de `Coin2`, sa transformation d’origine, les refus de dépôt, puis l’annulation, le rétablissement et l’enregistrement. Les deux instances partagent la ligne `ext_resource` de la pièce. Godot vérifie le nom, l’ordre des sections et le texte réenregistré. Des tests unitaires vérifient l’uid, le placement de la ligne de ressource et la réutilisation de cette ligne.

Le mode `inherited` ouvre une scène héritée de la pièce avec un enfant local sous `Circle`. Il change la marge de rendu de `Circle` depuis l’inspecteur, remet la valeur de base, annule et rétablit l’édition. Il change aussi sa position et la rétablit, puis crée une scène héritée depuis **Fichiers**. Un second Godot 4.8 rouvre et réenregistre les deux scènes pour comparer leur contenu.


Le mode `tabs` masque `ExtraFloor1` dans le stage sans enregistrer, puis ouvre `coin/coin.tscn` dans un onglet. Godot doit montrer la pièce, avec un historique vide, pendant que le stage garde sa modification. Le test masque `Circle` et enregistre : seul `coin.tscn` doit changer sur le disque. Il masque encore `GlowSprite`, puis clique sur l’onglet du stage, qui doit retrouver sa sélection, sa modification et son historique. Avant cela, l’onglet de la pièce passe `metallic` à 0,5 dans `coin_material.tres` sans enregistrer : le stage doit afficher cette version et refuser de modifier le fichier, en nommant l’onglet de la pièce. Une annulation ne touche que le stage. Le test ferme ensuite la pièce modifiée : le premier clic sur **×** prévient, le second ferme, et l’aperçu doit retrouver `coin_material.tres` tel qu’il est enregistré. Le test démarre avec une session où la pièce était ouverte avant le stage : son onglet doit être là avant toute action. À la fin, il rouvre la pièce, clique sur l’onglet du stage puis glisse l’onglet de la pièce sur `ExtraFloor1` : le stage reçoit une instance de la pièce, que le test annule. Seul `coin.tscn` a changé, d’une ligne `visible = false` dans `Circle`, et la session garde le stage et la pièce, sans toucher à celle d’un autre projet.

Le mode `views` clique sur le bouton des vues dans l’en-tête de la vue 3D. Godot doit annoncer deux vues côte à côte, perspective et dessus, puis quatre, avec la face et la droite. Le test clique dans un coin de la vue de dessus, qui doit devenir active, puis demande à Godot un point de cette vue où se trouve `ExtraFloor1` et clique dessus : la sélection doit passer par la caméra orthographique. Godot doit ensuite retrouver les couleurs du gizmo dans l’image des trois autres vues. Il fait glisser la poignée X du gizmo dans cette vue : seule l’origine X du nœud doit changer. Il fait regarder la vue de dessus par `ViewsCamera`, une caméra de la scène : seule cette vue doit en reprendre la place et l’objectif. Un clic dans la vue en perspective doit l’activer, sans aperçu caméra, pendant que la vue de dessus garde le sien. Il revient à une vue et enregistre. Seule la ligne `transform` d’`ExtraFloor1` doit changer dans le fichier.

Le mode `editable` ajoute au stage une instance `Coin` de `coin/coin.tscn`, écrite comme Godot l’écrit. Il sélectionne la pièce et clique sur **Enfants modifiables** : la scène doit se terminer par `[editable path="Coin"]`, et Godot doit déclarer `Circle` modifiable. Il sélectionne `Circle` et saisit 2,5 dans **Extra Cull Margin** : une section de surcharge doit apparaître juste après la pièce, avec l’index et l’identifiant de `Circle`. Il masque `Circle`, remet la marge à 0, puis l’affiche de nouveau : la section doit disparaître. Il déplace `Circle` d’une unité, ce qui ajoute une ligne `transform`, puis le ramène : la section doit disparaître encore. Il annule les sept opérations jusqu’au texte d’origine, en rétablit quatre et enregistre. Seules la section de `Circle` avec `visible = false` et la ligne `[editable]` doivent être ajoutées. Un Godot indépendant rouvre la scène, vérifie que `Circle` est masqué et que les enfants sont modifiables, puis réenregistre la scène et l’original : le fichier doit être ligne pour ligne ce que Godot écrit.

Le mode `level` monte un petit niveau dans `stage/stage.tscn` avec de vrais gestes : il passe aux raccourcis Workbench par le menu Fenêtre, crée un cube depuis la palette ouverte par **⇧A**, lui donne un nouveau matériau rouge, glisse `coin.tscn` depuis Fichiers, surcharge `input_ray_pickable` de la pièce, puis saisit 24 dans sa position X et enregistre. Le fichier ne doit recevoir que des lignes ajoutées. Un Godot indépendant rouvre le niveau et vérifie le cube rouge et la pièce. Il réenregistre ensuite le niveau et la scène d’origine : le niveau doit être, ligne pour ligne et dans le même ordre, ce que Godot écrit lui-même, en dehors des identifiants générés et des lignes que Godot déplace aussi dans la scène d’origine.

Les modes d’animation utilisent une fenêtre de 1 240 × 760 points pour que le panneau garde sa hauteur par défaut.

Le mode `tracks` sélectionne `RayFloor`, ajoute une piste de position à `walk`, y pose une clé, passe son interpolation à Proche, la remonte d’un cran puis supprime la première piste. Il annule les cinq opérations jusqu’au texte d’origine et les rétablit. Il filtre ensuite les propriétés de `RayFloor` avec `target pos`, ajoute une piste `target_position`, y pose une clé et enregistre. Seul le bloc des pistes de `walk` doit changer. Godot doit relire l’ordre des pistes, la piste de position, son interpolation, une clé égale à la position du nœud, et la piste `target_position` avec sa valeur.

### Démos

`./tests/demos.sh /chemin/vers/godot-demo-projects/3d/platformer [mode…]` relance les tests avec la fonction Cargo `testing` et écrit un GIF par mode réussi dans `docs/demos`, que Git ignore : les démos publiées sont les fichiers de la release `workbench-demos`. Avec `--test` en premier argument, `open.sh` compile cette variante dans un dossier séparé. Seuls les tests et `check.sh session` le passent : sans lui, `open.sh` ignore `WORKBENCH_HEADLESS` et `WORKBENCH_DEMO_DIR`. La fenêtre passe à 1 240 × 760 points, une image est prise avant et après chaque geste de test et à chaque changement de statut, et un disque blanc marque les clics. `WORKBENCH_DEMO_SHEET=1` ajoute une planche PNG des images pour la relecture.

## Suivre les outils de Godot

`godot-tools.toml` dit, pour chaque outil de l’éditeur Godot, si nous l’avons, et avec quel test. `host/src/actions.toml` a une ligne par action : notre commande, ses éléments dans Godot, ses raccourcis et la façon de la rejouer. `./check.sh godot` les compare à la liste gardée dans `godot/`, sans avoir besoin de Godot : un outil oublié, une commande ou un test qui n’existe pas le font échouer. `tools/godot_tools.py page` écrit ensuite [la page de couverture](docs/couverture.md).

Chaque lundi, GitHub compare la dernière version stable de Godot avec celle que nous suivons. S’il y a une différence, une issue donne les outils ajoutés, retirés ou renommés, les raccourcis et les réglages par défaut modifiés, et ceux de nos outils dont le code a changé dans Godot. Pour passer à cette version : changez `tag` dans `godot-tools.toml`, lancez `python3 tools/godot_tools.py record --godot <Godot>`, puis classez ce que `check` signale.

## Licence

MIT ou Apache-2.0, au choix, comme le reste de GDSuite. Les fichiers repris d’ailleurs gardent la leur :

- `host/icons/godot` : les icônes de l’éditeur Godot, sous [licence MIT](host/icons/godot/LICENSE.txt).
- `host/src/node_docs.json` : des descriptions raccourcies de la référence des classes de Godot et de sa traduction, sous la [licence MIT de Godot](host/icons/godot/LICENSE.txt).
- `host/src/fonts` : la police Inter, sous [licence SIL OFL 1.1](host/src/fonts/Inter_LICENSE.txt).
