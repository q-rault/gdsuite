class_name Chest
extends Area2D
## Opens when the player walks into it, and drops its coins.
signal opened
@export var coins := 5
@export var coin_scene: PackedScene
var is_open = false


func _on_body_entered(body: Node2D) -> void:
	if is_open or not body is Player: return
	is_open = true
	for i in range(coins):
		var coin: Coin = coin_scene.instantiate()
		coin.position = Vector2(randf_range(-24, 24), -16)
		add_child(coin)
	$Sprite.play("open")
	opened.emit()
