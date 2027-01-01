extends SceneTree
## `-- OUT.json res://A.tscn … again:res://A.tscn …`: what Godot reads in each scene, or null when it
## cannot open one. Saves those after `again:` in their place, and lists the ones that it did.
func _initialize() -> void:
	var words := OS.get_cmdline_user_args()
	var read := {"again": []}
	for path in words.slice(1):
		if path.begins_with("again:"):
			if _again(path.trim_prefix("again:")):
				read.again.append(path.trim_prefix("again:res://"))
			continue
		var packed := ResourceLoader.load(path, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
		var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN) if packed else null
		read[path] = Array(load("res://addons/rejeu/releve.gd").lines(scene)) + _lost(packed.get_state(), scene) if scene else null
		if scene:
			scene.free()
	FileAccess.open(words[0], FileAccess.WRITE).store_string(JSON.stringify(read))
	quit()

func _again(path: String) -> bool:
	var scene := (load(path) as PackedScene).instantiate(PackedScene.GEN_EDIT_STATE_MAIN)
	var packed := PackedScene.new()
	packed.pack(scene)
	packed.take_over_path(path)
	scene.free()
	return ResourceSaver.save(packed, path) == OK

## The connections that the file has, but that Godot drops without a word: they name a node that is gone.
func _lost(state: SceneState, scene: Node) -> Array:
	var found := []
	for index in state.get_connection_count():
		var from := state.get_connection_source(index)
		var to := state.get_connection_target(index)
		if not scene.has_node(from) or not scene.has_node(to):
			found.append("connexion sans nœud : %s.%s -> %s.%s()" % [from, state.get_connection_signal(index), to, state.get_connection_method(index)])
	return found
