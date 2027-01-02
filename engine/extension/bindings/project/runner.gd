class_name Runner
extends Walker

@export var bonus := 1

func _ready() -> void:
	print("runner ready, bonus ", bonus, ", step ", step)

func run() -> Vector2:
	return walk(bonus)

func _describe(prefix: String) -> String:
	return prefix + ": script"
