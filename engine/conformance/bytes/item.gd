extends Resource
## What values.gd turns into bytes and back.

@export var label := "item"
@export var list := [1, [2]]
@export var place := Vector2(1, 2)
var hidden := 3


func _init() -> void:
	print("new item")
