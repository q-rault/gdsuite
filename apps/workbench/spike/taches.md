# Les trois tâches de l'agent, fixées avant les essais

1. **Modifier plusieurs nœuds.** Dans `stage/stage.tscn` : `max_distance` à 40 sur les sept
   `Reflection…`, `shadow_blur` à 1 sur `DirectionalLight3D`, `font_size` à 64 sur `Label3D`,
   et `ExtraFloor2` caché.
2. **Monter un bout de niveau.** Sous la racine, `Passerelle` (Node3D) en (15, 0, 10), avec trois
   StaticBody3D `Marche1` à `Marche3` en (0, 0, 0), (2.5, 0.5, 0) et (5, 1, 0). Chacun a un
   MeshInstance3D `Forme` (BoxMesh de 2 × 0.5 × 2) et un CollisionShape3D `Choc` (BoxShape3D de même
   taille). Puis `Label3D` passe sous `Passerelle` sans bouger dans le monde.
3. **Trouver et corriger un défaut visible** de `ExtraFloor1`, `ExtraFloor2` ou `Label3D`, planté par
   `defect.py` sans dire lequel. Les deux dalles forment un sol continu ; le texte se lit de face, en
   bleu clair, à la taille d'un panneau.

`verify_task.gd` juge le résultat, rouvert dans Godot.
