class_name GdTestCompatGdUnit
extends Node

const GDUNIT4_CHAIN := preload("res://addons/gdtest/gdunit4_chain.gd")

# GdTestCompatGdUnit — compatibility base class for tests written in GDUnit4 style.
#
# Like GdUnitTestSuite, it is a Node: tests can call add_child(), get_tree().
#
# Migration from GDUnit4: replace `extends GdUnitTestSuite` with
# `extends GdTestCompatGdUnit`. Lifecycle hooks and assertions map as follows:
#
#   GDUnit4               → gdtest
#   before() / after()    → suite-level (before_all / after_all aliases)
#   before_test()         → before_each alias
#   after_test()          → after_each alias
#   assert_str(v)…        → typed fluent asserters returning _GdUnit4Chain
#   assert_signal(node)… → GdtSignalAssert (fluent, 1-arg — different from GdTest.assert_signal)
#   auto_free(obj)        → Gdt.autoref(obj)
#
# Not supported (see Linear tickets):
#   @GdUnitMock, @GdUnitTestParameters, fuzz_*

# gdUnit4's Comparator values, for assert_str(s).has_length(8, Comparator.GREATER_EQUAL).
enum Comparator { EQUAL, LESS_THAN, LESS_EQUAL, GREATER_THAN, GREATER_EQUAL, BETWEEN_EQUAL, NOT_BETWEEN_EQUAL }

func _h() -> Object:
	return Engine.get_meta("gdt_harness") if Engine.has_meta("gdt_harness") else null

# ── Typed asserters (GDUnit4 primary API) ─────────────────────────────────────

func assert_that(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_bool(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_int(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_float(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_str(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

# type_check is accepted for gdUnit4 code; gdtest checks the value as it is.
func assert_array(value: Variant, _type_check := true) -> Object:
	# Packed arrays become Arrays, as gdUnit4's (and the old typed) parameter did.
	if value != null and typeof(value) >= TYPE_PACKED_BYTE_ARRAY and typeof(value) < TYPE_MAX:
		value = Array(value)
	return GDUNIT4_CHAIN.new(value, _h())

func assert_dict(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_object(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_vector2(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

func assert_vector3(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

# gdUnit4 4.x+ name for any Vector2/3/4 (and their int variants).
func assert_vector(value: Variant) -> Object:
	return GDUNIT4_CHAIN.new(value, _h())

# Signal asserter, gdUnit4 style: `await assert_signal(obj).wait_until(ms).is_emitted("sig", args...)`.
# It sees emissions recorded since monitor_signals(obj), then waits for one up
# to the timeout (2 s by default). This differs from GdTest.assert_signal(node, sig, timeout_ms).
# As in gdUnit4, each is_emitted / is_not_emitted then consumes the recorded
# emissions of that signal its arguments match: a later assertion no longer sees them.
func assert_signal(instance: Object) -> CompatSignalAssert:
	if not _monitored.has(instance.get_instance_id()):
		monitor_signals(instance)
	return CompatSignalAssert.new(instance, _monitored[instance.get_instance_id()])

# instance id -> {signal name: [args of each emission]}
var _monitored := {}

# Records every signal `source` emits from now on, for assert_signal().
func monitor_signals(source: Object, _auto_free := true) -> Object:
	var record := {}
	_monitored[source.get_instance_id()] = record
	for info in source.get_signal_list():
		var sig_name: String = info.name
		record[sig_name] = []
		source.connect(sig_name, func(...args: Array) -> void: record[sig_name].append(args))
	return source

class CompatSignalAssert:
	extends RefCounted
	var _source: Object
	var _record: Dictionary
	var _timeout_ms := 2000

	func _init(source: Object, record: Dictionary) -> void:
		_source = source
		_record = record

	func wait_until(timeout_ms := 2000) -> CompatSignalAssert:
		_timeout_ms = timeout_ms
		return self

	func is_signal_exists(signal_name: String) -> CompatSignalAssert:
		Gdt.expect(_source.has_signal(signal_name), "expected %s to have signal '%s'" % [_source, signal_name])
		return self

	# The expected arguments come one by one (`is_emitted("sig", a, b)`) or, in
	# the older syntax gdUnit4 still takes, as one array (`is_emitted("sig", [a, b])`).
	# The signal is its name or the Signal itself.
	func is_emitted(signal_ref: Variant, ...signal_args: Array) -> CompatSignalAssert:
		var signal_name := _signal_name(signal_ref)
		var args := _wrap_arguments(signal_args)
		var deadline := Time.get_ticks_msec() + _timeout_ms
		while not _seen(signal_name, args) and Time.get_ticks_msec() < deadline:
			await (Engine.get_main_loop() as SceneTree).process_frame
		Gdt.expect(_seen(signal_name, args), "expected signal '%s'%s to be emitted within %d ms" % [signal_name, _args_text(args), _timeout_ms])
		_consume(signal_name, args)
		return self

	func is_not_emitted(signal_ref: Variant, ...signal_args: Array) -> CompatSignalAssert:
		var signal_name := _signal_name(signal_ref)
		var args := _wrap_arguments(signal_args)
		var deadline := Time.get_ticks_msec() + _timeout_ms
		while not _seen(signal_name, args) and Time.get_ticks_msec() < deadline:
			await (Engine.get_main_loop() as SceneTree).process_frame
		Gdt.expect(not _seen(signal_name, args), "expected signal '%s'%s not to be emitted" % [signal_name, _args_text(args)])
		_consume(signal_name, args)
		return self

	static func _wrap_arguments(args: Array) -> Array:
		if not args.is_empty() and args[0] is Array:
			return args[0]
		return args

	static func _signal_name(signal_ref: Variant) -> String:
		return String((signal_ref as Signal).get_name()) if signal_ref is Signal else String(signal_ref)

	# No arguments match any emission; otherwise they must match one (matchers allowed).
	func _seen(signal_name: String, args: Array) -> bool:
		for emitted in _record.get(signal_name, []):
			if args.is_empty() or Gdt._args_match(emitted, args):
				return true
		return false

	# gdUnit4 (GdUnitSignalCollector.reset_received_signals) removes every recorded
	# emission the arguments match, not only the first, so two identical emissions
	# before one is_emitted are both gone afterwards.
	func _consume(signal_name: String, args: Array) -> void:
		var emitted: Array = _record.get(signal_name, [])
		for i in range(emitted.size() - 1, -1, -1):
			if args.is_empty() or Gdt._args_match(emitted[i], args):
				emitted.remove_at(i)

	func _args_text(args: Array) -> String:
		return "" if args.is_empty() else " with %s" % str(args)

# ── Flat assertions (GUT-compatible names, also available in GDUnit4) ─────────

func assert_eq(actual: Variant, expected: Variant, msg: String = "") -> bool:
	return Gdt.expect_eq(actual, expected, msg)

func assert_ne(actual: Variant, not_expected: Variant, msg: String = "") -> bool:
	return Gdt.expect_ne(actual, not_expected, msg)

func assert_true(cond: bool, msg: String = "") -> bool:
	return Gdt.expect_true(cond, msg)

func assert_false(cond: bool, msg: String = "") -> bool:
	return Gdt.expect_false(cond, msg)

func assert_null(value: Variant, msg: String = "") -> bool:
	return Gdt.expect_null(value, msg)

func assert_not_null(value: Variant, msg: String = "") -> bool:
	return Gdt.expect_not_null(value, msg)

func assert_gt(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_gt(actual, bound, msg)

func assert_gte(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_gte(actual, bound, msg)

func assert_lt(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_lt(actual, bound, msg)

func assert_lte(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_lte(actual, bound, msg)

func assert_almost_eq(actual: float, expected: float, tolerance: float = 1e-6, msg: String = "") -> bool:
	return Gdt.expect_approx(actual, expected, tolerance, msg)

func assert_between(value: Variant, low: Variant, high: Variant, msg: String = "") -> bool:
	return Gdt.assert_between(value, low, high, msg)

func assert_has(collection: Variant, value: Variant, msg: String = "") -> bool:
	return Gdt.assert_has(collection, value, msg)

func assert_not_has(collection: Variant, value: Variant, msg: String = "") -> bool:
	return Gdt.assert_not_has(collection, value, msg)

func assert_is(obj: Variant, klass: Variant, msg: String = "") -> bool:
	return Gdt.assert_is(obj, klass, msg)

func assert_file(path: String) -> Object:
	return Gdt.assert_file(path)

# gdUnit4's assert_error(callable): runs the callable and checks what it logged,
# such as `await assert_error(func(): node.run()).is_push_error("no target")`.
# The expected message is a string, or a matcher such as any_string().
# Not is_runtime_error(): gdtest fails a test on any script error, so the
# migrator flags it.
func assert_error(callable: Callable) -> CompatErrorAssert:
	return CompatErrorAssert.new(callable)

class CompatErrorAssert:
	extends RefCounted
	var _callable: Callable

	func _init(callable: Callable) -> void:
		_callable = callable

	func is_success() -> CompatErrorAssert:
		var entries := await _run()
		Gdt.expect(entries.is_empty(), "expected no error, got %s" % _list(entries))
		return self

	func is_push_error(expected: Variant) -> CompatErrorAssert:
		return await _expect_entry(Logger.ERROR_TYPE_ERROR, expected, "push_error()")

	func is_push_warning(expected: Variant) -> CompatErrorAssert:
		return await _expect_entry(Logger.ERROR_TYPE_WARNING, expected, "push_warning()")

	func _expect_entry(type: int, expected: Variant, what: String) -> CompatErrorAssert:
		var entries := await _run()
		var found := entries.any(func(e: Array) -> bool: return e[0] == type and _matches(e[1], expected))
		Gdt.expect(found, "expected %s with '%s', got %s" % [what, expected, _list(entries)])
		return self

	func _run() -> Array:
		if not _callable.is_valid():
			Gdt.fail("assert_error: invalid callable %s" % _callable)
			return []
		var logger := CompatErrorLogger.new()
		OS.add_logger(logger)
		await _callable.call()
		OS.remove_logger(logger)
		return logger.take()

	static func _matches(message: String, expected: Variant) -> bool:
		if expected is String or expected is StringName:
			return message == String(expected)
		return Gdt._args_match([message], [expected])

	static func _list(entries: Array) -> String:
		return "no error" if entries.is_empty() else ", ".join(entries.map(func(e: Array) -> String: return "'%s'" % e[1]))

# Records [error type, message] for what Godot logs; it may log from any thread.
class CompatErrorLogger:
	extends Logger
	var _mutex := Mutex.new()
	var _entries: Array = []

	func _log_error(
		_function: String,
		_file: String,
		_line: int,
		code: String,
		rationale: String,
		_editor_notify: bool,
		error_type: int,
		_script_backtrace: Array[ScriptBacktrace]
	) -> void:
		_mutex.lock()
		_entries.append([error_type, rationale if rationale != "" else code])
		_mutex.unlock()

	func take() -> Array:
		_mutex.lock()
		var entries := _entries
		_entries = []
		_mutex.unlock()
		return entries

# gdUnit4's assert_failure(callable): runs the assertions in `assertion` and
# checks whether they failed, such as
# `assert_failure(func(): assert_int(1).is_zero()).is_failed()`, without
# failing the test. Messages are gdtest's own, not gdUnit4's: has_message()
# compares gdtest's text, so the migrator flags these lines.
func assert_failure(assertion: Callable) -> CompatFailureAssert:
	var failure := CompatFailureAssert.new()
	var before := failure._start()
	assertion.call()
	return failure._finish(before)

# The same, for assertions that await.
func assert_failure_await(assertion: Callable) -> CompatFailureAssert:
	var failure := CompatFailureAssert.new()
	var before := failure._start()
	await assertion.call()
	return failure._finish(before)

class CompatFailureAssert:
	extends RefCounted
	var _messages: Array = []
	var _lines: Array = []

	static func _harness() -> Object:
		return Engine.get_meta("gdt_harness") if Engine.has_meta("gdt_harness") else null

	func _start() -> int:
		var h := _harness()
		return h.failure_count() if h != null else 0

	# Takes the failures recorded since `before` off the test.
	func _finish(before: int) -> CompatFailureAssert:
		var h := _harness()
		if h == null:
			return self
		_messages = h._current_failures.slice(before)
		_lines = h._current_details.slice(before).map(func(d: Dictionary) -> int: return d.get("line", -1))
		h.trim_failures(before)
		return self

	func is_success() -> CompatFailureAssert:
		Gdt.expect(_messages.is_empty(), "expected the assertion to succeed, it failed with '%s'" % _last())
		return self

	func is_failed() -> CompatFailureAssert:
		Gdt.expect(not _messages.is_empty(), "expected the assertion to fail, it succeeded")
		return self

	func has_line(expected: int) -> CompatFailureAssert:
		var line: int = _lines.back() if not _lines.is_empty() else -1
		Gdt.expect(line == expected, "expected the assertion to fail on line %d, got %d" % [expected, line])
		return self

	func has_message(expected: String) -> CompatFailureAssert:
		is_failed()
		Gdt.expect(_normalized(_last()) == _normalized(expected),
				"expected failure message '%s', got '%s'" % [expected, _last()])
		return self

	func contains_message(expected: String) -> CompatFailureAssert:
		Gdt.expect(_normalized(_last()).contains(_normalized(expected)),
				"expected failure message containing '%s', got '%s'" % [expected, _last()])
		return self

	func starts_with_message(expected: String) -> CompatFailureAssert:
		Gdt.expect(_normalized(_last()).begins_with(_normalized(expected)),
				"expected failure message starting with '%s', got '%s'" % [expected, _last()])
		return self

	func _last() -> String:
		return String(_messages.back()) if not _messages.is_empty() else ""

	static func _normalized(text: String) -> String:
		return text.replace("\r", "").strip_edges()

func fail(msg: String = "explicit fail") -> void:
	Gdt.fail(msg)

func pending(msg: String = "not yet implemented") -> void:
	Gdt.pending(msg)

func skip(msg: String = "") -> void:
	Gdt.skip(msg)

# ── Utilities ─────────────────────────────────────────────────────────────────

# GDUnit4 equivalent of add_autofree / autoref.
func auto_free(obj: Object) -> Object:
	return Gdt.autoref(obj)

func add_child_autofree(node: Node) -> Node:
	return Gdt.add_child_autofree(node)

func instantiate_scene(packed: PackedScene) -> Node:
	return Gdt.instantiate_scene(packed)

func create_temp_dir(name: String) -> String:
	return Gdt.create_temp_dir(name)

func delete_temp_dir(name: String) -> void:
	Gdt.delete_temp_dir(name)

# gdUnit4: creates `file_name` in the temp folder `relative_path` (kept if it
# exists) and returns it opened with `mode`.
func create_temp_file(relative_path: String, file_name: String, mode: int = FileAccess.WRITE) -> FileAccess:
	var dir := Gdt._temp_dir_path(relative_path)
	DirAccess.make_dir_recursive_absolute(dir)
	return FileAccess.open(dir.path_join(file_name), mode)

# gdUnit4's runner: a scene path or a PackedScene, `runner.scene()`, invoke(),
# get/set_property(), `await runner.simulate_frames(n)`, await_signal(). Input
# simulation goes to gdtest's SceneRunner under the names the migrator uses.
func scene_runner(scene: Variant, _verbose := false) -> CompatSceneRunner:
	var packed: PackedScene = load(scene) if scene is String else scene
	return CompatSceneRunner.new(SceneRunner.new(instantiate_scene(packed)))

class CompatSceneRunner:
	extends RefCounted
	var _runner: SceneRunner

	func _init(runner: SceneRunner) -> void:
		_runner = runner

	func scene() -> Node:
		return _runner.scene

	func invoke(name: String, ...args: Array) -> Variant:
		return _runner.scene.callv(name, args)

	func get_property(name: String) -> Variant:
		return _runner.scene.get(name)

	func set_property(name: String, value: Variant) -> bool:
		if not name in _runner.scene:
			return false
		_runner.scene.set(name, value)
		return true

	func find_child(name: String, recursive := true, owned := false) -> Node:
		return _runner.scene.find_child(name, recursive, owned)

	# Each frame runs a process and a physics step, as frames do in a game.
	func simulate_frames(frames: int, _delta_milli: int = -1) -> CompatSceneRunner:
		var tree := Engine.get_main_loop() as SceneTree
		for _i in frames:
			await tree.process_frame
			await tree.physics_frame
		return self

	func await_signal(signal_name: String, args := [], timeout := 2000) -> void:
		var emitted := []
		var on_emit := func(...got: Array) -> void: emitted.append(got)
		_runner.scene.connect(signal_name, on_emit)
		var deadline := Time.get_ticks_msec() + timeout
		var seen := func() -> bool: return emitted.any(func(e): return args.is_empty() or Gdt._args_match(e, args))
		while not seen.call() and Time.get_ticks_msec() < deadline:
			await (Engine.get_main_loop() as SceneTree).process_frame
		_runner.scene.disconnect(signal_name, on_emit)
		Gdt.expect(seen.call(), "expected signal '%s' within %d ms" % [signal_name, timeout])

	func simulate_key_pressed(key: Key, modifiers: int = 0) -> void:
		_runner.simulate_key_pressed(key, modifiers)

	func simulate_key_released(key: Key) -> void:
		_runner.simulate_key_released(key)

	func simulate_action_pressed(action: String) -> void:
		_runner.simulate_action_pressed(action)

	func simulate_action_released(action: String) -> void:
		_runner.simulate_action_released(action)

	func simulate_mouse_move(position: Vector2) -> void:
		_last_mouse_position = position
		_runner.simulate_mouse_move(position)

	func simulate_mouse_button_pressed(button: MouseButton, position: Vector2 = Vector2.ZERO) -> void:
		_runner.simulate_mouse_button_pressed(button, position)

	func simulate_mouse_button_released(button: MouseButton, position: Vector2 = Vector2.ZERO) -> void:
		_runner.simulate_mouse_button_released(button, position)

	# ── Mouse position, animated moves and touch, as gdUnit4 6.2.3's runner ──

	# Where the last mouse event of the runner was sent; null before any.
	var _last_mouse_position: Variant = null
	# Moved by a Tween during an animated move or touch drag.
	var _tweened_mouse_position := Vector2.ZERO
	var _tweened_touch_position := Vector2.ZERO
	# Touch index -> where that touch is.
	var _touch_positions := {}

	func get_mouse_position() -> Vector2:
		if _last_mouse_position != null:
			return _last_mouse_position
		return _runner.scene.get_viewport().get_mouse_position()

	func get_global_mouse_position() -> Vector2:
		return (Engine.get_main_loop() as SceneTree).root.get_mouse_position()

	func set_mouse_position(position: Vector2) -> CompatSceneRunner:
		var ev := InputEventMouseMotion.new()
		ev.position = position
		ev.global_position = position
		_send_mouse(ev)
		return self

	# Moves the mouse by `relative` over `time` seconds, one motion event per
	# frame along a Tween of `trans_type`.
	func simulate_mouse_move_relative(relative: Vector2, time: float = 1.0, trans_type: Tween.TransitionType = Tween.TRANS_LINEAR) -> CompatSceneRunner:
		return await _animate_mouse_to(get_mouse_position() + relative, time, trans_type)

	func simulate_mouse_move_absolute(position: Vector2, time: float = 1.0, trans_type: Tween.TransitionType = Tween.TRANS_LINEAR) -> CompatSceneRunner:
		return await _animate_mouse_to(position, time, trans_type)

	# A tap: press then release at once.
	func simulate_screen_touch_pressed(index: int, position: Vector2, double_tap := false) -> CompatSceneRunner:
		simulate_screen_touch_press(index, position, double_tap)
		simulate_screen_touch_release(index)
		return self

	# With `input_devices/pointing/emulate_mouse_from_touch` (the default), a
	# touch also moves the mouse and presses its left button, as on a device.
	func simulate_screen_touch_press(index: int, position: Vector2, double_tap := false) -> CompatSceneRunner:
		if _emulate_mouse_from_touch():
			set_mouse_position(position)
			_mouse_button(MOUSE_BUTTON_LEFT, true)
		var ev := InputEventScreenTouch.new()
		ev.window_id = _runner.scene.get_window().get_window_id()
		ev.index = index
		ev.position = position
		ev.double_tap = double_tap
		ev.pressed = true
		_runner.scene.get_viewport().push_input(ev)
		_touch_positions[index] = position
		return self

	func simulate_screen_touch_release(index: int, double_tap := false) -> CompatSceneRunner:
		if _emulate_mouse_from_touch():
			_mouse_button(MOUSE_BUTTON_LEFT, false)
		var ev := InputEventScreenTouch.new()
		ev.window_id = _runner.scene.get_window().get_window_id()
		ev.index = index
		ev.position = get_screen_touch_drag_position(index)
		ev.pressed = false
		ev.double_tap = double_tap
		_runner.scene.get_viewport().push_input(ev)
		return self

	# Drags touch `index` by `relative` over `time` seconds, then lifts it.
	func simulate_screen_touch_drag_relative(index: int, relative: Vector2, time: float = 1.0, trans_type: Tween.TransitionType = Tween.TRANS_LINEAR) -> CompatSceneRunner:
		return await _drag_touch_to(index, get_screen_touch_drag_position(index) + relative, time, trans_type)

	func simulate_screen_touch_drag_absolute(index: int, position: Vector2, time: float = 1.0, trans_type: Tween.TransitionType = Tween.TRANS_LINEAR) -> CompatSceneRunner:
		return await _drag_touch_to(index, position, time, trans_type)

	# Touches at `position`, drags to `drop_position` over `time` seconds and lifts.
	func simulate_screen_touch_drag_drop(index: int, position: Vector2, drop_position: Vector2, time: float = 1.0, trans_type: Tween.TransitionType = Tween.TRANS_LINEAR) -> CompatSceneRunner:
		simulate_screen_touch_press(index, position)
		return await _drag_touch_to(index, drop_position, time, trans_type)

	# One drag event of touch `index` to `position`. As in gdUnit4 6.2.3, its
	# `relative` is the previous position minus the new one.
	func simulate_screen_touch_drag(index: int, position: Vector2) -> CompatSceneRunner:
		if _emulate_mouse_from_touch():
			_move_mouse(position)
		var ev := InputEventScreenDrag.new()
		ev.window_id = _runner.scene.get_window().get_window_id()
		ev.index = index
		ev.position = position
		ev.relative = _touch_positions.get(index, position) - position
		ev.velocity = ev.relative / _process_delta()
		ev.pressure = 1.0
		_touch_positions[index] = position
		_runner.scene.get_viewport().push_input(ev)
		return self

	# Where touch `index` was pressed or last dragged by simulate_screen_touch_drag().
	# As in gdUnit4, the animated drags do not move it.
	func get_screen_touch_drag_position(index: int) -> Vector2:
		if _touch_positions.has(index):
			return _touch_positions[index]
		push_error("No touch drag position for index '%d' is set!" % index)
		return Vector2.ZERO

	func _emulate_mouse_from_touch() -> bool:
		return ProjectSettings.get_setting("input_devices/pointing/emulate_mouse_from_touch", true)

	func _process_delta() -> float:
		return (Engine.get_main_loop() as SceneTree).root.get_process_delta_time()

	func _send_mouse(ev: InputEventMouse) -> void:
		ev.button_mask = Input.get_mouse_button_mask()
		_last_mouse_position = ev.position
		Input.parse_input_event(ev)
		Input.flush_buffered_events()

	func _move_mouse(position: Vector2) -> void:
		var ev := InputEventMouseMotion.new()
		ev.position = position
		ev.global_position = position
		ev.relative = position - get_mouse_position()
		_send_mouse(ev)

	func _mouse_button(button: MouseButton, pressed: bool) -> void:
		var ev := InputEventMouseButton.new()
		ev.button_index = button
		ev.pressed = pressed
		ev.position = get_mouse_position()
		ev.global_position = ev.position
		_send_mouse(ev)

	func _animate_mouse_to(target: Vector2, time: float, trans_type: Tween.TransitionType) -> CompatSceneRunner:
		var tree := Engine.get_main_loop() as SceneTree
		_tweened_mouse_position = get_mouse_position()
		tree.create_tween().tween_property(self, "_tweened_mouse_position", target, time).set_trans(trans_type)
		while not get_mouse_position().is_equal_approx(target):
			_move_mouse(_tweened_mouse_position)
			await tree.process_frame
		return self

	func _drag_touch_to(index: int, target: Vector2, time: float, trans_type: Tween.TransitionType) -> CompatSceneRunner:
		var tree := Engine.get_main_loop() as SceneTree
		var viewport := _runner.scene.get_viewport()
		var ev := InputEventScreenDrag.new()
		ev.window_id = _runner.scene.get_window().get_window_id()
		ev.index = index
		ev.position = get_screen_touch_drag_position(index)
		ev.pressure = 1.0
		_tweened_touch_position = ev.position
		tree.create_tween().tween_property(self, "_tweened_touch_position", target, time).set_trans(trans_type)
		while not _tweened_touch_position.is_equal_approx(target):
			if _emulate_mouse_from_touch():
				_move_mouse(ev.position)
			ev.relative = _tweened_touch_position - ev.position
			ev.velocity = ev.relative / _process_delta()
			ev.position = _tweened_touch_position
			viewport.push_input(ev.duplicate())
			await tree.process_frame
		if _emulate_mouse_from_touch():
			_move_mouse(target)
			_mouse_button(MOUSE_BUTTON_LEFT, false)
		var drop := InputEventScreenTouch.new()
		drop.window_id = ev.window_id
		drop.index = index
		drop.position = target
		drop.pressed = false
		viewport.push_input(drop)
		await tree.process_frame
		return self

# ── gdUnit4 awaits ────────────────────────────────────────────────────────────

func await_millis(timeout: int) -> void:
	await get_tree().create_timer(timeout / 1000.0).timeout

func await_idle_frame() -> void:
	await get_tree().process_frame

# Waits until `source` emits `signal_name` (with `args`, if given) and returns
# the emission's arguments; fails after `timeout` ms.
func await_signal_on(source: Object, signal_name: String, args: Array = [], timeout: int = 2000) -> Variant:
	var emitted := []
	var on_emit := func(...got: Array) -> void: emitted.append(got)
	source.connect(signal_name, on_emit)
	var deadline := Time.get_ticks_msec() + timeout
	var find_match := func() -> Variant:
		for e in emitted:
			if args.is_empty() or Gdt._args_match(e, args):
				return e
		return null
	while find_match.call() == null and Time.get_ticks_msec() < deadline:
		await get_tree().process_frame
	if source.is_connected(signal_name, on_emit):
		source.disconnect(signal_name, on_emit)
	var got: Variant = find_match.call()
	Gdt.expect(got != null, "expected signal '%s' within %d ms" % [signal_name, timeout])
	return null if got == null else (got[0] if got.size() == 1 else got)

# ── Async helpers ─────────────────────────────────────────────────────────────

func wait_physics_frames(n: int = 1) -> void:
	await Gdt.wait_physics_frames(n)

func wait_physics_seconds(seconds: float) -> void:
	await Gdt.wait_physics_seconds(seconds)

func wait_process_frame() -> void:
	await Gdt.wait_process_frame()

func wait_until(predicate: Callable, timeout_ms: float = 2000.0) -> void:
	await Gdt.wait_until(predicate, timeout_ms)

# ── Signal assertions (GUT-compatible style, also available here) ─────────────

func assert_signal_count(node: Object, sig: String, expected_count: int, timeout_ms: float = 1000.0) -> void:
	await Gdt.assert_signal_count(node, sig, expected_count, timeout_ms)

func assert_signal_with_args(node: Object, sig: String, expected_args: Array, timeout_ms: float = 1000.0) -> void:
	await Gdt.assert_signal_with_args(node, sig, expected_args, timeout_ms)

func assert_no_signal(node: Object, sig: String, timeout_ms: float = 200.0) -> void:
	await Gdt.assert_no_signal(node, sig, timeout_ms)

func watch_signal(obj: Object, signal_name: String) -> Object:
	return Gdt.watch_signal(obj, signal_name)

# ── Mocking / doubles ─────────────────────────────────────────────────────────

func mock_singleton(name: String) -> Object:
	return Gdt.mock_singleton(name)

# gdUnit4's mock modes. gdUnit4 6.2.3 declares RETURN_DEEP_STUB but does not
# implement it: such a mock returns defaults, as with RETURN_DEFAULTS (null for
# an object), and so does this one. CALL_REAL_FUNC calls the real methods that
# are not stubbed: a partial mock.
const RETURN_DEFAULTS := "RETURN_DEFAULTS"
const CALL_REAL_FUNC := "CALL_REAL_FUNC"
const RETURN_DEEP_STUB := "RETURN_DEEP_STUB"

# `mock(klass, mode)` as in gdUnit4; a bool second argument is gdtest's auto_free.
func mock(klass: GDScript, mock_mode: Variant = RETURN_DEFAULTS) -> Object:
	if mock_mode is bool:
		return Gdt.mock(klass, mock_mode)
	if mock_mode == CALL_REAL_FUNC:
		return Gdt.partial_mock(klass)
	return Gdt.mock(klass)

# A spy on an object, or (as in gdUnit4) on a Callable.
func spy(real: Variant, auto_free_obj: bool = true) -> Variant:
	if real is Callable:
		return CompatCallableSpy.new(real)
	return Gdt.spy(real, auto_free_obj)

# gdUnit4's spy on a Callable: an object with the Callable's methods that runs
# the callable and records each call, for `verify(cb_spy).call(42)`. As in
# gdUnit4 (CallableDoubler), callv() and call_deferred() are Object's own and
# are not recorded. bind(), bindv() and unbind() change the spied callable.
class CompatCallableSpy:
	extends RefCounted
	# What Gdt's doubles hold, so verify() and do_return() work on it.
	var __calls: Dictionary = {}
	var __stubs: Dictionary = {}
	var __stub_patterns: Array = []
	var __call_log: Array = []
	var __void_methods: Dictionary = {"rpc": true, "rpc_id": true}
	var __mode: Array = []
	var _cb: Callable

	func _init(cb: Callable) -> void:
		_cb = cb

	# [stubbed, value, made in stub or verify mode], as a generated double's __record.
	func __record(m: String, a: Array) -> Array:
		if not __mode.is_empty():
			var mode: Array = __mode
			__mode = []
			Gdt._double_mode(self, mode, m, a)
			return [false, null, true]
		if not __calls.has(m):
			__calls[m] = []
		__calls[m].append(a)
		__call_log.append([m, a])
		for p: Array in __stub_patterns:
			if p[0] == m and Gdt._args_match(a, p[1]):
				return [true, p[2], false]
		return [false, null, false]

	@warning_ignore("native_method_override")
	func call(...args: Array) -> Variant:
		var s := __record("call", args)
		if s[0] or s[2]:
			return s[1]
		return _cb.callv(args)

	func bind(...args: Array) -> Callable:
		if not __record("bind", args)[2]:
			_cb = _cb.bindv(args)
		return _cb

	func bindv(args: Array) -> Callable:
		if not __record("bindv", [args])[2]:
			_cb = _cb.bindv(args)
		return _cb

	func unbind(argcount: int) -> Callable:
		if not __record("unbind", [argcount])[2]:
			_cb = _cb.unbind(argcount)
		return _cb

	func rpc(...args: Array) -> void:
		if not __record("rpc", args)[2]:
			_cb.get_object().callv("rpc", [_cb.get_method()] + args)

	func rpc_id(peer_id: int, ...args: Array) -> void:
		if not __record("rpc_id", [peer_id] + args)[2]:
			_cb.get_object().callv("rpc_id", [peer_id, _cb.get_method()] + args)

	# The query methods: recorded, stubbed, or answered by the callable. In verify
	# or stub mode they return their type's zero value.
	func get_bound_arguments() -> Array:
		var s := __record("get_bound_arguments", [])
		if s[0]:
			return s[1]
		return [] if s[2] else _cb.get_bound_arguments()

	func get_bound_arguments_count() -> int:
		var s := __record("get_bound_arguments_count", [])
		if s[0]:
			return s[1]
		return 0 if s[2] else _cb.get_bound_arguments_count()

	func get_method() -> StringName:
		var s := __record("get_method", [])
		if s[0]:
			return s[1]
		return &"" if s[2] else _cb.get_method()

	func get_object() -> Object:
		var s := __record("get_object", [])
		if s[0]:
			return s[1]
		return null if s[2] else _cb.get_object()

	func get_object_id() -> int:
		var s := __record("get_object_id", [])
		if s[0]:
			return s[1]
		return 0 if s[2] else _cb.get_object_id()

	func hash() -> int:
		var s := __record("hash", [])
		if s[0]:
			return s[1]
		return 0 if s[2] else _cb.hash()

	func is_custom() -> bool:
		var s := __record("is_custom", [])
		if s[0]:
			return s[1]
		return false if s[2] else _cb.is_custom()

	func is_null() -> bool:
		var s := __record("is_null", [])
		if s[0]:
			return s[1]
		return false if s[2] else _cb.is_null()

	func is_standard() -> bool:
		var s := __record("is_standard", [])
		if s[0]:
			return s[1]
		return false if s[2] else _cb.is_standard()

	func is_valid() -> bool:
		var s := __record("is_valid", [])
		if s[0]:
			return s[1]
		return false if s[2] else _cb.is_valid()

func partial_mock(klass: GDScript, auto_free_obj: bool = true) -> Object:
	return Gdt.partial_mock(klass, auto_free_obj)

func stub(mock_obj: Object, method_name: String, value: Variant = null) -> void:
	Gdt.stub(mock_obj, method_name, value)

func stub_with_args(mock_obj: Object, method_name: String, args: Array, value: Variant = null) -> void:
	Gdt.stub_with_args(mock_obj, method_name, args, value)

func get_calls(mock_obj: Object, method_name: String) -> Array:
	return Gdt.get_calls(mock_obj, method_name)

func assert_called(mock_obj: Object, method_name: String, msg: String = "") -> bool:
	return Gdt.assert_called(mock_obj, method_name, msg)

func assert_not_called(mock_obj: Object, method_name: String, msg: String = "") -> bool:
	return Gdt.assert_not_called(mock_obj, method_name, msg)

func assert_call_count(mock_obj: Object, method_name: String, expected: int, msg: String = "") -> bool:
	return Gdt.assert_call_count(mock_obj, method_name, expected, msg)

func assert_called_with(mock_obj: Object, method_name: String, args: Array, msg: String = "") -> bool:
	return Gdt.assert_called_with(mock_obj, method_name, args, msg)

# ── Argument matchers (gdUnit4 names) ────────────────────────────────────────

# gdUnit4 mocks: `do_return(v).on(mock).method(args)` stubs that call (matchers
# allowed); `verify(mock, n).method(args)` checks it was made n times.
func do_return(value: Variant) -> CompatStubber:
	return CompatStubber.new(value)

class CompatStubber:
	extends RefCounted
	var _value: Variant

	func _init(value: Variant) -> void:
		_value = value

	# Variant, as in gdUnit4: `.on(cb_spy).call(x)` must not resolve to Object.call().
	func on(double: Object) -> Variant:
		double.__mode = ["stub", _value]
		return double

# Variant, as in gdUnit4: `verify(cb_spy).call(x)` must not resolve to Object.call().
func verify(double: Object, times := 1) -> Variant:
	double.__mode = ["verify", times]
	return double

func verify_no_interactions(double: Object) -> bool:
	var log: Array = double.__call_log
	return Gdt.expect(log.is_empty(), "expected no interactions with the mock, got %s" % str(log.map(func(c): return c[0])))

func any() -> Object:
	return Gdt.any()

func any_bool() -> Object:
	return Gdt.any_bool()

func any_int() -> Object:
	return Gdt.any_int()

func any_float() -> Object:
	return Gdt.any_float()

func any_string() -> Object:
	return Gdt.any_string()

func any_color() -> Object:
	return Gdt.any_of_type(TYPE_COLOR, "any_color()")

# Any Vector2, Vector2i, Vector3, Vector3i, Vector4 or Vector4i.
func any_vector() -> Object:
	const VECTORS := [TYPE_VECTOR2, TYPE_VECTOR2I, TYPE_VECTOR3, TYPE_VECTOR3I, TYPE_VECTOR4, TYPE_VECTOR4I]
	return Gdt.GdtMatcher.new(func(v: Variant) -> bool: return typeof(v) in VECTORS, "any_vector()")

func any_vector2() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR2, "any_vector2()")

func any_vector2i() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR2I, "any_vector2i()")

func any_vector3() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR3, "any_vector3()")

func any_vector3i() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR3I, "any_vector3i()")

func any_vector4() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR4, "any_vector4()")

func any_vector4i() -> Object:
	return Gdt.any_of_type(TYPE_VECTOR4I, "any_vector4i()")

func any_rect2() -> Object:
	return Gdt.any_of_type(TYPE_RECT2, "any_rect2()")

func any_plane() -> Object:
	return Gdt.any_of_type(TYPE_PLANE, "any_plane()")

func any_quat() -> Object:
	return Gdt.any_of_type(TYPE_QUATERNION, "any_quat()")

func any_aabb() -> Object:
	return Gdt.any_of_type(TYPE_AABB, "any_aabb()")

func any_basis() -> Object:
	return Gdt.any_of_type(TYPE_BASIS, "any_basis()")

func any_transform_2d() -> Object:
	return Gdt.any_of_type(TYPE_TRANSFORM2D, "any_transform_2d()")

func any_transform_3d() -> Object:
	return Gdt.any_of_type(TYPE_TRANSFORM3D, "any_transform_3d()")

func any_node_path() -> Object:
	return Gdt.any_of_type(TYPE_NODE_PATH, "any_node_path()")

func any_rid() -> Object:
	return Gdt.any_of_type(TYPE_RID, "any_rid()")

func any_object() -> Object:
	return Gdt.any_of_type(TYPE_OBJECT, "any_object()")

func any_dictionary() -> Object:
	return Gdt.any_of_type(TYPE_DICTIONARY, "any_dictionary()")

func any_array() -> Object:
	return Gdt.any_of_type(TYPE_ARRAY, "any_array()")

func any_packed_byte_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_BYTE_ARRAY, "any_packed_byte_array()")

func any_packed_int32_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_INT32_ARRAY, "any_packed_int32_array()")

func any_packed_int64_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_INT64_ARRAY, "any_packed_int64_array()")

func any_packed_float32_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_FLOAT32_ARRAY, "any_packed_float32_array()")

func any_packed_float64_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_FLOAT64_ARRAY, "any_packed_float64_array()")

func any_packed_string_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_STRING_ARRAY, "any_packed_string_array()")

func any_packed_vector2_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_VECTOR2_ARRAY, "any_packed_vector2_array()")

func any_packed_vector3_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_VECTOR3_ARRAY, "any_packed_vector3_array()")

func any_packed_color_array() -> Object:
	return Gdt.any_of_type(TYPE_PACKED_COLOR_ARRAY, "any_packed_color_array()")

# Matches an instance of `klass`: a script, a native class such as Node, or a class name.
func any_class(klass: Variant) -> Object:
	return Gdt.GdtMatcher.new(func(v: Variant) -> bool:
		if not v is Object:
			return false
		if klass is String or klass is StringName:
			return (v as Object).is_class(klass)
		return is_instance_of(v, klass), "any_class(<%s>)" % _class_label(klass))

static func _class_label(klass: Variant) -> String:
	if klass is Script:
		var gname := String((klass as Script).get_global_name())
		return gname if gname != "" else (klass as Script).resource_path.get_file()
	if klass is Object and (klass as Object).is_class("GDScriptNativeClass"):
		var instance: Object = klass.new()
		var cname := instance.get_class()
		if not instance is RefCounted:
			instance.free()
		return cname
	return str(klass)
