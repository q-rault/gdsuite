extends SceneTree
## `-- OUT.json res://A.tscn …`: what Godot reads in each scene, or null when it cannot open one.
func _initialize() -> void:
	var words := OS.get_cmdline_user_args()
	var read := {}
	for path in words.slice(1):
		var packed := ResourceLoader.load(path, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
		var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN) if packed else null
		read[path] = Array(load("res://addons/rejeu/releve.gd").lines(scene)) if scene else null
		if scene:
			scene.free()
	FileAccess.open(words[0], FileAccess.WRITE).store_string(JSON.stringify(read))
	quit()
