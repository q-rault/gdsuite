class_name Spawner
extends Node

signal spawned(enemy: Node)

@export var interval := 0.05
@export var max_alive := 3
var _timer: Timer


func _ready() -> void:
	_timer = Timer.new()
	_timer.wait_time = interval
	_timer.timeout.connect(_spawn)
	add_child(_timer)


func start() -> void:
	_timer.start()


func alive() -> int:
	return get_child_count() - 1


func _spawn() -> void:
	if alive() >= max_alive:
		return
	var enemy := Node2D.new()
	enemy.name = "Enemy%d" % alive()
	add_child(enemy)
	spawned.emit(enemy)
