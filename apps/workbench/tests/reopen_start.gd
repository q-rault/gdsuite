extends SceneTree
## Opens a project Workbench created, and writes its files again as Godot does.

func _init() -> void:
	var path := OS.get_cmdline_user_args()[0]
	assert(ProjectSettings.get_setting("application/config/name") == "Mon jeu d’été")
	assert(ProjectSettings.get_setting("rendering/renderer/rendering_method") == "gl_compatibility")
	var main: String = ProjectSettings.get_setting("application/run/main_scene")
	var scene: PackedScene = load(main)
	var root := scene.instantiate()
	if root is not Node2D or root.name != &"Main" or load("res://icon.svg") is not Texture2D:
		quit(1)
		return
	root.free()
	# Outside the editor, saving drops the scene's id: keep the one Godot reads.
	var id := ResourceLoader.get_resource_uid(main)
	if ProjectSettings.save_custom(path + ".godot") != OK or ResourceSaver.save(scene, main) != OK or ResourceSaver.set_uid(main, id) != OK:
		quit(1)
		return
	print("START GODOT PASS %s with its icon" % main)
	quit()
