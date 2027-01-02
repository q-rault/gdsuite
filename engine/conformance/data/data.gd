extends Node
## Uses the classes that read, write, hash and encrypt data. It only writes in user://t.

const T := "user://t"
const Held = preload("held.gd")
const SUITES := [
	preload("config.gd"), preload("json.gd"), preload("native.gd"), preload("crypto.gd"),
]


func _ready() -> void:
	erase()
	DirAccess.make_dir_absolute(T)
	for suite: GDScript in SUITES:
		var steps: Object = suite.new()
		for step: String in suite.STEPS:
			print("# ", step)
			steps.call(step)
	erase()
	get_tree().quit()


func erase() -> void:
	for file in DirAccess.get_files_at(T) if DirAccess.dir_exists_absolute(T) else PackedStringArray():
		DirAccess.remove_absolute(T.path_join(file))
	DirAccess.remove_absolute(T)
