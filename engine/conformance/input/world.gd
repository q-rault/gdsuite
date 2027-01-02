extends Node
## Gives events to Input frame after frame, and says what it makes of them.

const Events := preload("res://events.gd")
const Actions := preload("res://actions.gd")

@export var shortcut: Shortcut
@export var quit: Shortcut
## The listener and the method that handle the event.
var stop := ""
var frame := 0
var event: InputEvent


func _init() -> void:
	print("init ", get_viewport(), " ", get_window())


func _ready() -> void:
	Events.run()
	Actions.run()
	print(shortcut.get_as_text(), " ", quit.get_as_text(), " ", quit.resource_name, " ", quit.events[0].device)
	window()
	set_process_input(false)
	print(is_processing_input(), is_processing_unhandled_input(), is_processing_shortcut_input(), is_processing_unhandled_key_input())
	print($First.is_processing_input(), $First.is_processing_unhandled_input(), $First.is_processing_shortcut_input(), $First.is_processing_unhandled_key_input())
	get_window().window_input.connect(func(given: InputEvent): print("window ", given))
	give(Events.key(KEY_ENTER))
	print("waits ", Input.is_action_pressed("ui_accept"))


func window() -> void:
	var view := get_viewport()
	print(view == get_tree().root, view == get_window(), " ", get_window().size, " ", view.get_visible_rect())
	print(view.get_final_transform(), " ", view.get_screen_transform(), " ", view.get_stretch_transform())
	print(view.get_mouse_position(), $First.get_global_mouse_position(), $First.get_local_mouse_position(), $First.get_viewport_rect())
	print(view.handle_input_locally, view.gui_disable_input)
	print(Input.mouse_mode, Input.use_accumulated_input, Input.emulate_mouse_from_touch, Input.emulate_touch_from_mouse)
	Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	Input.mouse_mode = 9 as Input.MouseMode
	print(Input.mouse_mode, Input.get_current_cursor_shape(), Input.ignore_joypad_on_unfocused_application)


func give(given: InputEvent) -> void:
	event = given
	Input.parse_input_event(given)


func actions(names: Array) -> void:
	for action: String in names:
		print("  ", action, " ", Input.is_action_pressed(action), Input.is_action_just_pressed(action), Input.is_action_just_released(action),
				Input.is_action_pressed(action, true), Input.is_action_just_pressed(action, true), " ",
				Input.get_action_strength(action), " ", Input.get_action_raw_strength(action))
	if event:
		print("  by event ", Input.is_action_just_pressed_by_event(names[0], event), Input.is_action_just_released_by_event(names[0], event))


func _physics_process(_delta: float) -> void:
	print("physics ", Engine.get_physics_frames(), " ", Input.is_action_just_pressed("ui_accept"), Input.is_action_just_released("ui_accept"),
			Input.is_action_just_pressed("jump"))


func _process(_delta: float) -> void:
	frame += 1
	print("frame ", frame)
	match frame:
		1:
			actions(["ui_accept", "jump"])
			print(Input.is_key_pressed(KEY_ENTER), Input.is_physical_key_pressed(KEY_ENTER), Input.is_anything_pressed())
			stop = "Inner_shortcut_input"
			give(Events.key(KEY_ENTER, false))
		2:
			actions(["ui_accept"])
			print(Input.is_key_pressed(KEY_ENTER), Input.is_anything_pressed())
			stop = "Second_input"
			var echo := Events.key(KEY_NONE, true, KEY_SPACE)
			echo.echo = true
			give(echo)
			Input.action_press("jump", 0.4)
			actions(["jump"])
		3:
			actions(["jump"])
			Input.action_release("jump")
			actions(["jump"])
			stop = ""
			give(Events.key(KEY_NONE, true, KEY_SPACE))
			give(Events.key(KEY_NONE, false, KEY_SPACE))
		4:
			# Pressed and released in the same frame.
			actions(["jump"])
			click(MOUSE_BUTTON_LEFT, true, Vector2(32, 20))
			move(Vector2(40, 22), Vector2(8, 2))
			move(Vector2(44, 23), Vector2(4, 1))
		5:
			actions(["shoot"])
			mouse()
			click(MOUSE_BUTTON_LEFT, false, Vector2(44, 23))
			Input.use_accumulated_input = false
			click(MOUSE_BUTTON_RIGHT, true, Vector2(1, 1))
			mouse()
			axis(-0.5)
			actions(["left", "right"])
			print(Input.get_axis("left", "right"), " ", Input.get_vector("left", "right", "ui_up", "ui_down"))
			axis(0.9)
			print(Input.get_axis("left", "right"), " ", Input.get_vector("left", "right", "ui_up", "ui_down", 0.1), " ", Input.get_joy_axis(0, JOY_AXIS_LEFT_X))
			give(Events.key(KEY_NONE, true, KEY_A))
			print(Input.get_axis("left", "right"))
			Input.action_press("ui_down")
			print(Input.get_vector("left", "right", "ui_up", "ui_down"))
			axis(0.0)
			print(Input.get_vector("left", "right", "ui_up", "ui_down"))
			Input.action_release("ui_down")
		6:
			Input.use_accumulated_input = true
			touch()
		7:
			var action := InputEventAction.new()
			action.action = &"jump"
			action.pressed = true
			action.strength = 0.75
			give(action)
			Input.parse_input_event(action)
			var shortcut_event := InputEventShortcut.new()
			shortcut_event.shortcut = shortcut
			Input.parse_input_event(shortcut_event)
			print(shortcut_event.is_match(shortcut_event))
			Input.flush_buffered_events()
			actions(["jump"])
		8:
			joypads()
			pushed()
		9:
			errors()
			get_tree().paused = true
			get_tree().process_frame.connect(func(): get_tree().paused = false, CONNECT_ONE_SHOT)
			$Second.process_mode = Node.PROCESS_MODE_ALWAYS
			give(Events.key(KEY_F5))
			stop = "First_input"
		10:
			$Second.queue_free()
			get_viewport().gui_disable_input = true
			give(Events.key(KEY_F6))
		11:
			print(Input.is_key_pressed(KEY_F6))
			get_viewport().gui_disable_input = false
			Input.set_default_cursor_shape(Input.CURSOR_CROSS)
			var control := Events.key(KEY_S)
			control.ctrl_pressed = true
			give(control)
			$First.set_process_unhandled_input(false)
			$First.set_process_unhandled_key_input(false)
			stop = ""
		12:
			actions(["save"])
			Input.ignore_joypad_on_unfocused_application = false
			hold()
			get_tree().notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
			held("unfocused")
			Input.ignore_joypad_on_unfocused_application = true
			held("without joypads")
			hold()
			get_tree().notification(NOTIFICATION_APPLICATION_FOCUS_IN)
			held("focused")
			get_tree().root.notification(NOTIFICATION_WM_CLOSE_REQUEST)
			get_tree().root.propagate_notification(NOTIFICATION_OS_MEMORY_WARNING)


func _notification(what: int) -> void:
	if what in [NOTIFICATION_WM_CLOSE_REQUEST, NOTIFICATION_OS_MEMORY_WARNING, NOTIFICATION_APPLICATION_FOCUS_IN, NOTIFICATION_APPLICATION_FOCUS_OUT]:
		print("told ", what)


## Presses a key, a button of the mouse and one of a joypad.
func hold() -> void:
	give(Events.key(KEY_ENTER))
	click(MOUSE_BUTTON_LEFT, true, Vector2(3, 3))
	axis(-1)
	var button := InputEventJoypadButton.new()
	button.button_index = JOY_BUTTON_A
	button.pressed = true
	give(button)
	Input.action_press("right")


func held(when: String) -> void:
	print(when, " ", Input.is_key_pressed(KEY_ENTER), Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT), Input.is_joy_button_pressed(0, JOY_BUTTON_A),
			Input.get_joy_axis(0, JOY_AXIS_LEFT_X), Input.is_anything_pressed())
	actions(["ui_accept", "shoot", "jump", "left", "right", "save"])


func click(button: MouseButton, pressed: bool, at: Vector2) -> void:
	var given := InputEventMouseButton.new()
	given.button_index = button
	given.pressed = pressed
	given.position = at
	given.global_position = at
	give(given)


func move(to: Vector2, by: Vector2) -> void:
	var given := InputEventMouseMotion.new()
	given.position = to
	given.global_position = to
	given.relative = by
	given.screen_relative = by
	given.button_mask = MOUSE_BUTTON_MASK_LEFT
	give(given)


func mouse() -> void:
	print("mouse ", get_viewport().get_mouse_position(), $First.get_global_mouse_position(), $First.get_local_mouse_position(), " ",
			Input.get_mouse_button_mask(), Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT), Input.is_mouse_button_pressed(MOUSE_BUTTON_RIGHT))
	print("local ", $First.make_input_local(event))


func axis(value: float) -> void:
	var given := InputEventJoypadMotion.new()
	given.axis = JOY_AXIS_LEFT_X
	given.axis_value = value
	give(given)


func touch() -> void:
	var given := InputEventScreenTouch.new()
	given.index = 1
	given.pressed = true
	given.position = Vector2(12, 8)
	give(given)
	var drag := InputEventScreenDrag.new()
	drag.index = 1
	drag.position = Vector2(16, 8)
	drag.relative = Vector2(4, 0)
	give(drag)
	given = given.duplicate()
	given.pressed = false
	give(given)
	Input.flush_buffered_events()
	Input.emulate_mouse_from_touch = false
	Input.emulate_touch_from_mouse = true
	click(MOUSE_BUTTON_LEFT, true, Vector2(2, 2))
	var gesture := InputEventMagnifyGesture.new()
	gesture.factor = 2
	give(gesture)
	Input.flush_buffered_events()


func joypads() -> void:
	Input.emulate_touch_from_mouse = false
	print(Input.get_connected_joypads(), Input.is_joy_known(0), Input.get_joy_axis(3, JOY_AXIS_LEFT_X), Input.get_joy_guid(1))
	print(Input.get_joy_name(1), Input.get_joy_guid(1), Input.get_joy_info(1))
	Input.start_joy_vibration(0, 0.5, 0.25, 2)
	Input.start_joy_vibration(0, 5, 0.25, 3)
	print(Input.get_joy_vibration_strength(0), Input.get_joy_vibration_duration(0), Input.is_joy_vibrating(0), Input.has_joy_vibration(0))
	Input.stop_joy_vibration(0)
	print(Input.get_joy_vibration_strength(0), Input.get_joy_vibration_remaining_duration(0))
	var button := InputEventJoypadButton.new()
	button.button_index = JOY_BUTTON_A
	button.pressed = true
	button.device = 2
	give(button)
	Input.flush_buffered_events()
	print(Input.is_joy_button_pressed(2, JOY_BUTTON_A), Input.is_joy_button_pressed(0, JOY_BUTTON_A), Input.is_action_pressed("jump"))
	print(Input.get_gravity(), Input.get_accelerometer(), Input.get_gyroscope(), Input.get_magnetometer(), Input.get_device_orientation())
	Input.set_gravity(Vector3.DOWN)
	print(Input.get_gravity(), " ", Input.get_joy_gravity(0), Input.get_joy_num_touchpads(0), Input.get_joy_touchpad_fingers(0), Input.has_joy_light(0))
	Input.vibrate_handheld()
	Input.warp_mouse(Vector2(1, 1))
	Input.set_custom_mouse_cursor(null)


func pushed() -> void:
	var given := InputEventMouseButton.new()
	given.position = Vector2(5, 6)
	get_viewport().push_input(given)
	get_viewport().push_input(given, true)
	print(Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT))


func errors() -> void:
	print(Input.is_action_pressed("jmp"), Input.is_action_just_pressed("nothing"), Input.get_action_strength("sav"))
	print(Input.get_vector("left", "rigt", "ui_up", "ui_down"), Input.get_axis("a", "left"))
	Input.action_press("no")
	Input.action_release("no")
	Input.parse_input_event(null)
	print(Input.is_action_just_pressed_by_event("jump", null))
	var outside := Node2D.new()
	print(outside.get_viewport(), outside.get_viewport_rect(), outside.get_global_mouse_position())
	print(outside.make_input_local(event) == event)
	outside.free()
	get_viewport().push_input(null)
