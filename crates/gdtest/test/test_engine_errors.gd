extends GdTest

# GUT's error assertions: on what Godot logged during the test, through a Logger.

func _divide(a: Variant, b: Variant) -> Variant:
	return a / b

func _harness() -> Object:
	return Engine.get_meta("gdt_harness")

# ── engine errors ─────────────────────────────────────────────────────────────

func test_expected_script_error_does_not_fail_the_test() -> void:
	_divide("one", 44)
	assert_engine_error("invalid operands")

func test_engine_error_count_handles_them() -> void:
	_divide(1, 0)
	_divide(2, 0)
	assert_engine_error_count(2)

func test_engine_error_of_the_engine() -> void:
	var missing: Node = get_tree().root.get_node_or_null("nope")
	assert_null(missing)
	Node.new().get_node("nope_either")
	assert_engine_error("node not found")

func test_each_engine_error_is_asserted_once() -> void:
	_divide(1, 0)
	assert_engine_error("division by zero")
	assert_false(_harness()._handle_tracked_error("engine", "division by zero"))

func test_engine_error_count_ignores_push_errors() -> void:
	push_error("not an engine error")
	assert_engine_error_count(0)
	assert_push_error("not an engine error")

# ── native push_error() / push_warning() ─────────────────────────────────────

func test_native_push_error_is_seen() -> void:
	push_error("SpecialText")
	assert_push_error("CIALtex")

func test_native_push_warning_is_seen() -> void:
	push_warning("Damage clamped to 0")
	assert_push_warning("clamped")

func test_push_error_count_counts_native_and_gdt() -> void:
	push_error("one")
	Gdt.push_error("two")
	assert_push_error_count(2)
	assert_push_warning_count(0)

func test_push_warning_count() -> void:
	push_warning("a")
	push_warning("b")
	assert_push_warning_count(2)

func test_push_error_regex_on_native() -> void:
	push_error("Player HP dropped to -5")
	assert_push_error("/HP dropped to -\\d+/")

func test_missing_native_push_error_is_not_found() -> void:
	push_error("something else")
	assert_false(_harness()._handle_tracked_error("push_error", "absent"))

# ── get_errors() ──────────────────────────────────────────────────────────────

func test_get_errors_lists_what_was_logged() -> void:
	push_warning("w")
	_divide(1, 0)
	var errors := get_errors()
	assert_eq(errors.size(), 2)
	assert_true(errors[0].is_push_warning())
	assert_true(errors[1].is_engine_error())
	# Handled by hand: the script error does not fail the test.
	errors[1].handled = true

func test_errors_do_not_leak_between_tests_a() -> void:
	push_error("from test a")

func test_errors_do_not_leak_between_tests_b() -> void:
	assert_eq(get_errors().size(), 0)
	assert_push_error_count(0)
