# Arbre de scène

Chaque test part de la scène `projet/monde.tscn` :

```text
Monde
├ Maison            à (5, 0, 0), tournée de 90°
│ ├ Mur             un cube
│ └ Lampe           dans le groupe lumieres
│   └ Minuteur      son signal timeout cache la Lampe
├ Jardin            à (0, 0, 10)
│ ├ Arbre
│ ├ Banc
│ └ Fleur
└ Coffre            la scène coffre.tscn
```

Le premier bloc dit ce que fait la personne. Le second dit ce qui change dans la scène
que Godot relit. Le lanceur ajoute les mêmes contrôles à chaque test : voir
[les explications](LISEZMOI.md).

## Créer un nœud

Prouve aussi : `dock:Scene > Add/Create a New Node.`

```
select Jardin
create Camera3D
```
```diff
+ Jardin/Camera3D: Camera3D
```

## Dupliquer un nœud

Écart avec Godot : la copie s’appelle « LampeCopy », et non « Lampe2 ».

```
select Maison/Lampe
run Duplicate
```
```diff
+ Maison/LampeCopy: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Maison/LampeCopy/Minuteur: Timer
+ Maison/LampeCopy/Minuteur.timeout -> Maison/LampeCopy.hide()
```

## Dupliquer deux nœuds

Écart avec Godot : la copie s’appelle « ArbreCopy », et non « Arbre2 ».

```
select Jardin/Arbre Jardin/Banc
run Duplicate
```
```diff
+ Jardin/ArbreCopy: Node3D
+ Jardin/BancCopy: Node3D
```

## Dupliquer par le menu du clic droit

Écart avec Godot : la copie s’appelle « BancCopy », et non « Banc2 ».

```
menu Jardin/Banc Duplicate
```
```diff
+ Jardin/BancCopy: Node3D
```

## Copier et coller

```
select Maison/Lampe
run CopyNodes
select Jardin
run PasteNodes
```
```diff
+ Jardin/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Jardin/Lampe/Minuteur: Timer
+ Jardin/Lampe/Minuteur.timeout -> Jardin/Lampe.hide()
```

## Couper et coller

```
select Maison/Lampe
run CutNodes
select Jardin
run PasteNodes
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
+ Jardin/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Jardin/Lampe/Minuteur: Timer
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
+ Jardin/Lampe/Minuteur.timeout -> Jardin/Lampe.hide()
```

## Coller à côté

Écart avec Godot : le nœud collé va à la fin, et non juste après le nœud choisi.

```
select Maison/Mur
run CopyNodes
select Jardin/Arbre
run PasteBeside
```
```diff
+ Jardin/Mur: MeshInstance3D (mesh BoxMesh)
```

## Supprimer un nœud, ses enfants et leurs connexions

```
select Maison/Lampe
run Delete
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
```

## Renommer un nœud

```
select Maison/Lampe
rename Lanterne
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
+ Maison/Lanterne: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Maison/Lanterne/Minuteur: Timer
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
+ Maison/Lanterne/Minuteur.timeout -> Maison/Lanterne.hide()
```

## Renommer avec un nom déjà pris

```
select Jardin/Banc
rename Arbre
```

Refusé : rien ne change.

Écart avec Godot : Godot accepte, et numérote le nom : « Arbre2 ».

## Monter un nœud

```
select Jardin/Fleur
run MoveNodeUp
```
```diff
  Jardin/Arbre: Node3D
+ Jardin/Fleur: Node3D
  Jardin/Banc: Node3D
- Jardin/Fleur: Node3D
  Coffre: Node3D de coffre.tscn
```

## Descendre un nœud

```
select Maison
run MoveNodeDown
```
```diff
  .: Node3D
+ Jardin: Node3D (position (0, 0, 10))
+ Jardin/Arbre: Node3D
+ Jardin/Banc: Node3D
+ Jardin/Fleur: Node3D
  Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
  Maison/Lampe/Minuteur: Timer
- Jardin: Node3D (position (0, 0, 10))
- Jardin/Arbre: Node3D
- Jardin/Banc: Node3D
- Jardin/Fleur: Node3D
  Coffre: Node3D de coffre.tscn
```

## Changer de parent à la souris

Prouve aussi : `shortcut:scene_tree/reparent`

```
drag Maison/Lampe Jardin
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
+ Jardin/Lampe: OmniLight3D (groupe lumieres, position (5, 3, -10), rotation (0, 90, 0), omni_range 8)
+ Jardin/Lampe/Minuteur: Timer
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
+ Jardin/Lampe/Minuteur.timeout -> Jardin/Lampe.hide()
```

## Déposer une scène sur un nœud

Prouve aussi : `shortcut:scene_tree/instantiate_scene`

```
drag coffre.tscn Jardin
```
```diff
+ Jardin/Coffre: Node3D de coffre.tscn
```

## Changer le type

Prouve aussi : `shortcut:scene_tree/change_node_type`

```
select Maison/Lampe
change_type SpotLight3D
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Maison/Lampe: SpotLight3D (groupe lumieres, position (0, 3, 0))
```

## Prendre un nœud comme racine

Prouve aussi : `shortcut:scene_tree/make_root`

```
select Maison
run MakeRoot
```
```diff
- .: Node3D
- Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
- Maison/Mur: MeshInstance3D (mesh BoxMesh)
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
- Jardin: Node3D (position (0, 0, 10))
- Jardin/Arbre: Node3D
- Jardin/Banc: Node3D
- Jardin/Fleur: Node3D
- Coffre: Node3D de coffre.tscn
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
+ .: Node3D (position (5, 0, 0), rotation (0, 90, 0))
+ Mur: MeshInstance3D (mesh BoxMesh)
+ Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Lampe/Minuteur: Timer
+ Monde: Node3D
+ Monde/Jardin: Node3D (position (0, 0, 10))
+ Monde/Jardin/Arbre: Node3D
+ Monde/Jardin/Banc: Node3D
+ Monde/Jardin/Fleur: Node3D
+ Monde/Coffre: Node3D de coffre.tscn
+ Lampe/Minuteur.timeout -> Lampe.hide()
```

## Enregistrer une branche comme scène

Prouve aussi : `shortcut:scene_tree/save_branch_as_scene`

```
select Maison
save_branch maison.tscn
```
```diff
- Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
- Maison/Mur: MeshInstance3D (mesh BoxMesh)
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe/Minuteur: Timer
+ Maison: Node3D de maison.tscn (position (5, 0, 0), rotation (0, 90, 0))
- Maison/Lampe/Minuteur.timeout -> Maison/Lampe.hide()
+ [maison.tscn] .: Node3D (rotation (0, 90, 0))
+ [maison.tscn] Mur: MeshInstance3D (mesh BoxMesh)
+ [maison.tscn] Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ [maison.tscn] Lampe/Minuteur: Timer
+ [maison.tscn] Lampe/Minuteur.timeout -> Lampe.hide()
```

## Donner un nom unique

Prouve aussi : `shortcut:scene_tree/toggle_unique_name`

```
select Maison/Lampe
run UniqueName
```
```diff
- Maison/Lampe: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Maison/Lampe: OmniLight3D (%unique, groupe lumieres, position (0, 3, 0), omni_range 8)
```

## Cacher un nœud

```
select Maison
run ToggleVisibility
```
```diff
- Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
+ Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0), visible false)
```

## Verrouiller un nœud

```
select Maison
run LockNodes
```
```diff
- Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
+ Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0), metadata/_edit_lock_ true)
```

## Déverrouiller un nœud

```
select Maison Jardin
run LockNodes
select Maison
run UnlockNodes
```
```diff
- Jardin: Node3D (position (0, 0, 10))
+ Jardin: Node3D (position (0, 0, 10), metadata/_edit_lock_ true)
```

## Regrouper les enfants d’un nœud

```
select Maison
run GroupNodes
```
```diff
- Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0))
+ Maison: Node3D (position (5, 0, 0), rotation (0, 90, 0), metadata/_edit_group_ true)
```

## Dégrouper les enfants d’un nœud

```
select Maison Jardin
run GroupNodes
select Maison
run UngroupNodes
```
```diff
- Jardin: Node3D (position (0, 0, 10))
+ Jardin: Node3D (position (0, 0, 10), metadata/_edit_group_ true)
```

## Dupliquer la racine

```
select .
run Duplicate
```

Refusé : rien ne change.

## Déposer un nœud dans son propre enfant

```
drag Maison Maison/Lampe
```

Refusé : rien ne change.

## Déposer la racine

```
drag . Jardin
```

Refusé : rien ne change.

## Monter le premier enfant

```
select Maison
run MoveNodeUp
```

Refusé : rien ne change.
