extends SceneTree

func _init():
	var pack := PCKPacker.new()
	assert(pack.pck_start(OS.get_cmdline_user_args()[0]) == OK)
	for path in ["data/café.bin", "empty", "main.gd", "main.tscn", "project.godot"]:
		assert(pack.add_file("res://" + path, "res://" + path) == OK)
	assert(pack.flush() == OK)
	print("pack written")
	quit()
