@tool
extends RefCounted
## Underlines what each problem is about in the script editor: a wavy line of
## its colour under the name at its column, or under the line's code when the
## tool gives no column. What nothing uses gets a dotted line. Drawn on top of
## the CodeEdit, so Godot's own marks stay as they are.

const Problem = preload("problem.gd")

## CodeEdit instance id -> the problems drawn in it.
var _problems := {}
## CodeEdit instance id -> the Callable connected to its `draw`.
var _drawers := {}


## Underlines `problems` in `code_edit`, replacing what it underlined there.
func show(code_edit: CodeEdit, problems: Array) -> void:
	var id := code_edit.get_instance_id()
	_problems[id] = problems
	if not _drawers.has(id):
		var drawer := _draw.bind(code_edit)
		code_edit.draw.connect(drawer)
		_drawers[id] = drawer
	code_edit.queue_redraw()


func clear(code_edit: CodeEdit) -> void:
	show(code_edit, [])


## Disconnects from every CodeEdit, when the addon is turned off.
func release() -> void:
	for id: int in _drawers:
		var code_edit := instance_from_id(id) as CodeEdit
		if is_instance_valid(code_edit) and code_edit.draw.is_connected(_drawers[id]):
			code_edit.draw.disconnect(_drawers[id])
			code_edit.queue_redraw()
	_drawers.clear()
	_problems.clear()


## The columns a problem is about on its line, from 0, end excluded: the
## name at its column, or the line's code without its indentation.
static func span(code_edit: CodeEdit, problem: Dictionary) -> Vector2i:
	var line := int(problem.line) - 1
	if line < 0 or line >= code_edit.get_line_count():
		return Vector2i(-1, -1)
	var text := code_edit.get_line(line)
	var end := text.rstrip(" \t").length()
	var start := text.length() - text.lstrip(" \t").length()
	if problem.has("name"):
		var at := _find_name(text, str(problem.name))
		if at >= 0:
			return Vector2i(at, at + str(problem.name).length())
	var column := int(problem.get("column", 0))
	if column <= 0 or column > end:
		return Vector2i(start, maxi(end, start + 1))
	start = column - 1
	var word_end := start
	while word_end < text.length() and _is_name_char(text.unicode_at(word_end)):
		word_end += 1
	return Vector2i(start, maxi(word_end, start + 1))


## Whether the column `column` of `line` (from 0) is in what `problem` is
## about.
static func covers(code_edit: CodeEdit, problem: Dictionary, line: int, column: int) -> bool:
	if int(problem.line) - 1 != line:
		return false
	var columns := span(code_edit, problem)
	return column >= columns.x and column <= columns.y


static func _find_name(text: String, name: String) -> int:
	var at := text.find(name)
	while at >= 0:
		var before := at == 0 or not _is_name_char(text.unicode_at(at - 1))
		var after_index := at + name.length()
		var after := after_index >= text.length() or not _is_name_char(text.unicode_at(after_index))
		if before and after:
			return at
		at = text.find(name, at + 1)
	return -1


static func _is_name_char(c: int) -> bool:
	return (
		(c >= 48 and c <= 57) or (c >= 65 and c <= 90) or (c >= 97 and c <= 122) or c == 95
		or c > 127
	)


func _draw(code_edit: CodeEdit) -> void:
	var problems: Array = _problems.get(code_edit.get_instance_id(), [])
	if problems.is_empty():
		return
	var scale := EditorInterface.get_editor_scale()
	var first := code_edit.get_first_visible_line()
	var last := code_edit.get_last_full_visible_line() + 1
	for problem: Dictionary in problems:
		var line := int(problem.line) - 1
		if line < first or line > last or line >= code_edit.get_line_count():
			continue
		var columns := span(code_edit, problem)
		if columns.x < 0:
			continue
		var from := code_edit.get_rect_at_line_column(line, columns.x)
		if from.position.x < 0:
			continue
		var x_start := _left_of(code_edit, line, columns.x)
		var x_end := _left_of(code_edit, line, columns.y)
		var y := from.position.y + from.size.y - 2.0 * scale
		var color := _color(problem)
		if problem.get("source", "") == Problem.SOURCE_UNUSED:
			_dotted(code_edit, x_start, x_end, y, color, scale)
		else:
			_wavy(code_edit, x_start, x_end, y, color, scale)


## The x of the left edge of column `column`: get_rect_at_line_column gives
## the rectangle of the character before it.
static func _left_of(code_edit: CodeEdit, line: int, column: int) -> float:
	var rect := code_edit.get_rect_at_line_column(line, column)
	return rect.position.x if column == 0 else rect.position.x + rect.size.x


static func _color(problem: Dictionary) -> Color:
	var severity := str(problem.get("severity", "warning"))
	if problem.get("source", "") == Problem.SOURCE_UNUSED:
		var dim := Problem.severity_color("info")
		dim.a = 0.7
		return dim
	return Problem.severity_color(severity)


static func _wavy(
	item: CanvasItem, x0: float, x1: float, y: float, color: Color, scale: float
) -> void:
	var step := 2.0 * scale
	var height := 1.5 * scale
	var points := PackedVector2Array()
	var x := x0
	var up := true
	while x < x1:
		points.append(Vector2(x, y + (-height if up else height)))
		up = not up
		x += step
	points.append(Vector2(x1, y + (-height if up else height)))
	if points.size() >= 2:
		item.draw_polyline(points, color, maxf(1.0, scale), true)


static func _dotted(
	item: CanvasItem, x0: float, x1: float, y: float, color: Color, scale: float
) -> void:
	item.draw_dashed_line(Vector2(x0, y), Vector2(x1, y), color, maxf(1.0, scale), 2.0 * scale)
