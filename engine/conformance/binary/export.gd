extends SceneTree
## Replaces the text scenes and resources of a project with binary ones, as
## Godot's export does. Run by compare.py in a copy of a project.

func _initialize():
	DirAccess.make_dir_absolute("res://exported")
	var done := {}
	for file in DirAccess.get_files_at("res://"):
		if file.get_extension() in ["tscn", "tres"]:
			done[file] = load("res://" + file)
	for file: String in done:
		var target := "res://exported/%s.%s" % [file.get_basename(), "scn" if file.ends_with(".tscn") else "res"]
		if ResourceSaver.save(done[file], target, ResourceSaver.FLAG_COMPRESS if len(file) % 2 else 0) != OK:
			quit(1)
			return
		FileAccess.open("res://%s.remap" % file, FileAccess.WRITE).store_string("[remap]\n\npath=\"%s\"\n" % target)
	for file: String in done:
		DirAccess.remove_absolute("res://" + file)
	quit()
