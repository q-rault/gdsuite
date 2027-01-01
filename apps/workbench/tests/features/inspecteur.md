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
| Créer une ressource dans une propriété | `select Jardin` `create MeshInstance3D` `new mesh BoxMesh` | identique |
| Régler la ressource créée | `select Jardin` `create MeshInstance3D` `new mesh BoxMesh` `set mesh›size 4,0.5,2` | identique |
| Choisir une ressource du projet | `select Jardin` `create MeshInstance3D` `choose mesh socle.tres` | identique |
| Remplacer une ressource de la scène par un fichier | `select Maison/Mur` `choose mesh socle.tres` | identique |
| Vider une propriété de sa ressource | `select Maison/Mur` `clear mesh` | identique |
| Vider une propriété, puis y créer une autre ressource | `select Maison/Mur` `clear mesh` `new mesh SphereMesh` | identique |
| Dupliquer un nœud, puis régler la ressource partagée | `select Maison/Mur` `run Duplicate` `set mesh›size 6,2,1` | identique |
| Monter une plateforme, la placer et la dupliquer | `select .` `create StaticBody3D` `create MeshInstance3D` `new mesh BoxMesh` `set mesh›size 4,0.5,4` `select StaticBody3D` `create CollisionShape3D` `new shape BoxShape3D` `set shape›size 4,0.5,4` `select StaticBody3D` `place position 3,1.5,-2` `run Duplicate` | identique |
| Placer un nœud 2D | `select Jardin` `create Node2D` `place position 12,-7.5` `place rotation 30` `place scale 2,0.5` | identique |
