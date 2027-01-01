"""Proves, on the editor of tests/features.py, that a list of actions is done whole or not at all:
`do` in a session, docs/actions.md for a person. Each proof starts from the scene monde.tscn."""
import json
import subprocess

# Eight actions. Five of them are about a node that the list creates, or about its child.
CHAIN = [
    {"action": "create", "class": "Camera3D", "parent": "Jardin", "name": "Guet", "as": "guet"},
    {"action": "set_property", "node": "@guet", "property": "h_offset", "value": 0.5},
    {"action": "rename", "node": "Maison", "name": "Villa"},
    {"action": "reparent", "node": "Villa/Lampe", "parent": "@guet"},
    {"action": "rename", "node": "@guet", "name": "Tour"},
    {"action": "set_property", "node": "@guet/Lampe", "property": "omni_range", "value": 12.5},
    {"action": "set_property", "node": "@guet", "property": "v_offset", "value": 1.5},
    {"action": "create", "class": "Marker3D", "parent": "Villa", "name": "Guet"},
]
# What a person does to get the same. The range of the lamp is in a folded section: the action alone sets it.
GESTURES = [
    ("select", "Jardin"), ("create", "Camera3D"), ("rename", "Guet"), ("set", "h_offset", "0.5"),
    ("select", "Maison"), ("rename", "Villa"),
    ("drag", "row:Villa/Lampe", "row:Jardin/Guet"),
    ("select", "Jardin/Guet"), ("rename", "Tour"),
    ("one", CHAIN[5] | {"node": "Jardin/Tour/Lampe"}),
    ("select", "Jardin/Tour"), ("set", "v_offset", "1.5"),
    ("select", "Villa"), ("create", "Marker3D"), ("rename", "Guet"),
]

# A node made, placed, copied; then its copy moved, and the first one deleted.
LIFE = [
    {"action": "create", "class": "OmniLight3D", "parent": "Jardin", "name": "Phare", "as": "phare"},
    {"action": "transform", "node": "@phare", "position": [1, 2.5, -3], "rotation": [0, 90, 0]},
    {"action": "duplicate", "nodes": ["@phare"], "as": ["copie"]},
    {"action": "transform", "node": "@copie", "position": [4, 2.5, -3]},
    {"action": "set_property", "node": "@copie", "property": "omni_range", "value": 7.5},
    {"action": "delete", "nodes": ["@phare"]},
    {"action": "reparent", "node": "@copie", "parent": "Maison"},
]


def ask(editor, actions, *words):
    """What the session answers, refusals included."""
    done = subprocess.run([editor.program, "--do", editor.folder / "socket", "do", json.dumps(actions), *words], capture_output=True, text=True, encoding="utf-8")
    answer = json.loads(done.stdout)
    assert done.returncode == ("error" in answer or "errors" in answer), f"code {done.returncode} : {answer}"
    return answer


def seen(editor):
    """All that an action could change."""
    state = editor.do("state")
    return {name: state[name] for name in ("selection", "dirty", "undo", "nodes", "scene")} | {"text": editor.text()}


def by_hand(editor):
    for verb, *words in GESTURES:
        if verb in ("create", "rename"):
            editor.do("run", {"create": "AddNode", "rename": "Rename"}[verb])
            editor.do("type", *words)
            editor.do("key", "enter")
        elif verb == "set":
            editor.do("press", f"prop:{words[0]}")
            editor.do("type", words[1])
            editor.do("key", "enter")
        elif verb == "one":
            ask(editor, words)
        else:
            editor.do(verb, *words)
    return editor.text()


def one_undo(editor, start, say):
    done = ask(editor, CHAIN)
    if "error" in done:
        return say(f"refusé : {done['error']}")
    after = seen(editor)
    if after["undo"] != ["Création de Guet et 7 autres actions"]:
        say(f"l’historique n’a pas une seule étape, avec son nom : {after['undo']}")
    if after["selection"] != ["Jardin/Tour/Lampe"]:
        say(f"la sélection ne suit pas son nœud : {after['selection']}")
    if done["created"] != ["Jardin/Tour", "Villa/Guet"]:
        say(f"les nœuds créés ne sont pas ceux attendus : {done['created']}")
    editor.do("run", "Undo")
    if editor.text() != start:
        say("annuler une fois ne rend pas la scène de départ")
    editor.do("run", "Redo")
    if editor.text() != after["text"]:
        say("rétablir ne rend pas le résultat")
    editor.undo_all()
    if by_hand(editor) != after["text"]:
        say("les mêmes gestes, un par un, donnent une autre scène")


def nothing_when_one_fails(editor, start, say):
    before = seen(editor)
    for place, wrong, part in [
        (3, {"action": "rename", "node": "Maison", "name": "A"}, "Maison"),
        (4, {"action": "create", "class": "Camion", "parent": "."}, "classe"),
        # These two are found by Godot, once it has done the actions before.
        (2, {"action": "set_property", "node": "Jardin", "property": "vitesse", "value": 3}, ""),
        (5, {"action": "set_property", "node": "@guet", "property": "h_offset", "value": "loin"}, ""),
    ]:
        done = ask(editor, [*CHAIN[:place], wrong, *CHAIN[place:]])
        refused = done.get("refused", {})
        if (refused.get("index"), refused.get("name")) != (place, wrong["action"]) or not refused["reason"] or part not in refused["reason"]:
            say(f"l’erreur ne dit pas l’action {place + 1}, {wrong['action']} : {done}")
        if not done.get("error", "").startswith(f"Action {place + 1} ({wrong['action']}) : "):
            say(f"l’erreur ne se lit pas : {done.get('error')}")
        if seen(editor) != before:
            say(f"l’action {place + 1} est refusée, mais l’éditeur a changé")


def twice_the_same(editor, start, say):
    texts = []
    for _ in range(2):
        ask(editor, CHAIN)
        texts.append(editor.text())
        editor.undo_all()
    if texts[0] != texts[1] or texts[0] == start:
        say("le même enchaînement donne deux scènes")


def computing_changes_nothing(editor, start, say):
    before = seen(editor)
    plan = ask(editor, CHAIN, "--plan")
    if "error" in plan:
        return say(f"refusé : {plan['error']}")
    if seen(editor) != before:
        say("calculer a changé la scène, l’historique ou la sélection")
    # Godot took back what it tried: it says the same again, then does it.
    again = ask(editor, CHAIN, "--plan")
    if {**again, "ms": 0} != {**plan, "ms": 0}:
        say("calculer deux fois donne deux résultats")
    done = ask(editor, CHAIN)
    if "error" in done:
        return say(f"refusé après le calcul : {done['error']}")
    if editor.text() != plan["text"]:
        say("appliquer ne donne pas la scène calculée")
    if [change["action"] for change in plan["changes"]] != list(range(len(CHAIN))) or done["changes"] != plan["changes"]:
        say(f"la liste des changements n’a pas une ligne par action : {plan['changes']}")
    print("PLAN " + " | ".join(change["text"] for change in plan["changes"]))


def whole_life(editor, start, say):
    before = seen(editor)
    plan = ask(editor, LIFE, "--plan")
    if "error" in plan:
        return say(f"refusé : {plan['error']}")
    if seen(editor) != before or {**ask(editor, LIFE, "--plan"), "ms": 0} != {**plan, "ms": 0}:
        say("calculer a changé la scène, l’historique, la sélection, ou ce que Godot répond")
    print("LIFE " + " | ".join(change["text"] for change in plan["changes"]))
    done = ask(editor, LIFE)
    after = seen(editor)
    if after["text"] != plan["text"] or done["created"] != ["Maison/Phare2"]:
        say(f"appliquer ne donne pas le calcul : {done.get('created')}")
    if after["undo"] != ["Création de Phare et 6 autres actions"]:
        say(f"l’historique n’a pas une seule étape : {after['undo']}")
    editor.do("run", "Undo")
    if editor.text() != start:
        say("annuler une fois ne rend pas la scène de départ")
    editor.do("run", "Redo")
    if editor.text() != after["text"]:
        say("rétablir ne rend pas le résultat")
    editor.undo_all()
    # One by one, Godot loads the scene again between two: what it tried on the scene shown was right.
    places = {"@phare": "Jardin/Phare", "@copie": "Jardin/Phare2"}
    for action in LIFE:
        alone = {name: [places.get(node, node) for node in value] if name == "nodes" else places.get(value, value) if name == "node" else value
                 for name, value in action.items() if name != "as"}
        done = ask(editor, [alone])
        if "error" in done:
            say(f"seule, l’action est refusée : {done['error']}")
    if editor.text() != after["text"]:
        say("les mêmes actions, une par une, donnent une autre scène")


def copies_like_the_originals(editor, start, say):
    """A copy that Godot only tried has all that the scene gives: a branch, an instance, and the node shown as selected."""
    for node, child in [("Maison", "/Lampe"), ("Coffre", ""), ("Maison/Mur", "")]:
        editor.do("select", node)
        copied = {"action": "duplicate", "nodes": [node], "as": ["copie"]}
        then = {"action": "transform", "position": [1, 2, 3], "rotation": [10, 20, 30], "scale": [2, 2, 2]}
        together = ask(editor, [copied, then | {"node": "@copie" + child}], "--plan")
        ask(editor, [{name: value for name, value in copied.items() if name != "as"}])
        ask(editor, [then | {"node": node + "2" + child}])
        if "error" in together or together["text"] != editor.text():
            say(f"la copie de {node} n’est pas la même dans un enchaînement : {together.get('error')}")
        editor.undo_all()


def godot_takes_back_its_tries(editor, start, say):
    """The scene of Workbench never saw the tries, and only Godot could keep one. So it answers the same
    question before and after each: about the node deleted, the name of the copy, and the pose left."""
    # Godot is asked only when an action needs it, such as this one. It does all those before.
    last = {"action": "transform", "node": "Coffre", "position": [0, 0, 1]}
    for tried, question in [
        ({"action": "delete", "nodes": ["Maison"]}, [{"action": "transform", "node": "Maison/Lampe", "position": [1, 2, 3]}]),
        ({"action": "duplicate", "nodes": ["Maison/Mur"]}, [
            {"action": "create", "class": "OmniLight3D", "parent": "Maison", "name": "Mur2", "as": "feu"},
            {"action": "set_property", "node": "@feu", "property": "omni_range", "value": 7.5},
        ]),
        ({"action": "transform", "node": "Jardin", "position": [1, 2, 3], "scale": [2, 2, 2]}, [{"action": "transform", "node": "Jardin", "rotation": [0, 30, 0]}]),
    ]:
        before = ask(editor, question, "--plan")
        for done in (before, ask(editor, [tried, last], "--plan")):
            if "error" in done:
                say(f"refusé : {done['error']}")
        after = ask(editor, question, "--plan")
        if {**after, "ms": 0} != {**before, "ms": 0}:
            say(f"Godot a gardé l’essai de {tried} : {after.get('error') or after['changes']}")


def refused_targets(editor, start, say):
    before = seen(editor)
    for actions, place, part in [
        ([{"action": "delete", "nodes": ["Maison"]}, {"action": "transform", "node": "Maison/Lampe", "position": [0, 0, 0]}], 1, "l’a supprimé"),
        ([LIFE[0], LIFE[1], {"action": "delete", "nodes": ["Jardin"]}, LIFE[3] | {"node": "@phare"}], 3, "l’a supprimé"),
        ([{"action": "delete", "nodes": ["."]}], 0, "racine"),
        ([{"action": "duplicate", "nodes": ["."]}], 0, "racine"),
        ([{"action": "delete", "nodes": ["Coffre/Couvercle"]}], 0, "autre scène"),
        ([{"action": "duplicate", "nodes": ["Coffre/Couvercle"]}], 0, "autre scène"),
        ([{"action": "transform", "node": "Coffre/Couvercle", "position": [0, 1, 0]}], 0, "autre scène"),
        ([{"action": "transform", "node": "Jardin", "scale": [1, 0, 1]}], 0, "non nuls"),
        ([{"action": "transform", "node": "Maison/Lampe/Minuteur", "position": [0, 1, 0]}], 0, "pas de pose"),
    ]:
        for words in ([], ["--plan"]):
            done = ask(editor, actions, *words)
            refused = done.get("refused", {})
            if (refused.get("index"), refused.get("name")) != (place, actions[place]["action"]) or part not in refused["reason"]:
                say(f"il fallait un refus de l’action {place + 1}, avec « {part} » : {done}")
            if seen(editor) != before:
                say(f"{actions[place]} est refusée, mais l’éditeur a changé")


def prove(editor, start):
    found = []
    for name, proof in {
        "Enchaîner huit actions, annuler en une fois, rétablir": one_undo,
        "Une action refusée au milieu : rien ne change": nothing_when_one_fails,
        "Le même enchaînement deux fois donne le même fichier": twice_the_same,
        "Calculer sans appliquer ne change rien": computing_changes_nothing,
        "Créer, placer, dupliquer, déplacer la copie, supprimer l’original": whole_life,
        "Une copie encore à l’essai dans Godot est comme l’original": copies_like_the_originals,
        "Ce que Godot essaie pour un calcul est défait": godot_takes_back_its_tries,
        "Une cible supprimée, la racine et un nœud d’une instance sont refusés": refused_targets,
    }.items():
        problems = []
        editor.undo_all()
        editor.do("select", "Maison/Lampe")
        proof(editor, start, problems.append)
        editor.undo_all()
        if editor.text() != start:
            problems.append("la scène de départ n’est pas revenue")
        found.append((name, problems))
    return found
