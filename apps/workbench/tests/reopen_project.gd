extends SceneTree
## Runs in the project that the `project` test edited, with the engine's own
## reading of project.godot: settings, actions and autoloads. Then Godot saves
## the file again, to compare the order of its entries.

func _initialize() -> void:
	# The autoloads are in the tree from the first frame.
	process_frame.connect(_check, CONNECT_ONE_SHOT)

func _check() -> void:
	var key := InputEventKey.new()
	key.physical_keycode = KEY_K
	var trigger := InputEventJoypadMotion.new()
	trigger.axis = JOY_AXIS_TRIGGER_RIGHT
	trigger.axis_value = 1.0
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	var main := str(ProjectSettings.get_setting("application/run/main_scene"))
	var checks := {
		"gravity": ProjectSettings.get_setting("physics/3d/default_gravity") == 9.5,
		"mode": ProjectSettings.get_setting("display/window/size/mode") == DisplayServer.WINDOW_MODE_FULLSCREEN,
		"msaa": ProjectSettings.get_setting("rendering/anti_aliasing/quality/msaa_3d") == 0,
		"main scene": ResourceUID.ensure_path(main) == "res://stage/stage.tscn",
		"action": InputMap.has_action("sprint") and not InputMap.has_action("dash") and is_equal_approx(InputMap.action_get_deadzone("sprint"), 0.5),
		"key": InputMap.event_is_action(key, "sprint"),
		"trigger": InputMap.event_is_action(trigger, "sprint"),
		"no click": not InputMap.event_is_action(click, "sprint"),
		"autoloads": root.has_node("Hud") and root.has_node("GameState") and root.get_node("Hud").get_index() < root.get_node("GameState").get_index(),
	}
	var failed := checks.keys().filter(func(name: String) -> bool: return not checks[name])
	print("PROJECT GODOT %s" % ("PASS the engine reads every edit" if failed.is_empty() else "FAIL %s" % [failed]))
	ProjectSettings.save_custom(OS.get_cmdline_user_args()[0])
	quit(0 if failed.is_empty() else 1)
