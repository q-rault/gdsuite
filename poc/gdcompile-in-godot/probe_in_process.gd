extends SceneTree
## Runs experiment 3 headless, on the whole project, and times it.
##
##   godot --headless --path <project> --script probe_in_process.gd

const InProcess = preload("addons/gdcompile_live/in_process_check.gd")


func _init() -> void:
	var scripts := InProcess.scripts_in()
	for run in 3:
		var start := Time.get_ticks_usec()
		var found := InProcess.check(scripts)
		var ms := (Time.get_ticks_usec() - start) / 1000.0
		if run == 0:
			for f in found:
				print("%s:%d: %s" % [f.path.trim_prefix("res://"), f.line, f.message])
		print("run %d: %d scripts, %d error(s), %.1f ms" % [run + 1, scripts.size(), found.size(), ms])
	quit()
