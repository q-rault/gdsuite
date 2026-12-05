class_name Slime
extends CharacterBody2D
## Hops toward the player when it sees them, and hurts on contact.

const DAMAGE := 15
const HOP_SPEED := 90.0

var target: Player
var hop_timer := 0.0


func _physics_process(delta: float) -> void:
	var start := global_position
	hop_timer -= delta
	if target != null and hop_timer <= 0.0:
		var side := signf(target.global_position.x - global_position.x)
		velocity.x = side * HOP_SPEED
		hop_timer = 1.2
	velocity += get_gravity() * delta
	move_and_slide()


func _on_body_entered(body: Node2D) -> void:
	if body is Player:
		body.take_damage(DAMAGE)


func _on_sight_entered(body: Node2D) -> void:
	if body is Player:
		target = body
