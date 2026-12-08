extends GdTest


func test_coins_add_up() -> void:
	var player := Player.new()
	GameState.add_coins(player, 3)
	GameState.add_coins(player, 2)
	assert_eq(player.coins, 5)
	player.free()


func test_best_score_keeps_the_highest() -> void:
	var player := Player.new()
	GameState.add_coins(player, 7)
	assert_true(GameState.best_score >= 7)
	player.free()
