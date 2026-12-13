class_name Health
extends Node

signal changed(old_value: int, new_value: int)
signal died

@export var max_health := 100
var current := 100


func _ready() -> void:
	current = max_health


func take_damage(amount: int) -> void:
	if current <= 0 or amount <= 0:
		return
	var old := current
	current = maxi(current - amount, 0)
	changed.emit(old, current)
	if current == 0:
		died.emit()


func heal(amount: int) -> void:
	if current <= 0:
		return
	var old := current
	current = mini(current + amount, max_health)
	if current != old:
		changed.emit(old, current)


func is_dead() -> bool:
	return current <= 0
