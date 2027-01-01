# Inspecteur

Chaque test part de la scène `projet/monde.tscn`, dessinée dans [arbre-de-scene.md](arbre-de-scene.md).
Voir [les explications](LISEZMOI.md).

| Test | Gestes | Face à Godot |
| --- | --- | --- |
| Changer une propriété | `select Jardin` `create Camera3D` `set h_offset 0.5` | identique |
| Changer une propriété, puis lui rendre sa valeur par défaut | `select Jardin` `create Camera3D` `set h_offset 0.5` `set h_offset 0.0` | identique |
| Créer un nœud, le nommer et le régler | `select Maison/Lampe` `create Camera3D` `rename Guet` `set v_offset 1.5` | identique |
