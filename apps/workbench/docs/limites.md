# Limites à reprendre

Cette page rassemble les limites connues de GDSuite Workbench, pour pouvoir les reprendre un jour. Chaque étape y ajoute les siennes, et on raye une limite quand elle est levée. Le [README de l’éditeur](../README.md) décrit le comportement actuel en détail. La [feuille de route](feuille-de-route.md) décrit les étapes à venir.

## Par où commencer

L’ordre suit ce que la limite coûte à la personne qui utilise l’éditeur. Le détail de chacune est dans sa section, plus bas.

1. **Travail perdu ou image fausse.** À corriger avant toute nouvelle fonction. Les quatre connues sont levées : aperçu bloqué, scène supprimée du disque, réglages d’import perdus à la fermeture, lumière fausse à l’ouverture.
2. **Gestes de tous les jours qui manquent.** Dans l’ordre :
   1. ~~enregistrer sous et tout enregistrer ;~~ levée ;
   2. ~~copier, couper et coller des nœuds, les monter et les descendre ;~~ levée ;
   3. ~~ouverture rapide d’un fichier ;~~ levée ;
   4. ~~mise à jour des scripts quand un nœud change de parent ;~~ levée ;
   5. ~~nouvelle classe globale (`class_name`) connue sans rouvrir le projet ;~~ levée ;
   6. ~~variable `@export` ajoutée à un script et enregistrée ici, visible aussitôt dans l’inspecteur ;~~ levée ;
   7. ~~aperçu dans le moteur de rendu du projet, Mobile ou Compatibilité ;~~ levée ;
   8. ~~magnétisme au clavier, calques en grille, menu « Perspective ».~~ levée.
3. **Confort et cas rares.** Le reste, au fil des besoins.
4. **Acceptées.** Ce que Godot fait aussi, ou ce qui protège l’éditeur, comme les scripts du projet qui ne s’exécutent pas dans l’aperçu.

## Plateforme et aperçu

- macOS sur Apple Silicon est la plateforme de référence. Workbench se compile aussi sous Linux et sous Windows (voir **Windows**). Aucune de ces plateformes n’a de version à télécharger.
- ~~Scènes 3D seulement.~~ Levée : voir **Vue 2D**.
- ~~L’aperçu utilise toujours Forward+.~~ Levée (moteur de rendu de l’aperçu).
- Une scène sans lumière ou sans environnement reçoit ceux de l’aperçu, comme dans Godot. Le jeu ne les a pas : éteignez-les dans l’en-tête de la vue pour voir le rendu réel.
- L’image partagée reste en RGBA8 SDR, y compris pour un jeu dont la fenêtre utilise le HDR. *(moteur de rendu de l’aperçu)*
- En Compatibilité, et quand Godot utilise Vulkan, chaque image redessinée est lue par le processeur avant son transfert vers l’IOSurface. Cela peut ralentir la navigation dans les grandes vues. *(moteur de rendu de l’aperçu)*
- En Compatibilité OpenGL, Godot 4.8 signale deux textures encore allouées à la fermeture après le redémarrage du test de grille du Platformer. Les comparaisons de pixels de la grille passent avant ce diagnostic. *(moteur de rendu de l’aperçu)*
- Les scripts du projet ne s’exécutent pas dans l’aperçu. Pour cette raison, les propriétés des scripts n’apparaissent pas dans **Autre propriété…** des pistes d’animation.
- Comme dans Godot, les `AnimationPlayer`, les `AnimationTree` et la physique restent immobiles dans la vue 3D, et les sons ne se lancent pas.

## Tests et session sans fenêtre

- Sans fenêtre, macOS ne prend pas part au test : ni son clavier et ses méthodes de saisie, ni la barre de menus, ni le glisser depuis le Finder, ni l’ordre des calques de la vue 3D et de ses découpes. `./check.sh e2e --window` reste la référence avant une release. *(sans fenêtre)*
- Une session ne répond pas aux fenêtres de choix de fichier de macOS, comme **Enregistrer sous** : la demande reste sans réponse, et la session continue. `dialog` ne les nomme pas. *(sans fenêtre)*
- Une session signale comme erreur un refus de modifier la scène, ou de l’enregistrer. Un refus dans les fichiers, les bus audio, les réglages du projet, l’import, l’export, les SpriteFrames ou les modifications en lot n’est encore écrit que dans `status`. Un raccourci qu’un dialogue garde pour lui n’est pas une erreur non plus : seul `run` le dit. *(session)*
- Une session n’ouvre ni un autre projet, ni la fenêtre des projets, ni le Finder : l’éditeur le dit dans sa barre d’état. *(sans fenêtre)*
- `press` et `elements` ne connaissent que les contrôles qui portent un nom pour les tests. Les autres se pilotent par une commande ou une touche. *(sans fenêtre)*
- `press` fait un clic simple. Le double clic, le glisser et la molette restent aux modes de bout en bout. *(sans fenêtre)*
- Une action attend les réponses de Godot, pas les travaux de fond comme l’analyse des scripts, la recherche ou Git : redemandez `state`. *(sans fenêtre)*
- Pendant un test ou une session, Godot joue le son dans le vide : personne n’entend un défaut du son lui-même. Le mode `audio` mesure les niveaux des bus. *(sans fenêtre)*
- Avec `--window`, un jeu lancé n’a pas de limite de temps : seule la version de test en pose une. Si le test est tué, vérifiez avec `./check.sh leftovers`. *(sans fenêtre)*
- Pour la plupart des modes, le contrôle final de Godot n’importe que ce que le mode a changé. Un défaut qui n’apparaît que dans un import complet du projet se voit avec `./check.sh e2e --isolated`, ou dans les modes `import`, `model`, `daily`, `files`, `classes` et `start`, qui importent toujours tout. *(suite plus rapide)*
- Les modes n’attendent plus de temps fixe après une action, mais la réponse de Godot, donnée une fois finie l’image qui contient l’action. Un travail plus long peut être encore en cours à l’étape suivante : l’analyse des scripts, ou une lumière que Godot affine d’image en image. *(suite plus rapide, résultats fiables)*
- `reopen` ouvre un projet une dizaine de fois et `crash` attend deux fois le silence de Godot : ils fixent la durée minimale de la suite. *(suite plus rapide)*
- ~~Le mode `cells` réussit même si Godot écrit une erreur pendant le test.~~ Levée. *(suite plus rapide, résultats fiables)*
- ~~Le mode `particles` vérifie que l’éditeur se dit en pause, pas que Godot arrête les particules.~~ Levée pour celles de la carte graphique. Pour celles du processeur, aucun mode ne vérifie la pause. *(suite plus rapide, résultats fiables)*
- La copie du projet d’une session n’a pas de dépôt Git : **Comparaison** n’y montre rien. *(sans fenêtre)*

## Scène et nœuds

- Les nœuds à l’intérieur d’une instance restent en lecture seule tant que ses enfants ne sont pas modifiables. Ceux d’une instance plus profonde le restent toujours.
- La racine, les nœuds hérités restent en lecture seule pour renommer, déplacer dans l’arbre ou supprimer. Un nœud à nom unique peut être renommé, mais ni déplacé ni supprimé.
- ~~Déplacer ou renommer un nœud ne met pas à jour les références dans les fichiers externes.~~ Levée pour les scripts et les autres scènes, pas pour les ressources `.tres`.
- Coller ne garde que les connexions entre les nœuds copiés. Un chemin vers un nœud resté dans l’autre scène garde son texte, et ne mène alors nulle part. *(gestes de tous les jours)*
- On ne colle pas les nœuds d’une autre fenêtre de Workbench, ni de Godot. *(gestes de tous les jours)*
- Un nœud copié en 3D garde sa position locale : sous un autre parent, il peut changer de place dans la vue, comme dans Godot. *(gestes de tous les jours)*
- L’ordre des nœuds ne se change que dans le même parent, au clavier ou par le menu, pas à la souris. *(gestes de tous les jours)*
- Couper, copier et coller sont dans le menu **Nœud** de l’arbre, pas au clic droit : ce menu ne tiendrait plus dans un petit panneau. *(gestes de tous les jours)*
- Les bases cisaillées ou singulières sont en lecture seule pour la rotation et l’échelle.
- Après un clic dans la vue ou pendant un rechargement, les raccourcis et les clics qui dépendent de la sélection attendent la réponse de Godot, ainsi que tout ce qui les suit, deux secondes au plus. Passé ce délai, ils sont annulés et la barre d’état le dit. Échap les annule aussi. *(sélection et réponses tardives)*
- Un clic dans un panneau qui attendait est annulé, avec ceux qui le suivent, si la sélection a changé entre-temps : le champ visé n’est plus celui du même nœud. *(sélection et réponses tardives)*
- Juste après un clic dans l’arbre, la position, la rotation, l’échelle et les autres propriétés n’apparaissent qu’avec la réponse de Godot. *(sélection et réponses tardives)*
- Un clic dans l’arbre pendant un renommage ou un changement de parent vise l’ancien chemin du nœud. S’il a changé, l’action est annulée et la barre d’état le dit. *(sélection et réponses tardives)*
- Si la réponse à une sélection se perd, l’aperçu reprend la scène et la sélection affichées, en deux à six secondes. Une réponse perdue à une modification bloque toujours l’édition jusqu’au redémarrage de l’aperçu. *(sélection et réponses tardives)*

- **Changer le type**, **Définir comme racine** et **Enregistrer la branche** refusent un nœud hérité, une scène instanciée ou son contenu. *(transformer l’arbre)*
- Changer le type garde un script seulement s’il étend une classe du nouveau type. Sinon Workbench refuse, alors que Godot change le type et perd le script. *(transformer l’arbre)*
- Les connexions d’un signal que le nouveau type n’a pas sont retirées de la scène. *(transformer l’arbre)*
- Changer la racine ne met à jour ni les scripts, ni les autres scènes qui modifient ces nœuds. Une animation enregistrée dans son propre fichier garde ses chemins. *(transformer l’arbre)*
- Une branche enregistrée perd les connexions entre l’extérieur et un nœud placé sous sa racine, comme dans Godot. La barre d’état dit combien. *(transformer l’arbre)*
- Annuler l’enregistrement d’une branche laisse le nouveau fichier dans le projet, comme dans Godot. Une branche ne remplace pas un fichier qui existe déjà. *(transformer l’arbre)*
- Seule la position quitte la racine d’une branche. Godot propose aussi de remettre la rotation et l’échelle à zéro. *(transformer l’arbre)*
- **Renommer en lot** n’a ni expressions régulières, ni styles comme `snake_case`, ni variables comme `${PARENT}`. *(transformer l’arbre)*

## Actions avec leurs arguments

Voir [les actions](actions.md).

- Créer, renommer, changer de parent, modifier une propriété, placer, dupliquer et supprimer sont des actions. Le reste n’en est pas encore.
- `transform` place un seul nœud : pour plusieurs, écrivez plusieurs actions. Il ne place pas dans le repère du monde.
- ~~`set_property` ne crée pas de ressource et n’en choisit pas une autre.~~ Levée. Il ne crée pas les classes du projet (`class_name`), et ne rend pas une ressource unique. *(ressources par action)*
- Un script se met par `{"file": …}`, comme tout fichier, mais ne se remplace ni ne se vide ainsi. *(ressources par action)*
- Les lignes `surface_material_override/N` restent dans la scène quand son maillage part ou a moins de surfaces. Godot les ignore, puis les retire quand il enregistre. *(ressources par action)*
- Un fichier choisi est déclaré à la place de sa première utilisation. Quand Godot enregistre la scène, il range ces lignes par identifiant, sans rien changer d’autre. *(ressources par action)*
- `set_property` ne change pas les ancres d’un Control. La visibilité d’un nœud 3D, qui a sa propre case, passe encore par son ancien chemin.
- `reparent` ne prend que des nœuds 3D de la scène, comme le glisser dans l’arbre.
- Un enchaînement modifie un seul fichier de ressource au plus. C’est voulu : voir [les actions](actions.md#mettre-une-ressource-dans-une-propriété).
- Après un renommage, un changement de parent, une duplication ou une suppression, le même enchaînement ne peut pas toujours modifier une propriété qui contient un chemin de nœud, ni déplacer un autre nœud animé : Godot répond avec l’ancien chemin, l’action est refusée et rien ne change. Faites-le dans un second enchaînement.
- Le calcul réserve l’éditeur le temps d’une réponse de Godot, comme une modification ordinaire.

## Ressources et inspecteur

- Une ressource dans un tableau reste en lecture seule.
- Les ressources intégrées d’un fichier `.res` ou importé restent en lecture seule.
- ~~Un emplacement vide qui accepte plus de 16 classes, comme **Mesh**, ne peut rien créer.~~ Levée : la liste se filtre. *(nouvelle ressource)*
- **Nouveau** ne propose pas les classes de ressource du projet (`class_name`), que Godot liste sous la classe qu’elles étendent. *(nouvelle ressource)*
- **Nouveau** ne propose pas les textures vides que seul un import ou du code remplit, comme `ImageTexture` ou `CompressedTexture2D`, ni `VisualShader`. Godot les propose. *(nouvelle ressource)*

## Animation

- ~~Les pistes de méthode et d’audio sont listées en grisé et ne sont pas jouées.~~ Levée : les deux se modifient, et les sons s’entendent pendant la lecture. Une piste d’animation reste en grisé et ne se modifie pas. *(méthodes et sons)*
- Une valeur sans champ numérique, comme une ressource, s’affiche en lecture seule. ~~Un appel de méthode aussi.~~ Levée. *(méthodes et sons)*
- L’aperçu n’appelle aucune méthode, pour éviter tout effet de bord. *(méthodes et sons)*
- Les arguments d’une méthode se tapent comme Godot les écrit, sans champ par type. Leur nombre est vérifié, pas leur type. *(méthodes et sons)*
- Un son s’entend au volume et à la hauteur de son lecteur, mais sans sa position, son bus ni ses effets. La boucle ping-pong se lit toujours à l’endroit. *(méthodes et sons)*
- La règle montre la durée d’un son, pas sa forme d’onde, et ses coupes se tapent sans se glisser. *(méthodes et sons)*
- Le choix d’un son liste les fichiers `wav`, `ogg` et `mp3`. Un son enregistré en `.tres` ou créé dans la scène ne s’y choisit pas. *(méthodes et sons)*
- Un fichier que le projet n’a jamais importé reçoit dans la scène l’identifiant de la copie d’aperçu. Godot affiche un avertissement et retrouve le fichier par son chemin. *(méthodes et sons)*
- Renommer une animation ne met pas à jour les références dans un `AnimationTree` ou dans les scripts.

## Scripts (L3)

- ~~Un seul script ouvert à la fois.~~ Levée : un onglet par script. *(partie 1)*
- ~~Les onglets des scripts ne se réordonnent pas à la souris, et n’ont pas la liste de filtre de Godot.~~ Levée dans l’interface Godot, qui a sa liste. Les onglets de l’interface Workbench ne se réordonnent toujours pas. *(Plusieurs scripts, éditeur de scripts de Godot)*
- Les erreurs d’un script qu’on ne voit pas ne sont cherchées qu’à son retour. L’analyse des autres scripts lit sa version enregistrée. *(Plusieurs scripts)*
- Le défilement horizontal des lignes longues n’est pas encore vérifié avec l’éditeur de gpui-component. *(partie 1)*
- ~~Le repli du code et le renvoi des lignes longues à la ligne sont désactivés.~~ Levée. Leurs commandes et le renvoi à la ligne ne sont que dans l’interface Godot. *(partie 1, éditeur de scripts de Godot)*
- ~~Sur un script de 5 000 lignes, une frappe pendant que la complétion est ouverte prend parfois jusqu’à 40 ms : la coloration relit tout le texte et la complétion tourne sur le fil principal.~~ Levée : gdanalyzer tourne dans son propre fil et la coloration ne relit que la déclaration modifiée. *(partie 1, complétion rapide)*
- Une chaîne ouverte et pas encore fermée fait recolorer tout le script à chaque frappe, comme avant (environ 18 ms sur 5 000 lignes). *(complétion rapide)*
- **Aller à la définition** attend encore gdanalyzer : juste après un enregistrement, le projet est relu avant la réponse. *(complétion rapide)*
- La police est Menlo, alors que Godot utilise JetBrains Mono. *(partie 1)*
- Un script créé par **Attacher un script** n’a pas encore d’`uid` dans la scène. Godot l’ajoute au prochain enregistrement de la scène dans Godot, et le chargement fonctionne sans lui. *(partie 1)*
- Juste après une modification, comme un formatage, les marques de l’analyse précédente restent environ 0,3 seconde, jusqu’à la nouvelle analyse. *(partie 2)*
- Les règles de style de `gdtidy lint` ne sont pas encore affichées. Seuls les erreurs et avertissements de Godot, trouvés par gdanalyzer, le sont. *(partie 2)*
- La barre **Chercher** d’un script ne connaît ni les mots entiers ni les expressions régulières, et une recherche tient sur une ligne. *(partie 3)*
- ~~Pas de recherche dans tous les fichiers du projet, comme **Chercher dans les fichiers** de Godot.~~ Levée : panneau **Recherche** (**⇧⌘F**). *(partie 3)*
- La recherche dans les fichiers couvre les scripts et les shaders, comme celle de Godot par défaut, mais pas les scènes ni les ressources. Elle s’arrête à 5 000 lignes et ne connaît pas les expressions régulières. *(Chercher dans les fichiers)*
- **Annuler le remplacement** ne garde que le dernier remplacement, jusqu’à la fermeture de Workbench. *(Chercher dans les fichiers)*
- Les champs de la barre de recherche ne gèrent ni curseur ni sélection : on tape et on efface à la fin. *(partie 3)*
- ~~Pas de liste des fonctions à gauche du script, comme dans Godot : seulement **Aller à la fonction** (**⌃⌘J**).~~ Levée dans l’interface Godot. *(partie 3, éditeur de scripts de Godot)*
- **Aller à la définition** ne va pas dans la documentation du moteur pour ses classes et fonctions, comme le fait Godot. *(partie 3)*
- ~~**Aller à la définition** ne trouve rien si le script a une erreur.~~ Levée avec GDSuite : l’analyseur récupère ce qu’il peut du texte, mais une erreur de syntaxe peut encore cacher une partie du code autour. *(partie 3)*
- Un autoload s’ouvre au début de son fichier. *(partie 3, GDSuite)*
- ~~**Revenir** n’a pas son contraire **Avancer**.~~ Levée dans l’interface Godot, par ses deux flèches. *(partie 3, éditeur de scripts de Godot)*
- La complétion ne montre ni les arguments ni la documentation d’une méthode, et n’a pas d’icônes de type comme Godot. Elle ne propose pas les noms d’animations, de groupes ou de fichiers dans les chaînes. ~~Ni les chemins de nœuds après `$`, ni les noms d’actions.~~ Levée. *(partie 3, noms des scènes)*
- Après `$`, `%` ou `get_node("`, les nœuds viennent des scènes où un nœud porte ce script. Un script sans scène, ou dont seul un script héritier est dans une scène, n’a pas de proposition. Les nœuds qu’un script ajoute pendant le jeu ne sont pas connus. *(noms des scènes)*
- Les nœuds d’une scène ouverte mais cachée, dans un autre onglet, sont lus dans le fichier enregistré. *(noms des scènes)*
- Une action n’est proposée que dans les méthodes de Godot qui en attendent une, pas dans une fonction du projet ni dans une constante. *(noms des scènes)*
- ~~Au renommage d’un nœud, seuls les scripts changent. Une autre scène qui modifie ce nœud, ou un nœud placé dessous, garde l’ancien chemin : Sortie dit où.~~ Levée. *(renommage, autres scènes)*
- Les autres scènes ne suivent qu’à l’enregistrement, et leurs fichiers sont écrits sans question. **⌘Z** seul ne les remet pas : il faut annuler, puis enregistrer. *(autres scènes)*
- Dans une autre scène, une piste d’animation, un chemin absolu ou un nom unique (`%Nom`) qui cite le nœud n’est pas changé : Sortie dit où. Pareil si la scène a déjà un nœud à la nouvelle place. *(autres scènes)*
- Après un plantage, un renommage retrouvé mais pas encore enregistré n’est plus suivi par les autres scènes. *(autres scènes)*
- Un nœud supprimé laisse ses modifications dans les autres scènes. Godot les ignore avec un avertissement. *(autres scènes)*
- Un chemin construit pendant le jeu, ou pris depuis un nœud que les scènes ne disent pas (`autre.get_node("Nom")`), n’est pas changé : il est signalé dans Sortie. ~~Changer le parent d’un nœud ne met pas encore les scripts à jour.~~ Levée. *(renommage)*
- Quand un nœud change de parent, ce qui utilise le parent lui-même (`get_parent()`, `$".."`) n’est pas changé : le parent n’est plus le même, et Sortie le signale. Un script partagé par des nœuds qui demanderaient des chemins différents est laissé et signalé aussi. *(changement de parent)*
- Un enfant pris par sa place, comme `get_child(0)`, n’est ni changé ni signalé quand un nœud change de parent ou d’ordre. *(changement de parent)*
- ~~Seul le glisser-déposer dans l’arbre fait suivre les scripts : couper puis coller un nœud ne les change pas.~~ Levée. *(changement de parent, autres scènes)*
- Un nœud coupé puis collé perd les connexions et les propriétés qui le liaient au reste de la scène, comme dans Godot. Collé dans une autre scène, aucun script ne le suit. *(autres scènes)*
- Fermer une scène sans enregistrer son renommage laisse les scripts modifiés dans leurs onglets : fermez-les aussi, ou annulez avec **⌘Z**. *(renommage)*
- L’annulation d’un renommage rend le texte exact du script, sauf si on l’a modifié entre-temps : le nom peut alors revenir entre guillemets (`$"Nom"`), ce qui revient au même pour Godot. *(gestes de tous les jours)*
- ~~Le renommage et le changement de parent nécessitent une version de GDSuite qui a `gdanalyzer::rename::node::move_node`.~~ Levée : l’éditeur est dans le dépôt de GDSuite et utilise ses crates. *(renommage, changement de parent, GDSuite)*
- ~~La complétion trouve les variables locales en lisant les lignes de la fonction : une variable d’un bloc déjà fermé est encore proposée. Les arguments des méthodes d’un script ne sont pas connus.~~ Levée avec GDSuite, qui connaît les blocs et les arguments. La PR GDSuite #233 corrige aussi ce cas en fin de fichier sans retour à la ligne final. *(partie 3, GDSuite)*
- La complétion ne garde que les noms qui commencent par les lettres tapées, avec la même casse. Godot propose aussi ceux qui les contiennent. *(partie 3, GDSuite)*
- ~~La complétion et la définition nécessitent une version de GDSuite incluant les PR #231 et #233.~~ Levée, de la même façon. *(partie 3, GDSuite)*
- Après un point, la complétion ne propose rien si gdanalyzer ne connaît pas le type de la valeur. Une erreur de syntaxe ailleurs peut aussi lui cacher le contexte. *(partie 3)*
- ~~Les avertissements ne sont pas listés dans un panneau à part, comme dans Godot.~~ Levée dans l’interface Godot. Dans l’interface Workbench, la barre sous le script montre le message d’une seule ligne, et la Sortie les reçoit tous à l’enregistrement. *(partie 2)*

## Signaux (L3)

- La cible doit avoir un fichier `.gd` dans le projet. La liste propose les fonctions déclarées dans ce fichier et filtre selon le nombre d’arguments. Les types des arguments, les fonctions héritées et les options avancées de connexion (liaisons d’arguments, différé, appel unique) ne sont pas proposés.
- Les connexions stockées dans la scène ouverte peuvent être supprimées. Les connexions héritées d’une autre scène se modifient dans leur scène d’origine.
- Le callback généré et la connexion sont enregistrés ensemble avec la scène. Enregistrez la scène avant d’ouvrir le script généré dans le panneau Script.

## Shaders (L4)

- Seuls les shaders `spatial`, `canvas_item` et `sky` sont vérifiés pendant la frappe. Les shaders `particles` et `fog`, et les fichiers `.gdshaderinc`, ne montrent leurs erreurs qu’à l’enregistrement, si la scène les utilise. *(partie 1)*
- Godot donne une erreur à la fois, sans colonne : la ligne entière est soulignée. *(partie 1)*
- Pas de complétion, de formatage ni d’aller à la définition pour les shaders. Pas d’éditeur visuel (`VisualShader`). *(partie 1)*
- Les couleurs suivent les rôles de l’éditeur de shaders de Godot, mais les noms intégrés sont reconnus à leurs majuscules (`ALBEDO`, `TIME`), pas d’après la liste de Godot. *(partie 1)*
- Un shader intégré à une scène ou à un matériau (`Shader` en sous-ressource) ne s’ouvre pas encore : seulement les fichiers. *(partie 1)*
- Après une erreur, la compilation suivante fait écrire à Godot des messages « Attempted to free invalid ID » dans le journal de l’aperçu. Ils restent hors de Sortie. *(partie 1)*

## Éditeur de scripts dans l’interface Godot

- Absents des menus : **Nouveau fichier texte**, **Enregistrer le thème** et les thèmes, **Recharger le script d’outil**, **Lancer** un `EditorScript`, **Évaluer la sélection**, **Indentation automatique**, **Afficher l’infobulle** et **Coloration syntaxique**. Les fichiers texte, JSON et CFG ne s’ouvrent pas. *(éditeur de scripts de Godot)*
- L’aide de Godot n’est pas intégrée : **Aide sur le mot** et **Rechercher dans l’aide** ouvrent la documentation en ligne, et le mot sous le curseur est envoyé au site de Godot. *(éditeur de scripts de Godot)*
- La liste des avertissements montre leur message et leur ligne, sans le lien **Ignorer** de Godot, qui ajoute `@warning_ignore`. *(éditeur de scripts de Godot)*
- La flèche bleue des méthodes redéfinies et celle des connexions, à côté des numéros de ligne, manquent. *(éditeur de scripts de Godot)*
- Une région créée s’appelle « Nouvelle région », nom sélectionné. Les régions n’ont pas la couleur de fond de Godot. *(éditeur de scripts de Godot)*
- **⇧⌘B** ajoute un point d’arrêt. Godot écrit la même touche pour **Signet précédent** : ici, cette entrée n’a pas de raccourci. *(éditeur de scripts de Godot)*
- Les flèches **<** et **>** se souviennent des lieux de l’éditeur en main, scripts ou shaders, jusqu’à sa fermeture. *(éditeur de scripts de Godot)*
- Dans une zone de moins de 580 points, le nom du fichier et la documentation disparaissent, puis les flèches sous 450. *(éditeur de scripts de Godot)*

## Éditeur de shader

- ~~Les shaders ouverts sont en onglets au-dessus du texte. Godot les met dans une liste à gauche.~~ Levée : l’interface Godot a la liste, les menus, la minicarte et la barre d’état de Godot. *(éditeur de shader de Godot)*
- Le panneau ne se détache pas dans sa propre fenêtre. *(éditeur de shader)*
- La barre Chercher ne se voit que dans l’éditeur qui a le clavier, Script ou Éditeur de shader. *(éditeur de shader)*
- Changer d’interface referme le panneau, comme les autres panneaux du bas. Les shaders restent ouverts. *(éditeur de shader)*
- Dans une petite fenêtre, il ne reste que quelques lignes de texte : agrandissez le panneau en tirant son bord du haut. *(éditeur de shader)*
- ~~L’éditeur de scripts garde ses onglets et son menu : seul celui des shaders a la disposition de Godot.~~ Levée : voir **Éditeur de scripts dans l’interface Godot**. *(éditeur de shader de Godot)*
- Absents des menus : **Thème**, **Coloration syntaxique**, **Aperçus de shader**, la complétion, **Ouvrir dans l’inspecteur** et **Inspecter le code natif du shader**. *(éditeur de shader de Godot)*
- ~~Les menus restent dans le panneau, car la vue 3D les cacherait : s’il est bas, ils défilent.~~ Levée : un menu trop grand pour son panneau passe sur les autres, et ne défile que s’il est plus haut que la fenêtre. Un sous-menu remplace le menu ouvert. *(éditeur de shader de Godot)*
- Les flèches de repli n’apparaissent qu’au survol des numéros et sur la ligne du curseur. Dans Godot, elles se voient toujours. *(éditeur de shader de Godot)*
- Les symboles de tabulation que Godot dessine dans le texte manquent. *(éditeur de shader de Godot)*
- Un signet teinte sa ligne en bleu, sans l’icône de Godot à côté du numéro. Les signets, les fichiers récents et le zoom se perdent à la fermeture de l’éditeur. *(éditeur de shader de Godot)*
- **Fermer tout**, **Fermer les autres** et **Fermer ceux du dessous** gardent ouverts les shaders modifiés, au lieu de demander quoi en faire. *(éditeur de shader de Godot)*
- Les blocs se replient d’après leurs accolades seulement, pas d’après leurs commentaires. *(éditeur de shader de Godot)*
- Un nouveau shader demande son nom dans **Fichiers**, sans la fenêtre de Godot qui choisit le type et le modèle. *(éditeur de shader de Godot)*
- Dans une zone de moins de 480 points, la minicarte, le nom du fichier, la documentation et les flèches disparaissent. *(éditeur de shader de Godot)*

## Audio

- ~~Les niveaux sonores en direct ne s’affichent pas.~~ Levée : les vumètres suivent l’aperçu, comme dans Godot. Ceux du jeu lancé ne s’affichent pas, dans Godot non plus. *(audio)*
- ~~Les bus et les effets changent de place avec des flèches.~~ Levée : ils se glissent, et un effet peut passer sur un autre bus. *(panneau Audio de Godot)*
- ~~Pas de **Charger**, d’**Enregistrer sous** ni de disposition par défaut.~~ Levée : menu **⋮** du panneau. *(panneau Audio de Godot)*
- Une disposition chargée reste celle du panneau jusqu’à la fermeture du projet, sans devenir celle du projet : c’est aussi le cas dans Godot. Elle se change dans les réglages du projet. *(panneau Audio de Godot)*
- Seules les dispositions `.tres` s’ouvrent, pas les `.res`. *(panneau Audio de Godot)*
- Un bus n’est proposé comme destination que s’il est placé à gauche, car Godot mélange de la droite vers la gauche. Un envoi vers un bus déplacé ensuite à droite reste écrit, mais le panneau affiche **Master**, là où va le son. *(audio)*
- Renommer un bus corrige les envois des autres bus, mais pas les nœuds, les scripts ni les scènes qui utilisent l’ancien nom, comme dans Godot. Leur son passe alors par Master. *(audio)*
- Les graphes de Godot pour certains effets, comme l’égaliseur ou le spectre, n’existent pas : leurs réglages sont des nombres. *(audio)*
- Les gestes sont enregistrés tout de suite dans le fichier. Leur annulation se vide à la fermeture du projet, ou quand une autre disposition s’ouvre. *(audio)*
- ~~Les menus du panneau restent dans le panneau : s’il est bas, la liste des effets défile.~~ Levée : ils passent sur les autres panneaux, comme ceux des scripts. *(panneau Audio de Godot)*
- Le raccourci **⌥A** de Godot, qui ouvre et ferme le panneau, manque. *(panneau Audio de Godot)*

## Aperçus des ressources (L4)

- Seuls les matériaux, les meshs et les textures ont une image. Pas d’image pour une scène, un environnement, un son ou une police, contrairement à Godot. *(partie 2)*
- Un matériau se montre toujours sur une sphère éclairée. Un `ShaderMaterial` dont le shader est `canvas_item`, `sky`, `particles` ou `fog` ne s’y dessine pas comme dans Godot. *(partie 2)*
- Les images se redessinent toutes après chaque modification listée par l’inspecteur, même celles qui n’ont pas changé, et chacune demande une image à l’aperçu. *(partie 2)*
- ~~**Fichiers** montre l’image à la taille d’une ligne (18 px). Pas de vue en grandes vignettes, comme le mode grille de Godot.~~ Levée : **Fichiers** a une grille. *(partie 2)*
- Un fichier modifié hors de GDSuite Workbench garde son ancienne image jusqu’à la prochaine modification dans l’inspecteur. *(partie 2)*

## Paramètres de shader, dégradés et courbes (L4)

- ~~Une valeur se tape au clavier : pas de curseur pour un `hint_range`, et la valeur n’est pas ramenée dans ses bornes. Une couleur se tape en `#RRGGBB`, sans sélecteur, et sa transparence ne se modifie pas.~~ Levée pour tout l’inspecteur : voir **Valeurs de l’inspecteur**. *(partie 3)*
- ~~Pas de bouton pour remettre un paramètre à la valeur par défaut du shader.~~ Levée. *(partie 3)*
- Les paramètres de type matrice restent en lecture seule. *(partie 3)*
- Modifier un paramètre n’écrit que sa ligne. Godot ajoute celles des autres paramètres à son prochain enregistrement, et enlève celles qui n’existent plus dans le shader. *(partie 3)*
- Un nouveau shader part du modèle par défaut de Godot, sans choix du type : il suit le nœud ou l’emplacement (`spatial`, `canvas_item`, `sky`, `particles`, `fog`). Il n’a pas d’`uid` avant d’être vu par l’éditeur Godot. *(partie 3)*
- Annuler la création d’un shader le retire du matériau, mais laisse son fichier dans le projet. *(partie 3)*
- ~~La vue 3D ne suit pas un point pendant qu’on le glisse, seulement quand on le lâche.~~ Levée. *(partie 3)*
- Cmd ou Ctrl accroche à une grille de dix pas, sans réglage du nombre de pas. Pas de duplication d’un point avec Alt, contrairement à Godot. *(partie 3)*
- Dans un fichier écrit à la main dont les points d’un dégradé ne sont pas dans l’ordre, l’éditeur peut refuser la modification : Godot les trie en mémoire, et le fichier ne correspond plus. *(partie 3)*
- ~~`Curve2D` et `Curve3D`, les tracés des `Path2D` et `Path3D`, n’ont pas de dessin.~~ Levée : voir **Placement dans la vue 3D**. *(partie 3)*

## Valeurs de l’inspecteur (L4)

- La vue ne suit pas un glissement sur une variable exportée d’un script, un élément de tableau ou de dictionnaire, ou une ancre de `Control` : elle change quand on lâche. *(valeurs)*
- L’image d’un matériau dans l’inspecteur et dans Fichiers change aussi seulement quand on lâche. *(valeurs)*
- Un glissement est linéaire, même si la propriété demande une échelle exponentielle (`exp`). Une valeur tapée est ramenée dans ses bornes, mais pas arrondie au pas. ~~Un angle enregistré en radians s’affiche en radians, alors que Godot l’affiche en degrés.~~ Levée. *(valeurs)*
- Un calcul connaît `+ - * / % **`, les parenthèses, `PI`, `TAU` et les fonctions d’un seul nombre (`sqrt`, `sin`, `cos`, `tan`, `abs`, `floor`, `ceil`, `round`, `deg_to_rad`, `rad_to_deg`), pas toutes celles de Godot. Il s’arrête à 64 caractères. *(calculs et degrés)*
- Une courbe de Bézier d’une rotation reste en radians, sur le graphe comme dans la barre de sa clé, comme dans Godot. Dans un tableau ou un dictionnaire, un angle est un nombre ordinaire. *(calculs et degrés)*
- ~~Un champ de nombre ne calcule pas une formule tapée comme `2*3`, contrairement à Godot.~~ Levée : voir les calculs, plus haut. *(valeurs)*
- Le sélecteur de couleur a un carré, une bande de teinte et une bande de transparence. Pas de pipette, de couleurs enregistrées, d’autres formes, ni de valeur au-dessus de 1 : y toucher ramène une couleur plus lumineuse à 1. *(valeurs)*
- Le sélecteur s’ouvre dans la liste des propriétés de Godot, pas dans la section **Lumière** en haut de l’inspecteur ni dans les pistes d’animation, où une couleur se tape encore. *(valeurs)*
- Pas de retour à la valeur par défaut pour un élément de tableau, un point de dégradé, une ressource (qui se vide avec **×**), ou une variable de nœud dont la scène instanciée donne déjà une valeur. *(valeurs)*

## Vue 2D (L4)

- La racine doit être un `Node2D` ou un `Control` pour ouvrir la vue 2D. ~~Les gestes agissent sur un nœud local à la fois.~~ Levée : un cadre ou **⇧** prend plusieurs nœuds, et les gestes les modifient ensemble, en une étape de l’historique. Les conteneurs gardent la gestion de la disposition de leurs enfants. Les nouvelles instances 2D se déposent sur un parent dans l’arbre de scène.
- L’outil **Ancres** déplace le coin haut gauche ou bas droit du rectangle d’ancres. Les quatre côtés se règlent aussi séparément dans l’inspecteur. Le bouton **Disposition** propose les préréglages pour un `Control` local hors conteneur.
- ~~Le clic dans la vue utilise les rectangles des `Control` et sprites, les boîtes des polygones et les origines des autres nœuds 2D. La sélection suit l’ordre inverse de l’arbre. Pour les superpositions complexes, utilisez l’arbre de scène.~~ Levée : le clic suit les pixels d’un sprite et la forme d’un polygone, d’une ligne, d’un tracé ou d’une collision, puis la couche, le `z_index` et l’ordre de l’arbre. Un clic dans une instance choisit l’instance. *(vue 2D)*
- **⌥** et un clic droit n’affichent pas la liste des nœuds sous le pointeur. **⌘**, **⌥** et **⌘⌥** avec un glissement ne tournent, ne déplacent ni ne redimensionnent pas la sélection. *(vue 2D)*
- ~~Pas de poignées de redimensionnement autour d’un sprite.~~ Levée : huit poignées autour du nœud choisi. Pas de flèches X et Y sur le gizmo : avec l’outil **Échelle**, un `Node2D` change toujours de la même façon sur les deux axes. *(vue 2D, poignées de redimensionnement)*
- Les poignées de redimensionnement ne servent qu’à un seul nœud à la fois, comme dans Godot. Un nœud qui a des points à déplacer, comme un `Polygon2D` ou une `CollisionShape2D`, garde seulement ceux-là. *(poignées de redimensionnement)*
- Le pointeur ne change pas de forme au-dessus d’une poignée, et la taille ne s’affiche pas pendant le geste. *(poignées de redimensionnement)*
- Le bouton qui fait suivre la région n’a pas de raccourci : **⌘R** lance la scène, comme dans Godot. *(poignées de redimensionnement)*
- Pas de règles, de guides, de pivot temporaire, d’outil **Mesurer**, de mode panoramique, ni de déplacement avec les flèches du clavier. ~~Les verrous et les groupes de Godot sont respectés mais ne se posent pas ici.~~ Levée : **⌘L** et **⌘G**. *(vue 2D, groupes et verrou)*
- Les réglages du magnétisme sont dans une barre sous les outils, et non dans un menu et une fenêtre : la vue cacherait un menu. Ils valent pour tous les projets. Le déplacement ne s’aimante qu’aux côtés et à l’origine des autres nœuds, comme dans Godot, et pas aux guides. *(vue 2D)*
- L’outil **Ancres** ne suit pas la grille : **⇧** l’aimante par pas de 5 %. *(vue 2D)*
- **⌘'**, qui affiche la grille dans Godot, n’est pas repris : sur un clavier français, c’est aussi **⌘4**. Ici, **#** l’affiche, comme en 3D. *(vue 2D)*
- Une propriété ne se modifie pas pour plusieurs nœuds 2D à la fois dans l’inspecteur : passez par **Modifier en lot**. *(vue 2D)*
- ~~Une scène d’interface se disposait dans un écran de 64 × 64 pixels, la taille de la fenêtre cachée de l’aperçu, au lieu de celle du jeu.~~ Levée. *(vue 2D)*
- Les caméras 2D restent désactivées dans l’aperçu d’édition. Le cadrage automatique utilise le canvas principal.

## SpriteFrames et régions

- Le panneau **SpriteFrames** suit l’`AnimatedSprite2D` ou 3D sélectionné. Un `SpriteFrames` ne s’ouvre pas depuis **Fichiers**. *(SpriteFrames)*
- Un `SpriteFrames` venu d’une scène instanciée ou d’un fichier binaire `.res` se lit seulement. *(SpriteFrames)*
- Renommer une animation met à jour les nœuds de la scène ouverte, pas ceux des autres scènes, ni les scripts. *(SpriteFrames)*
- Coller dans une autre scène ne garde que les fichiers et leurs parties. Une image qui n’existe que dans la première scène, ou un `AtlasTexture` avec une marge, n’est pas collé. *(SpriteFrames)*
- **⌘O**, **⌘⇧O** et les touches du zoom des images de Godot ne sont pas repris : passez par les boutons. *(SpriteFrames)*
- La fenêtre qui découpe réduit une image de plus de 4096 pixels : ses pixels ne se voient plus un par un, mais la région écrite reste juste. *(SpriteFrames)*
- ~~La région d’un sprite ne se redimensionne pas dans la vue 2D.~~ Levée. Celle d’un `Sprite3D` se choisit seulement dans la fenêtre. *(SpriteFrames, poignées de redimensionnement)*

## Particules 2D

- Les particules bougent dans la vue quand leur nœud, ou un de ses parents, est sélectionné. Dans Godot, elles bougent toujours. *(particules 2D)*
- Chaque modification recharge la scène : les particules repartent de zéro. *(particules 2D)*
- La vue ne dessine ni la forme d’émission, ni la zone visible. *(particules 2D)*
- Un masque a 2048 × 2048 pixels au plus. La vue s’arrête pendant qu’il se lit. *(particules 2D)*
- Le masque ne va que dans un `ParticleProcessMaterial` de la scène ou d’un fichier `.tres`, pas dans un shader de particules. *(particules 2D)*
- Un nœud hérité, venu d’une instance ou qui porte un script ne se convertit pas. *(particules 2D)*
- Les particules 3D n’ont pas ces outils et restent immobiles dans la vue. *(particules 2D)*

## TileMap et GridMap (L4)

- L’ancienne classe `TileMap`, avec ses couches, ne se peint pas : seulement `TileMapLayer`, qui la remplace dans Godot. *(cellules)*
- ~~Pas d’éditeur de `TileSet`. Si on en modifie un pendant que la palette est ouverte, il faut parfois la rouvrir.~~ Levée. Pas d’éditeur de `MeshLibrary` : elle doit déjà exister. *(cellules)*
- ~~Pas de terrains (raccords automatiques).~~ Levée. ~~Ni de pose au hasard.~~ Levée. Pas de motifs enregistrés dans le `TileSet`. *(cellules)*
- Le panneau **TileSet** suit le `TileMapLayer` sélectionné. Un `TileSet` ne s’ouvre pas depuis **Fichiers**. *(tuiles)*
- Un `TileSet` venu d’une scène instanciée ou d’un fichier binaire `.res` se lit seulement, comme une source enregistrée dans un autre fichier que lui. *(tuiles)*
- Les ombres, la navigation, le matériau d’une tuile et les remplacements de tuiles (*tile proxies*) ne se modifient pas. Ceux du fichier restent. *(tuiles)*
- Une donnée de tuile prend un des cinq types courants : texte, entier, nombre, oui ou non, couleur. Les autres types gardent leur valeur, sans s’afficher comme dans Godot. *(tuiles)*
- Les images d’une animation de tuile ont toutes la même durée : seule celle de la première se règle. *(tuiles)*
- Avec plusieurs tuiles choisies, les champs montrent les valeurs de la première, et la collision écrite est la même pour toutes. *(tuiles)*
- Un terrain se pose sur 16 384 cellules au plus à la fois. *(tuiles)*
- Chaque modification recopie la source : environ 0,7 s pour un atlas de 4 096 tuiles. *(tuiles)*
- Les cellules isométriques et hexagonales, les scènes comme tuiles et le retrait d’une couche n’ont pas de test de bout en bout. *(tuiles)*
- ~~Pas d’outil ligne, ni de sélection, copie ou déplacement de cellules.~~ Levée pour un `TileMapLayer`, pas pour une `GridMap`. *(cellules, sélection de tuiles)*
- Pendant qu’on peint des tuiles, **⌘C**, **⌘X** et **⌘V** agissent sur les cellules, pas sur les nœuds. Les cellules copiées passent d’une couche ou d’une scène à l’autre, mais se perdent quand l’aperçu redémarre. *(sélection de tuiles)*
- Choisir des cellules n’est pas une étape de l’historique, comme c’en est une dans Godot. Annuler un déplacement ou une coupe rend tout de même leur sélection. *(sélection de tuiles)*
- Un motif pris dans la vue a 1 024 cellules au plus. Une sélection plus grande se déplace et se copie, sans devenir le pinceau. *(sélection de tuiles)*
- Sur une grille isométrique ou hexagonale, une ligne passe par les cellules qu’elle traverse : elle peut différer d’une cellule de celle de Godot. *(sélection de tuiles)*
- Le passage d’une couche à l’autre ne met pas la couche choisie en valeur, et la liste des couches est l’arbre de scène. *(sélection de tuiles)*
- Le clic droit déplace la vue, alors qu’il efface dans l’éditeur de tuiles de Godot. La gomme est sur **E**. *(cellules)*
- Un rectangle ou un remplissage s’arrête à 65 536 cellules. *(cellules)*
- Sur une grille isométrique ou hexagonale, un rectangle suit les coordonnées des cellules, pas l’écran. Ces formes n’ont pas de test de bout en bout. *(cellules)*
- Une `GridMap` se peint sur des étages horizontaux seulement, pas sur les plans X et Z. Le choix de l’étage n’a pas de raccourci clavier. *(cellules)*
- Les meshes précalculés d’une `GridMap` (`baked_meshes`) ne sont pas mis à jour. *(cellules)*
- Une `GridMap` se sélectionne dans l’arbre, pas d’un clic dans la vue 3D. *(cellules)*
- Dans la palette, un mesh à une seule face tournée vers le bas, comme `Ceiling` du Platformer, a une image vide. *(cellules)*
- Annuler ou rétablir recharge toute la scène dans l’aperçu, ce qui peut se sentir sur une grande carte. Ce délai n’est pas mesuré. *(cellules)*
- Un fichier passé en `format=4` y reste si on gomme presque tout, alors que Godot revient à `format=3`. Il le corrige à son prochain enregistrement. *(cellules)*

## Réglages du projet (L5)

- La vue 3D garde les réglages qu’avait le projet à l’ouverture. Il faut rouvrir Workbench pour qu’elle suive un changement de rendu ou un nouvel autoload. *(projet)*
- Seuls les réglages que Godot connaît sans éditeur sont listés, avec ceux que le fichier contient. Un réglage ajouté par une extension apparaît seulement s’il est dans le fichier, sans ses choix. *(projet)*
- On ne peut pas créer un réglage personnel, ni une valeur propre à une plateforme (`.mobile`, `.web`…). Ceux du fichier se modifient. *(projet)*
- Les noms des réglages sont en anglais, sans leur description. La recherche ne connaît donc que l’anglais. *(projet)*
- Une description sur plusieurs lignes se modifie dans un champ d’une seule ligne : on ne peut pas y taper de retour à la ligne. *(projet)*
- Les traductions, les variables globales de shader, ~~les groupes globaux,~~ les extensions et les réglages d’import par défaut n’ont pas d’onglet. *(projet)*
- Une touche est toujours enregistrée par sa place sur le clavier, pour tous les appareils. Pas de choix entre place, lettre et caractère, ni d’appareil précis. *(projet)*
- La capture d’une touche par sa place et celle de Maj, Ctrl, Option ou Cmd seules n’ont pas de test de bout en bout : les tests simulent le nom de la touche. *(projet)*
- Un bouton de manette se choisit dans une liste : appuyer sur la manette ne l’ajoute pas. *(projet)*
- Un ancien projet peut contenir des codes de touches de Godot 3. Ils s’affichent « Touche inconnue », et Godot 4 ne les reconnaît pas non plus. *(projet)*
- Les actions ne se réordonnent pas. *(projet)*
- Un autoload est enregistré par son chemin `res://`, pas par son identifiant `uid://` : renommer son fichier casse le lien. *(projet)*
- L’annulation du panneau s’arrête si un autre programme change `project.godot`. Elle se perd à la fermeture. *(projet)*

## Ouvrir et créer un projet (L5)

- Les projets ne se retirent pas de la liste, et n’ont ni favoris ni étiquettes. Pas de renommage, de copie ni de suppression d’un projet. *(ouverture)*
- Un projet enregistré par une autre version de Godot est seulement signalé par sa couleur : rien ne le convertit, et ses scènes modifiées ici prennent le format de Godot 4.8. *(ouverture)*
- Un projet créé par Workbench n’est pas ajouté à la liste de Godot : il faut l’y importer. *(ouverture)*
- Ouvrir un projet laisse l’ancien ouvert dans sa fenêtre, comme les scènes ouvertes dans une autre fenêtre. Rien n’empêche d’ouvrir deux fois le même projet. *(ouverture)*
- Pas de projet à partir d’un modèle, d’un fichier ZIP ou de la bibliothèque de Godot. *(ouverture)*
- La première scène est vide : ni caméra, ni lumière. *(ouverture)*
- Seules les scènes `.tscn` s’ouvrent. Si la scène principale est un `.scn`, une autre scène est choisie. *(ouverture)*
- Le choix d’un dossier par la fenêtre de macOS, le double-clic, la création de la première scène d’un projet qui n’en a pas et le message d’un lancement qui échoue n’ont pas de test de bout en bout. *(ouverture)*
- Les journaux de `~/Library/Logs/GDSuite Workbench` ne sont jamais effacés. *(ouverture)*

## Vitesse d’ouverture (import gardé)

- La toute première ouverture d’un projet n’est pas plus rapide : Godot importe tout. *(ouverture rapide)*
- Dès qu’un fichier doit être importé, Godot relance son éditeur sans fenêtre et relit tout le projet : environ 3,5 s, même pour une seule image. Ajouter ou supprimer un script suffit. *(ouverture rapide)*
- Le premier affichage d’une scène aux matériaux lourds peut rester long, le temps que macOS compile les shaders : 76 s mesurées une fois sur `material_testers`, 8 s ensuite. L’import gardé n’y change rien. *(ouverture rapide)*
- Un import fait depuis le panneau **Import** n’est pas gardé : la prochaine ouverture le refait. *(ouverture rapide)*
- Après un import des seuls changements, **Sortie** peut ne plus montrer les avertissements d’import des fichiers inchangés. *(ouverture rapide)*
- Un module d’import ajouté par une extension qui lirait des fichiers `.txt`, `.md`, `.html`, `.css` ou `.json` ne serait pas relancé quand ils changent. *(ouverture rapide)*
- L’import gardé prend de la place : autant que le dossier `.godot` de chacun des 12 derniers projets. *(ouverture rapide)*

## Survivre à un plantage

- ~~Un aperçu bloqué mais toujours en vie n’est pas détecté : il faut choisir **Relancer l’aperçu** dans le menu.~~ Levée : après dix secondes de silence, un bandeau propose d’attendre ou de relancer. *(plantage)*
- Un aperçu qui prépare longtemps ses shaders fait aussi apparaître le bandeau « ne répond plus » : Workbench ne peut pas distinguer les deux cas. *(limites prioritaires)*
- La modification en cours de calcul quand Godot s’arrête est perdue. *(plantage)*
- Une vue qui regardait par une caméra de la scène revient à la vue libre. L’image d’une animation en cours d’aperçu ne revient pas non plus. *(plantage)*
- La copie de secours a jusqu’à une seconde de retard sur le travail. *(plantage)*
- Seuls les textes reviennent après un plantage de Workbench : l’historique et la sélection d’avant sont perdus. *(plantage)*
- Un script ouvert hors du projet n’est pas gardé. *(plantage)*
- Si plusieurs fenêtres du même projet ont planté, la copie la plus récente est proposée d’abord, les autres aux ouvertures suivantes. *(plantage)*
- Un projet déplacé ou renommé ne retrouve pas sa copie de secours. *(plantage)*
- Si une scène a disparu du disque, son travail ne revient pas dans l’éditeur. Sa copie reste dans `recovery/`. *(plantage)*
- Le bandeau de récupération ne montre pas les différences avec le disque. Si un fichier a changé entre-temps, Workbench le dit et **⌘Z** montre cette version. *(plantage)*

## Suivre les changements extérieurs

- **Enregistrer sous** crée seulement des scènes `.tscn` du projet. La fenêtre de macOS où choisir le nom n’a pas de test de bout en bout. *(gestes de tous les jours)*
- L’ouverture rapide montre huit résultats, sans image ni historique des derniers fichiers ouverts, contrairement à Godot. *(gestes de tous les jours)*
- Le disque n’est regardé qu’au retour dans la fenêtre, à l’ouverture et avant un enregistrement. Un changement fait pendant que Workbench est devant attend. Godot fait de même. *(changements extérieurs)*
- ~~Une scène ouverte puis supprimée du disque reste ouverte, comme dans Godot, mais Workbench ne sait pas la réenregistrer.~~ Levée : **⌘S** la recrée, avec son dossier. Une ressource `.tres` supprimée ne se recrée pas. *(changements extérieurs)*
- Il n’y a ni comparaison ni fusion des deux versions, et le choix vaut pour tous les fichiers nommés. Godot n’en propose pas non plus. *(changements extérieurs)*
- Un changement de `project.godot` ne pose pas de question, contrairement à Godot : le panneau **Projet** relit le fichier, car Workbench n’y garde rien de non enregistré. Un réglage de rendu ne change l’aperçu qu’à la prochaine ouverture. *(changements extérieurs)*
- ~~Une nouvelle classe globale (`class_name`) n’est connue de l’aperçu qu’à la prochaine ouverture.~~ Levée. Une extension modifiée n’est pas rechargée. *(changements extérieurs)*
- Pour connaître une classe ajoutée, déplacée ou supprimée, l’aperçu redémarre : environ 2,5 s sur le projet de démo, pendant lesquelles la scène ne se modifie pas. Comme après un arrêt, la vue par une caméra se ferme et les autres onglets retrouvent leur cadrage de départ. *(classes)*
- Les classes d’un script C# ou d’une extension ne sont pas relues : il faut rouvrir le projet. *(classes)*
- Une classe qui hérite d’une classe interne d’un autre script par son chemin, `extends "a.gd".B`, est donnée comme héritant de `RefCounted`. *(classes)*
- ~~Un script enregistré dans Workbench n’est pas relu par l’aperçu si ses classes ne changent pas : une variable `@export` ajoutée n’apparaît dans l’inspecteur qu’après un redémarrage de l’aperçu.~~ Levée. Un script modifié par un autre programme ne l’était pas non plus, contrairement à ce qui était écrit ici. *(classes, variables exportées)*
- Quand les variables `@export` d’un script de la scène changent, la scène est rechargée en entier. Cela attend la fin d’un geste ou d’une saisie. *(variables exportées)*
- Un script enregistré avec une erreur garde ses anciennes variables dans l’inspecteur jusqu’à sa correction, sans que l’inspecteur le dise. *(variables exportées)*
- Une variable `@export` change dans l’inspecteur à l’enregistrement du script, pas pendant la frappe. *(variables exportées)*
- ~~**⌘Q** pendant le chargement d’une scène était ignoré.~~ Levée : la fenêtre se ferme dès la fin du chargement. *(variables exportées)*
- Un nouveau script ou shader ne reçoit pas son fichier `.uid` : Godot le crée à sa prochaine ouverture. *(changements extérieurs)*
- Le retour réel du focus n’a pas de test de bout en bout : en test, la fenêtre reste derrière et le mode appelle la même vérification. *(changements extérieurs)*

## Gérer les fichiers (L5)

- ~~Un renommage ou un déplacement ne s’annule pas avec ⌘Z : il faut faire le chemin inverse.~~ Levée : ⌘Z après un clic dans **Fichiers**. *(fichiers)*
- ⌘Z ne reprend ni une création ni une mise à la corbeille : la corbeille de macOS garde les fichiers. Les déplacements annulables sont oubliés à la fermeture. *(plusieurs fichiers)*
- Les scènes et les scripts modifiés doivent aussi être enregistrés avant d’annuler un déplacement. *(plusieurs fichiers)*
- Les scènes n’ont pas d’image dans la grille, seulement leur icône. La taille des vignettes ne se règle pas. *(plusieurs fichiers)*
- Une liste ne défile pas quand on glisse un fichier vers son bord : le dossier visé doit être visible. *(plusieurs fichiers)*
- Les scènes et le script modifiés doivent être enregistrés avant de déplacer ou de supprimer. *(fichiers)*
- Une scène ouverte dont un lien change perd son historique d’annulation. *(fichiers)*
- Dans un script, seuls les chemins `res://` écrits entiers entre guillemets suivent. Un chemin relatif, comme `preload("pièce.tscn")`, ou construit par morceaux ne suit pas. *(fichiers)*
- Les liens dans les fichiers binaires (`.scn`, `.res`) ne sont pas réécrits. Godot les retrouve par leur identifiant quand ils en ont un. *(fichiers)*
- ~~Après le déplacement d’un script qui a un `class_name`, l’aperçu garde l’ancien chemin de la classe : il faut rouvrir le projet.~~ Levée. *(fichiers, classes)*
- Un fichier ajouté depuis l’ouverture par un autre programme se déplace, mais l’aperçu ne le connaît pas avant de rouvrir le projet, ou de l’importer depuis le panneau **Import**. *(fichiers)*
- Avant une suppression, un script utilisé seulement par son `class_name` n’est pas signalé. *(fichiers)*
- Une scène ouverte, ou un fichier nommé par une scène ouverte, ne se supprime pas. *(fichiers)*
- ~~Un seul fichier à la fois.~~ Levée pour déplacer et supprimer ; les réglages d’import restent pour un seul fichier. Pas de copie, ni de création d’une ressource `.tres` depuis ce panneau. *(fichiers)*
- Le menu n’indique que des commandes de fichier : pas d’ouverture dans le Finder. *(fichiers)*
- La vraie corbeille de macOS n’a pas de test : les tests en utilisent une à eux. *(fichiers)*

## Réglages d’import (L5)

- Un seul fichier à la fois. *(import)*
- Le type d’import ne se change pas : une image reste une texture, sans devenir une cubemap ou un `BitMap`. *(import)*
- ~~La fenêtre d’import avancée de Godot manque pour les modèles.~~ Levée par **Contenu du modèle**. Celle des polices manque encore : variations, langues et caractères préparés. Ce que Godot y a enregistré reste dans le fichier. *(import)*
- Les polices de remplacement et les couleurs échangées d’un SVG se lisent, sans se modifier. *(import)*
- La liste des réglages vient du code de Godot 4.8. Un réglage inconnu, d’une extension par exemple, s’affiche selon sa valeur, sans choix ni limites. *(import)*
- ~~Les modifications non réimportées sont perdues à la fermeture, sans avertissement.~~ Levée : la fermeture prévient. La question de macOS n’a pas de test de bout en bout. *(import)*
- L’import se fait dans l’aperçu, puis Godot le refait dans le projet à sa prochaine ouverture, ou au lancement du jeu avec F5. ~~Les fichiers qu’un modèle extrait n’arrivent dans le projet qu’à ce moment.~~ Levée : ils y sont copiés après la réimportation. *(import)*
- Godot cherche les changements dans tout le projet à chaque réimportation : sur un gros projet, elle peut être plus longue que l’import du fichier seul. *(import)*
- Une texture utilisée en 3D ne change pas de réglages toute seule, comme le fait l’éditeur Godot. *(import)*
- Les fichiers `.blend` et `.fbx` n’ont pas de test. *(import)*
- Les sons ne s’écoutent pas dans le panneau. *(import)*
- Le contenu d’un modèle n’a pas d’aperçu à lui : pas de forme de collision dessinée, de maillage isolé ni d’animation jouée avant la réimportation. *(contenu d’un modèle)*
- Un `BoneMap` se choisit parmi les fichiers du projet. Il ne se crée pas ici, et celui que Godot a mis dans le `.import` se lit sans se modifier. *(contenu d’un modèle)*
- Les avertissements de Godot sur la pose de repos d’un squelette ne s’affichent pas, et la liste des os à ne pas corriger se lit seulement. *(contenu d’un modèle)*
- Le contenu d’un `.blend` ou d’un `.dae` vient de son dernier import : un nœud écarté n’y est plus, et il faut l’importer une première fois. Seuls les `.glb` ont un test. *(contenu d’un modèle)*
- La lecture d’un très gros modèle peut figer la vue 3D un instant, la première fois. *(contenu d’un modèle)*
- **Enregistrer à part** met les fichiers à côté du modèle, sans choix du dossier. Pour extraire tous les matériaux, il faut le réglage **Extract** du modèle. *(contenu d’un modèle)*
- Annuler un réglage n’efface pas le fichier qu’une réimportation a déjà créé. *(contenu d’un modèle)*

## Débogueur (L5)

- ~~Les valeurs se lisent, sans se modifier.~~ Levée pour les propriétés d’un nœud du jeu. Une variable locale se lit seulement : Godot ne permet pas de la changer. *(débogueur)*
- ~~Pas de calcul d’expression.~~ Levée. Pas de point d’arrêt avec une condition. *(débogueur)*
- ~~L’arbre de scène du jeu en cours et le profileur ne sont pas repris.~~ Levée. Le profileur visuel, les courbes des moniteurs, la liste de la mémoire vidéo et les messages réseau de Godot ne le sont pas. *(débogueur)*
- Une valeur changée dans **Scène du jeu** ne vaut que pour la partie en cours : elle n’est pas écrite dans la scène, et ⌘Z ne l’annule pas. *(jeu en cours)*
- Les ressources, les transformations, les tableaux et les dictionnaires d’un nœud du jeu se lisent sans se modifier. Un choix se tape par son nom ou son numéro, sans liste. *(jeu en cours)*
- Une expression ne se calcule que pendant un arrêt, comme dans Godot. Une expression fausse donne `null`, et son erreur va dans **Sortie**. *(jeu en cours)*
- Le profileur garde les 600 dernières images et, pour chacune, les 64 fonctions les plus lentes. *(jeu en cours)*
- Un clic dans la fenêtre du jeu ne choisit pas un nœud : il se choisit dans l’arbre. *(jeu en cours)*
- Les erreurs qui n’arrêtent pas le jeu et les avertissements vont dans **Sortie**, sans liste à part. *(débogueur)*
- Pas de réglage pour ignorer les erreurs : une erreur de script arrête toujours le jeu, comme par défaut dans Godot. **F12** le fait continuer. *(débogueur)*
- Un point d’arrêt sur une ligne vide ou un commentaire est accepté, mais le jeu ne s’y arrête pas. *(débogueur)*
- Un script intégré à une scène ne s’ouvre pas à l’arrêt : seuls son nom et sa ligne s’affichent. *(débogueur)*
- Les scripts C# n’ont pas de débogueur. *(débogueur)*
- Entre une modification et son enregistrement, les lignes du jeu en cours et celles du script ne correspondent plus. *(débogueur)*
- Si un autre programme modifie un script fermé, ses points d’arrêt gardent leur ancien numéro de ligne. *(débogueur)*
- Quand plusieurs fils du jeu s’arrêtent, le panneau montre le dernier. Les autres apparaissent un par un en continuant. *(débogueur)*
- Un long tableau ne montre que ses 1 000 premiers éléments, et Godot n’envoie pas une valeur de plus de 1 Mo : elle s’affiche `null`. *(débogueur)*
- Les tests lancés par le menu **Jeu** tournent sans débogueur. *(débogueur)*
- Une seule partie à la fois : Godot peut en lancer plusieurs pour tester le réseau. *(débogueur)*
- macOS réserve parfois **F11** pour afficher le bureau. Le bouton du panneau et le menu **Jeu** restent utilisables. *(débogueur)*
- L’arrêt de plusieurs fils et le passage de la fenêtre au premier plan n’ont pas de test de bout en bout. *(débogueur)*

## Export (L5)

- Les modèles d’export ne se téléchargent pas depuis Workbench : il ouvre la page de Godot, puis installe le fichier `.tpz` choisi. *(export)*
- Les mots de passe, les clés de signature et la clé de chiffrement se règlent dans Godot. Le panneau montre seulement leur nom, sauf la clé de chiffrement. *(export)*
- Un texte sur plusieurs lignes, comme les scripts SSH ou les droits macOS supplémentaires, se lit sans se modifier. *(export)*
- La liste des scènes ou des ressources à exporter se remplit en tapant les chemins, sans cases à cocher ni glisser-déposer. Le détail fichier par fichier d’un serveur dédié se lit seulement. *(export)*
- Les avertissements de Godot sur un préréglage, comme un identifiant invalide, n’apparaissent qu’au moment de l’export, dans la Sortie. *(export)*
- Pas de bouton pour exporter tous les préréglages, pour choisir l’ordre de la liste, ni pour créer un pack de correctif. Les réglages d’un correctif se modifient. *(export)*
- Pas de lancement direct sur un téléphone, dans un navigateur ou par SSH. *(export)*
- Le modèle Android pour Gradle s’installe dans Godot. *(export)*
- Les options ajoutées par une extension apparaissent une fois écrites dans le fichier, avec le type de leur valeur, sans liste de choix. *(export)*
- Les options viennent de Godot 4.8 sur macOS. Une autre version demande de relancer `tests/export_options.sh`. *(export)*
- Un export commence par enregistrer la scène et le script, et ne tourne pas en même temps qu’un jeu lancé. *(export)*
- Vérifié : Linux avec de faux modèles, le pack, et une fois macOS à la main avec l’éditeur Godot comme modèle. Windows, Web, Android, iOS et visionOS n’ont pas été exportés. *(export)*
- Les fenêtres de macOS pour choisir un fichier n’ont pas de test de bout en bout. *(export)*

## Vérifications automatiques (outillage)

- `check.sh e2e` compte comme avertissement toute ligne contenant `WARNING` ou `ERROR`. Les erreurs que le mode `shader` provoque exprès y comptent aussi (11). *(check.sh)*
- Pendant les tests, les fenêtres s’ouvrent juste derrière la fenêtre active, sans prendre le clavier. Elles passent donc devant les fenêtres des autres applications, et se voient là où la fenêtre active ne les couvre pas. *(check.sh)*
- Une fenêtre de test cachée se dessine toutes les 50 ms, qu’elle ait changé ou non : gpui ne dit pas si elle doit être redessinée. *(check.sh)*
- Le mode `profiles` a besoin de la version démo : `check.sh` la compile en plus quand ce mode est demandé. *(check.sh)*
- Au-delà de quatre tests à la fois, le gain est nul sur un Mac à 8 cœurs. *(check.sh)*

### Contrôle de mise en page (`check.sh layout`)

- Il voit les contrôles qui ont un nom de test. `check.sh lint` exige ce nom pour les endroits cliquables et vérifie les exceptions de `tests/unnamed-controls.txt` : les gestes de la barre de titre et de la vue, et le clic en dehors d’un menu. *(noms des contrôles)*
- En 1240×760, ouvrir **Nœuds du projet** dans **Zones** peut masquer le champ du maillage dans l’Inspecteur. En 820×480, le panneau **Éditeur de shader** de l’interface Workbench peut n’avoir de place que pour son en-tête. *(noms des contrôles)*
- Un contrôle caché par un élément sans nom est trouvé, mais le rapport ne peut pas dire lequel. *(contrôle de mise en page)*
- Il ne visite pas la fenêtre des projets, les menus et les choix de fichier de macOS, les infobulles, la complétion du code, les questions posées avant de fermer, la découpe de SpriteFrames, les outils des scènes 2D, ni les menus des bus audio et des recherches de **Nœuds du projet**. *(contrôle de mise en page)*
- Les menus et les dialogues ne s’ouvrent que dans les interfaces Godot et Workbench. Les cinq autres n’ont que leurs panneaux visités. *(contrôle de mise en page)*
- Aux tailles 820×480 et 1728×1080, les menus d’en-tête et de panneau s’ouvrent sans clic, pour aller vite. **Fichiers modifiés ailleurs** et **L’aperçu ne répond plus** s’ouvrent toujours sans geste : seul un autre programme, ou un Godot bloqué, les fait apparaître. *(contrôle de mise en page)*
- Le sous-menu **Changer la casse** demande un texte sélectionné : il n’est pas visité. *(contrôle de mise en page)*
- Les flèches d’une rangée ne sont essayées qu’une fois par interface, à la première taille où elles apparaissent. Celles des rangées qu’un menu ou un dialogue ouvre ne le sont pas. *(contrôle de mise en page)*
- Un contrôle sans nom qui disparaît n’est pas signalé. *(contrôle de mise en page)*
- Un texte qui sort de son bouton sans être coupé ni couvert n’est pas signalé : il reste lisible, même s’il passe sur le bord. *(contrôle de mise en page)*
- Une seule scène 3D, une taille de texte et un thème : une autre scène ou un texte plus grand peuvent couper d’autres contrôles. *(contrôle de mise en page)*
- Un texte coupé en haut ou en bas n’est pas signalé : c’est aussi l’aspect d’une ligne au bord d’une liste qui défile. *(contrôle de mise en page)*
- Les noms, les valeurs, les chemins et le code du projet peuvent être raccourcis : c’est écrit dans `own_text` (`layout_check/visit.rs`). Un nombre, ou un texte dont il ne reste aucune lettre, est signalé. Le nom d’une propriété et l’indication d’un champ vide peuvent aussi être raccourcis, comme dans Godot : une infobulle les donne en entier. *(contrôle de mise en page)*
- La vue 3D est une vue de macOS, posée sur la fenêtre. Sans fenêtre, le contrôle compare seulement les rectangles : ce qui est sur la vue 3D pendant qu’elle est affichée est dit caché. *(contrôle de mise en page)*
- ~~Un texte dont il ne reste que quelques lettres au bord d’une rangée qui défile reste signalé quand plusieurs textes ont ces lettres : le contrôle ne le reconnaît pas après le défilement. Un nom qui finit par « … » aussi.~~ Levée : le contrôle suit toute la rangée quand la molette la déplace. *(contrôle de mise en page)*
- Un texte au bord d’une rangée qui se répète à l’identique, ou qui change pendant le défilement, reste signalé : le contrôle ne sait pas de combien elle a bougé. *(contrôle de mise en page)*
- Dans un panneau étroit, le nom du panneau (après son nom court, s’il en a un), la classe du nœud et l’indication d’un filtre disparaissent au lieu d’être coupés, et une infobulle les donne. Le détail de l’en-tête, comme le résumé d’une recherche ou « Lecture seule », est coupé par « … » une fois le nom parti, puis disparaît s’il n’y a de place que pour les boutons : l’infobulle de la poignée le donne alors. Dans les panneaux les plus étroits, les menus deviennent « ⋮ » et l’icône du panneau disparaît aussi. *(contrôle de mise en page)*
- Dans un Inspecteur de moins de 150 px, le pas des boutons − et + s’affiche sans le mot « Pas ». Un nombre trop long pour son champ est coupé après sa partie entière, ou disparaît : une infobulle le donne. Dans l’arbre de scène, un nom sans place pour une lettre disparaît aussi. *(contrôle de mise en page)*
- Le contrôle ne lit que ce qui est à l’écran : ce qu’un panneau qui défile cache plus bas n’est cherché que par son nom. Il ne regarde l’Inspecteur jusqu’au bout que pour deux nœuds, à côté de Recherche dans la plus petite fenêtre. *(contrôle de mise en page)*
- Les couleurs et les contrastes ne sont pas contrôlés. *(contrôle de mise en page)*
- ~~GitHub ne le lance pas : il faudrait compiler une deuxième fois Workbench, avec `testing`, puis y installer Godot et le projet Platformer.~~ Levée : le job `layout` reprend l’éditeur compilé pour les tests de bout en bout. *(contrôle de mise en page)*
- GitHub le lance sur Linux, avec les polices de Linux : un texte trop long seulement avec celles de macOS n’y est pas vu. *(contrôle de mise en page)*

## Code du host (découpage)

- `animation.rs` (2 438 lignes) et `document.rs` (2 147 lignes) restent à découper. *(découpage)*
- `startup.rs` garde `open` d’un seul bloc, environ 520 lignes : le lancement de Godot, la lecture du socket et l’état de départ. *(découpage)*
- Les nouveaux modules importent tout le crate avec `use crate::*;`. C’est court, mais on ne voit pas d’un coup d’œil ce qu’un module utilise. *(découpage)*
- `verify/reload.rs` (1 260 lignes) rassemble les contrôles de tous les tests après un rechargement. Ils iraient mieux à côté de chaque test. *(découpage)*
- Les tests de bout en bout gardent des drapeaux dans le code de l’éditeur (`self.modes.…`), là où un test doit intervenir. *(découpage)*

## Icônes

- Toutes les apparences utilisent les icônes de Godot. Aucun menu ne permet encore de choisir un autre jeu. *(icônes)*
- Une icône de bouton se dessine d’une seule couleur. Celles de Godot qui en ont plusieurs, comme **Disposition** ou les courbes de Bézier, perdent leurs couleurs. *(icônes)*
- Une classe sans icône prend celle de `Control`, `Node2D`, `Node3D` ou `Node`, alors que Godot remonte à la classe parente la plus proche. L’icône personnalisée d’un script (`@icon`) n’est pas lue. *(icônes)*
- L’icône d’un fichier vient de son extension. Un `.tres` montre donc une icône générique tant qu’il n’a pas d’aperçu. *(icônes)*
- Restent en texte : **Tests**, **Diagnostics**, **Unique**, **Enregistrer…**, la gestion des animations et les modes d’une piste. *(icônes)*
- Les GIF des démos, sauf ceux des interfaces et de la page [Différences](differences.md), montrent encore les anciens boutons. *(icônes)*

## Travailler avec un agent

Voir [l’alternance entre une personne et un agent](agent.md).

- Une proposition s’accepte ou se refuse en entier. *(agent)*
- L’agent ne fait que les actions de [la liste](actions.md). Il ne peut ni annuler, ni enregistrer, ni ouvrir une autre scène. *(agent)*
- Le fichier d’une ressource que la proposition modifie ne se voit changé que là où la scène l’utilise directement : pas dans une scène instanciée, ni dans une autre ressource. Le résultat accepté est juste. *(agent)*
- Dans « Après », les noms des vues multiples ne s’affichent pas, et une vue à travers une caméra de la scène garde les réglages de la caméra actuelle. *(agent)*
- L’aperçu d’une scène 2D passe par le même chemin, mais aucun test ne regarde son image. *(agent)*
- Une fenêtre du système, comme **Enregistrer sous**, ne fait pas attendre l’agent. *(agent)*
- Sur macOS, la vue ne s’ouvre qu’à un endroit à la fois : un menu ouvert au-dessus d’elle et la fiche ne se voient pas ensemble. *(agent)*
- Dans la plus petite fenêtre, avec un très grand texte, la fiche couvre le menu **Perspective** de la vue, et la phrase de l’agent n’y a qu’une ligne, coupée en bas. Elle défile. *(agent)*
- Un administrateur de l’ordinateur peut reprendre les droits du dossier de la connexion, comme de tout autre fichier. *(agent)*
- Tout programme lancé par le même compte peut utiliser la connexion quand elle est allumée : Workbench ne sait pas lequel est l’agent. *(agent)*

## Comparer deux versions d’une scène

- La comparaison se lit seulement : elle ne remet pas une ancienne valeur dans la scène. *(comparaison)*
- Elle va toujours d’un commit à la scène ouverte, pas d’un commit à un autre. Les 200 derniers commits de la scène sont proposés. *(comparaison)*
- Un changement dans une scène instanciée ou dans un fichier `.tres` ne se voit pas : seul le fichier de la scène ouverte est comparé. La vue dessine l’ancienne scène avec les fichiers d’aujourd’hui. *(comparaison)*
- Un fichier supprimé depuis manque dans l’ancienne scène dessinée. Une instance d’une scène supprimée n’y est qu’un petit cube. *(comparaison)*
- Une valeur qui n’a pas de place dans la vue, comme une couleur ou un script, entoure seulement le nœud en orange. *(comparaison)*
- Les formes CSG, les `MultiMesh`, les particules et les `GridMap` déplacées ne montrent que leur boîte, pas leur ancienne image. *(comparaison)*
- Sans `unique_id`, dans les scènes d’avant Godot 4.6, un nœud à la fois renommé et modifié apparaît comme supprimé puis ajouté. *(comparaison)*
- Une liste ou un dictionnaire modifié s’affiche en entier, coupé à 64 caractères. *(comparaison)*

## Magnétisme

- ~~Le magnétisme ne concerne que la vue 3D. La vue 2D garde ses pas fixes de 8 pixels, 15° et 10 %, avec **⇧**.~~ Levée : voir **Vue 2D**. *(magnétisme, vue 2D)*
- L’état et les pas sont les mêmes pour tous les projets. Godot les garde par projet. *(magnétisme)*
- Appuyer sur **⌘** ou **⇧** sans bouger la souris ne change le geste qu’au prochain mouvement. *(magnétisme)*
- ~~Coller un objet au sol (**Page suivante**) et accrocher un sommet à un autre (**B**) manquent.~~ Levée : voir **Placement dans la vue 3D**. *(magnétisme)*

## Placement dans la vue 3D

- ~~Les points d’un `Path2D` ou d’un `Path3D` se voient, mais ne se déplacent pas dans la vue. On ne peut pas non plus en ajouter, en enlever, ni régler l’inclinaison.~~ Levée, sauf l’inclinaison : voir **Poignées dans la vue**. *(placement)*
- Les points n’apparaissent que dans la vue active, et pour un seul nœud sélectionné. Un clic sur la courbe d’un `Path3D` ne le sélectionne pas : il faut passer par l’arbre. *(placement)*
- Une vue qui regarde par une caméra de la scène montre aussi les courbes, alors que le jeu ne les a pas. *(placement)*
- Le menu ne propose pas les choix de Godot « origine ou sommet » et « maillage ou collision ». L’origine sert seulement quand la sélection n’a pas de sommet, et **⇧** passe aux formes de collision. *(placement)*
- **B** cherche les sommets des `MeshInstance3D`, des formes CSG et des `CollisionShape3D`, pas ceux des `MultiMesh`, des `GridMap` ou des sprites. Un maillage déformé par un squelette garde ses sommets au repos. *(placement)*
- Sur un très gros maillage, la marque jaune peut suivre le pointeur avec du retard : tous ses sommets sont comparés. Ce délai n’a pas été mesuré. *(placement)*

## Poignées dans la vue

- L’inclinaison des points d’un `Path3D` n’a pas de poignée. Un point ajouté se pose face à la caméra, jamais sur une forme de collision comme le propose Godot. *(poignées)*
- Une forme ne se voit que quand son nœud est le seul sélectionné, et dans la vue active. Godot dessine toutes les formes de la scène. *(poignées)*
- Pas de poignées pour la portée des lumières, le champ des caméras, les articulations ni les os. *(poignées)*
- Les points se choisissent un par un. Il n’y a pas de « vider la courbe », ni de poignée au centre d’un polygone. *(poignées)*
- Ajouter ou retirer un point d’un `Polygon2D` ne change ni ses UV, ni ses couleurs par sommet, ni ses os. *(poignées)*
- Une forme partagée par plusieurs nœuds change pour tous, comme dans Godot. *(poignées)*
- Une forme de plus de 6 000 segments n’est pas dessinée. *(poignées)*

## Soleil et environnement d’aperçu

- Les réglages sont les mêmes pour toutes les scènes. Godot les garde pour chaque scène. *(soleil d’aperçu)*
- La direction du soleil se tape en degrés : il n’y a pas la sphère à tourner de Godot. *(soleil d’aperçu)*
- **Ajouter à la scène** met les nœuds à la fin de la racine, et non au début. *(soleil d’aperçu)*
- Avec les unités de lumière physiques, l’aperçu n’a pas les réglages de température ni d’exposition. *(soleil d’aperçu)*

## Menu « Perspective »

- Le menu est dans l’en-tête du panneau, et non dans un coin de la vue. Avec plusieurs vues, il agit sur la vue active. *(menu Perspective)*
- Il n’a pas les modes d’affichage de Godot (fil de fer, sans éclairage…), ni le verrou de rotation, la demi-résolution, les informations ou l’alignement d’un nœud sur la vue. *(menu Perspective)*
- Depuis une vue **Orthogonale**, choisir un côté puis tourner la vue passe en perspective. Dans Godot, elle reste orthogonale. *(menu Perspective)*
- Les six côtés n’ont pas de raccourci : ceux de Godot sont sur le pavé numérique, que GPUI ne distingue pas. *(menu Perspective)*

## Calques en grille

- Un clic droit sur une case ouvre tout de suite le champ du nom. Godot passe par un menu d’une seule entrée, **Rename Layer**. *(calques en grille)*
- Le nom d’un calque s’enregistre aussitôt dans `project.godot`, comme dans Godot. L’annuler se fait dans le panneau **Projet**, pas dans la scène. *(calques en grille)*
- Un nom changé hors de Workbench apparaît quand l’inspecteur relit un nœud. *(calques en grille)*
- Le panneau **TileSet** écrit encore ses calques comme une liste de numéros, et **Nœuds du projet** comme un nombre. *(calques en grille)*
- Un calque ne se tape plus comme un nombre dans l’inspecteur. Godot ne le permet pas non plus. *(calques en grille)*

## Groupes, verrou et historique

- Renommer ou supprimer un groupe ne change que la scène ouverte. Godot propose aussi de le faire dans toutes les scènes du projet. *(groupes et verrou)*
- Un groupe du projet s’enregistre aussitôt dans `project.godot`. Renommer un tel groupe demande donc deux annulations : une dans la scène, une dans les réglages du projet. *(groupes et verrou)*
- La description d’un groupe du projet se lit dans l’infobulle, mais ne s’écrit pas ici. *(groupes et verrou)*
- **⌥** et un clic droit ne donnent pas la liste des nœuds sous le pointeur : un nœud verrouillé se choisit dans l’arbre. *(groupes et verrou)*
- Les boutons du verrou et du regroupement ne sont pas dans la barre de la vue : ils sont dans les menus et au clic droit dans l’arbre. *(groupes et verrou)*
- Aller à une ligne éloignée de l’historique recharge la scène à chaque étape. *(historique)*
- L’historique ne montre pas les modifications des bus audio, des imports, des exports, des fichiers et des scripts, qui ont chacun leur annulation. Il se perd à la fermeture de la scène. *(historique)*

## Nœuds du projet

- Seuls les nombres, les textes, les booléens, les vecteurs et les couleurs se modifient en lot. Les ressources, les tableaux et les dictionnaires se cherchent seulement. *(modifier en lot)*
- `position`, `rotation` et `scale` d’un `Node3D` ne se cherchent pas : la scène les enregistre ensemble dans `transform`. *(modifier en lot)*
- Une valeur à l’intérieur d’une ressource intégrée se cherche (`mesh›size=…`), sans ses valeurs par défaut, et ne se modifie pas. *(modifier en lot)*
- Une scène fermée est écrite tout de suite sur le disque. Une scène ouverte est modifiée dans son onglet, sans être enregistrée. *(modifier en lot)*
- L’annulation d’un lot se perd à la fermeture de Workbench. Une scène modifiée depuis reste telle quelle, et le message la nomme. *(modifier en lot)*
- Les nœuds créés par un script pendant le jeu n’apparaissent pas. *(modifier en lot)*
- La liste s’arrête à 5 000 nœuds. *(modifier en lot)*
- Le résultat ne se met pas à jour seul si une scène change ensuite : relancez la recherche avec **Entrée**. *(modifier en lot)*

## Interfaces Zones, Duo, Documents et Autour de l’objet

- Chaque éditeur n’est affiché qu’une fois. Dans **Zones**, choisir un éditeur déjà affiché échange les deux zones, et on ne peut pas montrer deux fichiers de code ou deux arbres côte à côte. *(quatre interfaces)*
- ~~La vue 3D est une couche native : aucun menu ne peut flotter dessus.~~ Levée pour le menu des dispositions, celui d’un panneau et les dialogues : la vue est découpée à leur place. Les menus **Vue**, **Ajouter** et **Objet** s’ouvrent encore en bande sous l’en-tête et poussent le contenu. *(quatre interfaces, panneaux et nouvelle scène)*
- Les lignes qui restent en haut s’arrêtent à cinq. Pour un script, elles suivent les retraits : un bloc écrit sur une seule ligne n’en crée pas. *(quatre interfaces)*
- Dans **Autour de l’objet**, le code suit le nœud choisi, mais pas une sélection de plusieurs nœuds. *(quatre interfaces)*
- Passer le pointeur sur `$Nœud` dans le code ne montre pas encore ce nœud dans la vue. *(quatre interfaces)*
- Une scène ou une ressource ouverte comme texte n’est pas vérifiée avant l’écriture. Si elle est aussi ouverte dans la vue, Workbench demande laquelle garder, comme pour un changement extérieur. *(quatre interfaces)*
- Un fichier qui n’est pas en UTF-8 ne s’ouvre pas dans l’éditeur de code. *(quatre interfaces)*
- Les interfaces **Godot** et **Workbench** gardent leur éditeur de code d’avant, sans chemin ni lignes qui restent. *(quatre interfaces)*

## Apparence

- Les icônes viennent toujours de Godot, même avec le style Blender : celles de Blender ont une autre licence. *(apparence)*
- ~~Le code a deux jeux de couleurs, un sombre et un clair, tous deux de Godot.~~ Levée : Blender, Linear et Catppuccin ont les leurs. Linear n’a pas d’éditeur de code : ses couleurs de code sont tirées de sa palette. *(apparence, panneaux et nouvelle scène)*
- Le style change les coins, les espaces, les hauteurs, les boutons, les onglets et les champs. La disposition **Godot** garde plusieurs tailles fixes, comme la barre du haut et les onglets des panneaux. *(apparence)*
- Dans la barre latérale de **Linear**, les onglets remplacent les titres : pour déplacer l’arbre ou les fichiers, glissez-les depuis la liste **Panneaux** du menu. *(vignettes et Linear)*
- Le dessin d’un préréglage simplifie : il montre les panneaux d’origine, pas ceux que vous avez déplacés, et un contenu inventé. *(vignettes et Linear)*
- Avec le style **Linear**, seuls l’arbre, les fichiers, l’import et l’historique perdent leur cadre. La barre du haut reste celle de Workbench, avec les menus de la vue. *(vignettes et Linear)*
- **Documents** a maintenant le style et les couleurs de Workbench. Une fenêtre déjà en **Documents** garde ceux de Linear jusqu’au prochain choix de préréglage. *(vignettes et Linear)*
- La vue 3D, sa grille et ses poignées sont les mêmes dans tous les styles et tous les modes. *(apparence)*
- Les couleurs Linear et Catppuccin s’inspirent des originaux ; certaines sont ajustées pour rester lisibles. *(apparence)*
- On ne crée pas son propre style depuis l’application. ~~Ni ses propres couleurs.~~ Levée : un accent et un fond, le reste se calcule. *(apparence, texte et couleurs)*
- **Vos couleurs** sont un seul jeu, avec un fond sombre et un fond clair. Les couleurs du code suivent celles de Workbench. *(texte et couleurs)*
- Seule la police du style Linear et du style Godot est fournie (Inter). *(panneaux et nouvelle scène)*
- ~~La taille du texte et la densité ne se règlent pas.~~ Levée. Le texte du code garde sa taille, les barres de titre leur hauteur, et les panneaux leur largeur : en **Très grande**, des noms sont coupés dans un panneau étroit. *(texte et couleurs)*

## Panneaux et nouvelle scène

- Un panneau se place à côté d’un autre ou à un bord de la fenêtre. Il ne se détache pas dans sa propre fenêtre, comme Godot le permet. *(panneaux et nouvelle scène)*
- Les boutons de côté rouvrent la gauche et la droite. Un panneau du bas fermé en glissant se rouvre par sa poignée, au bord de la fenêtre, ou par le menu des dispositions. *(panneaux et nouvelle scène)*
- La racine d’une nouvelle scène doit être un `Node2D`, un `Node3D`, un `Control` ou une de leurs classes : l’aperçu n’ouvre pas une scène dont la racine est un simple `Node`, un `CanvasLayer` ou une `Window`. *(panneaux et nouvelle scène)*
- Une scène jamais enregistrée ne revient pas à l’ouverture suivante, et la lancer demande d’abord un nom : il faut relancer après l’enregistrement. *(panneaux et nouvelle scène)*
- Dans **Créer un nouveau Node**, les descriptions sont celles de Godot 4.8. 28 classes sur 289 restent en anglais, car Godot ne les a pas traduites. *(panneaux et nouvelle scène)*
- Les favoris et les récents de ce dialogue sont ceux de Workbench, pas ceux de l’éditeur Godot. Il n’a pas non plus le bouton de filtres de Godot. *(panneaux et nouvelle scène)*
- Dans l’aperçu, un autoload est connu par son nom et ses membres, mais ses valeurs restent celles de départ : son code ne tourne pas. *(panneaux et nouvelle scène)*

## Suivi des outils de Godot

La liste des outils absents ou partiels est dans [Couverture de Godot](couverture.md), écrite à partir de Godot lui-même.

- Le classement de chaque outil est un jugement, écrit à la main. Le contrôle vérifie qu’aucun outil de Godot n’est oublié et que les commandes et les tests cités existent, pas que notre outil se comporte comme celui de Godot. *(suivi des outils)*
- Le contenu des fenêtres, comme les réglages de l’éditeur ou du projet, et les gestes à la souris sans bouton ne sont pas dans la liste. *(suivi des outils)*
- Deux types de ressource font planter l’éditeur Godot 4.8 quand on les ouvre vides, `ScriptExtension` et `OpenXRDpadBindingModifier` : ils sont sautés. *(suivi des outils)*
- Le contrôle hebdomadaire ne suit que les versions stables de Godot, pas ses versions de test. *(suivi des outils)*

## Interface Godot

- Raccourcis de Godot sans équivalent, car la fonction manque : ~~enregistrer sous (**⇧⌘S**) et tout enregistrer (**⌥⇧⌘S**), ouverture rapide (**⌘P**, **⇧⌘O**),~~ trois vues (**⌘3**), outils Transformer et Sélectionner (**Q**, **V**), règle, ~~verrou et groupe (**⌘L**, **⌘G**), magnétisme (**Y**), copier et coller des nœuds, monter ou descendre un nœud (**⌘↑**, **⌘↓**),~~ coller en remplacement (**⌥V**), aide intégrée. *(interface Godot)*
- Les vues de face, de côté et de dessus au pavé numérique manquent aussi. La bibliothèque GPUI ne distingue pas ce pavé des autres chiffres. *(interface Godot)*
- La barre d’outils n’a pas les outils propres à la 2D. ~~Elle n’avait pas les réglages du soleil et de l’environnement d’aperçu.~~ La vue n’a pas de boussole. ~~Elle n’avait ni grille, ni axes du monde, ni menu « Perspective ».~~ *(interface Godot)*
- Les couleurs, la taille et le pas de la grille sont ceux de Godot par défaut. Ils ne se règlent pas, et les réglages de la grille faits dans Godot ne sont pas lus. *(grille et axes)*
- En perspective, seule la grille du sol existe, comme dans Godot par défaut. *(grille et axes)*
- Dans une vue de dessus, de face ou de droite cadrée sur un objet qui est de l’autre côté de l’origine, la grille et les axes passent devant tous les objets. *(grille et axes)*
- ~~La lumière des sondes de réflexion se calcule au fil des images dessinées. Juste après l’ouverture, une scène qui en contient paraît plus claire jusqu’aux premières actions dans la vue.~~ Levée : l’aperçu dessine tout seul les images qui manquent. *(grille et axes)*
- Juste après l’ouverture, la vue passe encore un court instant par une lumière fausse, claire puis sombre, le temps que les reflets se calculent. *(gestes de tous les jours)*
- Dans une scène qui a des sondes de réflexion, chaque action redessine jusqu’à 240 images avant que l’aperçu se repose. Le nombre d’images nécessaires est estimé, car Godot ne dit pas quand elles sont finies. *(limites prioritaires)*
- Absents : la bibliothèque d’assets, le mode film, **Lancer une scène personnalisée**. ~~L’**Éditeur de shader** et le panneau **Audio** manquaient aussi.~~ Levée : voir **Éditeur de shader** et **Audio**. *(interface Godot)*
- ~~Dans une fenêtre étroite, les noms de la barre du bas sont coupés ; le nom entier est dans l’infobulle. Godot les fait défiler.~~ Levée : ils défilent aussi, avec deux flèches. *(audio)*
- Une rangée d’onglets trop longue ne se fait pas défiler en glissant un onglet vers son bord : utilisez d’abord les flèches ou la molette. *(contrôle de mise en page)*
- **Jeu** ouvre le débogueur : le jeu garde sa propre fenêtre. **⌘,** ouvre les dispositions, car il n’y a pas de fenêtre de réglages de l’éditeur. ~~**⌘N** crée tout de suite le fichier de la scène.~~ Levée : une nouvelle scène est vide et propose sa racine, comme dans Godot. *(interface Godot, panneaux et nouvelle scène)*
- ~~Les fichiers n’ont ni favoris, ni tri, ni historique.~~ Levée. Sous l’arbre, une ligne d’actions apparaît pour le fichier choisi. *(interface Godot, favoris)*
- Un favori marqué pendant que l’éditeur Godot est ouvert sur le même projet peut être perdu : Godot garde sa liste en mémoire et récrit le fichier entier. *(favoris)*
- Un favori ne se glisse pas pour changer l’ordre, ni vers l’inspecteur ou un dossier : glissez le fichier depuis l’arbre. Le dossier `res://` ne peut pas être un favori. *(favoris)*
- Le tri par type compare les extensions, pas le type que Godot donne à une ressource `.tres`. *(favoris)*
- ~~Les calques s’écrivent comme un nombre et non comme une grille de cases.~~ Levée : voir **Calques en grille**. *(interface Godot)*
- ~~Les tests existants tournent dans l’interface Workbench. L’interface Godot a son propre mode, `interface`, qui ne refait pas chaque test.~~ Levée pour les gestes courants : 28 modes tournent aussi dans l’interface Godot, sous le nom `godot-<mode>`. *(interface Godot, tests de l’interface Godot)*
- `inspector`, `files` et `tabs` ne tournent que dans l’interface Workbench : ils cliquent sur les boutons **+** et **−**, la liste de fichiers et la croix d’un onglet inactif, que l’interface Godot n’a pas. Fermer une scène modifiée depuis son onglet n’est donc pas testé dans l’interface Godot. *(tests de l’interface Godot)*
- Dans l’interface Godot, les tests ouvrent d’un coup toutes les sections de l’inspecteur. Seul `interface` les ouvre d’un clic. *(tests de l’interface Godot)*
- Les modes qui ne touchent que la vue (`gizmos`, `group`, `box`…) et quelques modes d’animation ne sont pas refaits dans l’interface Godot, pour garder une suite courte. *(tests de l’interface Godot)*
- Les tests lisibles de `tests/features/` ne couvrent que l’arbre de scène et le changement d’une propriété. Ils comparent la scène, pas ce qui est dessiné, ni les messages. *(tests lisibles)*
- Le compte par fonctions n’existe que pour l’arbre de scène. Les autres domaines comptent encore des éléments, et leurs lignes du registre ne nomment que l’élément principal de chaque commande. *(registre des actions)*
- Dans le rejeu, Godot reçoit les actions de son panneau, pas de vrais clics. *(tests lisibles)*
- ~~Une copie s’appelle « LampeCopy » et non « Lampe2 », **Coller à côté** met le nœud à la fin, et un nom déjà pris est refusé au lieu d’être numéroté, contrairement à Godot. *(tests lisibles)*~~ Levée : les noms et les places sont ceux de Godot.
- Un nom déjà pris est numéroté sans séparateur, comme « Arbre2 ». Le réglage `editor/naming/node_name_num_separator` du projet, qui peut donner « Arbre 2 » ou « Arbre_2 », n’est pas suivi. *(noms et places comme Godot)*
- **Coller** et **Coller à côté** demandent un seul nœud choisi. Avec plusieurs, Godot prend le dernier. *(noms et places comme Godot)*

## Dépôt et distribution

- GitHub lance les tests de bout en bout sans fenêtre sous Linux, avec rendu logiciel. Le job macOS compile Workbench et lance les tests unitaires et Clippy. Les essais avec une vraie fenêtre restent à faire sur la plateforme concernée.
- Aucune version compilée n’est distribuée : il faut compiler l’éditeur. `package.sh` prépare une application pour les Mac Apple Silicon, que GitHub garde comme essai. Elle demande encore Godot 4.8, n’est pas signée avec un compte Apple et n’est pas notarisée : macOS la bloque après un téléchargement, jusqu’à ce qu’on l’autorise dans ses réglages. *(application compilée)*
- Les réglages et les onglets de Scene Workbench, l’ancien nom, sont repris au premier lancement, mais pas ses copies de secours : rouvrez l’ancienne version pour les récupérer. *(entrée dans GDSuite)*
- Les démos sont dans une release de GitHub et non dans Git : une ancienne version de la page montre donc les démos d’aujourd’hui. *(entrée dans GDSuite)*

## Windows

- L’éditeur se compile et ses tests de bout en bout tournent sans fenêtre, mais rien n’est distribué : `open.sh` demande Git Bash, Python et Rust. GitHub ne vérifie pas encore Windows. *(Windows)*
- La vraie fenêtre n’est pas testée. Elle n’a pas de boutons pour la réduire, l’agrandir et la fermer. *(Windows)*
- L’image de la vue passe par le processeur, sans texture partagée. *(Windows)*
- ~~`layout` compare des mesures faites avec les polices de macOS : il échoue sur Windows.~~ Levée : hors de macOS, une rangée qui tient en entier peut ne pas avoir de flèches, et un en-tête montrer l’autre nom de son panneau, sauf dans l’interface Godot, qui apporte sa police. Les tailles du Mac ne sont donc vérifiées que sur un Mac. *(Windows)*
- Un jeu lancé par un test s’arrête avec son éditeur, mais pas au bout de deux minutes comme sur macOS et Linux. *(Windows)*
- Un projet qui contient un lien symbolique ne s’ouvre que si Windows permet d’en créer, avec le mode développeur par exemple. *(Windows)*
- Godot 4.8 s’arrête parfois pendant son démarrage ou un import, surtout quand plusieurs tournent à la fois. Son code de sortie est `0xc06d007f`, aussi avec `--version` seul, ou il signale une erreur de mémoire pendant l’import. Un mode peut donc échouer sans rapport avec le changement : lisez son journal, puis relancez-le. *(Windows)*
- Dans les champs de Workbench, un accent tapé sans AltGr, comme **^** sur un clavier français, s’écrit tout de suite : **^** puis **e** donne « ^ê » ou « ^e », pas « ê ». L’éditeur de code n’a pas ce défaut, et un accent tapé avec AltGr se combine. *(Windows, accents)*
- Un nouveau worktree compile tout : il ne reprend pas la compilation d’un autre. *(Windows)*
