@tool
extends Control
## The project's scripts and which uses which, from code health: the Graph
## view of the Problems dock. It shows the whole project as a map
## (`project_map.gd`), or one script between its neighbours
## (`script_columns.gd`), and moves and zooms them.
##
## Wheel: zoom. Drag: move. Click: select. Double-click: open.

## A script was selected; "" for none.
signal script_selected(path: String)
signal script_opened(path: String)

const Ui = preload("ui.gd")
const Problem = preload("problem.gd")
const GraphData = preload("graph_data.gd")
const GraphView = preload("graph_view.gd")
const ProjectMap = preload("project_map.gd")
const ScriptColumns = preload("script_columns.gd")

const MARGIN := 12.0
const MIN_ZOOM := 0.2
const MAX_ZOOM := 2.0
const HELP := (
	"Click a script to see what it is linked to, double-click to open it. Wheel: zoom. "
	+ "Drag: move."
)
const CURRENT_HELP := "An arrow goes from a script to one it uses; a red one is part of a cycle. "
## How a script uses another, as the details say it, as the health report does.
const HOW := {
	"extends": "extends it",
	"preload": "preloads it",
	"load": "loads it",
	"class": "class name",
	"autoload": "autoload",
	"scene": "through a scene",
	"folder": "loads its folder",
	"path": "names its path",
}
const IN_CYCLE := (
	"Part of a dependency cycle: these scripts can't be changed or tested alone. Let one side "
	+ "emit a signal the other connects to, or move what they share to a script both use."
)

var _data := GraphData.new()
var _map: ProjectMap
var _columns: ScriptColumns
## The view shown: the map, or the columns.
var _view: GraphView
var _whole := true
var _selected := ""
var _hovered := ""
var _dragging := false
## Fit the layout in the view at the next draw: it has no size before.
var _fit_pending := true
## Over the map: its groups, the search, and the groups to show.
var _bar: HFlowContainer


func _init() -> void:
	size_flags_vertical = SIZE_EXPAND_FILL
	size_flags_horizontal = SIZE_EXPAND_FILL
	clip_contents = true
	focus_mode = FOCUS_CLICK
	resized.connect(_on_resized)
	_bar = Ui.toolbar()
	_bar.set_anchors_and_offsets_preset(PRESET_TOP_WIDE)
	_bar.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(_bar)
	_map = ProjectMap.new(_data, self)
	_columns = ScriptColumns.new(_data, self)
	_view = _map
	_map.build_bar(_bar, _layout)
	_map.search().text_submitted.connect(func(_text: String) -> void: _select(_map.found()))


## Shows `graph`, as `gdsuite health --quick --report json` gives it.
func set_graph(graph: Dictionary) -> void:
	_data.load_graph(graph)
	_layout(false)


## path -> {errors, warnings}: the problems listed for each script.
func set_counts(counts: Dictionary) -> void:
	_data.counts = counts
	queue_redraw()


## Shows the whole project, or only `script` with what it is linked to.
func set_scope(whole: bool, script: String) -> void:
	var focus := "" if whole else script
	if whole == _whole and focus == _columns.focus:
		return
	_whole = whole
	_columns.focus = focus
	_layout(true)


func select(path: String) -> void:
	_selected = path
	if _whole and path != "":
		_map.show_script(path)
	queue_redraw()


## What `path` uses, and what uses it.
func uses(path: String) -> Array:
	return _data.uses(path)


func used_by(path: String) -> Array:
	return _data.used_by(path)


func lines_of(path: String) -> int:
	return _data.lines_of(path)


## The selected script, what it uses and what uses it, as BBCode.
func details() -> String:
	var dim := Ui.faded(Ui.text_color()).to_html()
	if _selected == "":
		var help := ProjectMap.HELP if _whole else CURRENT_HELP
		return "[color=#%s]%s[/color]" % [dim, help + HELP]
	var title := "%s  [color=#%s]%d lines" % [
		Problem.script_link(_selected), dim, lines_of(_selected),
	]
	if _whole:
		title += ", " + _map.groups_text(_selected)
	title += "[/color]"
	if _whole:
		title += "  [url=links:%s]Show only its links[/url]" % _selected
	var lines := PackedStringArray([title])
	# On the map, each way has the colour of its arrows.
	var uses_color := _map.uses_color() if _whole else Ui.text_color()
	var used_color := _map.used_by_color() if _whole else Ui.text_color()
	var uses_links: Array = uses(_selected).map(
		func(to: String) -> String: return _link(to, _selected, to)
	)
	var used_links: Array = used_by(_selected).map(
		func(from: String) -> String: return _link(from, from, _selected)
	)
	for part: Array in [["Uses", uses_links, uses_color], ["Used by", used_links, used_color]]:
		if not part[1].is_empty():
			lines.append("[color=#%s]%s[/color] %s" % [
				(part[2] as Color).to_html(), part[0], ", ".join(part[1]),
			])
	if _whole and _map.shows_signals():
		for part: Array in [
			["Listens to", _data.listens_to(_selected), 1],
			["Heard by", _data.heard_by(_selected), 0],
		]:
			var links: Array = part[1].map(_signal_link.bind(part[2]))
			if not links.is_empty():
				lines.append("%s %s" % [part[0], ", ".join(links)])
	if _data.in_cycle(_selected):
		lines.append("[color=#%s]%s[/color]" % [dim, IN_CYCLE])
	return "\n".join(lines)


## The script at `end` of a signal `link`, then the signal and where it is
## connected: a link to each.
func _signal_link(link: Array, end: int) -> String:
	return "%s [color=#%s](%s, [url=at:%d:%s]line %d[/url])[/color]" % [
		Problem.script_link(link[end]), Ui.faded(Ui.text_color()).to_html(), link[3], link[2],
		link[0], link[2],
	]


## `path`, then how and where `from` uses `to`: a link to each.
func _link(path: String, from: String, to: String) -> String:
	var how: String = HOW.get(_data.how.get([from, to], ""), "uses it")
	var line: int = _data.line.get([from, to], 1)
	return "%s [color=#%s](%s, [url=at:%d:%s]line %d[/url])[/color]" % [
		Problem.script_link(path), Ui.faded(Ui.text_color()).to_html(), how, line, from, line,
	]


# --- Layout ------------------------------------------------------------------


func _layout(fit: bool) -> void:
	_view = _map if _whole else _columns
	_bar.visible = _whole and _data.has_map()
	if _whole:
		_map.layout()
	else:
		_columns.layout(_columns.focus)
	if not _view.places.has(_selected):
		_selected = ""
	_fit_pending = _fit_pending or fit
	queue_redraw()


## Shows all of the layout, no larger than its natural size.
func _fit() -> void:
	_fit_pending = false
	if _view.places.is_empty() or size.x <= 0 or size.y <= 0:
		return
	var bounds := _view.bounds()
	var editor_scale := EditorInterface.get_editor_scale()
	var top := _view.top_room()
	var room := size - Vector2.ONE * 2 * MARGIN * editor_scale - Vector2(0, top)
	var zoom := clampf(minf(room.x / bounds.size.x, room.y / bounds.size.y), MIN_ZOOM, editor_scale)
	_set_view(zoom, (size + Vector2(0, top)) / 2 - bounds.get_center() * zoom)
	_view.fit_zoom = zoom


func _set_view(zoom: float, offset: Vector2) -> void:
	for view: GraphView in [_map, _columns]:
		view.zoom = zoom
		view.offset = offset


func _on_resized() -> void:
	_fit_pending = true
	queue_redraw()


# --- Drawing -----------------------------------------------------------------


func _draw() -> void:
	if _fit_pending:
		_fit()
	if _view.message != "":
		var font := get_theme_default_font()
		var at := Vector2(MARGIN, size.y / 2) * EditorInterface.get_editor_scale()
		at.y = size.y / 2
		if _view.places.size() <= 1:
			at.y = MARGIN * 2 * EditorInterface.get_editor_scale()
		var dim := Ui.faded(Ui.text_color())
		draw_string(font, at, _view.message, HORIZONTAL_ALIGNMENT_LEFT, -1, Ui.font_size(), dim)
	_view.draw(_hovered if _hovered != "" else _selected, _selected)


# --- Mouse -------------------------------------------------------------------


func _gui_input(event: InputEvent) -> void:
	var motion := event as InputEventMouseMotion
	if motion != null:
		if _dragging:
			_set_view(_view.zoom, _view.offset + motion.relative)
			queue_redraw()
		elif _view.script_at(motion.position) != _hovered:
			_hovered = _view.script_at(motion.position)
			mouse_default_cursor_shape = CURSOR_POINTING_HAND if _hovered != "" else CURSOR_ARROW
			queue_redraw()
		return
	var key := event as InputEventKey
	if key != null and key.pressed and key.keycode == KEY_ESCAPE:
		_select("")
		accept_event()
		return
	var click := event as InputEventMouseButton
	if click == null:
		return
	match click.button_index:
		MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN:
			if click.pressed:
				var factor := 1.15 if click.button_index == MOUSE_BUTTON_WHEEL_UP else 1 / 1.15
				_zoom_at(click.position, factor)
				accept_event()
		MOUSE_BUTTON_MIDDLE:
			_dragging = click.pressed
		MOUSE_BUTTON_LEFT:
			_on_left_button(click)


func _on_left_button(click: InputEventMouseButton) -> void:
	_dragging = false
	if not click.pressed:
		return
	var path := _view.script_at(click.position)
	if path != "":
		_select(path)
		if click.double_click:
			script_opened.emit(path)
	elif click.double_click:
		_fit()
		queue_redraw()
	else:
		_select("")
		_dragging = true


func _select(path: String) -> void:
	if path == "" and _selected == "":
		return
	select(path)
	script_selected.emit(path)


func _zoom_at(at: Vector2, factor: float) -> void:
	var zoom := clampf(_view.zoom * factor, MIN_ZOOM, MAX_ZOOM * EditorInterface.get_editor_scale())
	_set_view(zoom, at - (at - _view.offset) * zoom / _view.zoom)
	queue_redraw()


func _notification(what: int) -> void:
	if what == NOTIFICATION_MOUSE_EXIT and _hovered != "":
		_hovered = ""
		queue_redraw()


func _get_tooltip(at_position: Vector2) -> String:
	var path := _view.script_at(at_position)
	if path == "":
		return ""
	var count: Dictionary = _data.counts.get(path, {})
	return "%s\n%d lines · uses %d · used by %d\n%d errors, %d warnings" % [
		path, lines_of(path), uses(path).size(), used_by(path).size(), count.get("errors", 0),
		count.get("warnings", 0),
	]
