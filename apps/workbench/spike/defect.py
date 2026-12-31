"""Plants one fault in a copy of the Platformer, chosen by a seed and not told.

    defect.py PROJECT SEED [--tell]"""
import random
import re
import sys
from pathlib import Path

project, seed = Path(sys.argv[1]), int(sys.argv[2])
pick = random.Random(seed * 7919)
stage = project / "stage/stage.tscn"
text = stage.read_bytes().decode()


def line(node, name, value):
    """Writes a line of a node, new or not."""
    global text
    start = text.index(f'[node name="{node}"')
    end = text.find("\n\n", start)
    section = text[start:end]
    section, found = re.subn(rf"(?m)^{name} = .*$", f"{name} = {value}", section)
    text = text[:start] + (section if found else section + f"\n{name} = {value}") + text[end:]


def moved(node, x, y, z, basis="1, 0, 0, 0, 1, 0, 0, 0, 1"):
    line(node, "transform", f"Transform3D({basis}, {x}, {y}, {z})")


off = round(pick.uniform(0.8, 1.6), 2)
faults = [
    lambda: moved("ExtraFloor2", 21, round(-3 + off, 2), 17),
    lambda: moved("ExtraFloor1", 19, -3, 17, f"{off + 1}, 0, 0, 0, 1, 0, 0, 0, 1"),
    lambda: moved("Label3D", 17.2106, 6, -1.99773, "-1, 0, 0, 0, 1, 0, 0, 0, -1"),
    lambda: line("Label3D", "modulate", "Color(0.02, 0.03, 0.05, 1)"),
    lambda: line("ExtraFloor2", "visible", "false"),
    lambda: line("Label3D", "pixel_size", round(0.01 * (off + 3), 4)),
    lambda: moved("ExtraFloor2", 21, -3, 17, "0.965926, -0.258819, 0, 0.258819, 0.965926, 0, 0, 0, 1"),
]
number = pick.randrange(len(faults))
faults[number]()
stage.write_bytes(text.encode())
if "--tell" in sys.argv:
    print("fault", number, off)
