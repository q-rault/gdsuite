# Les actions de la scène, avec leurs arguments

Une action est une valeur : un nom, des cibles et des arguments. L’interface, une session et un
agent passent par le même code. On peut en enchaîner plusieurs, les voir avant de les
appliquer, puis les annuler ensemble.

## La forme

```json
[
  {"action": "create", "class": "SpotLight3D", "parent": "Jardin", "name": "Phare", "as": "phare"},
  {"action": "set_property", "node": "@phare", "property": "light_energy", "value": 4},
  {"action": "rename", "node": "Maison", "name": "Villa"},
  {"action": "reparent", "node": "@phare", "parent": "Villa"}
]
```

| Action | Arguments |
| --- | --- |
| `create` | `class`, `parent`, puis `name` et `as` au choix |
| `rename` | `node`, `name` |
| `reparent` | `node`, `parent` |
| `set_property` | `node`, `property`, `value` |
| `transform` | `node`, puis au moins un de `position`, `rotation` et `scale` |
| `duplicate` | `nodes`, puis `as` au choix |
| `delete` | `nodes` |

- **Les cibles sont toujours dites.** Rien ne dépend de la sélection, du panneau actif ni de la vue.
- Un chemin part de la racine, qui s’écrit `.`. Il désigne la scène **telle que les actions d’avant la laissent** :
  après `rename Maison` en `Villa`, on écrit `Villa/Lampe`.
- `as` donne une étiquette au nœud créé, et `@phare` le désigne ensuite, même renommé ou déplacé.
  `@phare/Ampoule` désigne son enfant. Godot interdit `@` dans un nom : une étiquette ne cache jamais un nœud.
- `value` a la forme que l’inspecteur envoie déjà : un nombre, un texte, `[x, y, z]`, `[r, v, b, a]`,
  `{"node": "@phare"}` pour un nœud. `material›albedo_color` entre dans une ressource de la scène.
  Une [ressource](#mettre-une-ressource-dans-une-propriété) est `{"new": "BoxMesh"}`, `{"file": "res://mur.tres"}` ou `null`.
- `nodes` est une liste, même pour un seul nœud. Un nœud et son enfant comptent pour un : l’enfant suit. Le même
  nœud dit deux fois est une erreur.
- Un argument inconnu ou oublié est une erreur. Un nom déjà pris reçoit un numéro, comme dans Godot, et la
  réponse donne le vrai chemin.

## Placer, dupliquer, supprimer

```json
[
  {"action": "create", "class": "OmniLight3D", "parent": "Jardin", "name": "Phare", "as": "phare"},
  {"action": "transform", "node": "@phare", "position": [1, 2.5, -3], "rotation": [0, 90, 0]},
  {"action": "duplicate", "nodes": ["@phare"], "as": ["copie"]},
  {"action": "transform", "node": "@copie", "position": [4, 2.5, -3]},
  {"action": "delete", "nodes": ["@phare"]}
]
```

**`transform`** prend les valeurs que l’inspecteur montre. Le repère est celui du **parent**, jamais celui du monde. Une partie qui
n’est pas dite ne change pas.

| | 3D | 2D |
| --- | --- | --- |
| `position` | `[x, y, z]` | `[x, y]`, en pixels |
| `rotation` | `[x, y, z]`, en **degrés** | un nombre, en **degrés** |
| `scale` | `[x, y, z]`, non nuls et de même signe | `[x, y]` |

- C’est une action à part, et non `set_property`, parce que l’inspecteur ne fait pas la même chose dans les deux cas. Une scène ne
  garde pas la `position` d’un nœud 3D : Godot écrit `transform`, une matrice, et Workbench garde la forme que le fichier a déjà.
  `set_property` refuse donc la pose d’un nœud 3D. En 2D, il accepte encore `position`, `scale` et `rotation`, mais l’angle y est en
  **radians**, comme toute propriété brute.
- La position d’un `Control` s’écrit dans ses marges (`offset_left`…), et ses ancres ne changent pas. Un `Control` dans un conteneur est
  refusé : le conteneur le place lui-même.
- Les champs de l’inspecteur 3D passent par cette action. Une poignée garde son chemin, parce qu’elle montre la pose pendant le
  glisser : ce qu’elle écrit passe par la même fonction du document, et un test compare les deux textes.

**`duplicate`** donne aux copies le nom et la place de Godot : un numéro après le nom, et toutes les copies d’un même parent après le
dernier nœud copié. `as` a une étiquette par nœud, dans l’ordre de `nodes`.

**`delete`** emporte les enfants, les connexions, et vide les chemins qui désignaient ces nœuds, comme la touche **Suppr**. Une
référence que l’on ne peut pas suivre avec certitude fait refuser l’action. Aucune confirmation n’est demandée : c’est à l’interface de
le faire. Un nœud supprimé, son enfant ou son étiquette ne peuvent plus être la cible d’une action d’après.

La racine et les nœuds d’une instance ne se copient pas et ne se suppriment pas.

## Mettre une ressource dans une propriété

```json
[
  {"action": "create", "class": "StaticBody3D", "parent": ".", "name": "Plateforme", "as": "sol"},
  {"action": "create", "class": "MeshInstance3D", "parent": "@sol", "name": "Forme", "as": "forme"},
  {"action": "set_property", "node": "@forme", "property": "mesh", "value": {"new": "BoxMesh"}},
  {"action": "set_property", "node": "@forme", "property": "mesh›size", "value": [4, 0.5, 4]},
  {"action": "create", "class": "CollisionShape3D", "parent": "@sol", "name": "Collision", "as": "collision"},
  {"action": "set_property", "node": "@collision", "property": "shape", "value": {"new": "BoxShape3D"}},
  {"action": "set_property", "node": "@collision", "property": "shape›size", "value": [4, 0.5, 4]},
  {"action": "transform", "node": "@sol", "position": [3, 1.5, -2]}
]
```

| `value` | Effet |
| --- | --- |
| `{"new": "BoxMesh"}` | crée une ressource de cette classe, intégrée à la scène |
| `{"file": "res://mur.tres"}` | met ce fichier du projet |
| `null` | vide l’emplacement |

- **C’est une valeur de `set_property`, et non une action à part.** Une ressource est la valeur d’une propriété, comme un nombre :
  les cibles, le nom de la propriété, le libellé et l’annulation sont les mêmes. `{"new": …}` et `{"file": …}` disent leur sens, comme
  `{"node": …}` : un texte seul ne dirait pas s’il est une classe, un chemin ou un texte. Une autre source s’ajoutera
  par une autre clé, sans changer celles-ci.
- L’emplacement peut déjà être rempli. L’ancienne ressource quitte la scène si plus rien ne l’utilise, comme quand Godot enregistre.
- `mesh›size` règle ensuite la ressource créée, et `mesh›material` en reçoit une autre. Les réglages ne se disent pas dans `{"new": …}` :
  il n’y a qu’une façon de changer une propriété.
- Les classes permises sont celles du menu de Godot pour cet emplacement, comme dans l’inspecteur.
- **Une copie partage ses ressources avec l’original**, comme dans Godot : régler `mesh›size` de l’une change les deux. Pour qu’elle ait
  la sienne, mettez-lui `{"new": …}`.
- Une propriété d’un **fichier** de ressource (`mesh›size` après `{"file": …}`) change ce fichier, donc toutes les scènes qui l’utilisent,
  comme dans l’inspecteur. Un enchaînement en change un seul au plus. Nous gardons cette limite : une étape de l’historique rend la scène et
  un fichier, et une ressource créée par `{"new": …}` est dans la scène, donc n’est pas comptée. Choisir plusieurs fichiers reste permis.
- Sont refusés, avec le rang de l’action : une classe inconnue ou qui ne va pas dans l’emplacement, un fichier absent ou du mauvais type,
  une propriété qui n’est pas un emplacement de ressource, et un nœud qui vient d’une autre scène.

Pendant le calcul, la ressource créée n’a pas encore d’identifiant. Godot la désigne par le rang de son action, et le texte reçoit le vrai,
tiré de sa place dans la scène : le même enchaînement donne le même fichier.

## Calculer, puis appliquer

`actions::read(json)` lit la liste. Ensuite :

1. `Workbench::compute(actions, focus, then)` donne à `then` un `Plan` ou un refus. Rien ne change : ni la scène, ni
   l’historique, ni la sélection. Le `Plan` contient le texte de la scène résultante, la liste lisible des changements et les
   chemins des nœuds créés.
2. `Workbench::apply(plan)` vérifie que la scène et ses fichiers de ressource sont encore ceux du calcul, puis les
   recharge dans Godot en une fois. L’historique reçoit une seule étape.

`Focus::Keep` garde la sélection de la personne. `Focus::Touched` choisit le nœud touché, comme après un geste.
Le calcul attend parfois Godot : `then` est alors appelé plus tard. Dans une session, `do JSON --plan` calcule, et `do JSON`
calcule puis applique.

Un refus donne le rang de l’action, son nom et la raison. Comme le plan n’existe que complet, un échec au
milieu ne laisse rien derrière lui.

### Pourquoi Godot participe au calcul

Seul Godot sait ce qu’une propriété garde d’une valeur, quelle ligne la scène écrit, et quelle transformation place un nœud ou le garde en place
sous un autre parent. Le calcul a donc trois temps :

1. **Résoudre**, sans Godot : les étiquettes deviennent des chemins, les noms sont choisis, et les cibles vérifiées sur une
   copie de l’arbre.
2. **Demander** à Godot, seulement si une action en a besoin. Il fait les actions sur la scène affichée, note les valeurs, puis
   défait tout avant l’image suivante (`preview/actions.gd`). Pour une action seule, il n’y a rien à défaire.
3. **Écrire** le texte, action après action, sur un brouillon du document, avec les mêmes fonctions qu’avant.

Le même enchaînement sur la même scène donne donc le même fichier : aucun nom ni identifiant n’est tiré au hasard.

## Un seul chemin

Le dialogue de création, le champ du nom, le glisser dans l’arbre, l’inspecteur, **Dupliquer** et **Supprimer** construisent une action, puis appellent
`compute` et `apply`. Une action seule garde son libellé, son message et sa sélection. Un enchaînement garde la sélection de la
personne, qui suit les nœuds renommés ou déplacés.

[actions.toml](../host/src/actions.toml) reste le seul registre. `action` y relie une fonction à son action, et `args` dit d’où chaque
argument vient dans un geste : les tests refont ainsi chaque test lisible avec l’action, et comparent les deux scènes à l’octet près.
Un test unitaire compare `args` au type Rust.

## Annuler un enchaînement

Les scripts et les autres scènes suivent un nœud renommé ou déplacé. Un enchaînement peut déplacer plusieurs fois le même nœud : son
étape garde la scène d’avant chaque déplacement, et les suit dans l’ordre, puis dans l’ordre inverse.

## Ce qui n’est pas encore une action

Rendre une ressource unique ou l’enregistrer dans un fichier, copier et coller, changer l’ordre ou le type, et le reste viendront sur le même modèle. Voir aussi [les limites](limites.md).
