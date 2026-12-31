"""The checks of three end-to-end modes, done again in one session that stays open.

    tests.py verbs|actions [PASSES]

`verbs` only uses the commands that a session has today, `actions` those of the prototype.
Each check leaves the scene as it found it."""
import re
import sys
import time
from pathlib import Path
import os
from session import EDITOR, Refused, Session, imported, reopen

HOW = sys.argv[1]
PASSES = int(sys.argv[2]) if len(sys.argv) > 2 else 1
WORK = Path(os.environ["SPIKE_WORK"])
FLOOR = "ExtraFloor1"


# begin reparent
def reparent(s):
    if HOW == "verbs":
        return None  # A session cannot drag.
    before = s.do("text")["text"]
    assert s.do("node", "reparent", FLOOR, "ExtraFloor2")["selection"] == [f"ExtraFloor2/{FLOOR}"]
    s.do("key", "cmd-z")
    state = s.do("state")
    assert state["selection"] == [FLOOR] and not state["dirty"] and s.do("text")["text"] == before
    s.do("key", "cmd-shift-z")
    assert s.do("state")["selection"] == [f"ExtraFloor2/{FLOOR}"]
    s.do("scene", "save")
    return "reopen_reparent.gd", ["--", "--resave-test-copy"]
# end reparent


# begin properties
def properties(s):
    if HOW == "actions":
        def put(name, value, written):
            s.do("node", "set", FLOOR, name, value)
            holds(s, name, written)
        put("cast_shadow", "0", "0")
        put("extra_cull_margin", "2.5", "2.5")
        put("cast_shadow", "1", None)
        put("speed", "3.5", "3.5")
        put("mood", "1", "1")
        put("mood", "0", None)
    else:
        s.do("select", FLOOR)
        show(s, "prop:cast_shadow", "GeometryInstance3D")
        choose(s, "cast_shadow", 0, "0")
        write(s, "extra_cull_margin", "2,5", "2.5")
        choose(s, "cast_shadow", 1, None)
        write(s, "speed", "3,5", "3.5")
        choose(s, "mood", 1, "1")
        choose(s, "mood", 0, None)
    s.do("key", "cmd-z")
    holds(s, "mood", "1")
    s.do("key", "cmd-shift-z")
    holds(s, "mood", None)
    s.do("run", "Save")
    return "reopen_properties.gd", []


def holds(s, name, written):
    text = s.do("text")["text"]
    section = text[text.index(f'[node name="{FLOOR}"'):].split("\n[")[0]
    found = re.search(rf"^{name} = (.*)$", section, re.M)
    assert (found and found[1]) == written, (name, found and found[1], written)


# Only the verbs need these.
def show(s, name, group):
    if name not in s.do("elements", name)["elements"]:
        s.do("press", f"group:{group}")


def choose(s, name, value, written):
    s.do("press", f"prop:{name}")
    s.do("press", f"option:{name}:{value}")
    holds(s, name, written)


def write(s, name, typed, written):
    s.do("press", f"prop:{name}")
    s.do("type", typed)
    s.do("key", "enter")
    holds(s, name, written)
# end properties


# begin daily
def daily(s):
    """Paste, order, cut and undo, in one scene. No action of the prototype is about them."""
    children = lambda: re.findall(r'^\[node name="([^"]*)"[^\n]*parent="\."', s.do("text")["text"], re.M)
    s.do("press", f"row:{FLOOR}")
    s.do("run", "CopyNodes")
    s.do("press", "row:Label3D")
    assert s.do("run", "PasteNodes")["selection"] == [f"Label3D/{FLOOR}"]
    assert not s.do("key", "cmd-z")["dirty"]
    s.do("press", "row:Label3D")
    s.do("run", "MoveNodeUp")
    assert children().index("Label3D") == len(children()) - 2
    s.do("run", "MoveNodeDown")
    assert children()[-1] == "Label3D"
    s.do("press", f"row:{FLOOR}")
    s.do("run", "CutNodes")
    assert FLOOR not in children()
    s.do("press", "row:Label3D")
    assert s.do("run", "PasteBeside")["selection"] == [FLOOR] and children()[-1] == FLOOR
    s.do("run", "Save")
    return None, []
# end daily


def main():
    checks = {"reparent": reparent, "properties": properties, "daily": daily}
    names = os.environ.get("SPIKE_CHECKS", "reparent properties daily").split()
    # The interface of the modes. Taller than theirs: a session cannot scroll to what is hidden.
    s = Session(WORK / "fixture", WORKBENCH_INTERFACE="workbench")
    s.do("resize", "1240", "2400")
    print(f"open {s.opening:.1f}s")
    stage = s.folder / "project/stage/stage.tscn"
    original = stage.read_bytes()
    try:
        for turn in range(PASSES):
            for name in names:
                began, asked = time.time(), s.asked
                try:
                    result = checks[name](s)
                    spent, asked = time.time() - began, s.asked - asked
                    if result is None:
                        print(f"{name} {HOW} impossible")
                        continue
                    script, arguments = result
                    began, passes, said = time.time(), True, ""
                    if script:
                        kept = imported(WORK / "fixture", WORK / f"kept-{HOW}")
                        (kept / "stage/stage.tscn").write_bytes(stage.read_bytes())
                        passes, said = reopen(kept, EDITOR / "tests" / script if name != "reparent" else EDITOR / "spike/reopen_moved.gd", *arguments)
                    print(f"{name} {HOW} {'PASS' if passes else 'FAIL reopen'} scenario {spent:.2f}s asks {asked} reopen {time.time() - began:.2f}s", "" if passes else said[-600:])
                except (AssertionError, Refused) as error:
                    print(f"{name} {HOW} FAIL {str(error)[:300]}")
                # As it was: undone to the start, then saved.
                for _ in range(30):
                    if not s.do("state")["undo"]:
                        break
                    s.do("run", "Undo")
                if s.do("state")["dirty"]:
                    s.do("run", "Save")
                if stage.read_bytes().replace(b"\r", b"") != original.replace(b"\r", b""):
                    print("the scene is not as it was")
    finally:
        s.close()


main()
