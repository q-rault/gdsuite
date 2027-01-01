"""Proves that a person and an agent take turns on a scene: docs/agent.md. The person is a
session of check.sh, the agent runs the real client, and the editor has no window.

check.sh e2e runs it as the `agent` mode, after the test build. tests/agent_window.py does one
whole story in the ordinary editor, with its window."""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

# tests/features.py has the name of the tool that it reads.
spec = importlib.util.spec_from_file_location("sessions", Path(__file__).with_name("features.py"))
sessions = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sessions)
PROGRAM, Refused = sessions.PROGRAM, sessions.Refused

DONE, REFUSED, USAGE, ABSENT, BUSY, WAITING, STALE = range(7)
MATERIAL = '[gd_resource type="StandardMaterial3D" format=3 uid="uid://b0is1agent"]\n\n[resource]\nalbedo_color = Color(0.1, 0.2, 0.9, 1)\n'
GROW = [{"action": "create", "class": "MeshInstance3D", "parent": "Jardin", "name": "Rocher", "as": "r"},
        {"action": "set_property", "node": "Maison/Mur", "property": "mesh›size", "value": [4, 9, 1]}]
# The second copy is taken away: what the next action names is not in the open scene.
ARRANGE = [{"action": "transform", "node": "Maison/Mur", "position": [0, 0, 3], "rotation": [0, 45, 0]},
           {"action": "duplicate", "nodes": ["Maison/Mur", "Jardin/Arbre"], "as": ["mur", "arbre"]},
           {"action": "transform", "node": "@mur", "position": [0, 2.5, 3], "scale": [0.5, 1, 1]},
           {"action": "delete", "nodes": ["@arbre", "Maison/Lampe"]}]
# A platform made from nothing: its box, and the same one to walk on.
PLATFORM = [{"action": "create", "class": "StaticBody3D", "parent": ".", "name": "Plateforme", "as": "sol"},
            {"action": "create", "class": "MeshInstance3D", "parent": "@sol", "name": "Forme", "as": "forme"},
            {"action": "set_property", "node": "@forme", "property": "mesh", "value": {"new": "BoxMesh"}},
            {"action": "set_property", "node": "@forme", "property": "mesh›size", "value": [6, 1, 6]},
            {"action": "set_property", "node": "@forme", "property": "material_override", "value": {"file": "res://bois.tres"}},
            {"action": "create", "class": "CollisionShape3D", "parent": "@sol", "name": "Collision", "as": "collision"},
            {"action": "set_property", "node": "@collision", "property": "shape", "value": {"new": "BoxShape3D"}},
            {"action": "set_property", "node": "@collision", "property": "shape›size", "value": [6, 1, 6]},
            {"action": "transform", "node": "@sol", "position": [5, 1, -1]}]
LAMP = [{"action": "create", "class": "OmniLight3D", "parent": "Jardin", "name": "Phare"}]


def project(folder):
    """The scene of tests/features/, with a wall that has its material in a file."""
    shutil.copytree(sessions.PROJECT, folder, ignore=shutil.ignore_patterns(".godot"))
    (folder / "bois.tres").write_text(MATERIAL, encoding="utf-8", newline="\n")
    scene = folder / "monde.tscn"
    text = scene.read_text(encoding="utf-8").replace('\n[sub_resource', '[ext_resource type="Material" uid="uid://b0is1agent" path="res://bois.tres" id="2_bois"]\n\n[sub_resource', 1)
    scene.write_text(text.replace('mesh = SubResource("BoxMesh_mur")', 'mesh = SubResource("BoxMesh_mur")\nsurface_material_override/0 = ExtResource("2_bois")'), encoding="utf-8", newline="\n")
    return folder


class Editor(sessions.Workbench):
    def agent(self, *words, entry=None):
        """The code and the answer of the client."""
        home = {"HOME": str(self.folder / "home"), "USERPROFILE": str(self.folder / "home")}
        done = subprocess.run([PROGRAM, "agent", *map(str, words)], capture_output=True, text=True, encoding="utf-8", env={**os.environ, **home}, input=entry, timeout=120)
        return done.returncode, json.loads(done.stdout)

    def ask(self, expected, *words, **more):
        code, answer = self.agent(*words, **more)
        assert code == expected, (words, code, answer)
        return answer

    def seen(self):
        state = self.do("state")
        kept = {name: state[name] for name in ("selection", "dirty", "undo", "nodes", "scene", "panels", "typing")}
        disk = {path.name: path.read_bytes() for path in (self.folder / "project").glob("*.t*")}
        return kept | {"text": self.text(), "disk": disk}

    def shot(self):
        """What the view shows."""
        file = self.folder / "view.png"
        self.do("picture", str(file))
        return file.read_bytes()

    def until(self, test, what, limit=15):
        end = time.time() + limit * sessions.PATIENCE
        while not (found := test()):
            assert time.time() < end, what
            time.sleep(0.05)
        return found

    def card(self):
        return self.do("elements", "agent:")["elements"]

    def propose(self, actions, why="Pour essayer"):
        answer = self.ask(DONE, "propose", json.dumps(actions), "--why", why)
        return answer["proposal"]

    def accept(self, number):
        """Once the preview was drawn, as a person does: the button does nothing before."""
        def pressed():
            self.do("press", "agent:accept")
            return self.agent("decision", number)[0] != WAITING
        self.until(pressed, "the proposal is not accepted")
        assert self.ask(DONE, "decision", number)["state"] == "accepted"

    def start_again(self):
        self.undo_all()
        self.do("select", "Maison/Mur")
        return self.seen()


def closed_at_first(editor):
    assert "agent:access" not in editor.card()
    assert not list((editor.folder / "home").rglob("agent/*")), "there is a socket"
    assert "Autoriser un agent local" in editor.ask(ABSENT, "state")["error"]
    editor.do("run", "AgentAccess")
    assert "agent:access" in editor.card(), "the person sees that an agent may come in"
    state = editor.ask(DONE, "state")
    assert state["scene"] == "monde.tscn" and "proposal" not in state, state
    editor.do("press", "agent:access")
    editor.ask(ABSENT, "state")
    assert not list((editor.folder / "home").rglob("agent/*")), "the socket stays"
    editor.do("run", "AgentAccess")


def reads_and_refuses(editor):
    start = editor.start_again()
    assert "Maison/Lampe · OmniLight3D" in editor.ask(DONE, "scene")["nodes"]
    lamp = editor.ask(DONE, "scene", "Maison/Lampe")
    assert lamp["properties"]["omni_range"] == "8.0" and lamp["children"] == ["Maison/Lampe/Minuteur · Timer"], lamp
    assert editor.ask(DONE, "text")["text"] == start["text"]
    editor.ask(REFUSED, "scene", "Absent")
    editor.ask(USAGE, "run", "Save")
    editor.ask(USAGE, "apply", "[")
    wrong = editor.ask(REFUSED, "apply", '[{"action": "rename", "node": "Jardin", "name": "Parc"}, {"action": "rename", "node": "Absent", "name": "X"}]')
    assert wrong["error"].startswith("Action 2 (rename)"), wrong
    editor.ask(REFUSED, "apply", json.dumps(LAMP), "--if", "autre")
    editor.ask(REFUSED, "decision")
    assert editor.seen() == start


def applies_as_one_edit(editor):
    start = editor.start_again()
    before = editor.shot()
    version = editor.ask(DONE, "state")["version"]
    done = editor.ask(DONE, "apply", "-", "--if", version, entry=json.dumps(GROW))
    assert done["created"] == ["Jardin/Rocher"] and done["version"] != version, done
    state = editor.seen()
    assert state["undo"] == ["Agent · Création de Rocher et une autre action"], state["undo"]
    assert state["selection"] == start["selection"] and state["panels"] == start["panels"] and state["disk"] == start["disk"]
    editor.do("run", "Undo")
    assert editor.seen() == start
    assert editor.shot() == before, "the camera moved"


def shows_without_a_trace(editor):
    start = editor.start_again()
    before = editor.shot()
    number = editor.propose(GROW)
    editor.ask(REFUSED, "propose", json.dumps(LAMP), "--why", "Une de trop")
    after = editor.shot()
    assert after != before
    editor.do("press", "agent:before")
    scene = editor.shot()
    assert editor.seen() == start, "the preview changed something"
    editor.do("press", "agent:after")
    again = editor.shot()
    assert after != scene, "the button does nothing"
    assert again == after, "the button shows the result again"
    assert editor.ask(WAITING, "decision", number)["state"] == "waiting"
    editor.do("press", "agent:refuse")
    refused = editor.ask(REFUSED, "decision", number)
    assert refused["state"] == "refused" and refused["reason"], refused
    assert editor.seen() == start and editor.shot() == before
    assert "agent:card" not in editor.card()


def a_click_gives_the_scene_back(editor):
    start = editor.start_again()
    number = editor.propose(GROW)
    result = editor.shot()
    editor.do("press_view")
    assert editor.seen() == start, "the click chose a node that nobody saw"
    assert editor.shot() != result
    editor.ask(DONE, "withdraw")
    assert editor.ask(REFUSED, "decision", number)["state"] == "withdrawn"


def accepts_as_one_edit(editor):
    start = editor.start_again()
    number = editor.propose(GROW)
    editor.accept(number)
    state = editor.seen()
    assert len(state["undo"]) == 1 and state["undo"][0].startswith("Agent · "), state["undo"]
    assert state["selection"] == start["selection"]
    accepted = state["text"]
    editor.do("run", "Undo")
    assert editor.seen() == start
    editor.ask(DONE, "apply", json.dumps(GROW))
    assert editor.text() == accepted, "the same actions, applied, give another scene"


def places_copies_and_deletes(editor):
    start = editor.start_again()
    before = editor.shot()
    number = editor.propose(ARRANGE)
    assert editor.seen() == start, "the preview changed something"
    shown = editor.shot()
    assert shown != before, "the view does not show the result"
    editor.do("press", "agent:refuse")
    assert editor.ask(REFUSED, "decision", number)["state"] == "refused"
    assert editor.seen() == start and editor.shot() == before, "the refusal left something"
    number = editor.propose(ARRANGE)
    editor.accept(number)
    state = editor.seen()
    assert len(state["undo"]) == 1 and state["undo"][0].startswith("Agent · "), state["undo"]
    assert state["selection"] == ["Maison/Mur"] == start["selection"], state["selection"]
    text = state["text"]
    assert 'name="Mur2"' in text and 'name="Arbre2"' not in text and 'name="Lampe"' not in text and "Lampe/Minuteur" not in text, text
    editor.do("run", "Undo")
    assert editor.seen() == start and editor.shot() == before, "the undo left something"
    editor.ask(DONE, "apply", json.dumps(ARRANGE))
    assert editor.text() == text, "the same actions, applied, give another scene"
    # One placement alone is an edit of the agent too, and not the gesture of an inspector.
    start = editor.start_again()
    answer = editor.ask(DONE, "apply", json.dumps(ARRANGE[:1]))
    state = editor.do("state")
    assert answer["changes"] and len(state["undo"]) == 1 and state["undo"][0].startswith("Agent · "), state["undo"]
    editor.do("run", "Undo")
    assert editor.seen() == start
    # The person had chosen what goes away: nothing is chosen in its place, and the undo gives it back.
    number = editor.propose([{"action": "delete", "nodes": ["Maison/Mur"]}])
    assert editor.seen() == start
    editor.accept(number)
    state = editor.seen()
    assert state["selection"] == [] and 'name="Mur"' not in state["text"], state["selection"]
    editor.do("run", "Undo")
    assert editor.seen() == start and editor.shot() == before


def follows_the_scene(editor):
    editor.start_again()
    rename = [{"action": "rename", "node": "Jardin/Banc", "name": "Siège"}]
    number = editor.propose(rename + LAMP)
    # The person takes the name that was proposed: the new plan gives another one.
    editor.ask(DONE, "apply", json.dumps(LAMP))
    assert editor.ask(WAITING, "decision", number)
    editor.accept(number)
    text = editor.text()
    assert 'name="Phare2"' in text and 'name="Siège"' in text, "it was not computed again"
    editor.do("run", "Undo")
    # The node goes away.
    number = editor.propose(rename)
    editor.do("select", "Jardin/Banc")
    editor.do("run", "Delete")
    start = editor.seen()
    stale = editor.until(lambda: (answer := editor.agent("decision", number))[0] == STALE and answer[1], "it is not stale")
    assert stale["state"] == "stale" and "Jardin/Banc" in stale["reason"], stale
    assert "agent:accept" not in editor.card() and editor.seen() == start
    editor.do("press", "agent:close")
    assert editor.ask(STALE, "decision", number)["state"] == "stale"
    # Somebody did it already. The next proposal takes the place of the stale one.
    higher = GROW[1:]
    number = editor.propose(higher)
    editor.ask(DONE, "apply", json.dumps(higher))
    stale = editor.until(lambda: (answer := editor.agent("decision", number))[0] == STALE and answer[1], "it still waits")
    assert "déjà" in stale["reason"], stale
    assert editor.propose(LAMP) == number + 1
    editor.ask(REFUSED, "propose", json.dumps(LAMP), "--why", "Une de trop")
    editor.ask(DONE, "withdraw")


def waits_for_the_person(editor):
    start = editor.start_again()
    asked = json.dumps(LAMP)
    applied, proposed = ["apply", asked], ["propose", asked, "--why", "Pendant ce temps"]

    def refused(why, words):
        began = time.time()
        answer = editor.ask(BUSY, *words)
        assert why in answer["error"], answer
        assert time.time() - began < 8 * sessions.PATIENCE

    place = editor.do("hold", "row:Jardin/Banc", "row:Maison")["at"]
    refused("geste", applied)
    # The press chose the node.
    assert editor.seen() == start | {"selection": ["Jardin/Banc"]}, "the agent changed something under the hand"
    editor.do("drop", *map(str, place))
    state = editor.do("state")
    assert len(state["undo"]) == 1 and state["nodes"] == start["nodes"], "the gesture of the person is lost"
    editor.do("run", "Undo")
    start = editor.start_again()
    editor.do("run", "AddNode")
    refused("dialogue", proposed)
    editor.do("key", "escape")
    assert editor.seen() == start
    editor.do("run", "Rename")
    editor.do("type", "Paroi")
    refused("écrit", applied)
    editor.do("key", "enter")
    assert 'name="Paroi"' in editor.text(), "the word of the person is lost"
    editor.do("run", "Undo")
    editor.do("menu", "row:Jardin")
    refused("menu", applied)
    editor.do("key", "escape")
    editor.do("select", "Maison/Mur")
    editor.do("run", "Modal(Position)")
    refused("geste", proposed)
    editor.do("key", "escape")
    assert editor.seen() == start
    # Free again, the agent does not have to ask twice.
    editor.ask(DONE, "apply", asked)


def a_gesture_leaves_the_preview(editor):
    start = editor.start_again()
    before = editor.shot()
    number = editor.propose(GROW)
    result = editor.shot()
    editor.do("run", "Modal(Position)")
    assert editor.shot() != result, "the person moves what they do not see"
    editor.do("key", "escape")
    editor.do("press", "agent:refuse")
    editor.ask(REFUSED, "decision", number)
    assert editor.seen() == start
    assert editor.shot() == before, "the gesture left something"


def shows_a_resource_file(editor):
    start = editor.start_again()
    before = editor.shot()
    red = [{"action": "set_property", "node": "Maison/Mur", "property": "surface_material_override/0›albedo_color", "value": [1, 0, 0, 1]}]
    number = editor.propose(red)
    result = editor.shot()
    editor.do("press", "agent:before")
    editor.do("press", "agent:refuse")
    assert editor.ask(REFUSED, "decision", number) and editor.seen() == start
    assert result != before == editor.shot(), "the open scene took the colour of the proposal"


def shows_and_accepts_new_resources(editor):
    start = editor.start_again()
    before = editor.shot()
    # Without its box, the same platform draws nothing but its marks.
    editor.propose([action for action in PLATFORM if action.get("node") != "@forme"])
    empty = editor.shot()
    editor.do("press", "agent:refuse")
    answer = editor.ask(DONE, "propose", json.dumps(PLATFORM), "--why", "Une plateforme")
    number = answer["proposal"]
    assert answer["changes"][0]["text"] == "Crée Plateforme (StaticBody3D) sous Monde", answer
    assert editor.seen() == start, "the preview changed something"
    result = editor.shot()
    assert result not in (before, empty), "the view does not show the new mesh"
    editor.do("press", "agent:refuse")
    assert editor.ask(REFUSED, "decision", number)["state"] == "refused"
    assert editor.seen() == start and editor.shot() == before, "the refusal left something"
    editor.accept(editor.propose(PLATFORM))
    state = editor.seen()
    assert len(state["undo"]) == 1 and 'type="BoxMesh"' in state["text"] and 'type="BoxShape3D"' in state["text"] and 'material_override = ExtResource("2_bois")' in state["text"], state
    editor.do("run", "Undo")
    assert editor.seen() == start and editor.shot() == before, "the undo left something"
    editor.ask(DONE, "apply", json.dumps(PLATFORM))
    assert editor.text() == state["text"], "the same actions, applied, give another scene"
    # The example of the help can be pasted in any 3D scene.
    words = subprocess.run([PROGRAM, "agent", "help"], capture_output=True, text=True, encoding="utf-8", timeout=30).stdout
    editor.start_again()
    example = editor.ask(DONE, "apply", words[words.index("[{"):words.rindex("}]") + 2])
    assert example["created"] == ["Sol"], example
    refused = editor.ask(REFUSED, "propose", json.dumps([*PLATFORM[:2], PLATFORM[2] | {"value": {"new": "BoxShape3D"}}]), "--why", "Une erreur")
    assert "Action 3 (set_property)" in refused["error"], refused


def closing_takes_the_proposal_back(editor):
    start = editor.start_again()
    editor.propose(LAMP)
    editor.do("press", "agent:access")
    assert not editor.card() and editor.seen() == start
    editor.ask(ABSENT, "state")
    editor.do("run", "AgentAccess")
    assert editor.ask(REFUSED, "decision")["state"] == "withdrawn"


TESTS = [closed_at_first, reads_and_refuses, applies_as_one_edit, shows_without_a_trace, a_click_gives_the_scene_back, accepts_as_one_edit, places_copies_and_deletes, follows_the_scene,
         waits_for_the_person, a_gesture_leaves_the_preview, shows_a_resource_file, shows_and_accepts_new_resources, closing_takes_the_proposal_back]


def main():
    failed = 0
    with tempfile.TemporaryDirectory(dir=os.environ["WORKBENCH_TEMPORARY"]) as folder:
        sessions.PROJECT = project(Path(folder) / "projet")
        editor = Editor()
        try:
            for test in TESTS:
                began = time.time()
                try:
                    test(editor)
                    print(f"PASS {test.__name__} in {time.time() - began:.1f}s", flush=True)
                except (AssertionError, KeyError, Refused) as error:
                    failed += 1
                    print(f"FAIL {test.__name__}: {error!r:.1500}", flush=True)
                    for words in (("key", "escape"), ("run", "Undo")):
                        editor.agent("withdraw")
                        try:
                            editor.do(*words)
                        except Refused:
                            pass
        finally:
            failed += not editor.close()
    if failed:
        sys.exit(1)
    # As platformer.sh does, for check.sh.
    print("MODE PASSED")


if __name__ == "__main__":
    main()
