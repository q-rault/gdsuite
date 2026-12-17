@tool
extends "graph_view.gd"
## One script as a box between those that use it, left, and those it uses,
## right: the Graph view's Current. Each box shows its script's number of
## problems; an arrow is red when it is part of a cycle.

const BOX := Vector2(170, 22)
const GAP := Vector2(80, 6)
## Below this zoom the names can't be read: they are left out.
const NAMES_ZOOM := 0.45
const NO_DATA := "The graph shows once Health has run: press Check."
const NO_SCRIPT := "No script of the project is open in the script editor."
const ALONE := "%s uses no other script, and none uses it."

## The script shown with its neighbours.
var focus := ""


## Places `script` and its neighbours.
func layout(script: String) -> void:
	focus = script
	places.clear()
	message = ""
	var columns := _columns()
	for column in columns.size():
		var scripts: Array = columns[column]
		var height := scripts.size() * (BOX.y + GAP.y) - GAP.y
		for row in scripts.size():
			var x := column * (BOX.x + GAP.x)
			places[scripts[row]] = Vector2(x, row * (BOX.y + GAP.y) - height / 2)


## The script, between those that use it and those it uses.
func _columns() -> Array:
	if data.is_empty():
		message = NO_DATA
		return []
	if not data.has_script(focus):
		message = NO_SCRIPT
		return []
	var left: Array = data.used_by(focus).duplicate()
	# In a cycle of two, a script is on both sides: once is enough.
	var right: Array = data.uses(focus).filter(func(path: String) -> bool: return not path in left)
	if left.is_empty() and right.is_empty():
		message = ALONE % focus.get_file()
	left.sort()
	right.sort()
	return [left, [focus], right].filter(func(column: Array) -> bool: return not column.is_empty())


func rect(path: String) -> Rect2:
	return Rect2(screen(places[path]), BOX * zoom)


func bounds() -> Rect2:
	var all := Rect2(places.values()[0], BOX)
	for path: String in places:
		all = all.merge(Rect2(places[path], BOX))
	return all


func draw(lit: String, selected: String) -> void:
	for pass_index in 2:
		for from: String in places:
			for to: String in data.uses(from):
				var is_lit := from == lit or to == lit
				if is_lit == (pass_index == 1) and places.has(to):
					_draw_arrow(from, to, is_lit, lit != "")
	for path: String in places:
		_draw_box(path, is_faded(path, lit), path == selected)


## A curve from the right of `from`'s box to the left of `to`'s.
func _draw_arrow(from: String, to: String, is_lit: bool, any_lit: bool) -> void:
	var start := screen(places[from] + Vector2(BOX.x, BOX.y / 2))
	var end := screen(places[to] + Vector2(0, BOX.y / 2))
	var color := Ui.text_color()
	color.a = 0.25
	if data.cycle_edges.has([from, to]):
		color = Problem.severity_color("error")
	if is_lit:
		color.a = 1.0
	elif any_lit:
		color.a *= 0.3
	var reach := Vector2(maxf(absf(end.x - start.x) * 0.5, 30 * zoom), 0)
	var points := PackedVector2Array()
	for step in 17:
		points.append(start.bezier_interpolate(start + reach, end - reach, end, step / 16.0))
	canvas.draw_polyline(points, color, 2.0 if is_lit else 1.0, true)
	draw_head(end, Vector2.RIGHT, color)


func _draw_box(path: String, faded: bool, is_selected: bool) -> void:
	var box := rect(path)
	var text_color := Ui.text_color()
	var mark_color := problems_color(path, text_color)
	var alpha := 0.3 if faded else 1.0
	var style := StyleBoxFlat.new()
	style.bg_color = canvas.get_theme_color("base_color", "Editor").lerp(text_color, 0.08)
	style.bg_color.a = alpha
	style.border_color = Color(mark_color, alpha * (0.25 if mark_color == text_color else 0.8))
	style.set_border_width_all(1)
	if is_selected:
		style.border_color = canvas.get_theme_color("accent_color", "Editor")
		style.set_border_width_all(2)
	elif path == focus:
		style.border_color = Color(text_color, 0.8)
	style.set_corner_radius_all(roundi(3 * zoom))
	canvas.draw_style_box(style, box)
	if zoom < NAMES_ZOOM * editor_scale():
		return
	var font := canvas.get_theme_default_font()
	var name_size := maxi(roundi(Ui.font_size() * zoom / editor_scale()), 6)
	var pad := 6 * zoom
	var middle := (font.get_ascent(name_size) - font.get_descent(name_size)) / 2
	var baseline := box.get_center().y + middle
	var room := box.size.x - pad * 2
	var total := data.problems_count(path)
	if total > 0:
		var text := str(total)
		var width := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, name_size).x
		canvas.draw_string(
			font, Vector2(box.end.x - pad - width, baseline), text, HORIZONTAL_ALIGNMENT_LEFT, -1,
			name_size, Color(mark_color, alpha)
		)
		room -= width + pad
	var line := TextLine.new()
	line.add_string(path.get_file(), font, name_size)
	line.width = room
	line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var top := box.position.y + (box.size.y - line.get_size().y) / 2
	var corner := Vector2(box.position.x + pad, top)
	line.draw(canvas.get_canvas_item(), corner, Color(text_color, alpha))
