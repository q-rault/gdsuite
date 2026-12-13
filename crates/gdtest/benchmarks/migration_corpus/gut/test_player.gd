extends GutTest

const PlayerScene = preload("res://src/player.tscn")

var player: Player


func before_each():
	player = PlayerScene.instantiate()
	add_child_autofree(player)


func test_scene_has_health():
	assert_not_null(player.get_node("Health"))
	assert_eq(player.health.current, 100)


func test_move_uses_speed():
	player.move(Vector2.RIGHT, 0.5)
	assert_almost_eq(player.position.x, 100.0, 0.01)
	assert_almost_eq(player.position.y, 0.0, 0.01)


func test_moved_signal():
	watch_signals(player)
	player.move(Vector2.DOWN, 0.1)
	assert_signal_emitted(player, "moved")


func test_keeps_moving_on_physics_frames():
	player.move(Vector2.RIGHT, 0.0)
	await wait_physics_frames(3)
	assert_gt(player.position.x, 0.0)


func test_stop():
	player.move(Vector2.LEFT, 0.1)
	player.stop()
	var x := player.position.x
	await wait_physics_frames(2)
	assert_eq(player.position.x, x)


func test_is_a_node2d():
	assert_is(player, Node2D)


func test_must_fail_wrong_position():
	player.move(Vector2.RIGHT, 1.0)
	assert_almost_eq(player.position.x, 5.0, 0.01)
