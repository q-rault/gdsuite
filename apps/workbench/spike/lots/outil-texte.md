Ton outil : tu modifies le fichier de scène comme du texte, à la main ou par script (Python est là, commande `python`), et tu peux lancer Godot 4.8 sans fenêtre :
- `OUTILS/godot.sh PROJET SCRIPT.gd [ARGUMENTS]` lance un script `extends SceneTree` (60 s au plus). Il peut lire la scène, la changer et l'enregistrer.
- `OUTILS/godot.sh PROJET image res://SCENE SORTIE.png NOEUD [DX,DY,DZ [DISTANCE]]` fait une image du nœud, vu de ce côté. Lis-la ensuite avec l'outil Read.
Ne lance Godot que par ce script.
