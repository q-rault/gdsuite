class_name Player
extends CharacterBody2D
## The knight the player moves through the keep.

signal health_changed(value: int)
signal died

const MAX_HEALTH := 100
const SPEED := 220.0
const JUMP_VELOCITY := -380.0

var health := MAX_HEALTH
var coins := 0

@onready var sprite: AnimatedSprite2D = $Sprite


func take_damage(amount: int) -> void:
	health = maxi(health - amount, 0)
	health_changed.emit(health)
	if health == 0:
		died.emit()


func heal(amount: int) -> void:
	health = mini(health + amount, MAX_HEALTH)
	health_changed.emit(health)


func _physics_process(delta: float) -> void:
	if not is_on_floor():
		velocity += get_gravity() * delta
	if Input.is_action_just_pressed("jump") and is_on_floor():
		velocity.y = JUMP_VELOCITY
	var direction := Input.get_axis("move_left", "move_right")
	velocity.x = direction * SPEED
	sprite.flip_h = direction < 0.0
	move_and_slide()
