extends SceneTree
## Loads what Workbench moved and renamed, by path and by the ids it had.

func _init() -> void:
	var game: PackedScene = load("res://game.tscn")
	var texture := load("res://stage/carreaux.webp") as Texture2D
	var coin := ResourceUID.text_to_id("uid://dx000heks00a4")
	if game == null or texture == null or ResourceUID.get_id_path(coin) != "res://objets/coin/coin.tscn":
		quit(1)
		return
	var root := game.instantiate()
	var paths := {}
	var nodes: Array[Node] = [root]
	while not nodes.is_empty():
		var node: Node = nodes.pop_back()
		paths[node.scene_file_path] = true
		nodes.append_array(node.get_children())
	root.free()
	for path in ["res://stage/niveau.tscn", "res://objets/coin/coin.tscn"]:
		if path not in paths:
			print("missing %s in %s" % [path, paths.keys()])
			quit(1)
			return
	print("FILES GODOT PASS the game holds the moved scenes")
	quit()
