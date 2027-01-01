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

`identique` : l’action change la scène, et le vrai Godot fait le même changement. `refusé` : rien
ne change, ni ici ni dans Godot. Voir [les explications](LISEZMOI.md).

| Test | Gestes | Face à Godot |
| --- | --- | --- |
| Créer un nœud | `select Jardin` `create Camera3D` | identique |
| Dupliquer un nœud | `select Maison/Lampe` `run Duplicate` | écart : la copie s’appelle « LampeCopy », et non « Lampe2 » |
| Dupliquer deux nœuds | `select Jardin/Arbre Jardin/Banc` `run Duplicate` | écart : la copie s’appelle « ArbreCopy », et non « Arbre2 » |
| Dupliquer par le menu du clic droit | `menu Jardin/Banc Duplicate` | écart : la copie s’appelle « BancCopy », et non « Banc2 » |
| Copier et coller | `select Maison/Lampe` `run CopyNodes` `select Jardin` `run PasteNodes` | identique |
| Couper et coller | `select Maison/Lampe` `run CutNodes` `select Jardin` `run PasteNodes` | identique |
| Coller à côté | `select Maison/Mur` `run CopyNodes` `select Jardin/Arbre` `run PasteBeside` | écart : le nœud collé va à la fin, et non juste après le nœud choisi |
| Supprimer un nœud, ses enfants et leurs connexions | `select Maison/Lampe` `run Delete` | identique |
| Renommer un nœud | `select Maison/Lampe` `rename Lanterne` | identique |
| Renommer avec un nom déjà pris | `select Jardin/Banc` `rename Arbre` | refusé, écart : Godot accepte, et numérote le nom : « Arbre2 » |
| Monter un nœud | `select Jardin/Fleur` `run MoveNodeUp` | identique |
| Descendre un nœud | `select Maison` `run MoveNodeDown` | identique |
| Changer de parent à la souris | `drag Maison/Lampe Jardin` | identique |
| Déposer une scène sur un nœud | `drag coffre.tscn Jardin` | identique |
| Changer le type | `select Maison/Lampe` `change_type SpotLight3D` | identique |
| Prendre un nœud comme racine | `select Maison` `run MakeRoot` | identique |
| Enregistrer une branche comme scène | `select Maison` `save_branch maison.tscn` | identique |
| Donner un nom unique | `select Maison/Lampe` `run UniqueName` | identique |
| Cacher un nœud | `select Maison` `run ToggleVisibility` | identique |
| Verrouiller un nœud | `select Maison` `run LockNodes` | identique |
| Déverrouiller un nœud | `select Maison Jardin` `run LockNodes` `select Maison` `run UnlockNodes` | identique |
| Regrouper les enfants d’un nœud | `select Maison` `run GroupNodes` | identique |
| Dégrouper les enfants d’un nœud | `select Maison Jardin` `run GroupNodes` `select Maison` `run UngroupNodes` | identique |
| Dupliquer la racine | `select .` `run Duplicate` | refusé |
| Déposer un nœud dans son propre enfant | `drag Maison Maison/Lampe` | refusé |
| Déposer la racine | `drag . Jardin` | refusé |
| Monter le premier enfant | `select Maison` `run MoveNodeUp` | refusé |

## Écarts avec Godot

`-` : ce que donne Godot. `+` : ce que donne Workbench.

### Dupliquer un nœud

```diff
- Maison/Lampe2: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
- Maison/Lampe2/Minuteur: Timer
+ Maison/LampeCopy: OmniLight3D (groupe lumieres, position (0, 3, 0), omni_range 8)
+ Maison/LampeCopy/Minuteur: Timer
- Maison/Lampe2/Minuteur.timeout -> Maison/Lampe2.hide()
+ Maison/LampeCopy/Minuteur.timeout -> Maison/LampeCopy.hide()
```

### Dupliquer deux nœuds

```diff
- Jardin/Arbre2: Node3D
- Jardin/Banc2: Node3D
+ Jardin/ArbreCopy: Node3D
+ Jardin/BancCopy: Node3D
```

### Dupliquer par le menu du clic droit

```diff
- Jardin/Banc2: Node3D
+ Jardin/BancCopy: Node3D
```

### Coller à côté

```diff
  Jardin/Arbre: Node3D
- Jardin/Mur: MeshInstance3D (mesh BoxMesh)
  Jardin/Banc: Node3D
  Jardin/Fleur: Node3D
+ Jardin/Mur: MeshInstance3D (mesh BoxMesh)
  Coffre: Node3D de coffre.tscn
```

### Renommer avec un nom déjà pris

```diff
- Jardin/Arbre2: Node3D
+ Jardin/Banc: Node3D
```
