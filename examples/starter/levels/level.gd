extends Node2D
## A level: links the player to the HUD and the enemies, and opens the next
## level at the exit.

@export_file("*.tscn") var next_level: String

@onready var player: Player = $Player
@onready var hud: Hud = $Hud


func _ready() -> void:
	hud.follow(player)
	player.died.connect(_restart)
	for slime: Slime in find_children("*", "Slime"):
		slime.target = null


func coins_text(count: int) -> String:
	if count == 1:
		return "1 coin"
	else:
		return "%d coins" % count


func _restart() -> void:
	get_tree().reload_current_scene()


func _on_exit_reached(body: Node2D) -> void:
	if body == player and next_level != "":
		get_tree().change_scene_to_file(next_level)


func _on_slime_defeated(slime: Slime, by_player: bool) -> void:
	if by_player:
		var coins := 1
		if slime.target != null:
			if slime.target == player:
				if player.health < Player.MAX_HEALTH:
					coins += 1
		GameState.add_coins(player, coins)
