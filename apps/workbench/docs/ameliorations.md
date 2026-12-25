# Améliorations prévues

Cette page liste ce qu’on pourrait améliorer dans GDSuite Workbench en dehors de L6 (le moteur Rust). Elle date du 22 décembre 2026. Cochez un point dans le commit qui le termine. Les manques précis, domaine par domaine, restent dans [limites.md](limites.md).

## 1. À faire d’abord

- [x] **Ouvrir plus vite**. Workbench garde l’import de Godot d’une ouverture à l’autre. Rouvrir un vrai projet prend 3 à 3,7 s, contre environ 7 s avant. Voir [Rouvrir plus vite](../README.md#rouvrir-plus-vite).
- [x] **Survivre à un plantage**. L’aperçu Godot qui s’arrête est relancé avec la scène non enregistrée. Si Workbench s’arrête, la prochaine ouverture propose de récupérer le travail. Voir [Survivre à un plantage](../README.md#survivre-à-un-plantage).
- [x] **Suivre les changements extérieurs**. Au retour dans la fenêtre, Workbench reprend les fichiers modifiés ailleurs et demande quoi faire des scènes ouvertes, comme Godot. Voir [Suivre les changements extérieurs](../README.md#suivre-les-changements-extérieurs).

## 2. Confort quotidien

- [x] **Scripts** : chercher dans tous les fichiers, avec **⇧⌘F**, et y remplacer.
- [x] **Scripts** : ouvrir plusieurs scripts à la fois, en onglets.
- [x] **Scripts** : compléter les chemins après `$` et les noms d’actions.
- [x] **Scripts** : accélérer la complétion. Une frappe sur 5 000 lignes prend 2,4 ms au lieu de 18 ms, et 5 ms au pire au lieu de 66 ms.
- [x] **Renommage** : les scripts suivent quand on renomme un nœud, et ce qui reste à vérifier va dans Sortie.
- [x] **Changement de parent** : les scripts suivent aussi quand un nœud passe sous un autre parent.
- [x] **Fichiers** : agir sur plusieurs fichiers à la fois, annuler un déplacement avec **⌘Z**, afficher de grandes vignettes.
- [x] **Inspecteur** : calculer `2*3` dans un champ, afficher les angles en degrés partout.

## 3. Ce qui oblige encore à ouvrir Godot

- [x] **Jeu en cours** : voir et modifier son arbre de scène, évaluer une expression, utiliser le profileur. Voir [Débogueur](../README.md#débogueur).
- [x] **Tuiles** : éditeur de `TileSet` et terrains automatiques. Voir [Modifier un TileSet](../README.md#modifier-un-tileset).
- [x] **Animation** : pistes de méthode et d’audio. Voir [Méthodes et sons](../README.md#méthodes-et-sons).
- [x] **Import** : fenêtre avancée des modèles 3D. Voir [Contenu d’un modèle](../README.md#contenu-dun-modèle).

## 4. Se démarquer de Godot

- [x] **Modifier en lot** : chercher des nœuds dans tout le projet, voir l’effet avant d’appliquer, puis tout annuler d’un coup. Voir [Nœuds du projet](../README.md#nœuds-du-projet).
- [x] **Comparer deux versions d’une scène** : montrer les différences avec Git dans l’arbre et la vue, plutôt qu’en texte. Voir [Comparer avec Git](../README.md#comparer-avec-git).

## 5. Le partager

À faire seulement si on veut d’autres utilisateurs.

- [ ] **App autonome et signée**. Aujourd’hui, elle dépend du dossier de code, de GDSuite et de Godot à des emplacements précis, et se compile sur place.
- [ ] **Licence** : il n’y en a pas à la racine, alors que le projet se veut open source.
- [ ] **Tests automatiques** sur GitHub.

## Ordre conseillé

Le groupe 1, puis la recherche dans les fichiers et les scripts multiples, puis l’arbre du jeu en cours. Ce qui gêne pendant l’utilisation sur un vrai projet passe avant cette liste.
