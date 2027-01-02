extends RefCounted
## The classes of events by themselves.

const CLASSES: Array[StringName] = [
	&"InputEventKey", &"InputEventMouseButton", &"InputEventMouseMotion", &"InputEventJoypadMotion",
	&"InputEventJoypadButton", &"InputEventScreenTouch", &"InputEventScreenDrag", &"InputEventAction",
	&"InputEventMagnifyGesture", &"InputEventPanGesture", &"InputEventMIDI", &"InputEventShortcut",
]


static func key(code: Key, pressed := true, physical := KEY_NONE) -> InputEventKey:
	var event := InputEventKey.new()
	event.keycode = code
	event.physical_keycode = physical
	event.pressed = pressed
	return event


static func run() -> void:
	defaults()
	keys()
	matches()
	mouse()
	others()
	setters()
	shortcuts()


static func state(event: InputEvent) -> Array:
	return [event.is_pressed(), event.is_released(), event.is_canceled(), event.is_echo(), event.is_action_type()]


static func defaults() -> void:
	for name in CLASSES:
		if name == &"InputEventShortcut":
			continue
		var event: InputEvent = ClassDB.instantiate(name)
		print(event, " | ", event.as_text(), " | ", state(event))
		for property in event.get_property_list():
			if property.usage & PROPERTY_USAGE_STORAGE and property.name != "script":
				print("  ", property.name, " = ", event.get(property.name), " ", property.type)


static func keys() -> void:
	var event := key(KEY_A)
	event.ctrl_pressed = true
	event.shift_pressed = true
	event.unicode = 97
	print(event, " ", event.as_text(), " ", event.as_text_keycode(), " ", event.as_text_physical_keycode())
	print(event.get_keycode_with_modifiers(), " ", event.get_modifiers_mask(), " ", event.is_command_or_control_pressed())
	event.keycode = KEY_NONE
	print(event, " ", event.as_text())
	event.physical_keycode = KEY_KP_ENTER
	event.location = KEY_LOCATION_RIGHT
	event.echo = true
	print(event, " ", event.as_text(), " ", event.as_text_location(), " ", state(event))
	event.physical_keycode = KEY_NONE
	event.key_label = 0xc9 as Key
	print(event.as_text(), " ", event.as_text_key_label(), " ", event.get_key_label_with_modifiers())
	for code: int in [0, 32, 65, 126, 0xa7, 0x1f600, KEY_ESCAPE, KEY_F12, KEY_F35, KEY_MENU, KEY_KP_ADD, KEY_UNKNOWN, 0x400fff,
			KEY_A | KEY_MASK_SHIFT | KEY_MASK_CTRL, KEY_MASK_ALT, KEY_B | KEY_MASK_CMD_OR_CTRL]:
		print(code, " ", OS.get_keycode_string(code), " ", OS.is_keycode_unicode(code))
	for name in ["A", "a", "Escape", "Ctrl+Shift+B", "shift+kp 5", "F35", "", "nothing", "Nope+A", "Space", "QuoteLeft"]:
		print(name, " ", OS.find_keycode_from_string(name))


static func matches() -> void:
	var a := key(KEY_A)
	var shifted := key(KEY_A)
	shifted.shift_pressed = true
	var physical := key(KEY_NONE, true, KEY_A)
	var both := key(KEY_A, false, KEY_A)
	var left := key(KEY_NONE, true, KEY_A)
	left.location = KEY_LOCATION_LEFT
	var all: Array[InputEvent] = [a, shifted, physical, both, left]
	for one in all:
		var line := []
		for other in all:
			line.append([one.is_match(other), one.is_match(other, false)])
		print(line)
	print(a.is_match(InputEventMouseButton.new()))
	var axis := InputEventJoypadMotion.new()
	axis.axis = JOY_AXIS_LEFT_Y
	axis.axis_value = -0.25
	var other: InputEventJoypadMotion = axis.duplicate()
	other.axis_value = 1.0
	print(axis.is_match(other), axis.is_match(other, false), " ", state(axis), state(other), " ", axis.as_text())
	var action := InputEventAction.new()
	action.action = &"ui_accept"
	action.pressed = true
	action.strength = 3.0
	print(action, " ", action.as_text(), " ", action.strength, " ", action.is_match(key(KEY_ENTER)), " ", state(action))
	print(action.is_action("ui_accept"), " ", action.get_action_strength("ui_accept"), " ", action.is_action_pressed("ui_cancel"))


static func mouse() -> void:
	var button := InputEventMouseButton.new()
	button.button_index = MOUSE_BUTTON_WHEEL_UP
	button.pressed = true
	button.double_click = true
	button.position = Vector2(3, 4)
	button.global_position = Vector2(30, 40)
	button.alt_pressed = true
	button.set_meta("kept", 5)
	print(button, " ", button.as_text())
	var moved: InputEventMouseButton = button.xformed_by(Transform2D(0.0, Vector2(2, 3), 0.0, Vector2(1, 1)), Vector2(10, 0))
	print(moved, " ", moved.global_position, " ", moved.get_meta("kept"), " ", moved == button, " ", moved.device)
	button.canceled = true
	print(state(button))
	button.button_index = 12 as MouseButton
	print(button.as_text())
	var motion := InputEventMouseMotion.new()
	motion.relative = Vector2(1, 2)
	motion.screen_relative = Vector2(2, 4)
	motion.velocity = Vector2(5, 6)
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT | MOUSE_BUTTON_MASK_MB_XBUTTON1
	motion.pressure = 0.256
	print(motion, " ", motion.as_text())
	print(motion.xformed_by(Transform2D(PI / 2, Vector2(1, 1))))
	var next: InputEventMouseMotion = motion.duplicate()
	next.position = Vector2(9, 9)
	print(motion.accumulate(next), " ", motion, " ", motion.screen_relative)
	next.button_mask = 0
	print(motion.accumulate(next), " ", motion.accumulate(button), " ", button.accumulate(button))
	var a := key(KEY_A)
	print(a.xformed_by(Transform2D()) == a)


static func others() -> void:
	var button := InputEventJoypadButton.new()
	button.button_index = JOY_BUTTON_DPAD_UP
	button.pressure = 0.5
	button.pressed = true
	print(button, " ", button.as_text(), " ", state(button))
	button.button_index = 40 as JoyButton
	print(button.as_text())
	var touch := InputEventScreenTouch.new()
	touch.index = 2
	touch.pressed = true
	touch.position = Vector2(1.5, 2)
	print(touch, " ", touch.as_text(), " ", touch.xformed_by(Transform2D(0.0, Vector2(4, 5))))
	touch.canceled = true
	print(touch.as_text(), " ", state(touch))
	var drag := InputEventScreenDrag.new()
	drag.index = 1
	drag.relative = Vector2(1, 1)
	drag.pressure = 1.0 / 3
	print(drag, " ", drag.as_text(), " ", drag.accumulate(drag.duplicate()), " ", drag.relative)
	var pan := InputEventPanGesture.new()
	pan.delta = Vector2(1, -2)
	print(pan, " ", pan.as_text(), " ", pan.xformed_by(Transform2D(0.0, Vector2(4, 5))))
	var magnify := InputEventMagnifyGesture.new()
	magnify.factor = 1.1
	print(magnify, " ", magnify.as_text())
	var midi := InputEventMIDI.new()
	midi.channel = 3
	midi.pitch = 60
	midi.velocity = 100
	for message in [0, 8, 9, 10, 11, 13, 14]:
		midi.message = message as MIDIMessage
		print(midi, " ", midi.as_text())


static func setters() -> void:
	var event := InputEventKey.new()
	event.changed.connect(func(): print("  changed"))
	event.property_list_changed.connect(func(): print("  list changed"))
	for change in [["device", 3], ["window_id", 2], ["alt_pressed", true], ["keycode", KEY_B], ["pressed", true], ["echo", true],
			["unicode", 66], ["location", KEY_LOCATION_LEFT], ["command_or_control_autoremap", true], ["command_or_control_autoremap", true],
			["ctrl_pressed", false], ["meta_pressed", true], ["command_or_control_autoremap", false], ["resource_name", "named"]]:
		event.set(change[0], change[1])
		print(change[0], " ", event.get(change[0]))
	event.command_or_control_autoremap = true
	var saved := []
	for property in event.get_property_list():
		if property.usage & PROPERTY_USAGE_STORAGE:
			saved.append(property.name)
	print(saved)
	print(event.is_command_or_control_pressed(), " ", event)
	var axis := InputEventJoypadMotion.new()
	axis.changed.connect(func(): print("  changed"))
	axis.axis = 12 as JoyAxis
	axis.axis = JOY_AXIS_TRIGGER_LEFT
	axis.axis_value = 0.5
	print(axis.axis, " ", axis.axis_value, " ", axis.is_pressed())
	var button := InputEventMouseButton.new()
	button.changed.connect(func(): print("  changed"))
	button.button_index = MOUSE_BUTTON_RIGHT
	button.pressed = true
	button.button_mask = MOUSE_BUTTON_MASK_RIGHT
	button.factor = 0.1
	button.position = Vector2(1, 1)
	print(button.factor)


static func shortcuts() -> void:
	var shortcut := Shortcut.new()
	print(shortcut.events, " ", shortcut.get_as_text(), " ", shortcut.has_valid_event())
	shortcut.changed.connect(func(): print("  changed"))
	shortcut.events = [null, key(KEY_S)]
	print(shortcut.events, " ", shortcut.get_as_text(), " ", shortcut.has_valid_event(), " ", shortcut.matches_event(key(KEY_S)))
	print(shortcut.matches_event(key(KEY_T)), " ", shortcut.matches_event(null))
	var event := InputEventShortcut.new()
	event.shortcut = shortcut
	print(event, " ", event.as_text(), " ", state(event), " ", shortcut.matches_event(event))
	shortcut.events = [event]
	print(shortcut.events.size())
	print(Shortcut.new().events == Shortcut.new().events)
