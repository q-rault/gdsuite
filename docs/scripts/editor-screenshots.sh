#!/usr/bin/env bash
# Takes the screenshots of the editor pages (docs/public/screenshots/editor-*.png):
# builds a small demo project in a temporary folder, opens it in the Godot
# editor with GDSuite's addon and a capture plugin, runs Check and the tests,
# and saves what the editor shows. A Godot window opens for about a minute.
#
#   GODOT_EXE=/path/to/godot docs/scripts/editor-screenshots.sh
#
# Uses the gdsuite on the PATH: build this checkout first (cargo build) and put
# target/debug first on the PATH to show the addon as it is here. The editor
# runs self-contained from a copy of Godot, in English, with its own settings.
set -euo pipefail

: "${GODOT_EXE:?set GODOT_EXE to a Godot 4.6+ editor}"
repo=$(cd "$(dirname "$0")/../.." && pwd)
shots="$repo/docs/public/screenshots"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# A self-contained Godot: its settings live next to it, not in the user's.
mkdir -p "$work/godot/editor_data"
cp "$GODOT_EXE" "$work/godot/"
# On Windows, Godot_*_console.exe runs the Godot_*.exe next to it.
case "$GODOT_EXE" in
  *_console.exe) cp "${GODOT_EXE%_console.exe}.exe" "$work/godot/" ;;
esac
godot="$work/godot/$(basename "$GODOT_EXE")"
touch "$work/godot/_sc_"
version=$("$godot" --version | sed -E 's/^([0-9]+\.[0-9]+).*/\1/')
cat > "$work/godot/editor_data/editor_settings-$version.tres" <<'SETTINGS'
[gd_resource type="EditorSettings" format=3]

[resource]
interface/editor/localization/editor_language = "en"
SETTINGS

demo="$work/demo"
mkdir -p "$demo/player" "$demo/test" "$demo/levels" "$demo/addons/capture"
cat > "$demo/project.godot" <<'PROJECT'
config_version=5

[application]

config/name="Tiny Game"
PROJECT
cat > "$demo/player/player.gd" <<'FILE'
extends CharacterBody2D
class_name Player

const MAX_HEALTH := 100
const SPEED := 300.0

var health: int = MAX_HEALTH


func take_damage(amount: int) -> void:
	health = max(health - amount, 0)
	health_changed.emit(health)


signal health_changed(value: int)


func heal(amount: int) -> void:
	health = min(health + amount, MAX_HEALTH)
	health_changed.emit(health)


func _physics_process(_delta: float) -> void:
	var direction := Input.get_vector("ui_left", "ui_right", "ui_up", "ui_down")
	velocity = direction * SPEED
	move_and_slide()
FILE
cat > "$demo/hud.gd" <<'FILE'
extends CanvasLayer

@onready var label: Label = $Health


func show_health(value: int) -> void:
	label.text = "Health: %d" % value


func _on_exit_reached() -> void:
	get_tree().change_scene_to_file("res://levels/level_2.tscn")
FILE
cat > "$demo/test/test_player.gd" <<'FILE'
extends GdTest


func test_damage_lowers_health() -> void:
	var player := Player.new()
	player.take_damage(30)
	assert_eq(player.health, 70)
	player.free()


func test_health_never_goes_below_zero() -> void:
	var player := Player.new()
	player.take_damage(500)
	assert_eq(player.health, 0)
	player.free()


func test_heal_stops_at_max_health() -> void:
	var player := Player.new()
	player.take_damage(10)
	player.heal(50)
	assert_eq(player.health, 90)
	player.free()
FILE
cat > "$demo/addons/capture/plugin.cfg" <<'FILE'
[plugin]

name="Capture"
description="Takes the docs screenshots"
author="docs"
version="1.0"
script="plugin.gd"
FILE
cat > "$demo/addons/capture/plugin.gd" <<'FILE'
@tool
extends EditorPlugin

var _out := OS.get_environment("SHOTS_DIR")


func _enter_tree() -> void:
	if _out == "":
		return
	DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED)
	DisplayServer.window_set_size(Vector2i(1600, 1000))
	DisplayServer.window_set_position(Vector2i(40, 40))
	get_tree().create_timer(8.0).timeout.connect(_run)


func _gdsuite() -> EditorPlugin:
	for node in get_parent().get_children():
		var script: Script = node.get_script()
		if script != null and script.resource_path.ends_with("gdsuite/plugin.gd"):
			return node
	return null


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func _shot(name: String, region: Rect2i = Rect2i()) -> void:
	await RenderingServer.frame_post_draw
	var image := EditorInterface.get_base_control().get_viewport().get_texture().get_image()
	if region.has_area():
		image = image.get_region(region)
	image.save_png(_out.path_join(name))
	print("capture: saved ", name)


func _run() -> void:
	var suite := _gdsuite()
	if suite == null:
		push_error("capture: GDSuite plugin not found")
		get_tree().quit(1)
		return
	EditorInterface.set_main_screen_editor("Script")
	EditorInterface.edit_script(load("res://player/player.gd"), 15)
	await _wait(1.0)
	_grow_bottom(suite.get("_dock_host"))
	suite.call("_check")
	await _wait(15.0)
	_select(suite.get("_dock"), "does not exist")
	await _wait(1.0)
	await _shot("problems.png", _center(suite))
	EditorInterface.edit_script(load("res://test/test_player.gd"), 20)
	suite.call("_run_tests_and_show", PackedStringArray())
	await _wait(15.0)
	_select(suite.get("_tests"), "heal stops")
	await _wait(1.0)
	await _shot("tests.png", _center(suite))
	await _shot("overview.png")
	get_tree().quit()


## Makes the bottom docks taller, to show more of their lists.
func _grow_bottom(host: Control) -> void:
	var panel: Control = host.get_parent()
	panel.custom_minimum_size.y = 470
	print("capture: bottom panel ", panel.get_class(), " min ", panel.custom_minimum_size)


## The middle column of the editor: the script and the bottom docks.
func _center(suite: EditorPlugin) -> Rect2i:
	var host: Control = suite.get("_dock_host")
	var column: Control = host.get_parent().get_parent()
	return Rect2i(column.get_global_rect())


## Selects the first row of the list in `dock` whose text contains `text`.
func _select(dock: Control, text: String) -> void:
	var trees := dock.find_children("*", "Tree", true, false)
	if trees.is_empty():
		print("capture: no Tree in ", dock)
		return
	var tree: Tree = trees[0]
	var item := tree.get_root()
	while item != null:
		for column in tree.columns:
			if text in item.get_text(column):
				item.select(column)
				tree.scroll_to_item(item)
				if tree.select_mode == Tree.SELECT_MULTI:
					tree.multi_selected.emit(item, column, true)
				print("capture: selected ", item.get_text(column))
				return
		item = item.get_next_in_tree()
	print("capture: no row with ", text)
FILE

cd "$demo"
GODOT_EXE="$godot" gdsuite test >/dev/null 2>&1 || true  # installs the addons; one test fails on purpose
cat >> project.godot <<'PLUGINS'

[editor_plugins]

enabled=PackedStringArray("res://addons/gdsuite/plugin.cfg", "res://addons/capture/plugin.cfg")
PLUGINS
"$godot" --headless --import >/dev/null 2>&1 || true
mkdir -p "$work/shots"
SHOTS_DIR="$work/shots" GODOT_EXE="$godot" "$godot" -e --path "$demo"
for name in overview problems tests; do
  cp "$work/shots/$name.png" "$shots/editor-$name.png"
done
echo "saved $shots/editor-{overview,problems,tests}.png"
