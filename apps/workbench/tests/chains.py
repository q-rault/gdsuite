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

# A whole platform: a body, its box drawn and the same box to walk on, then its place.
PLATFORM = [
    {"action": "create", "class": "StaticBody3D", "parent": ".", "name": "Plateforme", "as": "sol"},
    {"action": "create", "class": "MeshInstance3D", "parent": "@sol", "name": "Forme", "as": "forme"},
    {"action": "set_property", "node": "@forme", "property": "mesh", "value": {"new": "BoxMesh"}},
    {"action": "set_property", "node": "@forme", "property": "mesh›size", "value": [4, 0.5, 4]},
    {"action": "create", "class": "CollisionShape3D", "parent": "@sol", "name": "Collision", "as": "collision"},
    {"action": "set_property", "node": "@collision", "property": "shape", "value": {"new": "BoxShape3D"}},
    {"action": "set_property", "node": "@collision", "property": "shape›size", "value": [4, 0.5, 4]},
    {"action": "transform", "node": "@sol", "position": [3, 1.5, -2]},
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
        ({"action": "set_property", "node": "Maison/Mur", "property": "mesh", "value": None}, [{"action": "set_property", "node": "Maison/Mur", "property": "mesh›size", "value": [1, 2, 3]}]),
        ({"action": "set_property", "node": "Maison/Mur", "property": "mesh›material", "value": {"new": "StandardMaterial3D"}}, [{"action": "set_property", "node": "Maison/Mur", "property": "mesh›material", "value": {"new": "ORMMaterial3D"}}]),
        ({"action": "transform", "node": "Jardin", "position": [1, 2, 3], "scale": [2, 2, 2]}, [{"action": "transform", "node": "Jardin", "rotation": [0, 30, 0]}]),
    ]:
        before = ask(editor, question, "--plan")
        for done in (before, ask(editor, [tried, last], "--plan")):
            if "error" in done:
                say(f"refusé : {done['error']}")
        after = ask(editor, question, "--plan")
        if {**after, "ms": 0} != {**before, "ms": 0}:
            say(f"Godot a gardé l’essai de {tried} : {after.get('error') or after['changes']}")


def one_by_one(editor, actions, places):
    """The same actions, each alone: Godot loads the scene between two."""
    for action in actions:
        alone = {name: [places.get(node, node) for node in value] if name == "nodes" else places.get(value, value) if name in ("node", "parent") else value
                 for name, value in action.items() if name != "as"}
        done = ask(editor, [alone])
        assert "error" not in done, f"seule, l’action est refusée : {done['error']}"
    return editor.text()


def whole_platform(editor, start, say):
    before = seen(editor)
    plan = ask(editor, PLATFORM, "--plan")
    if "error" in plan:
        return say(f"refusé : {plan['error']}")
    if seen(editor) != before or {**ask(editor, PLATFORM, "--plan"), "ms": 0} != {**plan, "ms": 0}:
        say("calculer a changé la scène, l’historique, la sélection, ou ce que Godot répond")
    print("PLATFORM " + " | ".join(change["text"] for change in plan["changes"]))
    texts = []
    for _ in range(2):
        ask(editor, PLATFORM)
        after = seen(editor)
        texts.append(after["text"])
        if after["undo"] != ["Création de Plateforme et 7 autres actions"]:
            say(f"l’historique n’a pas une seule étape : {after['undo']}")
        editor.do("run", "Undo")
        if editor.text() != start:
            say("annuler une fois ne rend pas la scène de départ")
    editor.do("run", "Redo")
    if {*texts, editor.text()} != {plan["text"]}:
        say("calculer, appliquer deux fois et rétablir ne donnent pas le même fichier")
    editor.undo_all()
    if one_by_one(editor, PLATFORM, {"@sol": "Plateforme", "@forme": "Plateforme/Forme", "@collision": "Plateforme/Collision"}) != plan["text"]:
        say("les mêmes actions, une par une, donnent une autre scène")
    return plan["text"]


def copies_share(editor, start, say):
    """As in Godot: a copy has the resource of the first node, until it takes its own."""
    grown = {"action": "set_property", "node": "@copie/Forme", "property": "mesh›size", "value": [8, 0.5, 8]}
    copied = [*PLATFORM, {"action": "duplicate", "nodes": ["@sol"], "as": ["copie"]}]
    shared = ask(editor, [*copied, grown], "--plan")
    if "error" in shared:
        return say(f"refusé : {shared['error']}")
    if (shared["text"].count("Vector3(8, 0.5, 8)"), shared["text"].count('type="BoxMesh"')) != (1, 2):
        say("la copie ne partage pas la ressource de l’original")
    own = ask(editor, [*copied, grown | {"property": "mesh", "value": {"new": "BoxMesh"}}, grown], "--plan")
    if (own["text"].count("Vector3(8, 0.5, 8)"), own["text"].count("size = Vector3(4, 0.5, 4)"), own["text"].count('type="BoxMesh"')) != (1, 2, 3):
        say("une ressource créée dans la copie change aussi celle de l’original")
    ask(editor, [*copied, grown | {"property": "mesh", "value": {"new": "BoxMesh"}}, grown])
    if editor.text() != own["text"]:
        say("appliquer ne donne pas la scène calculée")
    return own["text"]


def resources_in_resources(editor, start, say):
    """A resource in one that the list makes, a file, and a slot filled, emptied and filled again."""
    give = lambda property, value, node="Maison/Mur": {"action": "set_property", "node": node, "property": property, "value": value}
    actions = [
        give("mesh›material", {"new": "StandardMaterial3D"}), give("mesh›material›metallic", 0.5),
        give("material_overlay", {"new": "StandardMaterial3D"}), give("material_overlay›roughness", 0.25),
        {"action": "create", "class": "MeshInstance3D", "parent": "Jardin", "name": "Dalle"},
        give("mesh", {"file": "res://socle.tres"}, "Jardin/Dalle"), give("mesh", None, "Jardin/Dalle"),
        give("mesh", {"new": "SphereMesh"}, "Jardin/Dalle"), give("mesh", {"new": "CylinderMesh"}, "Jardin/Dalle"),
        give("mesh›height", 3, "Jardin/Dalle"),
    ]
    # The selection is drawn with the overlay: the answer must not depend on it.
    plans = []
    for node in ("Maison/Mur", "Jardin"):
        editor.do("select", node)
        plans.append({**ask(editor, actions, "--plan"), "ms": 0})
    if "error" in plans[0] or plans[0] != plans[1]:
        return say(f"le calcul est refusé, ou dépend de la sélection : {[plan.get('error') for plan in plans]}")
    text = plans[0]["text"]
    if "SphereMesh" in text or "socle.tres" in text or "height = 3.0" not in text:
        say("une ressource remplacée reste dans la scène")
    if one_by_one(editor, actions, {}) != text:
        say("les mêmes actions, une par une, donnent une autre scène")
    editor.undo_all()
    same = ask(editor, [give("mesh", None, "Maison/Mur"), give("mesh", None, "Maison/Mur")], "--plan")
    if [change["changes"] for change in same["changes"]] != [True, False]:
        say(f"vider deux fois compte deux changements : {same['changes']}")
    return text


def one_resource_file(editor, start, say):
    """A property of a file goes to the file, as in the inspector, and one undo gives both back."""
    dalle = [PLATFORM[1] | {"parent": "."}, {"action": "set_property", "node": "@forme", "property": "mesh", "value": {"file": "res://socle.tres"}}]
    grown = {"action": "set_property", "node": "@forme", "property": "mesh›size", "value": [3, 0.5, 3]}
    material = grown | {"property": "mesh›material", "value": {"new": "StandardMaterial3D"}}
    done = ask(editor, [*dalle, grown, material, material | {"property": "mesh›material›metallic", "value": 0.5}])
    if "error" in done:
        return say(f"refusé : {done['error']}")
    if "Vector3(3, 0.5, 3)" in editor.text() or 'path="res://socle.tres"' not in editor.text() or "StandardMaterial3D" in editor.text():
        say("le fichier et la scène ne sont pas ceux attendus")
    asked = [grown | {"node": "Forme", "value": [2, 0.5, 2]}]
    told = ask(editor, asked, "--plan")["changes"][0]["text"]
    if told != "Forme · size : Vector3(3, 0.5, 3) → Vector3(2, 0.5, 2)":
        say(f"Godot ne lit pas la nouvelle taille du fichier : {told}")
    editor.do("run", "Undo")
    if editor.text() != start:
        say("annuler une fois ne rend pas la scène de départ")
    ask(editor, dalle)
    if ask(editor, asked, "--plan")["changes"][0]["changes"]:
        say("annuler ne rend pas le fichier")


def surfaces_come_back(editor, start, say):
    """Godot forgets the materials of the surfaces when their mesh leaves: a try must give them back too."""
    give = lambda property, value: {"action": "set_property", "node": "Maison/Mur", "property": property, "value": value}
    made = ask(editor, [give("surface_material_override/0", {"new": "StandardMaterial3D"}), give("surface_material_override/0›metallic", 0.5)])
    if "error" in made:
        return say(f"refusé : {made['error']}")
    question = [give("surface_material_override/0›metallic", 0.25)]
    before = ask(editor, question, "--plan")
    for value in (None, {"new": "PointMesh"}, {"new": "ArrayMesh"}):
        tried = ask(editor, [give("mesh", value), give("layers", 3)], "--plan")
        after = ask(editor, question, "--plan")
        if "error" in before or "error" in tried or {**after, "ms": 0} != {**before, "ms": 0}:
            say(f"Godot a perdu le matériau de la surface après l’essai de {value} : {after.get('error') or tried.get('error')}")


def refused_resources(editor, start, say):
    before = seen(editor)
    give = lambda node, property, value: {"action": "set_property", "node": node, "property": property, "value": value}
    for action, part in [
        (give("@forme", "mesh", {"new": "BocMesh"}), "pas de classe de ressource « BocMesh »"),
        (give("@forme", "mesh", {"new": "Node3D"}), "pas de classe de ressource « Node3D »"),
        (give("@forme", "mesh", {"new": "BoxShape3D"}), "« BoxShape3D » ne va pas dans mesh, qui prend Mesh."),
        (give("@forme", "mesh", {"new": "PrimitiveMesh"}), "ne se crée pas vide"),
        (give("@forme", "mesh", {"file": "res://absent.tres"}), "pas de ressource res://absent.tres"),
        (give("@forme", "mesh", {"file": "socle.tres"}), "pas de ressource socle.tres"),
        (give("@forme", "material_override", {"file": "res://socle.tres"}), "est un BoxMesh : il ne va pas dans material_override"),
        (give("@forme", "maille", {"new": "BoxMesh"}), "pas de propriété maille"),
        (give("@forme", "cast_shadow", None), "n’est pas un emplacement de ressource"),
        (give("@forme", "skin›nom", {"new": "BoxMesh"}), "l’emplacement d’avant est vide"),
        (give("@forme", "mesh", {"new": "BoxMesh", "size": [1, 1, 1]}), "sans rien d’autre"),
        (give("Coffre/Couvercle", "script", {"file": "res://socle.tres"}), "autre scène"),
        (give("Ici", "mesh", None), "Aucun nœud Ici"),
    ]:
        for words in ([], ["--plan"]):
            done = ask(editor, [*PLATFORM[:3], action, *PLATFORM[3:]], *words)
            refused = done.get("refused", {})
            if (refused.get("index"), refused.get("name")) != (3, "set_property") or part not in refused["reason"]:
                say(f"il fallait un refus de l’action 4, avec « {part} » : {done.get('error', done)}")
            if seen(editor) != before:
                say(f"{action} est refusée, mais l’éditeur a changé")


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


PROOFS = {
    "Enchaîner huit actions, annuler en une fois, rétablir": one_undo,
    "Une action refusée au milieu : rien ne change": nothing_when_one_fails,
    "Le même enchaînement deux fois donne le même fichier": twice_the_same,
    "Calculer sans appliquer ne change rien": computing_changes_nothing,
    "Créer, placer, dupliquer, déplacer la copie, supprimer l’original": whole_life,
    "Une copie encore à l’essai dans Godot est comme l’original": copies_like_the_originals,
    "Ce que Godot essaie pour un calcul est défait": godot_takes_back_its_tries,
    "Monter une plateforme complète, annuler en une fois, deux fois le même fichier": whole_platform,
    "Une copie partage ses ressources, puis prend la sienne": copies_share,
    "Une ressource dans une ressource, un emplacement rempli puis vidé": resources_in_resources,
    "Régler un fichier de ressource dans un enchaînement": one_resource_file,
    "Essayer un autre maillage rend les matériaux de ses surfaces": surfaces_come_back,
    "Une ressource qui ne va pas est refusée, avec son rang": refused_resources,
    "Une cible supprimée, la racine et un nœud d’une instance sont refusés": refused_targets,
}


def prove(editor, start, folder, exact, proofs, starts):
    """`exact` takes the scenes that Godot must save as they are, written in `folder`. `starts` hears the name of each."""
    found = []
    for name, proof in proofs.items():
        starts(name)
        problems = []
        editor.undo_all()
        editor.do("select", "Maison/Lampe")
        text = proof(editor, start, problems.append)
        if text:
            (folder / f"{proof.__name__}.tscn").write_text(text, encoding="utf-8", newline="\n")
            exact[f"{proof.__name__}.tscn"] = (name, problems)
        editor.undo_all()
        if editor.text() != start:
            problems.append("la scène de départ n’est pas revenue")
        found.append((name, problems))
    return found
