extends GdUnitTestSuite

const PLAYER_SCENE := "res://src/player.tscn"


func test_scene_has_health() -> void:
	var runner := scene_runner(PLAYER_SCENE)
	var player: Player = runner.scene()
	assert_object(player.get_node("Health")).is_not_null()
	assert_int(player.health.current).is_equal(100)


func test_move_uses_speed() -> void:
	var runner := scene_runner(PLAYER_SCENE)
	runner.invoke("move", Vector2.RIGHT, 0.5)
	assert_vector(runner.get_property("position")).is_equal_approx(Vector2(100, 0), Vector2(0.01, 0.01))


func test_keeps_moving_on_frames() -> void:
	var runner := scene_runner(PLAYER_SCENE)
	runner.invoke("move", Vector2.RIGHT, 0.0)
	await runner.simulate_frames(3)
	assert_float(runner.get_property("position").x).is_greater(0.0)


func test_speed_can_be_changed() -> void:
	var runner := scene_runner(PLAYER_SCENE)
	runner.set_property("speed", 10.0)
	runner.invoke("move", Vector2.DOWN, 1.0)
	assert_float(runner.get_property("position").y).is_equal_approx(10.0, 0.01)


func test_is_a_node2d() -> void:
	var player: Player = auto_free(load(PLAYER_SCENE).instantiate())
	assert_object(player).is_instanceof(Node2D)


func test_must_fail_wrong_position() -> void:
	var runner := scene_runner(PLAYER_SCENE)
	runner.invoke("move", Vector2.RIGHT, 1.0)
	assert_float(runner.get_property("position").x).is_equal_approx(5.0, 0.01)
