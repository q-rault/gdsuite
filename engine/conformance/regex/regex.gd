extends Node
## Uses `RegEx` and `RegExMatch`. It writes no files.

const SUITES := [
	preload("methods.gd"), preload("syntax.gd"), preload("groups.gd"), preload("unicode.gd"),
	preload("wrong.gd"), preload("random.gd"),
]


func _ready() -> void:
	for suite: GDScript in SUITES:
		var steps: Object = suite.new()
		for step: String in suite.STEPS:
			print("# ", step)
			steps.call(step)
	get_tree().quit()
