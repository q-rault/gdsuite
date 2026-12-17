@tool
extends "graph_view.gd"
## The whole project as a map: a circle per script, as large as the script
## is long, near those it is linked to and the others of its group. A group
## is a folder, or the scripts most linked to each other; each has a colour
## and an area around its scripts. Those linked to no other are in rows
## under the map. Red lines are part of a cycle; dashed lines are signals.

enum Mode {
	FOLDERS,
	LINKS,
	PROBLEMS,
}
## How the map groups and colours the scripts: [text, icon, tooltip].
const MODES := [
	["Folders", "Folder", "Group the scripts by folder"],
	["Links", "GraphEdit", "Group the scripts most linked to each other, whatever their folder"],
	["Problems", "StatusWarning", "Colour the scripts by their problems, grouped by folder"],
]
## The colours of the groups with the most scripts; the others share a grey.
## None is red or yellow: those are problems.
const COLORS: Array[Color] = [
	Color("7f8cff"), Color("3fb37f"), Color("c678dd"), Color("2fa9c4"), Color("e06c9f"),
	Color("8fb339"), Color("b98a5e"), Color("5f93d8"),
]
const OTHER_COLOR := Color("8a8f98")
const OTHER := "other"
## The group gdsuite gives the scripts linked to no other (see `script_map.rs`).
const UNLINKED := "no links"
## The smallest a circle is drawn, in pixels at 100%.
const MIN_RADIUS := 3.0
## A group of fewer scripts has no area drawn around it.
const AREA_SCRIPTS := 3
## The room between a group's circles and the edge of its area.
const AREA_PAD := 10.0
## A group spread wider than this many times the room its scripts need has
## no area: it would only cover the others.
const AREA_SPREAD := 3.0
## The room a script needs on the map: about its links' length squared.
const SCRIPT_ROOM := 3600.0
const NO_DATA := "The graph shows once Health has run: press Check."
const NONE_LINKED := "No script of the project uses another."
const OLD_PROGRAM := "The map of the project needs a newer gdsuite program. Current still works."
const HELP := (
	"A circle is a script: its size is its length. Point at a script to see what it uses, in "
	+ "blue, and what uses it, in green; red lines are cycles, dashed ones signals. "
)
const SETTING := "graph_map_mode"
const SIGNALS_SETTING := "graph_map_signals"
## The widest a script's name is drawn: a longer one ends with "…".
const NAME_WIDTH := 140.0
## Without a script pointed at, the map names the main script of each group
## and the scripts with errors, at most this many; zoomed in, a few more.
const LANDMARKS := 10
const ERRORS_NAMED := 3
const MORE_PER_ZOOM := 8
## The most neighbours of the script pointed at the map names.
const NEIGHBOURS_NAMED := 14

var mode: Mode = Mode.FOLDERS
## The groups the map leaves out.
var _hidden := {}
## The groups with a colour of their own, and "other" -> their colour.
var _colors := {}
## group -> its toggle.
var _toggles := {}
## [{name, color, points}]: the area around each group, before zoom.
var _areas := []
## Where the rows of the scripts without links start, before zoom.
var _alone_at := Vector2.INF
var _bar: HFlowContainer
var _search: LineEdit
var _signals: Button
var _changed: Callable


## Adds the map's controls to `bar`; `changed` is called with whether to fit
## the map in view when they change it.
func build_bar(bar: HFlowContainer, changed: Callable) -> void:
	_bar = bar
	_changed = changed
	var settings := EditorInterface.get_editor_settings()
	mode = settings.get_project_metadata("gdsuite", SETTING, Mode.FOLDERS) as Mode
	Ui.switch(bar, MODES, mode, _on_mode)
	_search = LineEdit.new()
	_search.placeholder_text = "Find a script"
	_search.clear_button_enabled = true
	_search.custom_minimum_size.x = 160 * editor_scale()
	_search.text_changed.connect(func(_text: String) -> void: canvas.queue_redraw())
	bar.add_child(_search)
	_signals = Ui.counted_toggle(
		bar,
		Ui.icon("Signals"),
		"Signals",
		"Show which script connects to the signals of which, as dashed lines",
		func() -> void:
			settings.set_project_metadata("gdsuite", SIGNALS_SETTING, _signals.button_pressed)
			canvas.queue_redraw()
	)
	_signals.button_pressed = settings.get_project_metadata("gdsuite", SIGNALS_SETTING, true)


## Whether the map shows the signals between scripts.
func shows_signals() -> bool:
	return _signals != null and _signals.button_pressed and not data.signals.is_empty()


func search() -> LineEdit:
	return _search


func _on_mode(chosen: int) -> void:
	mode = chosen as Mode
	EditorInterface.get_editor_settings().set_project_metadata("gdsuite", SETTING, mode)
	_hidden.clear()
	_colors.clear()
	_changed.call(true)


## The groups the map is laid out by: folders, or communities.
func _grouping() -> String:
	return "cluster" if mode == Mode.LINKS else "folder"


func _group(path: String) -> String:
	return data.get(_grouping()).get(path, "")


## The toggle `path` belongs to.
func _toggle_of(path: String) -> String:
	var group := _group(path)
	return group if _colors.has(group) else OTHER


## How the map names a group: a folder by its last part; a group of
## linked scripts has a name of its own.
func _name(group: String) -> String:
	if mode == Mode.LINKS:
		return group
	return "res://" if group == "" else group.get_file()


# --- Layout ------------------------------------------------------------------


## Every script of the groups shown, where gdsuite placed it.
func layout() -> void:
	places.clear()
	message = ""
	_show_groups()
	if data.is_empty():
		message = NO_DATA
	elif not data.has_map():
		message = NONE_LINKED if not data.has_links() else OLD_PROGRAM
	# Not with an older program, nor a project without signals between scripts.
	_signals.visible = not data.signals.is_empty()
	Ui.show_count(_signals.get_meta("count"), data.signals.size(), Ui.faded(Ui.text_color()))
	var map: Dictionary = data.places[_grouping()]
	for path: String in map:
		if not _hidden.has(_toggle_of(path)):
			places[path] = map[path]
	_place_areas()


## Makes `path` shown, when its group was hidden.
func show_script(path: String) -> void:
	if _toggles.has(_toggle_of(path)) and _hidden.has(_toggle_of(path)):
		(_toggles[_toggle_of(path)] as Button).button_pressed = true


## A toggle per group, those with the most scripts first.
func _show_groups() -> void:
	var counts := {}
	for path: String in data.places[_grouping()]:
		counts[_group(path)] = counts.get(_group(path), 0) + 1
	var groups := counts.keys()
	groups.sort_custom(
		func(a: String, b: String) -> bool:
			return counts[a] > counts[b] if counts[a] != counts[b] else a < b
	)
	var colors := {}
	for group: String in groups:
		# One group over the limit is shown as well as "other" would be.
		if group == UNLINKED:
			continue
		if colors.size() < COLORS.size():
			colors[group] = COLORS[colors.size()]
		else:
			colors[OTHER] = OTHER_COLOR
	if counts.has(UNLINKED):
		colors[UNLINKED] = OTHER_COLOR
	if colors == _colors:
		return
	_colors = colors
	for group: String in _toggles:
		_toggles[group].queue_free()
	_toggles.clear()
	for group: String in colors:
		var tooltip := "Show the scripts of " + (group if group != "" else "res://")
		if group == OTHER:
			tooltip = "Show the scripts of the smaller groups"
		var dot := _dot_icon(colors[group])
		var toggle := Ui.counted_toggle(_bar, dot, _name(group), tooltip, _on_toggled)
		toggle.button_pressed = not _hidden.has(group)
		_toggles[group] = toggle


## A dot of `color`, at the editor's 16 pixels.
static func _dot_icon(color: Color) -> Texture2D:
	return Ui.svg_icon(
		'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">'
		+ '<circle cx="8" cy="8" r="5" fill="#%s"/></svg>' % color.to_html(false)
	)


func _on_toggled() -> void:
	for group: String in _toggles:
		if _toggles[group].button_pressed:
			_hidden.erase(group)
		else:
			_hidden[group] = true
	_changed.call(false)


## The area around each group of `AREA_SCRIPTS` linked scripts or more, and
## where the rows of those without links start.
func _place_areas() -> void:
	_areas.clear()
	_alone_at = Vector2.INF
	var members := {}
	for path: String in places:
		if not data.is_linked(path):
			_alone_at = _alone_at.min(places[path] - Vector2.ONE * data.radius.get(path, 0.0))
			continue
		if not members.has(_group(path)):
			members[_group(path)] = PackedVector2Array()
		var radius: float = data.radius.get(path, 0.0) + AREA_PAD
		for step in 12:
			var at: Vector2 = places[path] + Vector2.from_angle(step * TAU / 12) * radius
			members[_group(path)].append(at)
	for group: String in members:
		var points: PackedVector2Array = members[group]
		var scripts := points.size() / 12
		if scripts < AREA_SCRIPTS:
			continue
		var area := Geometry2D.convex_hull(points)
		if _surface(area) > scripts * SCRIPT_ROOM * AREA_SPREAD:
			continue
		var color: Color = _colors.get(group, OTHER_COLOR)
		_areas.append({ "name": _name(group), "color": color, "points": area })


## The surface of the polygon `points`.
static func _surface(points: PackedVector2Array) -> float:
	var twice := 0.0
	for i in points.size():
		twice += points[i].cross(points[(i + 1) % points.size()])
	return absf(twice) / 2


func bounds() -> Rect2:
	var all := Rect2(places.values()[0], Vector2.ZERO)
	for path: String in places:
		all = all.merge(Rect2(places[path], Vector2.ZERO).grow(data.radius.get(path, 0.0)))
	for area: Dictionary in _areas:
		for point: Vector2 in area.points:
			all = all.expand(point)
	# Room for a name right of a circle, and for a group's above its area.
	return all.grow_side(SIDE_RIGHT, 80).grow_side(SIDE_TOP, 20)


func top_room() -> float:
	return _bar.size.y


func rect(path: String) -> Rect2:
	return Rect2(screen(places[path]), Vector2.ZERO).grow(_screen_radius(path))


func _screen_radius(path: String) -> float:
	return maxf(data.radius.get(path, 0.0) * zoom, MIN_RADIUS * editor_scale())


# --- Search ------------------------------------------------------------------


## Whether the search finds `path`, by its name, or its folder too with a "/".
func is_found(path: String) -> bool:
	var text := _search.text.strip_edges()
	return text == "" or (path if "/" in text else path.get_file()).containsn(text)


## The script the search finds, or "": the one with the shortest name, so
## that "player" is player.gd rather than player_base.gd.
func found() -> String:
	var all := places.keys().filter(is_found)
	if _search.text == "" or all.is_empty():
		return ""
	all.sort_custom(
		func(a: String, b: String) -> bool: return a.get_file().length() < b.get_file().length()
	)
	_search.clear()
	return all[0]


func is_faded(path: String, lit: String) -> bool:
	if not is_found(path):
		return true
	if lit != "" and shows_signals() and _signal_partners(lit).has(path):
		return false
	return super(path, lit)


## The scripts linked to `path`, and those it shares signals with when the
## map shows them.
func neighbours(path: String) -> Array:
	var linked := data.uses(path) + data.used_by(path)
	return linked + _signal_partners(path) if shows_signals() else linked


## The scripts whose signals `path` connects to, and those connecting to its.
func _signal_partners(path: String) -> Array:
	return data.listens_to(path).map(func(link: Array) -> String: return link[1]) + (
		data.heard_by(path).map(func(link: Array) -> String: return link[0])
	)


## The groups of `path`, as the details say them.
func groups_text(path: String) -> String:
	var folder: String = data.folder.get(path, "")
	var text := "folder " + (folder if folder != "" else "res://")
	if data.cluster.get(path, UNLINKED) != UNLINKED:
		text += ", group " + data.cluster[path]
	return text


# --- Drawing -----------------------------------------------------------------


func draw(lit: String, selected: String) -> void:
	var font := canvas.get_theme_default_font()
	var font_size := Ui.font_size()
	for area: Dictionary in _areas:
		_draw_area(area)
	_draw_links(lit)
	if shows_signals():
		_draw_signals(lit)
	# No name covers the bar or another name, and most cover no circle.
	var taken: Array[Rect2] = [Rect2(Vector2.ZERO, _bar.size)]
	var circles: Array[Rect2] = []
	for path: String in places:
		var faded := is_faded(path, lit)
		_draw_circle(path, faded, path == selected)
		if not faded:
			circles.append(rect(path).grow(2 * editor_scale()))
	for area: Dictionary in _areas:
		_draw_area_name(area, font, font_size, taken)
	if _alone_at != Vector2.INF:
		_draw_label("Linked to no other", screen(_alone_at) - Vector2(0, 8 * editor_scale()),
				Ui.faded(Ui.text_color()), font, font_size, taken)
	_draw_names(lit, font, font_size, taken, circles)


## The names that help, and no more: those of the script `lit` and of its
## main neighbours, or of the scripts the search finds; else the main script
## of each group and those with errors, and a few more zoomed in.
func _draw_names(
	lit: String, font: Font, font_size: int, taken: Array[Rect2], circles: Array[Rect2]
) -> void:
	var shown := places.keys().filter(func(path: String) -> bool: return not is_faded(path, lit))
	shown.sort_custom(func(a: String, b: String) -> bool: return _weight(a) > _weight(b))
	var named := []
	if lit != "":
		named = [lit] + shown.filter(func(path: String) -> bool: return path != lit)
		named.resize(mini(named.size(), NEIGHBOURS_NAMED + 1))
	elif _search.text.strip_edges() != "":
		named = shown.slice(0, NEIGHBOURS_NAMED)
	else:
		named = _landmarks(shown)
		var more := roundi(maxf(zoom / fit_zoom - 1, 0) * MORE_PER_ZOOM)
		named += shown.filter(func(path: String) -> bool: return not path in named).slice(0, more)
	for path: String in named:
		# The main names may cover a circle where the map is busy, no other name.
		var main := lit == "" and named.find(path) < LANDMARKS
		var room := taken if main else taken + circles
		var tag := _draw_name(path, font, font_size, room, path == lit)
		if tag != Rect2():
			taken.append(tag)


## The main script of each group, the one with the most links, then the
## scripts with the most errors, from `shown`, the heaviest first.
func _landmarks(shown: Array) -> Array:
	var landmarks := []
	var groups := {}
	for path: String in shown:
		if not groups.has(_group(path)) and data.is_linked(path):
			groups[_group(path)] = true
			landmarks.append(path)
	var with_errors := shown.filter(
		func(path: String) -> bool:
			return data.worst_problem(path) == "error" and not path in landmarks
	)
	landmarks.resize(mini(landmarks.size(), LANDMARKS - ERRORS_NAMED))
	return landmarks + with_errors.slice(0, ERRORS_NAMED)


## How much a script tells about the map: its links, its problems, its length.
func _weight(path: String) -> float:
	var links := data.uses(path).size() + data.used_by(path).size()
	return links + 2 * data.problems_count(path) + data.lines_of(path) / 200.0


func _draw_area(area: Dictionary) -> void:
	var points := PackedVector2Array()
	for point: Vector2 in area.points:
		points.append(screen(point))
	var color: Color = area.color
	canvas.draw_colored_polygon(points, Color(color, 0.07))
	canvas.draw_polyline(points, Color(color, 0.35), 1.0, true)


## The group's name over its area, in its colour.
func _draw_area_name(area: Dictionary, font: Font, font_size: int, taken: Array[Rect2]) -> void:
	var top := Vector2.INF
	var left := INF
	var right := -INF
	for point: Vector2 in area.points:
		var at := screen(point)
		top = at if at.y < top.y else top
		left = minf(left, at.x)
		right = maxf(right, at.x)
	var width := font.get_string_size(area.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	var at := Vector2((left + right - width) / 2, top.y - 4 * editor_scale())
	var color := (area.color as Color).lerp(Ui.text_color(), 0.3)
	_draw_label(area.name, at, color, font, font_size, taken)


## `text` with its baseline's left at `at`, unless it would cover something
## of `taken`.
func _draw_label(
	text: String, at: Vector2, color: Color, font: Font, font_size: int, taken: Array[Rect2]
) -> bool:
	var text_size := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size)
	var area := Rect2(at - Vector2(0, font.get_ascent(font_size)), text_size)
	if taken.any(func(other: Rect2) -> bool: return other.intersects(area)):
		return false
	taken.append(area)
	var outline := roundi(4 * editor_scale())
	var background := canvas.get_theme_color("base_color", "Editor")
	var left := HORIZONTAL_ALIGNMENT_LEFT
	canvas.draw_string_outline(font, at, text, left, -1, font_size, outline, background)
	canvas.draw_string(font, at, text, left, -1, font_size, color)
	return true


## Every link, faint, to show how tangled the project is; those of the
## script `lit` in colour, brighter towards the script used. No arrowheads:
## the colours and the curves tell the way.
func _draw_links(lit: String) -> void:
	var faint := PackedVector2Array()
	var cycles := PackedVector2Array()
	var lit_links := []
	for from: String in places:
		for to: String in data.uses(from):
			if not places.has(to):
				continue
			if lit != "" and (from == lit or to == lit):
				lit_links.append([from, to])
				continue
			var points := _link_curve(from, to, 6)
			var into := cycles if data.cycle_edges.has([from, to]) else faint
			for index in points.size() - 1:
				into.append(points[index])
				into.append(points[index + 1])
	var quiet := 0.04 if lit != "" or _search.text != "" else 0.11
	var width := 0.6 * editor_scale()
	if not faint.is_empty():
		canvas.draw_multiline(faint, Color(Ui.text_color(), quiet), width, true)
	if not cycles.is_empty():
		var red := Problem.severity_color("error")
		canvas.draw_multiline(cycles, Color(red, 0.2 if lit != "" else 0.45), width * 1.5, true)
	for link: Array in lit_links:
		var color := uses_color() if link[0] == lit else used_by_color()
		if data.cycle_edges.has(link):
			color = Problem.severity_color("error")
		var points := _link_curve(link[0], link[1], 12)
		var colors := PackedColorArray()
		for index in points.size():
			colors.append(Color(color, lerpf(0.25, 1.0, float(index) / maxi(points.size() - 1, 1))))
		if points.size() > 1:
			canvas.draw_polyline_colors(points, colors, 1.5 * editor_scale(), true)


## A dashed curve from each script with signals to each script connecting to
## them, bright at the first and fading towards the second; brighter for the
## script `lit`.
func _draw_signals(lit: String) -> void:
	var drawn := {}
	for link: Array in data.signals:
		var listener: String = link[0]
		var speaker: String = link[1]
		if drawn.has([listener, speaker]) or not places.has(listener) or not places.has(speaker):
			continue
		drawn[[listener, speaker]] = true
		var is_lit := lit != "" and (listener == lit or speaker == lit)
		if lit != "" and not is_lit or is_faded(listener, lit) or is_faded(speaker, lit):
			continue
		var points := _link_curve(speaker, listener, 16)
		var strength := 0.95 if is_lit else 0.5
		var width := (1.5 if is_lit else 1.0) * editor_scale()
		# Every other step of the curve: a dash.
		for index in range(0, points.size() - 1, 2):
			var color := Color(Ui.text_color(), strength * (1.0 - 0.75 * index / points.size()))
			canvas.draw_line(points[index], points[index + 1], color, width, true)


## The curve of a link from `from` to `to`, from edge to edge of their
## circles; empty when they overlap.
func _link_curve(from: String, to: String, steps: int) -> PackedVector2Array:
	var start := screen(places[from])
	var end := screen(places[to])
	var direction := start.direction_to(end)
	start += direction * _screen_radius(from)
	end -= direction * _screen_radius(to)
	if direction.dot(end - start) <= 0:
		return PackedVector2Array()
	return curve(start, end, steps)


func uses_color() -> Color:
	return canvas.get_theme_color("accent_color", "Editor")


func used_by_color() -> Color:
	return Ui.success_color()


## The colour of the circle of `path`: its group's, or its problems'.
func _circle_color(path: String) -> Color:
	if mode == Mode.PROBLEMS:
		return problems_color(path, Ui.faded(Ui.text_color()))
	return _colors[_toggle_of(path)]


func _draw_circle(path: String, faded: bool, is_selected: bool) -> void:
	var background := canvas.get_theme_color("base_color", "Editor")
	var at := screen(places[path])
	var radius := _screen_radius(path)
	var color := _circle_color(path)
	var ring := background if mode == Mode.PROBLEMS else problems_color(path, background)
	var width := 1.5 * editor_scale()
	if is_selected:
		ring = Ui.text_color()
		width *= 2
	canvas.draw_circle(at, radius + width, background.lerp(ring, 0.25 if faded else 1.0))
	canvas.draw_circle(at, radius, background.lerp(color, 0.25 if faded else 1.0))


## The name of `path`, and the number of its problems, on a tag right
## against its circle, right or left of it, where it covers nothing of
## `taken`. Its edge has the circle's colour. Without such room, only the
## name of the script `lit` is drawn.
## Returns what the tag takes, or nothing.
func _draw_name(
	path: String, font: Font, font_size: int, taken: Array[Rect2], lit: bool
) -> Rect2:
	var scale := editor_scale()
	var line := TextLine.new()
	line.add_string(path.get_file().trim_suffix(".gd"), font, font_size)
	var width := minf(line.get_line_width(), NAME_WIDTH * scale)
	line.width = width
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var total := data.problems_count(path)
	var number := str(total) if total > 0 else ""
	var number_width := font.get_string_size(number, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	var pad := Vector2(5, 1) * scale
	var size := Vector2(width, line.get_size().y) + pad * 2
	if total > 0:
		size.x += number_width + pad.x
	var at := screen(places[path])
	var away := _screen_radius(path) + 2 * scale
	var tag := Rect2()
	for corner: Vector2 in [
		at + Vector2(away, -size.y / 2),
		at + Vector2(-away - size.x, -size.y / 2),
	]:
		var place := Rect2(corner, size)
		var inside := Rect2(Vector2.ZERO, canvas.size).encloses(place)
		if inside and not taken.any(func(other: Rect2) -> bool: return other.intersects(place)):
			tag = place
			break
	if tag == Rect2():
		if not lit:
			return Rect2()
		tag = Rect2(at + Vector2(away, -size.y / 2), size)
	var style := StyleBoxFlat.new()
	style.bg_color = Color(canvas.get_theme_color("base_color", "Editor"), 0.9)
	style.border_color = uses_color() if lit else Color(_circle_color(path), 0.7)
	style.set_border_width_all(roundi(scale))
	style.set_corner_radius_all(roundi(4 * scale))
	canvas.draw_style_box(style, tag)
	line.draw(canvas.get_canvas_item(), tag.position + pad, Ui.text_color())
	if total > 0:
		var baseline := tag.position + pad + Vector2(width + pad.x, font.get_ascent(font_size))
		var color := problems_color(path, Ui.text_color())
		canvas.draw_string(font, baseline, number, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, color)
	return tag
