extends SceneTree

const BASE := "res://coin/coin.tscn"

func _check(path: String, edited: bool) -> bool:
	# The host's project is copied without the preview's imported UID cache.
	var base_uid := ResourceLoader.get_resource_uid(BASE)
	var scene_uid := ResourceLoader.get_resource_uid(path)
	if not ResourceUID.has_id(base_uid):
		ResourceUID.add_id(base_uid, BASE)
	var packed := load(path) as PackedScene
	var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var circle := scene.get_node("Circle") as MeshInstance3D
	var valid := scene_uid != ResourceUID.INVALID_ID and base_uid != ResourceUID.INVALID_ID \
		and circle and is_equal_approx(circle.extra_cull_margin, 2.5 if edited else 0.0) \
		and circle.has_node("Local") == edited
	var original := FileAccess.get_file_as_string(path)
	var repacked := PackedScene.new()
	valid = valid and repacked.pack(scene) == OK and ResourceSaver.save(repacked, path) == OK
	var resaved := FileAccess.get_file_as_string(path)
	scene.free()
	# Outside the editor, ResourceSaver omits the UIDs. Check those against
	# the input files, then compare every remaining byte with the resave.
	var scene_field := ' uid="%s"' % ResourceUID.id_to_text(scene_uid)
	var base_field := ' uid="%s"' % ResourceUID.id_to_text(base_uid)
	valid = valid and original.begins_with("[gd_scene format=3%s]\n" % scene_field)
	valid = valid and ('[ext_resource type="PackedScene"%s path="%s"' % [base_field, BASE]) in original
	valid = valid and original.replace(scene_field, "").replace(base_field, "") == resaved
	if not valid:
		print("%s original:\n%s\nGodot:\n%s" % [path, original, resaved])
	return valid

func _initialize() -> void:
	var valid := _check("res://coin/inherited_coin.tscn", true)
	valid = _check("res://coin/workbench_inherited.tscn", false) and valid
	if valid:
		print("GODOT INHERITED REOPEN PASS")
	quit(0 if valid else 1)
