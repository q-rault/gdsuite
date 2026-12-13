extends "res://addons/gdtest/gdunit4_compat.gd"

# gdUnit4's SceneRunner touch and animated pointer helpers, as gdUnit4 6.2.3.

const TOUCH_PAD := "res://test/support/touch_pad.tscn"

func test_tap() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_pressed(0, Vector2(40, 30))
	await runner.simulate_frames(1)
	var pad: Node = runner.scene()
	assert_int(pad.taps).is_equal(1)
	assert_bool(pad.touching[0]).is_false()
	assert_vector(pad.last_touch).is_equal(Vector2(40, 30))

func test_press_and_release_emulate_the_left_button() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(2, Vector2(25, 15))
	await runner.simulate_frames(1)
	var pad: Node = runner.scene()
	assert_bool(pad.touching[2]).is_true()
	assert_bool(pad.mouse_down).is_true()
	assert_vector(runner.get_mouse_position()).is_equal(Vector2(25, 15))
	runner.simulate_screen_touch_release(2)
	await runner.simulate_frames(1)
	assert_bool(pad.touching[2]).is_false()
	assert_bool(pad.mouse_down).is_false()

func test_double_tap() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_pressed(0, Vector2(5, 5), true)
	await runner.simulate_frames(1)
	assert_int(runner.scene().double_taps).is_equal(1)

func test_drag_drop_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	await runner.simulate_screen_touch_drag_drop(0, Vector2.ZERO, Vector2(60, 0), 0.2)
	var pad: Node = runner.scene()
	assert_int(pad.drags).is_greater(1)
	assert_vector(pad.last_touch).is_equal(Vector2(60, 0))
	assert_bool(pad.touching[0]).is_false()
	assert_bool(pad.mouse_down).is_false()

func test_drag_relative_and_absolute() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(10, 10))
	await runner.simulate_screen_touch_drag_relative(0, Vector2(0, 30), 0.1)
	assert_vector(runner.scene().last_touch).is_equal(Vector2(10, 40))
	runner.simulate_screen_touch_press(1, Vector2(10, 10))
	await runner.simulate_screen_touch_drag_absolute(1, Vector2(50, 20), 0.1)
	assert_vector(runner.scene().last_touch).is_equal(Vector2(50, 20))
	# As in gdUnit4, an animated drag leaves the touch's recorded position.
	assert_vector(runner.get_screen_touch_drag_position(1)).is_equal(Vector2(10, 10))

func test_single_drag_event() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(10, 10))
	runner.simulate_screen_touch_drag(0, Vector2(20, 10))
	await runner.simulate_frames(1)
	var pad: Node = runner.scene()
	assert_int(pad.drags).is_equal(1)
	# gdUnit4 6.2.3 sends the previous position minus the new one.
	assert_vector(pad.dragged).is_equal(Vector2(-10, 0))
	assert_vector(runner.get_screen_touch_drag_position(0)).is_equal(Vector2(20, 10))

func test_mouse_move_absolute_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.set_mouse_position(Vector2.ZERO)
	await runner.simulate_mouse_move_absolute(Vector2(100, 50), 0.2)
	var pad: Node = runner.scene()
	assert_int(pad.mouse_moves).is_greater(2)
	# The tween stops when Godot considers the position approximately equal.
	assert_bool(pad.mouse_position.is_equal_approx(Vector2(100, 50))).is_true()
	assert_bool(runner.get_mouse_position().is_equal_approx(Vector2(100, 50))).is_true()

func test_mouse_move_relative_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.set_mouse_position(Vector2(10, 10))
	await runner.simulate_mouse_move_relative(Vector2(20, -5), 0.1, Tween.TRANS_QUAD)
	assert_bool(runner.get_mouse_position().is_equal_approx(Vector2(30, 5))).is_true()
