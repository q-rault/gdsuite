"""Builds stage/niveau.tscn in a copy of the Platformer: its stage, and six zones of lamps,
crates, pillars, coins and a sign. `scene.py PROJECT [A|B]` also plants a fault."""
import math, random, sys
from pathlib import Path
project = Path(sys.argv[1]); fault = sys.argv[2] if len(sys.argv) > 2 else ""
pick = random.Random(2026)
text = (project / "stage/stage.tscn").read_bytes().decode().replace("\r\n", "\n")
text = text.replace(' uid="uid://bf8hajxlmh3lw"', ' uid="uid://c4nivea1zones"', 1)
head, rest = text.split("\n\n[sub_resource", 1)
head += '\n[ext_resource type="PackedScene" path="res://coin/coin.tscn" id="6_coin"]'
subs, nodes, ids = [], [], iter(range(100000, 10**6, 137))
def f(v):
    v = round(v, 5) + 0.0
    return str(int(v)) if v == int(v) else str(v)
def pose(x, y, z, turn=0.0):
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    return "transform = Transform3D(%s)" % ", ".join(map(f, (c, 0, s, 0, 1, 0, -s, 0, c, x, y, z)))
def sub(kind, id, *lines): subs.append("\n".join([f'[sub_resource type="{kind}" id="{id}"]', *lines]))
def node(name, kind, parent, *lines, instance=None):
    what = f"instance=ExtResource(\"{instance}\")" if instance else f'type="{kind}"'
    if instance: nodes.append("\n".join([f'[node name="{name}" parent="{parent}" unique_id={next(ids)} {what}]', *lines]))
    else: nodes.append("\n".join([f'[node name="{name}" {what} parent="{parent}" unique_id={next(ids)}]', *lines]))
for id, color in (("bois", "0.55, 0.36, 0.2"), ("pierre", "0.5, 0.52, 0.55"), ("fer", "0.12, 0.13, 0.15"), ("dalle", "0.32, 0.42, 0.34"), ("planche", "0.16, 0.2, 0.3")):
    sub("StandardMaterial3D", f"StandardMaterial3D_{id}", f"albedo_color = Color({color}, 1)", "roughness = 0.8")
sub("StandardMaterial3D", "StandardMaterial3D_globe", "albedo_color = Color(1, 0.9, 0.7, 1)", "emission_enabled = true", "emission = Color(1, 0.8, 0.5, 1)")
def box(id, x, y, z, material):
    sub("BoxMesh", f"BoxMesh_{id}", f'material = SubResource("StandardMaterial3D_{material}")', f"size = Vector3({f(x)}, {f(y)}, {f(z)})")
    sub("BoxShape3D", f"BoxShape3D_{id}", f"size = Vector3({f(x)}, {f(y)}, {f(z)})")
box("dalle", 16, 0.5, 16, "dalle"); box("planche", 2.6, 1.3, 0.12, "planche")
for size in (0.8, 1.0, 1.2, 1.5): box(f"caisse{int(size*10)}", size, size, size, "bois")
for h in (2.5, 3.2, 4.0): box(f"pilier{int(h*10)}", 0.7, h, 0.7, "pierre")
sub("CylinderMesh", "CylinderMesh_pied", 'material = SubResource("StandardMaterial3D_fer")', "top_radius = 0.06", "bottom_radius = 0.09", "height = 2.2")
sub("SphereMesh", "SphereMesh_globe", 'material = SubResource("StandardMaterial3D_globe")', "radius = 0.22", "height = 0.44")
names = ["Le port", "La mine", "Le jardin", "La forge", "Les docks", "La tour"]
for zone in range(1, 7):
    z = f"Zone{zone}"; at = ((zone - 1) % 3 * 20 + 70, 5, (zone - 1) // 3 * 22 - 10)
    node(z, "Node3D", ".", pose(*at, [0, 25, -15, 40, 10, -30][zone - 1]))
    node("Sol", "StaticBody3D", z, pose(0, -0.25, 0))
    node("Forme", "MeshInstance3D", f"{z}/Sol", 'mesh = SubResource("BoxMesh_dalle")')
    node("Choc", "CollisionShape3D", f"{z}/Sol", 'shape = SubResource("BoxShape3D_dalle")')
    for group in ("Lampes", "Caisses", "Piliers", "Pieces"): node(group, "Node3D", z)
    for n in range(1, 8 if zone % 2 else 6):
        p = f"{z}/Lampes/Lampe{n}"; a = n * 53 + zone * 17
        node(f"Lampe{n}", "Node3D", f"{z}/Lampes", pose(6.8 * math.cos(math.radians(a)), 0, 6.8 * math.sin(math.radians(a))))
        node("Pied", "MeshInstance3D", p, pose(0, 1.1, 0), 'mesh = SubResource("CylinderMesh_pied")')
        node("Globe", "MeshInstance3D", p, pose(0, 2.35, 0), 'mesh = SubResource("SphereMesh_globe")')
        light = [f"light_color = Color(1, {f(pick.uniform(.7,.9))}, 0.6, 1)", f"light_energy = {f(pick.choice([.6,.8,1.2]))}", f"omni_range = {float(pick.choice([4.5,6,7]))}"]
        if light[1].endswith("= 1"): light.pop(1)
        node("Lumiere", "OmniLight3D", p, pose(0, 2.35, 0), *light)
    # Crates on the floor, some on another one.
    n, floor = 0, []
    for spot in range(6):
        size = pick.choice((0.8, 1.0, 1.2, 1.5)); x, zz = -4 + spot % 3 * 2.6 + pick.uniform(-.3, .3), -1.5 + spot // 3 * 2.8 + pick.uniform(-.3, .3)
        stack = [(size, size / 2)]
        if pick.random() < .5:
            top = pick.choice((0.8, 1.0)); stack.append((top, size + top / 2))
        for size, y in stack:
            n += 1
            if fault == "A" and zone == 5 and n == 4: print("fault: Zone5/Caisses/Caisse4 y", y, "->", y + .55, stack); y += .55
            node(f"Caisse{n}", "StaticBody3D", f"{z}/Caisses", pose(x, y, zz, pick.uniform(-40, 40)))
            node("Forme", "MeshInstance3D", f"{z}/Caisses/Caisse{n}", f'mesh = SubResource("BoxMesh_caisse{int(size*10)}")')
            node("Choc", "CollisionShape3D", f"{z}/Caisses/Caisse{n}", f'shape = SubResource("BoxShape3D_caisse{int(size*10)}")')
    for n in range(1, 6):
        h = pick.choice((2.5, 3.2, 4.0))
        node(f"Pilier{n}", "StaticBody3D", f"{z}/Piliers", pose(-7 + n * 2.3, h / 2, -7))
        node("Forme", "MeshInstance3D", f"{z}/Piliers/Pilier{n}", f'mesh = SubResource("BoxMesh_pilier{int(h*10)}")')
        node("Choc", "CollisionShape3D", f"{z}/Piliers/Pilier{n}", f'shape = SubResource("BoxShape3D_pilier{int(h*10)}")')
    for n in range(1, 7): node(f"Piece{n}", "", f"{z}/Pieces", pose(pick.uniform(-6, 6), 1, pick.uniform(3.6, 5)), instance="6_coin")
    node("Panneau", "Node3D", z, pose(4.6, 1.6, 0.5, -20))
    node("Planche", "MeshInstance3D", f"{z}/Panneau", 'mesh = SubResource("BoxMesh_planche")')
    node("Poteau", "MeshInstance3D", f"{z}/Panneau", pose(0, -0.65, -0.12), 'mesh = SubResource("CylinderMesh_pied")')
    front = 0.02 if fault == "B" and zone == 2 else 0.08
    node("Texte", "Label3D", f"{z}/Panneau", pose(0, 0, front), "pixel_size = 0.008", 'text = "%s"' % names[zone - 1], f"font_size = {48 + zone * 4}")
start, tail = ("[sub_resource" + rest).split('\n\n[node name="Stage"', 1)
out = head + "\n\n" + start + "\n\n" + "\n\n".join(subs) + '\n\n[node name="Stage"' + tail.rstrip("\n") + "\n\n" + "\n\n".join(nodes) + "\n"
(project / "stage/niveau.tscn").write_bytes(out.encode())
print(len(out), "characters,", out.count("[node "), "nodes")
