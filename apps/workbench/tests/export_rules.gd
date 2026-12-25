extends SceneTree
# Compares the options that preview/export_settings.gd shows with those Godot
# shows, for the cases of tests/export_probe. tests/export_options.sh runs it:
# godot --headless --script tests/export_rules.gd -- <preview folder> <answers of Godot>

func _init() -> void:
	var arguments := OS.get_cmdline_user_args()
	var rules: GDScript = load(arguments[0].path_join("export_settings.gd"))
	var table: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(arguments[0].path_join("export_options.json")))
	var checked := 0
	var wrong := 0
	for platform: String in table:
		var answer: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(arguments[1].path_join(platform + ".json")))
		var defaults := {}
		for row: Array in table[platform]:
			defaults[row[0]] = str_to_var(row[4])
		for case: Dictionary in answer.cases:
			var values := defaults.merged(case.values, true)
			var at := func(name: String) -> Variant: return values.get(name)
			for list: String in ["advanced", "basic"]:
				for row: Array in table[platform]:
					var shown: bool = not int(row[5]) & 4 and rules.useful(platform, row[0], at) and (list == "advanced" or not int(row[5]) & 2)
					checked += 1
					if shown != (row[0] in case[list]):
						wrong += 1
						print("%s %s %s: Godot %s it" % [platform, case.values, row[0], "hides" if shown else "shows"])
	print("EXPORT RULES %s %d options in every case" % ["FAIL" if wrong else "PASS", checked])
	quit(1 if wrong else 0)
