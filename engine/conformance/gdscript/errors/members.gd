extends RefCounted

class NotArray:
	var kept := 1
	func _get_property_list():
		var number: Variant = 3
		return number

class Derived extends NotArray:
	var own := 1

class Untyped:
	func _get_property_list():
		return [{name = "a", type = TYPE_INT}, {name = "b"}, {type = 1}, 5, {name = "", type = 1},
				{name = "Group", type = TYPE_NIL, usage = PROPERTY_USAGE_GROUP}, {name = "", type = TYPE_NIL, usage = 64},
				{name = "c", type = 100}, {name = "d", type = -1}, {name = &"e", type = 2.0, usage = -1}]

class Fails:
	var kept := 1
	func _get_property_list():
		var nothing = null
		return nothing.list

class FailsTyped:
	var kept := 1
	func _get_property_list() -> Array[Dictionary]:
		var nothing = null
		return nothing.list

class FailsToValidate:
	var kept := 1
	func _validate_property(property):
		property.usage = 0
		property.nothing.more = 1


func show(object: Object) -> void:
	for property in object.get_property_list():
		if property.name != "script" and property.usage != PROPERTY_USAGE_CATEGORY:
			print(property)


func test() -> void:
	for script: GDScript in [NotArray, Derived, Untyped, Fails, FailsTyped, FailsToValidate]:
		print("---")
		show(script.new())
