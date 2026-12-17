@tool
extends RefCounted
## The map's groups of one's own: `[map] groups` of gdsuite.toml, edited in a
## dialog, a line per group. The plugin gives the runner, and what to do once
## they are saved: run code health again, which lays the map out by them.

const Runner = preload("runner.gd")
const ScriptEdits = preload("script_edits.gd")

const HELP := (
	"One group per line: its name, a colon, then its folders, files or patterns (* and **), "
	+ "separated by commas. A file matching several is in the group of the longest one; one "
	+ 'matching none is in "not grouped". Saved in gdsuite.toml, under [map].'
)

static var runner: Runner
static var saved := Callable()


## Opens the dialog over `parent`, with the groups of gdsuite.toml, or
## `suggested` when there are none.
static func edit(parent: Control, suggested: String) -> void:
	if runner == null or runner.program == "":
		ScriptEdits.toast("The groups are saved by the gdsuite program, which isn't found.", true)
		return
	runner.run(
		PackedStringArray(["config", "get", "map.groups"]),
		func(result: Dictionary) -> void:
			var groups: Variant = result.json
			var found := groups is Dictionary and not (groups as Dictionary).is_empty()
			_open(parent, to_text(groups) if found else suggested)
	)


static func _open(parent: Control, text: String) -> void:
	var scale := EditorInterface.get_editor_scale()
	var dialog := ConfirmationDialog.new()
	dialog.title = "Groups of the map"
	dialog.ok_button_text = "Save and lay out"
	var box := VBoxContainer.new()
	var help := Label.new()
	help.text = HELP
	help.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	help.custom_minimum_size.x = 560 * scale
	box.add_child(help)
	var lines := TextEdit.new()
	lines.text = text
	lines.custom_minimum_size = Vector2(560, 280) * scale
	lines.add_theme_font_override("font", EditorInterface.get_editor_theme().get_font(
		"source", "EditorFonts"))
	box.add_child(lines)
	dialog.add_child(box)
	dialog.confirmed.connect(func() -> void: _save(from_text(lines.text)))
	dialog.visibility_changed.connect(
		func() -> void:
			if not dialog.visible:
				dialog.queue_free()
	)
	parent.add_child(dialog)
	dialog.popup_centered()


static func _save(groups: Dictionary) -> void:
	var args := PackedStringArray(["config", "unset", "map.groups"])
	if not groups.is_empty():
		args = PackedStringArray(["config", "set", "map.groups", to_toml(groups)])
	runner.run(
		args,
		func(result: Dictionary) -> void:
			if result.code != 0:
				ScriptEdits.toast("The groups were not saved: " + str(result.output).strip_edges(),
						true)
			elif saved.is_valid():
				saved.call()
	)


## "name: a/, b/*.gd" lines -> {name: ["a/", "b/*.gd"]}. Lines without a
## name or entries are left out.
static func from_text(text: String) -> Dictionary:
	var groups := {}
	for line: String in text.split("\n"):
		var parts := line.split(":", true, 1)
		if parts.size() < 2 or parts[0].strip_edges() == "":
			continue
		var entries := Array(parts[1].split(",", false)).map(
			func(entry: String) -> String: return entry.strip_edges()
		).filter(func(entry: String) -> bool: return entry != "")
		if not entries.is_empty():
			groups[parts[0].strip_edges()] = entries
	return groups


static func to_text(groups: Dictionary) -> String:
	var lines := PackedStringArray()
	for name: String in groups:
		lines.append("%s: %s" % [name, ", ".join(PackedStringArray(groups[name]))])
	return "\n".join(lines)


## `groups` as a TOML inline table, for `gdsuite config set`.
static func to_toml(groups: Dictionary) -> String:
	var parts := PackedStringArray()
	for name: String in groups:
		var entries := PackedStringArray()
		for entry: String in groups[name]:
			entries.append(_quoted(entry))
		parts.append("%s = [%s]" % [_quoted(name), ", ".join(entries)])
	return "{ %s }" % ", ".join(parts)


static func _quoted(text: String) -> String:
	return '"%s"' % text.replace("\\", "\\\\").replace('"', '\\"')
