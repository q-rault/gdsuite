@tool
extends EditorPlugin
## Opens the stage in the 3D editor, selects ExtraFloor1, saves a screenshot
## of the whole editor window, counts its colors, then quits.

const OUTPUT_ENV := "WORKBENCH_SHOT"
## Colors of GDSuite Workbench's Godot theme, as Godot draws them.
const COLORS := {"window": "141414", "panel": "292929", "field": "1c1c1c", "control": "424242"}

func _enter_tree() -> void:
	_run.call_deferred()

func _run() -> void:
	var files := EditorInterface.get_resource_filesystem()
	while files.is_scanning():
		await get_tree().process_frame
	# On a first launch the editor opens the main scene too: open the stage
	# again once it has settled, so that it is the shown tab.
	await get_tree().create_timer(3.0).timeout
	EditorInterface.open_scene_from_path("res://stage/stage.tscn")
	EditorInterface.set_main_screen_editor("3D")
	await get_tree().create_timer(1.0).timeout
	EditorInterface.open_scene_from_path("res://stage/stage.tscn")
	await get_tree().create_timer(1.0).timeout
	var root := EditorInterface.get_edited_scene_root()
	var floor_node := root.get_node_or_null("ExtraFloor1") if root else null
	if floor_node:
		EditorInterface.get_selection().clear()
		EditorInterface.get_selection().add_node(floor_node)
		EditorInterface.edit_node(floor_node)
	await get_tree().create_timer(3.0).timeout
	var image := get_tree().root.get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	var path := OS.get_environment(OUTPUT_ENV)
	image.save_png(path)
	var counts := {}
	for y in range(0, image.get_height(), 2):
		for x in range(0, image.get_width(), 2):
			var key := image.get_pixel(x, y).to_html(false)
			counts[key] = counts.get(key, 0) + 1
	var total := float(image.get_width() / 2 * image.get_height() / 2)
	var shares := {}
	for role: String in COLORS:
		shares[role] = snappedf(counts.get(COLORS[role], 0) / total, 0.001)
	print("GODOT EDITOR COLORS ", JSON.stringify(shares), " ", image.get_width(), "x", image.get_height())
	get_tree().quit()
