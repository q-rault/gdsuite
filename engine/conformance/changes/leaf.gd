extends Node2D

signal finished

static var quiet := true

func _notification(what: int):
	if not quiet:
		print("  ", name, " got ", what)

func _enter_tree():
	print("enter ", name)

func _ready():
	print("ready ", name)

func _exit_tree():
	print("exit ", name)

func _draw():
	print("draw ", name)
	draw_rect(Rect2(0, 0, 1, 1), Color.RED)

func wait_for_it():
	await finished
	print("finished ", name)
