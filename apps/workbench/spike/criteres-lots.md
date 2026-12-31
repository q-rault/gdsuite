# Critères du lot, écrits avant le code et avant toute mesure

Question : une API qui applique plusieurs modifications en un lot aide-t-elle un agent, par rapport
au texte des scènes avec Godot ? « Non » convient. Ce fichier est commité avant le lot et ne change plus.

## Étape 1 : le lot seul

Dans une session ouverte, sans agent, médiane de 5 passages : 1, 10 et 50 modifications de propriétés, une
par une puis en lot, dans la petite scène puis dans la grosse.

- **On continue** si le lot de 10 prend au plus la moitié du temps de 10 actions, et celui de 50 au plus le
  cinquième de 50 actions, dans les deux scènes ; si une seule étape d'annulation rend le texte
  de départ à l'octet près ; et si une action fautive au milieu ne change rien et se fait nommer.
- **On s'arrête** sinon.

## Étape 2 : l'agent entier

Deux voies, même consigne à l'outil près. **Texte** : fichiers, scripts, Godot sans fenêtre et images faites par
Godot sur le bureau caché. **API** : lecture libre des fichiers, modifications par la session et ses lots.
Trois tâches (`taches-lots.md`), dans une copie d'une scène d'au moins 200 nœuds que l'agent n'a pas lue.
L'ordre des voies alterne. Les projets sont importés d'avance pour les deux.

Pour chaque essai :

- le **temps total**, de la consigne à la réponse finale, réflexion et ouverture de session comprises ;
- le temps d'**ouverture** de la session, compris dans le total et donné à part ;
- les **appels** d'outils ;
- le **texte lu** (sorties des outils, en caractères) et le **texte écrit** (arguments des outils) ; les
  images à part ;
- les **reprises** : appels refusés ou en échec, et corrections d'un travail déjà fait ;
- la **justesse** : un script Godot juge la scène enregistrée, reste de la scène compris. L'agent ne le voit pas.

Une voie **gagne** une tâche si elle est au moins aussi juste, et si :

- son temps total médian est plus court d'au moins 20 %, et le texte lu et écrit ne dépasse pas l'autre de plus de 10 % ;
- ou le texte lu et écrit est plus court d'au moins 30 %, et le temps total ne dépasse pas l'autre de plus de 10 %.

Avec plusieurs essais par voie, tous les essais de la gagnante doivent être meilleurs que tous ceux de l'autre
sur la mesure qui la fait gagner. Sinon, la tâche est **nulle**. Une voie plus juste (un essai
juste de plus, au moins) gagne la tâche quel que soit le temps.

- **Oui** : l'API gagne au moins 2 tâches sur 3 et ne perd pas l'autre.
- **En partie** : l'API gagne une tâche au moins, sans remplir « oui » ; ou elle n'y arrive que si l'on
  retire l'ouverture de la session. Dire alors pour quelle sorte de tâche.
- **Non** : l'API ne gagne aucune tâche, même sans l'ouverture.

Si les essais sont faits par l'agent qui a écrit l'API et les tâches, et non par des agents neufs, un « oui » ou un
« en partie » n'est qu'une indication, à confirmer. Un « non » garde sa force : ce biais favorise l'API.
