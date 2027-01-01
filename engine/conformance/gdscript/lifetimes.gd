# When objects are freed, and what they hear then.

class Counted:
	var label: String
	func _init(text: String):
		label = text
	func _notification(what: int):
		if what == NOTIFICATION_PREDELETE:
			print("  ", label, " is going")

class Plain extends Object:
	var held: Counted
	func _notification(what: int):
		if what == NOTIFICATION_PREDELETE:
			print("  plain is going, still holds ", held.label)

func pass_on(c: Counted) -> Counted:
	return c

func test():
	print("reassigned")
	var one := Counted.new("one")
	one = Counted.new("two")
	print(one.label)
	print("set to null")
	one = null
	print("in a scope")
	if true:
		var inner := Counted.new("inner")
		print(inner.label)
	print("out of the scope")
	print("passed on")
	var passed := pass_on(Counted.new("passed"))
	print(passed.label)
	passed = null
	print("in an array")
	var list := [Counted.new("first"), Counted.new("second")]
	list.remove_at(0)
	list.clear()
	print("freed by hand")
	var plain := Plain.new()
	plain.held = Counted.new("held")
	plain.free()
	print(is_instance_valid(plain))
	print("captured")
	var captured := Counted.new("captured")
	var getter := func(): return captured.label
	captured = null
	print(getter.call())
	print("weak")
	var strong := Counted.new("strong")
	var weak: WeakRef = weakref(strong)
	print(weak.get_ref() == strong)
	strong = null
	print(weak.get_ref())
	print("end")
