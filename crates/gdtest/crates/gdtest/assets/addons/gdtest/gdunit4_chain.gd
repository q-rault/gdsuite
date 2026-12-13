class_name GdUnit4Chain
extends RefCounted

# GDUnit4 compat assertion chain.
# Self-contained: extends RefCounted directly to avoid cross-file inner-class
# inheritance issues in Godot's class cache. Reimplements GdtAssertionChain's
# base methods plus all GDUnit4 aliases and typed-specific methods.
# Only accessible via GdTestCompatGdUnit; not part of the canonical Gdt API.

var _value: Variant
var _h: Object

func _init(value: Variant, harness: Object) -> void:
	_value = value
	_h = harness

func _fail(msg: String) -> void:
	if _h != null and _h.has_method("expect"):
		_h.expect(false, msg)

# gdUnit4 6.x array and dictionary asserts take their expected values as
# separate arguments (`contains_exactly(1, 2, 3)`) or as one array
# (`contains_exactly([1, 2, 3])`): one array-type argument is the expected
# array, anything else is the list of values, as gdUnit4's
# _extract_variadic_value. gdtest's trailing `msg` argument is kept for other
# values (strings, numbers, objects), where gdUnit4 takes a single argument.

static func _is_array_type(v: Variant) -> bool:
	var t := typeof(v)
	return t == TYPE_ARRAY or (t >= TYPE_PACKED_BYTE_ARRAY and t < TYPE_MAX)

static func _values(args: Array) -> Array:
	if args.size() == 1 and _is_array_type(args[0]):
		return Array(args[0])
	return args

# [expected, msg] for a call on a value that is not an array.
static func _single(args: Array) -> Array:
	return [args[0] if args.size() > 0 else null, String(args[1]) if args.size() > 1 else ""]

# gdUnit4's equality (GdObjects.equals): an argument matcher (an object with
# `is_match`, such as a user GdUnitArgumentMatcher) tests the other value;
# arrays and dictionaries compare element by element; two objects of the same
# class and script are equal when their properties are (and, for nodes, their
# children), so `RefCounted.new()` equals `RefCounted.new()`. Other values
# compare with `==`, ints and floats with each other.
static func _eq(a: Variant, b: Variant) -> bool:
	return _equals(a, b, [], 0)

static func _equals(a: Variant, b: Variant, seen: Array, depth: int) -> bool:
	if depth > 32:
		return false
	if Gdt._is_matcher(a):
		return a.is_match(b)
	if Gdt._is_matcher(b):
		return b.is_match(a)
	var ta := typeof(a)
	var tb := typeof(b)
	var numbers := [TYPE_INT, TYPE_FLOAT]
	if ta != tb and not (ta in numbers and tb in numbers) and ta != TYPE_STRING_NAME and tb != TYPE_STRING_NAME:
		return false
	match ta:
		TYPE_OBJECT:
			if a == b:
				return true
			if not is_instance_valid(a) or not is_instance_valid(b):
				return false
			# An object already being compared higher up: as gdUnit4, equal.
			if seen.has(a) or seen.has(b):
				return true
			seen.append(a)
			seen.append(b)
			var oa: Object = a
			var ob: Object = b
			if oa.get_class() != ob.get_class() or oa.get_script() != ob.get_script():
				return false
			return _equals(_properties(oa), _properties(ob), seen, depth + 1)
		TYPE_ARRAY:
			if a.size() != b.size():
				return false
			for i in a.size():
				if not _equals(a[i], b[i], seen, depth + 1):
					return false
			return true
		TYPE_DICTIONARY:
			if a.size() != b.size():
				return false
			for key: Variant in a:
				if not b.has(key) or not _equals(a[key], b[key], seen, depth + 1):
					return false
			return true
	return a == b

# The properties gdUnit4's GdObjects.obj2dict compares: every property but
# categories, scripts, callables and regexes; a node's children too.
static func _properties(obj: Object) -> Dictionary:
	var props := {}
	for prop in obj.get_property_list():
		if prop["usage"] == 0 or prop["usage"] & PROPERTY_USAGE_CATEGORY:
			continue
		var value: Variant = obj.get(prop["name"])
		if value is GDScript or value is Callable or value is RegEx:
			continue
		props[prop["name"]] = value
	if obj is Node:
		props["@children"] = (obj as Node).get_children()
	return props

# var_to_str, except for matchers: gdUnit4's GdUnitArgumentMatcher._to_string()
# asserts, so they are shown by class name.
static func _show(v: Variant) -> String:
	return Gdt._fmt(v) if Gdt._has_matcher(v) else var_to_str(v)

static func _array_has(arr: Array, item: Variant) -> bool:
	if not typeof(item) in [TYPE_OBJECT, TYPE_ARRAY, TYPE_DICTIONARY]:
		return item in arr
	return arr.any(func(e: Variant) -> bool: return _eq(e, item))

# ── Base GdtAssertionChain methods ────────────────────────────────────────────

func is_null(msg: String = "") -> Object:
	if _value != null:
		_fail(msg if msg != "" else "expected null, got %s" % var_to_str(_value))
	return self

func is_not_null(msg: String = "") -> Object:
	if _value == null:
		_fail(msg if msg != "" else "expected non-null value")
	return self

func is_true(msg: String = "") -> Object:
	if not _value:
		_fail(msg if msg != "" else "expected true, got %s" % var_to_str(_value))
	return self

func is_false(msg: String = "") -> Object:
	if _value:
		_fail(msg if msg != "" else "expected false, got %s" % var_to_str(_value))
	return self

func is_equal_to(expected: Variant, msg: String = "") -> Object:
	if not _eq(_value, expected):
		_fail(msg if msg != "" else "expected %s == %s" % [_show(_value), _show(expected)])
	return self

func is_not_equal_to(expected: Variant, msg: String = "") -> Object:
	if _eq(_value, expected):
		_fail(msg if msg != "" else "expected %s != %s" % [_show(_value), _show(expected)])
	return self

func is_greater_than(bound: Variant, msg: String = "") -> Object:
	if not (_value > bound):
		_fail(msg if msg != "" else "expected %s > %s" % [var_to_str(_value), var_to_str(bound)])
	return self

func is_less_than(bound: Variant, msg: String = "") -> Object:
	if not (_value < bound):
		_fail(msg if msg != "" else "expected %s < %s" % [var_to_str(_value), var_to_str(bound)])
	return self

func is_between(low: Variant, high: Variant, msg: String = "") -> Object:
	if not (_value >= low and _value <= high):
		_fail(msg if msg != "" else "expected %s in [%s, %s]" % [var_to_str(_value), var_to_str(low), var_to_str(high)])
	return self

func _value_len() -> int:
	if _value == null:
		return -1
	if _value is String:
		return (String(_value)).length()
	if _value is Array or _value is Dictionary:
		return _value.size()
	return -1

func has_size(expected: int, msg: String = "") -> Object:
	var sz: int = _value_len()
	if sz != expected:
		_fail(msg if msg != "" else "expected size %d, got %d" % [expected, sz])
	return self

func is_empty(msg: String = "") -> Object:
	var sz: int = _value_len()
	if sz != 0:
		_fail(msg if msg != "" else "expected empty collection, size was %d" % sz)
	return self

func is_not_empty(msg: String = "") -> Object:
	var sz: int = _value_len()
	if sz == 0:
		_fail(msg if msg != "" else "expected non-empty collection")
	return self

static func _type_check(v: Variant, klass: Variant) -> bool:
	return is_instance_of(v, klass)

func is_instance_of(klass: Variant, msg: String = "") -> Object:
	if not _type_check(_value, klass):
		_fail(msg if msg != "" else "expected instance of %s, got %s" % [str(klass), _value.get_class() if _value != null else "null"])
	return self

# contains/not_contains: arrays check every expected value, strings and others use `in`.
func contains(...args: Array) -> Object:
	if _value is Array:
		for item in _values(args):
			if not _array_has(_value, item):
				_fail("expected array to contain %s" % _show(item))
		return self
	var a := _single(args)
	if not (_value != null and a[0] in _value):
		_fail(a[1] if a[1] != "" else "expected %s to contain %s" % [var_to_str(_value), var_to_str(a[0])])
	return self

func not_contains(...args: Array) -> Object:
	if _value is Array:
		for item in _values(args):
			if _array_has(_value, item):
				_fail("expected array not to contain %s" % _show(item))
		return self
	var a := _single(args)
	if _value != null and a[0] in _value:
		_fail(a[1] if a[1] != "" else "expected %s not to contain %s" % [var_to_str(_value), var_to_str(a[0])])
	return self

func does_not_contain(item: Variant, msg: String = "") -> Object:
	return not_contains(item) if _value is Array else not_contains(item, msg)

# ── GDUnit4 chain aliases ─────────────────────────────────────────────────────

func is_equal(...args: Array) -> Object:
	if _value is Array:
		return is_equal_to(_values(args))
	var a := _single(args)
	return is_equal_to(a[0], a[1])

func is_not_equal(...args: Array) -> Object:
	if _value is Array:
		return is_not_equal_to(_values(args))
	var a := _single(args)
	return is_not_equal_to(a[0], a[1])

func is_greater(bound: Variant, msg: String = "") -> Object:
	return is_greater_than(bound, msg)

func is_greater_equal(bound: Variant, msg: String = "") -> Object:
	if not (_value >= bound):
		_fail(msg if msg != "" else "expected %s >= %s" % [var_to_str(_value), var_to_str(bound)])
	return self

func is_gte(bound: Variant, msg: String = "") -> Object:
	return is_greater_equal(bound, msg)

func is_less(bound: Variant, msg: String = "") -> Object:
	return is_less_than(bound, msg)

func is_less_equal(bound: Variant, msg: String = "") -> Object:
	if not (_value <= bound):
		_fail(msg if msg != "" else "expected %s <= %s" % [var_to_str(_value), var_to_str(bound)])
	return self

func is_lte(bound: Variant, msg: String = "") -> Object:
	return is_less_equal(bound, msg)

func is_instanceof(klass: Variant, msg: String = "") -> Object:
	if not _type_check(_value, klass):
		_fail(msg if msg != "" else "expected instance of %s, got %s" % [str(klass), _value.get_class() if _value != null else "null"])
	return self

# Any value, as in gdUnit4: Godot's is_same() (the same object, array or
# dictionary instance; equal value for other types).
func is_same(expected: Variant, msg: String = "") -> Object:
	if not is_same(_value, expected):
		_fail(msg if msg != "" else "expected same instance, got different objects")
	return self

func is_not_same(expected: Variant, msg: String = "") -> Object:
	if is_same(_value, expected):
		_fail(msg if msg != "" else "expected different instances, got same object")
	return self

func is_zero(msg: String = "") -> Object:
	if _value != 0:
		_fail(msg if msg != "" else "expected 0, got %s" % var_to_str(_value))
	return self

func is_not_zero(msg: String = "") -> Object:
	if _value == 0:
		_fail(msg if msg != "" else "expected non-zero value")
	return self

func is_negative(msg: String = "") -> Object:
	if not (_value < 0):
		_fail(msg if msg != "" else "expected negative value, got %s" % var_to_str(_value))
	return self

func is_not_negative(msg: String = "") -> Object:
	if _value < 0:
		_fail(msg if msg != "" else "expected non-negative value, got %s" % var_to_str(_value))
	return self

func is_in(collection: Variant, msg: String = "") -> Object:
	if not (_value in collection):
		_fail(msg if msg != "" else "expected %s to be in %s" % [var_to_str(_value), var_to_str(collection)])
	return self

func is_not_in(collection: Variant, msg: String = "") -> Object:
	if _value in collection:
		_fail(msg if msg != "" else "expected %s not to be in %s" % [var_to_str(_value), var_to_str(collection)])
	return self

func is_not_instanceof(klass: Variant, msg: String = "") -> Object:
	if _type_check(_value, klass):
		_fail(msg if msg != "" else "expected value NOT to be instance of %s" % str(klass))
	return self

# ── Int ───────────────────────────────────────────────────────────────────────

func is_even(msg: String = "") -> Object:
	if int(_value) % 2 != 0:
		_fail(msg if msg != "" else "expected even number, got %s" % var_to_str(_value))
	return self

func is_odd(msg: String = "") -> Object:
	if int(_value) % 2 != 1 and int(_value) % 2 != -1:
		_fail(msg if msg != "" else "expected odd number, got %s" % var_to_str(_value))
	return self

# ── Float / Vector (type-dispatched) ─────────────────────────────────────────

# `tolerance` is a float, or (gdUnit4's vector asserts) a vector holding the
# tolerance of each component.
func is_equal_approx(expected: Variant, tolerance: Variant = 1e-5, msg: String = "") -> Object:
	if (_value is Vector2 or _value is Vector3 or _value is Vector4) and typeof(tolerance) == typeof(_value):
		var diff: Variant = (_value - expected).abs()
		for i in (4 if diff is Vector4 else (3 if diff is Vector3 else 2)):
			if diff[i] > tolerance[i]:
				_fail(msg if msg != "" else "expected %s ≈ %s (tolerance %s)" % [_value, expected, tolerance])
				break
	elif _value is Vector2:
		var dist: float = (_value as Vector2).distance_to(expected)
		if dist > tolerance:
			_fail(msg if msg != "" else "expected %s ≈ %s" % [_value, expected])
	elif _value is Vector3:
		var dist: float = (_value as Vector3).distance_to(expected)
		if dist > tolerance:
			_fail(msg if msg != "" else "expected %s ≈ %s" % [_value, expected])
	else:
		var diff: float = absf(float(_value) - float(expected))
		if diff > tolerance:
			_fail(msg if msg != "" else "expected %s ≈ %s (tolerance %s, diff %s)" % [_value, expected, tolerance, diff])
	return self

func is_nan(msg: String = "") -> Object:
	var f := float(_value)
	if not (f != f):
		_fail(msg if msg != "" else "expected NaN, got %s" % var_to_str(_value))
	return self

func is_inf(msg: String = "") -> Object:
	var f := float(_value)
	if not (f == INF or f == -INF):
		_fail(msg if msg != "" else "expected Inf, got %s" % var_to_str(_value))
	return self

# ── String ────────────────────────────────────────────────────────────────────

func contains_ignoring_case(expected: String, msg: String = "") -> Object:
	if not (String(_value)).to_lower().contains(expected.to_lower()):
		_fail(msg if msg != "" else 'expected "%s" to contain "%s" (case-insensitive)' % [_value, expected])
	return self

func not_contains_ignoring_case(expected: String, msg: String = "") -> Object:
	if (String(_value)).to_lower().contains(expected.to_lower()):
		_fail(msg if msg != "" else 'expected "%s" not to contain "%s" (case-insensitive)' % [_value, expected])
	return self

func starts_with(expected: String, msg: String = "") -> Object:
	if not (String(_value)).begins_with(expected):
		_fail(msg if msg != "" else 'expected "%s" to start with "%s"' % [_value, expected])
	return self

func ends_with(expected: String, msg: String = "") -> Object:
	if not (String(_value)).ends_with(expected):
		_fail(msg if msg != "" else 'expected "%s" to end with "%s"' % [_value, expected])
	return self

# gdUnit4 takes a Comparator as the second argument: has_length(8, Comparator.GREATER_EQUAL).
# A string there is gdtest's failure message.
const _COMPARISONS := ["==", "<", "<=", ">", ">="]

func has_length(expected: int, comparator: Variant = 0) -> Object:
	var msg: String = comparator if comparator is String else ""
	var op: int = comparator if comparator is int else 0
	if op < 0 or op >= _COMPARISONS.size():
		_fail("has_length: comparator %s is not supported" % comparator)
		return self
	var length: int = (String(_value)).length() if _value != null else -1
	var ok: bool = [length == expected, length < expected, length <= expected,
			length > expected, length >= expected][op]
	if _value == null or not ok:
		_fail(msg if msg != "" else 'expected length %s %d, got %d for "%s"' % [_COMPARISONS[op], expected, length, _value])
	return self

# gdUnit4's object assert: the object is a valid, not freed, instance.
func is_valid(msg: String = "") -> Object:
	if not is_instance_valid(_value):
		_fail(msg if msg != "" else "expected a valid, not freed, object")
	return self

static func _lowered(arr: Array) -> Array:
	return arr.map(func(v: Variant) -> Variant: return v.to_lower() if v is String or v is StringName else v)

func is_equal_ignoring_case(...args: Array) -> Object:
	if _value is Array:
		var expected := _values(args)
		if _lowered(_value) != _lowered(expected):
			_fail("expected %s == %s (case-insensitive)" % [var_to_str(_value), var_to_str(expected)])
		return self
	var a := _single(args)
	if (String(_value)).to_lower() != String(a[0]).to_lower():
		_fail(a[1] if a[1] != "" else 'expected "%s" == "%s" (case-insensitive)' % [_value, a[0]])
	return self

func is_not_equal_ignoring_case(...args: Array) -> Object:
	if _value is Array:
		var expected := _values(args)
		if _lowered(_value) == _lowered(expected):
			_fail("expected %s != %s (case-insensitive)" % [var_to_str(_value), var_to_str(expected)])
		return self
	var a := _single(args)
	if (String(_value)).to_lower() == String(a[0]).to_lower():
		_fail(a[1] if a[1] != "" else 'expected "%s" != "%s" (case-insensitive)' % [_value, a[0]])
	return self

# ── Array ─────────────────────────────────────────────────────────────────────

func contains_exactly(...args: Array) -> Object:
	var expected := _values(args)
	var arr: Array = _value if _value is Array else []
	if not _eq(arr, expected):
		_fail("expected %s == %s (order matters)" % [_show(arr), _show(expected)])
	return self

func contains_exactly_in_any_order(...args: Array) -> Object:
	var expected := _values(args)
	var arr: Array = (_value if _value is Array else []).duplicate()
	var exp: Array = expected.duplicate()
	arr.sort()
	exp.sort()
	if arr != exp:
		_fail("expected %s to contain exactly %s (any order)" % [var_to_str(_value), var_to_str(expected)])
	return self

# ── Dict ──────────────────────────────────────────────────────────────────────

func contains_keys(...args: Array) -> Object:
	var d: Dictionary = _value if _value is Dictionary else {}
	for key in _values(args):
		if not d.has(key):
			_fail("expected dict to contain key %s" % var_to_str(key))
	return self

func not_contains_keys(...args: Array) -> Object:
	var d: Dictionary = _value if _value is Dictionary else {}
	for key in _values(args):
		if d.has(key):
			_fail("expected dict not to contain key %s" % var_to_str(key))
	return self

func contains_key_value(key: Variant, value: Variant, msg: String = "") -> Object:
	var d: Dictionary = _value if _value is Dictionary else {}
	if not d.has(key) or d[key] != value:
		_fail(msg if msg != "" else "expected dict[%s] == %s" % [var_to_str(key), var_to_str(value)])
	return self
