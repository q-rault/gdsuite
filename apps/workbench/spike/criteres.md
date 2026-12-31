# Critères, écrits avant toute mesure

Spike « piloter Workbench par CLI ». Ce fichier est commité avant le prototype et ne change plus.

## Tests

Modes refaits : `reparent` (geste à la souris, dépend de l'interface), `properties` (Inspecteur),
`daily` (commandes et document). Trois façons : le mode d'aujourd'hui, une session réutilisée avec
seulement les verbes actuels, une session réutilisée avec les actions du prototype.

- **Oui** : pour au moins 2 modes sur 3, le contrôle par actions prend au plus la moitié du temps du
  mode **hors démarrage**, ou fait au plus la moitié de ses lignes ; 5 passages sur 5 réussissent ;
  il attrape tous les défauts plantés que le mode attrape ; et au moins la moitié du gain disparaît
  si l'on retire les actions en gardant la session réutilisée.
- **En partie** : le gain existe, mais il vient surtout de la session réutilisée, ou le contrôle
  manque des défauts d'interface que le mode voyait (il peut alors compléter, pas remplacer).
- **Non** : moins de 1,3 fois plus rapide hors démarrage et pas plus court, ou instable.

## Agents

Trois tâches, trois façons (A : texte + Godot ; B : session actuelle ; C : prototype).

- **Oui** : à justesse égale, C demande au moins 30 % d'appels **ou** 30 % de sortie à lire en moins
  que A, sans être pire de plus de 10 % sur l'autre ni sur le temps des commandes, dans au moins
  2 tâches sur 3.
- **En partie** : C bat B dans ce sens mais pas A, ou ne bat A que pour une sorte de tâche.
- **Non** : A fait aussi bien ou mieux partout, à justesse égale.

## Connexion à une vraie fenêtre

- **Oui** : une action du socket se voit dans la fenêtre ; l'annulation de l'interface la défait, et
  l'inverse ; pendant un glisser ou un dialogue, l'action attend ou est refusée sans rien abîmer ;
  et cela tient en moins de 300 lignes, sans refaire `Host`.
- **En partie** : cela marche, mais avec des verbes en moins ou un cas dangereux à régler d'abord.
- **Non** : il faut réécrire la boucle de session ou de l'éditeur.
