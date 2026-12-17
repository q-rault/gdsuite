@tool
extends HSplitContainer
## Rename Symbol, in a dock at the bottom, laid out as
## Godot's own Rename Symbol (4.8) in Find in Files: on the left the name and
## the new one, Rename Selected and Cancel; on the right each place, by file.
## A rename changes only the places ticked: untick a file, or a place, to
## leave it. The places the analysis can't tell about start unticked.

## A rename's new name changed: check it (`gdsuite rename --dry-run`).
signal name_changed(new_name: String)
## Rename Selected: the new name and the places ticked, each
## {file, line, column} as `gdsuite references` gives them.
signal rename_confirmed(new_name: String, places: Array)
## Refresh: list the places of the same name again.
signal refresh_requested

const Ui = preload("ui.gd")
const ScriptEdits = preload("script_edits.gd")
const CodeMenu = preload("code_menu.gd")
## The width of the ticks' column, before the editor's scale.
const TICK_WIDTH := 36

var _left: VBoxContainer
var _title: Label
var _old_name: LineEdit
var _new_name: LineEdit
var _note: Label
var _apply: Button
var _find: Label
var _summary: Label
var _tree: Tree
## TreeItem -> {file, line, column, text, maybe, reason}.
var _places := {}
var _name := ""
## Whether the new name was checked and can be given.
var _name_ok := false
var _check_timer: Timer


func _init() -> void:
	name = "Symbols"
	size_flags_vertical = SIZE_EXPAND_FILL


func _ready() -> void:
	var scale := EditorInterface.get_editor_scale()
	_left = VBoxContainer.new()
	_left.custom_minimum_size.x = 260 * scale
	add_child(_left)
	var heading := HBoxContainer.new()
	_left.add_child(heading)
	var mark := TextureRect.new()
	mark.texture = CodeMenu.mark_icon()
	mark.stretch_mode = TextureRect.STRETCH_KEEP_CENTERED
	mark.tooltip_text = "GDSuite's Rename Symbol: it ticks what the analysis knows is this name"
	heading.add_child(mark)
	_title = Label.new()
	_title.text = "Rename Symbol"
	heading.add_child(_title)
	_old_name = LineEdit.new()
	_old_name.editable = false
	_left.add_child(_old_name)
	var new_label := Label.new()
	new_label.text = "New Name"
	_left.add_child(new_label)
	_new_name = LineEdit.new()
	_new_name.text_changed.connect(_on_name_typed)
	_new_name.text_submitted.connect(func(_text: String) -> void: _confirm())
	_left.add_child(_new_name)
	_note = Label.new()
	_note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_left.add_child(_note)
	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_CENTER
	_left.add_child(buttons)
	_apply = Button.new()
	_apply.text = "Rename Selected"
	_apply.pressed.connect(_confirm)
	buttons.add_child(_apply)
	var cancel := Button.new()
	cancel.text = "Cancel"
	cancel.pressed.connect(clear)
	buttons.add_child(cancel)
	_check_timer = Timer.new()
	_check_timer.one_shot = true
	_check_timer.wait_time = 0.35
	_check_timer.timeout.connect(func() -> void: name_changed.emit(_new_name.text.strip_edges()))
	add_child(_check_timer)
	_add_list()
	clear()


func _add_list() -> void:
	var right := VBoxContainer.new()
	right.size_flags_horizontal = SIZE_EXPAND_FILL
	add_child(right)
	var bar := HBoxContainer.new()
	right.add_child(bar)
	_find = Label.new()
	bar.add_child(_find)
	_summary = Label.new()
	_summary.size_flags_horizontal = SIZE_EXPAND_FILL
	_summary.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_summary.add_theme_color_override("font_color", Ui.faded(Ui.text_color()))
	bar.add_child(_summary)
	var refresh := Button.new()
	refresh.text = "Refresh"
	refresh.pressed.connect(func() -> void: refresh_requested.emit())
	bar.add_child(refresh)
	_tree = Tree.new()
	_tree.hide_root = true
	_tree.size_flags_vertical = SIZE_EXPAND_FILL
	_tree.add_theme_font_override("font", Ui.mono_font())
	_tree.item_edited.connect(_on_ticked)
	_tree.item_activated.connect(_on_activated)
	right.add_child(_tree)


## Empties the dock, until the next rename or search.
func clear() -> void:
	_name = ""
	_places.clear()
	_tree.clear()
	_left.visible = false
	_find.text = ""
	_summary.text = "Rename Symbol, from the script editor's right-click menu."


## Lists `places` and `maybe` (as `gdsuite references --report json` gives
## them) for a rename of `old_name`.
func show_places(old_name: String, places: Array, maybe: Array) -> void:
	_name = old_name
	_left.visible = true
	_find.text = "Rename: %s" % old_name
	_places.clear()
	_tree.clear()
	_tree.columns = 2
	# The ticks' column, narrow.
	_tree.set_column_expand(0, false)
	var tick_width := TICK_WIDTH * EditorInterface.get_editor_scale()
	_tree.set_column_custom_minimum_width(0, roundi(tick_width))
	_tree.create_item()
	var files := {}
	for place: Dictionary in places:
		_add_place(files, place, false)
	for place: Dictionary in maybe:
		_add_place(files, place, true)
	_summary.text = _counts(places.size(), files.size(), maybe.size())
	_old_name.text = old_name
	_new_name.text = old_name
	_new_name.select_all()
	_new_name.grab_focus.call_deferred()
	_name_ok = false
	_note.text = ""
	_update_apply()


## The name renamed.
func old_name() -> String:
	return _name


## What the analysis says of the new name: "" when it can be given.
func set_name_check(problem: String) -> void:
	_name_ok = problem == ""
	_note.text = problem
	_note.add_theme_color_override(
		"font_color", Ui.error_color() if problem != "" else Ui.text_color()
	)
	_update_apply()
	_tree.queue_redraw()


func _counts(sure: int, files: int, unsure: int) -> String:
	var text := "%d place%s in %d file%s" % [
		sure, "" if sure == 1 else "s", files, "" if files == 1 else "s",
	]
	if unsure > 0:
		text += ", %d the analysis can't tell about, unticked" % unsure
	return text


## A row for `place`, under its file's row: made the first time.
func _add_place(files: Dictionary, place: Dictionary, maybe: bool) -> void:
	var file := str(place.file).trim_prefix("res://")
	var line := int(place.get("line", 0))
	var text := _line_of("res://" + file, line)
	var column := int(place.get("column", 0)) - 1
	if maybe:
		column = _word_in(text, _name)
	if not files.has(file):
		var file_item := _tree.create_item(_tree.get_root())
		files[file] = file_item
		_tick(file_item, true)
		file_item.set_metadata(0, 0)
	var parent: TreeItem = files[file]
	parent.set_metadata(0, int(parent.get_metadata(0)) + 1)
	_name_file(parent, file)
	var item := _tree.create_item(parent)
	item.set_cell_mode(1, TreeItem.CELL_MODE_CUSTOM)
	item.set_custom_draw_callback(1, _draw_place)
	var reason := str(place.get("reason", ""))
	item.set_tooltip_text(1, "maybe: " + reason if maybe else "%s:%d" % [file, line])
	_places[item] = {
		"file": file, "line": line, "column": column + 1, "text": text, "maybe": maybe,
	}
	_tick(item, not maybe and column >= 0)
	item.set_editable(0, column >= 0)
	if maybe:
		parent.set_indeterminate(0, true)


func _name_file(item: TreeItem, file: String) -> void:
	var count := int(item.get_metadata(0))
	item.set_text(1, "res://%s (%d place%s)" % [file, count, "" if count == 1 else "s"])
	item.set_custom_color(1, Ui.faded(Ui.text_color()))
	item.set_text(0, "")


func _tick(item: TreeItem, ticked: bool) -> void:
	item.set_cell_mode(0, TreeItem.CELL_MODE_CHECK)
	item.set_checked(0, ticked)
	item.set_editable(0, true)


## The line, the name in it: ticked, the name struck out and the
## new one after it.
func _draw_place(item: TreeItem, rect: Rect2) -> void:
	var place: Dictionary = _places.get(item, {})
	if place.is_empty():
		return
	var font := Ui.mono_font()
	var size := _tree.get_theme_font_size("font_size")
	var text: String = place.text
	var trimmed := text.strip_edges(true, false)
	var cut := text.length() - trimmed.length()
	var start := "%4d: " % int(place.line)
	var column := int(place.column) - 1 - cut
	var color := Ui.text_color()
	if place.maybe:
		color = Ui.faded(color)
	var at := rect.position + Vector2(4, (rect.size.y + font.get_ascent(size)
			- font.get_descent(size)) / 2)
	var dim := Ui.faded(Ui.text_color())
	at.x += _draw_text(font, size, at, start, dim)
	if column < 0:
		_draw_text(font, size, at, trimmed, color)
		return
	at.x += _draw_text(font, size, at, trimmed.left(column), color)
	var new_name := _new_name.text.strip_edges()
	var ticked := item.is_checked(0)
	if ticked and _name_ok and new_name != _name:
		var old_width := _draw_text(font, size, at, _name, Ui.error_color())
		var middle := at.y - font.get_ascent(size) * 0.3
		_tree.draw_line(Vector2(at.x, middle), Vector2(at.x + old_width, middle),
				Ui.error_color(), 1.0)
		at.x += old_width
		at.x += _draw_text(font, size, at, new_name, Ui.success_color())
	else:
		var width := font.get_string_size(_name, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x
		var accent := EditorInterface.get_editor_theme().get_color("accent_color", "Editor")
		var top := at - Vector2(0, font.get_ascent(size))
		var box := Rect2(top, Vector2(width, font.get_height(size)))
		_tree.draw_rect(box, Color(accent, 0.25))
		at.x += _draw_text(font, size, at, _name, color)
	_draw_text(font, size, at, trimmed.substr(column + _name.length()), color)


func _draw_text(font: Font, size: int, at: Vector2, text: String, color: Color) -> float:
	_tree.draw_string(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, size, color)
	return font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x


## A file's tick ticks its places; a place's sets its file's.
func _on_ticked() -> void:
	var item := _tree.get_edited()
	if item == null:
		return
	if item.get_parent() == _tree.get_root():
		for child in item.get_children():
			if _places.has(child) and int(_places[child].column) > 0:
				child.set_checked(0, item.is_checked(0))
	else:
		var parent := item.get_parent()
		var ticked := 0
		for child in parent.get_children():
			ticked += 1 if child.is_checked(0) else 0
		parent.set_checked(0, ticked == parent.get_child_count())
		parent.set_indeterminate(0, ticked > 0 and ticked < parent.get_child_count())
	_update_apply()
	_tree.queue_redraw()


func _on_activated() -> void:
	var item := _tree.get_selected()
	if item == null or not _places.has(item):
		return
	var place: Dictionary = _places[item]
	var file := "res://" + str(place.file)
	if file.ends_with(".gd"):
		ScriptEdits.open(file, int(place.line), maxi(int(place.column), 1))
	else:
		EditorInterface.select_file(file)
		if file.ends_with(".tscn"):
			EditorInterface.open_scene_from_path(file)


func _on_name_typed(_text: String) -> void:
	_name_ok = false
	_update_apply()
	_tree.queue_redraw()
	_check_timer.start()


func _update_apply() -> void:
	var new_name := _new_name.text.strip_edges()
	_apply.disabled = not _name_ok or new_name == "" or new_name == _name or _ticked().is_empty()


## The places ticked, each {file, line, column}.
func _ticked() -> Array:
	var places := []
	for item: TreeItem in _places:
		if item.is_checked(0) and int(_places[item].column) > 0:
			var place: Dictionary = _places[item]
			places.append({ "file": place.file, "line": place.line, "column": place.column })
	return places


func _confirm() -> void:
	if not _check_timer.is_stopped():
		return
	_update_apply()
	if not _apply.disabled:
		rename_confirmed.emit(_new_name.text.strip_edges(), _ticked())


## The first column, from 0, where `name` stands as a whole word in `text`,
## or -1.
static func _word_in(text: String, name: String) -> int:
	var at := text.find(name)
	while at >= 0:
		var before := text.unicode_at(at - 1) if at > 0 else 32
		var end := at + name.length()
		var after := text.unicode_at(end) if end < text.length() else 32
		if not _is_name_char(before) and not _is_name_char(after):
			return at
		at = text.find(name, at + 1)
	return -1


static func _is_name_char(c: int) -> bool:
	return (
		(c >= 48 and c <= 57) or (c >= 65 and c <= 90) or (c >= 97 and c <= 122) or c == 95
		or c > 127
	)


static func _line_of(file: String, line: int) -> String:
	var code_edit := ScriptEdits.code_edit_for(file)
	if code_edit != null and line - 1 < code_edit.get_line_count():
		return code_edit.get_line(line - 1)
	var lines := FileAccess.get_file_as_string(file).split("\n")
	return lines[line - 1] if line >= 1 and line - 1 < lines.size() else ""
