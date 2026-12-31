# Résultats du lot

Mesuré le 31 décembre 2026 sous Windows, avec Godot 4.8. Les critères (`criteres-lots.md`) ont été commités avant le code.

## Le lot seul

Temps vus du client, processus de commande compris, médiane de 5 passages (3 pour 50 dans la grosse scène).

| Modifications | Petite scène (14 nœuds, 59 Ko) : une par une / lot | Grosse scène (521 nœuds, 141 Ko) : une par une / lot |
| --- | --- | --- |
| 1 | 0,23 s / 0,15 s | 0,41 s / 0,24 s |
| 10 | 2,24 s / 0,18 s | 4,17 s / 0,35 s |
| 50 | 11,28 s / 0,44 s | 21,08 s / 1,09 s |

Le lot donne le même texte que les actions une par une, une seule annulation le défait à l'octet près, et une action fautive au
milieu est nommée sans que rien ne change. L'étape 1 est franchie.

## L'agent entier

12 essais, chacun par un agent neuf (Sonnet 5.6, effort `medium`), l'un après l'autre, voies alternées. Les 12 scènes sont justes.
Le total comprend la réflexion et l'ouverture. Le premier essai de chaque voie est donné avant le second.

| Tâche | Voie | Total | dont ouverture | Appels | Lu (car.) | Écrit (car.) | Images | Reprises |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1. 40 nœuds, 98 valeurs | texte | 34 s, 23 s | – | 5, 4 | 11 624, 32 757 | 3 557, 3 057 | 0, 0 | 0, 0 |
| | API | 39 s, 22 s | 4,3 s, 3,9 s | 5, 3 | 14 778, 31 031 | 3 051, 1 796 | 0, 0 | 1*, 0 |
| 2. 22 nœuds ajoutés, 1 déplacé | texte | 45 s, 35 s | – | 6, 5 | 27 356, 30 747 | 5 691, 6 146 | 1, 1 | 0, 0 |
| | API | 30 s, 33 s | 4,5 s, 4,9 s | 4, 4 | 17 397, 28 504 | 2 060, 2 036 | 0, 0 | 0, 0 |
| 3. Défaut visible | texte | 25 s, 39 s | – | 4, 9 | 25 441, 23 286 | 1 074, 3 191 | 1, 3 | 0, 0 |
| | API | 47 s, 43 s | 9,4 s, 9,0 s | 7, 7 | 38 167, 36 749 | 4 228, 4 052 | 1, 1 | 1*, 1 |

\* `open` refusait un chemin `/tmp`, puis un chemin relatif : défauts du script d'essai, corrigés après coup. Chacun a coûté 2 à 3 s de
commande et un aller-retour. Les retirer ne change le gagnant d'aucune tâche. L'autre reprise : une image écrite hors du dossier.

- Tâche 1 : **nulle**. Médianes 28,5 s et 30,5 s, texte lu et écrit égal à 1 % près.
- Tâche 2 : **l'API gagne**, de justesse (31,6 s contre 40,2 s, soit 21 % pour un seuil de 20 %). Elle écrit 65 % de texte en moins.
- Tâche 3 : **le texte gagne** (32 s contre 45 s, et 36 % de texte en moins), même sans compter l'ouverture.

**Verdict selon les critères : en partie**, pour l'ajout de structure seulement.

## Biais restants

- Deux essais par cas, un seul modèle, une seule scène. L'écart entre deux essais identiques atteint 17 s, plus que le gain de la tâche 2.
- Dans la tâche 2, les deux agents « texte » ont relu la scène dans Godot et regardé une image ; les deux agents « API » ne l'ont pas fait.
  Une partie du gain vient de là.
- La scène est produite par un script : ses zones se ressemblent, ce qui aide à trouver un défaut par comparaison. Dans trois essais sur
  quatre, l'agent l'a trouvé par le calcul, et l'image n'a servi qu'à confirmer.
- L'image de l'API montre tout l'éditeur, celle de Godot seulement le nœud demandé. `image.gd` était fourni à la voie texte.
- Un autre travail tournait par moments sur la machine (charge moyenne de 12 à 71 % selon l'essai, dans les deux voies).
- La tâche 1 utilisait `*` dans les chemins, ce que l'éditeur n'a pas aujourd'hui : cela avantage l'API.

## Limites du lot

Il refuse les ressources rangées dans un fichier `.tres`, les classes de nœuds du projet et le remplacement d'une ressource déjà là. Un
fichier écrit à la main (`7` au lieu de `7.0`) est refusé, comme par les actions seules. Les autres scènes ne suivent pas un nœud déplacé.

## Refaire

`python spike/lots.py PROJET 5 stage|niveau` mesure le lot seul. `lots/scene.py PROJET [A|B]` crée la scène et plante un défaut, `lots/juge.gd` la
juge, `lots/plan.txt` donne l'ordre des essais, et `lots/bilan.py` lit les journaux des agents. `GODOT_APP` et `SPIKE_WORK` sont ceux de `README.md`.
