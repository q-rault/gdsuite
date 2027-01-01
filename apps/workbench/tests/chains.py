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


def prove(editor, start):
    found = []
    for name, proof in {
        "Enchaîner huit actions, annuler en une fois, rétablir": one_undo,
        "Une action refusée au milieu : rien ne change": nothing_when_one_fails,
        "Le même enchaînement deux fois donne le même fichier": twice_the_same,
        "Calculer sans appliquer ne change rien": computing_changes_nothing,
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
