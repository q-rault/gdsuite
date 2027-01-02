extends RefCounted
## What duplicating a resource copies, and events in files.

const ItemScript = preload("res://item.gd")

static func owner() -> ItemScript:
	var inner := ItemScript.new()
	inner.label = "inner"
	inner.list = [1, [2]]
	var item := ItemScript.new()
	item.label = "outer"
	item.resource_name = "named"
	item.hidden = 5
	item.list = [inner, {"a": inner}, load("res://folder/shared.tres")]
	item.table = {inner: [inner]}
	item.next = inner
	item.others = [inner, null]
	item.bytes = PackedByteArray([1, 2])
	item.script_file = ItemScript
	item.set_meta("list", [inner])
	return item

static func say(title: String, item: ItemScript, copy: ItemScript) -> void:
	print(title, " ", copy.label, " ", copy.hidden, " ", copy.resource_name, " ", copy.counted, " ", copy.changes, " ", copy.script_file == ItemScript)
	print("  ", is_same(item.list, copy.list), is_same(item.table, copy.table), is_same(item.others, copy.others), copy.others.is_typed())
	print("  ", item.next == copy.next, copy.list[0] == copy.next, copy.list[1].a == copy.next, copy.table.keys()[0] == copy.next, copy.others[0] == copy.next)
	print("  ", copy.list[2] == item.list[2], copy.get_meta("list")[0] == copy.next, is_same(copy.get_meta("list"), item.get_meta("list")))
	copy.next.list[1].append(3)
	copy.bytes[0] = 7
	print("  ", item.next.list, copy.next.list, item.bytes, copy.bytes)

static func events() -> Resource:
	var key := InputEventKey.new()
	key.command_or_control_autoremap = true
	key.keycode = KEY_S
	key.changed.connect(func(): print("never"))
	var wheel := InputEventMouseButton.new()
	wheel.button_index = MOUSE_BUTTON_WHEEL_DOWN
	wheel.factor = 0.3
	wheel.position = Vector2(1, 2.5)
	var axis := InputEventJoypadMotion.new()
	axis.axis = JOY_AXIS_TRIGGER_RIGHT
	axis.axis_value = -0.7
	var action := InputEventAction.new()
	action.action = &"ui_accept"
	var shortcut := Shortcut.new()
	shortcut.events = [key, wheel, axis, action, null]
	return shortcut

static func save(world) -> void:
	for call in [["shallow", false], ["deep", true]]:
		var item := owner()
		say(call[0], item, item.duplicate(call[1]))
	for mode in 3:
		var item := owner()
		say("mode %d" % mode, item, item.duplicate_deep(mode))
	var ring := ItemScript.new()
	ring.next = ring
	print(ring.duplicate(true).next == ring, ring.duplicate().next == ring)
	ring.next = null
	var shortcut := events()
	var copy: Shortcut = shortcut.duplicate()
	print(is_same(copy.events, shortcut.events), copy.events[0] == shortcut.events[0])
	copy = shortcut.duplicate(true)
	copy.events[0].keycode = KEY_T
	print(copy.events[0] == shortcut.events[0], copy.get_as_text(), shortcut.get_as_text())
	world.both("events", shortcut, "events")
	world.both("one event", copy.events[0], "event")
	world.both("empty event", InputEventMIDI.new(), "midi")

static func read() -> void:
	for path in ["events", "event", "midi"]:
		for extension in ["tres", "res"]:
			var found := load("user://%s.%s" % [path, extension])
			print(path, " ", extension, " ", found.events if found is Shortcut else [found, found.device])
