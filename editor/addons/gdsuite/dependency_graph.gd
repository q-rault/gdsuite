@tool
extends Control
## The project's scripts and which uses which, from code health: the Graph
## view of the Problems dock. The whole project is a map: a circle per script,
## near those it is linked to, as large as the script is long, in its folder's
## colour. One script is a box between those that use it and those it uses.
## Both show the number of each script's problems, and an arrow is red when it
## is part of a cycle.
##
## Wheel: zoom. Drag: move. Click: select. Double-click: open.

## A script was selected; "" for none.
signal script_selected(path: String)
signal script_opened(path: String)

const Ui = preload("ui.gd")
const Problem = preload("problem.gd")

const BOX := Vector2(170, 22)
const GAP := Vector2(80, 6)
const MARGIN := 12.0
const MIN_ZOOM := 0.2
const MAX_ZOOM := 2.0
## Below this zoom the names can't be read: they are left out.
const NAMES_ZOOM := 0.45
## The map's circles: their radius, for the shortest script and the longest.
const RADIUS := Vector2(4, 14)
## The smallest a circle is drawn, in pixels at 100%.
const MIN_RADIUS := 3.0
## The colours of the folders with the most scripts; the others share a grey.
## None is red or yellow: those are problems.
const FOLDER_COLORS: Array[Color] = [
	Color("7f8cff"), Color("3fb37f"), Color("c678dd"), Color("2fa9c4"), Color("e06c9f"),
	Color("8fb339"), Color("b98a5e"), Color("5f93d8"),
]
const OTHER_COLOR := Color("8a8f98")
const OTHER_FOLDERS := "other"
const HELP := (
	"An arrow goes from a script to one it uses; a red one is part of a cycle. Click a script to "
	+ "see what it is linked to, double-click to open it. Wheel: zoom. Drag: move."
)
const MAP_HELP := "A circle is a script: its size is its length, its color its folder. "
const NO_DATA := "The graph shows once Health has run: press Check."
const NO_SCRIPT := "No script of the project is open in the script editor."
const ALONE := "%s uses no other script, and none uses it."
const NONE_LINKED := "No script of the project uses another."
const OLD_PROGRAM := "The map of the project needs a newer gdsuite program. Current still works."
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

## "res://a.gd" -> [the scripts it uses], and -> [those that use it].
var _uses := {}
var _used_by := {}
## Every script of the project -> its number of lines.
var _scripts := {}
## [from, to] of the arrows within a cycle, as keys.
var _cycle_edges := {}
## [from, to] -> how `from` uses `to`: "extends", "class"... (see HOW).
var _how := {}
## [from, to] -> the first line of `from` that uses `to`.
var _lines := {}
## Every linked script -> its place on the map, and every script -> its folder.
var _map := {}
var _folders := {}
## The folders on the map with a colour of their own -> that colour.
var _folder_colors := {}
## The folders the map leaves out.
var _hidden := {}
## path -> {errors, warnings}
var _counts := {}
## The script to show with its neighbours, or "" for the whole project.
var _focus := ""
var _whole := true
var _selected := ""
var _hovered := ""
## path -> Vector2, its place in the layout: the middle of its circle, or the
## corner of its box.
var _places := {}
var _offset := Vector2.ZERO
var _zoom := 1.0
var _dragging := false
## What says why nothing is shown.
var _message := NO_DATA
## Fit the layout in the view at the next draw: it has no size before.
var _fit_pending := true
## Over the map: the search, and the folders to show.
var _bar: HFlowContainer
var _search: LineEdit
## folder -> its toggle.
var _folder_toggles := {}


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
	_search = LineEdit.new()
	_search.placeholder_text = "Find a script"
	_search.clear_button_enabled = true
	_search.custom_minimum_size.x = 160 * EditorInterface.get_editor_scale()
	_search.text_changed.connect(func(_text: String) -> void: queue_redraw())
	_search.text_submitted.connect(func(_text: String) -> void: _select_found())
	_bar.add_child(_search)


## Shows `graph`, as `gdsuite health --quick --report json` gives it.
func set_graph(graph: Dictionary) -> void:
	_uses.clear()
	_used_by.clear()
	_scripts.clear()
	_cycle_edges.clear()
	_map.clear()
	_folders.clear()
	for script: Dictionary in graph.get("scripts", []):
		var path := "res://" + str(script.path)
		_scripts[path] = int(script.get("lines", 0))
		_folders[path] = str(script.get("folder", ""))
		if script.has("place"):
			_map[path] = Vector2(script.place[0], script.place[1])
	_how.clear()
	_lines.clear()
	for edge: Array in graph.get("edges", []):
		var from := "res://" + str(edge[0])
		var to := "res://" + str(edge[1])
		_lines[[from, to]] = int(edge[2])
		if edge.size() > 3:
			_how[[from, to]] = str(edge[3])
		if not _uses.has(from):
			_uses[from] = []
		if not _used_by.has(to):
			_used_by[to] = []
		_uses[from].append(to)
		_used_by[to].append(from)
	for cycle: Array in graph.get("cycles", []):
		var members := {}
		for path: Variant in cycle:
			members["res://" + str(path)] = true
		for from: String in members:
			for to: String in _uses.get(from, []):
				if members.has(to):
					_cycle_edges[[from, to]] = true
	_show_folders()
	_layout(false)


## path -> {errors, warnings}: the problems listed for each script.
func set_counts(counts: Dictionary) -> void:
	_counts = counts
	queue_redraw()


## Shows the whole project, or only `script` with what it is linked to.
func set_scope(whole: bool, script: String) -> void:
	var focus := "" if whole else script
	if whole == _whole and focus == _focus:
		return
	_whole = whole
	_focus = focus
	_layout(true)


func select(path: String) -> void:
	_selected = path
	if _whole and path != "" and _hidden.has(_folder(path)):
		(_folder_toggles[_folder(path)] as Button).button_pressed = true
	queue_redraw()


## What `path` uses, and what uses it.
func uses(path: String) -> Array:
	return _uses.get(path, [])


func used_by(path: String) -> Array:
	return _used_by.get(path, [])


func lines_of(path: String) -> int:
	return _scripts.get(path, 0)


## The selected script, what it uses and what uses it, as BBCode.
func details() -> String:
	var dim := Ui.faded(Ui.text_color()).to_html()
	if _selected == "":
		return "[color=#%s]%s[/color]" % [dim, (MAP_HELP if _whole else "") + HELP]
	var title := "%s  [color=#%s]%d lines[/color]" % [
		Problem.script_link(_selected), dim, lines_of(_selected),
	]
	if _whole:
		title += "  [url=links:%s]Show only its links[/url]" % _selected
	var lines := PackedStringArray([title])
	# On the map, each way has the colour of its arrows.
	var uses_color := _uses_color() if _whole else Ui.text_color()
	var used_color := _used_by_color() if _whole else Ui.text_color()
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
	for edge: Array in _cycle_edges:
		if _selected in edge:
			lines.append("[color=#%s]%s[/color]" % [dim, IN_CYCLE])
			break
	return "\n".join(lines)


## `path`, then how and where `from` uses `to`: a link to each.
func _link(path: String, from: String, to: String) -> String:
	var how: String = HOW.get(_how.get([from, to], ""), "uses it")
	var line: int = _lines.get([from, to], 1)
	return "%s [color=#%s](%s, [url=at:%d:%s]line %d[/url])[/color]" % [
		Problem.script_link(path), Ui.faded(Ui.text_color()).to_html(), how, line, from, line,
	]


# --- The folders -------------------------------------------------------------


## A toggle per folder of the map, those with the most scripts first.
func _show_folders() -> void:
	var counts := {}
	for path: String in _map:
		counts[_folders[path]] = counts.get(_folders[path], 0) + 1
	var folders := counts.keys()
	folders.sort_custom(
		func(a: String, b: String) -> bool:
			return counts[a] > counts[b] if counts[a] != counts[b] else a < b
	)
	var colors := {}
	for folder: String in folders:
		# One folder over the limit is shown as well as "other" would be.
		if colors.size() < FOLDER_COLORS.size():
			colors[folder] = FOLDER_COLORS[colors.size()]
		else:
			colors[OTHER_FOLDERS] = OTHER_COLOR
	if colors == _folder_colors:
		return
	_folder_colors = colors
	for folder: String in _folder_toggles:
		_folder_toggles[folder].queue_free()
	_folder_toggles.clear()
	for folder: String in colors:
		var text := folder if folder != "" else "res://"
		var tooltip := "Show the scripts of " + text
		var dot := _dot_icon(colors[folder])
		var toggle := Ui.counted_toggle(_bar, dot, text, tooltip, _on_folder_toggled)
		toggle.button_pressed = not _hidden.has(folder)
		_folder_toggles[folder] = toggle


## A dot of `color`, at the editor's 16 pixels.
static func _dot_icon(color: Color) -> Texture2D:
	return Ui.svg_icon(
		'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">'
		+ '<circle cx="8" cy="8" r="5" fill="#%s"/></svg>' % color.to_html(false)
	)


func _on_folder_toggled() -> void:
	for folder: String in _folder_toggles:
		if _folder_toggles[folder].button_pressed:
			_hidden.erase(folder)
		else:
			_hidden[folder] = true
	_layout(false)


## The toggle `path` belongs to.
func _folder(path: String) -> String:
	var folder: String = _folders.get(path, "")
	return folder if _folder_colors.has(folder) else OTHER_FOLDERS


## Whether the search finds `path`, by its name, or its folder too with a "/".
func _is_found(path: String) -> bool:
	var text := _search.text.strip_edges()
	return text == "" or (path if "/" in text else path.get_file()).containsn(text)


## Selects the script the search finds: the one with the shortest name, so
## that "player" is player.gd rather than player_base.gd.
func _select_found() -> void:
	var found := _places.keys().filter(_is_found)
	if _search.text == "" or found.is_empty():
		return
	found.sort_custom(
		func(a: String, b: String) -> bool: return a.get_file().length() < b.get_file().length()
	)
	_search.clear()
	_select(found[0])


# --- Layout ------------------------------------------------------------------


func _layout(fit: bool) -> void:
	_places.clear()
	_message = ""
	_bar.visible = _whole and not _map.is_empty()
	if _whole:
		_place_map()
	else:
		_place_columns(_script_columns())
	if not _places.has(_selected):
		_selected = ""
	_fit_pending = _fit_pending or fit
	queue_redraw()


## Every linked script of the folders shown, where gdsuite placed it.
func _place_map() -> void:
	if _scripts.is_empty():
		_message = NO_DATA
	elif _map.is_empty():
		_message = NONE_LINKED if _uses.is_empty() else OLD_PROGRAM
	for path: String in _map:
		if not _hidden.has(_folder(path)):
			_places[path] = _map[path]


func _place_columns(columns: Array) -> void:
	for column in columns.size():
		var scripts: Array = columns[column]
		var height := scripts.size() * (BOX.y + GAP.y) - GAP.y
		for row in scripts.size():
			var x := column * (BOX.x + GAP.x)
			_places[scripts[row]] = Vector2(x, row * (BOX.y + GAP.y) - height / 2)


## The script, between those that use it and those it uses.
func _script_columns() -> Array:
	if _scripts.is_empty():
		_message = NO_DATA
		return []
	if not _scripts.has(_focus):
		_message = NO_SCRIPT
		return []
	var left: Array = used_by(_focus).duplicate()
	# In a cycle of two, a script is on both sides: once is enough.
	var right: Array = uses(_focus).filter(func(path: String) -> bool: return not path in left)
	if left.is_empty() and right.is_empty():
		_message = ALONE % _focus.get_file()
	left.sort()
	right.sort()
	return [left, [_focus], right].filter(func(column: Array) -> bool: return not column.is_empty())


func _radius(path: String) -> float:
	return minf(RADIUS.x + sqrt(lines_of(path)) / 3, RADIUS.y)


## What `path` takes on screen.
func _rect(path: String) -> Rect2:
	var at := _screen(_places[path])
	if not _whole:
		return Rect2(at, BOX * _zoom)
	return Rect2(at, Vector2.ZERO).grow(_screen_radius(path))


func _screen_radius(path: String) -> float:
	return maxf(_radius(path) * _zoom, MIN_RADIUS * EditorInterface.get_editor_scale())


## Shows all of the layout, no larger than its natural size.
func _fit() -> void:
	_fit_pending = false
	if _places.is_empty() or size.x <= 0 or size.y <= 0:
		return
	var script_size := Vector2.ZERO if _whole else BOX
	var bounds := Rect2(_places.values()[0], script_size)
	for path: String in _places:
		bounds = bounds.merge(Rect2(_places[path], script_size))
	var editor_scale := EditorInterface.get_editor_scale()
	# The map leaves room for its bar, and for a name right of a circle.
	var top := _bar.size.y if _whole else 0.0
	if _whole:
		bounds = bounds.grow(RADIUS.y).grow_side(SIDE_RIGHT, BOX.x / 2)
	var room := size - Vector2.ONE * 2 * MARGIN * editor_scale - Vector2(0, top)
	_zoom = minf(room.x / bounds.size.x, room.y / bounds.size.y)
	_zoom = clampf(_zoom, MIN_ZOOM, editor_scale)
	_offset = (size + Vector2(0, top)) / 2 - bounds.get_center() * _zoom


func _on_resized() -> void:
	_fit_pending = true
	queue_redraw()


# --- Drawing -----------------------------------------------------------------


func _draw() -> void:
	if _fit_pending:
		_fit()
	var font := get_theme_default_font()
	var font_size := Ui.font_size()
	if _message != "":
		var at := Vector2(MARGIN, size.y / 2) * EditorInterface.get_editor_scale()
		at.y = size.y / 2
		if _places.is_empty() or _places.size() == 1:
			at.y = MARGIN * 2 * EditorInterface.get_editor_scale()
		var dim := Ui.faded(Ui.text_color())
		draw_string(font, at, _message, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, dim)
	var lit := _lit()
	# The arrows of the script pointed at or selected, over the others.
	for pass_index in 2:
		for from: String in _uses:
			for to: String in _uses[from]:
				var is_lit := from == lit or to == lit
				if is_lit == (pass_index == 1) and _places.has(from) and _places.has(to):
					_draw_arrow(from, to, is_lit, lit != "")
	if _whole:
		_draw_scripts(font, font_size, lit)
		return
	for path: String in _places:
		_draw_box(path, font, font_size, _is_faded(path, lit))


## The script whose links stand out: the one pointed at, or selected.
func _lit() -> String:
	return _hovered if _hovered != "" else _selected


func _is_faded(path: String, lit: String) -> bool:
	if _whole and not _is_found(path):
		return true
	if lit == "" or path == lit:
		return false
	return not (path in uses(lit) or path in used_by(lit))


func _draw_arrow(from: String, to: String, is_lit: bool, any_lit: bool) -> void:
	if _whole:
		_draw_map_arrow(from, to, is_lit, any_lit)
		return
	var start: Vector2 = _screen(_places[from] + Vector2(BOX.x, BOX.y / 2))
	var end: Vector2 = _screen(_places[to] + Vector2(0, BOX.y / 2))
	var color := Ui.text_color()
	color.a = 0.25
	if _cycle_edges.has([from, to]):
		color = Problem.severity_color("error")
	if is_lit:
		color.a = 1.0
	elif any_lit:
		color.a *= 0.3
	var reach := Vector2(maxf(absf(end.x - start.x) * 0.5, 30 * _zoom), 0)
	var points := PackedVector2Array()
	for step in 17:
		points.append(start.bezier_interpolate(start + reach, end - reach, end, step / 16.0))
	draw_polyline(points, color, 2.0 if is_lit else 1.0, true)
	_draw_head(end, Vector2.RIGHT, color)


## A straight arrow between two circles. Those of the script pointed at or
## selected say which way they go by their colour.
func _draw_map_arrow(from: String, to: String, is_lit: bool, any_lit: bool) -> void:
	var start := _screen(_places[from])
	var end := _screen(_places[to])
	var direction := start.direction_to(end)
	start += direction * _screen_radius(from)
	end -= direction * _screen_radius(to)
	if direction.dot(end - start) <= 0:
		return
	var color := Ui.text_color()
	color.a = 0.2
	if _cycle_edges.has([from, to]):
		color = Problem.severity_color("error")
	elif is_lit:
		color = _uses_color() if from == _lit() else _used_by_color()
	if not is_lit and (any_lit or _search.text != ""):
		color.a *= 0.3
	draw_line(start, end, color, 2.0 if is_lit else 1.0, true)
	_draw_head(end, direction, color)


func _draw_head(end: Vector2, direction: Vector2, color: Color) -> void:
	var head := maxf(8 * _zoom, 4.0)
	var back := end - direction * head
	var side := direction.orthogonal() * head / 2
	draw_colored_polygon(PackedVector2Array([end, back + side, back - side]), color)


func _uses_color() -> Color:
	return get_theme_color("accent_color", "Editor")


func _used_by_color() -> Color:
	return Ui.success_color()


## The colour that says how bad a script's problems are, `fallback` without.
func _problems_color(path: String, fallback: Color) -> Color:
	var count: Dictionary = _counts.get(path, {})
	if count.get("errors", 0) > 0:
		return Problem.severity_color("error")
	if count.get("warnings", 0) > 0:
		return Problem.severity_color("warning")
	return fallback


func _problems_count(path: String) -> int:
	var count: Dictionary = _counts.get(path, {})
	return count.get("errors", 0) + count.get("warnings", 0)


## The map's circles, then the names there is room for: those of the script
## pointed at or selected and of its neighbours, else the longest scripts'.
func _draw_scripts(font: Font, font_size: int, lit: String) -> void:
	var background := get_theme_color("base_color", "Editor")
	var named := []
	for path: String in _places:
		var faded := _is_faded(path, lit)
		var at := _screen(_places[path])
		var radius := _screen_radius(path)
		var color: Color = _folder_colors[_folder(path)]
		var ring := _problems_color(path, background)
		var width := 1.5 * EditorInterface.get_editor_scale()
		if path == _selected:
			ring = Ui.text_color()
			width *= 2
		draw_circle(at, radius + width, background.lerp(ring, 0.25 if faded else 1.0))
		draw_circle(at, radius, background.lerp(color, 0.25 if faded else 1.0))
		if not faded:
			named.append(path)
	named.sort_custom(
		func(a: String, b: String) -> bool:
			return a == lit or (b != lit and lines_of(a) > lines_of(b))
	)
	var taken: Array[Rect2] = [Rect2(Vector2.ZERO, _bar.size)]
	for path: String in named:
		_draw_name(path, font, font_size, taken)


## The name of `path` and the number of its problems, right of its circle,
## unless they would cover something of `taken`.
func _draw_name(path: String, font: Font, font_size: int, taken: Array[Rect2]) -> void:
	var text := path.get_file().trim_suffix(".gd")
	var total := _problems_count(path)
	var number := " %d" % total if total > 0 else ""
	var text_size := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size)
	var number_size := font.get_string_size(number, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size)
	var gap := 5 * EditorInterface.get_editor_scale()
	var at := _screen(_places[path]) + Vector2(_screen_radius(path) + gap, -text_size.y / 2)
	var area := Rect2(at, Vector2(text_size.x + number_size.x, text_size.y))
	if taken.any(func(other: Rect2) -> bool: return other.intersects(area)):
		return
	taken.append(area)
	at.y += font.get_ascent(font_size)
	var outline := roundi(4 * EditorInterface.get_editor_scale())
	var background := get_theme_color("base_color", "Editor")
	for part: Array in [
		[text, Vector2.ZERO, Ui.text_color()],
		[number, Vector2(text_size.x, 0), _problems_color(path, Ui.text_color())],
	]:
		var left := HORIZONTAL_ALIGNMENT_LEFT
		draw_string_outline(font, at + part[1], part[0], left, -1, font_size, outline, background)
		draw_string(font, at + part[1], part[0], left, -1, font_size, part[2])


func _draw_box(path: String, font: Font, font_size: int, faded: bool) -> void:
	var rect := _rect(path)
	var text_color := Ui.text_color()
	var mark_color := _problems_color(path, text_color)
	var alpha := 0.3 if faded else 1.0
	var style := StyleBoxFlat.new()
	style.bg_color = get_theme_color("base_color", "Editor").lerp(text_color, 0.08)
	style.bg_color.a = alpha
	style.border_color = Color(mark_color, alpha * (0.25 if mark_color == text_color else 0.8))
	style.set_border_width_all(1)
	if path == _selected:
		style.border_color = get_theme_color("accent_color", "Editor")
		style.set_border_width_all(2)
	elif path == _focus:
		style.border_color = Color(text_color, 0.8)
	style.set_corner_radius_all(roundi(3 * _zoom))
	draw_style_box(style, rect)
	if _zoom < NAMES_ZOOM * EditorInterface.get_editor_scale():
		return
	var name_size := maxi(roundi(font_size * _zoom / EditorInterface.get_editor_scale()), 6)
	var pad := 6 * _zoom
	var middle := (font.get_ascent(name_size) - font.get_descent(name_size)) / 2
	var baseline := rect.get_center().y + middle
	var room := rect.size.x - pad * 2
	var total := _problems_count(path)
	if total > 0:
		var text := str(total)
		var width := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, name_size).x
		draw_string(
			font, Vector2(rect.end.x - pad - width, baseline), text, HORIZONTAL_ALIGNMENT_LEFT, -1,
			name_size, Color(mark_color, alpha)
		)
		room -= width + pad
	var line := TextLine.new()
	line.add_string(path.get_file(), font, name_size)
	line.width = room
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var top := rect.position.y + (rect.size.y - line.get_size().y) / 2
	line.draw(get_canvas_item(), Vector2(rect.position.x + pad, top), Color(text_color, alpha))


func _screen(at: Vector2) -> Vector2:
	return at * _zoom + _offset


# --- Mouse -------------------------------------------------------------------


func _gui_input(event: InputEvent) -> void:
	var motion := event as InputEventMouseMotion
	if motion != null:
		if _dragging:
			_offset += motion.relative
			queue_redraw()
		elif _script_at(motion.position) != _hovered:
			_hovered = _script_at(motion.position)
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
	var path := _script_at(click.position)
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
	select(path)
	script_selected.emit(path)


func _zoom_at(at: Vector2, factor: float) -> void:
	var zoom := clampf(_zoom * factor, MIN_ZOOM, MAX_ZOOM * EditorInterface.get_editor_scale())
	_offset = at - (at - _offset) * zoom / _zoom
	_zoom = zoom
	queue_redraw()


func _script_at(at: Vector2) -> String:
	for path: String in _places:
		if _rect(path).has_point(at):
			return path
	return ""


func _notification(what: int) -> void:
	if what == NOTIFICATION_MOUSE_EXIT and _hovered != "":
		_hovered = ""
		queue_redraw()


func _get_tooltip(at_position: Vector2) -> String:
	var path := _script_at(at_position)
	if path == "":
		return ""
	var count: Dictionary = _counts.get(path, {})
	return "%s\n%d lines · uses %d · used by %d\n%d errors, %d warnings" % [
		path, lines_of(path), uses(path).size(), used_by(path).size(), count.get("errors", 0),
		count.get("warnings", 0),
	]
