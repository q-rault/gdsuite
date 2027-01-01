# Travailler avec un agent dans la même scène

Une personne et un agent changent la même scène, chacun son tour, dans un Workbench ouvert. L’agent
**applique** des [actions](actions.md), ou les **propose** : la personne voit alors le résultat et décide.

## Autoriser un agent

La connexion est éteinte à chaque lancement, et ce choix n’est pas gardé. La commande **Autoriser un agent local**
(menu **Workbench**, ou recherche de commandes) l’allume. Un bouton **Agent** reste alors visible dans la barre du haut : un clic l’éteint.

- Elle passe par un fichier socket local, dans le dossier de réglages de la personne, un par éditeur ouvert. Il n’y a aucun port réseau.
  Seul son compte peut ouvrir ce dossier : droits `0700` sur macOS et Linux, et sur Windows une liste d’accès à lui, qui ne reprend
  pas celle du profil et ne contient que ce compte et le système.
- Le système limite le chemin d’un socket à une centaine d’octets. Si celui des réglages est trop long, le socket va dans le dossier court que
  le système donne à ce compte : `/run/user/<numéro>` sur Linux, `/var/folders/…/0` sur macOS. Workbench vérifie que personne d’autre ne peut
  y écrire. Sans un tel dossier, et toujours sur Windows, la connexion ne s’ouvre pas et un message en dit la cause.
- Un message est une ligne de JSON d’un mégaoctet au plus. Il ne peut demander que ce que dit la table ci-dessous :
  ni commande de l’éditeur, ni script, ni enregistrement, ni annulation.
- Éteindre la connexion supprime le fichier et retire la proposition en attente.

## La ligne de commande

Le client est l’éditeur lui-même : `gdsuite-workbench agent state`, depuis n’importe quel terminal, PowerShell compris. `agent.sh` est un
raccourci vers la version que fait `open.sh`. Le client trouve seul l’éditeur ouvert. `--project DOSSIER` en choisit un parmi plusieurs.
`gdsuite-workbench agent help` montre un exemple de chaque action, sans éditeur ouvert : un test unitaire échoue s’il en manque une.

| Commande | Réponse |
| --- | --- |
| `state` | la scène, sa version, la sélection, l’historique récent, la proposition en attente |
| `scene [NŒUD]` | les nœuds et leur classe, ou un nœud avec ses propriétés écrites et ses enfants |
| `text` | le texte entier de la scène |
| `apply JSON` | les changements faits et les nœuds créés |
| `propose JSON --why PHRASE` | le numéro de la proposition, les changements |
| `decision [NUMÉRO] [--wait SECONDES]` | `waiting`, `accepted`, `refused`, `stale` ou `withdrawn`, avec la raison |
| `withdraw` | l’agent reprend sa proposition |

`-` à la place du JSON le lit sur l’entrée, et `--file FICHIER` dans un fichier : PowerShell 5.1 enlève les guillemets d’un argument. `--if VERSION` refuse si la scène n’est plus celle que l’agent a lue.

Chaque réponse est une ligne de JSON, sauf l’aide. Le code de sortie dit quoi faire ensuite :

| Code | Sens |
| --- | --- |
| `0` | fait, ou proposition acceptée |
| `1` | refusé, ou proposition refusée ou retirée : la réponse dit pourquoi |
| `2` | commande mal écrite |
| `3` | aucun éditeur joignable, ou accès fermé |
| `4` | la personne est occupée : rien n’a changé, réessayez |
| `5` | la proposition attend encore sa réponse |
| `6` | la proposition est périmée : relisez la scène, puis proposez de nouveau |

## La forme de l’aperçu

Trois formes étaient possibles :

| Forme | Pourquoi oui ou non |
| --- | --- |
| Faire les actions sur la scène affichée, comme `preview/actions.gd`, et les garder | Non : la scène de Godot ne serait plus celle du document. Une sélection, un cadrage ou une autre action liraient les valeurs proposées. |
| Recharger la scène proposée à la place de l’autre | Non : l’arbre, la sélection et l’inspecteur suivraient, et refuser demanderait un second rechargement. |
| **Charger la scène proposée à part, et ne changer que l’image** | Oui. |

Godot ouvre donc `plan.text()` dans une vue à elle (`preview/proposal.gd`), avec son propre monde 3D, sans script, comme
[la comparaison](fonctionnalites.md) ouvre déjà une ancienne version. Ses caméras copient celles de la personne. L’image finale est un
assemblage de vues : la bascule **Avant / Après** choisit seulement quelles vues on y met. La scène ouverte reste intacte, et revenir à
« Avant » ne recharge rien. Dans « Après », les nœuds changés sont entourés avec les couleurs de la comparaison, et leur ancienne
place se voit en rouge.

L’arbre et l’inspecteur montrent toujours la vraie scène. Un clic dans la vue pendant « Après » revient à « Avant » sans rien
choisir : on ne sélectionne jamais un nœud que l’on ne voit pas. Un geste au clavier (G, R, S) y revient aussi.

## La proposition

Une carte, dans le coin de la vue, montre la phrase de l’agent, la liste `plan.changes`, la bascule, **Accepter** et **Refuser**. Elle ne
prend pas le focus et ne change ni la taille ni le cadrage de la vue. Une seule proposition attend à la fois. Une nouvelle remplace celle qui est périmée.

- **Accepter** n’est possible qu’une fois que Godot a montré ce résultat précis. Il appelle `Workbench::apply` avec le `Plan` montré : une étape d’annulation.
- **Refuser** oublie le plan. Il n’y a rien à défaire.
- Si la scène change entre-temps, le plan n’est plus valable. Les mêmes actions sont recalculées sur la scène actuelle, et la carte le dit.
  Si ce calcul échoue, ou ne change plus rien, la proposition est **périmée**, avec la raison, pour la personne et pour l’agent.
- Dans un autre onglet, la proposition attend le retour à sa scène.

## Respecter la personne

- Un bouton de souris enfoncé, un geste, une touche toute récente, un champ ouvert, un menu, un dialogue, un nœud à placer ou un aperçu
  d’animation font attendre l’agent trois secondes, puis lui donnent un refus qui dit pourquoi (code `4`). Rien n’est mis en file.
- L’agent utilise `Focus::Keep` : la sélection suit ses nœuds. Un nœud supprimé en sort, et l’annulation l’y remet. Le focus, le cadrage et les panneaux ne changent pas.
- L’historique reste commun, et Ctrl+Z annule la dernière étape, quel qu’en soit l’auteur. Une étape de l’agent commence par « Agent · ».
  L’agent ne peut rien annuler.

## Ce qui le prouve

`./check.sh e2e agent` joue la personne avec une session, et l’agent avec le vrai client : un test par règle de cette page.
`python tests/agent_window.py` raconte toute une histoire dans l’éditeur ordinaire, avec sa vraie fenêtre, sur un bureau Windows que l’écran
ne montre pas. Il faut Pillow et `./check.sh build`. Ses images vont dans `.build/check/agent-window/`.

## Ce que cette forme permettra

- **Accepter une partie** : le plan vient d’une liste d’actions. On peut recalculer une partie de cette liste, et la montrer de la même façon.
- **Un serveur MCP** : il enverrait les mêmes messages que le client.
- **L’aperçu des gestes de la personne** : la vue à part reçoit un `Plan`, sans savoir qui l’a demandé.
