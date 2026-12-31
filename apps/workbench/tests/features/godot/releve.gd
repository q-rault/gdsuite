extends SceneTree
## `-- OUT.json res://A.tscn …`: what Godot reads in each scene, or null when it cannot open one.
func _initialize() -> void:
	var words := OS.get_cmdline_user_args()
	var read := {}
	for path in words.slice(1):
		var packed := ResourceLoader.load(path, "PackedScene", ResourceLoader.CACHE_MODE_IGNORE) as PackedScene
		var scene := packed.instantiate(PackedScene.GEN_EDIT_STATE_MAIN) if packed else null
		read[path] = Array(load("res://addons/rejeu/releve.gd").lines(scene)) + _lost(packed.get_state(), scene) if scene else null
		if scene:
			scene.free()
	FileAccess.open(words[0], FileAccess.WRITE).store_string(JSON.stringify(read))
	quit()

## The connections that the file has, but that Godot drops without a word: they name a node that is gone.
func _lost(state: SceneState, scene: Node) -> Array:
	var found := []
	for index in state.get_connection_count():
		var from := state.get_connection_source(index)
		var to := state.get_connection_target(index)
		if not scene.has_node(from) or not scene.has_node(to):
			found.append("connexion sans nœud : %s.%s -> %s.%s()" % [from, state.get_connection_signal(index), to, state.get_connection_method(index)])
	return found
