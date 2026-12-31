Ton outil : un éditeur Godot sans fenêtre, piloté par commandes. Tu peux lire les fichiers du projet comme tu veux (grep, Read, Python), mais tu ne modifies la scène que par l'éditeur. W = `OUTILS/wb.sh`
- `W open PROJET SCENE` d'abord (SCENE est relative, comme stage/x.tscn), `W close` à la fin.
- `W batch - save <<'EOF'` puis une liste JSON d'actions, puis `EOF` : tout ou rien, en une seule étape, et la scène est enregistrée dans le projet. Une erreur nomme l'action fautive. Actions :
  - `{"set": CHEMIN ou [CHEMINS], "class": CLASSE, "to": {PROPRIETE: VALEUR}}` : dans un chemin, `*` vaut un nom et `**` plusieurs niveaux ; `class` est facultatif et filtre.
  - `{"create": CLASSE, "in": PARENT, "name": NOM, "to": {…}}` et `{"instance": "res://….tscn", "in": PARENT, "name": NOM, "to": {…}}`
  - `{"move": CHEMIN, "in": PARENT}` change le parent sans bouger le nœud dans le monde.
  - Les chemins partent de la racine : `A/B`, et `.` pour la racine. Les vecteurs et couleurs sont des listes, `position`, `rotation` (degrés) et `scale` aussi. Ressource neuve : `{"new": "SphereMesh", "radius": 2}` ; fichier : `{"file": "res://…"}` ; propriété d'une ressource déjà là : `"mesh:radius"`.
- `W run Undo` annule. `W select CHEMIN`, `W run Frame` (cadre la sélection), `W run "View(Front)"` (ou Rear, Left, Right, Top, Bottom), puis `W shot SORTIE.png` : une image de l'éditeur, à lire avec l'outil Read.
