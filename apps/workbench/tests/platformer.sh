#!/bin/sh
# Usage: platformer.sh /path/to/godot-demo-projects/3d/platformer [gizmos|snapping|global|planes|global-planes|selection|group|box|duplicate|rename|reparent|delete|create|optics|animation|keys|values|tracks|clips|player|bezier|curves|properties|resources|instances|inherited|tabs|level|collections|assets|editable|views|modal|modal-group|profiles|script|signals|launch|canvas|canvas-edit|resize|follow|file-places|presets|docking|new-scene|placing|shader|shader-editor|script-editor|audio|shader-mobile|shader-compatibility|previews|materials|new-resource|sliders|cells|cells-edit|tileset|sprites|region|particles|tree|compare|batch|interface|grid|calls|project|start|files|import|model|debugger|export|reopen|crash|external|late|scripts|daily|classes|magnet|perspective|layers|groups|handles|daylight|comfort|godot-create|godot-duplicate|godot-rename|godot-reparent|godot-delete|godot-signals|godot-properties|godot-resources|godot-instances|godot-inherited|godot-editable|godot-materials|godot-import|godot-daily|godot-animation|godot-keys|godot-tracks|godot-clips|godot-curves|godot-cells|godot-cells-edit|godot-tileset|godot-sprites|godot-region|godot-particles|godot-tree|godot-compare|godot-batch|godot-calls|godot-project|godot-debugger|godot-export|godot-external]
set -eu
tests=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
editor=$(dirname -- "$tests")
. "$editor/tools/system.sh"
tests="$editor/tests"
source_project=$(CDPATH= cd -- "$1" && pwd -P)
mode=${2:-inspector}
case "$mode" in
  # The same test, in Godot's interface.
  godot-*) mode=${mode#godot-}; export WORKBENCH_INTERFACE=godot ;;
  shader-mobile) mode=shader; export WORKBENCH_TEST_RENDERER=mobile ;;
  shader-compatibility) mode=shader; export WORKBENCH_TEST_RENDERER=gl_compatibility ;;
esac
case "$mode" in
  inspector|reopen) target=ExtraFloor1 ;;
  optics) target=optics:OpticsLight ;;
  animation) target=animation:Enemy/AnimationPlayer ;;
  keys) target=keys:Enemy/AnimationPlayer ;;
  values) target=values:Enemy/AnimationPlayer ;;
  tracks) target=tracks:Enemy/AnimationPlayer ;;
  clips) target=clips:Enemy/AnimationPlayer ;;
  player) target=player:AnimationPlayer ;;
  bezier) target=bezier:Enemy/AnimationPlayer ;;
  curves) target=curves:Enemy/AnimationPlayer ;;
  properties) target=properties:ExtraFloor1 ;;
  resources) target=resources:ExtraFloor1 ;;
  instances) target=instances:ExtraFloor1 ;;
  inherited) target=inherited:Circle ;;
  tabs) target=tabs:ExtraFloor1 ;;
  level) target=level:ExtraFloor1 ;;
  collections) target=collections:ExtraFloor1 ;;
  assets) target=assets:ExtraFloor1 ;;
  editable) target=editable:ExtraFloor1 ;;
  views) target=views:ExtraFloor1 ;;
  modal) target=modal:ExtraFloor1 ;;
  modal-group) target=modal-group:ExtraFloor1 ;;
  profiles) target=profiles:ExtraFloor1 ;;
  script) target=script:ExtraFloor1 ;;
  signals) target=signals:ExtraFloor1 ;;
  launch) target=launch:Probe ;;
  canvas) target=canvas:Tile ;;
  canvas-edit) target=canvas-edit:Left ;;
  resize) target=resize:Hero ;;
  follow) target=follow:Body ;;
  file-places) target=file-places:ExtraFloor1 ;;
  presets) target=presets:ExtraFloor1 ;;
  docking) target=docking:ExtraFloor1 ;;
  new-scene) target=new-scene:ExtraFloor1 ;;
  placing) target=placing:Crate ;;
  shader) target=shader:Box ;;
  audio) target=audio:ExtraFloor1 ;;
  shader-editor) target=shader-editor:Box ;;
  script-editor) target=script-editor:ExtraFloor1 ;;
  previews) target=previews:Ball ;;
  materials) target=materials:Box ;;
  new-resource) target=new-resource:Box ;;
  sliders) target=sliders:Box ;;
  cells) target=cells:Ground ;;
  cells-edit) target=cells-edit:Ground ;;
  tileset) target=tileset:Ground ;;
  sprites) target=sprites:Slime ;;
  region) target=region:Gem ;;
  particles) target=particles:Fire ;;
  tree) target=tree:Car ;;
  compare) target=compare:Tower ;;
  batch) target=batch:Hero ;;
  interface) target=interface:ExtraFloor1 ;;
  grid) target=grid:ExtraFloor1 ;;
  magnet) target=magnet:ExtraFloor1 ;;
  perspective) target=perspective:ExtraFloor1 ;;
  layers) target=layers:Wall ;;
  groups) target=groups:Box ;;
  handles) target=handles:Body ;;
  daylight) target=daylight:Box ;;
  comfort) target=comfort:ExtraFloor1 ;;
  calls) target=calls:Hero ;;
  project) target=project:ExtraFloor1 ;;
  start) target=start:Node2D ;;
  files) target=files:ExtraFloor1 ;;
  import) target=import:ExtraFloor1 ;;
  model) target=model:Enemy ;;
  debugger) target=debugger:Player ;;
  export) target=export:Label ;;
  crash) target=crash:ExtraFloor1 ;;
  external) target=external:ExtraFloor1 ;;
  late) target=late:ExtraFloor1 ;;
  scripts) target=scripts:ExtraFloor1 ;;
  daily) target=daily:ExtraFloor1 ;;
  classes) target=classes:ExtraFloor1 ;;
  selection|group|box|duplicate|rename|reparent|delete|create) target=$mode:ExtraFloor1 ;;
  gizmos) target=gizmo:ExtraFloor1 ;;
  snapping) target=snap:ExtraFloor1 ;;
  global) target=global:ExtraFloor1 ;;
  planes|global-planes) target=$mode:ExtraFloor1 ;;
  *) exit 2 ;;
esac
scene=stage/stage.tscn
case "$mode" in
  animation|keys|values|tracks|clips|bezier|curves) scene=enemy/enemy.tscn ;;
  inherited) scene=coin/inherited_coin.tscn ;;
  launch) scene=launch/current.tscn ;;
  debugger) scene=debugger/main.tscn ;;
  export) scene=export/main.tscn ;;
  canvas) scene=canvas/world.tscn ;;
  canvas-edit) scene=canvas/yard.tscn ;;
  resize) scene=resize/room.tscn ;;
  placing) scene=placing/yard.tscn ;;
  follow) scene=follow/coin.tscn ;;
  shader|shader-editor) scene=shader/demo.tscn ;;
  previews) scene=preview/demo.tscn ;;
  materials) scene=materials/demo.tscn ;;
  new-resource) scene=resources/demo.tscn ;;
  sliders) scene=sliders/demo.tscn ;;
  layers) scene=layers/demo.tscn ;;
  groups) scene=groups/demo.tscn ;;
  handles) scene=handles/space.tscn ;;
  daylight) scene=daylight/dusk.tscn ;;
  cells) scene=cells/level.tscn ;;
  cells-edit) scene=cells/layers.tscn ;;
  tileset) scene=tileset/first.tscn ;;
  sprites) scene=sprites/level.tscn ;;
  region) scene=sprites/parts.tscn ;;
  particles) scene=particles/night.tscn ;;
  tree) scene=tree/street.tscn ;;
  compare) scene=compare/yard.tscn ;;
  batch) scene=batch/arena.tscn ;;
  calls) scene=calls/level.tscn ;;
  model) scene=model/level.tscn ;;
esac
# Each run copies the same project elsewhere: find its import by content.
# `reopen` checks the kept imports the user gets.
if [ "$mode" = reopen ]; then
  unset WORKBENCH_IMPORT_BY_CONTENT
else
  export WORKBENCH_IMPORT_BY_CONTENT=1
fi
# The end of a part of the mode, for the times that check.sh reports.
mark() { [ -z "${WORKBENCH_TIMES:-}" ] || : > "$WORKBENCH_TIMES/$1"; }
# The only way for a mode to pass: check.sh fails one that ends without this line. With the
# trap below, macOS's sh says 0 for a script that an unset variable or a syntax error stopped.
passed() {
  echo "MODE PASSED"
  exit 0
}
tmp=$(mktemp -d "$temporary/swb-test.XXXXXX")
# Godot imports the project the mode left, for its own checks. `started` is what the
# mode began with: its import is kept between modes. See tools/check_import.py.
# `scratch` for the modes that read what the import says of every file.
import_project() {
  kept="${WORKBENCH_CACHE:-"$tests/../.build"}"
  tool="$kept/${WORKBENCH_HEADLESS:+demo/}GDSuite Workbench.app/Contents/MacOS/kept-import$exe"
  # Nothing is compiled yet when this script runs alone for the first time.
  if [ -n "${WORKBENCH_ISOLATED:-}" ] || [ "${2:-}" = scratch ] || [ ! -x "$tool" ]; then
    perl -e 'alarm 120; exec @ARGV' "$godot" --headless --path "$tmp/project" --import > "$1" 2>&1
  else
    python3 "$tests/../tools/check_import.py" "$tmp/started" "$tmp/project" "$kept/imports-checks" "$godot" "$1" "$tool"
  fi
}
# An editor that fails leaves the game it launched: it runs on this folder only.
trap 'pkill -9 -f -- "--path $tmp/project" || true; remove "$tmp"' EXIT
# The editor's own output; check.sh keeps it next to its summary.
log=${WORKBENCH_LOG:-"$tmp/workbench.log"}
rsync -a --exclude=.godot --exclude=.git "$source_project/" "$tmp/project/"
if [ "$mode" = shader ] && [ -n "${WORKBENCH_TEST_RENDERER:-}" ]; then
  python3 - "$tmp/project/project.godot" "$WORKBENCH_TEST_RENDERER" <<'PY_RENDERER'
from pathlib import Path
import re
import sys
path, method = Path(sys.argv[1]), sys.argv[2]
text = re.sub(r'^renderer/rendering_method(?:\.[^=]+)?=.*\n', '', path.read_text(), flags=re.M)
# The mobile feature is not active on a computer, even for the Mobile renderer.
system = {'darwin': 'macos', 'win32': 'windows'}.get(sys.platform, 'linux')
settings = f'renderer/rendering_method="{method}"\nrenderer/rendering_method.mobile="forward_plus"\n'
if method == "mobile":
    settings = f'renderer/rendering_method="forward_plus"\nrenderer/rendering_method.{system}="mobile"\nrenderer/rendering_method.mobile="gl_compatibility"\n'
path.write_text(text.replace('[rendering]\n', '[rendering]\n' + settings))
PY_RENDERER
fi
kept_import=
if [ "$mode" = reopen ]; then
  python3 "$tests/reopen.py" "$tmp/project" "$scene"
  # Then the default test, in an editor that opens on the kept import.
  mode=inspector kept_import=1
fi
if [ "$mode" = new-scene ]; then
  # A singleton that the coins name: their script must compile in the preview,
  # which does not run it.
  printf 'extends Node\nvar points := 0\n\nfunc _ready() -> void:\n\tpush_error("the singleton ran")\n' > "$tmp/project/score.gd"
  sed -i '' 's/^var taken: bool = false$/var taken: bool = false\nvar kept: int = Score.points/' "$tmp/project/coin/coin.gd"
  grep -q 'Score.points' "$tmp/project/coin/coin.gd"
  printf '\n[autoload]\n\nScore="*res://score.gd"\n' >> "$tmp/project/project.godot"
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = follow ]; then
  mkdir -p "$tmp/project/follow"
  cat > "$tmp/project/follow/coin.gd" <<'GD_COIN'
extends Node3D


func _ready() -> void:
	$Body/Lamp.show()
GD_COIN
  cat > "$tmp/project/follow/coin.tscn" <<'TSCN_COIN'
[gd_scene format=3]

[ext_resource type="Script" path="res://follow/coin.gd" id="1_coin"]

[sub_resource type="BoxMesh" id="BoxMesh_a"]

[node name="Coin" type="Node3D" unique_id=1]
script = ExtResource("1_coin")

[node name="Body" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("BoxMesh_a")

[node name="Lamp" type="OmniLight3D" parent="Body" unique_id=3]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1.5, 0)

[node name="Group" type="Node3D" parent="." unique_id=4]
TSCN_COIN
  cat > "$tmp/project/follow/room.tscn" <<'TSCN_ROOM'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://follow/coin.tscn" id="1_coin"]

[node name="Room" type="Node3D" unique_id=1]
metadata/target = NodePath("Coin/Body/Lamp")

[node name="Coin" parent="." unique_id=2 instance=ExtResource("1_coin")]

[node name="Body" parent="Coin" index="0"]
transform = Transform3D(2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0)

[node name="Flag" type="Marker3D" parent="Coin/Body" index="1" unique_id=3]

[connection signal="visibility_changed" from="Coin/Body/Lamp" to="." method="hide"]

[editable path="Coin"]
TSCN_ROOM
  cat > "$tmp/project/follow/gold.tscn" <<'TSCN_GOLD'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://follow/coin.tscn" id="1_coin"]

[node name="Gold" unique_id=1 instance=ExtResource("1_coin")]

[node name="Lamp" parent="Body" index="0"]
light_color = Color(1, 0.8, 0.2, 1)
TSCN_GOLD
  cp -R "$tmp/project/follow" "$tmp/follow-before"
fi
if [ "$mode" = placing ]; then
  mkdir -p "$tmp/project/placing"
  cat > "$tmp/project/placing/yard.tscn" <<'TSCN_PLACING'
[gd_scene format=3]

[sub_resource type="BoxShape3D" id="BoxShape3D_ground"]
size = Vector3(12, 1, 12)

[sub_resource type="StandardMaterial3D" id="Material_ground"]
albedo_color = Color(0.36, 0.42, 0.4, 1)

[sub_resource type="BoxMesh" id="BoxMesh_ground"]
material = SubResource("Material_ground")
size = Vector3(12, 1, 12)

[sub_resource type="BoxShape3D" id="BoxShape3D_crate"]

[sub_resource type="StandardMaterial3D" id="Material_crate"]
albedo_color = Color(0.75, 0.5, 0.25, 1)

[sub_resource type="BoxMesh" id="BoxMesh_crate"]
material = SubResource("Material_crate")

[sub_resource type="StandardMaterial3D" id="Material_block"]
albedo_color = Color(0.4, 0.55, 0.8, 1)

[sub_resource type="BoxMesh" id="BoxMesh_block"]
material = SubResource("Material_block")

[sub_resource type="Curve3D" id="Curve3D_rail"]
_data = {
"points": PackedVector3Array(0, 0, 0, 1, 0, -1, -3, 0.5, 3, -1, 0, 0, 1, 0, 0, 0, 0.5, 3.5, -1, 0, 1, 0, 0, 0, 3, 0.5, 3),
"tilts": PackedFloat32Array(0, 0, 0)
}
point_count = 3

[node name="Yard" type="Node3D" unique_id=1]

[node name="Ground" type="StaticBody3D" parent="." unique_id=2]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -0.5, 0)

[node name="Shape" type="CollisionShape3D" parent="Ground" unique_id=3]
shape = SubResource("BoxShape3D_ground")

[node name="Mesh" type="MeshInstance3D" parent="Ground" unique_id=4]
mesh = SubResource("BoxMesh_ground")

[node name="Crate" type="RigidBody3D" parent="." unique_id=5]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -2, 2, 0)

[node name="Shape" type="CollisionShape3D" parent="Crate" unique_id=6]
shape = SubResource("BoxShape3D_crate")

[node name="Mesh" type="MeshInstance3D" parent="Crate" unique_id=7]
mesh = SubResource("BoxMesh_crate")

[node name="Slab" type="MeshInstance3D" parent="." unique_id=8]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, -1)
mesh = SubResource("BoxMesh_block")

[node name="Block" type="MeshInstance3D" parent="." unique_id=9]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0.5, 0)
mesh = SubResource("BoxMesh_block")

[node name="Spot" type="Marker3D" parent="." unique_id=10]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 2)

[node name="Far" type="Marker3D" parent="." unique_id=11]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 40, 3, 0)

[node name="Rail" type="Path3D" parent="." unique_id=12]
curve = SubResource("Curve3D_rail")
TSCN_PLACING
  cat > "$tmp/project/placing/map.tscn" <<'TSCN_MAP'
[gd_scene format=3]

[sub_resource type="Curve2D" id="Curve2D_road"]
_data = {
"points": PackedVector2Array(0, 0, 80, 0, 0, 0, 0, 0, 0, 0, 200, 60, -80, 0, 0, 0, 320, 200)
}
point_count = 3

[node name="Map" type="Node2D" unique_id=1]

[node name="Road" type="Path2D" parent="." unique_id=2]
curve = SubResource("Curve2D_road")
TSCN_MAP
  cp "$tmp/project/placing/yard.tscn" "$tmp/placing-before.tscn"
fi
if [ "$mode" = resize ]; then
  mkdir -p "$tmp/project/resize"
  # Two drawings of 32 pixels in one image, in a room of 400 by 300.
  python3 - "$tmp/project/resize" <<'PY_RESIZE'
from pathlib import Path
import struct, sys, zlib
folder = Path(sys.argv[1])
def pixel(x, y):
    first, px, py = x < 32, x % 32, y
    edge = min(px, py, 31 - px, 31 - py) < 2
    if edge:
        return (40, 44, 60, 255)
    if first:
        return (250, 206, 74, 255) if abs(px - 15.5) + abs(py - 15.5) < 11 else (74, 120, 200, 255)
    return (226, 74, 96, 255) if (px - 15.5) ** 2 + (py - 15.5) ** 2 < 90 else (90, 170, 110, 255)
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
for name, width in (("strip.png", 64), ("hero.png", 32)):
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(width)) for y in range(32))
    (folder / name).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, 32, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
(folder / "room.tscn").write_text("""[gd_scene format=3]

[ext_resource type="Texture2D" path="res://resize/hero.png" id="1_hero"]
[ext_resource type="Texture2D" path="res://resize/strip.png" id="2_strip"]

[node name="Room" type="Node2D" unique_id=1]
texture_filter = 1

[node name="Floor" type="Polygon2D" parent="." unique_id=2]
color = Color(0.16, 0.2, 0.27, 1)
polygon = PackedVector2Array(0, 0, 400, 0, 400, 300, 0, 300)

[node name="Hero" type="Sprite2D" parent="." unique_id=3]
position = Vector2(100, 100)
scale = Vector2(2, 2)
texture = ExtResource("1_hero")

[node name="Turned" type="Sprite2D" parent="." unique_id=4]
position = Vector2(300, 100)
rotation = 1.5707964
texture = ExtResource("1_hero")

[node name="Panel" type="ColorRect" parent="." unique_id=5]
offset_left = 60.0
offset_top = 200.0
offset_right = 140.0
offset_bottom = 240.0
color = Color(0.55, 0.4, 0.75, 1)

[node name="Strip" type="Sprite2D" parent="." unique_id=6]
position = Vector2(300, 220)
texture = ExtResource("2_strip")
region_enabled = true
region_rect = Rect2(0, 0, 16, 32)
""")
PY_RESIZE
fi
if [ "$mode" = late ]; then
  mkdir -p "$tmp/project/late"
  cat > "$tmp/project/late/plan.tscn" <<'TSCN_LATE'
[gd_scene format=3]

[node name="Plan" type="Node2D" unique_id=1]

[node name="ExtraFloor1" type="Polygon2D" parent="." unique_id=2]
position = Vector2(60, 40)
polygon = PackedVector2Array(-30, -20, 30, -20, 30, 20, -30, 20)

[node name="ExtraFloor2" type="Polygon2D" parent="." unique_id=3]
position = Vector2(300, 40)
polygon = PackedVector2Array(-30, -20, 30, -20, 30, 20, -30, 20)

[node name="Label3D" type="Polygon2D" parent="." unique_id=4]
position = Vector2(180, 200)
polygon = PackedVector2Array(-30, -20, 30, -20, 30, 20, -30, 20)
TSCN_LATE
fi
if [ "$mode" = canvas-edit ]; then
  mkdir -p "$tmp/project/canvas"
  cat > "$tmp/project/canvas/yard.tscn" <<'TSCN_YARD'
[gd_scene format=3]

[node name="Yard" type="Node2D" unique_id=1]

[node name="Post" type="Polygon2D" parent="." unique_id=2]
color = Color(0.4, 0.45, 0.5, 1)
polygon = PackedVector2Array(0, 280, 20, 280, 20, 300, 0, 300)

[node name="Behind" type="Polygon2D" parent="." unique_id=3]
position = Vector2(300, 60)
color = Color(0.3, 0.4, 0.7, 1)
polygon = PackedVector2Array(0, 0, 80, 0, 80, 80, 0, 80)

[node name="Triangle" type="Polygon2D" parent="." unique_id=4]
position = Vector2(300, 60)
color = Color(0.9, 0.7, 0.3, 1)
polygon = PackedVector2Array(0, 0, 80, 0, 0, 80)

[node name="Line" type="Line2D" parent="." unique_id=5]
points = PackedVector2Array(20, 180, 100, 260)
width = 4.0

[node name="Left" type="Polygon2D" parent="." unique_id=6]
position = Vector2(100, 100)
color = Color(1, 0.25, 0.1, 1)
polygon = PackedVector2Array(-20, -20, 20, -20, 20, 20, -20, 20)

[node name="Badge" type="Marker2D" parent="Left" unique_id=7]
position = Vector2(10, 10)

[node name="Right" type="Polygon2D" parent="." unique_id=8]
position = Vector2(200, 103)
color = Color(0.3, 0.8, 0.5, 1)
polygon = PackedVector2Array(-20, -20, 20, -20, 20, 20, -20, 20)
TSCN_YARD
  cp "$tmp/project/canvas/yard.tscn" "$tmp/yard-before.tscn"
fi
if [ "$mode" = canvas ]; then
  mkdir -p "$tmp/project/canvas"
  cat > "$tmp/project/canvas/world.tscn" <<'TSCN_CANVAS'
[gd_scene format=3]

[node name="World" type="Node2D" unique_id=1]

[node name="Tile" type="Polygon2D" parent="." unique_id=2]
position = Vector2(80, 60)
color = Color(1, 0.25, 0.1, 1)
polygon = PackedVector2Array(-30, -20, 30, -20, 30, 20, -30, 20)
TSCN_CANVAS
  cat > "$tmp/project/canvas/interface.tscn" <<'TSCN_CONTROL'
[gd_scene format=3]

[node name="Interface" type="Control" unique_id=1]
layout_mode = 0
offset_right = 200.0
offset_bottom = 140.0

[node name="Card" type="ColorRect" parent="." unique_id=2]
layout_mode = 0
offset_left = 20.0
offset_top = 30.0
offset_right = 180.0
offset_bottom = 110.0
color = Color(0, 0, 1, 1)
TSCN_CONTROL
  cat > "$tmp/project/canvas/build.tscn" <<'TSCN_BUILD'
[gd_scene format=3]

[node name="Board" type="Control" unique_id=1]
layout_mode = 0
offset_right = 320.0
offset_bottom = 240.0

[node name="Tray" type="VBoxContainer" parent="." unique_id=2]
layout_mode = 0
offset_right = 180.0
offset_bottom = 100.0
TSCN_BUILD
  cp "$tmp/project/canvas/world.tscn" "$tmp/world-before.tscn"
  cp "$tmp/project/canvas/interface.tscn" "$tmp/interface-before.tscn"
fi
if [ "$mode" = previews ]; then
  mkdir -p "$tmp/project/preview"
  python3 - "$tmp/project/preview/green.png" <<'PY_GREEN'
import struct, sys, zlib
width = height = 16
rows = b"".join(b"\0" + bytes([40, 200, 60, 255]) * width for _ in range(height))
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PY_GREEN
  cat > "$tmp/project/preview/blue_material.tres" <<'TRES_BLUE'
[gd_resource type="StandardMaterial3D" format=3]

[resource]
albedo_color = Color(0.1, 0.2, 0.9, 1)
TRES_BLUE
  cat > "$tmp/project/preview/demo.tscn" <<'TSCN_PREVIEW'
[gd_scene format=3]

[sub_resource type="SphereMesh" id="SphereMesh_ball"]

[sub_resource type="StandardMaterial3D" id="StandardMaterial3D_ball"]
albedo_color = Color(0.9, 0.1, 0.1, 1)

[node name="Demo" type="Node3D" unique_id=1]

[node name="Ball" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("SphereMesh_ball")
material_override = SubResource("StandardMaterial3D_ball")
TSCN_PREVIEW
  cp "$tmp/project/preview/demo.tscn" "$tmp/preview-before.tscn"
fi
if [ "$mode" = new-resource ]; then
  mkdir -p "$tmp/project/resources"
  printf 'extends Node3D\n\n@export var anything: Resource\n' > "$tmp/project/resources/holder.gd"
  cat > "$tmp/project/resources/demo.tscn" <<'TSCN_RESOURCES'
[gd_scene format=3]

[ext_resource type="Script" path="res://resources/holder.gd" id="1_holder"]

[sub_resource type="Environment" id="Environment_world"]
adjustment_enabled = true

[node name="Demo" type="Node3D" unique_id=1]

[node name="Box" type="MeshInstance3D" parent="." unique_id=2]

[node name="Camera" type="Camera3D" parent="." unique_id=3]
environment = SubResource("Environment_world")

[node name="Light" type="SpotLight3D" parent="." unique_id=4]

[node name="Holder" type="Node3D" parent="." unique_id=5]
script = ExtResource("1_holder")
TSCN_RESOURCES
fi
if [ "$mode" = materials ]; then
  mkdir -p "$tmp/project/materials"
  cat > "$tmp/project/materials/tint.gdshader" <<'SHADER_MATERIALS'
shader_type spatial;
render_mode unshaded;
uniform vec4 tint : source_color = vec4(1.0, 0.0, 0.0, 1.0);
uniform float strength : hint_range(0.0, 2.0, 0.1) = 1.0;
uniform int mode : hint_enum("A", "B") = 1;
uniform vec4 weights = vec4(1.0);
uniform sampler2D pattern : source_color, hint_default_white;

void fragment() {
	ALBEDO = tint.rgb * strength * weights.x * float(mode) * texture(pattern, UV).rgb;
}
SHADER_MATERIALS
  # Godot saves every parameter of a shader, at its default too.
  cat > "$tmp/project/materials/demo.tscn" <<'TSCN_MATERIALS'
[gd_scene format=3]

[ext_resource type="Shader" path="res://materials/tint.gdshader" id="1_tint"]

[sub_resource type="ShaderMaterial" id="ShaderMaterial_tint"]
render_priority = 0
shader = ExtResource("1_tint")
shader_parameter/tint = Color(1, 0, 0, 1)
shader_parameter/strength = 1.0
shader_parameter/mode = 1
shader_parameter/weights = Vector4(1, 1, 1, 1)

[sub_resource type="BoxMesh" id="BoxMesh_box"]

[sub_resource type="ShaderMaterial" id="ShaderMaterial_plain"]
render_priority = 0

[sub_resource type="StandardMaterial3D" id="StandardMaterial3D_ramp"]

[node name="Demo" type="Node3D" unique_id=1]

[node name="Box" type="MeshInstance3D" parent="." unique_id=2]
material_override = SubResource("ShaderMaterial_tint")
mesh = SubResource("BoxMesh_box")

[node name="Plain" type="MeshInstance3D" parent="." unique_id=3]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0, 0)
material_override = SubResource("ShaderMaterial_plain")
mesh = SubResource("BoxMesh_box")

[node name="Ramp" type="MeshInstance3D" parent="." unique_id=4]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -2, 0, 0)
material_override = SubResource("StandardMaterial3D_ramp")
mesh = SubResource("BoxMesh_box")
TSCN_MATERIALS
fi
if [ "$mode" = project ]; then
  mkdir -p "$tmp/project/project"
  printf 'extends Node\n\nvar score := 0\n' > "$tmp/project/project/game_state.gd"
  printf '[gd_scene format=3]\n\n[node name="Hud" type="CanvasLayer" unique_id=1]\n' > "$tmp/project/project/hud.tscn"
  # A comment of the user must stay where it is.
  python3 - "$tmp/project/project.godot" <<'PY_PROJECT'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
assert text.count("[physics]\n\n") == 1
path.write_text(text.replace("[physics]\n\n", "[physics]\n\n; The jumps depend on the gravity.\n"))
PY_PROJECT
  cp "$tmp/project/project.godot" "$tmp/project-before.godot"
fi
if [ "$mode" = cells ] || [ "$mode" = cells-edit ]; then
  mkdir -p "$tmp/project/cells"
  # Four tiles of 16 pixels: red, green, blue and yellow, each with a dark corner to show how it is turned.
  python3 - "$tmp/project/cells/tiles.png" <<'PY_TILES'
import struct, sys, zlib
colors = [[(220, 70, 70), (90, 190, 90)], [(80, 120, 230), (235, 200, 70)]]
rows = b""
for y in range(32):
    rows += b"\0"
    for x in range(32):
        color = colors[y // 16][x // 16]
        rows += bytes(channel // 3 for channel in color) if x % 16 < 5 and y % 16 < 5 else bytes(color)
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 32, 32, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PY_TILES
  cat > "$tmp/project/cells/level.tscn" <<'TSCN_LEVEL'
[gd_scene format=3]

[ext_resource type="Texture2D" path="res://cells/tiles.png" id="1_tiles"]

[sub_resource type="TileSetAtlasSource" id="TileSetAtlasSource_tiles"]
texture = ExtResource("1_tiles")
0:0/0 = 0
1:0/0 = 0
0:1/0 = 0
1:1/0 = 0

[sub_resource type="TileSet" id="TileSet_tiles"]
sources/0 = SubResource("TileSetAtlasSource_tiles")

[node name="Level" type="Node2D" unique_id=1]

[node name="Ground" type="TileMapLayer" parent="." unique_id=2]
tile_map_data = PackedByteArray(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
tile_set = SubResource("TileSet_tiles")
TSCN_LEVEL
  # The same tiles, but the yellow one is never drawn at random, and a second layer.
  { sed 's|^1:1/0 = 0$|&\n1:1/0/probability = 0.0|' "$tmp/project/cells/level.tscn"; printf '\n[node name="Deco" type="TileMapLayer" parent="." unique_id=3]\ntile_set = SubResource("TileSet_tiles")\n'; } > "$tmp/project/cells/layers.tscn"
  cat > "$tmp/project/cells/blocks.tscn" <<'TSCN_BLOCKS'
[gd_scene format=3]

[ext_resource type="MeshLibrary" path="res://stage/tiles.tres" id="1_tiles"]

[node name="World" type="Node3D" unique_id=1]

[node name="Blocks" type="GridMap" parent="." unique_id=2]
mesh_library = ExtResource("1_tiles")
data = {
"cells": PackedInt32Array(0, 0, 8)
}
TSCN_BLOCKS
fi
if [ "$mode" = batch ]; then
  mkdir -p "$tmp/project/batch"
  # An arena with a hero, a body that only has the defaults and two instances of a mob.
  python3 - "$tmp/project/batch" <<'PY_BATCH'
from pathlib import Path
import sys
folder = Path(sys.argv[1])
def box(color, parent, node):
    return f'''[node name="Shape" type="MeshInstance3D" parent="{parent}" unique_id={node}]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0)
mesh = SubResource("BoxMesh_body")
'''
def head(extra=""):
    return f'''[gd_scene format=3{extra}]

'''
mesh = '''[sub_resource type="StandardMaterial3D" id="Material_body"]
albedo_color = Color(%s, 1)

[sub_resource type="BoxMesh" id="BoxMesh_body"]
material = SubResource("Material_body")
size = Vector3(1, 2, 1)

'''
(folder / "mob.gd").write_text("class_name Mob\nextends CharacterBody3D\n\n@export var speed := 4.0\n@export var title := \"Sbire\"\n")
(folder / "mob.tscn").write_text(head(' uid="uid://cbatchmob0001"') + '[ext_resource type="Script" path="res://batch/mob.gd" id="1_mob"]\n\n' + mesh % "0.8, 0.35, 0.3" + '''[node name="Mob" type="CharacterBody3D" unique_id=1 groups=["enemies"]]
collision_mask = 7
script = ExtResource("1_mob")
speed = 2.0

''' + box("", ".", 2))
(folder / "boss.tscn").write_text(head() + '''[ext_resource type="PackedScene" uid="uid://cbatchmob0001" path="res://batch/mob.tscn" id="1_mob"]

[node name="Boss" unique_id=9 instance=ExtResource("1_mob")]
collision_mask = 39
speed = 8.0
''')
(folder / "arena.tscn").write_text(head() + '[ext_resource type="PackedScene" uid="uid://cbatchmob0001" path="res://batch/mob.tscn" id="1_mob"]\n\n' + mesh % "0.3, 0.5, 0.85" + '''[sub_resource type="PlaneMesh" id="PlaneMesh_ground"]
size = Vector2(18, 10)

[node name="Arena" type="Node3D" unique_id=1]

[node name="Light" type="DirectionalLight3D" parent="." unique_id=8]
transform = Transform3D(0.8, -0.3, 0.5, 0, 0.87, 0.5, -0.6, -0.4, 0.7, 0, 8, 0)
shadow_enabled = true

[node name="Ground" type="MeshInstance3D" parent="." unique_id=9]
mesh = SubResource("PlaneMesh_ground")

[node name="Hero" type="CharacterBody3D" parent="." unique_id=2]
collision_mask = 37

''' + box("", "Hero", 3) + '''
[node name="Guest" type="CharacterBody3D" parent="." unique_id=4]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, 0)

''' + box("", "Guest", 5) + '''
[node name="MobA" parent="." unique_id=6 instance=ExtResource("1_mob")]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -3, 0, 0)

[node name="MobB" parent="." unique_id=7 instance=ExtResource("1_mob")]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -6, 0, 0)
speed = 6.0
''')
(folder / "camp.tscn").write_text(head() + '''[node name="Camp" type="Node3D" unique_id=1]

[node name="Guard" type="CharacterBody3D" parent="." unique_id=2]
collision_mask = 5
''')
PY_BATCH
  cp -R "$tmp/project/batch" "$tmp/batch-before"
fi
if [ "$mode" = compare ]; then
  mkdir -p "$tmp/project/compare"
  # Two commits of a yard and of a menu, then what is on the disk today.
  python3 - "$tmp/project" <<'PY_COMPARE'
from pathlib import Path
import subprocess, sys
root = Path(sys.argv[1])
folder = root / "compare"
def git(*args):
    subprocess.run(["git", "-C", str(root), "-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", *args], check=True, capture_output=True)
def box(name, node, place, color, parent="."):
    return f'''[node name="{name}" type="MeshInstance3D" parent="{parent}" unique_id={node}]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, {place})
mesh = SubResource("BoxMesh_box")
surface_material_override/0 = SubResource("{color}")

'''
def yard(body, size="2, 2, 2", extra=""):
    return f'''[gd_scene format=3]

{extra}[sub_resource type="BoxMesh" id="BoxMesh_box"]
size = Vector3({size})

[sub_resource type="StandardMaterial3D" id="Blue"]
albedo_color = Color(0.25, 0.45, 0.8, 1)

[sub_resource type="StandardMaterial3D" id="Sand"]
albedo_color = Color(0.8, 0.7, 0.45, 1)

[sub_resource type="PlaneMesh" id="PlaneMesh_floor"]
size = Vector2(16, 12)

[node name="Yard" type="Node3D" unique_id=1]

[node name="Floor" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("PlaneMesh_floor")
surface_material_override/0 = SubResource("Sand")

{body}'''.rstrip() + "\n"
gone = '[ext_resource type="PackedScene" uid="uid://dgonegonegone1" path="res://compare/gone.tscn" id="1_gone"]\n\n'
tower = box("Tower", 3, "-4, 1, 0", "Blue")
crate = box("Crate", 4, "0, 1, 0", "Blue")
wall = box("Wall", 5, "4, 1, -3", "Sand")
lamp = '[node name="Lamp" type="OmniLight3D" parent="." unique_id=6]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 5, 2)\n\n'
statue = '[node name="Statue" parent="." unique_id=8 instance=ExtResource("1_gone")]\n\n'
def menu(offset, color="0.25, 0.45, 0.8"):
    return f'''[gd_scene format=3]

[node name="Menu" type="Control" unique_id=1]
layout_mode = 3
anchors_preset = 0
offset_right = 400.0
offset_bottom = 300.0

[node name="Back" type="ColorRect" parent="." unique_id=2]
layout_mode = 0
offset_right = 400.0
offset_bottom = 300.0
color = Color(0.12, 0.14, 0.18, 1)

[node name="Skill" type="ColorRect" parent="." unique_id=3]
layout_mode = 0
offset_left = 60.0
offset_top = {offset}
offset_right = 180.0
offset_bottom = {offset + 60}
color = Color({color}, 1)
'''
git("init", "-q")
(folder / "gone.tscn").write_text('[gd_scene format=3 uid="uid://dgonegonegone1"]\n\n[node name="Gone" type="Node3D"]\n')
(folder / "yard.tscn").write_text(yard(tower + crate + lamp + statue, extra=gone))
(folder / "menu.tscn").write_text(menu(40.0))
git("add", "compare")
git("commit", "-qm", "Première cour")
(folder / "gone.tscn").unlink()
(folder / "yard.tscn").write_text(yard(tower + crate + wall + lamp))
git("add", "compare")
git("commit", "-qm", "Un mur à la place de la statue")
turned = tower.replace("Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -4, 1, 0)", "Transform3D(0.70710677, 0, 0.70710677, 0, 1, 0, -0.70710677, 0, 0.70710677, -4, 1, 3)")
bright = lamp.replace("0, 5, 2)\n", "0, 5, 2)\nlight_energy = 3.0\n")
(folder / "yard.tscn").write_text(yard(turned + crate.replace('"Crate"', '"Box"') + bright + box("Step", 7, "4, 1, 3", "Blue")))
(folder / "menu.tscn").write_text(menu(120.0))
PY_COMPARE
  cp -R "$tmp/project/compare" "$tmp/compare-before"
fi
if [ "$mode" = sprites ] || [ "$mode" = region ]; then
  mkdir -p "$tmp/project/sprites"
  # A slime that jumps in six frames and rests in four, a star, two sides of a
  # coin, then a sheet of drawings with a crate, a gem, a heart, a coin and a board.
  python3 - "$tmp/project/sprites" <<'PY_SPRITES'
from pathlib import Path
import math, struct, sys, zlib
folder = Path(sys.argv[1])
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
def png(name, width, height, pixel):
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y) or (0, 0, 0, 0)) for x in range(width)) for y in range(height))
    (folder / name).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
JUMP = [(10, 12, 0), (12, 9, 0), (8, 13, 4), (8, 12, 9), (9, 12, 5), (12, 8, 0)]
def slime(x, y):
    column, row, px, py = x // 32, y // 32, x % 32 - 16, y % 32
    if row and column > 3:
        return None
    wide, tall, up = JUMP[column] if row == 0 else (11, 11 - column % 2, 0)
    down = 29 - up - py
    if down < 0 or (px / wide) ** 2 + (down / (2 * tall * 0.9)) ** 2 > 1:
        return None
    if down in range(tall, tall + (1 if row and column == 2 else 4)) and abs(px) in (3, 4):
        return (30, 40, 52, 255)
    near = (px / wide) ** 2 + (down / (2 * tall * 0.9)) ** 2
    return (46, 132, 88, 255) if near > 0.78 or down == 0 else (150, 240, 176, 255) if px < -2 and down > tall * 1.2 else (92, 204, 128, 255)
def star(x, y):
    angle, far = math.atan2(x - 15.5, 16.5 - y), math.hypot(x - 15.5, y - 16.5)
    turn = abs((angle / (2 * math.pi / 5)) % 1 - 0.5) * 2
    return (250, 206, 74, 255) if far < 6 + 8 * turn else None
def disc(x, y, wide, tall):
    near = (x / wide) ** 2 + (y / tall) ** 2
    return None if near > 1 else (190, 128, 34, 255) if near > 0.66 else (250, 206, 74, 255)
def parts(x, y):
    if y >= 32:
        if x >= 48:
            return None
        side = min(x, y - 32, 47 - x, 63 - y)
        return (92, 62, 44, 255) if side < 2 else (206, 158, 98, 255) if side < 6 else (238, 214, 166, 255)
    column, px, py = x // 32, x % 32 - 15.5, y - 15.5
    if column == 0:
        side = max(abs(px), abs(py))
        return None if side > 13 else (110, 74, 44, 255) if side > 11 or abs(abs(px) - abs(py)) < 1.5 else (184, 130, 78, 255)
    if column == 1:
        far = abs(px) + abs(py)
        return None if far > 12 else (52, 110, 196, 255) if far > 9 else (150, 214, 255, 255) if px < 0 and py < 0 else (84, 160, 240, 255)
    if column == 2:
        hx, hy = abs(px) / 12, -py / 12
        return (226, 74, 96, 255) if (hx * hx + (hy - 0.62 * hx ** 0.66) ** 2 * 1.3) < 0.98 else None
    return disc(px, py, 12, 12)
png("slime.png", 192, 64, slime)
png("star.png", 32, 32, star)
png("coin_1.png", 32, 32, lambda x, y: disc(x - 15.5, y - 15.5, 12, 12))
png("coin_2.png", 32, 32, lambda x, y: disc(x - 15.5, y - 15.5, 5, 12))
png("parts.png", 128, 64, parts)
(folder / "coin.tres").write_text("""[gd_resource type="SpriteFrames" format=3 uid="uid://c8spritescoin1"]

[ext_resource type="Texture2D" path="res://sprites/coin_1.png" id="1_coin"]
[ext_resource type="Texture2D" path="res://sprites/coin_2.png" id="2_coin"]

[resource]
animations = [{
"frames": [{
"duration": 1.0,
"texture": ExtResource("1_coin")
}, {
"duration": 1.0,
"texture": ExtResource("2_coin")
}],
"loop": 1,
"name": &"tourne",
"speed": 5.0
}]
""")
BACK = """[node name="Backdrop" type="Polygon2D" parent="." unique_id=3]
color = Color(0.16, 0.2, 0.27, 1)
polygon = PackedVector2Array(-160, -100, 160, -100, 160, 100, -160, 100)
"""
(folder / "level.tscn").write_text("""[gd_scene format=3]

[ext_resource type="SpriteFrames" uid="uid://c8spritescoin1" path="res://sprites/coin.tres" id="1_coin"]

[node name="Level" type="Node2D" unique_id=1]
texture_filter = 1

""" + BACK + """
[node name="Slime" type="AnimatedSprite2D" parent="." unique_id=2]
position = Vector2(-50, 0)
scale = Vector2(4, 4)

[node name="Coin" type="AnimatedSprite2D" parent="." unique_id=4]
position = Vector2(90, 0)
scale = Vector2(2, 2)
sprite_frames = ExtResource("1_coin")
animation = &"tourne"
""")
(folder / "parts.tscn").write_text("""[gd_scene format=3]

[ext_resource type="Texture2D" path="res://sprites/parts.png" id="1_parts"]

[sub_resource type="AtlasTexture" id="AtlasTexture_icon"]
atlas = ExtResource("1_parts")
region = Rect2(0, 0, 8, 8)

[node name="Level" type="Node2D" unique_id=1]
texture_filter = 1

""" + BACK + """
[node name="Gem" type="Sprite2D" parent="." unique_id=2]
position = Vector2(-90, 0)
scale = Vector2(3, 3)
texture = ExtResource("1_parts")
region_enabled = true
region_rect = Rect2(0, 0, 32, 32)

[node name="Board" type="NinePatchRect" parent="." unique_id=4]
offset_left = -40.0
offset_top = -60.0
offset_right = 60.0
offset_bottom = 60.0
texture = ExtResource("1_parts")
region_rect = Rect2(48, 32, 16, 16)

[node name="Icon" type="Sprite2D" parent="." unique_id=5]
position = Vector2(110, 0)
scale = Vector2(2, 2)
texture = SubResource("AtlasTexture_icon")
""")
PY_SPRITES
fi
if [ "$mode" = particles ]; then
  mkdir -p "$tmp/project/particles"
  # A ring whose left is red and right is yellow, a fire without a material,
  # smoke of the processor with a child, and coal whose material has its file.
  python3 - "$tmp/project/particles" <<'PY_PARTICLES'
from pathlib import Path
import struct, sys, zlib
folder = Path(sys.argv[1])
def pixel(x, y):
    far = ((x - 23.5) ** 2 + (y - 23.5) ** 2) ** 0.5
    return (0, 0, 0, 0) if not 12 < far < 23 else (240, 80, 50, 255) if x < 24 else (250, 200, 70, 255)
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
def glow(x, y):
    return (255, 255, 255, max(0, int(255 * (1 - ((x - 3.5) ** 2 + (y - 3.5) ** 2) ** 0.5 / 4))))
for name, side, color in (("ring.png", 48, pixel), ("spark.png", 8, glow)):
    rows = b"".join(b"\0" + b"".join(bytes(color(x, y)) for x in range(side)) for y in range(side))
    (folder / name).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
(folder / "coal.tres").write_text("""[gd_resource type="ParticleProcessMaterial" format=3 uid="uid://c8particlesco"]

[resource]
gravity = Vector3(0, 98, 0)
""")
(folder / "night.tscn").write_text("""[gd_scene format=3]

[ext_resource type="Texture2D" path="res://particles/spark.png" id="1_spark"]
[ext_resource type="Material" uid="uid://c8particlesco" path="res://particles/coal.tres" id="2_coal"]

[node name="Night" type="Node2D" unique_id=1]

[node name="Sky" type="Polygon2D" parent="." unique_id=6]
color = Color(0.1, 0.12, 0.2, 1)
polygon = PackedVector2Array(-120, -80, 120, -80, 120, 80, -120, 80)

[node name="Fire" type="GPUParticles2D" parent="." unique_id=2]
scale = Vector2(1.6, 1.6)
amount = 160
texture = ExtResource("1_spark")

[node name="Smoke" type="CPUParticles2D" parent="." unique_id=3 groups=["weather"]]
unique_name_in_owner = true
modulate = Color(1, 1, 1, 0.5)
position = Vector2(80, 0)
amount = 12
gravity = Vector2(0, -40)

[node name="Under" type="Node2D" parent="Smoke" unique_id=4]

[node name="Coal" type="GPUParticles2D" parent="." unique_id=5]
position = Vector2(-80, 0)
process_material = ExtResource("2_coal")
""")
PY_PARTICLES
fi
if [ "$mode" = tree ]; then
  mkdir -p "$tmp/project/tree"
  printf 'extends Node2D\n\n@export var speed := 1.0\n@export var target: NodePath\n' > "$tmp/project/tree/car.gd"
  cat > "$tmp/project/tree/street.tscn" <<'TSCN_TREE'
[gd_scene format=3]

[ext_resource type="Script" path="res://tree/car.gd" id="1_car"]

[sub_resource type="Animation" id="Animation_swing"]
resource_name = "swing"
tracks/0/type = "value"
tracks/0/imported = false
tracks/0/enabled = true
tracks/0/path = NodePath("Yard/Bench:rotation")
tracks/0/interp = 1
tracks/0/loop_wrap = true
tracks/0/keys = {
"times": PackedFloat32Array(0, 1),
"transitions": PackedFloat32Array(1, 1),
"update": 0,
"values": [0.0, 1.0]
}

[sub_resource type="AnimationLibrary" id="AnimationLibrary_street"]
_data = {
&"swing": SubResource("Animation_swing")
}

[node name="Street" type="Node2D" unique_id=1]

[node name="Car" type="Node2D" parent="." unique_id=2]
position = Vector2(60, 80)
script = ExtResource("1_car")
speed = 7.0
target = NodePath("../Lamp")

[node name="Wheel" type="Marker2D" parent="Car" unique_id=3]
position = Vector2(8, 4)

[node name="Lamp" type="Node2D" parent="." unique_id=4 groups=["lamps"]]
position = Vector2(120, 40)

[node name="Lamp2" type="Node2D" parent="." unique_id=5]
position = Vector2(200, 40)

[node name="Yard" type="Node2D" parent="." unique_id=6]

[node name="Bench" type="Marker2D" parent="Yard" unique_id=7]
position = Vector2(20, 20)

[node name="Player" type="AnimationPlayer" parent="." unique_id=8]
libraries/ = SubResource("AnimationLibrary_street")

[node name="Road" type="Polygon2D" parent="." unique_id=9]
color = Color(0.25, 0.3, 0.4, 1)
polygon = PackedVector2Array(0, 0, 240, 0, 240, 200)

[connection signal="visibility_changed" from="Car/Wheel" to="Car" method="show"]
[connection signal="visibility_changed" from="Lamp" to="Yard/Bench" method="show"]
TSCN_TREE
fi
if [ "$mode" = tileset ]; then
  mkdir -p "$tmp/project/tileset"
  # Sixteen pieces of grass, one for each way to join its four sides, then a
  # tree of four tiles, two small tiles and two empty ones.
  python3 - "$tmp/project/tileset" <<'PY_TILESET'
from pathlib import Path
import struct, sys, zlib
folder = Path(sys.argv[1])
grass, dark, edge, sand, leaf, trunk = (112, 176, 82), (96, 158, 70), (66, 112, 54), (222, 196, 130), (52, 122, 62), (122, 84, 52)
def pixel(x, y):
    column, row, px, py = x // 16, y // 16, x % 16, y % 16
    if column < 4:
        joined = column + 4 * row
        out = (px > 12 and not joined & 1) or (py > 12 and not joined & 2) or (px < 3 and not joined & 4) or (py < 3 and not joined & 8)
        rim = (px > 11 and not joined & 1) or (py > 11 and not joined & 2) or (px < 4 and not joined & 4) or (py < 4 and not joined & 8)
        color = sand if out else edge if rim else dark if (px * 5 + py * 3) % 11 == 0 else grass
        return (*color, 255)
    if row < 2:
        px, py = x - 64, y
        if (px - 16) ** 2 + (py - 12) ** 2 < 132:
            return (*(leaf if (px + py) % 5 else dark), 255)
        return (*trunk, 255) if 13 <= px <= 18 and 20 <= py < 31 else (0, 0, 0, 0)
    if row == 2:
        near = (px - 8) ** 2 + (py - 9) ** 2
        return (*((150, 152, 160) if column == 4 else (226, 92, 110)), 255) if near < (36 if column == 4 else 14) else (0, 0, 0, 0)
    return (0, 0, 0, 0)
rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(96)) for y in range(64))
def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
(folder / "tiles.png").write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 96, 64, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
lines = []
for joined in range(16):
    tile = f"{joined % 4}:{joined // 4}/0"
    lines += [f"{tile} = 0", f"{tile}/terrain_set = 0", f"{tile}/terrain = 0"]
    lines += [f"{tile}/terrains_peering_bit/{side}_side = 0" for bit, side in ((1, "right"), (2, "bottom"), (4, "left"), (8, "top")) if joined & bit]
(folder / "sol.tres").write_text("""[gd_resource type="TileSet" format=3 uid="uid://c8tilesetsol1"]

[ext_resource type="Texture2D" path="res://tileset/tiles.png" id="1_tiles"]

[sub_resource type="TileSetAtlasSource" id="TileSetAtlasSource_sol"]
texture = ExtResource("1_tiles")
""" + "\n".join(lines) + """

[resource]
terrain_set_0/mode = 2
terrain_set_0/terrain_0/name = "Herbe"
terrain_set_0/terrain_0/color = Color(0.37254903, 0.65882355, 0.2901961, 1)
sources/0 = SubResource("TileSetAtlasSource_sol")
""")
(folder / "first.tscn").write_text("""[gd_scene format=3]

[node name="Level" type="Node2D" unique_id=1]

[node name="Backdrop" type="Polygon2D" parent="." unique_id=3]
color = Color(0.16, 0.2, 0.27, 1)
polygon = PackedVector2Array(-16, -16, 304, -16, 304, 176, -16, 176)

[node name="Ground" type="TileMapLayer" parent="." unique_id=2]
""")
(folder / "level.tscn").write_text("""[gd_scene format=3]

[ext_resource type="TileSet" uid="uid://c8tilesetsol1" path="res://tileset/sol.tres" id="1_sol"]

[node name="Level" type="Node2D" unique_id=1]

[node name="Ground" type="TileMapLayer" parent="." unique_id=2]
tile_map_data = PackedByteArray(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
tile_set = ExtResource("1_sol")
""")
PY_TILESET
fi
if [ "$mode" = calls ]; then
  mkdir -p "$tmp/project/calls"
  python3 - "$tmp/project/calls" <<'PY_CALLS'
from pathlib import Path
import math, struct, sys, wave
folder = Path(sys.argv[1])
for name, seconds, pitch in (("bip", 0.3, 660), ("boum", 0.4, 110)):
    count = int(22050 * seconds)
    with wave.open(str(folder / f"{name}.wav"), "wb") as sound:
        sound.setnchannels(1)
        sound.setsampwidth(2)
        sound.setframerate(22050)
        sound.writeframes(b"".join(struct.pack("<h", int(9000 * math.sin(2 * math.pi * pitch * index / 22050) * (1 - index / count))) for index in range(count)))
(folder / "hero.gd").write_text("""extends Polygon2D

var calls := []

func _ready() -> void:
	calls.clear()

func hop(height: float, label := "saut") -> void:
	calls.append([height, label])
""")
(folder / "level.tscn").write_text("""[gd_scene format=3]

[ext_resource type="Script" path="res://calls/hero.gd" id="1_hero"]
[ext_resource type="AudioStream" path="res://calls/boum.wav" id="2_boum"]

[sub_resource type="Animation" id="Animation_intro"]
resource_name = "intro"
length = 2.0
step = 0.05
tracks/0/type = "value"
tracks/0/imported = false
tracks/0/enabled = true
tracks/0/path = NodePath("Hero:position")
tracks/0/interp = 1
tracks/0/loop_wrap = true
tracks/0/keys = {
"times": PackedFloat32Array(0, 1, 2),
"transitions": PackedFloat32Array(1, 1, 1),
"update": 0,
"values": [Vector2(0, 0), Vector2(120, -60), Vector2(240, 0)]
}
tracks/1/type = "audio"
tracks/1/imported = false
tracks/1/enabled = true
tracks/1/path = NodePath("Pas")
tracks/1/interp = 1
tracks/1/loop_wrap = true
tracks/1/keys = {
"clips": [{
"end_offset": 0.0,
"start_offset": 0.0,
"stream": ExtResource("2_boum")
}],
"times": PackedFloat32Array(1)
}
tracks/1/use_blend = true

[sub_resource type="AnimationLibrary" id="AnimationLibrary_intro"]
_data = {
&"intro": SubResource("Animation_intro")
}

[node name="Level" type="Node2D" unique_id=1]

[node name="Hero" type="Polygon2D" parent="." unique_id=2]
color = Color(0.95, 0.62, 0.25, 1)
polygon = PackedVector2Array(-20, -40, 20, -40, 28, 0, -28, 0)
script = ExtResource("1_hero")

[node name="Pas" type="AudioStreamPlayer" parent="." unique_id=3]

[node name="Voix" type="AudioStreamPlayer" parent="." unique_id=4]

[node name="Anim" type="AnimationPlayer" parent="." unique_id=5]
libraries/ = SubResource("AnimationLibrary_intro")
""")
PY_CALLS
fi
if [ "$mode" = daylight ]; then
  mkdir -p "$tmp/project/daylight"
  cat > "$tmp/project/daylight/dusk.tscn" <<'TSCN_DUSK'
[gd_scene format=3]

[sub_resource type="BoxMesh" id="Floor"]
size = Vector3(10, 0.2, 10)

[sub_resource type="BoxMesh" id="Box"]

[node name="Dusk" type="Node3D" unique_id=1]

[node name="Floor" type="MeshInstance3D" parent="." unique_id=2]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -0.6, 0)
mesh = SubResource("Floor")

[node name="Box" type="MeshInstance3D" parent="." unique_id=3]
mesh = SubResource("Box")
TSCN_DUSK
fi
if [ "$mode" = handles ]; then
  mkdir -p "$tmp/project/handles"
  cat > "$tmp/project/handles/space.tscn" <<'TSCN_SPACE'
[gd_scene format=3]

[sub_resource type="BoxMesh" id="Floor"]
size = Vector3(10, 0.1, 6)

[sub_resource type="BoxShape3D" id="Box"]
size = Vector3(2, 2, 2)

[sub_resource type="CapsuleShape3D" id="Pill"]

[sub_resource type="Curve3D" id="Rail"]
_data = {
"points": PackedVector3Array(0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 0, 0, 0, 0, 0, 4, 0, 2),
"tilts": PackedFloat32Array(0, 0)
}
point_count = 2

[node name="Space" type="Node3D" unique_id=1]

[node name="Floor" type="MeshInstance3D" parent="." unique_id=2]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -1.5, 0)
mesh = SubResource("Floor")

[node name="Body" type="StaticBody3D" parent="." unique_id=3]

[node name="Box" type="CollisionShape3D" parent="Body" unique_id=4]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -3, 0, 0)
shape = SubResource("Box")

[node name="Pill" type="CollisionShape3D" parent="Body" unique_id=5]
shape = SubResource("Pill")

[node name="Wall" type="CollisionPolygon3D" parent="Body" unique_id=6]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, -2)
polygon = PackedVector2Array(-1, -1, 1, -1, 1, 1, -1, 1)

[node name="Rail" type="Path3D" parent="." unique_id=7]
curve = SubResource("Rail")
TSCN_SPACE
  cat > "$tmp/project/handles/flat.tscn" <<'TSCN_FLAT'
[gd_scene format=3]

[sub_resource type="RectangleShape2D" id="Box"]
size = Vector2(80, 60)

[node name="Flat" type="Node2D" unique_id=1]

[node name="Body" type="StaticBody2D" parent="." unique_id=2]

[node name="Box" type="CollisionShape2D" parent="Body" unique_id=3]
position = Vector2(60, 100)
shape = SubResource("Box")

[node name="Ray" type="RayCast2D" parent="Body" unique_id=4]
position = Vector2(0, -60)

[node name="Hull" type="CollisionPolygon2D" parent="Body" unique_id=5]
position = Vector2(-140, 20)
polygon = PackedVector2Array(0, 0, 120, 0, 120, 100, 0, 100)

[node name="Shade" type="LightOccluder2D" parent="." unique_id=6]
TSCN_FLAT
fi
if [ "$mode" = groups ]; then
  mkdir -p "$tmp/project/groups"
  cat > "$tmp/project/groups/lamp.tscn" <<'TSCN_LAMP'
[gd_scene format=3]

[node name="Lamp" type="Node3D" unique_id=1 groups=["lights"]]
TSCN_LAMP
  cat > "$tmp/project/groups/demo.tscn" <<'TSCN_GROUPS'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://groups/lamp.tscn" id="1_lamp"]

[sub_resource type="BoxMesh" id="BoxMesh_box"]

[node name="Demo" type="Node3D" unique_id=1]

[node name="Box" type="MeshInstance3D" parent="." unique_id=2]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -2, 0, 0)
mesh = SubResource("BoxMesh_box")

[node name="Tower" type="Node3D" parent="." unique_id=3 groups=["walls"]]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0, 0)

[node name="Wall" type="MeshInstance3D" parent="Tower" unique_id=4 groups=["walls"]]
mesh = SubResource("BoxMesh_box")

[node name="Lamp" parent="." unique_id=5 instance=ExtResource("1_lamp")]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -3, 0)
TSCN_GROUPS
  cp "$tmp/project/groups/demo.tscn" "$tmp/groups-before.tscn"
  cp "$tmp/project/project.godot" "$tmp/groups-before.godot"
fi
if [ "$mode" = layers ]; then
  mkdir -p "$tmp/project/layers"
  cat > "$tmp/project/layers/demo.tscn" <<'TSCN_LAYERS'
[gd_scene format=3]

[sub_resource type="BoxShape3D" id="BoxShape3D_wall"]

[sub_resource type="BoxMesh" id="BoxMesh_wall"]

[node name="Demo" type="Node3D" unique_id=1]

[node name="Wall" type="StaticBody3D" parent="." unique_id=2]

[node name="Shape" type="CollisionShape3D" parent="Wall" unique_id=3]
shape = SubResource("BoxShape3D_wall")

[node name="Box" type="MeshInstance3D" parent="." unique_id=4]
mesh = SubResource("BoxMesh_wall")
TSCN_LAYERS
  cp "$tmp/project/layers/demo.tscn" "$tmp/layers-before.tscn"
  cp "$tmp/project/project.godot" "$tmp/layers-before.godot"
fi
if [ "$mode" = sliders ]; then
  mkdir -p "$tmp/project/sliders"
  cat > "$tmp/project/sliders/tint.gdshader" <<'SHADER_SLIDERS'
shader_type spatial;
render_mode unshaded;
uniform vec4 tint : source_color = vec4(1.0, 0.0, 0.0, 1.0);
uniform float strength : hint_range(0.0, 2.0, 0.1) = 1.0;
uniform vec4 weights = vec4(1.0);

void fragment() {
	ALBEDO = tint.rgb * strength * weights.x;
}
SHADER_SLIDERS
  cat > "$tmp/project/sliders/values.gd" <<'GD_SLIDERS'
extends Node3D

@export_range(0, 10) var count := 3
@export var tags: Array[String] = ["one"]
@export_range(-180, 180, 0.1, "radians_as_degrees") var angle := 0.0
GD_SLIDERS
  cat > "$tmp/project/sliders/demo.tscn" <<'TSCN_SLIDERS'
[gd_scene format=3]

[ext_resource type="Shader" path="res://sliders/tint.gdshader" id="1_tint"]
[ext_resource type="Script" path="res://sliders/values.gd" id="2_values"]

[sub_resource type="ShaderMaterial" id="ShaderMaterial_tint"]
render_priority = 0
shader = ExtResource("1_tint")
shader_parameter/tint = Color(1, 0, 0, 1)
shader_parameter/strength = 1.0
shader_parameter/weights = Vector4(1, 1, 1, 1)

[sub_resource type="BoxMesh" id="BoxMesh_box"]

[sub_resource type="Gradient" id="Gradient_ramp"]
interpolation_mode = 1
colors = PackedColorArray(1, 0, 0, 1, 0, 0, 1, 1)

[sub_resource type="GradientTexture1D" id="GradientTexture1D_ramp"]
gradient = SubResource("Gradient_ramp")

[sub_resource type="StandardMaterial3D" id="StandardMaterial3D_ramp"]
shading_mode = 0
albedo_texture = SubResource("GradientTexture1D_ramp")

[sub_resource type="Animation" id="Animation_turn"]
resource_name = "turn"
tracks/0/type = "value"
tracks/0/imported = false
tracks/0/enabled = true
tracks/0/path = NodePath("Box:rotation")
tracks/0/interp = 1
tracks/0/loop_wrap = true
tracks/0/keys = {
"times": PackedFloat32Array(0),
"transitions": PackedFloat32Array(1),
"update": 0,
"values": [Vector3(0, 1.5707964, 0)]
}

[sub_resource type="AnimationLibrary" id="AnimationLibrary_turn"]
_data = {
&"turn": SubResource("Animation_turn")
}

[node name="Demo" type="Node3D" unique_id=1]

[node name="Box" type="MeshInstance3D" parent="." unique_id=2]
material_override = SubResource("ShaderMaterial_tint")
mesh = SubResource("BoxMesh_box")

[node name="Ramp" type="MeshInstance3D" parent="." unique_id=3]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 2, 0, 0)
material_override = SubResource("StandardMaterial3D_ramp")
mesh = SubResource("BoxMesh_box")

[node name="Script" type="Node3D" parent="." unique_id=4]
script = ExtResource("2_values")
count = 5
tags = Array[String](["one", "two"])

[node name="Player" type="AnimationPlayer" parent="." unique_id=5]
libraries = {
&"": SubResource("AnimationLibrary_turn")
}
TSCN_SLIDERS
  cp "$tmp/project/sliders/demo.tscn" "$tmp/sliders-before.tscn"
fi
if [ "$mode" = shader ] || [ "$mode" = shader-editor ]; then
  sed -i '' '/^\[display\]$/a\
window/size/no_focus=true
' "$tmp/project/project.godot"
  mkdir -p "$tmp/project/shader"
  cat > "$tmp/project/shader/tint.gdshader" <<'SHADER_TINT'
shader_type spatial;
render_mode unshaded;

void fragment() {
	ALBEDO = vec3(1.0, 0.0, 0.0);
	if (SCREEN_UV.y < 0.48) { ALBEDO = vec3(0.0, 1.0, 0.0); }
}
SHADER_TINT
  cat > "$tmp/project/shader/demo.tscn" <<'TSCN_SHADER'
[gd_scene format=3]

[ext_resource type="Shader" path="res://shader/tint.gdshader" id="1_tint"]

[sub_resource type="ShaderMaterial" id="ShaderMaterial_tint"]
render_priority = 0
shader = ExtResource("1_tint")

[sub_resource type="BoxMesh" id="BoxMesh_box"]

[node name="Demo" type="Node3D" unique_id=1]

[node name="Box" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("BoxMesh_box")
material_override = SubResource("ShaderMaterial_tint")
TSCN_SHADER
  cp "$tmp/project/shader/tint.gdshader" "$tmp/tint-before.gdshader"
  cp "$tmp/project/shader/demo.tscn" "$tmp/demo-before.tscn"
fi
if [ "$mode" = debugger ]; then
  mkdir -p "$tmp/project/debugger"
  # The game opens behind the other windows and never takes the keyboard.
  python3 - "$tmp/project/project.godot" <<'PY_DEBUGGER'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text().replace('run/main_scene="res://game.tscn"', 'run/main_scene="res://debugger/main.tscn"')
assert 'run/main_scene="res://debugger/main.tscn"' in text and text.count('[display]\n') == 1
path.write_text(text.replace('[display]\n', '[display]\n\nwindow/size/no_focus=true\nwindow/size/window_width_override=320\nwindow/size/window_height_override=180\n'))
PY_DEBUGGER
  cat > "$tmp/project/debugger/player.gd" <<'GD_DEBUGGER'
extends Node3D

var health := 3
var bag := {"coins": 2}


func _ready() -> void:
	var start := Vector2(1, 2)
	var total := add(health, 4)
	print("DEBUGGER TOTAL ", total, " ", start)


func add(a: int, b: int) -> int:
	var sum := a + b
	return sum


func _process(_delta: float) -> void:
	tick()


func tick() -> void:
	health += 1
GD_DEBUGGER
  cp "$tmp/project/debugger/player.gd" "$tmp/player-before.gd"
  cat > "$tmp/project/debugger/main.tscn" <<'TSCN_DEBUGGER'
[gd_scene format=3]

[ext_resource type="Script" path="res://debugger/player.gd" id="1_script"]

[sub_resource type="BoxMesh" id="BoxMesh_player"]

[node name="Main" type="Node3D" unique_id=1]

[node name="Player" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("BoxMesh_player")
script = ExtResource("1_script")
TSCN_DEBUGGER
  cp "$tmp/project/debugger/main.tscn" "$tmp/main-before.tscn"
fi
if [ "$mode" = launch ]; then
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/project/launch" "$tmp/project/test"
  python3 - "$tmp/project/project.godot" <<'PY_LAUNCH'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text().replace('run/main_scene="res://game.tscn"', 'run/main_scene="res://launch/game.tscn"')
assert 'run/main_scene="res://launch/game.tscn"' in text
path.write_text(text)
PY_LAUNCH
  cat > "$tmp/project/launch/probe.gd" <<'GD_LAUNCH'
extends Node3D
signal launched

func _ready() -> void:
	if get_parent().scene_file_path.ends_with("game.tscn"):
		print("LAUNCH PROJECT READY")
	else:
		launched.emit()

func report_launch() -> void:
	print("LAUNCH SCENE SIGNAL")
	get_tree().quit()
GD_LAUNCH
  cat > "$tmp/project/launch/game.tscn" <<'TSCN_LAUNCH'
[gd_scene format=3]

[ext_resource type="Script" path="res://launch/probe.gd" id="1_script"]

[sub_resource type="BoxMesh" id="BoxMesh_probe"]

[node name="Launch" type="Node3D" unique_id=1]

[node name="Probe" type="MeshInstance3D" parent="." unique_id=2]
mesh = SubResource("BoxMesh_probe")
script = ExtResource("1_script")
TSCN_LAUNCH
  cp "$tmp/project/launch/game.tscn" "$tmp/project/launch/current.tscn"
  cat > "$tmp/project/test/test_launch.gd" <<'GD_TEST'
extends GdTest

func test_launch_probe() -> void:
	assert_eq(2 + 2, 4)
GD_TEST
  GDSUITE_BIN=${GDSUITE_BIN:-$(command -v gdsuite || printf '%s/.cargo/bin/gdsuite' "$HOME")}
  export GDSUITE_BIN
  "$GDSUITE_BIN" init --project-root "$tmp/project" --godot-exe "$godot" > "$tmp/init.log" 2>&1 || { cat "$tmp/init.log"; exit 1; }
fi
if [ "$mode" = signals ]; then
  cat > "$tmp/project/stage/workbench_signal.gd" <<'GD_SIGNAL'
extends MeshInstance3D
signal changed_value(value: int)
func existing(_value: int) -> void:
	pass
GD_SIGNAL
  python3 - "$tmp/project/stage/stage.tscn" <<'PY_SIGNAL'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
at = text.index('[ext_resource ')
text = text[:at] + '[ext_resource type="Script" path="res://stage/workbench_signal.gd" id="999_signal"]\n' + text[at:]
node = text.index('[node name="ExtraFloor1"')
end = text.index('\n\n', node)
path.write_text(text[:end] + '\nscript = ExtResource("999_signal")' + text[end:])
PY_SIGNAL
fi
if [ "$mode" = instances ]; then
  python3 - "$tmp/project/stage/stage.tscn" <<'PY_FIXTURE'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
at = text.index('[node name="ExtraFloor2"')
fixture = (
    '[node name="Coin" type="Node3D" parent="ExtraFloor1" unique_id=12301]\n\n'
    '[node name="Leaf" type="Node3D" parent="ExtraFloor1/Coin" unique_id=12302]\n\n'
)
path.write_text(text[:at] + fixture + text[at:])
PY_FIXTURE
  cat > "$tmp/project/cycle_inner.tscn" <<'CYCLE_INNER'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://stage/stage.tscn" id="1_stage"]

[node name="CycleInner" instance=ExtResource("1_stage")]
CYCLE_INNER
  cat > "$tmp/project/cycle_outer.tscn" <<'CYCLE_OUTER'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://cycle_inner.tscn" id="1_inner"]

[node name="CycleOuter" instance=ExtResource("1_inner")]
CYCLE_OUTER
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = inherited ]; then
  cat > "$tmp/project/$scene" <<'INHERITED_FIXTURE'
[gd_scene format=3 uid="uid://b1qq7m4aqxh26"]

[ext_resource type="PackedScene" uid="uid://dx000heks00a4" path="res://coin/coin.tscn" id="1_coin"]

[node name="Coin" unique_id=1951153673 instance=ExtResource("1_coin")]

[node name="Local" type="Marker3D" parent="Circle" parent_id_path=PackedInt32Array(563892935) index="0" unique_id=1179330701]
INHERITED_FIXTURE
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = optics ]; then
  cat >> "$tmp/project/stage/stage.tscn" <<'OPTICS_FIXTURE'

[node name="OpticsLight" type="OmniLight3D" parent="."]
light_color = Color(1, 1, 1, 0.5)
light_energy = 1.0 # preserve this comment
omni_range = 5.0

[node name="OpticsCamera" type="Camera3D" parent="."]
OPTICS_FIXTURE
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = views ] || [ "$mode" = grid ]; then
  # A camera of the scene, high above the stage and looking down at it.
  cat >> "$tmp/project/stage/stage.tscn" <<'VIEWS_FIXTURE'

[node name="ViewsCamera" type="Camera3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 0, 1, 0, -1, 0, 19, 20, 17)
fov = 50.0
VIEWS_FIXTURE
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = assets ]; then
  # One material that ExtraFloor1 and ExtraFloor2 share, as Godot writes it.
  python3 - "$tmp/project/stage/stage.tscn" <<'PY_SHARED'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
first = text.index("[node ")
text = text[:first] + '[sub_resource type="StandardMaterial3D" id="StandardMaterial3D_shared"]\nalbedo_color = Color(0, 1, 0, 1)\n\n' + text[first:]
for name in ("ExtraFloor1", "ExtraFloor2"):
    start = text.index(f'[node name="{name}"')
    # material_overlay comes before mesh in Godot's order.
    at = text.index("\nmesh = ", start) + 1
    text = text[:at] + 'material_overlay = SubResource("StandardMaterial3D_shared")\n' + text[at:]
# ExtraFloor1 also gets a material override from a file during the test. With a
# surface override as well, Godot 4.8 reports freed materials when the preview
# frees the old scene (godotengine/godot#85817), unless the preview empties them.
anchor = 'skeleton = NodePath("../GridMap")\n'
start = text.index('[node name="ExtraFloor1"')
at = text.index(anchor, start) + len(anchor)
text = text[:at] + 'surface_material_override/0 = SubResource("StandardMaterial3D_shared")\n' + text[at:]
path.write_text(text)
PY_SHARED
fi
if [ "$mode" = editable ]; then
  # A coin instanced in the stage, as Godot writes it, whose children the test makes editable.
  python3 - "$tmp/project/stage/stage.tscn" "$tmp/project/coin/coin.tscn" <<'PY_COIN'
from pathlib import Path
import re, sys
path = Path(sys.argv[1])
text = path.read_text()
uid = re.search(r'uid="([^"]+)"', Path(sys.argv[2]).read_text().splitlines()[0]).group(1)
last = text.rindex("[ext_resource ")
at = text.index("\n", last) + 1
text = text[:at] + f'[ext_resource type="PackedScene" uid="{uid}" path="res://coin/coin.tscn" id="9_coin"]\n' + text[at:]
text = text.rstrip("\n") + '\n\n[node name="Coin" parent="." unique_id=1951153673 instance=ExtResource("9_coin")]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 19, 2, -8)\n'
path.write_text(text)
PY_COIN
fi
if [ "$mode" = level ] || [ "$mode" = assets ] || [ "$mode" = editable ]; then
  # The untouched scene, which Godot resaves too, to tell its own rewrites from ours.
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = properties ] || [ "$mode" = collections ]; then
  # A script with exported variables on ExtraFloor1, as a level designer would write it.
  cat > "$tmp/project/stage/workbench_exports.gd" <<'EXPORTS_FIXTURE'
extends MeshInstance3D

enum Mood { CALM, ANGRY }

@export var speed := 2.0
@export var mood := Mood.CALM
@export_group("Cible")
@export var target: NodePath
@export_group("Parcours")
@export var waypoints: Array[Vector3] = []
@export var tags := PackedStringArray(["sol"])
@export var cible: Node3D
@export var stats: Dictionary[String, int] = {}
@export var gardes: Array[Node3D] = []
@export var grille: Array = [[1, 2]]
@export var points: Dictionary[Vector2i, String] = {}
EXPORTS_FIXTURE
  python3 - "$tmp/project/stage/stage.tscn" <<'PY_EXPORTS'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
resource = '[ext_resource type="Script" path="res://stage/workbench_exports.gd" id="9_exports"]\n'
first = text.index("[ext_resource")
text = text[:first] + resource + text[first:]
anchor = 'skeleton = NodePath("../GridMap")\n'
start = text.index('[node name="ExtraFloor1"')
at = text.index(anchor, start) + len(anchor)
# Godot always writes a packed array a script fills in itself, as it cannot tell it from its default.
text = text[:at] + 'script = ExtResource("9_exports")\ntags = PackedStringArray("sol")\n' + text[at:]
path.write_text(text)
PY_EXPORTS
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = duplicate ] || [ "$mode" = rename ] || [ "$mode" = delete ]; then
  cat > "$tmp/project/stage/duplicate_fixture.tscn" <<'INSTANCE_FIXTURE'
[gd_scene format=3]

[node name="Fixture" type="Node3D"]

[node name="Limb" type="Marker3D" parent="."]
position = Vector3(1, 2, 3)

[node name="Unchanged" type="Marker3D" parent="."]
INSTANCE_FIXTURE
  python3 - "$tmp/project/stage/stage.tscn" "$mode" <<'PY_DUPLICATE'
from pathlib import Path
import sys
path = Path(sys.argv[1])
scene = path.read_text()
index = scene.index("[ext_resource")
scene = scene[:index] + '[ext_resource type="PackedScene" path="duplicate_fixture.tscn" id="dup_fixture"]\n' + scene[index:]
scene += '''
[node name="DupProbe" type="Marker3D" parent="ExtraFloor1" unique_id=12304]
position = Vector3(0, 0.5, 0)
metadata/peer = NodePath("../../ExtraFloor2")
metadata/instance_peer = NodePath("../../ExtraFloor2/DupInstance/Unchanged")

[node name="DupInstance" parent="ExtraFloor2" instance=ExtResource("dup_fixture") unique_id=12305]

[node name="Limb" parent="ExtraFloor2/DupInstance" index="0"]
position = Vector3(0, 1, 0)

[editable path="ExtraFloor2/DupInstance"]
'''
if sys.argv[2] in ("rename", "delete"):
    scene = scene.replace('[node name="GridMap"', 'metadata/first_floor = NodePath("ExtraFloor1/DupProbe")\n\n[node name="GridMap"', 1)
if sys.argv[2] == "delete":
    scene = scene.replace('[editable path="ExtraFloor2/DupInstance"]',
        '[connection signal="tree_entered" from="ExtraFloor1/DupProbe" to="Label3D" method="show"]\n\n[editable path="ExtraFloor2/DupInstance"]')
path.write_text(scene)
PY_DUPLICATE
  rsync -a "$tmp/project/" "$tmp/reference/"
  source_project="$tmp/reference"
fi
if [ "$mode" = global ] || [ "$mode" = planes ] || [ "$mode" = global-planes ]; then
  # The fixture starts rotated so local and global axes produce different edits.
  python3 - "$tmp/project/stage/stage.tscn" "$mode" <<'PY_FIXTURE'
from pathlib import Path
import sys
path = Path(sys.argv[1])
scene = path.read_bytes()
row = b"transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 19, -3, 17)"
assert scene.count(row) == 1
basis = (b"0.8660254, -0.5, 0, 0.5, 0.8660254, 0, 0, 0, 1" if sys.argv[2] == "global"
         else b"0.9659258, -0.258819, 0, 0.258819, 0.9659258, 0, 0, 0, 1")
path.write_bytes(scene.replace(row, b"transform = Transform3D(" + basis + b", 19, -3, 17)"))
PY_FIXTURE
fi
if [ "$mode" = tabs ]; then
  # The last session had the coin open next to the stage: it comes back as a tab.
  WORKBENCH_SESSION="$tmp/sessions.json"
  export WORKBENCH_SESSION
  project_path=$(CDPATH= cd -- "$tmp/project" && pwd -P)
  python3 - "$WORKBENCH_SESSION" "$project_path" <<'PY_SESSION'
import json, sys
json.dump({"projects": {"/elsewhere": {"tabs": ["main.tscn"], "active": "main.tscn"},
    sys.argv[2]: {"tabs": ["coin/coin.tscn", "stage/stage.tscn"], "active": "coin/coin.tscn"}}}, open(sys.argv[1], "w"))
PY_SESSION
fi
# The profiles test reads the window's pixels, which only the test build can render.
if [ "$mode" = profiles ] && [ -z "${WORKBENCH_DEMO_DIR:-}" ]; then
  WORKBENCH_DEMO_DIR="$tmp/demo"
  export WORKBENCH_DEMO_DIR
  mkdir -p "$WORKBENCH_DEMO_DIR"
fi
# Without a window, or to record: the test build, which open.sh runs only when asked.
test_build=
[ -z "${WORKBENCH_HEADLESS:-}${WORKBENCH_DEMO_DIR:-}" ] || test_build=--test
# These start in Godot's interface; the other tests start in the Workbench one.
case "$mode" in profiles|interface|grid|magnet|perspective|layers|groups|handles|daylight|shader-editor|script-editor|canvas-edit|resize|follow|file-places|placing|audio) export WORKBENCH_INTERFACE=godot ;; esac
if [ "$mode" = start ]; then
  [ "${WORKBENCH_STEP:-}" = prebuilt ] || WORKBENCH_STEP=build "$tests/../open.sh" $test_build "$tmp/project" "$scene" > "$log" 2>&1 || { cat "$log"; exit 1; }
  # A home of its own: the test never lists nor shows the user's projects.
  GODOT_APP=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
  HOME="$tmp/home" APPDATA="$tmp/home/AppData/Roaming" LOCALAPPDATA="$tmp/home/AppData/Local" WORKBENCH_STEP=prebuilt WORKBENCH_START_VERIFY=1 WORKBENCH_SESSION="$tmp/sessions.json"
  export GODOT_APP HOME APPDATA LOCALAPPDATA WORKBENCH_STEP WORKBENCH_START_VERIFY WORKBENCH_SESSION
  games="$HOME/Jeux"
  mkdir -p "$games/vide" "$HOME/$godot_data"
  mv "$tmp/project" "$games/platformer"
  sed -i '' 's/^config\/name=.*/config\/name="Platformer 3D"/' "$games/platformer/project.godot"
  printf 'config_version=5\n\n[application]\n\nconfig/name="Prototype vide"\nconfig/features=PackedStringArray("4.6")\n' > "$games/vide/project.godot"
  printf '[%s]\n\nfavorite=false\n\n[%s]\n\nfavorite=false\n' "$games/vide" "$games/disparu" > "$HOME/$godot_data/projects.cfg"
  printf '{"projects": {"%s": {"tabs": ["stage/stage.tscn"], "active": "stage/stage.tscn"}}, "opened": {"%s": 4102444800}}\n' "$games/platformer" "$games/platformer" > "$WORKBENCH_SESSION"
  "$tests/../open.sh" $test_build > "$log" 2>&1 || { cat "$log"; exit 1; }
  cat "$log"
  for step in LIST CREATE; do
    grep -q "^START $step PASS" "$log" || { echo "missing START $step PASS"; exit 1; }
  done
  if grep '^DEMO ' "$log" > /dev/null; then passed; fi
  game="$games/mon-jeu-d-ete"
  # The project alone opens on its main scene, and the editor's menu opens the window again.
  unset WORKBENCH_SESSION
  "$tests/../open.sh" $test_build "$game" "" "$target" > "$tmp/again.log" 2>&1 || { cat "$tmp/again.log"; exit 1; }
  for _ in $(seq 100); do
    grep -q '^START MENU PASS' "$tmp/again.log" && break
    sleep 0.1
  done
  for step in OPENED MENU; do
    grep "^START $step PASS" "$tmp/again.log" || { cat "$tmp/again.log"; echo "missing START $step PASS"; exit 1; }
  done
  grep -h 'ERROR' "$log" "$tmp/again.log" "$HOME/$workbench_logs/"*.log && { echo "Godot reported errors"; exit 1; }
  grep -q '^START OPENED PASS' "$HOME/$workbench_logs/"*.log || { echo "the window did not open the new project"; exit 1; }
  godot="$GODOT_APP/Contents/MacOS/Godot"
  cp -R "$game" "$tmp/before"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$game" --import > "$tmp/import.log" 2>&1 || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$game" --script "$tests/reopen_start.gd" -- "$tmp/godot" > "$tmp/start.log" 2>&1 || { cat "$tmp/start.log"; exit 1; }
  grep '^START GODOT PASS' "$tmp/start.log" || { cat "$tmp/start.log"; exit 1; }
  if grep 'ERROR' "$tmp/import.log" "$tmp/start.log"; then exit 1; fi
  # Godot writes both files again without a difference.
  cmp "$tmp/before/project.godot" "$tmp/godot.godot"
  cmp "$tmp/before/main.tscn" "$game/main.tscn"
  test "$(cat "$game/.gitignore")" = "$(printf '# Godot 4+ specific ignores\n.godot/\n/android/')"
  passed
fi
case "$mode" in external|scripts|daily|classes) cp -R "$tmp/project" "$tmp/$mode-before" ;; esac
if [ "$mode" = crash ]; then
  # Never the user's own copies.
  WORKBENCH_RECOVERY="$tmp/recovery"
  export WORKBENCH_RECOVERY
  cp -R "$tmp/project" "$tmp/crash-before"
  if "$tests/../open.sh" $test_build "$tmp/project" "$scene" "$target" > "$log" 2>&1; then cat "$log"; echo "the editor did not stop"; exit 1; fi
  cat "$log"
  for step in "RESTART PASS" "BANNER PASS" "FROZEN PASS" KILL; do
    grep -q "^CRASH $step" "$log" || { echo "missing CRASH $step"; exit 1; }
  done
  diff -r -x .godot "$tmp/crash-before" "$tmp/project" || { echo "a crash changed the project"; exit 1; }
  test "$(ls "$WORKBENCH_RECOVERY"/*.json | wc -l)" -eq 1
  mv "$log" "$tmp/crash.log"
fi
if [ "$mode" = files ]; then
  # Never the user's own trash.
  mkdir "$tmp/trash"
  WORKBENCH_TRASH="$tmp/trash"
  export WORKBENCH_TRASH
  cp -R "$tmp/project" "$tmp/files-before"
fi
if [ "$mode" = import ]; then
  mkdir "$tmp/project/import"
  printf 'not a picture' > "$tmp/project/import/casse.png"
  cp -R "$tmp/project" "$tmp/import-before"
fi
if [ "$mode" = model ]; then
  mkdir "$tmp/project/model"
  cat > "$tmp/project/model/level.tscn" <<'TSCN_MODEL'
[gd_scene format=3]

[ext_resource type="PackedScene" path="res://enemy/enemy.glb" id="1_enemy"]

[sub_resource type="BoxMesh" id="BoxMesh_floor"]
size = Vector3(4, 0.2, 4)

[node name="Level" type="Node3D" unique_id=1]

[node name="Floor" type="MeshInstance3D" parent="." unique_id=2]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -0.6, 0)
mesh = SubResource("BoxMesh_floor")

[node name="Enemy" parent="." unique_id=3 instance=ExtResource("1_enemy")]

[node name="Light" type="DirectionalLight3D" parent="." unique_id=4]
transform = Transform3D(0.707, -0.5, 0.5, 0, 0.707, 0.707, -0.707, -0.5, 0.5, 0, 4, 0)
TSCN_MODEL
  cp -R "$tmp/project" "$tmp/model-before"
fi
if [ "$mode" = export ]; then
  [ "${WORKBENCH_STEP:-}" = prebuilt ] || WORKBENCH_STEP=build "$tests/../open.sh" $test_build "$tmp/project" stage/stage.tscn > "$log" 2>&1 || { cat "$log"; exit 1; }
  # A home of its own: the templates of the test never go among the user's.
  GODOT_APP=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
  HOME="$tmp/home" APPDATA="$tmp/home/AppData/Roaming" LOCALAPPDATA="$tmp/home/AppData/Local" WORKBENCH_STEP=prebuilt WORKBENCH_EXPORT_FILES="$tmp/fichiers"
  export GODOT_APP HOME APPDATA LOCALAPPDATA WORKBENCH_STEP WORKBENCH_EXPORT_FILES
  mkdir -p "$HOME" "$tmp/fichiers" "$tmp/project/export"
  # Godot copies a template without running it: the head of a program for x86_64 does.
  python3 - "$tmp/fichiers" "$tmp/project/project.godot" <<'PY_EXPORT'
from pathlib import Path
import sys, zipfile
folder, project = map(Path, sys.argv[1:])
for name, version in ("modeles", "4.8.stable"), ("autres", "4.7.stable"):
    with zipfile.ZipFile(folder / f"{name}.tpz", "w") as file:
        file.writestr("templates/version.txt", version + "\n")
        for mode in "release", "debug":
            file.writestr(f"templates/linux_{mode}.x86_64", b"\x7fELF\2\1\1" + bytes(9) + b"\2\0\x3e\0" + bytes(44) + f"Linux {mode}".encode())
text = project.read_text().replace('run/main_scene="res://game.tscn"', 'run/main_scene="res://export/main.tscn"')
assert 'run/main_scene="res://export/main.tscn"' in text
project.write_text(text)
PY_EXPORT
  cat > "$tmp/project/export/main.gd" <<'GD_EXPORT'
extends Control

func _ready() -> void:
	print("EXPORTED GAME ", $Label.text, " ", FileAccess.file_exists("res://stage/stage.tscn.remap"))
	get_tree().quit()
GD_EXPORT
  cat > "$tmp/project/export/main.tscn" <<'TSCN_EXPORT'
[gd_scene format=3]

[ext_resource type="Script" path="res://export/main.gd" id="1_script"]

[node name="Main" type="Control" unique_id=1]
layout_mode = 3
anchors_preset = 0
script = ExtResource("1_script")

[node name="Label" type="Label" parent="." unique_id=2]
layout_mode = 0
offset_right = 40.0
offset_bottom = 23.0
text = "Bonjour"
TSCN_EXPORT
  # Godot opened the project before: what its version writes in the old files is not the export's.
  godot="$GODOT_APP/Contents/MacOS/Godot"
  rsync -a "$tmp/project/" "$tmp/started/"
  import_project "$tmp/first.log" || { cat "$tmp/first.log"; exit 1; }
  cp -R "$tmp/project" "$tmp/export-before"
fi
[ -d "$tmp/started" ] || rsync -a "$tmp/project/" "$tmp/started/"
open="$tests/../open.sh"
if [ "$mode" = late ]; then
  # The delay is only in this copy of what opens the editor, never in the editor.
  editor=$(CDPATH= cd -- "$tests/.." && pwd)
  [ "${WORKBENCH_STEP:-}" = prebuilt ] || WORKBENCH_STEP=build "$open" $test_build "$tmp/project" "$scene" > "$log" 2>&1 || { cat "$log"; exit 1; }
  WORKBENCH_STEP=prebuilt WORKBENCH_CACHE=${WORKBENCH_CACHE:-"$editor/.build"}
  export WORKBENCH_STEP WORKBENCH_CACHE
  mkdir "$tmp/editor"
  cp -R "$editor/open.sh" "$editor/preview" "$editor/tools" "$tmp/editor/"
  python3 "$tests/late_answers.py" "$tmp/editor/preview/engine.gd"
  cp -R "$tmp/project" "$tmp/late-before"
  open="$tmp/editor/open.sh"
fi
mark prepared
"$open" $test_build "$tmp/project" "$scene" "$target" > "$log" 2>&1 || {
  cat "$log"
  exit 1
}
mark closed
cat "$log"
if [ "$mode" = import ]; then
  # Godot says it once for the broken picture.
  if grep -v 'ERROR: Failed loading resource: res://import/casse.png' "$log" | grep -A4 "^ERROR\|^SCRIPT ERROR"; then echo "Godot reported errors"; exit 1; fi
  for step in TEXTURE "SOUND AND MODEL" FILES; do
    grep -q "^IMPORT $step PASS" "$log" || { echo "missing IMPORT $step PASS"; exit 1; }
  done
  python3 - "$tmp/import-before" "$tmp/project" <<'PY_IMPORT'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
expected = ["coin/sound_coin.wav.import", "enemy/enemy.glb.import", "import/nouveau.webp", "import/nouveau.webp.import", "stage/tiles_albedo.webp.import"]
if changed != expected:
    sys.exit(f"other files changed: {changed}")
PY_IMPORT
  rm "$tmp/project/import/casse.png"
  cp -R "$tmp/project" "$tmp/import-after"
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" scratch || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_import.gd" > "$tmp/reimport.log" 2>&1 || { cat "$tmp/reimport.log"; exit 1; }
  grep '^IMPORT GODOT PASS' "$tmp/reimport.log" || { cat "$tmp/reimport.log"; exit 1; }
  if grep 'ERROR' "$tmp/import.log" "$tmp/reimport.log"; then exit 1; fi
  # Godot has nothing to write again in the files Workbench wrote.
  for file in coin/sound_coin.wav enemy/enemy.glb import/nouveau.webp stage/tiles_albedo.webp; do
    cmp "$tmp/import-after/$file.import" "$tmp/project/$file.import"
  done
  passed
fi
if [ "$mode" = model ]; then
  if grep -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in PARTS HISTORY FILES; do
    grep -q "^MODEL $step PASS" "$log" || { echo "missing MODEL $step PASS"; exit 1; }
  done
  python3 - "$tmp/model-before" "$tmp/project" <<'PY_MODEL'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
expected = ["enemy/RESET.res", "enemy/corps.res", "enemy/enemy.glb.import", "enemy/idle.res", "enemy/impact.res", "enemy/walk.res"]
if changed != expected:
    sys.exit(f"other files changed: {changed}")
PY_MODEL
  # A model whose names hold every ending Godot reads.
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  cp "$tests/../preview/import_model.gd" "$tmp/project/model/import_model.gd"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_model.gd" -- write > "$tmp/names.log" 2>&1 || { cat "$tmp/names.log"; exit 1; }
  cp "$tmp/project/enemy/enemy.glb.import" "$tmp/model.import"
  import_project "$tmp/import.log" scratch || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_model.gd" > "$tmp/model.log" 2>&1 || { cat "$tmp/model.log"; exit 1; }
  grep '^MODEL GODOT PASS' "$tmp/model.log" || { cat "$tmp/model.log"; exit 1; }
  if grep 'ERROR' "$tmp/import.log" "$tmp/model.log"; then exit 1; fi
  # Godot has nothing to write again in the settings.
  cmp "$tmp/model.import" "$tmp/project/enemy/enemy.glb.import"
  passed
fi
if [ "$mode" = canvas ]; then
  grep -q '^CANVAS PASS' "$log"
  sed 's/Vector2(80, 60)/Vector2(116, 70)/' "$tmp/world-before.tscn" | cmp - "$tmp/project/canvas/world.tscn"
  python3 - "$tmp/interface-before.tscn" "$tmp/project/canvas/interface.tscn" <<'PY_ANCHORS'
from pathlib import Path
import sys
before, after = (Path(path).read_text() for path in sys.argv[1:])
expected = before.replace('offset_left = 20.0', 'anchor_right = 0.5\nanchor_bottom = 0.5\noffset_left = 20.0').replace('offset_right = 180.0', 'offset_right = 80.0').replace('offset_bottom = 110.0', 'offset_bottom = 40.0').replace('Color(0, 0, 1, 1)', 'Color(0, 1, 0, 1)')
assert after == expected, after
PY_ANCHORS
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  for scene in world interface; do
    "$godot" --headless --path "$tmp/project" --quit-after 1 "res://canvas/$scene.tscn" > "$tmp/canvas-$scene.log" 2>&1 || { cat "$tmp/canvas-$scene.log"; exit 1; }
    if grep -q 'ERROR' "$tmp/canvas-$scene.log"; then cat "$tmp/canvas-$scene.log"; exit 1; fi
  done
  "$godot" --headless --path "$tmp/project" -s "$tests/reopen_canvas.gd" > "$tmp/canvas-anchors.log" 2>&1 || { cat "$tmp/canvas-anchors.log"; exit 1; }
  grep -q '^CANVAS GODOT PASS' "$tmp/canvas-anchors.log" || { cat "$tmp/canvas-anchors.log"; exit 1; }
  cat "$tmp/canvas-anchors.log"
  passed
fi
if [ "$mode" = previews ]; then
  for step in INSPECTOR FILES EDIT; do
    grep -q "^PREVIEWS $step PASS" "$log" || { echo "missing PREVIEWS $step PASS"; exit 1; }
  done
  cmp "$tmp/preview-before.tscn" "$tmp/project/preview/demo.tscn" || { echo "the scene should not change"; exit 1; }
  passed
fi
if [ "$mode" = new-resource ]; then
  for step in LIST MESH TEXTURE EXCLUDED SCRIPT; do
    grep -q "^NEW RESOURCE $step PASS" "$log" || { echo "missing NEW RESOURCE $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_new_resource.gd" -- "$tmp/resources-godot.tscn" > "$tmp/resources.log" 2>&1 || { cat "$tmp/resources.log"; exit 1; }
  grep '^NEW RESOURCE GODOT PASS' "$tmp/resources.log" || { cat "$tmp/resources.log"; exit 1; }
  python3 - "$tmp/project/resources/demo.tscn" "$tmp/resources-godot.tscn" <<'PY_RESOURCES'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves a scene elsewhere.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in Path(path).read_text().splitlines()] for path in sys.argv[1:])
if ours != godot:
    print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
    sys.exit(1)
print("NEW RESOURCE FILE PASS the scene is line for line what Godot writes")
PY_RESOURCES
  passed
fi
if [ "$mode" = materials ]; then
  for step in PARAMETERS SHADER "NEW SHADER" GRADIENT CURVE; do
    grep -q "^MATERIALS $step PASS" "$log" || { echo "missing MATERIALS $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_materials.gd" -- "$tmp/materials-godot.tscn" > "$tmp/materials.log" 2>&1 || { cat "$tmp/materials.log"; exit 1; }
  grep '^MATERIALS GODOT PASS' "$tmp/materials.log" || { cat "$tmp/materials.log"; exit 1; }
  python3 - "$tmp/project/materials/demo.tscn" "$tmp/materials-godot.tscn" <<'PY_MATERIALS'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves a scene elsewhere.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"')
ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in Path(path).read_text().splitlines()] for path in sys.argv[1:])
if ours != godot:
    print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
    sys.exit(1)
print("MATERIALS FILE PASS the scene is line for line what Godot writes")
PY_MATERIALS
  passed
fi
if [ "$mode" = cells ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in PAINT SHAPES PATTERN PICKER MESHES HISTORY; do
    grep -q "^CELLS $step PASS" "$log" || { echo "missing CELLS $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/cells"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_cells.gd" -- "$tmp/cells" > "$tmp/cells.log" 2>&1 || { cat "$tmp/cells.log"; exit 1; }
  grep '^CELLS GODOT PASS' "$tmp/cells.log" || { cat "$tmp/cells.log"; exit 1; }
  python3 - "$tmp/project/cells" "$tmp/cells" <<'PY_CELLS'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves a scene elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
for name in ("level.tscn", "blocks.tscn"):
    ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / name).read_text().splitlines()] for folder in sys.argv[1:])
    if ours != godot:
        print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
        sys.exit(1)
print("CELLS FILE PASS both scenes are line for line what Godot writes")
PY_CELLS
  passed
fi
if [ "$mode" = sprites ] || [ "$mode" = region ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  if grep "Setting autoplay" "$log"; then echo "Godot warned about autoplay"; exit 1; fi
  steps="SPRITES:SHEET SPRITES:PLAY SPRITES:FRAMES SPRITES:CLIPS SPRITES:FILE"
  [ "$mode" = sprites ] || steps="REGION:DRAW REGION:SLICES REGION:MARGINS REGION:ATLAS"
  for step in $steps; do
    grep -q "^${step%:*} ${step#*:} PASS" "$log" || { echo "missing $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/sprites"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_sprites.gd" -- "$tmp/sprites" "$mode" > "$tmp/sprites.log" 2>&1 || { cat "$tmp/sprites.log" "$tmp"/project/sprites/*.tscn; exit 1; }
  grep '^SPRITES GODOT PASS' "$tmp/sprites.log" || { cat "$tmp/sprites.log"; exit 1; }
  python3 - "$mode" "$tmp/project/sprites" "$tmp/sprites" <<'PY_SPRITES'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
# In place, it keeps the order of the images; elsewhere, it writes them as it meets them.
def images_first(lines):
    images = sorted(line for line in lines if line.startswith("[ext_resource"))
    return images + [line for line in lines if not line.startswith("[ext_resource")]
for name in ("parts.tscn",) if sys.argv[1] == "region" else ("level.tscn", "coin.tres"):
    ours, godot = (images_first([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / name).read_text().splitlines()]) for folder in sys.argv[2:])
    if ours != godot:
        print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
        sys.exit(1)
print("SPRITES FILE PASS the files are line for line what Godot writes")
PY_SPRITES
  passed
fi
if [ "$mode" = cells-edit ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in LINE MOVE PASTE RANDOM PATTERN; do
    grep -q "^CELLS-EDIT $step PASS" "$log" || { echo "missing CELLS-EDIT $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/cells"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_cells_edit.gd" -- "$tmp/cells" > "$tmp/cells.log" 2>&1 || { cat "$tmp/cells.log"; exit 1; }
  grep '^CELLS-EDIT GODOT PASS' "$tmp/cells.log" || { cat "$tmp/cells.log"; exit 1; }
  python3 - "$tmp/project/cells/layers.tscn" "$tmp/cells/layers.tscn" <<'PY_CELLS'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves a scene elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in Path(file).read_text().splitlines()] for file in sys.argv[1:])
if ours != godot:
    print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
    sys.exit(1)
print("CELLS-EDIT FILE PASS the scene is line for line what Godot writes")
PY_CELLS
  passed
fi
if [ "$mode" = particles ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in AREA MASK PAUSE CONVERT FILE; do
    grep -q "^PARTICLES $step PASS" "$log" || { echo "missing PARTICLES $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/particles"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_particles.gd" -- "$tmp/particles" > "$tmp/particles.log" 2>&1 || { cat "$tmp/particles.log"; exit 1; }
  grep '^PARTICLES GODOT PASS' "$tmp/particles.log" || { cat "$tmp/particles.log"; exit 1; }
  python3 - "$tmp/project/particles" "$tmp/particles" <<'PY_PARTICLES'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
for name in ("night.tscn", "coal.tres"):
    ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / name).read_text().splitlines()] for folder in sys.argv[1:])
    if ours != godot:
        print("\n".join(line[:200] for line in difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
        sys.exit(1)
print("PARTICLES FILE PASS the scene and the material are line for line what Godot writes")
PY_PARTICLES
  passed
fi
if [ "$mode" = tree ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in RENAME TYPE BRANCH UNIQUE ROOT; do
    grep -q "^TREE $step PASS" "$log" || { echo "missing TREE $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/tree"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_tree.gd" -- "$tmp/tree" > "$tmp/tree.log" 2>&1 || { cat "$tmp/tree.log" "$tmp/project/tree/street.tscn"; exit 1; }
  grep '^TREE GODOT PASS' "$tmp/tree.log" || { cat "$tmp/tree.log"; exit 1; }
  python3 - "$tmp/project/tree" "$tmp/tree" <<'PY_TREE'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
for name in ("street.tscn", "car.tscn"):
    ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / name).read_text().splitlines()] for folder in sys.argv[1:])
    if ours != godot:
        print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
        sys.exit(1)
print("TREE FILE PASS both scenes are line for line what Godot writes")
PY_TREE
  passed
fi
if [ "$mode" = tileset ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in SOURCE LAYERS TERRAINS COLLISIONS TILES FILE MAP; do
    grep -q "^TILESET $step PASS" "$log" || { echo "missing TILESET $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/tileset"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_tileset.gd" -- "$tmp/tileset" > "$tmp/tileset.log" 2>&1 || { cat "$tmp/tileset.log"; exit 1; }
  grep '^TILESET GODOT PASS' "$tmp/tileset.log" || { cat "$tmp/tileset.log"; exit 1; }
  python3 - "$tmp/project/tileset" "$tmp/tileset" <<'PY_TILESET'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
for name in ("first.tscn", "level.tscn", "sol.tres"):
    ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / name).read_text().splitlines()] for folder in sys.argv[1:])
    if ours != godot:
        print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
        sys.exit(1)
print("TILESET FILE PASS the scenes and the TileSet are line for line what Godot writes")
PY_TILESET
  passed
fi
if [ "$mode" = calls ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in METHOD SOUND PLAY COPY; do
    grep -q "^CALLS $step PASS" "$log" || { echo "missing CALLS $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/calls"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_calls.gd" -- "$tmp/calls" > "$tmp/calls.log" 2>&1 || { cat "$tmp/calls.log"; exit 1; }
  grep '^CALLS GODOT PASS' "$tmp/calls.log" || { cat "$tmp/calls.log"; exit 1; }
  python3 - "$tmp/project/calls" "$tmp/calls" <<'PY_CALLS'
from pathlib import Path
import difflib, re, sys
# Godot adds the uids of the files and names the resources again elsewhere.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in (Path(folder) / "level.tscn").read_text().splitlines()] for folder in sys.argv[1:])
if ours != godot:
    print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
    sys.exit(1)
print("CALLS FILE PASS the scene is line for line what Godot writes")
PY_CALLS
  passed
fi
if [ "$mode" = batch ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in FIND PREVIEW APPLY UNDO REDO SCRIPT; do
    grep -q "^BATCH $step PASS" "$log" || { echo "missing BATCH $step PASS"; exit 1; }
  done
  python3 - "$tmp/batch-before" "$tmp/project/batch" <<'PY_BATCH'
from pathlib import Path
import sys
before, after = ({path.name: path.read_text() for path in Path(folder).iterdir() if path.suffix in (".tscn", ".gd")} for folder in sys.argv[1:])
expected = dict(before)
expected["mob.tscn"] = before["mob.tscn"].replace("collision_mask = 7", "collision_mask = 3").replace("speed = 2.0", "speed = 3.0")
expected["boss.tscn"] = before["boss.tscn"].replace("collision_mask = 39", "collision_mask = 3", 1).replace("speed = 8.0", "speed = 12.0").replace("collision_mask = 3\n", "")
expected["camp.tscn"] = before["camp.tscn"].replace("collision_mask = 5", "collision_mask = 3")
expected["arena.tscn"] = before["arena.tscn"].replace("collision_mask = 37", "collision_mask = 3").replace('type="CharacterBody3D" parent="." unique_id=4]\n', 'type="CharacterBody3D" parent="." unique_id=4]\n', 1).replace("speed = 6.0", "speed = 9.0")
expected["arena.tscn"] = expected["arena.tscn"].replace("0, 0, 1, 3, 0, 0)\n", "0, 0, 1, 3, 0, 0)\ncollision_mask = 3\n", 1)
import difflib
for name in expected:
    if after.get(name) != expected[name]:
        sys.exit("\n".join(difflib.unified_diff(expected[name].splitlines(), after.get(name, "").splitlines(), "expected", name, lineterm="")))
print("BATCH FILES PASS only the asked values changed, in four scenes")
PY_BATCH
  passed
fi
if [ "$mode" = compare ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in PANEL VIEW EDIT OLDER CANVAS; do
    grep -q "^COMPARE $step PASS" "$log" || { echo "missing COMPARE $step PASS"; exit 1; }
  done
  diff -r "$tmp/compare-before" "$tmp/project/compare"
  test "$(git -C "$tmp/project" rev-list --count HEAD)" = 2
  echo "COMPARE FILES PASS nothing was written, in the project or in Git"
  passed
fi
if [ "$mode" = late ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in DUPLICATE DELETE INSPECTOR ORDER VIEW RELOAD DELETED REFUSAL TAB RESTART DRAG PANEL DROPPED "Snapped 3D"; do
    grep -q "^LATE $step PASS" "$log" || { echo "missing LATE $step PASS"; exit 1; }
  done
  for step in Overtaken Renamed Menu Pressed Undone Saved Escaped Lost Expired; do
    test "$(grep -c "^LATE $step [23]D PASS" "$log")" = 2 || { echo "missing LATE $step PASS"; exit 1; }
  done
  diff -r -x .godot "$tmp/late-before" "$tmp/project" || { echo "a late answer changed the project"; exit 1; }
  passed
fi
if [ "$mode" = external ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in FOLLOW CANCEL KEEP RELOAD BROKEN DELETED; do
    grep -q "^EXTERNAL $step PASS" "$log" || { echo "missing EXTERNAL $step PASS"; exit 1; }
  done
  python3 - "$tmp/external-before" "$tmp/project" <<'PY_EXTERNAL'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
expected = ["README.md", "coin/coin.gd", "coin/coin.tscn", "enemy/enemy.tscn", "game.tscn", "neuf/image.webp", "neuf/image.webp.import", "stage/stage.tscn"]
if changed != expected:
    sys.exit(f"other files changed: {changed}")
print("EXTERNAL FILES PASS only the files of the test changed")
PY_EXTERNAL
  passed
fi
if [ "$mode" = scripts ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in FIND REPLACE TABS NAMES RENAME MOVE; do
    grep -q "^SCRIPTS $step PASS" "$log" || { echo "missing SCRIPTS $step PASS"; exit 1; }
  done
  python3 - "$tmp/scripts-before" "$tmp/project" <<'PY_SCRIPTS'
from pathlib import Path
import re, sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_text(errors="replace") for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
expected = dict(old)
assert new["player/follow_camera.gd"].replace("# Ici\n", "", 1) == old["player/follow_camera.gd"] + "\n# Un\n"
expected["coin/coin.gd"] += "\n# Deux\n"
expected["player/follow_camera.gd"] = new["player/follow_camera.gd"]
expected["stage/stage.gd"] = old["stage/stage.gd"].replace("$DirectionalLight3D", '$"ExtraFloor1/Grand soleil"')
# The light, whose transform is now that under its new parent, is the only node that changed.
sections = lambda text: re.split(r"\n(?=\[)", text)
scenes = [sections(texts["stage/stage.tscn"]) for texts in (old, new)]
others = [sorted(part.strip() for part in scene if 'type="DirectionalLight3D"' not in part) for scene in scenes]
assert others[0] == others[1], "another node changed"
light = [part for part in scenes[1] if 'type="DirectionalLight3D"' in part]
assert len(light) == 1 and light[0].startswith('[node name="Grand soleil" type="DirectionalLight3D" parent="ExtraFloor1"'), light
expected["stage/stage.tscn"] = new["stage/stage.tscn"]
changed = sorted(name for name in expected.keys() | new.keys() if expected.get(name) != new.get(name))
if changed:
    sys.exit(f"other changes: {changed}")
print("SCRIPTS FILES PASS only the saved lines were added")
PY_SCRIPTS
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_moved.gd" > "$tmp/moved.log" 2>&1 || { cat "$tmp/moved.log"; exit 1; }
  grep '^SCRIPTS GODOT PASS' "$tmp/moved.log" || { cat "$tmp/moved.log"; exit 1; }
  passed
fi
if [ "$mode" = classes ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in OUTSIDE SAVE EXPORT MOVE GONE; do
    grep -q "^CLASSES $step PASS" "$log" || { echo "missing CLASSES $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  cp -R "$tmp/project" "$tmp/classes-godot"
  perl -e 'alarm 120; exec @ARGV' "$godot" --headless --path "$tmp/classes-godot" --import > "$tmp/import.log" 2>&1 || { cat "$tmp/import.log"; exit 1; }
  python3 - "$tmp/classes-before" "$tmp/project" "$tmp/classes-godot" "$log" <<'PY_CLASSES'
from pathlib import Path
import re, sys
before, after, copy, log = map(Path, sys.argv[1:])
text = (copy / ".godot/global_script_class_cache.cfg").read_text()
field = lambda entry, name: re.search(rf'"{name}": &?"([^"]*)"', entry).group(1)
godot = sorted(" ".join(field(entry, name) for name in ("class", "base", "path")) for entry in re.findall(r"\{(.*?)\}", text, re.S))
ours = sorted(line[6:] for line in log.read_text(errors="replace").splitlines() if line.startswith("CLASS "))
assert godot == ours and any(line.startswith("Tapis Plateforme ") for line in ours), (godot, ours)
listed = lambda root: {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
if changed != ["stage/glissante.gd", "stage/plateforme.gd", "stage/stage.tscn", "tapis.gd"]:
    sys.exit(f"other files changed: {changed}")
print("CLASSES GODOT PASS the editor of Godot lists the same classes, and only the files of the test changed")
PY_CLASSES
  passed
fi
if [ "$mode" = daily ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in PASTE ORDER CUT "SAVE ALL" "SAVE AS" OPEN; do
    grep -q "^DAILY $step PASS" "$log" || { echo "missing DAILY $step PASS"; exit 1; }
  done
  python3 - "$tmp/daily-before" "$tmp/project" <<'PY_DAILY'
from pathlib import Path
import re, sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_text(errors="replace") for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
if changed != ["coin/coin.tscn", "stage/copie.tscn", "stage/stage.tscn"]:
    sys.exit(f"other files changed: {changed}")
lines = lambda text: set(text.splitlines())
# The pasted node, and the files that it uses.
assert lines(old["coin/coin.tscn"]) <= lines(new["coin/coin.tscn"])
added = lines(new["coin/coin.tscn"]) - lines(old["coin/coin.tscn"])
assert '[node name="ExtraFloor1" type="MeshInstance3D" parent="."' in "\n".join(added)
uids = [re.match(r'\[gd_scene.* uid="([^"]+)"', new[name]).group(1) for name in ("stage/stage.tscn", "stage/copie.tscn")]
assert uids[0] != uids[1] and uids[0] in old["stage/stage.tscn"], uids
# The copy took the place of the scene before the last undo.
assert new["stage/copie.tscn"].replace(uids[1], uids[0]) == old["stage/stage.tscn"]
print("DAILY FILES PASS only the two scenes and the copy changed")
PY_DAILY
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" scratch || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_daily.gd" > "$tmp/daily.log" 2>&1 || { cat "$tmp/daily.log"; exit 1; }
  grep '^DAILY GODOT PASS' "$tmp/daily.log" || { cat "$tmp/daily.log"; exit 1; }
  if grep 'ERROR\|invalid UID' "$tmp/import.log" "$tmp/daily.log"; then exit 1; fi
  passed
fi
if [ "$mode" = crash ]; then
  if grep -h -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$tmp/crash.log" "$log"; then echo "Godot reported errors"; exit 1; fi
  grep -q "^CRASH RECOVER PASS" "$log" || { echo "missing CRASH RECOVER PASS"; exit 1; }
  test -z "$(ls "$WORKBENCH_RECOVERY")" || { ls "$WORKBENCH_RECOVERY"; echo "copies stayed after saving"; exit 1; }
  python3 - "$tmp/crash-before" "$tmp/project" <<'PY_CRASH'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_text(errors="replace") for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
if changed != ["coin/coin.gd", "coin/coin.tscn", "stage/stage.tscn"]:
    sys.exit(f"other files changed: {changed}")
assert new["coin/coin.gd"] == old["coin/coin.gd"] + "\n# Pas encore enregistré\n"
assert '[node name="Circle2"' in new["coin/coin.tscn"] and '[node name="ExtraFloor3"' in new["stage/stage.tscn"]
print("CRASH FILES PASS only the two scenes and the script hold the recovered work")
PY_CRASH
  passed
fi
if [ "$mode" = files ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in MOVE RENAME CREATE SEVERAL DELETE; do
    grep -q "^FILES $step PASS" "$log" || { echo "missing FILES $step PASS"; exit 1; }
  done
  # One per line: in a list with &&, only the last one stops the script.
  test -f "$tmp/trash/essai.gd"
  test -f "$tmp/trash/note_a.json"
  test -f "$tmp/trash/note_b.json"
  python3 - "$tmp/files-before" "$tmp/project" <<'PY_FILES'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
moves = [("coin/", "objets/coin/"), ("stage/tiles_albedo.webp", "stage/carreaux.webp"), ("stage/stage.tscn", "stage/niveau.tscn")]
def moved(name):
    for old, new in moves:
        if name.startswith(old):
            return new + name[len(old):]
    return name
listed = lambda root: {path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
expected = {moved(name) for name in listed(before)} | {"stage/carte.tscn"}
if listed(after) != expected:
    sys.exit(f"other files changed: {sorted(listed(after) ^ expected)}")
for name in listed(before):
    old, new = (before / name).read_bytes(), (after / moved(name)).read_bytes()
    if Path(name).suffix != ".import":
        for source, target in moves:
            old = old.replace(b'"res://' + source.encode(), b'"res://' + target.encode())
    if old != new:
        sys.exit(f"{name} changed besides its links")
PY_FILES
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" scratch || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_files.gd" > "$tmp/files.log" 2>&1 || { cat "$tmp/files.log"; exit 1; }
  grep '^FILES GODOT PASS' "$tmp/files.log" || { cat "$tmp/files.log"; exit 1; }
  if grep 'ERROR\|invalid UID' "$tmp/import.log" "$tmp/files.log"; then exit 1; fi
  passed
fi
if [ "$mode" = project ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in SETTINGS ACTIONS AUTOLOADS; do
    grep -q "^PROJECT $step PASS" "$log" || { echo "missing PROJECT $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_project.gd" -- "$tmp/project-godot.godot" > "$tmp/project.log" 2>&1 || { cat "$tmp/project.log"; exit 1; }
  grep '^PROJECT GODOT PASS' "$tmp/project.log" || { cat "$tmp/project.log"; exit 1; }
  python3 - "$tmp/project-before.godot" "$tmp/project/project.godot" "$tmp/project-godot.godot" <<'PY_PROJECT'
from pathlib import Path
import difflib, re, sys
before, ours, godot = (Path(name).read_text() for name in sys.argv[1:])
diff = [line for line in difflib.ndiff(before.splitlines(), ours.splitlines()) if line[0] in "+-"]
removed = [line[2:] for line in diff if line[0] == "-"]
expected = ['run/main_scene="res://game.tscn"', "3d/default_gravity=22.0", "anti_aliasing/quality/msaa_3d=2"]
if sorted(removed) != sorted(expected):
    sys.exit(f"other lines changed: {removed}")
# Godot 4.8 writes the older events of this project again, so only the entries' names and
# order are compared there; the new action and the new section are compared in full.
names = lambda text: re.findall(r'^(\[\w+\]|[\w/. ]+=)', text, re.M)
if names(ours) != names(godot):
    sys.exit("\n".join(difflib.unified_diff(names(ours), names(godot), "workbench", "godot", lineterm="")))
for start, end in (("sprint={", "\n}\n"), ("[autoload]", "\n\n[")):
    part = [text[text.index(start):] for text in (ours, godot)]
    part = [text[:text.index(end)] for text in part]
    if part[0] != part[1]:
        sys.exit(f"{part[0]}\n--- godot\n{part[1]}")
print("PROJECT FILE PASS three lines replaced, the rest and the comment kept, in Godot's order")
PY_PROJECT
  passed
fi
if [ "$mode" = daylight ]; then
  for step in SWITCH SETTINGS SCENE; do
    grep -q "^DAYLIGHT $step PASS" "$log" || { echo "missing DAYLIGHT $step PASS"; exit 1; }
  done
  grep -q '^DAYLIGHT PASS$' "$log" || { echo "missing DAYLIGHT PASS"; exit 1; }
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/daylight.log" --script "$tests/reopen_daylight.gd" > "$tmp/daylight-output.log" 2>&1
  cat "$tmp/daylight-output.log"
  grep -q '^GODOT DAYLIGHT REOPEN PASS' "$tmp/daylight-output.log" || exit 1
  diff "$tmp/project/daylight/dusk.tscn" "$tmp/project/daylight/godot.tscn" || { echo "Godot saves the scene differently"; exit 1; }
  passed
fi
if [ "$mode" = handles ]; then
  for step in BOX ROUND PATH WALL RECT POLYGON CREATE; do
    grep -q "^HANDLES $step PASS" "$log" || { echo "missing HANDLES $step PASS"; exit 1; }
  done
  grep -q '^HANDLES PASS$' "$log" || { echo "missing HANDLES PASS"; exit 1; }
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/handles.log" --script "$tests/reopen_handles.gd" > "$tmp/handles-output.log" 2>&1
  cat "$tmp/handles-output.log"
  grep -q '^GODOT HANDLES REOPEN PASS' "$tmp/handles-output.log" || exit 1
  for file in space flat; do
    diff "$tmp/project/handles/$file.tscn" "$tmp/project/handles/$file-godot.tscn" || { echo "Godot saves $file.tscn differently"; exit 1; }
  done
  passed
fi
if [ "$mode" = groups ]; then
  for step in LOCK CHILDREN ROW NEW PROJECT INHERITED HISTORY; do
    grep -q "^GROUPS $step PASS" "$log" || { echo "missing GROUPS $step PASS"; exit 1; }
  done
  grep -q '^GROUPS PASS$' "$log" || { echo "missing GROUPS PASS"; exit 1; }
  cmp "$tmp/groups-before.tscn" "$tmp/project/groups/demo.tscn" || { echo "the scene should not change"; exit 1; }
  diff "$tmp/groups-before.godot" "$tmp/project/project.godot" || { echo "the settings should be back"; exit 1; }
  passed
fi
if [ "$mode" = layers ]; then
  for step in CELLS ALONE NAME LIST MORE RENDER; do
    grep -q "^LAYERS $step PASS" "$log" || { echo "missing LAYERS $step PASS"; exit 1; }
  done
  grep -q '^LAYERS PASS$' "$log" || { echo "missing LAYERS PASS"; exit 1; }
  cmp "$tmp/layers-before.tscn" "$tmp/project/layers/demo.tscn" || { echo "the scene should not change"; exit 1; }
  diff "$tmp/layers-before.godot" "$tmp/project/project.godot" || { echo "the settings should be back"; exit 1; }
  passed
fi
if [ "$mode" = shader-editor ]; then
  for step in OPEN SAVE BOTH WORKBENCH CLOSE; do
    grep -q "^SHADER EDITOR $step PASS" "$log" || { echo "missing SHADER EDITOR $step PASS"; exit 1; }
  done
  grep -q '^SHADER EDITOR PASS$' "$log" || { echo "missing SHADER EDITOR PASS"; exit 1; }
  sed 's/vec3(1.0, 0.0, 0.0)/vec3(0.0, 0.0, 1.0)/' "$tmp/tint-before.gdshader" | cmp - "$tmp/project/shader/tint.gdshader" || { echo "the shader should change on one line"; exit 1; }
  cmp "$tmp/demo-before.tscn" "$tmp/project/shader/demo.tscn" || { echo "the scene should not change"; exit 1; }
  cmp "$source_project/player/player.gd" "$tmp/project/player/player.gd" || { echo "the script should not change"; exit 1; }
  passed
fi
if [ "$mode" = placing ]; then
  for step in FLOOR VERTEX KEYS ORIGIN PATH; do
    grep -q "^PLACING $step PASS" "$log" || { echo "missing PLACING $step PASS"; exit 1; }
  done
  grep -q '^PLACING PASS$' "$log" || { echo "missing PLACING PASS"; exit 1; }
  cmp "$tmp/placing-before.tscn" "$tmp/project/placing/yard.tscn" || { echo "the scene should not change"; exit 1; }
  passed
fi
if [ "$mode" = file-places ]; then
  for step in FAVORITES HISTORY SORT WORKBENCH; do
    grep -q "^FILE PLACES $step PASS" "$log" || { echo "missing FILE PLACES $step PASS"; exit 1; }
  done
  grep -q '^FILE PLACES PASS$' "$log" || { echo "missing FILE PLACES PASS"; exit 1; }
  passed
fi
if [ "$mode" = follow ]; then
  for step in RENAME BACK CUT; do
    grep -q "^FOLLOW $step PASS" "$log" || { echo "missing FOLLOW $step PASS"; exit 1; }
  done
  grep -q '^FOLLOW PASS$' "$log" || { echo "missing FOLLOW PASS"; exit 1; }
  for file in coin.gd coin.tscn room.tscn gold.tscn; do
    cmp "$tmp/follow-before/$file" "$tmp/project/follow/$file" || { echo "undo should give $file back"; exit 1; }
  done
  passed
fi
if [ "$mode" = resize ]; then
  if grep -B1 -A4 "^ERROR\|^SCRIPT ERROR" "$log"; then echo "Godot reported errors"; exit 1; fi
  for step in SPRITE TURNED CONTROL REGION; do
    grep -q "^RESIZE $step PASS" "$log" || { echo "missing RESIZE $step PASS"; exit 1; }
  done
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  mkdir -p "$tmp/resize"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_resize.gd" -- "$tmp/resize" > "$tmp/resize.log" 2>&1 || { cat "$tmp/resize.log"; exit 1; }
  grep '^RESIZE GODOT PASS' "$tmp/resize.log" || { cat "$tmp/resize.log"; exit 1; }
  python3 - "$tmp/project/resize/room.tscn" "$tmp/resize/room.tscn" <<'PY_RESIZE'
from pathlib import Path
import difflib, re, sys
# Godot names the resources again when it saves a scene elsewhere, and adds their uids.
ids = re.compile(r'((?:Ext|Sub)Resource\()"[^"]*"| id="[^"]*"| uid="[^"]*"')
ours, godot = ([ids.sub(lambda found: "" if " uid=" in found[0] else (found[1] or "") + "#", line) for line in Path(file).read_text().splitlines()] for file in sys.argv[1:])
if ours != godot:
    print("\n".join(difflib.unified_diff(ours, godot, "workbench", "godot", lineterm="")))
    sys.exit(1)
print("RESIZE FILE PASS the scene is line for line what Godot writes")
PY_RESIZE
  passed
fi
if [ "$mode" = canvas-edit ]; then
  for step in PICK GROUP GRID SMART STEPS; do
    grep -q "^CANVAS EDIT $step PASS" "$log" || { echo "missing CANVAS EDIT $step PASS"; exit 1; }
  done
  grep -q '^CANVAS EDIT PASS$' "$log" || { echo "missing CANVAS EDIT PASS"; exit 1; }
  cmp "$tmp/yard-before.tscn" "$tmp/project/canvas/yard.tscn" || { echo "the scene should not change"; exit 1; }
  passed
fi
if [ "$mode" = script-editor ]; then
  for step in OPEN METHODS MENUS REGION FOLD BREAKPOINTS WARNINGS PLACES LIST FILES; do
    grep -q "^SCRIPT EDITOR $step PASS" "$log" || { echo "missing SCRIPT EDITOR $step PASS"; exit 1; }
  done
  grep -q '^SCRIPT EDITOR PASS$' "$log" || { echo "missing SCRIPT EDITOR PASS"; exit 1; }
  for file in player/player.gd enemy/enemy.gd coin/coin.gd stage/stage.tscn; do
    cmp "$source_project/$file" "$tmp/project/$file" || { echo "$file should not change"; exit 1; }
  done
  passed
fi
if [ "$mode" = audio ]; then
  for step in BUSES VOLUME EFFECT LEVELS ORDER UNDO FILE LAYOUT; do
    grep -q "^AUDIO $step PASS" "$log" || { echo "missing AUDIO $step PASS"; exit 1; }
  done
  grep -q '^AUDIO PASS$' "$log" || { echo "missing AUDIO PASS"; exit 1; }
  cmp "$source_project/stage/stage.tscn" "$tmp/project/stage/stage.tscn" || { echo "the scene should not change"; exit 1; }
  # Godot reads the file, and writes the same one.
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --script "$tests/reopen_audio.gd" > "$tmp/audio.log" 2>&1 || { cat "$tmp/audio.log"; exit 1; }
  grep '^AUDIO GODOT PASS' "$tmp/audio.log" || { cat "$tmp/audio.log"; exit 1; }
  passed
fi
if [ "$mode" = sliders ]; then
  for step in NUMBERS LIVE COLOR GRADIENT DEFAULTS MATH ANGLES; do
    grep -q "^SLIDERS $step PASS" "$log" || { echo "missing SLIDERS $step PASS"; exit 1; }
  done
  cmp "$tmp/sliders-before.tscn" "$tmp/project/sliders/demo.tscn" || { echo "the scene should not change"; exit 1; }
  passed
fi
if [ "$mode" = shader ]; then
  for step in PREVIEW ERRORS SAVE OUTPUT; do
    grep -q "^SHADER $step PASS" "$log" || { echo "missing SHADER $step PASS"; exit 1; }
  done
  sed 's/vec3(1.0, 0.0, 0.0)/vec3(0.0, 0.0, 1.0)/' "$tmp/tint-before.gdshader" | cmp - "$tmp/project/shader/tint.gdshader" || { echo "the shader should change on one line"; exit 1; }
  cmp "$tmp/demo-before.tscn" "$tmp/project/shader/demo.tscn" || { echo "the scene should not change"; exit 1; }
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --quit-after 2 "res://shader/demo.tscn" > "$tmp/shader.log" 2>&1 || { cat "$tmp/shader.log"; exit 1; }
  if grep -Eq 'ERROR|SHADER ERROR' "$tmp/shader.log"; then cat "$tmp/shader.log"; exit 1; fi
  renderer=${WORKBENCH_TEST_RENDERER:-forward_plus}
  grep -q "^RENDERER $renderer " "$log"
  if [ "$renderer" = gl_compatibility ]; then
    grep -q '^RENDERER mobile ' "$log"
    grep -q '^RENDERER RESTART PASS' "$log"
  fi
  bundle= inserted=LD_PRELOAD
  engine="${WORKBENCH_CACHE:-"$tests/../.build"}/target${test_build:+-demo}/release/$library"
  if [ "$(uname -s)" = Darwin ]; then
    bundle=$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$(dirname "$godot")/../Info.plist")
    inserted=DYLD_INSERT_LIBRARIES
  else
    # LD_PRELOAD splits at the spaces that the path of a checkout can have.
    cp "$engine" "$tmp/$library"
    engine="$tmp/$library"
  fi
  # Without the focus or a Dock icon, as shared::in_background does. macOS drops this
  # variable when it starts Perl, so Perl sets it.
  __CFBundleIdentifier="$bundle" perl -e 'alarm 30; my $name = shift; $ENV{$name} = shift; exec @ARGV' "$inserted" "$engine" "$godot" --audio-driver Dummy --path "$tmp/project" --resolution 256x256 --position -1000,-1000 --script "$tests/rendered_game.gd" > "$tmp/render.log" 2>&1 || { cat "$tmp/render.log"; exit 1; }
  sample=$(sed -n 's/^GAME PIXEL //p' "$tmp/render.log")
  [ -n "$sample" ] && grep -Fxq "SHARED PIXEL $sample" "$log" || { cat "$tmp/render.log"; echo "shared image differs from the game"; exit 1; }
  echo "RENDERER PASS $sample"
  echo "SHADER GODOT PASS Godot loads the saved shader without error"
  passed
fi
if [ "$mode" = export ]; then
  for step in TEMPLATES SETTINGS PRESETS GAME; do
    grep -q "^EXPORT $step PASS" "$log" || { echo "missing EXPORT $step PASS"; exit 1; }
  done
  if grep "^SCRIPT ERROR" "$log"; then exit 1; fi
  godot="$GODOT_APP/Contents/MacOS/Godot"
  # Windows does not mark the files that can run.
  { [ -n "$exe" ] || [ -x "$tmp/sortie/jeu.x86_64" ]; } && grep -aq "Linux release" "$tmp/sortie/jeu.x86_64" || { echo "the game is not exported"; exit 1; }
  [ -z "$(ls -A "$HOME/$godot_data/export_templates" | grep workbench)" ] || { echo "unpacked templates stay"; exit 1; }
  # The pack holds the chosen scene, its script, and not the rest of the project.
  mkdir "$tmp/vide"
  (cd "$tmp/vide" && perl -e 'alarm 60; exec @ARGV' "$godot" --headless --main-pack "$tmp/sortie/jeu.pck") > "$tmp/game.log" 2>&1 || { cat "$tmp/game.log"; exit 1; }
  grep '^EXPORTED GAME Bonjour false$' "$tmp/game.log" || { cat "$tmp/game.log"; exit 1; }
  python3 - "$tmp/export-before" "$tmp/project" <<'PY_EXPORTED'
from pathlib import Path
import sys
before, after = map(Path, sys.argv[1:])
listed = lambda root: {path.relative_to(root).as_posix(): path.read_bytes() for path in root.rglob("*") if path.is_file() and ".godot" not in path.parts}
old, new = listed(before), listed(after)
changed = sorted(name for name in old.keys() | new.keys() if old.get(name) != new.get(name))
if changed != ["export_presets.cfg"]:
    sys.exit(f"other files changed: {changed}")
PY_EXPORTED
  # Godot has nothing to write again in the presets that Workbench wrote.
  cp "$tmp/project/export_presets.cfg" "$tmp/presets.cfg"
  cp "$tmp/project/project.godot" "$tmp/project-before.godot"
  mkdir -p "$tmp/project/addons"
  cp -R "$tests/export_probe" "$tmp/project/addons/"
  printf '\n[editor_plugins]\n\nenabled=PackedStringArray("res://addons/export_probe/plugin.cfg")\n' >> "$tmp/project/project.godot"
  printf '\n; before Godot\n' >> "$tmp/project/export_presets.cfg"
  EXPORT_PROBE=save perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" --export-pack "Jeu Linux" "$tmp/probe.pck" > "$tmp/probe.log" 2>&1 || { cat "$tmp/probe.log"; exit 1; }
  cmp "$tmp/presets.cfg" "$tmp/project/export_presets.cfg" || { diff "$tmp/presets.cfg" "$tmp/project/export_presets.cfg"; exit 1; }
  grep -q '^script_encryption_key="cle"$' "$tmp/project/.godot/export_credentials.cfg" || { echo "the secret is lost"; exit 1; }
  echo "EXPORT GODOT PASS the pack runs, and Godot writes the same presets"
  passed
fi
if [ "$mode" = debugger ]; then
  for step in STOP EXPRESSION STEPS VARIABLES BREAKPOINTS GAME PROFILER PAUSE RELOAD ERROR; do
    grep -q "^DEBUGGER $step PASS" "$log" || { echo "missing DEBUGGER $step PASS"; exit 1; }
  done
  cmp "$tmp/main-before.tscn" "$tmp/project/debugger/main.tscn" || { echo "the scene should not change"; exit 1; }
  # Only the lines typed in the script: no breakpoint goes in the project.
  diff "$tmp/player-before.gd" "$tmp/project/debugger/player.gd" > "$tmp/player.diff" || true
  [ "$(grep -c "^[<>]" "$tmp/player.diff")" = 3 ] || { cat "$tmp/player.diff"; exit 1; }
  if grep -rl 'player.gd:' "$tmp/project" --include='*.godot' --include='*.cfg'; then echo "a breakpoint is in the project"; exit 1; fi
  passed
fi
if [ "$mode" = launch ]; then
  grep -q '^LAUNCH PASS' "$log"
  grep -Fq '[connection signal="launched" from="Probe" to="Probe" method="report_launch"]' "$tmp/project/launch/current.tscn"
  passed
fi
if [ "$mode" = signals ]; then
  grep -q '^SIGNALS PASS' "$log"
  godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  import_project "$tmp/import.log" || { cat "$tmp/import.log"; exit 1; }
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" -s "$tests/reopen_signals.gd" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log"; exit 1; }
  if grep -Eq 'SCRIPT ERROR|Parse Error|ERROR:' "$tmp/check.log" || ! grep -q '^SIGNALS GODOT PASS' "$tmp/check.log"; then
    cat "$tmp/check.log"
    exit 1
  fi
  cat "$tmp/check.log"
  passed
fi
if [ "$mode" = script ]; then
  for step in ATTACH OPEN EDIT KEYS UNDO SAVE DIAGNOSTICS FORMAT OUTPUT GOTO FIND FUNCTION DEFINITION "DEFINITION FILES" COMPLETION; do
    grep -Eq "^SCRIPT $step PASS" "$log"
  done
  # The stage's script has the typed line; the scene only gains ExtraFloor1's new script.
  python3 - "$source_project" "$tmp/project" <<'PY_SCRIPT'
import re, sys
source, project = sys.argv[1:]
read = lambda root, name: open(f"{root}/stage/{name}", "rb").read()
before, after = read(source, "stage.gd"), read(project, "stage.gd")
assert after == before.replace(b"-> void:\n", b"-> void:\n\tprint(\"GDSuite Workbench\")\n", 1), after
old, new = read(source, "stage.tscn").splitlines(), read(project, "stage.tscn").splitlines()
added = [line for line in new if line not in old]
assert all(line in new for line in old) and len(new) == len(old) + 2, added
ext = re.fullmatch(rb'\[ext_resource type="Script" (uid="uid://\w+" )?path="res://stage/extra_floor_1.gd" id="([^"]+)"\]', added[0])
assert ext and added[1] == b'script = ExtResource("' + ext.group(2) + b'")', added
section = max(index for index, line in enumerate(new[:new.index(added[1])]) if line.startswith(b"[node "))
assert new[section].startswith(b'[node name="ExtraFloor1"'), "the script is in ExtraFloor1's section, where Godot puts it"
floor = read(project, "extra_floor_1.gd")
assert floor.startswith(b"extends MeshInstance3D\nvar count = 1\n\n\n# Called when") and floor.count(b"\n") == 12, floor
assert floor.count(b"\treturn") == 2 and b"pass" not in floor, floor
print("SCRIPT FILE PASS one line in stage.gd, ExtraFloor1's script in the scene")
PY_SCRIPT
  godot="${WORKBENCH_CACHE:-"$tests/../.build"}/Godot.app/Contents/MacOS/Godot"
  [ -x "$godot" ] || godot="${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}/Contents/MacOS/Godot"
  for script in stage/stage.gd stage/extra_floor_1.gd; do
    "$godot" --headless --path "$tmp/project" --check-only -s "res://$script" > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log"; exit 1; }
    if grep -Eq 'SCRIPT ERROR|Parse Error|ERROR:' "$tmp/check.log"; then cat "$tmp/check.log"; exit 1; fi
  done
  cat > "$tmp/project/workbench_check_script.gd" <<'GD_CHECK'
extends SceneTree

func _init() -> void:
	var scene := load("res://stage/stage.tscn") as PackedScene
	var root := scene.instantiate() if scene else null
	var script: Script = root.get_node("ExtraFloor1").get_script() if root else null
	print("SCRIPT SCENE ", script.resource_path if script else "none")
	if root:
		root.free()
	quit()
GD_CHECK
  import_project "$tmp/import.log" || true
  perl -e 'alarm 60; exec @ARGV' "$godot" --headless --path "$tmp/project" -s res://workbench_check_script.gd > "$tmp/check.log" 2>&1 || { cat "$tmp/check.log"; exit 1; }
  grep -Eq '^SCRIPT SCENE res://stage/extra_floor_1.gd$' "$tmp/check.log" || { cat "$tmp/check.log"; exit 1; }
  echo "SCRIPT GODOT PASS Godot parses both scripts and loads ExtraFloor1 with its script"
  passed
fi
if [ "$mode" = optics ]; then
  grep -Eq '^OPTICS PASS ' "$log"
elif [ "$mode" = keys ]; then
  for step in DELETE MOVE INSERT MULTI UNDO; do
    grep -Eq "^KEYS $step PASS" "$log"
  done
  sed -n 's/^KEYS PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = curves ]; then
  for step in ADD KEY CANCEL HANDLE UNDO; do
    grep -Eq "^CURVES $step PASS" "$log"
  done
  sed -n 's/^CURVES PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = bezier ]; then
  for step in PROPERTIES ADD KEY HANDLE MODE MIRROR UNDO; do
    grep -Eq "^BEZIER $step PASS" "$log"
  done
  sed -n 's/^BEZIER PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = properties ]; then
  for step in LIST ENUM NUMBER DEFAULT "SCRIPT NUMBER" "SCRIPT ENUM" "SCRIPT DEFAULT" UNDO; do
    grep -Eq "^PROPERTIES $step PASS" "$log"
  done
  grep -Eq '^PROPERTIES PASS' "$log"
elif [ "$mode" = collections ]; then
  for step in LIST PATH DROP SIZE ELEMENT PACKED REMOVE NODE KEY DICTIONARY UNDO; do
    grep -Eq "^COLLECTIONS $step PASS" "$log"
  done
  grep -Eq '^COLLECTIONS PASS' "$log"
elif [ "$mode" = assets ]; then
  for step in LIST FILE CLEAR TEXTURE SAVE UNIQUE EDIT "FILE TEXTURE" "FILE NEW" UNDO; do
    grep -Eq "^ASSETS $step PASS" "$log"
  done
  grep -Eq '^ASSETS PASS' "$log"
elif [ "$mode" = interface ]; then
  for step in TREE EYE INSPECTOR BOTTOM AREAS FILES SCENES TOOLS TITLE HINTS SWITCH; do
    grep -Eq "^INTERFACE $step PASS" "$log" || { echo "missing INTERFACE $step PASS"; exit 1; }
  done
  grep -Eq '^INTERFACE PASS$' "$log"
elif [ "$mode" = grid ]; then
  for step in LIGHT LINES AXES VIEWS CAMERA RESTART; do
    grep -Eq "^GRID $step PASS" "$log" || { echo "missing GRID $step PASS"; exit 1; }
  done
  grep -Eq '^GRID PASS$' "$log"
elif [ "$mode" = magnet ]; then
  for step in FREE SWITCH HELD FINER STEPS POINTER OFF; do
    grep -Eq "^MAGNET $step PASS" "$log" || { echo "missing MAGNET $step PASS"; exit 1; }
  done
  grep -Eq '^MAGNET PASS$' "$log"
elif [ "$mode" = perspective ]; then
  for step in SIDES TURN ORTHOGONAL ORIGIN TWO; do
    grep -Eq "^PERSPECTIVE $step PASS" "$log" || { echo "missing PERSPECTIVE $step PASS"; exit 1; }
  done
  grep -Eq '^PERSPECTIVE PASS$' "$log"
elif [ "$mode" = presets ]; then
  for step in CODE FILES ZONES SPACES DUO DOCUMENTS TEXT OBJECT SWITCH LINEAR LOOKS OWN; do
    grep -Eq "^PRESETS $step PASS" "$log" || { echo "missing PRESETS $step PASS"; exit 1; }
  done
  grep -Eq '^PRESETS PASS$' "$log"
elif [ "$mode" = comfort ]; then
  for step in ROOM COLORS PRESET; do
    grep -Eq "^COMFORT $step PASS" "$log" || { echo "missing COMFORT $step PASS"; exit 1; }
  done
  grep -Eq '^COMFORT PASS$' "$log"
elif [ "$mode" = new-scene ]; then
  for step in SINGLETON EMPTY ROOT DIALOG CHILD PROJECT UNDO OTHER SAVE CLOSE WORKBENCH; do
    grep -Eq "^NEW SCENE $step PASS" "$log" || { echo "missing NEW SCENE $step PASS"; exit 1; }
  done
  grep -Eq '^NEW SCENE PASS$' "$log"
elif [ "$mode" = docking ]; then
  for step in SIDES EDGE TAB CANCEL CLOSE MENU WORKBENCH; do
    grep -Eq "^DOCKING $step PASS" "$log" || { echo "missing DOCKING $step PASS"; exit 1; }
  done
  grep -Eq '^DOCKING PASS$' "$log"
elif [ "$mode" = profiles ]; then
  grep -Eq '^PROFILE Godot PASS' "$log"
  grep -Eq '^PROFILE Workbench PASS' "$log"
  grep -Eq '^PROFILES PASS$' "$log"
elif [ "$mode" = views ]; then
  for step in TWO FOUR ACTIVE PICK MIRROR GIZMO CAMERA "CAMERA KEPT"; do
    grep -Eq "^VIEWS $step PASS" "$log"
  done
  grep -Eq '^VIEWS PASS' "$log"
elif [ "$mode" = editable ]; then
  for step in TOGGLE OVERRIDE VISIBILITY REVERT UNDO; do
    grep -Eq "^EDITABLE $step PASS" "$log"
  done
  grep -Eq '^EDITABLE PASS' "$log"
elif [ "$mode" = level ]; then
  for step in CUBE MATERIAL INSTANCE OVERRIDE MOVE; do
    grep -Eq "^LEVEL $step PASS" "$log"
  done
  grep -Eq '^LEVEL PASS' "$log"
elif [ "$mode" = tabs ]; then
  for step in REOPEN OPEN SAVE SWITCH SHARED UNDO CLOSE RESTORE INSTANCE; do
    grep -Eq "^TABS $step PASS" "$log"
  done
  grep -Eq '^TABS PASS' "$log"
  python3 - "$WORKBENCH_SESSION" "$project_path" <<'PY_SESSION'
import json, sys
projects = json.load(open(sys.argv[1]))["projects"]
assert projects[sys.argv[2]] == {"tabs": ["stage/stage.tscn", "coin/coin.tscn"], "active": "stage/stage.tscn"}, projects
assert projects["/elsewhere"] == {"tabs": ["main.tscn"], "active": "main.tscn"}, projects
print("SESSION PASS the next launch reopens the stage and the coin, the other project keeps its tabs")
PY_SESSION
elif [ "$mode" = inherited ]; then
  grep -Eq '^INHERITED PASS ' "$log"
elif [ "$mode" = instances ]; then
  for step in ADD OVERRIDE REVERT UNDO "TREE REJECT" "TREE CYCLE" "TREE ADD" "TREE UNDO" "TREE REDO"; do
    grep -Eq "^INSTANCES $step PASS" "$log"
  done
  grep -Eq '^INSTANCES PASS' "$log"
elif [ "$mode" = resources ]; then
  for step in LIST NEW COLOR NUMBER UNDO; do
    grep -Eq "^RESOURCES $step PASS" "$log"
  done
  grep -Eq '^RESOURCES PASS' "$log"
elif [ "$mode" = player ]; then
  for step in ADD LIBRARY UNDO; do
    grep -Eq "^PLAYER $step PASS" "$log"
  done
  grep -Eq '^PLAYER PASS' "$log"
elif [ "$mode" = clips ]; then
  for step in NEW LENGTH LOOP RENAME DUPLICATE DELETE UNDO; do
    grep -Eq "^CLIP $step PASS" "$log"
  done
  sed -n 's/^CLIPS PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = tracks ]; then
  for step in ADD KEY INTERP MOVE REMOVE UNDO PROPERTIES PROPERTY; do
    grep -Eq "^TRACK $step PASS" "$log"
  done
  sed -n 's/^TRACKS PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = values ]; then
  for step in SELECT VALUE TIME UNDO; do
    grep -Eq "^KEY $step PASS" "$log"
  done
  sed -n 's/^KEY VALUES PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = animation ]; then
  for step in PANEL SCRUB PLAY STOP SELECT; do
    grep -Eq "^ANIMATION $step PASS" "$log"
  done
elif [ "$mode" = create ]; then
  sed -n 's/^CREATE PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" = delete ]; then
  grep -Eq '^DELETE PASS$' "$log"
elif [ "$mode" = reparent ]; then
  for step in ESCAPE TRANSFORM UNDO; do
    grep -Eq "^REPARENT $step PASS$" "$log"
  done
  grep -Eq '^REPARENT PASS$' "$log"
elif [ "$mode" = rename ]; then
  grep -Eq '^RENAME PASS$' "$log"
elif [ "$mode" = duplicate ]; then
  grep -Eq '^TREE MENU PASS$' "$log"
  grep -Eq '^DUPLICATE PASS$' "$log"
elif [ "$mode" = box ]; then
  grep -Eq '^BOX PIXELS PASS$' "$log"
  grep -Eq '^BOX SELECTION PASS$' "$log"
elif [ "$mode" = selection ]; then
  test "$(awk '/^MULTISELECTION PASS$/ { n++ } END { print n+0 }' "$log")" -eq 1
elif [ "$mode" = group ] || [ "$mode" = modal-group ]; then
  if [ "$mode" = modal-group ]; then
    for step in MOVE ROTATE SCALE CANCEL; do
      grep -Eq "^MODAL GROUP $step PASS$" "$log"
    done
  fi
  sed -n 's/^GROUP PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
elif [ "$mode" != inspector ]; then
  if [ "$mode" = modal ]; then
    for step in MOVE ROTATE SCALE CANCEL POINTER; do
      grep -Eq "^MODAL $step PASS" "$log"
    done
    grep -Eq '^HEADER MENU PASS$' "$log"
  fi
  sed -n 's/^GIZMO PASS //p' "$log" > "$tmp/expected.json"
  test -s "$tmp/expected.json"
else
  test "$(awk '/^L1 PASS / { n++ } END { print n+0 }' "$log")" -eq 1
  grep -Eq '^LAYOUT SWITCH PASS ' "$log"
  grep -Eq '^PANEL EDITING PASS ' "$log"
  grep -Eq '^PROJECT FILES PASS ' "$log"
  grep -Eq '^OUTPUT PANEL PASS ' "$log"
  grep -Eq '^INSPECTOR VISIBILITY PASS ' "$log"
  test "$(awk '/^INSPECTOR CLICK PASS / { n++ } END { print n+0 }' "$log")" -eq 3
fi
if [ "$mode" = planes ] || [ "$mode" = global-planes ]; then
  test "$(awk '/^PLANE DRAG PASS / { n++ } END { print n+0 }' "$log")" -eq 3
fi
if [ -n "$kept_import" ]; then grep -q '^Importation inchangée' "$log"; fi
test "$(awk '/^FONT PIXELS PASS / { n++ } END { print n+0 }' "$log")" -eq 4
test "$(awk '/^QUIT PASS / { n++ } END { print n+0 }' "$log")" -eq 1
if awk '/^(ERROR|SCRIPT ERROR):/ { print; bad=1 } END { exit !bad }' "$log"; then
  exit 1
fi
python3 - "$source_project" "$tmp/project" "$mode" <<'PY'
from pathlib import Path
import sys
source, copy = map(Path, sys.argv[1:3])
def inventory(root):
    return {
        path.relative_to(root): path.read_bytes()
        for path in root.rglob("*")
        if path.is_file() and not any(part in (".git", ".godot") for part in path.relative_to(root).parts)
    }
before, after = inventory(source), inventory(copy)
created = sorted(set(after) - set(before))
expected_created = {"assets": [Path("stage/floor_material.tres")], "inherited": [Path("coin/workbench_inherited.tscn")]}
assert created == expected_created.get(sys.argv[3], []), created
assert set(before) <= set(after)
changed = [path for path in before if before[path] != after[path]]
if sys.argv[3] == "assets":
    saved = after[Path("stage/floor_material.tres")].decode()
    assert saved.startswith('[gd_resource type="StandardMaterial3D" format=3 uid="uid://'), saved
    assert 'path="res://stage/tiles_albedo.webp"' in saved and "albedo_texture = ExtResource(" in saved, saved
    assert "\nalbedo_color = Color(1, 0, 0, 1)\nalbedo_texture = ExtResource(" in saved, saved
    assert 'path="res://stage/tiles_rough.webp"' in saved and "\nroughness_texture = ExtResource(" in saved, saved
    assert '[sub_resource type="StandardMaterial3D" id=' in saved and "\nnext_pass = SubResource(" in saved, saved
    assert changed == [Path("stage/stage.tscn")], changed
    print("FILES PASS stage.tscn changed, and stage/floor_material.tres holds its textures, the red color and its next pass")
    sys.exit(0)
if sys.argv[3] in ("level", "assets"):
    import difflib
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].decode().splitlines(), after[scene].decode().splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert all(op[0] == "insert" for op in operations), [(op, old[op[1]:op[2]]) for op in operations if op[0] != "insert"]
    added = [line for op in operations for line in new[op[3]:op[4]] if line]
    print(f"FILES PASS the {sys.argv[3]} test only added {len(added)} lines to stage.tscn")
    sys.exit(0)
if sys.argv[3] == "tabs":
    import difflib
    coin = Path("coin/coin.tscn")
    assert changed == [coin], changed
    old, new = before[coin].decode().splitlines(), after[coin].decode().splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert [new[op[3]:op[4]] for op in operations] == [["visible = false"]] and operations[0][0] == "insert", operations
    circle = new.index(next(line for line in new if line.startswith('[node name="Circle"')))
    assert "visible = false" in new[circle:new.index("", circle)], new[circle:circle + 8]
    print("FILES PASS only coin.tscn was saved, with Circle hidden; the stage and the later coin edit were not")
    sys.exit(0)
if sys.argv[3] in ("selection", "box", "animation", "profiles", "interface", "presets", "comfort", "docking", "new-scene", "grid", "magnet", "perspective"):
    assert not changed, changed
    print(f"FILES PASS {sys.argv[3]} left all project files unchanged")
    sys.exit(0)
if sys.argv[3] == "properties":
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].splitlines(), after[scene].splitlines()
    added = [line for line in new if line not in old]
    assert [line for line in old if line not in new] == [], "no line is removed"
    assert added == [b"extra_cull_margin = 2.5", b"speed = 3.5"], added
    # Godot writes the class properties first, then the script and its variables.
    section = new[new.index(next(line for line in new if line.startswith(b'[node name="ExtraFloor1"'))):]
    order = [line.split(b" =")[0] for line in section[1:section.index(b"")]]
    assert order == [b"transform", b"extra_cull_margin", b"mesh", b"skeleton", b"script", b"speed", b"tags"], order
    print("FILES PASS only extra_cull_margin and speed were added to ExtraFloor1, in Godot's order")
    sys.exit(0)
if sys.argv[3] == "collections":
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].splitlines(), after[scene].splitlines()
    floor = lambda lines: lines.index(next(line for line in lines if line.startswith(b'[node name="ExtraFloor1"')))
    end = lambda lines: lines.index(b"", floor(lines))
    # Everything around ExtraFloor1 stays as it was.
    assert old[:floor(old)] == new[:floor(new)] and old[end(old):] == new[end(new):]
    old_section, new_section = old[floor(old):end(old)], new[floor(new):end(new)]
    removed = [line for line in old_section if line not in new_section]
    added = [line for line in new_section if line not in old_section]
    # The header lists the node variable last, as Godot writes it.
    assert removed[0] == old_section[0] and new_section[0] == old_section[0][:-1] + b' node_paths=PackedStringArray("cible", "gardes")]', new_section[0]
    assert removed[1:] == [b'skeleton = NodePath("../GridMap")', b'tags = PackedStringArray("sol")'], removed
    assert added[1:] == [b'skeleton = NodePath("../Reflection2")', b'target = NodePath("../Reflection1")',
        b'waypoints = Array[Vector3]([Vector3(0, 3, 0)])', b'tags = PackedStringArray("pont")', b'cible = NodePath("../GridMap")',
        b'stats = Dictionary[String, int]({', b'"vie": 3', b'})', b'gardes = [null, NodePath("../GridMap")]',
        b'grille = [[1, 5]]', b'points = Dictionary[Vector2i, String]({', b'Vector2i(1, 2): ""', b'})'], added
    order = [line.split(b" =")[0] for line in new_section[1:] if b" = " in line]
    assert order == [b"transform", b"mesh", b"skeleton", b"script", b"target", b"waypoints", b"tags", b"cible", b"stats",
        b"gardes", b"grille", b"points"], order
    print("FILES PASS only ExtraFloor1 changed: its header lists cible and gardes, and its paths, arrays and dictionaries are written in Godot's order")
    sys.exit(0)
if sys.argv[3] == "inherited":
    scene = Path("coin/inherited_coin.tscn")
    assert changed == [scene], changed
    expected = before[scene].replace(
        b'[node name="Local"', b'[node name="Circle" parent="." index="0" unique_id=563892935]\nextra_cull_margin = 2.5\n\n[node name="Local"'
    ).replace(b' parent_id_path=PackedInt32Array(563892935)', b'')
    assert after[scene] == expected, after[scene]
    import re
    new = after[Path("coin/workbench_inherited.tscn")]
    assert re.fullmatch(
        rb'\[gd_scene format=3 uid="uid://[a-z0-9]+"\]\n\n'
        rb'\[ext_resource type="PackedScene" uid="uid://dx000heks00a4" path="res://coin/coin.tscn" id="(1_[a-z0-9]+)"\]\n\n'
        rb'\[node name="Coin" unique_id=1951153673 instance=ExtResource\("\1"\)\]\n', new
    ), new
    print("FILES PASS l’unique surcharge est enregistrée dans la scène héritée")
    sys.exit(0)
if sys.argv[3] == "instances":
    import difflib, re
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].decode().splitlines(), after[scene].decode().splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert all(op[0] == "insert" for op in operations), operations
    added = [line for op in operations for line in new[op[3]:op[4]] if line]
    external = re.fullmatch(r'\[ext_resource type="PackedScene" uid="uid://dx000heks00a4" path="res://coin/coin.tscn" id="(\d+_[a-z0-9]{5})"\]', added[0])
    assert external, added
    nested_coin, root_coin = (line for line in added if line.startswith('[node'))
    assert re.fullmatch(r'\[node name="Coin2" parent="ExtraFloor1" unique_id=\d+ instance=ExtResource\("%s"\)\]' % external.group(1), nested_coin), added
    assert re.fullmatch(r'\[node name="Coin" parent="\." unique_id=\d+ instance=ExtResource\("%s"\)\]' % external.group(1), root_coin), added
    index = new.index(nested_coin)
    assert 'parent="ExtraFloor1/Coin"' in new[index - 2] and new[index + 2].startswith('[node name="ExtraFloor2"'), new[index-2:index+3]
    assert re.fullmatch(r"transform = Transform3D\(1, 0, 0, 0, 1, 0, 0, 0, 1, [-0-9.e]+, [-0-9.e]+, [-0-9.e]+\)", new[-1]), added
    assert len(added) == 4, added
    last_external = max(index for index, line in enumerate(new) if line.startswith("[ext_resource"))
    assert new[last_external] == added[0], new[:10]
    assert after[scene].endswith(b")\n") and not after[scene].endswith(b"\n\n"), after[scene][-40:]
    print("FILES PASS both instances share one resource, and the tree instance follows its last sibling's subtree")
    sys.exit(0)
if sys.argv[3] == "resources":
    import difflib, re
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].decode().splitlines(), after[scene].decode().splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert all(op[0] == "insert" for op in operations), operations
    added = [line for op in operations for line in new[op[3]:op[4]]]
    # One blank line separates the new section; difflib may place it on either side.
    assert added.count("") == 1, added
    added = [line for line in added if line]
    header = re.fullmatch(r'\[sub_resource type="StandardMaterial3D" id="(StandardMaterial3D_[a-z0-9]{5})"\]', added[0])
    assert header, added
    material = header.group(1)
    assert added[1:] == ["albedo_color = Color(1, 0, 0, 1)", "metallic = 0.5", f'material_override = SubResource("{material}")'], added
    # The material comes before the nodes, and its line before the node's mesh.
    assert new.index(added[0]) < new.index(next(line for line in new if line.startswith("[node "))), "section order"
    floor = new.index(next(line for line in new if line.startswith('[node name="ExtraFloor1"')))
    assert new[floor + 2] == f'material_override = SubResource("{material}")' and new[floor + 3].startswith("mesh = "), new[floor:floor + 5]
    print("FILES PASS a new material section and its line in ExtraFloor1 were only added")
    sys.exit(0)
if sys.argv[3] == "player":
    import difflib
    scene = Path("stage/stage.tscn")
    assert changed == [scene], changed
    old, new = before[scene].splitlines(), after[scene].splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert all(op[0] == "insert" for op in operations), operations
    added = b"\n".join(line for op in operations for line in new[op[3]:op[4]])
    for part in (b'[sub_resource type="Animation" id="Animation_', b'resource_name = "apparition"',
                 b'[sub_resource type="AnimationLibrary" id="AnimationLibrary_', b'&"apparition": SubResource("Animation_',
                 b'[node name="AnimationPlayer" type="AnimationPlayer" parent="."', b'libraries/ = SubResource("AnimationLibrary_'):
        assert part in added, (part, added)
    print("FILES PASS the player, its library and its animation were only added")
    sys.exit(0)
if sys.argv[3] == "clips":
    scene = Path("enemy/enemy.tscn")
    assert changed == [scene], changed
    def sections(data):
        parts, current = [], []
        for line in data.splitlines():
            if line.startswith(b"[") and current:
                parts.append(b"\n".join(current))
                current = []
            current.append(line)
        parts.append(b"\n".join(current))
        return parts
    old, new = sections(before[scene]), sections(after[scene])
    animation = lambda part: part.startswith(b'[sub_resource type="Animation')
    # Everything but animations and libraries is untouched, in the same order.
    assert [part for part in old if not animation(part)] == [part for part in new if not animation(part)]
    idle = [part for part in old if b'resource_name = "idle"' in part]
    assert len(idle) == 1 and idle[0] not in new
    kept = [part for part in old if part.startswith(b'[sub_resource type="Animation"') and part != idle[0]]
    assert all(part in new for part in kept), "other animations keep their exact text"
    added = [part for part in new if part.startswith(b'[sub_resource type="Animation"') and part not in old]
    assert len(added) == 2 and any(b'resource_name = "bond"' in part for part in added), added
    print("FILES PASS idle removed, bond and marche added, everything else unchanged")
    sys.exit(0)
if sys.argv[3] in ("tracks", "bezier", "curves"):
    scene = Path("enemy/enemy.tscn")
    assert changed == [scene], changed
    def sections(data):
        parts, current = [], []
        for line in data.splitlines():
            if line.startswith(b"[") and current:
                parts.append(current)
                current = []
            current.append(line)
        parts.append(current)
        return parts
    old, new = sections(before[scene]), sections(after[scene])
    assert len(old) == len(new)
    edited = [index for index, (a, b) in enumerate(zip(old, new)) if a != b]
    assert len(edited) == 1 and b'resource_name = "walk"' in old[edited[0]], edited
    outside = lambda lines: [line for line in lines if not line.startswith(b"tracks/") and not line.startswith(b'"') and not line.startswith(b"}")]
    assert outside(old[edited[0]]) == outside(new[edited[0]])
    print("FILES PASS only the track block of the walk animation changed")
    sys.exit(0)
if sys.argv[3] in ("keys", "values"):
    scene = Path("enemy/enemy.tscn")
    assert changed == [scene], changed
    old_lines, new_lines = before[scene].splitlines(), after[scene].splitlines()
    assert len(old_lines) == len(new_lines)
    edited = [index for index, (old, new) in enumerate(zip(old_lines, new_lines)) if old != new]
    walk = old_lines.index(b'resource_name = "walk"')
    tracks = [b"tracks/0/keys = PackedFloat32Array("] + ([b"tracks/1/keys = PackedFloat32Array("] if sys.argv[3] == "keys" else [])
    assert len(edited) == len(tracks), edited
    for index, prefix in zip(edited, tracks):
        assert old_lines[index].startswith(prefix), old_lines[index][:40]
        assert walk < index and not any(line.startswith(b"[") for line in old_lines[walk:index])
    print(f"FILES PASS only the keys of {len(tracks)} walk track(s) changed")
    sys.exit(0)
scene = Path("stage/stage.tscn")
assert changed == [scene], changed
if sys.argv[3] == "editable":
    import difflib
    old, new = before[scene].decode().splitlines(), after[scene].decode().splitlines()
    operations = [op for op in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes() if op[0] != "equal"]
    assert all(op[0] == "insert" for op in operations), operations
    added = [line for op in operations for line in new[op[3]:op[4]] if line]
    assert added == ['[node name="Circle" parent="Coin" index="0" unique_id=563892935]', "visible = false", '[editable path="Coin"]'], added
    assert new[-1] == '[editable path="Coin"]', new[-3:]
    print("FILES PASS only Circle's override section and [editable path=\"Coin\"] were added to stage.tscn")
    sys.exit(0)
if sys.argv[3] == "optics":
    original = before[scene]
    current = after[scene]
    assert b"light_energy = 2.5 # preserve this comment" in current
    assert b"omni_range = 5.0" in current
    assert all(line in current for line in original.splitlines() if not line.startswith((b"light_energy = 1.0", b"light_color = Color")))
    print("FILES PASS optical properties only")
    sys.exit(0)
if sys.argv[3] == "create":
    current = after[scene]
    remaining = iter(current.splitlines())
    assert all(any(line == old for line in remaining) for old in before[scene].splitlines())
    assert b'[node name="Cube" type="MeshInstance3D" parent="."' in current
    assert b'[sub_resource type="BoxMesh" id="Workbench_BoxMesh_' in current
    print("FILES PASS node and mesh were added without replacing other scene data")
    sys.exit(0)
if sys.argv[3] == "delete":
    current = after[scene]
    for needle in (b"ExtraFloor1", b"ExtraFloor2", b"[editable", b"[connection"):
        assert needle not in current, needle
    assert b'metadata/first_floor = NodePath("")' in current
    assert b'name="Label3D"' in current
    assert b'path="duplicate_fixture.tscn"' in current
    print("FILES PASS deletion changed only the scene and preserved its resources")
    sys.exit(0)
if sys.argv[3] == "reparent":
    import re
    original = before[scene]
    floor = re.search(rb'^\[node name="ExtraFloor1"[^\n]*\n.*?(?=^\[)', original, re.M | re.S)[0]
    parent = re.search(rb'^\[node name="ExtraFloor2"[^\n]*\n.*?(?=^\[)', original, re.M | re.S)[0]
    moved = floor.replace(b'parent="."', b'parent="ExtraFloor2"')
    moved = moved.replace(b', 19, -3, 17)', b', -2, 0, 0)')
    moved = moved.replace(b'NodePath("../GridMap")', b'NodePath("../../GridMap")')
    assert after[scene] == original.replace(floor, b"").replace(parent, parent + moved)
    print("FILES PASS only the moved floor section changed")
    sys.exit(0)
if sys.argv[3] == "rename":
    assert after[scene] == before[scene].replace(b"ExtraFloor1", b"Plancher Nord")
    print("FILES PASS rename preserved other scene data")
    sys.exit(0)
if sys.argv[3] == "duplicate":
    import re
    original = before[scene].splitlines()
    current = after[scene].splitlines()
    remaining = iter(current)
    assert all(any(line == old for line in remaining) for old in original)
    identities = re.findall(rb"unique_id=(\d+)", after[scene])
    assert len(identities) == len(set(identities))
    assert b'[node name="ExtraFloor3"' in after[scene]
    assert b'[node name="ExtraFloor4"' in after[scene]
    assert b'parent="ExtraFloor3"' in after[scene]
    print("FILES PASS duplication preserved the original scene and added independent nodes")
    sys.exit(0)
old_row = b"transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 19, -3, 17)"
if sys.argv[3] == "modal-group":
    assert changed == [scene], changed
    old_lines, new_lines = before[scene].splitlines(), after[scene].splitlines()
    assert len(old_lines) == len(new_lines)
    pairs = [(old, new) for old, new in zip(old_lines, new_lines) if old != new]
    assert [old for old, _ in pairs] == [old_row, old_row.replace(b", 19, -3, 17)", b", 21, -3, 17)")], pairs
    assert all(new.startswith(b"transform = Transform3D(") for _, new in pairs), pairs
    print("FILES PASS only the transforms of the two floors changed")
    sys.exit(0)
assert before[scene].count(old_row) == 1
old_lines, new_lines = before[scene].splitlines(), after[scene].splitlines()
assert len(old_lines) == len(new_lines)
expected = [old_row]
if sys.argv[3] == "group":
    expected.append(old_row.replace(b", 19, -3, 17)", b", 21, -3, 17)"))
assert [old for old, new in zip(old_lines, new_lines) if old != new] == expected
print("FILES PASS only the expected transform lines changed")
PY
if [ "$mode" = selection ] || [ "$mode" = animation ] || [ "$mode" = tabs ] || [ "$mode" = views ] || [ "$mode" = profiles ] || [ "$mode" = interface ] || [ "$mode" = presets ] || [ "$mode" = comfort ] || [ "$mode" = docking ] || [ "$mode" = new-scene ] || [ "$mode" = grid ] || [ "$mode" = magnet ] || [ "$mode" = perspective ]; then passed; fi
app=${GODOT_APP:-"$HOME/Projects/godot-builds/4.8/Godot.app"}
cache=${WORKBENCH_CACHE:-"$tests/../.build"}
godot="$cache/Godot.app/Contents/MacOS/Godot"
if [ ! -x "$godot" ]; then
  godot="$app/Contents/MacOS/Godot"
fi
if [ "$mode" = box ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/box-geometry.log" --script "$tests/box_geometry.gd" -- "$tests/../preview/box_selection.gd" > "$tmp/box-geometry-output.log" 2>&1
  cat "$tmp/box-geometry-output.log"
  grep -Eq '^BOX GEOMETRY PASS$' "$tmp/box-geometry-output.log"
  passed
fi
import_project "$tmp/import-output.log" || { cat "$tmp/import-output.log"; exit 1; }
if [ "$mode" = keys ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_keys.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT KEYS REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = clips ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_clips.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT CLIPS REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = curves ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_curves.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT CURVES REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = bezier ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_bezier.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT BEZIER REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = properties ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_properties.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT PROPERTIES REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = collections ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_collections.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT COLLECTIONS REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = level ] || [ "$mode" = assets ] || [ "$mode" = editable ] || [ "$mode" = instances ]; then
  label=$(printf %s "$mode" | tr a-z A-Z)
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/resave_level.gd" -- res://stage/stage.tscn "$tmp/level-godot.tscn" "--check-$mode" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  # The original scene, next to it in the same imported project, without its uid.
  sed '1s/ uid="[^"]*"//' "$tmp/reference/stage/stage.tscn" > "$tmp/project/stage/__original.tscn"
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reference.log" --script "$tests/resave_level.gd" -- res://stage/__original.tscn "$tmp/original-godot.tscn" > "$tmp/reference-output.log" 2>&1 || {
    cat "$tmp/reference-output.log"
    exit 1
  }
  grep -E "^GODOT $label( REOPEN)? PASS" "$tmp/reopen-output.log"
  # Godot may rewrite parts of the original scene. It must rewrite ours exactly
  # as much: then every line the level added is already as Godot writes it.
  python3 - "$tmp/reference/stage/stage.tscn" "$tmp/original-godot.tscn" "$tmp/project/stage/stage.tscn" "$tmp/level-godot.tscn" "$label" <<'PY_LEVEL'
from collections import Counter
from pathlib import Path
import re, sys
ids = re.compile(r'(ExtResource|SubResource)\("[^"]*"\)| id="[^"]*"')
# A headless Godot only knows the uids of files its editor has scanned, so it may
# leave out the uid="…" the editor writes. Uids are compared out of this check.
uids = re.compile(r' uid="uid://[^"]*"')
def lines(path):
    text = Path(path).read_text()
    return Counter(uids.sub("", ids.sub(lambda m: f'{m.group(1)}(id)' if m.group(1) else ' id=(id)', line))
                   for line in text.splitlines()[1:] if line.strip())
original, original_godot, level, level_godot = map(lines, sys.argv[1:5])
label = sys.argv[5]
expected_added, expected_removed = original_godot - original, original - original_godot
added, removed = level_godot - level, level - level_godot
assert added == expected_added and removed == expected_removed, (
    "unexpected rewrites", added - expected_added, removed - expected_removed, expected_added - added, expected_removed - removed)
print(f"GODOT {label} FIDELITY PASS Godot rewrites the scene like the original ({sum(expected_added.values())} lines of its own), nothing else")
def ordered(path):
    return [uids.sub("", ids.sub(lambda m: f'{m.group(1)}(id)' if m.group(1) else ' id=(id)', line))
            for line in Path(path).read_text().splitlines()[1:] if line.strip()]
if not expected_added and not expected_removed:
    import difflib
    # Lines Godot moves in the original too, like an external resource it sorts by use, are its own.
    own = [line for line in difflib.ndiff(ordered(sys.argv[1]), ordered(sys.argv[2])) if line[:2] in ("- ", "+ ")]
    moved = {line[2:] for line in own}
    keep = lambda lines: [line for line in lines if line not in moved]
    order = list(difflib.unified_diff(keep(ordered(sys.argv[3])), keep(ordered(sys.argv[4])), lineterm="", n=1))
    assert not order, "\n".join(order)
    print(f"GODOT {label} ORDER PASS the scene file is line for line what Godot writes, besides {len(moved)} lines Godot also moves in the original")
PY_LEVEL
  passed
fi
if [ "$mode" = inherited ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_inherited.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT INHERITED REOPEN PASS' "$tmp/reopen-output.log"
  if grep -Eq '^(ERROR|SCRIPT ERROR|WARNING):' "$log" "$tmp/reopen-output.log"; then
    exit 1
  fi
  passed
fi
if [ "$mode" = resources ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_resources.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT RESOURCES REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = player ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_player.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT PLAYER REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = tracks ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_tracks.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT TRACKS REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = values ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_values.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT VALUES REOPEN PASS' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = optics ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen_optics.gd" > "$tmp/reopen-output.log" 2>&1 || {
    cat "$tmp/reopen-output.log"
    exit 1
  }
  cat "$tmp/reopen-output.log"
  grep -Eq '^GODOT OPTICS REOPEN PASS$' "$tmp/reopen-output.log"
  passed
fi
if [ "$mode" = create ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/create.log" --script "$tests/reopen_create.gd" -- "$tmp/expected.json" > "$tmp/create-output.log" 2>&1
  cat "$tmp/create-output.log"
  grep -Eq '^GODOT CREATE REOPEN PASS' "$tmp/create-output.log"
  passed
fi
if [ "$mode" = delete ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/delete.log" --script "$tests/reopen_delete.gd" > "$tmp/delete-output.log" 2>&1
  cat "$tmp/delete-output.log"
  grep -Eq '^GODOT DELETE REOPEN PASS' "$tmp/delete-output.log"
  passed
fi
if [ "$mode" = reparent ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/reparent.log" --script "$tests/reopen_reparent.gd" -- --resave-test-copy > "$tmp/reparent-output.log" 2>&1 || {
    cat "$tmp/reparent-output.log"
    exit 1
  }
  cat "$tmp/reparent-output.log"
  grep -Eq '^GODOT REPARENT REOPEN PASS' "$tmp/reparent-output.log"
  passed
fi
if [ "$mode" = rename ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/rename.log" --script "$tests/reopen_rename.gd" > "$tmp/rename-output.log" 2>&1
  cat "$tmp/rename-output.log"
  grep -Eq '^GODOT RENAME REOPEN PASS' "$tmp/rename-output.log"
  passed
fi
if [ "$mode" = duplicate ]; then
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/duplicate.log" --script "$tests/reopen_duplicate.gd" > "$tmp/duplicate-output.log" 2>&1
  cat "$tmp/duplicate-output.log"
  grep -Eq '^GODOT DUPLICATE REOPEN PASS' "$tmp/duplicate-output.log"
  passed
fi
"$godot" --headless --path "$tmp/project" --log-file "$tmp/reopen.log" --script "$tests/reopen.gd" -- "$tmp/expected.json" > "$tmp/reopen-output.log" 2>&1
cat "$tmp/reopen-output.log"
if [ "$mode" = modal-group ]; then
  grep -Eq '^GODOT GROUP REOPEN PASS' "$tmp/reopen-output.log"
elif [ "$mode" = group ]; then
  grep -Eq '^GODOT GROUP REOPEN PASS' "$tmp/reopen-output.log"
  "$godot" --headless --path "$tmp/project" --log-file "$tmp/hierarchy.log" --script "$tests/group_hierarchy.gd" -- "$tests/../preview/group_transform.gd" > "$tmp/hierarchy-output.log" 2>&1
  cat "$tmp/hierarchy-output.log"
  grep -Eq '^GROUP HIERARCHY PASS$' "$tmp/hierarchy-output.log"
else
  grep -Eq '^GODOT REOPEN PASS' "$tmp/reopen-output.log"
fi
passed
