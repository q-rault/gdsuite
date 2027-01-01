# Inspecteur

Chaque test part de la scène `projet/monde.tscn`, dessinée dans [arbre-de-scene.md](arbre-de-scene.md).
Voir [les explications](LISEZMOI.md).

| Test | Gestes | Face à Godot |
| --- | --- | --- |
| Changer une propriété | `select Jardin` `create Camera3D` `set h_offset 0.5` | identique |
| Changer une propriété, puis lui rendre sa valeur par défaut | `select Jardin` `create Camera3D` `set h_offset 0.5` `set h_offset 0.0` | identique |
| Créer un nœud, le nommer et le régler | `select Maison/Lampe` `create Camera3D` `rename Guet` `set v_offset 1.5` | identique |
| Déplacer un nœud | `select Maison/Lampe` `place position 1.5,3,-2.25` | identique |
| Déplacer le nœud d’une instance | `select Coffre` `place position -4,0,2` | identique |
| Tourner un nœud | `select Jardin` `place rotation 0,45,0` | identique |
| Changer l’échelle d’un nœud | `select Maison/Mur` `place scale 1,2,1` | identique |
| Placer un nœud 2D | `select Jardin` `create Node2D` `place position 12,-7.5` `place rotation 30` `place scale 2,0.5` | identique |
