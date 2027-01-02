extends Node

var frame := 0
# What a class keeps from the settings when its script loads.
var gravity: float = ProjectSettings.get_setting("physics/2d/default_gravity")
static var layer = ProjectSettings["layer_names/2d_physics/layer_1"]

func _init():
	ProjectSettings.settings_changed.connect(changed)

func changed():
	var names := ProjectSettings.get_changed_settings()
	print("changed ", names.size(), " ", names.slice(0, 4))
	for prefix in ["mine/", "mine/a", "none", "physics/"]:
		prints(prefix, ProjectSettings.check_changed_settings_in_group(prefix))

func _ready():
	prints(gravity, layer)
	print(ProjectSettings is Object, ProjectSettings.get_class(), Engine.get_class())
	print(ProjectSettings == Engine.get_singleton("ProjectSettings"), Engine.has_singleton("Nope"))
	values()
	listed()
	changes()
	paths()
	singletons()
	engine()
	errors()

func values():
	for name in ["mine/a", "mine/b", "mine/b.pc", "mine/c", "mine/c.web", "mine/color", "mine/over", "mine/added", "mine/UPPER", "application/run/max_fps", "application/config/name", "display/window/size/viewport_width", "display/window/size/viewport_height", "autoload/Early"]:
		prints(name, ProjectSettings.has_setting(name), ProjectSettings.get_order(name),
				var_to_str(ProjectSettings.get_setting(name)))
		if ProjectSettings.has_setting(name):
			print(var_to_str(ProjectSettings.get_setting_with_override(name)))
	prints(ProjectSettings.get("mine/b"), ProjectSettings.get("mine/none"), "mine/b" in ProjectSettings,
			ProjectSettings.get_setting("mine/none", 5))
	prints(ProjectSettings.get_setting_with_override_and_custom_features("mine/c", ["web"]),
			ProjectSettings.get_setting_with_override_and_custom_features("mine/a", []))
	ProjectSettings.get_setting("mine/a.pc").y = 1
	print(ProjectSettings.get_setting("mine/a.pc"))

func listed():
	var count := 0
	var usages := {}
	for property in ProjectSettings.get_property_list():
		var found: String = property.name
		if "/" not in found or found.begins_with("audio/driver") or found.begins_with("input/"):
			continue
		count += 1
		usages[property.usage] = usages.get(property.usage, 0) + 1
		for prefix in ["mine/", "autoload/", "application/run/", "display/window/size", "physics/common", "layer_names/2d_physics/layer_1"]:
			if found.begins_with(prefix):
				print(property)
	prints(count, usages)

func changes():
	ProjectSettings.set_setting("new/one", Vector2i(1, 2))
	ProjectSettings["new/two"] = "two"
	ProjectSettings.set("new/three", [1])
	prints(ProjectSettings["new/one"], ProjectSettings.get_order("new/one"), ProjectSettings.get_order("new/three"))
	ProjectSettings.set_order("new/one", 7)
	prints(ProjectSettings.get_order("new/one"))
	ProjectSettings.set_initial_value("new/one", Vector2i.ZERO)
	ProjectSettings.set_as_basic("new/one", true)
	ProjectSettings.set_as_internal("new/two", true)
	ProjectSettings.set_restart_if_changed("new/three", true)
	ProjectSettings.add_property_info({"name": "new/one", "type": TYPE_VECTOR2I, "hint": PROPERTY_HINT_LINK, "hint_string": "px"})
	prints(ProjectSettings.property_can_revert("new/one"), ProjectSettings.property_get_revert("new/one"))
	prints(ProjectSettings.property_can_revert("mine/a"), ProjectSettings.property_get_revert("mine/a"))
	prints(ProjectSettings.property_can_revert("application/run/max_fps"), ProjectSettings.property_get_revert("application/run/max_fps"))
	for property in ProjectSettings.get_property_list():
		if property.name.begins_with("new/"):
			print(property)
	ProjectSettings.clear("new/three")
	ProjectSettings.set_setting("new/two", null)
	prints(ProjectSettings.has_setting("new/two"), ProjectSettings.has_setting("new/three"))
	# Changed settings don't change what the engine read when it started.
	ProjectSettings.set_setting("physics/common/physics_ticks_per_second", 10)
	prints(Engine.physics_ticks_per_second)

func paths():
	for path in ["a/b", "res://x/../y", "res://", "/abs", "", ".", "..", "../q", "a//b/./c", "user://x", "uid://x", "http://x/y", "mine.gd"]:
		prints(path, "->", ProjectSettings.localize_path(path))
	var root := ProjectSettings.globalize_path("res://")
	prints(root.ends_with("/"), ProjectSettings.globalize_path("res://a/b").trim_prefix(root), ProjectSettings.globalize_path("x/y"))
	for path in ["world.gd", "", "a/../b", "sub/x.gd"]:
		prints(path, "->", ProjectSettings.localize_path(root + path))
	prints(ProjectSettings.globalize_path("user://a").trim_prefix(OS.get_user_data_dir()))
	prints(OS.get_user_data_dir().get_file(), OS.get_user_data_dir().get_base_dir().get_file())

func singletons():
	var mine := Node.new()
	Engine.register_singleton("Mine", mine)
	prints(Engine.has_singleton("Mine"), Engine.get_singleton("Mine") == mine)
	Engine.unregister_singleton("Mine")
	prints(Engine.has_singleton("Mine"))
	mine.free()
	var os: Object = OS
	prints(os.get_class(), os == OS, os.has_method("get_name"), is_instance_valid(os), os.call("has_feature", "pc"))
	var by_name := {ProjectSettings: 1, Engine: 2, OS: 3}
	prints(by_name[Engine], by_name.has(Time), typeof(Engine))
	prints(Time.has_method("get_ticks_msec"), Engine.get("time_scale"), "max_fps" in Engine)

func engine():
	prints(Engine.max_fps, Engine.physics_ticks_per_second, Engine.max_physics_steps_per_frame, Engine.time_scale, Engine.physics_jitter_fix)
	prints(Engine.get_frames_drawn(), Engine.get_process_frames(), Engine.get_physics_frames(), Engine.is_in_physics_frame(), Engine.is_editor_hint())
	prints(Engine.print_to_stdout, Engine.print_error_messages, Engine.get_architecture_name() != "")
	print(Engine.get_version_info())
	Engine.print_to_stdout = false
	print("never")
	prints("never")
	printraw("never\n")
	Engine.print_to_stdout = true
	Engine.print_error_messages = false
	push_error("never")
	printerr("never")
	Engine.print_error_messages = true
	Engine.max_fps = -3
	prints(Engine.max_fps)

func errors():
	print(ProjectSettings.get_setting_with_override("none/x"))
	ProjectSettings.set_order("none", 1)
	ProjectSettings.clear("none")
	ProjectSettings.set_as_basic("none", true)
	ProjectSettings.set_initial_value("none", 1)
	Engine.physics_ticks_per_second = 0
	Engine.get_singleton("Nope")
	Engine.unregister_singleton("Nope")
	Engine.register_singleton("Engine", self)

func _physics_process(delta):
	prints("physics", delta, Engine.is_in_physics_frame(), Engine.get_physics_frames())

func _process(delta):
	frame += 1
	prints("frame", frame, delta, Engine.get_frames_drawn(), Engine.get_process_frames(),
			Engine.get_frames_per_second() > 0, Engine.get_physics_interpolation_fraction())
	match frame:
		1:
			for value in [4, 4]:
				ProjectSettings.set_setting("mine/a", value)
			ProjectSettings.set_setting("mine/color", null)
			print(ProjectSettings.get_changed_settings())
			get_tree().create_timer(0.2).timeout.connect(print.bind("scaled"))
			get_tree().create_timer(0.2, true, false, true).timeout.connect(print.bind("unscaled"))
		3:
			Engine.time_scale = 2.0
		5:
			Engine.physics_ticks_per_second = 120
			Engine.max_physics_steps_per_frame = 2
		9:
			Engine.physics_jitter_fix = 0
			Engine.time_scale = 0
