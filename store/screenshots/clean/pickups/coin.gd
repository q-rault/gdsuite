class_name Coin
extends Area2D
## A coin: the player picks it up by touching it.

@export var value := 1


func _on_body_entered(body: Node2D) -> void:
	if body is Player:
		GameState.add_coins(body, value)
		queue_free()
