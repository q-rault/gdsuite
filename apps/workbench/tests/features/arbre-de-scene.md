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
| Dupliquer un nœud | `select Maison/Lampe` `run Duplicate` | identique |
| Dupliquer deux nœuds | `select Jardin/Arbre Jardin/Banc` `run Duplicate` | identique |
| Dupliquer par le menu du clic droit | `menu Jardin/Banc Duplicate` | identique |
| Dupliquer une copie déjà numérotée | `select Jardin/Arbre` `run Duplicate` `select Jardin/Arbre2` `run Duplicate` | identique |
| Dupliquer un nœud et sa copie | `select Jardin/Arbre` `run Duplicate` `select Jardin/Arbre2 Jardin/Arbre` `run Duplicate` | identique |
| Dupliquer des nœuds de deux parents | `select Jardin/Arbre Maison/Mur` `run Duplicate` | identique |
| Copier et coller | `select Maison/Lampe` `run CopyNodes` `select Jardin` `run PasteNodes` | identique |
| Coller deux fois sous le même parent | `select Jardin/Arbre` `run CopyNodes` `select Jardin` `run PasteNodes` `select Jardin` `run PasteNodes` | identique |
| Couper et coller | `select Maison/Lampe` `run CutNodes` `select Jardin` `run PasteNodes` | identique |
| Coller à côté | `select Maison/Mur` `run CopyNodes` `select Jardin/Arbre` `run PasteBeside` | identique |
| Coller deux nœuds à côté | `select Jardin/Banc Jardin/Fleur` `run CopyNodes` `select Jardin/Arbre` `run PasteBeside` | identique |
| Couper et coller à côté | `select Jardin/Fleur` `run CutNodes` `select Maison/Mur` `run PasteBeside` | identique |
| Supprimer un nœud, ses enfants et leurs connexions | `select Maison/Lampe` `run Delete` | identique |
| Supprimer deux nœuds | `select Jardin/Banc Maison/Mur` `run Delete` | identique |
| Supprimer un nœud et son enfant | `select Maison Maison/Lampe` `run Delete` | identique |
| Supprimer une instance | `select Coffre` `run Delete` | identique |
| Dupliquer une instance | `select Coffre` `run Duplicate` | identique |
| Renommer un nœud | `select Maison/Lampe` `rename Lanterne` | identique |
| Renommer avec un nom déjà pris | `select Jardin/Banc` `rename Arbre` | identique |
| Renommer avec un nom numéroté déjà pris | `select Jardin/Arbre` `run Duplicate` `select Jardin/Banc` `rename Arbre2` | identique |
| Dupliquer quand « Banc2 » est déjà pris | `select Jardin/Fleur` `rename Banc2` `select Jardin/Banc` `run Duplicate` | identique |
| Dupliquer un nom qui finit par des chiffres | `select Jardin/Banc` `rename Banc09` `run Duplicate` | identique |
| Monter un nœud | `select Jardin/Fleur` `run MoveNodeUp` | identique |
| Descendre un nœud | `select Maison` `run MoveNodeDown` | identique |
| Changer de parent à la souris | `drag Maison/Lampe Jardin` | identique |
| Changer de parent avec un nom déjà pris | `select Maison/Mur` `rename Arbre` `drag Maison/Arbre Jardin` | identique |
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
| Coller à côté de la racine | `select Maison/Lampe` `run CopyNodes` `select .` `run PasteBeside` | refusé |
| Déposer un nœud dans son propre enfant | `drag Maison Maison/Lampe` | refusé |
| Déposer la racine | `drag . Jardin` | refusé |
| Monter le premier enfant | `select Maison` `run MoveNodeUp` | refusé |
