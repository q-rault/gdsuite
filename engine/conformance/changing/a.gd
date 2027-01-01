extends Node
func _enter_tree():
	print("a enters ", get_tree().current_scene == self)
func _ready():
	Keep.visits += 1
	print("a ready ", Keep.visits)
	leave.call_deferred()
func leave():
	var tree := get_tree()
	if Keep.visits < 3:
		var target = "res://b.tscn" if Keep.visits == 1 else "res://a.tscn"
		print(tree.change_scene_to_file(target))
		print("asked ", tree.current_scene, " ", is_inside_tree())
	elif Keep.visits == 3:
		print(tree.reload_current_scene())
	else:
		tree.quit()
func _process(_d):
	print("a process")
func _exit_tree():
	print("a exits ", is_inside_tree(), " ", get_tree() != null)
func _notification(what):
	if what == NOTIFICATION_PREDELETE:
		print("a is freed")
