class_name Player
extends Node2D

signal moved(position: Vector2)

@export var speed := 200.0
var velocity := Vector2.ZERO

@onready var health: Health = $Health


func move(direction: Vector2, delta: float) -> void:
	velocity = direction.normalized() * speed
	position += velocity * delta
	moved.emit(position)


func _physics_process(delta: float) -> void:
	if velocity != Vector2.ZERO:
		position += velocity * delta


func stop() -> void:
	velocity = Vector2.ZERO
