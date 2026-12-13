extends "res://addons/gdtest/gdunit4_compat.gd"

# gdUnit4 projects write their own argument matchers: classes extending
# GdUnitArgumentMatcher with an `is_match(value)` method. gdUnit4 asks the
# matcher wherever it compares an expected value (GdObjects.equals): in
# `is_equal`, and in mock `verify` / `do_return` arguments, at any depth of
# arrays. Its base `_to_string()` asserts, so messages must not call it.

const Target = preload("support/matcher_target.gd")

class _Action:
	extends RefCounted
	var amount: int
	func _init(a: int) -> void:
		amount = a

# Same shape as a GdUnitArgumentMatcher subclass, without needing gdUnit4.
class _ActionMatcher:
	extends RefCounted
	static var to_string_calls := 0
	var _amount: int
	func _init(a: int) -> void:
		_amount = a
	func is_match(value: Variant) -> bool:
		return value is _Action and value.amount == _amount
	func _to_string() -> String:
		to_string_calls += 1
		return ""

func before_test() -> void:
	_ActionMatcher.to_string_calls = 0

func after_test() -> void:
	assert_int(_ActionMatcher.to_string_calls).is_equal(0)

# Runs `body` and returns how many failures it recorded, then discards them.
func _failures_of(body: Callable) -> int:
	var h: Object = Engine.get_meta("gdt_harness")
	var before: int = h.failure_count()
	body.call()
	var n: int = h.failure_count() - before
	h.trim_failures(before)
	return n

func test_is_equal_with_a_custom_matcher() -> void:
	var action := _Action.new(5)
	assert_object(action).is_equal(_ActionMatcher.new(5))
	assert_object(action).is_not_equal(_ActionMatcher.new(6))
	assert_that(action).is_equal(_ActionMatcher.new(5))
	assert_array([action, _Action.new(2)]).is_equal([_ActionMatcher.new(5), _ActionMatcher.new(2)])
	assert_array([action]).contains_exactly(_ActionMatcher.new(5))
	assert_array([action]).contains(_ActionMatcher.new(5))
	assert_array([action]).not_contains(_ActionMatcher.new(4))
	assert_dict({"a": action}).is_equal({"a": _ActionMatcher.new(5)})

func test_is_equal_with_a_custom_matcher_fails_on_mismatch() -> void:
	var action := _Action.new(5)
	assert_int(_failures_of(func(): assert_object(action).is_equal(_ActionMatcher.new(6)))).is_equal(1)
	assert_int(_failures_of(func(): assert_object(action).is_not_equal(_ActionMatcher.new(5)))).is_equal(1)
	assert_int(_failures_of(func(): assert_array([action]).is_equal([_ActionMatcher.new(6)]))).is_equal(1)

func test_verify_with_a_custom_matcher() -> void:
	var target: Variant = mock(Target)
	target.apply_action(_Action.new(3))
	target.apply_all_actions([_Action.new(7)])
	verify(target, 1).apply_action(_ActionMatcher.new(3))
	verify(target, 0).apply_action(_ActionMatcher.new(4))
	verify(target, 1).apply_all_actions([_ActionMatcher.new(7)])
	verify(target, 0).apply_all_actions([_ActionMatcher.new(8)])
	verify(target, 1).apply_all_actions(any_array())
	assert_int(_failures_of(func(): verify(target, 1).apply_all_actions([_ActionMatcher.new(8)]))).is_equal(1)

func test_do_return_with_a_custom_matcher() -> void:
	var target: Variant = mock(Target)
	do_return(9).on(target).apply_action(_ActionMatcher.new(3))
	assert_int(target.apply_action(_Action.new(3))).is_equal(9)
	assert_int(target.apply_action(_Action.new(4))).is_equal(0)
