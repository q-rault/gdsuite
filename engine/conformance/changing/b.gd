extends Node
func _enter_tree():
	print("b enters ", get_tree().current_scene == self, " ", get_tree().root.get_child_count())
func _ready():
	print("b ready ", get_tree().current_scene.name)
	get_tree().scene_changed.connect(func(): print("scene changed ", Keep.get_tree().current_scene.name), CONNECT_ONE_SHOT)
	await get_tree().process_frame
	print("b reloads")
	var tree := get_tree()
	tree.change_scene_to_packed(load("res://a.tscn"))
	print(tree.current_scene)
func _exit_tree():
	print("b exits")
