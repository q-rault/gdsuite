extends SceneTree
## Loads the model whose parts Workbench set, once Godot imported the project
## itself. Also compares the names the panel gives to the parts of a model with
## those of Godot's importer. `write` makes that model first.

const NAMES := "res://model/names.glb"

func _init() -> void:
	if OS.get_cmdline_user_args().has("write"):
		_write_names()
		quit()
		return
	var model := (load("res://enemy/enemy.glb") as PackedScene).instantiate()
	var body := model.get_node("Skeleton/Skeleton3D/Body") as MeshInstance3D
	var shape := body.find_children("*", "CollisionShape3D", true, false)
	var player := model.get_node("AnimationPlayer") as AnimationPlayer
	var checks := {
		"collision": shape.size() == 1 and (shape[0] as CollisionShape3D).shape is BoxShape3D,
		"mesh file": body.mesh.resource_path == "res://enemy/corps.res",
		"material": body.mesh.surface_get_material(0).resource_path == "res://coin/coin_material.tres",
		"other material": body.mesh.surface_get_material(1).resource_name == "enemy_black",
		"loop": player.get_animation("walk").loop_mode == Animation.LOOP_PINGPONG,
		"slice": player.has_animation("choc") and not player.has_animation("impact"),
		"animation file": player.get_animation("idle").resource_path == "res://enemy/idle.res",
		"names": _same_names(),
	}
	model.free()
	var failed := checks.keys().filter(func(name: String) -> bool: return not checks[name])
	print("MODEL GODOT %s" % ("PASS the engine imports every part as set" if failed.is_empty() else "FAIL %s" % [failed]))
	quit(0 if failed.is_empty() else 1)

func _write_names() -> void:
	var root := Node3D.new()
	root.name = "names"
	for name: String in ["rock-col", "wall-colonly", "hull-convcolonly_002", "gone-noimp", "way-navmesh", "crate-rigid", "car-vehicle",
			"tyre-wheel", "house-occ", "shade-occonly", "plain", "body-convcol"]:
		var mesh := ArrayMesh.new()
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, BoxMesh.new().get_mesh_arrays())
		mesh.resource_name = "mesh " + name.get_slice("-", 0)
		var node := MeshInstance3D.new()
		node.name = name
		node.mesh = mesh
		root.add_child(node)
		node.owner = root
	var document := GLTFDocument.new()
	var state := GLTFState.new()
	document.append_from_scene(root, state)
	document.write_to_filesystem(state, NAMES)
	root.free()

func _same_names() -> bool:
	var config := ConfigFile.new()
	config.load(NAMES + ".import")
	var parts: Array = load("res://model/import_model.gd").new().elements(NAMES.trim_prefix("res://"), "scene",
		func(name: String) -> Variant: return config.get_value("params", name) if config.has_section_key("params", name) else null)
	var ours := []
	for part: Dictionary in parts:
		if part.key.begins_with("nodes/"):
			ours.append("%s %s" % [part.key.trim_prefix("nodes/PATH:"), part.icon])
	var model := (load(NAMES) as PackedScene).instantiate()
	var theirs := []
	# What the importer adds after it reads the settings has none.
	for node in model.find_children("*", "", true, false):
		if not node is CollisionShape3D and not node is OccluderInstance3D:
			theirs.append("%s %s" % [model.get_path_to(node), node.get_class()])
	model.free()
	ours.sort()
	theirs.sort()
	if ours != theirs:
		print(ours, "\n", theirs)
	return ours.size() == 15 and ours == theirs
