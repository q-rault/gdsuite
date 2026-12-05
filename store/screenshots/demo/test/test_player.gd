extends GdTest


func test_damage_lowers_health() -> void:
	var player := Player.new()
	player.take_damage(30)
	assert_eq(player.health, 70)
	player.free()


func test_health_never_goes_below_zero() -> void:
	var player := Player.new()
	player.take_damage(500)
	assert_eq(player.health, 0)
	player.free()


func test_heal_stops_at_max_health() -> void:
	var player := Player.new()
	player.take_damage(30)
	player.heal(50)
	assert_eq(player.health, Player.MAX_HEALTH)
	player.free()
