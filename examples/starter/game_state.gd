class_name GameState
extends RefCounted
## The run's score, kept between levels.

static var hud: Hud
static var best_score := 0


static func add_coins(player: Player, amount: int) -> void:
	player.coins += amount
	best_score = maxi(best_score, player.coins)
	if hud != null:
		hud.show_coins(player.coins)
