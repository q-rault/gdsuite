extends GdUnitTestSuite

# gdUnit4's SceneRunner touch and animated pointer helpers.

const TOUCH_PAD := "res://src/touch_pad.tscn"


func test_tap_presses_and_releases() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_pressed(0, Vector2(40, 30))
	await runner.simulate_frames(1)
	var pad: TouchPad = runner.scene()
	assert_int(pad.taps).is_equal(1)
	assert_bool(pad.touching[0]).is_false()
	assert_vector(pad.last_touch).is_equal(Vector2(40, 30))


func test_touch_press_holds_until_release() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(1, Vector2(10, 10))
	await runner.simulate_frames(1)
	var pad: TouchPad = runner.scene()
	assert_bool(pad.touching[1]).is_true()
	assert_vector(runner.get_screen_touch_drag_position(1)).is_equal(Vector2(10, 10))
	runner.simulate_screen_touch_release(1)
	await runner.simulate_frames(1)
	assert_bool(pad.touching[1]).is_false()


func test_double_tap() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_pressed(0, Vector2(5, 5), true)
	await runner.simulate_frames(1)
	assert_int((runner.scene() as TouchPad).double_taps).is_equal(1)


func test_touch_emulates_the_mouse() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(25, 15))
	await runner.simulate_frames(1)
	var pad: TouchPad = runner.scene()
	assert_bool(pad.mouse_down).is_true()
	assert_vector(runner.get_mouse_position()).is_equal(Vector2(25, 15))
	runner.simulate_screen_touch_release(0)
	await runner.simulate_frames(1)
	assert_bool(pad.mouse_down).is_false()


func test_drag_drop_moves_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	await runner.simulate_screen_touch_drag_drop(0, Vector2(0, 0), Vector2(60, 0), 0.2)
	var pad: TouchPad = runner.scene()
	assert_int(pad.drags).is_greater(1)
	# The drag events stop short of the drop, which the release reports.
	assert_float(pad.dragged.x).is_between(1.0, 60.0)
	assert_vector(pad.last_touch).is_equal(Vector2(60, 0))
	assert_bool(pad.touching[0]).is_false()


func test_drag_relative_from_the_touch() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(10, 10))
	await runner.simulate_screen_touch_drag_relative(0, Vector2(0, 30), 0.1)
	assert_vector((runner.scene() as TouchPad).last_touch).is_equal(Vector2(10, 40))


func test_drag_absolute() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(10, 10))
	await runner.simulate_screen_touch_drag_absolute(0, Vector2(50, 20), 0.1)
	assert_vector((runner.scene() as TouchPad).last_touch).is_equal(Vector2(50, 20))


func test_single_drag_event() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.simulate_screen_touch_press(0, Vector2(10, 10))
	runner.simulate_screen_touch_drag(0, Vector2(20, 10))
	await runner.simulate_frames(1)
	assert_int((runner.scene() as TouchPad).drags).is_equal(1)
	assert_vector(runner.get_screen_touch_drag_position(0)).is_equal(Vector2(20, 10))


func test_mouse_move_absolute_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.set_mouse_position(Vector2(0, 0))
	await runner.simulate_mouse_move_absolute(Vector2(100, 50), 0.2)
	var pad: TouchPad = runner.scene()
	assert_int(pad.mouse_moves).is_greater(2)
	assert_vector(pad.mouse_position).is_equal(Vector2(100, 50))
	assert_vector(runner.get_mouse_position()).is_equal(Vector2(100, 50))


func test_mouse_move_relative_over_time() -> void:
	var runner := scene_runner(TOUCH_PAD)
	runner.set_mouse_position(Vector2(10, 10))
	await runner.simulate_mouse_move_relative(Vector2(20, -5), 0.1, Tween.TRANS_QUAD)
	assert_vector(runner.get_mouse_position()).is_equal(Vector2(30, 5))


func test_must_fail_drag_ends_elsewhere() -> void:
	var runner := scene_runner(TOUCH_PAD)
	await runner.simulate_screen_touch_drag_drop(0, Vector2(0, 0), Vector2(60, 0), 0.1)
	assert_vector((runner.scene() as TouchPad).last_touch).is_equal(Vector2(0, 0))
