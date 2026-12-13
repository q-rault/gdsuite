extends "res://addons/gdtest/gdunit4_compat.gd"

# ── Lifecycle hooks ────────────────────────────────────────────────────────────

var _suite_counter: int = 0
var _test_counter: int = 0

func before() -> void:
	_suite_counter += 1

func after() -> void:
	_suite_counter -= 1

func before_test() -> void:
	_test_counter += 1

func after_test() -> void:
	_test_counter -= 1

func test_lifecycle_suite_hooks_ran() -> void:
	assert_eq(_suite_counter, 1, "before() ran exactly once")

func test_lifecycle_per_test_hooks_ran() -> void:
	assert_eq(_test_counter, 1, "before_test() ran for this test")

# ── assert_that chain — GDUnit4 canonical names ────────────────────────────────

func test_chain_is_equal() -> void:
	assert_that(42).is_equal(42)
	assert_that("hello").is_equal("hello")

func test_chain_is_not_equal() -> void:
	assert_that(1).is_not_equal(2)

func test_chain_is_greater_and_less() -> void:
	assert_that(5).is_greater(3)
	assert_that(3).is_less(5)
	assert_that(5).is_greater_equal(5)
	assert_that(3).is_less_equal(3)
	assert_that(5).is_gte(4)
	assert_that(3).is_lte(4)

func test_chain_is_null_not_null() -> void:
	assert_that(null).is_null()
	assert_that(42).is_not_null()

func test_chain_is_zero_negative_positive() -> void:
	assert_that(0).is_zero()
	assert_that(1).is_not_zero()
	assert_that(-1).is_negative()
	assert_that(0).is_not_negative()
	assert_that(1).is_not_negative()

func test_chain_is_in_not_in() -> void:
	assert_that(2).is_in([1, 2, 3])
	assert_that(5).is_not_in([1, 2, 3])

func test_chain_not_contains() -> void:
	assert_that([1, 2, 3]).not_contains(4)
	assert_that([1, 2, 3]).does_not_contain(99)

func test_chain_instanceof() -> void:
	var r := RefCounted.new()
	assert_that(r).is_instanceof(RefCounted)
	assert_that(r).is_instance_of(RefCounted)

# ── Typed asserters ────────────────────────────────────────────────────────────

func test_assert_bool() -> void:
	assert_bool(true).is_true()
	assert_bool(false).is_false()
	assert_bool(true).is_equal(true)

func test_assert_int() -> void:
	assert_int(42).is_equal(42)
	assert_int(42).is_greater(40).is_less(50)
	assert_int(42).is_greater_equal(42).is_less_equal(42)
	assert_int(0).is_zero()
	assert_int(1).is_not_zero()
	assert_int(-5).is_negative()
	assert_int(5).is_not_negative()
	assert_int(4).is_even()
	assert_int(3).is_odd()
	assert_int(42).is_between(40, 50)

func test_assert_float() -> void:
	assert_float(3.14).is_equal_approx(3.14, 0.01)
	assert_float(3.14).is_greater(3.0)
	assert_float(0.0).is_zero()
	assert_float(-1.0).is_negative()

func test_assert_str() -> void:
	assert_str("hello world").contains("world")
	assert_str("hello").not_contains("bye")
	assert_str("hello").starts_with("he")
	assert_str("hello").ends_with("lo")
	assert_str("hello").has_length(5)
	assert_str("hello").is_equal("hello")
	assert_str("Hello").is_equal_ignoring_case("hello")
	assert_str("").is_empty()
	assert_str("x").is_not_empty()

func test_assert_array() -> void:
	assert_array([1, 2, 3]).contains([1, 3])
	assert_array([1, 2, 3]).not_contains([4, 5])
	assert_array([1, 2, 3]).contains_exactly([1, 2, 3])
	assert_array([3, 1, 2]).contains_exactly_in_any_order([1, 2, 3])
	assert_array([1, 2, 3]).has_size(3)
	assert_array([]).is_empty()
	assert_array([1]).is_not_empty()

func test_assert_dict() -> void:
	var d := {"a": 1, "b": 2}
	assert_dict(d).contains_keys(["a", "b"])
	assert_dict(d).not_contains_keys(["c"])
	assert_dict(d).contains_key_value("a", 1)
	assert_dict(d).has_size(2)

func test_assert_object() -> void:
	var r := RefCounted.new()
	assert_object(r).is_not_null()
	assert_object(r).is_instanceof(RefCounted)
	assert_object(null).is_null()

func test_assert_vector2() -> void:
	assert_vector2(Vector2(1.0, 2.0)).is_equal_approx(Vector2(1.0001, 2.0001), 0.01)
	assert_vector2(Vector2.ZERO).is_equal(Vector2.ZERO)

func test_assert_vector3() -> void:
	assert_vector3(Vector3(1.0, 2.0, 3.0)).is_equal_approx(Vector3(1.0001, 2.0001, 3.0001), 0.01)

# ── GDUnit4 legacy aliases still available ────────────────────────────────────

func test_flat_assertions_available() -> void:
	assert_eq(1, 1)
	assert_ne(1, 2)
	assert_true(true)
	assert_false(false)
	assert_null(null)
	assert_not_null(1)
	assert_gt(2, 1)
	assert_gte(2, 2)
	assert_lt(1, 2)
	assert_lte(1, 1)
	assert_between(5, 1, 10)
	assert_has([1, 2], 1)
	assert_almost_eq(1.0, 1.0 + 1e-10, 1e-6)

func test_auto_free() -> void:
	var obj := RefCounted.new()
	var same := auto_free(obj)
	assert_eq(same, obj)

func test_assert_file_and_temp_dir_utils() -> void:
	var dir_path := create_temp_dir("gdunit4_compat_fs")
	var file_path := dir_path.path_join("note.txt")
	var file := FileAccess.open(file_path, FileAccess.WRITE)
	file.store_string("hello gdtest")
	file.close()

	assert_file(dir_path).exists().is_directory()
	assert_file(file_path).exists().is_file().has_content("hello")

	delete_temp_dir("gdunit4_compat_fs")

func test_assert_file_empty_directory_and_file() -> void:
	var dir_path := create_temp_dir("gdunit4_compat_empty")
	var file_path := dir_path.path_join("empty.txt")
	var file := FileAccess.open(file_path, FileAccess.WRITE)
	file.close()

	assert_file(file_path).is_empty()

	delete_temp_dir("gdunit4_compat_empty")
	dir_path = create_temp_dir("gdunit4_compat_empty")
	assert_file(dir_path).is_empty()
	delete_temp_dir("gdunit4_compat_empty")

# ── gdUnit4 suites are Nodes ───────────────────────────────────────────────────

var _kept_child: Node

func test_suite_is_a_node_in_the_tree() -> void:
	assert_true(is_inside_tree(), "the suite is in the tree while a test runs")
	var child := Node.new()
	add_child(child)
	assert_eq(get_children().size(), 1)
	child.queue_free()

func test_suite_instance_survives_between_tests() -> void:
	# The suite has before(), so one instance serves the whole file and must
	# not be freed with the per-test container.
	assert_true(is_instance_valid(self))
	assert_true(is_inside_tree())

# ── Typed asserters accept null, like gdUnit4 ──────────────────────────────────

func test_typed_asserters_accept_null() -> void:
	assert_str(null).is_null()
	assert_array(null).is_null()
	assert_dict(null).is_null()
	assert_object(null).is_null()
	assert_int(null).is_null()
	assert_float(null).is_null()
	assert_bool(null).is_null()

func test_assert_vector() -> void:
	assert_vector(Vector2(1, 2)).is_equal(Vector2(1, 2))
	assert_vector(Vector3i(1, 2, 3)).is_not_equal(Vector3i.ZERO)

# ── Argument matchers ──────────────────────────────────────────────────────────

func test_argument_matchers() -> void:
	assert_true(any().matches(null))
	assert_true(any_bool().matches(true))
	assert_false(any_bool().matches(1))
	assert_true(any_vector().matches(Vector3.ONE))
	assert_false(any_vector().matches(1.0))
	assert_true(any_class(Node).matches(self))
	assert_false(any_class(Node).matches(RefCounted.new()))
	assert_true(any_class(GdTestCompatGdUnit).matches(self))

# gdUnit4 has an any_* matcher for each built-in type, shown by its call.
func test_argument_matchers_for_every_builtin_type() -> void:
	assert_true(any_vector().matches(Vector4i.ONE))
	assert_true(any_vector2i().is_match(Vector2i.ONE))
	assert_false(any_vector2i().is_match(Vector2.ONE))
	assert_true(any_vector3i().is_match(Vector3i.ONE))
	assert_true(any_vector4().is_match(Vector4.ONE))
	assert_true(any_vector4i().is_match(Vector4i.ONE))
	assert_true(any_rect2().is_match(Rect2()))
	assert_true(any_plane().is_match(Plane()))
	assert_true(any_quat().is_match(Quaternion()))
	assert_true(any_aabb().is_match(AABB()))
	assert_true(any_basis().is_match(Basis()))
	assert_true(any_transform_2d().is_match(Transform2D()))
	assert_true(any_transform_3d().is_match(Transform3D()))
	assert_true(any_node_path().is_match(^"a/b"))
	assert_true(any_rid().is_match(RID()))
	assert_true(any_packed_byte_array().is_match(PackedByteArray()))
	assert_true(any_packed_int32_array().is_match(PackedInt32Array()))
	assert_true(any_packed_int64_array().is_match(PackedInt64Array()))
	assert_true(any_packed_float32_array().is_match(PackedFloat32Array()))
	assert_true(any_packed_float64_array().is_match(PackedFloat64Array()))
	assert_true(any_packed_string_array().is_match(PackedStringArray()))
	assert_true(any_packed_vector2_array().is_match(PackedVector2Array()))
	assert_true(any_packed_vector3_array().is_match(PackedVector3Array()))
	assert_true(any_packed_color_array().is_match(PackedColorArray()))
	assert_false(any_packed_color_array().is_match([]))
	assert_str(str(any())).is_equal("any()")
	assert_str(str(any_int())).is_equal("any_int()")
	assert_str(str(any_vector())).is_equal("any_vector()")
	assert_str(str(any_packed_vector2_array())).is_equal("any_packed_vector2_array()")
	assert_str(str(any_class(Node))).is_equal("any_class(<Node>)")
	assert_str(str(any_class(GdTestCompatGdUnit))).is_equal("any_class(<GdTestCompatGdUnit>)")

func test_create_temp_file() -> void:
	var file := create_temp_file("compat_tmp", "a.txt")
	assert_not_null(file)
	file.store_string("x")
	var path := file.get_path_absolute()
	file.close()
	assert_eq(FileAccess.get_file_as_string(path), "x")
	delete_temp_dir("compat_tmp")

func test_assert_array_accepts_packed_arrays() -> void:
	assert_array(PackedStringArray(["a", "b"])).contains_exactly(["a", "b"])
	assert_array(PackedInt32Array()).is_empty()

# gdUnit4 6.x takes the expected values as separate arguments, or as one array.
func test_assert_array_variadic_expected_values() -> void:
	assert_array([1, 2, 3]).contains_exactly(1, 2, 3)
	assert_array([3, 1, 2]).contains_exactly_in_any_order(1, 2, 3)
	assert_array([1, 2, 3]).contains(1, 3)
	assert_array([1, 2, 3]).contains(2)
	assert_array([1, 2, 3]).not_contains(4, 5)
	assert_array([1, 2]).is_equal(1, 2)
	assert_array([1, 2]).is_not_equal(2, 1)
	assert_array(["A", "b"]).is_equal_ignoring_case("a", "B")
	assert_array(["A"]).is_not_equal_ignoring_case("b")
	assert_array([1, 2]).contains_exactly(PackedInt32Array([1, 2]))
	assert_array([1, 2], false).has_size(2)

func test_assert_dict_variadic_keys() -> void:
	var d := {"a": 1, "b": 2}
	assert_dict(d).contains_keys("a", "b")
	assert_dict(d).not_contains_keys("c", "d")

# Other values keep one expected value and gdtest's optional message.
func test_single_value_asserts_keep_the_message_argument() -> void:
	assert_str("hello").contains("ell", "custom message")
	assert_str("Hello").is_equal_ignoring_case("hELLO", "custom message")
	assert_int(3).is_equal(3, "custom message")
	assert_that({"a": 1}).is_equal({"a": 1})

class _Emitter:
	extends RefCounted
	signal hit(target: String, amount: int)

# gdUnit4's older syntax passes the expected signal arguments as one array, and
# the signal may be given as a Signal instead of its name.
func test_signal_args_as_one_array_and_signal_refs() -> void:
	var e := _Emitter.new()
	monitor_signals(e)
	# Each is_emitted consumes the emission it matched, so emit before each one.
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted("hit", "orc", 5)
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted("hit", ["orc", 5])
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted(e.hit, ["orc", 5])
	e.hit.emit("orc", 5)
	await assert_signal(e).wait_until(50).is_not_emitted("hit", ["orc", 6])
	await assert_signal(e).wait_until(50).is_not_emitted(e.hit, "elf", 5)

# As in gdUnit4, is_emitted consumes the emission it matched: a later
# is_not_emitted on the same arguments passes.
func test_is_emitted_consumes_the_matched_emission() -> void:
	var e := _Emitter.new()
	monitor_signals(e)
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted("hit", "orc", 5)
	await assert_signal(e).wait_until(50).is_not_emitted("hit", "orc", 5)
	await assert_signal(e).wait_until(50).is_not_emitted("hit", [any(), any()])

# Two is_emitted calls need two emissions, the second one after the first assertion.
func test_two_is_emitted_need_two_emissions() -> void:
	var e := _Emitter.new()
	monitor_signals(e)
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted("hit", "orc", 5)
	e.hit.emit("orc", 5)
	await assert_signal(e).is_emitted("hit", "orc", 5)
	var h := _h()
	var before: int = h.failure_count()
	await assert_signal(e).wait_until(50).is_emitted("hit", "orc", 5)
	var failed: bool = h.failure_count() > before
	h.trim_failures(before)
	assert_true(failed, "a third is_emitted without a third emission must fail")

# A match consumes every recorded emission with those arguments, not only the
# first (gdUnit4's reset_received_signals); other arguments stay recorded.
func test_is_emitted_consumes_every_matching_emission_only() -> void:
	var e := _Emitter.new()
	monitor_signals(e)
	e.hit.emit("orc", 5)
	e.hit.emit("orc", 5)
	e.hit.emit("elf", 3)
	await assert_signal(e).is_emitted("hit", "orc", 5)
	await assert_signal(e).wait_until(50).is_not_emitted("hit", "orc", 5)
	await assert_signal(e).is_emitted("hit", "elf", 3)

# monitor_signals starts a fresh record: earlier emissions are forgotten.
func test_monitor_signals_resets_the_record() -> void:
	var e := _Emitter.new()
	monitor_signals(e)
	e.hit.emit("orc", 5)
	monitor_signals(e)
	await assert_signal(e).wait_until(50).is_not_emitted("hit", "orc", 5)


# ── assert_error ───────────────────────────────────────────────────────────────

func _push_error_and_warning() -> void:
	push_error("compat push error")
	push_warning("compat push warning")

func test_assert_error_push_error_and_warning() -> void:
	await assert_error(_push_error_and_warning).is_push_error("compat push error")
	await assert_error(_push_error_and_warning).is_push_warning("compat push warning")
	await assert_error(func() -> void: push_error("from a lambda")).is_push_error(any_string())

func test_assert_error_is_success() -> void:
	await assert_error(func() -> void: pass).is_success()

func test_assert_error_awaits_a_coroutine() -> void:
	await assert_error(func() -> void:
		await get_tree().process_frame
		push_error("after a frame")).is_push_error("after a frame")

func test_assert_error_reports_mismatches() -> void:
	var h: Object = _h()
	var before: int = h.failure_count()
	await assert_error(func() -> void: push_error("actual")).is_push_error("expected")
	await assert_error(func() -> void: push_warning("only a warning")).is_push_error("only a warning")
	await assert_error(func() -> void: push_error("not silent")).is_success()
	var added: int = h.failure_count() - before
	h.trim_failures(before)
	assert_eq(added, 3, "each mismatch is one failure")

# ── spy() on a Callable ───────────────────────────────────────────────────────

func _join(a: Variant, b: Variant) -> String:
	return "%s.%s" % [a, b]

func test_spy_on_a_callable_records_calls() -> void:
	var cb_spy: Variant = spy(func(x: int) -> String: return "called %s" % x)
	assert_that(cb_spy.call(42)).is_equal("called 42")
	verify(cb_spy).call(42)
	verify(cb_spy, 0).call(23)
	assert_that(cb_spy.is_valid()).is_true()
	verify(cb_spy, 1).is_valid()

func test_spy_on_a_callable_binds() -> void:
	var cb_spy: Variant = spy(_join)
	cb_spy.bind(24)
	verify(cb_spy).bind(24)
	assert_array(cb_spy.get_bound_arguments()).contains_exactly([24])
	assert_that(cb_spy.call(42)).is_equal("42.24")
	assert_that(cb_spy.get_method()).is_equal("_join")
	assert_that(cb_spy.get_object()).is_same(self)
	assert_that(cb_spy.hash()).is_equal(_join.bind(24).hash())
	var unbound: Variant = spy(_join.bindv([1, 2]))
	unbound.unbind(1)
	assert_that(unbound.call("ignored")).is_equal("1.2")

func test_spy_on_a_callable_stubs_with_do_return() -> void:
	var cb_spy: Variant = spy(func(x: int) -> int: return x)
	do_return(7).on(cb_spy).call(any_int())
	assert_that(cb_spy.call(1)).is_equal(7)
	assert_that(spy(Callable()).is_null()).is_true()

# ── assert_failure() ──────────────────────────────────────────────────────────

func test_assert_failure_takes_the_failure_off_the_test() -> void:
	var h: Object = _h()
	var before: int = h.failure_count()
	assert_failure(func() -> void: assert_int(1).is_zero()) \
		.is_failed() \
		.contains_message("expected 0") \
		.starts_with_message("expected") \
		.has_message("expected 0, got 1")
	assert_failure(func() -> void: assert_int(0).is_zero()).is_success()
	assert_eq(h.failure_count(), before, "no failure left on the test")

func test_assert_failure_reports_the_line() -> void:
	var line: int = get_stack()[0].line + 1
	assert_failure(func() -> void: assert_bool(false).is_true()).has_line(line)

func test_assert_failure_reports_mismatches() -> void:
	var h: Object = _h()
	var before: int = h.failure_count()
	assert_failure(func() -> void: assert_int(0).is_zero()).is_failed()
	assert_failure(func() -> void: assert_int(1).is_zero()).is_success()
	assert_failure(func() -> void: assert_int(1).is_zero()).has_message("other")
	var added: int = h.failure_count() - before
	h.trim_failures(before)
	assert_eq(added, 3, "each mismatch is one failure")

func test_assert_failure_await() -> void:
	(await assert_failure_await(func() -> void:
		await get_tree().process_frame
		assert_str("abc").is_empty())).is_failed()

# ── has_length() with a Comparator, is_valid() ────────────────────────────────

func test_has_length_with_a_comparator() -> void:
	assert_str("password").has_length(8).has_length(8, Comparator.GREATER_EQUAL) \
		.has_length(32, Comparator.LESS_EQUAL).has_length(9, Comparator.LESS_THAN) \
		.has_length(7, Comparator.GREATER_THAN)
	assert_failure(func() -> void: assert_str("abc").has_length(4, Comparator.GREATER_EQUAL)) \
		.has_message('expected length >= 4, got 3 for "abc"')
	assert_failure(func() -> void: assert_str("abc").has_length(4, "custom")).has_message("custom")

func test_is_valid() -> void:
	var node := Node.new()
	assert_object(node).is_valid()
	node.free()
	assert_failure(func() -> void: assert_object(node).is_valid()).is_failed()
	assert_failure(func() -> void: assert_object(null).is_valid()).is_failed()

# ── is_equal() on objects compares their properties ──────────────────────────

class _Item:
	extends RefCounted
	var name: String
	var tags: Array
	var child: _Item

	func _init(item_name := "", item_tags := [], item_child: _Item = null) -> void:
		name = item_name
		tags = item_tags
		child = item_child

func test_is_equal_compares_objects_by_their_properties() -> void:
	assert_that(RefCounted.new()).is_equal(RefCounted.new())
	assert_object(_Item.new("a", [1], _Item.new("b"))).is_equal(_Item.new("a", [1.0], _Item.new("b")))
	assert_object(_Item.new("a")).is_not_equal(_Item.new("b"))
	assert_object(_Item.new("a", [], _Item.new("b"))).is_not_equal(_Item.new("a", [], _Item.new("c")))
	assert_object(_Item.new()).is_not_equal(RefCounted.new())
	assert_that(RefCounted.new()).is_not_equal(null)
	assert_array([_Item.new("a"), _Item.new("b")]).contains_exactly([_Item.new("a"), _Item.new("b")])
	assert_array([_Item.new("a"), _Item.new("b")]).contains([_Item.new("b")]).not_contains([_Item.new("c")])
	assert_dict({"k": _Item.new("a")}).is_equal({"k": _Item.new("a")})
	assert_that(true).is_not_equal(1)
	assert_that(1).is_equal(1.0)

func test_is_equal_on_objects_that_refer_to_each_other() -> void:
	var a := _Item.new("x")
	a.child = a
	var b := _Item.new("x")
	b.child = b
	assert_object(a).is_equal(b)
	a.child = null
	b.child = null

func test_is_same_takes_any_value() -> void:
	var d := {"a": 1}
	assert_dict(d).is_same(d).is_not_same({"a": 1})
	var arr := [1]
	assert_array(arr).is_same(arr).is_not_same([1])
	assert_that(3).is_same(3)
	assert_object(self).is_same(self).is_not_same(null)
