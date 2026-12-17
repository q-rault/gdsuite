@tool
extends Control
## The project's scripts and which uses which, from code health: the Graph
## view of the Problems dock. It shows the whole project as a map
## (`project_map.gd`), or the script edited among its neighbours on the same
## map, and moves and zooms them. Without the map (an older program),
## Current shows the script between its neighbours (`script_columns.gd`).
##
## Wheel or pinch: zoom. Drag or two fingers: move. Click: select and frame.
## Double-click: open.

## A script was selected; "" for none.
signal script_selected(path: String)
signal script_opened(path: String)

const Ui = preload("ui.gd")
const Problem = preload("problem.gd")
const GraphData = preload("graph_data.gd")
const GraphView = preload("graph_view.gd")
const ProjectMap = preload("project_map.gd")
const MapLegend = preload("map_legend.gd")
const ScriptColumns = preload("script_columns.gd")

const MARGIN := 12.0
const MIN_ZOOM := 0.2
const MAX_ZOOM := 3.0
## How long the view takes to frame a script, in seconds.
const MOVE_TIME := 0.35
const HELP := (
	"Click a script to see what it is linked to, double-click to open it. Wheel: zoom. "
	+ "Drag: move."
)
const CURRENT_HELP := "An arrow goes from a script to one it uses; a red one is part of a cycle. "
const MAP_CURRENT_HELP := "The script you're editing, among the scripts it is linked to. "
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
var _legend: MapLegend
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
## The view's move to a script, while it lasts.
var _move: Tween


func _init() -> void:
	size_flags_vertical = SIZE_EXPAND_FILL
	size_flags_horizontal = SIZE_EXPAND_FILL
	clip_contents = true
	focus_mode = FOCUS_CLICK
	set_process(false)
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
	_add_zoom_buttons()
	_legend = MapLegend.new(_map)
	_legend.set_anchors_and_offsets_preset(PRESET_BOTTOM_LEFT, PRESET_MODE_MINSIZE, 6)
	_legend.grow_vertical = GROW_DIRECTION_BEGIN
	add_child(_legend)


## −, fit and + in the bottom right corner, for those without a wheel.
func _add_zoom_buttons() -> void:
	var buttons := HBoxContainer.new()
	buttons.set_anchors_and_offsets_preset(PRESET_BOTTOM_RIGHT, PRESET_MODE_MINSIZE, 6)
	buttons.grow_horizontal = GROW_DIRECTION_BEGIN
	buttons.grow_vertical = GROW_DIRECTION_BEGIN
	add_child(buttons)
	var middle := func() -> Vector2: return size / 2
	Ui.button(buttons, "ZoomLess", "", "Zoom out", func() -> void: _zoom_at(middle.call(), 1 / 1.4))
	Ui.button(buttons, "DistractionFree", "", "Show it all", _show_all)
	Ui.button(buttons, "ZoomMore", "", "Zoom in", func() -> void: _zoom_at(middle.call(), 1.4))


func _show_all() -> void:
	_frame([], true)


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
	# On the map, the view moves from what it showed to what it shows.
	var smooth := _fit_view_ready() and _data.has_map()
	_whole = whole
	_columns.focus = focus
	_layout(not smooth)
	if smooth and whole:
		_frame([], true)
	elif smooth:
		_frame_script(focus)


func select(path: String) -> void:
	_selected = path
	if _view == _map and path != "":
		_map.show_script(path)
	queue_redraw()


## What `path` uses, and what uses it.
func uses(path: String) -> Array:
	return _data.uses(path)


func used_by(path: String) -> Array:
	return _data.used_by(path)


func lines_of(path: String) -> int:
	return _data.lines_of(path)


## The selected script, what it uses and what uses it, as BBCode: a line
## per folder, with each script by its name.
func details() -> String:
	var dim := Ui.faded(Ui.text_color()).to_html()
	var on_map := _view == _map
	# In Current, the script edited until another is selected.
	var path := _selected if _selected != "" or _whole or not on_map else _columns.focus
	if path == "":
		var help := ProjectMap.HELP if _whole else (MAP_CURRENT_HELP if on_map else CURRENT_HELP)
		return "[color=#%s]%s[/color]" % [dim, help + HELP]
	var size := "%d lines" % lines_of(path)
	if _data.is_file(path):
		size = _data.kinds[path]
	var title := "%s  [color=#%s]%s" % [Problem.script_link(path), dim, size]
	if on_map:
		title += ", " + _map.groups_text(path)
	title += "[/color]"
	if _whole:
		title += "  [url=links:%s]Show only its links[/url]" % path
	var lines := PackedStringArray([title])
	# On the map, each way has the colour of its links.
	var uses_color := _map.uses_color() if on_map else Ui.text_color()
	var used_color := _map.used_by_color() if on_map else Ui.text_color()
	var parts := [
		["Uses", uses_color, uses(path).map(
			func(to: String) -> Array: return [to, path, to]
		)],
		["Used by", used_color, used_by(path).map(
			func(from: String) -> Array: return [from, from, path]
		)],
	]
	for part: Array in parts:
		_add_part(lines, part[0], part[1], part[2], _link)
	if on_map and _map.shows_files():
		var holds: Array = _data.file_uses(path).map(
			func(to: String) -> Array: return [to, path, to]
		)
		var held: Array = _data.file_used_by(path).map(
			func(from: String) -> Array: return [from, from, path]
		)
		_add_part(lines, "Holds or uses", uses_color, holds, _file_link)
		_add_part(lines, "Held or used by", used_color, held, _file_link)
	if on_map and _map.shows_signals():
		var signal_color := Ui.text_color()
		var listens: Array = _data.listens_to(path).map(
			func(link: Array) -> Array: return [link[1], link]
		)
		var heard: Array = _data.heard_by(path).map(
			func(link: Array) -> Array: return [link[0], link]
		)
		_add_part(lines, "Listens to the signals of", signal_color, listens, _signal_link)
		_add_part(lines, "Its signals are heard by", signal_color, heard, _signal_link)
	if _data.in_cycle(path):
		lines.append("[color=#%s]%s[/color]" % [dim, IN_CYCLE])
	return "\n".join(lines)


## A title of `color` with their number, then the `items` a line per folder:
## each item starts with its script's path, and `link` makes its text.
func _add_part(
	lines: PackedStringArray, title: String, color: Color, items: Array, link: Callable
) -> void:
	if items.is_empty():
		return
	lines.append("[color=#%s]%s[/color] [color=#%s]%d[/color]" % [
		color.to_html(), title, Ui.faded(Ui.text_color()).to_html(), items.size(),
	])
	var folders := {}
	for item: Array in items:
		var folder: String = (item[0] as String).trim_prefix("res://").get_base_dir()
		if not folders.has(folder):
			folders[folder] = []
		folders[folder].append(link.callv(item))
	var names := folders.keys()
	names.sort()
	for folder: String in names:
		var shown := Problem.escape(folder if folder != "" else "res:/")
		lines.append("[indent][color=#%s]%s/[/color]  %s[/indent]" % [
			Ui.faded(Ui.text_color()).to_html(), shown, "  ·  ".join(folders[folder]),
		])


## The script at the other end of a signal `link` than `path`, by its name,
## then the signal and where it is connected.
func _signal_link(path: String, link: Array) -> String:
	return "%s [color=#%s]%s, [url=at:%d:%s]line %d[/url][/color]" % [
		_name_link(path), Ui.faded(Ui.text_color()).to_html(), link[3], link[2], link[0],
		link[2],
	]


## `path` by its name, then how and where `from` uses `to`.
func _link(path: String, from: String, to: String) -> String:
	var how: String = HOW.get(_data.how.get([from, to], ""), "uses it")
	var line: int = _data.line.get([from, to], 1)
	return "%s [color=#%s]%s, [url=at:%d:%s]line %d[/url][/color]" % [
		_name_link(path), Ui.faded(Ui.text_color()).to_html(), how, line, from, line,
	]


## `path` by its name, then how and where the file `from` uses `to`.
func _file_link(path: String, from: String, to: String) -> String:
	var how: Array = _data.file_how.get([from, to], ["uses", 1])
	return "%s [color=#%s]%s, [url=at:%d:%s]line %d[/url][/color]" % [
		_name_link(path), Ui.faded(Ui.text_color()).to_html(),
		ProjectMap.FILE_HOW.get(how[0], how[0]), how[1], from, how[1],
	]


## A link that opens `path`, named by its file.
static func _name_link(path: String) -> String:
	return "[url=open:%s]%s[/url]" % [path, Problem.escape(path.get_file())]


# --- Layout ------------------------------------------------------------------


func _layout(fit: bool) -> void:
	_view = _map if _whole or _data.has_map() else _columns
	_bar.visible = _view == _map and _data.has_map()
	if _view == _map:
		_map.layout()
	else:
		_columns.layout(_columns.focus)
	if not _view.places.has(_selected):
		_selected = ""
	_fit_pending = _fit_pending or fit
	queue_redraw()


## Shows all of the layout, no larger than its natural size; on the map in
## Current, the script edited and its neighbours.
func _fit() -> void:
	_fit_pending = false
	if not _fit_view_ready():
		return
	_view.fit_zoom = _zoom_for(_view.bounds())
	if _view == _map and not _whole and _columns.focus != "":
		_frame_script(_columns.focus, false)
	else:
		_frame([], false)


func _fit_view_ready() -> bool:
	return not _view.places.is_empty() and size.x > 0 and size.y > 0


## The zoom that shows all of `bounds`, before zoom, no larger than its
## natural size.
func _zoom_for(bounds: Rect2) -> float:
	var editor_scale := EditorInterface.get_editor_scale()
	var room := size - Vector2.ONE * 2 * MARGIN * editor_scale - Vector2(0, _view.top_room())
	var zoom := minf(room.x / maxf(bounds.size.x, 1), room.y / maxf(bounds.size.y, 1))
	return clampf(zoom, MIN_ZOOM, editor_scale * 1.5)


## Shows `path` and the scripts linked to it, moving there in `MOVE_TIME`
## when `smooth`.
func _frame_script(path: String, smooth := true) -> void:
	if not _view.places.has(path):
		return
	_frame([path] + _map.neighbours(path), smooth)


## Shows the scripts `paths`, or all of them when it is empty.
func _frame(paths: Array, smooth: bool) -> void:
	if not _fit_view_ready():
		return
	var bounds := _view.bounds()
	if not paths.is_empty():
		bounds = Rect2(_view.places[paths[0]], Vector2.ZERO)
		for path: String in paths:
			if _view.places.has(path):
				var radius: float = _data.radius.get(path, 0.0)
				bounds = bounds.merge(Rect2(_view.places[path] - Vector2.ONE * radius,
						Vector2.ONE * radius * 2))
	var zoom := clampf(_zoom_for(bounds), MIN_ZOOM, MAX_ZOOM * EditorInterface.get_editor_scale())
	if paths.is_empty():
		zoom = minf(zoom, EditorInterface.get_editor_scale())
	var middle := (size + Vector2(0, _view.top_room())) / 2
	var center := bounds.get_center()
	if _move != null:
		_move.kill()
	if not smooth:
		_set_view(zoom, middle - center * zoom)
		queue_redraw()
		return
	var from_zoom := _view.zoom
	var from_center := (middle - _view.offset) / _view.zoom
	_move = create_tween().set_trans(Tween.TRANS_CUBIC).set_ease(Tween.EASE_OUT)
	_move.tween_method(
		func(t: float) -> void:
			var now := from_zoom * pow(zoom / from_zoom, t)
			_set_view(now, middle - from_center.lerp(center, t) * now)
			queue_redraw(),
		0.0, 1.0, MOVE_TIME
	)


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
	_view.draw(_lit(), _selected)
	# Redrawn every frame while something moves.
	set_process(_view == _map and _map.animating)
	_legend.visible = _view == _map and _view.message == ""


func _process(_delta: float) -> void:
	queue_redraw()


## The script whose links are shown: the one pointed at, else the one
## selected, else in Current the one edited.
func _lit() -> String:
	for path: String in [_hovered, _selected]:
		if path != "":
			return path
	return _columns.focus if not _whole and _view == _map else ""


# --- Mouse -------------------------------------------------------------------


func _gui_input(event: InputEvent) -> void:
	var motion := event as InputEventMouseMotion
	if motion != null:
		if _dragging:
			_stop_moving()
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
	if _on_gesture(event):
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
		elif _view == _map:
			_frame_script(path)
	elif click.double_click:
		_frame([], true)
	else:
		_select("")
		_dragging = true


func _select(path: String) -> void:
	if path == "" and _selected == "":
		return
	select(path)
	script_selected.emit(path)


## A trackpad's pinch zooms and its two fingers move the view; with Ctrl or
## Cmd, they zoom.
func _on_gesture(event: InputEvent) -> bool:
	var pinch := event as InputEventMagnifyGesture
	if pinch != null:
		_zoom_at(pinch.position, pinch.factor)
		return true
	var pan := event as InputEventPanGesture
	if pan == null:
		return false
	if pan.ctrl_pressed or pan.meta_pressed:
		_zoom_at(pan.position, 1.0 - pan.delta.y * 0.05)
	else:
		_stop_moving()
		_set_view(_view.zoom, _view.offset - pan.delta * 12 * EditorInterface.get_editor_scale())
		queue_redraw()
	return true


func _stop_moving() -> void:
	if _move != null:
		_move.kill()
		_move = null


func _zoom_at(at: Vector2, factor: float) -> void:
	_stop_moving()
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
	if _data.is_file(path):
		return "%s\n%s · holds or uses %d · held or used by %d" % [
			path, _data.kinds[path], _data.file_uses(path).size(), _data.file_used_by(path).size(),
		]
	return "%s\n%d lines · uses %d · used by %d\n%d errors, %d warnings" % [
		path, lines_of(path), uses(path).size(), used_by(path).size(), count.get("errors", 0),
		count.get("warnings", 0),
	]
