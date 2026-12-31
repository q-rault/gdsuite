"""The batch alone: 1, 10 and 50 edits one by one, then at once, in two scenes. Then its
undo, and a refused action in the middle. `lots.py PROJECT ROUNDS stage|niveau`"""
import json
import statistics
import sys
import time
from session import Refused, Session

project, rounds = sys.argv[1], int(sys.argv[2])
REFLECTIONS = [(f"Reflection{n}", name) for name in ("max_distance", "intensity", "mesh_lod_threshold", "ambient_color_energy", "blend_distance", "cull_mask", "reflection_mask", "size")
               for n in range(1, 8)]
LIGHTS = [(f"Zone{z}/Lampes/Lampe{n}/Lumiere", name) for name in ("light_energy", "omni_range") for z in range(1, 7) for n in range(1, 8 if z % 2 else 6)]


def value(name, number):
    return [number + 5, 6, 7] if name == "size" else number + 5 if "mask" in name else number / 10 + 3


for scene, places in {"stage": [("stage/stage.tscn", REFLECTIONS)], "niveau": [("stage/niveau.tscn", LIGHTS)]}[sys.argv[3]]:
    s = Session(project, scene)
    try:
        first = s.do("text")["text"]
        print(f"{scene}: {len(first)} characters, open {s.opening:.1f}s")
        for count in map(int, sys.argv[4].split(",") if len(sys.argv) > 4 else (1, 10, 50)):
            times = {"one": [], "batch": []}
            inside = []
            for turn in range(rounds):
                edits = [(path, name, value(name, 7 * turn + index % 9)) for index, (path, name) in enumerate(places[:count])]
                began = time.time()
                for path, name, new in edits:
                    s.do("node", "set", path, name, json.dumps(new))
                times["one"].append(time.time() - began)
                one = s.do("text")["text"]
                other = [(path, name, value(name, 7 * turn + 3 + index % 9)) for index, (path, name) in enumerate(places[:count])]
                before = s.do("text")["text"]
                began = time.time()
                answer = s.do("batch", json.dumps([{"set": path, "to": {name: new}} for path, name, new in other]))
                times["batch"].append(time.time() - began)
                inside.append(answer["ms"])
                if turn == 0:
                    # The same edits at once, over others, give the text of single edits.
                    s.do("batch", json.dumps([{"set": path, "to": {name: new}} for path, name, new in edits]))
                    assert s.do("text")["text"] == one, "not the text of single edits"
                    s.do("run", "Undo")
                s.do("run", "Undo")
                assert s.do("text")["text"] == before, "undo in one step"
            print(f"  {count:2}: " + ", ".join(f"{way} {statistics.median(all):.2f}s [{min(all):.2f}-{max(all):.2f}]" for way, all in times.items()), f"inside {statistics.median(inside)} ms")
        bad = [{"set": path, "to": {name: 9}} for path, name in places[:4]]
        bad.insert(2, {"set": places[0][0], "to": {places[0][1]: "beaucoup"}})
        first, steps = s.do("text")["text"], len(s.do("state")["undo"])
        try:
            s.do("batch", json.dumps(bad))
            print("  NOT REFUSED")
        except Refused as refused:
            print("  refused:", refused.args[0], "| intact:", s.do("text")["text"] == first, "| same steps:", len(s.do("state")["undo"]) == steps)
        print("  after it:", s.do("batch", json.dumps(bad[:2])))
    finally:
        s.close()
