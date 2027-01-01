extends Node

var steps := 0

func _process(delta: float):
	print("  process ", name, " ", delta)

func _physics_process(delta: float):
	steps += 1
	print("  physics ", name, " ", steps, " ", delta)

func _notification(what: int):
	if what == NOTIFICATION_PAUSED:
		print("paused ", name)
	elif what == NOTIFICATION_UNPAUSED:
		print("unpaused ", name)
	elif what == NOTIFICATION_DISABLED:
		print("disabled ", name)
	elif what == NOTIFICATION_ENABLED:
		print("enabled ", name)
