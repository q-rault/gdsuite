# Fails where the engine calls it. The other nodes still get their turn.
extends Node

var size: int = measure()


func _init():
	print("init ", size)
	var nothing = null
	nothing.start()


func measure() -> int:
	var text = "wide"
	return text


func _enter_tree():
	print(name, " enters")
	get("name").missing()


func _ready():
	print(name, " is ready")
	var list = []
	print(list[3])


func _notification(what):
	if what == NOTIFICATION_PARENTED:
		var parent = get_parent()
		print(name, " in ", parent.name, parent.missing)
