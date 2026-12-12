@tool
extends AcceptDialog
## A list of places in the project, each a file, a line and what it says
## there: the usages of a name, the scripts that use a script, what moving
## to a later Godot breaks. Double-click a place to open it.

const ScriptEdits = preload("script_edits.gd")
const Problem = preload("problem.gd")

var _summary: Label
var _tree: Tree


func _init() -> void:
	min_size = Vector2i(640, 360) * EditorInterface.get_editor_scale()
	ok_button_text = "Close"
	var box := VBoxContainer.new()
	add_child(box)
	_summary = Label.new()
	_summary.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_summary)
	_tree = Tree.new()
	_tree.columns = 2
	_tree.hide_root = true
	_tree.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_tree.set_column_expand(0, false)
	_tree.set_column_custom_minimum_width(0, 260 * EditorInterface.get_editor_scale())
	_tree.item_activated.connect(_on_activated)
	box.add_child(_tree)


## Shows `places`: [{file, line, column?, text, severity?}], under `summary`.
func show_places(title_text: String, summary: String, places: Array) -> void:
	title = title_text
	_summary.text = summary
	_tree.clear()
	var root := _tree.create_item()
	var dim := Problem.severity_color("info")
	for place: Dictionary in places:
		var item := _tree.create_item(root)
		var file := str(place.file).trim_prefix("res://")
		var at := file if int(place.get("line", 0)) <= 0 else "%s:%d" % [file, int(place.line)]
		item.set_text(0, at)
		item.set_tooltip_text(0, at)
		item.set_text(1, str(place.get("text", "")))
		item.set_tooltip_text(1, str(place.get("text", "")))
		item.set_metadata(0, place)
		if place.has("severity"):
			item.set_custom_color(1, Problem.severity_color(str(place.severity)))
		elif place.get("maybe", false):
			item.set_custom_color(0, dim)
			item.set_custom_color(1, dim)
	popup_centered()


func _on_activated() -> void:
	var item := _tree.get_selected()
	if item == null:
		return
	var place: Dictionary = item.get_metadata(0)
	var file := str(place.file)
	if not file.begins_with("res://"):
		file = "res://" + file
	if file.ends_with(".gd"):
		ScriptEdits.open(file, int(place.get("line", 1)), int(place.get("column", 1)))
	else:
		EditorInterface.select_file(file)
		if file.ends_with(".tscn"):
			EditorInterface.open_scene_from_path(file)


## Lists the files that use the file at `path`, directly or not.
func show_dependents(runner: RefCounted, path: String) -> void:
	var args := PackedStringArray(["dependents", path.trim_prefix("res://")])
	var result: Dictionary = runner.run_now(args, true)
	var json: Variant = result.json
	if not json is Dictionary:
		ScriptEdits.toast("Who Uses This: " + str(result.output).strip_edges(), true)
		return
	var places: Array = []
	for file: String in json.get("files", []):
		if file != path:
			places.append({ "file": file, "line": 0, "text": "" })
	var summary := "%d file%s use %s, directly or through others." % [
		places.size(), "" if places.size() == 1 else "s", path.get_file(),
	]
	if places.is_empty():
		summary = "Nothing in the project uses %s." % path.get_file()
	show_places("Who Uses %s" % path.get_file(), summary, places)


## Lists what moving the project to the latest Godot gdanalyzer follows
## breaks, without that Godot.
func show_upgrade(runner: RefCounted) -> void:
	if runner.program == "":
		return
	ScriptEdits.toast("Checking the project against a later Godot…")
	runner.run(
		PackedStringArray(["godot-upgrade", "--report", "json"]),
		func(result: Dictionary) -> void:
			var json: Variant = result.json
			if not json is Dictionary:
				ScriptEdits.toast("godot-upgrade: " + str(result.output).strip_edges(), true)
				return
			var places: Array = []
			for finding: Dictionary in json.get("findings", []):
				places.append({
					"file": finding.file, "line": finding.line, "severity": finding.severity,
					"text": "%s (%s)" % [finding.message, finding.code],
				})
			var summary := "Moving from Godot %s to %s: " % [json.from, json.to]
			if places.is_empty():
				summary += "nothing breaks in the %d scripts." % int(json.scripts)
			else:
				summary += "%d error%s and %d warning%s that only %s reports." % [
					int(json.errors), "" if int(json.errors) == 1 else "s",
					int(json.warnings), "" if int(json.warnings) == 1 else "s", json.to,
				]
			show_places("Godot %s → %s" % [json.from, json.to], summary, places)
	)
