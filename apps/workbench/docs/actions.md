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

- **Les cibles sont toujours dites.** Rien ne dépend de la sélection, du panneau actif ni de la vue.
- Un chemin part de la racine, qui s’écrit `.`. Il désigne la scène **telle que les actions d’avant la laissent** :
  après `rename Maison` en `Villa`, on écrit `Villa/Lampe`.
- `as` donne une étiquette au nœud créé, et `@phare` le désigne ensuite, même renommé ou déplacé.
  `@phare/Ampoule` désigne son enfant. Godot interdit `@` dans un nom : une étiquette ne cache jamais un nœud.
- `value` a la forme que l’inspecteur envoie déjà : un nombre, un texte, `[x, y, z]`, `[r, v, b, a]`,
  `{"node": "@phare"}` pour un nœud. `material›albedo_color` entre dans une ressource de la scène.
- Un argument inconnu ou oublié est une erreur. Un nom déjà pris reçoit un numéro, comme dans Godot, et la
  réponse donne le vrai chemin.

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

Seul Godot sait ce qu’une propriété garde d’une valeur, quelle ligne la scène écrit, et quelle transformation garde un nœud en place
sous un autre parent. Le calcul a donc trois temps :

1. **Résoudre**, sans Godot : les étiquettes deviennent des chemins, les noms sont choisis, et les cibles vérifiées sur une
   copie de l’arbre.
2. **Demander** à Godot, seulement si une action en a besoin. Il fait les actions sur la scène affichée, note les valeurs, puis
   défait tout avant l’image suivante (`preview/actions.gd`). Pour une action seule, il n’y a rien à défaire.
3. **Écrire** le texte, action après action, sur un brouillon du document, avec les mêmes fonctions qu’avant.

Le même enchaînement sur la même scène donne donc le même fichier : aucun nom ni identifiant n’est tiré au hasard.

## Un seul chemin

Le dialogue de création, le champ du nom, le glisser dans l’arbre et l’inspecteur construisent une action, puis appellent
`compute` et `apply`. Une action seule garde son libellé, son message et sa sélection. Un enchaînement garde la sélection de la
personne, qui suit les nœuds renommés ou déplacés.

[actions.toml](../host/src/actions.toml) reste le seul registre. `action` y relie une fonction à son action, et `args` dit d’où chaque
argument vient dans un geste : les tests refont ainsi chaque test lisible avec l’action, et comparent les deux scènes à l’octet près.
Un test unitaire compare `args` au type Rust.

## Annuler un enchaînement

Les scripts et les autres scènes suivent un nœud renommé ou déplacé. Un enchaînement peut déplacer plusieurs fois le même nœud : son
étape garde la scène d’avant chaque déplacement, et les suit dans l’ordre, puis dans l’ordre inverse.

## Ce qui n’est pas encore une action

Dupliquer, supprimer et modifier la pose viendront ensuite, sur le même modèle. Voir aussi [les limites](limites.md).
