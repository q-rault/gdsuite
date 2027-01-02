extends RefCounted
## What InputMap holds.

const Events := preload("res://events.gd")


static func run() -> void:
	for action in InputMap.get_actions():
		print(action, " ", InputMap.action_get_deadzone(action), " ", InputMap.get_action_description(action))
		for event in InputMap.action_get_events(action):
			print("  ", event, " ", event.device)
	print(InputMap.has_action("jump"), InputMap.has_action("broken"), " ", InputMap.action_get_events("empty"))
	change()


static func change() -> void:
	var event := Events.key(KEY_J)
	event.device = 0
	InputMap.add_action("dash")
	InputMap.add_action("dash", 0.7)
	InputMap.action_add_event("dash", event)
	print(event.device, " ", InputMap.action_get_deadzone("dash"))
	InputMap.action_add_event("dash", event.duplicate())
	print(InputMap.action_get_events("dash").size(), " ", InputMap.action_get_events("dash")[0] == event)
	InputMap.action_set_deadzone("dash", 0.1)
	print(InputMap.action_get_deadzone("dash"))
	event.shift_pressed = true
	print(InputMap.event_is_action(event, "dash"), " ", InputMap.action_has_event("dash", event))
	var other := Events.key(KEY_J)
	print(InputMap.event_is_action(other, "dash"), " ", InputMap.event_is_action(other, "dash", true), " ", InputMap.action_has_event("dash", other))
	other.pressed = false
	print(InputMap.event_is_action(other, "dash"))
	var foreign := Events.key(KEY_J)
	foreign.device = 3
	print(foreign.is_action("dash"))
	InputMap.action_erase_event("dash", other)
	print(InputMap.action_get_events("dash").size())
	InputMap.action_erase_event("dash", event)
	print(InputMap.action_get_events("dash").size())
	InputMap.action_add_event("dash", other)
	InputMap.action_erase_events("dash")
	print(InputMap.action_get_events("dash"), " ", InputMap.get_action_description("dash"))
	InputMap.erase_action("dash")
	print(InputMap.has_action("dash"))
	# Errors, which change nothing.
	InputMap.erase_action("dash")
	InputMap.action_add_event("jmp", event)
	InputMap.action_add_event("jump", null)
	print(InputMap.action_has_event("jumping", event), InputMap.action_get_deadzone("zzz"), InputMap.action_get_events("zzz"))
	print(InputMap.event_is_action(null, "jump"), event.is_action("ui_acept"), " ", InputMap.get_action_description("x"))
	print("jump".similarity("jmp"), " ", "a".similarity("a"), " ", "a".similarity("b"), " ", "restitution".similarity("restoration"))
	InputMap.add_action("gone")
	InputMap.project_settings_loaded.connect(func(): print("loaded ", InputMap.has_action("gone")))
	InputMap.load_from_project_settings()
