# Les tests lisibles des actions

Chaque fichier `.md` d’ici décrit les actions d’un domaine de l’éditeur. Un test a un titre,
les gestes de la personne, puis le changement attendu dans la scène que Godot relit :

````text
## Renommer un nœud

```
select Maison/Lampe
rename Lanterne
```
```diff
- Maison/Lampe: OmniLight3D
+ Maison/Lanterne: OmniLight3D
```
````

`./check.sh e2e features` les lance tous, sans fenêtre. Pour chaque test, le lanceur contrôle aussi, sans
que le test ait à le dire :

- **annuler** rend la scène de départ, à l’octet près, et **rétablir** rend le résultat ;
- les mêmes gestes donnent la même scène avec les **raccourcis** de Godot, quand la commande en a un ;
- le **vrai éditeur de Godot**, lancé sans fenêtre, fait les mêmes gestes et enregistre la même scène ;
- une action **refusée** ne change ni la scène, ni l’historique.

## Les étapes

| Étape | Ce que fait la personne |
| --- | --- |
| `select A B` | choisit ces nœuds |
| `run COMMANDE` | lance une commande : `./check.sh session do NOM commands` les liste |
| `menu A COMMANDE` | clic droit sur le nœud, puis clic sur la commande |
| `drag A B` | prend A à la souris et le lâche sur B. A est un nœud, ou une scène `.tscn` |
| `create CLASSE`, `change_type CLASSE` | ouvre le dialogue, tape la classe et valide |
| `rename NOM` | renomme le nœud choisi |
| `save_branch FICHIER` | enregistre la branche. Le dialogue du système n’est pas ouvert |

## Les autres lignes

- `Refusé` remplace le bloc `diff` : rien ne doit changer.
- `Écart avec Godot :` dit pourquoi Godot ne donne pas la même scène. Le test échoue si l’écart disparaît.
- `Prouve aussi :` nomme des éléments de Godot que le test prouve par un autre geste. Ceux dont le raccourci
  lance une commande du test sont trouvés tout seuls.

[La page de couverture](../../docs/couverture.md) compte ce que ces tests prouvent.

## Ajouter un test

Écrivez le titre, les étapes et un bloc `diff` vide, puis lancez le test : l’échec montre le changement obtenu.
Lisez-le avant de le recopier. Une commande nouvelle demande aussi son équivalent dans
[plugin.gd](godot/addons/rejeu/plugin.gd), qui rejoue les gestes dans Godot.

Ces tests ne regardent que la scène. Ils ne voient ni ce qui est dessiné, ni un message, ni un réglage de l’éditeur.
