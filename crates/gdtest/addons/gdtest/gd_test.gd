class_name GdTest
extends RefCounted

# GdTest — optional base class for gdtest test files.
#
# Provides the same assertion API as GUT (`assert_eq`, `assert_true`, …) so that
# migration from GUT is a single-line change: `extends GutTest` → `extends GdTest`.
# All assertion calls are identical; tree/async helpers are also compatible.
#
# ── Equality / comparison ─────────────────────────────────────────────────────

func assert_eq(actual: Variant, expected: Variant, msg: String = "") -> bool:
	return Gdt.expect_eq(actual, expected, msg)

func assert_ne(actual: Variant, not_expected: Variant, msg: String = "") -> bool:
	return Gdt.expect_ne(actual, not_expected, msg)

func assert_lt(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_lt(actual, bound, msg)

func assert_lte(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_lte(actual, bound, msg)

func assert_gt(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_gt(actual, bound, msg)

func assert_gte(actual: Variant, bound: Variant, msg: String = "") -> bool:
	return Gdt.expect_gte(actual, bound, msg)

func assert_almost_eq(actual: float, expected: float, tolerance: float = 1e-6, msg: String = "") -> bool:
	return Gdt.expect_approx(actual, expected, tolerance, msg)

func assert_approx(actual: float, expected: float, tolerance: float = 1e-6, msg: String = "") -> bool:
	return Gdt.expect_approx(actual, expected, tolerance, msg)

# ── Boolean / null ────────────────────────────────────────────────────────────

func assert_true(cond: bool, msg: String = "") -> bool:
	return Gdt.expect_true(cond, msg)

func assert_false(cond: bool, msg: String = "") -> bool:
	return Gdt.expect_false(cond, msg)

func assert_null(value: Variant, msg: String = "") -> bool:
	return Gdt.expect_null(value, msg)

func assert_not_null(value: Variant, msg: String = "") -> bool:
	return Gdt.expect_not_null(value, msg)

func assert_all(checks: Callable) -> bool:
	return Gdt.assert_all(checks)

func fail(msg: String = "explicit fail") -> void:
	Gdt.fail(msg)

func pending(msg: String = "not yet implemented") -> void:
	Gdt.pending(msg)

func skip(msg: String = "") -> void:
	Gdt.skip(msg)

# ── Scene tree helpers ────────────────────────────────────────────────────────

func add_child_autofree(node: Node) -> Node:
	return Gdt.add_child_autofree(node)

func instantiate_scene(packed: PackedScene) -> Node:
	return Gdt.instantiate_scene(packed)

func scene_runner(packed: PackedScene) -> SceneRunner:
	return SceneRunner.new(instantiate_scene(packed))

# ── Async helpers ─────────────────────────────────────────────────────────────

func wait_physics_frames(n: int = 1) -> void:
	await Gdt.wait_physics_frames(n)

func wait_physics_seconds(seconds: float) -> void:
	await Gdt.wait_physics_seconds(seconds)

func wait_process_frame() -> void:
	await Gdt.wait_process_frame()

func wait_until(predicate: Callable, timeout_ms: float = 2000.0) -> void:
	await Gdt.wait_until(predicate, timeout_ms)

func wait_while(predicate: Callable, timeout_ms: float = 2000.0) -> void:
	await Gdt.wait_while(predicate, timeout_ms)

func set_physics_delta(seconds: float) -> void:
	Gdt.set_physics_delta(seconds)

func reset_physics_delta() -> void:
	Gdt.reset_physics_delta()

# ── Collection / type / range / string ───────────────────────────────────

func assert_has(collection: Variant, value: Variant, msg: String = "") -> bool:
	return Gdt.assert_has(collection, value, msg)

func assert_not_has(collection: Variant, value: Variant, msg: String = "") -> bool:
	return Gdt.assert_not_has(collection, value, msg)

func assert_is(obj: Variant, klass: Variant, msg: String = "") -> bool:
	return Gdt.assert_is(obj, klass, msg)

func assert_between(value: Variant, low: Variant, high: Variant, msg: String = "") -> bool:
	return Gdt.assert_between(value, low, high, msg)

func assert_string_contains(haystack: String, needle: String, msg: String = "") -> bool:
	return Gdt.assert_string_contains(haystack, needle, msg)

func assert_string_starts_with(s: String, prefix: String, msg: String = "") -> bool:
	return Gdt.assert_string_starts_with(s, prefix, msg)

func assert_string_ends_with(s: String, suffix: String, msg: String = "") -> bool:
	return Gdt.assert_string_ends_with(s, suffix, msg)

func assert_file(path: String) -> Object:
	return Gdt.assert_file(path)

func create_temp_dir(name: String) -> String:
	return Gdt.create_temp_dir(name)

func delete_temp_dir(name: String) -> void:
	Gdt.delete_temp_dir(name)

# ── Godot spatial types ───────────────────────────────────────────────────

func assert_vec2_approx(a: Vector2, b: Vector2, tolerance: float = 1e-5, msg: String = "") -> bool:
	return Gdt.assert_vec2_approx(a, b, tolerance, msg)

func assert_vec3_approx(a: Vector3, b: Vector3, tolerance: float = 1e-5, msg: String = "") -> bool:
	return Gdt.assert_vec3_approx(a, b, tolerance, msg)

func assert_vec4_approx(a: Vector4, b: Vector4, tolerance: float = 1e-5, msg: String = "") -> bool:
	return Gdt.assert_vec4_approx(a, b, tolerance, msg)

func assert_color_approx(a: Color, b: Color, tolerance: float = 1e-5, msg: String = "") -> bool:
	return Gdt.assert_color_approx(a, b, tolerance, msg)

func assert_rect2_approx(a: Rect2, b: Rect2, tolerance: float = 1e-5, msg: String = "") -> bool:
	return Gdt.assert_rect2_approx(a, b, tolerance, msg)

# ── Signal assertions ─────────────────────────────────────────────────────

func assert_signal_count(node: Object, sig: String, expected_count: int, timeout_ms: float = 1000.0) -> void:
	await Gdt.assert_signal_count(node, sig, expected_count, timeout_ms)

func assert_signal_with_args(node: Object, sig: String, expected_args: Array, timeout_ms: float = 1000.0) -> void:
	await Gdt.assert_signal_with_args(node, sig, expected_args, timeout_ms)

func assert_signal(node: Object, sig: String, timeout_ms: float = 1000.0, context_fn: Callable = Callable()) -> void:
	await Gdt.assert_signal(node, sig, timeout_ms, context_fn)

func assert_no_signal(node: Object, sig: String, timeout_ms: float = 200.0) -> void:
	await Gdt.assert_no_signal(node, sig, timeout_ms)

# ── Snapshot assertions ────────────────────────────────────────────

func assert_snapshot(actual: Variant, name: String = "") -> bool:
	return Gdt.assert_snapshot(actual, name, get_script().resource_path)

# ── Mocking / doubles ─────────────────────────────────────────────────────

func mock_singleton(name: String) -> Object:
	return Gdt.mock_singleton(name)

func spy(real: Object, auto_free: bool = true) -> Object:
	return Gdt.spy(real, auto_free)

func partial_mock(klass: GDScript, auto_free: bool = true) -> Object:
	return Gdt.partial_mock(klass, auto_free)

func mock(klass: GDScript, auto_free: bool = true) -> Object:
	return Gdt.mock(klass, auto_free)

func stub(mock_obj: Object, method_name: String, value: Variant = null) -> void:
	Gdt.stub(mock_obj, method_name, value)

func stub_with_args(mock_obj: Object, method_name: String, args: Array, value: Variant = null) -> void:
	Gdt.stub_with_args(mock_obj, method_name, args, value)

func get_calls(mock_obj: Object, method_name: String) -> Array:
	return Gdt.get_calls(mock_obj, method_name)

func get_call_log(mock_obj: Object) -> Array:
	return Gdt.get_call_log(mock_obj)

# The last argument is a message, or (as in GUT) an Array of the arguments the
# call must have been made with.
func assert_called(mock_obj: Object, method_name: String, msg_or_args: Variant = "") -> bool:
	if msg_or_args is Array:
		return Gdt.assert_called_with(mock_obj, method_name, msg_or_args)
	return Gdt.assert_called(mock_obj, method_name, str(msg_or_args))

func assert_not_called(mock_obj: Object, method_name: String, msg_or_args: Variant = "") -> bool:
	if msg_or_args is Array:
		var count := _calls_with(mock_obj, method_name, msg_or_args)
		return Gdt.expect(count == 0, "expected '%s' not to have been called with %s" % [method_name, str(msg_or_args)])
	return Gdt.assert_not_called(mock_obj, method_name, str(msg_or_args))

func assert_call_count(mock_obj: Object, method_name: String, expected: int, msg_or_args: Variant = "") -> bool:
	if msg_or_args is Array:
		var count := _calls_with(mock_obj, method_name, msg_or_args)
		return Gdt.expect(count == expected, "expected '%s' called %d time(s) with %s, got %d" % [method_name, expected, str(msg_or_args), count])
	return Gdt.assert_call_count(mock_obj, method_name, expected, str(msg_or_args))

func _calls_with(mock_obj: Object, method_name: String, args: Array) -> int:
	var count := 0
	for call_args in Gdt.get_calls(mock_obj, method_name):
		if Gdt._args_match(call_args, args):
			count += 1
	return count

func assert_called_with(mock_obj: Object, method_name: String, args: Array, msg: String = "") -> bool:
	return Gdt.assert_called_with(mock_obj, method_name, args, msg)

func assert_called_in_order(mock_obj: Object, method_names: Array, msg: String = "") -> bool:
	return Gdt.assert_called_in_order(mock_obj, method_names, msg)

func assert_no_new_orphans(msg: String = "") -> bool:
	return Gdt.assert_no_new_orphans(msg)

# ── Push error / warning capture ────────────────────────────────────

# ── Sandbox / scenario testing ─────────────────────────────────────

func test_world() -> Object:
	return Gdt.test_world()

# ── Memory tracking + autoref scoping ──────────────────────────────

func autoref(obj: Object) -> Object:
	return Gdt.autoref(obj)

func current_heap_delta() -> int:
	return Gdt.current_heap_delta()

# ── Property / export assertions ────────────────────────────────────

func assert_exports(obj: Object, prop_name: String, type: int, msg: String = "") -> bool:
	return Gdt.assert_exports(obj, prop_name, type, msg)

func assert_property(obj: Object, prop_name: String, default_value: Variant, msg: String = "") -> bool:
	return Gdt.assert_property(obj, prop_name, default_value, msg)

func assert_readonly_property(obj: Object, prop_name: String, msg: String = "") -> bool:
	return Gdt.assert_readonly_property(obj, prop_name, msg)

func assert_property_with_range(obj: Object, prop_name: String, min_val: float, max_val: float, msg: String = "") -> bool:
	return Gdt.assert_property_with_range(obj, prop_name, min_val, max_val, msg)

func assert_push_error(text: String, msg: String = "") -> bool:
	return Gdt.assert_push_error(text, msg)

func assert_push_warning(text: String, msg: String = "") -> bool:
	return Gdt.assert_push_warning(text, msg)

func assert_no_push_error(msg: String = "") -> bool:
	return Gdt.assert_no_push_error(msg)

func assert_push_error_count(count: int, msg: String = "") -> bool:
	return Gdt.assert_push_error_count(count, msg)

func assert_push_warning_count(count: int, msg: String = "") -> bool:
	return Gdt.assert_push_warning_count(count, msg)

func assert_engine_error(text: String, msg: String = "") -> bool:
	return Gdt.assert_engine_error(text, msg)

func assert_engine_error_count(count: int, msg: String = "") -> bool:
	return Gdt.assert_engine_error_count(count, msg)

func get_errors() -> Array:
	return Gdt.get_errors()

func print_tracked_errors() -> void:
	for e in Gdt.get_errors():
		print(e.to_s())

# ── Signal watchers ─────────────────────────────────────────────────

func watch_signal(obj: Object, signal_name: String) -> Object:
	return Gdt.watch_signal(obj, signal_name)

func assert_emitted_before(obj_a: Object, sig_a: String, obj_b: Object, sig_b: String, msg: String = "") -> bool:
	return Gdt.assert_emitted_before(obj_a, sig_a, obj_b, sig_b, msg)

func assert_signal_order(steps: Array, msg: String = "") -> bool:
	return Gdt.assert_signal_order(steps, msg)

# ── GUT-style helpers ───────────────────────────────────────────────
# `gdtest migrate gut` keeps these GUT calls as they are: they behave as in
# GUT, so a migrated suite does not need restructuring.

func assert_does_not_have(collection: Variant, value: Variant, msg: String = "") -> bool:
	return Gdt.assert_not_has(collection, value, msg)

func get_tree() -> SceneTree:
	return Engine.get_main_loop() as SceneTree

# GUT checks signals after the fact: watch_signals(obj) records every signal
# `obj` emits from then on, and the assertions below read that record. (The
# `assert_signal*` helpers above wait for an emission still to come instead.)
# Each takes `(object, "signal_name", ...)` or, as GUT 9.3+, `(obj.signal_name, ...)`.
var _watched_signals := {}  # instance id -> {signal name: [args of each emission]}

func watch_signals(obj: Object) -> void:
	var record := {}
	_watched_signals[obj.get_instance_id()] = record
	for info in obj.get_signal_list():
		var sig_name: String = info.name
		record[sig_name] = []
		obj.connect(sig_name, func(...args: Array) -> void: record[sig_name].append(args))

func get_signal_emit_count(obj: Variant, sig: Variant = "") -> int:
	var emissions: Variant = _emissions(obj, sig)
	return -1 if emissions == null else emissions.size()

# The arguments of emission `index` (the last one by default), or null.
func get_signal_parameters(obj: Variant, sig: Variant = "", index: int = -1) -> Variant:
	var emissions: Variant = _emissions(obj, sig)
	if emissions == null or emissions.is_empty() or index >= emissions.size() or index < -emissions.size():
		return null
	return emissions[index]

func assert_signal_emitted(obj: Variant, sig: Variant = "", msg: String = "") -> bool:
	var what := _signal_label(obj, sig)
	return Gdt.expect(get_signal_emit_count(obj, sig) > 0, _signal_msg(obj, sig, msg, "expected %s to have been emitted" % what))

func assert_signal_not_emitted(obj: Variant, sig: Variant = "", msg: String = "") -> bool:
	var what := _signal_label(obj, sig)
	return Gdt.expect(get_signal_emit_count(obj, sig) == 0, _signal_msg(obj, sig, msg, "expected %s not to have been emitted" % what))

func assert_signal_emit_count(obj: Variant, sig: Variant, count: Variant = null, msg: String = "") -> bool:
	if obj is Signal:  # (signal, count, msg)
		msg = str(count) if count != null else ""
		count = sig
		sig = ""
	var got := get_signal_emit_count(obj, sig)
	return Gdt.expect(got == int(count), _signal_msg(obj, sig, msg, "expected %s to have been emitted %d time(s), got %d" % [_signal_label(obj, sig), int(count), got]))

func assert_signal_emitted_with_parameters(obj: Variant, sig: Variant, params: Variant = null, index: int = -1) -> bool:
	if obj is Signal:  # (signal, params, index)
		if params != null:
			index = int(params)
		params = sig
		sig = ""
	var got: Variant = get_signal_parameters(obj, sig, index)
	return Gdt.expect(got != null and got == params, _signal_msg(obj, sig, "", "expected %s to have been emitted with %s, got %s" % [_signal_label(obj, sig), str(params), str(got)]))

func assert_has_signal(obj: Object, sig: String, msg: String = "") -> bool:
	return Gdt.expect(obj.has_signal(sig), msg if msg != "" else "expected %s to have signal '%s'" % [obj, sig])

# Waits until `sig` is emitted or `max_time` seconds pass. Returns whether it was
# emitted; a timeout is not a failure (as in GUT).
func wait_for_signal(sig: Signal, max_time: float, _msg: String = "") -> bool:
	var fired := [false]
	var on_emit := func(..._args: Array) -> void: fired[0] = true
	sig.connect(on_emit)
	var deadline := Time.get_ticks_msec() + int(max_time * 1000.0)
	while not fired[0] and Time.get_ticks_msec() < deadline:
		await get_tree().process_frame
	if sig.is_connected(on_emit):
		sig.disconnect(on_emit)
	return fired[0]

func _emissions(obj: Variant, sig: Variant) -> Variant:
	var target: Object = obj.get_object() if obj is Signal else obj
	var sig_name: String = obj.get_name() if obj is Signal else str(sig)
	if target == null or not _watched_signals.has(target.get_instance_id()):
		return null
	return _watched_signals[target.get_instance_id()].get(sig_name, null)

func _signal_label(obj: Variant, sig: Variant) -> String:
	return "'%s'" % (obj.get_name() if obj is Signal else str(sig))

func _signal_msg(obj: Variant, sig: Variant, msg: String, default: String) -> String:
	if obj is Signal and sig is String and msg == "":
		msg = sig
	if _emissions(obj, sig) == null:
		return "%s (call watch_signals() on the object first)" % default
	return msg if msg != "" else default

# GUT's `ParameterFactory.named_parameters(names, values)`: one Dictionary per
# row, for `use_parameters()`.
class _ParameterFactory:
	static func named_parameters(names: Array, values: Array) -> Array:
		var named := []
		for row in values:
			var items: Array = row if row is Array else [row]
			var entry := {}
			for j in names.size():
				entry[names[j]] = items[j] if j < items.size() else null
			named.append(entry)
		return named

var ParameterFactory = _ParameterFactory
