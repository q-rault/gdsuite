## A documentation comment, which no compiled script has.
class_name Part extends Node
"""A string that is a comment
on two lines"""

signal changed(from: int,
		to: int)
enum Kind { NONE, SMALL = 4,
	LARGE }

@export_range(0, 10,
	1) var level: int = 1:
	set(value):
		changed.emit(level, value); level = value


class Inner extends RefCounted:
	const NAME := &"inner"
	func _to_string() -> String: return "<%s>" % NAME


static func twice(x: Variant) -> Variant:
	return x * 2


class Base:
	var below = shown("below")
	static var shared = told("shared")

	func _init():
		print_stack()

	static func told(what):
		print_debug("static ", what)
		return what

	func shown(what):
		print(what); print_stack()
		return what


class Traced extends Base:
	var own = [1,
		shown("own")]
	var value:
		get:
			print_stack()
			return 1
		set(v):
			print_debug(v)

	func total(a, b):
		print_stack()
		return a + b
