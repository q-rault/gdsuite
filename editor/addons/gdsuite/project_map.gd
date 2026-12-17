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
	CUSTOM,
}
const MapGroups = preload("map_groups.gd")
const MapLegend = preload("map_legend.gd")
## How the map groups and colours the scripts: [text, icon, tooltip].
const MODES := [
	["Folders", "Folder", "Group the scripts by folder"],
	["Links", "GraphEdit", "Group the scripts most linked to each other, whatever their folder"],
	["Problems", "StatusWarning", "Colour the scripts by their problems, grouped by folder"],
	["Yours", "Groups", "Group the scripts and files as you choose: Edit groups"],
]
## The colours of the groups with the most scripts; the others share a grey.
## None is red or yellow: those are problems.
const COLORS: Array[Color] = [
	Color("8c9eff"), Color("5fc79a"), Color("c99be6"), Color("56bfd6"), Color("ec8bb4"),
	Color("a9c95b"), Color("cfa47c"), Color("7fa8e6"),
]
## The signals' lines.
const SIGNAL_COLOR := Color("ffbe5a")
const OTHER_COLOR := Color("8a8f98")
const OTHER := "other"
## The group gdsuite gives the scripts linked to no other (see `script_map.rs`).
const UNLINKED := "no links"
## The group of the files in none of one's own (see `script_map::custom_groups`).
const UNGROUPED := "not grouped"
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
	"Point at a script to see what it uses, in blue, and what uses it, in green. Legend: "
	+ "bottom left. "
)
const SETTING := "graph_map_mode"
const SIGNALS_SETTING := "graph_map_signals"
const FILES_SETTING := "graph_map_files"
const HEAT_SETTING := "graph_map_heat"
const HUBS_SETTING := "graph_map_hubs"
const NO_GROUPS := "No groups of your own yet: press Edit groups to make some."
## Under this many times the zoom that shows the whole map, the links
## between two groups are bundled; fewer the closer you zoom.
const BUNDLES_UNTIL := 3.0
## How a file uses another, as the details say it.
const FILE_HOW := {
	"script": "script of a node",
	"instance": "instanced",
	"uses": "uses it",
	"load": "loads it",
}
## The widest a script's name is drawn: a longer one ends with "…".
const NAME_WIDTH := 140.0
## Without a script pointed at, the map names the main script of each group
## and the scripts with errors, at most this many; zoomed in, a few more.
const LANDMARKS := 10
const ERRORS_NAMED := 3
const MORE_PER_ZOOM := 8
## The most neighbours of the script pointed at the map names.
const NEIGHBOURS_NAMED := 14
## The scripts with the most links that Hubs names and rings.
const HUBS_NAMED := 8
## The radius of the script with the most links, with Hubs.
const HUB_RADIUS := 18.0

var mode: Mode = Mode.FOLDERS
## Whether the last drawing moves: the signals of the script pointed at.
var animating := false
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
var _files: Button
var _heat: Button
var _hubs: Button
var _edit_groups: Button
var _changed: Callable
## group -> the middle of its scripts, before zoom: where its bundles go.
var _centers := {}
## The glow of Heat.
var _glow: GradientTexture2D
## With Hubs, the most links of a script, and the scripts with the most.
var _most_links := 1
var _hub_paths := []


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
	_files = Ui.counted_toggle(
		bar,
		Ui.icon("PackedScene"),
		"Files",
		"Show the scenes, resources and other files linked to the scripts",
		func() -> void:
			settings.set_project_metadata("gdsuite", FILES_SETTING, _files.button_pressed)
			_changed.call(false)
	)
	_files.button_pressed = settings.get_project_metadata("gdsuite", FILES_SETTING, true)
	_heat = _setting_toggle(bar, "Heat", HEAT_SETTING,
			"A glow around each file with problems: the larger, the more problems")
	_hubs = _setting_toggle(bar, "Hubs", HUBS_SETTING,
			"Size each script by its links, and ring and name the scripts with the most: what it "
			+ "uses in blue, what uses it in green")
	_edit_groups = Ui.button(bar, "Edit", "Edit groups", "Choose the groups of the map",
			func() -> void: MapGroups.edit(canvas, _suggested_groups()))


## A toggle redrawing the map, saved in the project's `setting`, off at first.
func _setting_toggle(bar: Container, text: String, setting: String, tooltip: String) -> Button:
	var settings := EditorInterface.get_editor_settings()
	# A lambda keeps the value of a variable it uses: the toggle, once made,
	# is found in this dictionary.
	var made := {}
	var toggle := Ui.counted_toggle(bar, null, text, tooltip,
			func() -> void:
				if made.has("toggle"):
					settings.set_project_metadata("gdsuite", setting, made.toggle.button_pressed)
				canvas.queue_redraw())
	made.toggle = toggle
	toggle.button_pressed = settings.get_project_metadata("gdsuite", setting, false)
	return toggle


## The groups to start from when there are none: a group per folder.
func _suggested_groups() -> String:
	var folders := {}
	for path: String in data.folder:
		if data.folder[path] != "":
			folders[data.folder[path]] = true
	var lines := PackedStringArray()
	for folder: String in folders:
		lines.append("%s: %s/" % [folder.get_file(), folder])
	lines.sort()
	return "\n".join(lines)


## Whether the map shows the scenes, resources and other files.
func shows_files() -> bool:
	return _files != null and _files.button_pressed and not data.kinds.is_empty()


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


## The groups the map is laid out by: folders, communities, or one's own.
func _grouping() -> String:
	match mode:
		Mode.LINKS:
			return "cluster"
		Mode.CUSTOM:
			return "custom"
	return "folder"


func _group(path: String) -> String:
	return data.get(_grouping()).get(path, "")


## The toggle `path` belongs to.
func _toggle_of(path: String) -> String:
	var group := _group(path)
	return group if _colors.has(group) else OTHER


## How the map names a group: a folder by its last part; a group of
## linked scripts has a name of its own.
func _name(group: String) -> String:
	if mode == Mode.LINKS or mode == Mode.CUSTOM:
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
	_files.visible = not data.kinds.is_empty()
	_edit_groups.visible = mode == Mode.CUSTOM
	if mode == Mode.CUSTOM and data.places.custom.is_empty() and message == "":
		message = NO_GROUPS
	Ui.show_count(_files.get_meta("count"), data.kinds.size(), Ui.faded(Ui.text_color()))
	var map: Dictionary = data.places[_grouping()]
	var files := shows_files()
	for path: String in map:
		if not _hidden.has(_toggle_of(path)) and (files or not data.is_file(path)):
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
		if group == UNLINKED or group == UNGROUPED:
			continue
		if colors.size() < COLORS.size():
			colors[group] = COLORS[colors.size()]
		else:
			colors[OTHER] = OTHER_COLOR
	for grey: String in [UNGROUPED, UNLINKED]:
		if counts.has(grey):
			colors[grey] = OTHER_COLOR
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
	_centers.clear()
	var counts := {}
	for path: String in places:
		_centers[_group(path)] = _centers.get(_group(path), Vector2.ZERO) + places[path]
		counts[_group(path)] = counts.get(_group(path), 0) + 1
	for group: String in counts:
		_centers[group] /= counts[group]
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
	var radius: float = data.radius.get(path, 0.0)
	if _hubs != null and _hubs.button_pressed and not data.is_file(path):
		radius = lerpf(MIN_RADIUS, HUB_RADIUS, sqrt(float(_links_of(path)) / _most_links))
	return maxf(radius * zoom, MIN_RADIUS * editor_scale())


func _links_of(path: String) -> int:
	return data.uses(path).size() + data.used_by(path).size()


func _shows_hubs() -> bool:
	return _hubs != null and _hubs.button_pressed


## The most links of a script, and the scripts with the most, the most first.
func _find_hubs() -> void:
	var scripts := places.keys().filter(
		func(path: String) -> bool: return not data.is_file(path) and _links_of(path) > 0
	)
	scripts.sort_custom(func(a: String, b: String) -> bool: return _links_of(a) > _links_of(b))
	_most_links = maxi(_links_of(scripts[0]), 1) if not scripts.is_empty() else 1
	_hub_paths = scripts.slice(0, HUBS_NAMED)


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
	if lit == "" or path == lit:
		return false
	return not neighbours(lit).has(path)


## The scripts and files linked to `path`, those it shares signals with, as
## far as the map shows them.
func neighbours(path: String) -> Array:
	var linked := data.uses(path) + data.used_by(path)
	if shows_files():
		linked += data.file_uses(path) + data.file_used_by(path)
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
	animating = false
	if _shows_hubs():
		_find_hubs()
	_draw_links(lit)
	if shows_signals():
		_draw_signals(lit)
	if _heat.button_pressed:
		_draw_heat(lit)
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
	elif _shows_hubs():
		named = _hub_paths.filter(func(path: String) -> bool: return path in shown)
		named += _landmarks(shown).filter(func(path: String) -> bool: return not path in named)
	else:
		named = _landmarks(shown)
		var more := roundi(maxf(zoom / fit_zoom - 1, 0) * MORE_PER_ZOOM)
		named += shown.filter(func(path: String) -> bool: return not path in named).slice(0, more)
	for path: String in named:
		# The main names may cover a circle where the map is busy, no other name.
		var main := lit == "" and (named.find(path) < LANDMARKS or path in _hub_paths)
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
	canvas.draw_colored_polygon(points, Color(color, 0.08))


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
	# In capitals, bold and smaller, of the group's colour: not a script's name.
	var text := (area.name as String).to_upper()
	var bold := canvas.get_theme_font("bold", "EditorFonts")
	var size := roundi(font_size * 0.8)
	var width := bold.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x
	var at := Vector2((left + right - width) / 2, top.y - 4 * editor_scale())
	_draw_label(text, at, area.color, bold if bold != null else font, size, taken)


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


## Every link, faint, to show how tangled the project is: each of its
## source's colour, fading towards the script or file it uses. Those of the
## script `lit` are in blue and green, brighter towards the one used. No
## arrowheads: the colours tell the way.
func _draw_links(lit: String) -> void:
	var faint := PackedVector2Array()
	var faint_colors := PackedColorArray()
	var lit_links := []
	var quiet := 0.05 if lit != "" or _search.text != "" else 0.22
	var links := _links()
	var bundles := _bundles(links, lit)
	_draw_bundles(bundles, quiet)
	for link: Array in links:
		var from: String = link[0]
		var to: String = link[1]
		if lit != "" and (from == lit or to == lit):
			lit_links.append(link)
			continue
		if bundles.has([_group(from), _group(to)]):
			continue
		var points := _link_curve(from, to, 6)
		var color := _circle_color(from)
		var strength := quiet * (0.6 if data.is_file(from) or data.is_file(to) else 1.0)
		if data.cycle_edges.has(link):
			color = Problem.severity_color("error")
			strength = 0.15 if lit != "" else 0.5
		for index in points.size() - 1:
			faint.append(points[index])
			faint.append(points[index + 1])
			faint_colors.append(Color(color, strength * (1.0 - 0.8 * index / (points.size() - 1))))
	if not faint.is_empty():
		canvas.draw_multiline_colors(faint, faint_colors, 0.8 * editor_scale(), true)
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


## [group, other group] -> how many of `links` go from the first to the
## second, for the pairs bundled at this zoom: those with the most links,
## fewer and fewer as the map is zoomed in. Neither cycles nor the links of
## the script `lit` are bundled.
func _bundles(links: Array, lit: String) -> Dictionary:
	var ratio := zoom / maxf(fit_zoom, 0.0001)
	if ratio >= BUNDLES_UNTIL:
		return {}
	var counts := {}
	for link: Array in links:
		var pair := [_group(link[0]), _group(link[1])]
		if pair[0] == pair[1] or data.cycle_edges.has(link) or lit in link:
			continue
		counts[pair] = counts.get(pair, 0) + 1
	var least := ceili(2 * ratio * ratio)
	for pair: Array in counts.keys():
		if counts[pair] < least:
			counts.erase(pair)
	return counts


## A band from the middle of a group to that of another per bundle, as wide
## as it has links, of the first group's colour fading towards the second.
func _draw_bundles(bundles: Dictionary, quiet: float) -> void:
	for pair: Array in bundles:
		if not _centers.has(pair[0]) or not _centers.has(pair[1]):
			continue
		var points := curve(screen(_centers[pair[0]]), screen(_centers[pair[1]]), 16)
		var color: Color = _colors.get(pair[0], OTHER_COLOR)
		var colors := PackedColorArray()
		for index in points.size():
			colors.append(Color(color, quiet * 1.8 * (1.0 - 0.85 * index / (points.size() - 1))))
		var width := minf(1.0 + bundles[pair] * 0.7, 12.0) * editor_scale()
		canvas.draw_polyline_colors(points, colors, width, true)


## [from, to] of each link the map shows: between scripts, and with the
## files when it shows them. A script used through a scene is then linked to
## the scene, which holds the script: the link between the scripts goes.
func _links() -> Array:
	var links := []
	var files := shows_files()
	for from: String in places:
		for to: String in data.uses(from):
			if places.has(to) and not (files and data.how.get([from, to], "") == "scene"):
				links.append([from, to])
		if files:
			for to: String in data.file_uses(from):
				if places.has(to):
					links.append([from, to])
	return links


## A dashed amber curve from each script with signals to each script
## connecting to them, bright at the first and fading towards the second.
## Those of the script `lit` are brighter, with dots running the way the
## signal goes.
func _draw_signals(lit: String) -> void:
	var drawn := {}
	var now := Time.get_ticks_msec() / 1000.0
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
		if points.size() < 2:
			continue
		var strength := 0.95 if is_lit else 0.55
		var width := (1.5 if is_lit else 1.0) * editor_scale()
		# Every other step of the curve: a dash.
		for index in range(0, points.size() - 1, 2):
			var color := Color(SIGNAL_COLOR, strength * (1.0 - 0.75 * index / points.size()))
			canvas.draw_line(points[index], points[index + 1], color, width, true)
		if is_lit:
			animating = true
			for dot in 3:
				var at := fmod(now * 0.5 + dot / 3.0, 1.0) * (points.size() - 1)
				var next := mini(int(at) + 1, points.size() - 1)
				var spot := points[int(at)].lerp(points[next], at - int(at))
				canvas.draw_circle(spot, 2.5 * editor_scale(), SIGNAL_COLOR)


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


## A glow of red or yellow around each file with errors or warnings, as
## wide as they are many.
func _draw_heat(lit: String) -> void:
	if _glow == null:
		var gradient := Gradient.new()
		gradient.set_color(0, Color.WHITE)
		gradient.set_color(1, Color(1, 1, 1, 0))
		_glow = GradientTexture2D.new()
		_glow.gradient = gradient
		_glow.fill = GradientTexture2D.FILL_RADIAL
		_glow.fill_from = Vector2(0.5, 0.5)
		_glow.fill_to = Vector2(1.0, 0.5)
	for path: String in places:
		var count: Dictionary = data.counts.get(path, {})
		var errors: int = count.get("errors", 0)
		var warnings: int = count.get("warnings", 0)
		var weight := errors * 2 + warnings
		if weight == 0:
			continue
		var reach := minf(14.0 + 8.0 * weight, 90.0) * zoom
		var color := Problem.severity_color("error" if errors > 0 else "warning")
		color.a = 0.15 if is_faded(path, lit) else 0.4
		canvas.draw_texture_rect(_glow, Rect2(screen(places[path]), Vector2.ZERO).grow(reach),
				false, color)


func uses_color() -> Color:
	return canvas.get_theme_color("accent_color", "Editor")


func used_by_color() -> Color:
	return Ui.success_color()


## The colour of the circle of `path`: its group's, or its problems'.
func _circle_color(path: String) -> Color:
	if mode == Mode.PROBLEMS:
		return problems_color(path, Ui.faded(Ui.text_color()))
	return _colors[_toggle_of(path)]


## The shape of `path`, filled with its colour, apart from what it covers
## by a ring of the background; a badge for its problems, and a ring around
## it when it is selected.
func _draw_circle(path: String, faded: bool, is_selected: bool) -> void:
	var background := canvas.get_theme_color("base_color", "Editor")
	var at := screen(places[path])
	var radius := _screen_radius(path)
	var kind: String = data.kinds.get(path, "script")
	var is_hub := _shows_hubs() and path in _hub_paths
	# With Hubs, the scripts with few links step back.
	var strength := 0.3 if faded else (0.5 if _shows_hubs() and not is_hub else 1.0)
	var color := background.lerp(_circle_color(path), strength)
	var gap := 1.5 * editor_scale()
	MapLegend.draw_shape(canvas, kind, at, radius + gap, background)
	MapLegend.draw_shape(canvas, kind, at, radius, color)
	if is_hub and not faded:
		_draw_hub_ring(path, at, radius + 3 * editor_scale())
	if is_selected:
		var ring := radius + 4 * editor_scale()
		canvas.draw_arc(at, ring, 0, TAU, 32, Ui.text_color(), 2 * editor_scale(), true)
	var worst := data.worst_problem(path)
	if worst != "" and mode != Mode.PROBLEMS:
		var badge := at + Vector2(radius, -radius) * 0.72
		var size := maxf(2.5 * editor_scale(), radius * 0.32)
		var problem := background.lerp(Problem.severity_color(worst), 0.3 if faded else 1.0)
		canvas.draw_circle(badge, size + gap * 0.8, background)
		canvas.draw_circle(badge, size, problem)


## What `path` uses, in blue, then what uses it, in green, round it from the
## top, clockwise, a share of the ring each.
func _draw_hub_ring(path: String, at: Vector2, around: float) -> void:
	var width := 3 * editor_scale()
	var share := float(data.uses(path).size()) / _links_of(path)
	var space := 0.12 if share > 0 and share < 1 else 0.0
	var start := -PI / 2
	var middle := start + TAU * share
	if share > 0:
		canvas.draw_arc(at, around, start + space, middle - space, 32, uses_color(), width, true)
	if share < 1:
		canvas.draw_arc(at, around, middle + space, start + TAU - space, 32, used_by_color(),
				width, true)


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
	var gap := 4 * scale
	var parts := _name_numbers(path)
	var size := Vector2(width, line.get_size().y)
	for part: Array in parts:
		size.x += gap + font.get_string_size(part[0], HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	var at := screen(places[path])
	var away := _screen_radius(path) + gap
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
	# A halo of the background, so that the name reads over the links.
	var background := canvas.get_theme_color("base_color", "Editor")
	var halo := roundi(4 * scale)
	var text_color := Ui.text_color() if lit else Color(Ui.text_color(), 0.85)
	line.draw_outline(canvas.get_canvas_item(), tag.position, halo, background)
	line.draw(canvas.get_canvas_item(), tag.position, text_color)
	var baseline := tag.position + Vector2(width, font.get_ascent(font_size))
	var left := HORIZONTAL_ALIGNMENT_LEFT
	for part: Array in parts:
		baseline.x += gap
		canvas.draw_string_outline(font, baseline, part[0], left, -1, font_size, halo, background)
		canvas.draw_string(font, baseline, part[0], left, -1, font_size, part[1])
		baseline.x += font.get_string_size(part[0], left, -1, font_size).x
	return tag.grow(2 * scale)


## The numbers after the name of `path`, each with its colour: with Hubs,
## what it uses and what uses it; else its problems.
func _name_numbers(path: String) -> Array:
	if _shows_hubs() and not data.is_file(path):
		return [
			[str(data.uses(path).size()), uses_color()],
			[str(data.used_by(path).size()), used_by_color()],
		]
	var total := data.problems_count(path)
	return [[str(total), problems_color(path, Ui.text_color())]] if total > 0 else []
