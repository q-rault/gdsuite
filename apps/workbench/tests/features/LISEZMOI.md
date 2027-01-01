# Les tests lisibles des actions

Chaque fichier `.md` d’ici décrit les actions d’un domaine de l’éditeur, dans un tableau. Un test est
une ligne : son titre, les gestes de la personne, puis ce que le vrai Godot en dit.

```text
| Test | Gestes | Face à Godot |
| --- | --- | --- |
| Renommer un nœud | `select Maison/Lampe` `rename Lanterne` | identique |
```

`./check.sh e2e features` les lance tous, sans fenêtre, en plusieurs modes à la fois : `features-inspecteur-1`, par
exemple, a une partie des tests d’`inspecteur.md`. Un fichier qui grandit donne de lui-même un mode de plus. Le journal d’un mode
arrêté à sa limite finit par le test en cours. Workbench fait les gestes, puis le **vrai éditeur de
Godot**, lancé sans fenêtre, fait les mêmes. Un Godot relit les deux scènes, et le lanceur les compare.

## Le résultat

| Face à Godot | Ce que le lanceur exige |
| --- | --- |
| `identique` | L’action change la scène, et Godot fait le même changement |
| `refusé` | La dernière étape est refusée : rien ne change, ni ici ni dans Godot, pas même l’historique |
| `écart : raison` | L’action change la scène, mais autrement que Godot |
| `refusé, écart : raison` | Nous refusons la dernière étape, et Godot l’accepte |

Un écart s’écrit en entier plus bas, sous `### Titre du test`, dans un bloc `diff` : `-` pour Godot, `+` pour
Workbench. Le test échoue si l’écart change ou disparaît.

Une action acceptée qui ne change rien fait échouer son test, même si Godot ne change rien non plus : sinon,
un geste sans effet des deux côtés passerait pour identique. Chaque lancement le vérifie avec un témoin,
« renommer Jardin en Jardin ». Une action qui ne touche pas la scène, comme copier, porte `quiet` dans le registre.

Pour chaque test, le lanceur contrôle aussi, sans que le test ait à le dire :

- **annuler** rend la scène de départ, à l’octet près, et **rétablir** rend le résultat ;
- les mêmes gestes donnent la même scène par nos **autres accès** : le raccourci de Godot, le clic droit sur le
  nœud et le bouton du panneau, quand le registre dit que l’action en a un ;
- l’[action avec ses arguments](../../docs/actions.md), quand le registre en donne une, rend la même scène à l’octet près.

[chains.py](../chains.py) prouve ensuite, sur la même scène, que plusieurs actions se font ensemble ou pas du tout.

## Les étapes

| Étape | Ce que fait la personne |
| --- | --- |
| `select A B` | choisit ces nœuds |
| `run COMMANDE` | lance une commande du registre |
| `menu A COMMANDE` | clic droit sur le nœud, puis clic sur la commande |
| `drag A B` | prend A à la souris et le lâche sur B. A est un nœud, ou une scène `.tscn` |
| `create CLASSE`, `change_type CLASSE` | ouvre le dialogue, tape la classe et valide |
| `rename NOM` | renomme le nœud choisi |
| `set PROPRIÉTÉ VALEUR` | tape un nombre dans l’inspecteur du nœud choisi |
| `place position 1,2,3` | tape une `position`, une `rotation` en degrés ou une `scale`, axe par axe, dans l’inspecteur |
| `save_branch FICHIER` | enregistre la branche. Le dialogue du système n’est pas ouvert |

## Le registre

[actions.toml](../../host/src/actions.toml) a une ligne par action : notre commande, ses éléments dans Godot, ses
raccourcis, nos autres accès, son action avec ses arguments, et la façon de la rejouer dans Godot. Ses premières lignes expliquent chaque champ.
Les tests des raccourcis et du menu du clic droit (`commands.rs`), ce lanceur et
[la page de couverture](../../docs/couverture.md) le lisent tous.

## Ajouter un test

1. Ajoutez sa ligne au tableau, avec `identique`.
2. Si le registre ne dit pas comment Godot refait l’action, ajoutez-lui `replay` :
   [plugin.gd](godot/addons/rejeu/plugin.gd) sait choisir un outil du panneau Scène, cliquer sur un bouton,
   changer une propriété et répondre aux dialogues.
3. Lancez le test, puis lisez dans `.build/check/<mode>-report.md` ce que l’action a changé. Le test dit que
   nous faisons comme Godot, pas que les gestes sont ceux que vous vouliez.
4. Lancez `python3 tools/godot_tools.py page` : la page compte ce que les tests prouvent.

Un nouveau domaine est un nouveau fichier, avec le même tableau. `./check.sh godot` exige alors que le registre
donne une fonction à chaque élément de Godot de ce domaine. Tous les tests partent de la même scène, `projet/monde.tscn`.

Ces tests ne regardent que la scène. Ils ne voient ni ce qui est dessiné, ni un message, ni un réglage de l’éditeur.
Une fonction qui n’a que ces effets garde ses tests d’avant : le registre les nomme dans `tests`.
