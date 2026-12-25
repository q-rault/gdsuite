extends SceneTree

func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() != 1:
		quit(1)
		return
	var project := args[0]
	var config := ConfigFile.new()
	if config.load(project) != OK:
		quit(1)
		return
	# Godot declares the name of an autoload only when it loads one: a node that
	# does nothing takes each place, and `engine.gd` gives the real paths back.
	var autoloads := {}
	for section in ["autoload_prepend", "autoload"]:
		if config.has_section(section):
			for name in config.get_section_keys(section):
				var path := str(config.get_value(section, name))
				if path.begins_with("*"):
					autoloads[name] = path
			config.erase_section(section)
	for name: String in autoloads:
		config.set_value("autoload", name, "*res://__workbench/autoload.gd")
	config.set_value("workbench", "autoloads", autoloads)
	if config.has_section("editor_plugins"):
		config.erase_section("editor_plugins")
	config.set_value("application", "config/name", "GDSuite Workbench Preview")
	config.set_value("application", "config/use_custom_user_dir", false)
	# The preview's own window is tiny; the 2D views need the size of the game's.
	config.set_value("workbench", "screen", Vector2i(int(config.get_value("display", "window/size/viewport_width", 1152)),
		int(config.get_value("display", "window/size/viewport_height", 648))))
	config.set_value("display", "window/size/viewport_width", 64)
	config.set_value("display", "window/size/viewport_height", 64)
	config.set_value("display", "window/size/mode", 1)
	config.set_value("display", "window/size/no_focus", true)
	quit(config.save(project))
