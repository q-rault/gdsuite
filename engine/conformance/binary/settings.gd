extends SceneTree
## Replaces the settings of a project with binary ones, as Godot's export does.
## Run by compare.py in a copy of a project.

func _initialize():
	if ProjectSettings.save_custom("res://project.binary") == OK:
		DirAccess.remove_absolute("res://project.godot")
	quit()
