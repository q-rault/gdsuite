@tool
extends VBoxContainer
## What the shapes, lines and marks of the map mean: a small Legend button in
## the bottom left corner of the map, opening a panel while the mouse is on
## it, or until it is clicked again.

const Ui = preload("ui.gd")
const Problem = preload("problem.gd")
## The size of a drawing of the legend, before the editor's scale.
const SWATCH := Vector2(26, 16)
const SHAPE_COLOR := Color("8c9eff")
const SIGNAL_COLOR := Color("ffbe5a")

## The map, for the colours of what a script uses and of what uses it.
var _map: RefCounted
var _panel: PanelContainer
var _button: Button


func _init(map: RefCounted) -> void:
	_map = map
	alignment = ALIGNMENT_END
	mouse_filter = MOUSE_FILTER_IGNORE


func _ready() -> void:
	_panel = PanelContainer.new()
	_panel.visible = false
	_panel.add_theme_stylebox_override(
		"panel", EditorInterface.get_editor_theme().get_stylebox("panel", "PopupPanel")
	)
	_panel.mouse_exited.connect(_close_unless_pointed)
	add_child(_panel)
	var columns := HBoxContainer.new()
	columns.add_theme_constant_override("separation", roundi(16 * _scale()))
	_panel.add_child(columns)
	_add_rows(columns)
	var bar := HBoxContainer.new()
	add_child(bar)
	_button = Ui.button(bar, "Help", "Legend", "What the shapes, lines and marks mean",
			func() -> void: _panel.visible = _button.button_pressed)
	_button.toggle_mode = true
	_button.mouse_entered.connect(func() -> void: _panel.visible = true)
	_button.mouse_exited.connect(_close_unless_pointed)


## Hides the panel once the mouse has left both it and the button, unless
## the button pins it.
func _close_unless_pointed() -> void:
	await get_tree().process_frame
	var mouse := get_global_mouse_position()
	var pointed := _panel.get_global_rect().has_point(mouse)
	if not pointed and not _button.get_global_rect().has_point(mouse):
		_panel.visible = _button.button_pressed


## A column each for files, links and marks.
func _add_rows(columns: HBoxContainer) -> void:
	var rows := _add_column(columns, "Files")
	_add_row(rows, "Script, as large as it is long", _shape.bind("script"))
	_add_row(rows, "Scene", _shape.bind("scene"))
	_add_row(rows, "Resource", _shape.bind("resource"))
	_add_row(rows, "Shader", _shape.bind("shader"))
	_add_row(rows, "Image", _shape.bind("image"))
	_add_row(rows, "Other file: audio, font…", _shape.bind("file"))
	rows = _add_column(columns, "Links")
	_add_row(rows, "A link, in the colour of what uses", _line.bind(Ui.faded(SHAPE_COLOR), 1.0))
	_add_row(rows, "Pointed at: what it uses", _line.bind(_map.uses_color(), 1.5))
	_add_row(rows, "Pointed at: what uses it", _line.bind(_map.used_by_color(), 1.5))
	_add_row(rows, "A cycle", _line.bind(Problem.severity_color("error"), 1.5))
	_add_row(rows, "A signal, to who connects to it", _signal)
	_add_row(rows, "Many links between two groups", _line.bind(Color(SHAPE_COLOR, 0.35), 5.0))
	rows = _add_column(columns, "Marks")
	_add_row(rows, "Problems: an error, a warning", _badges)
	_add_row(rows, "Heat: the more problems, the larger", _heat)
	_add_row(rows, "Hubs: what it uses, what uses it", _ring)


func _add_column(columns: HBoxContainer, title: String) -> VBoxContainer:
	var rows := VBoxContainer.new()
	rows.add_theme_constant_override("separation", 0)
	columns.add_child(rows)
	var label := Label.new()
	label.text = title
	label.add_theme_color_override("font_color", Ui.faded(Ui.text_color()))
	rows.add_child(label)
	return rows


## A row: `paint` drawing on a swatch at its middle, then `text`.
func _add_row(rows: VBoxContainer, text: String, paint: Callable) -> void:
	var row := HBoxContainer.new()
	rows.add_child(row)
	var swatch := Control.new()
	swatch.custom_minimum_size = SWATCH * _scale()
	swatch.draw.connect(func() -> void: paint.call(swatch, swatch.size / 2))
	row.add_child(swatch)
	var label := Label.new()
	label.text = text
	row.add_child(label)


func _shape(item: CanvasItem, at: Vector2, kind: String) -> void:
	draw_shape(item, kind, at, 6 * _scale(), SHAPE_COLOR)


func _line(item: CanvasItem, at: Vector2, color: Color, width: float) -> void:
	var half := Vector2(SWATCH.x * 0.45 * _scale(), 0)
	item.draw_line(at - half, at + half, color, width * _scale(), true)


func _signal(item: CanvasItem, at: Vector2) -> void:
	var half := Vector2(SWATCH.x * 0.45 * _scale(), 0)
	item.draw_dashed_line(at - half, at + half, SIGNAL_COLOR, 1.5 * _scale(), 3 * _scale())


func _badges(item: CanvasItem, at: Vector2) -> void:
	var step := Vector2(SWATCH.x * 0.25 * _scale(), 0)
	for side: Array in [[-1, "error"], [1, "warning"]]:
		var center: Vector2 = at + step * side[0]
		item.draw_circle(center, 4.5 * _scale(), SHAPE_COLOR)
		var badge := center + Vector2(3, -3) * _scale()
		item.draw_circle(badge, 2.5 * _scale(), Problem.severity_color(side[1]))


func _heat(item: CanvasItem, at: Vector2) -> void:
	var color := Problem.severity_color("error")
	for ring in 4:
		item.draw_circle(at, (8 - ring * 1.5) * _scale(), Color(color, 0.12))
	item.draw_circle(at, 3 * _scale(), SHAPE_COLOR)


func _ring(item: CanvasItem, at: Vector2) -> void:
	var radius := 6.5 * _scale()
	item.draw_circle(at, 4 * _scale(), SHAPE_COLOR)
	var width := 2 * _scale()
	item.draw_arc(at, radius, -PI / 2 + 0.2, PI / 3 - 0.2, 16, _map.uses_color(), width, true)
	item.draw_arc(at, radius, PI / 3 + 0.2, 3 * PI / 2 - 0.2, 24, _map.used_by_color(), width,
			true)


func _scale() -> float:
	return EditorInterface.get_editor_scale()


## A script's circle, a scene's rounded square, a resource's diamond, a
## shader's triangle, an image's square, another file's hexagon.
static func draw_shape(item: CanvasItem, kind: String, at: Vector2, radius: float,
		color: Color) -> void:
	match kind:
		"script":
			item.draw_circle(at, radius, color)
		"scene":
			var style := StyleBoxFlat.new()
			style.bg_color = color
			style.set_corner_radius_all(roundi(radius * 0.35))
			item.draw_style_box(style, Rect2(at, Vector2.ZERO).grow(radius * 0.9))
		"resource":
			_draw_polygon(item, at, radius * 1.2, 4, 0.0, color)
		"shader":
			_draw_polygon(item, at, radius * 1.15, 3, -PI / 2, color)
		"image":
			item.draw_rect(Rect2(at, Vector2.ZERO).grow(radius * 0.8), color)
		_:
			_draw_polygon(item, at, radius, 6, 0.0, color)


static func _draw_polygon(item: CanvasItem, at: Vector2, radius: float, sides: int, turn: float,
		color: Color) -> void:
	var points := PackedVector2Array()
	for side in sides:
		points.append(at + Vector2.from_angle(turn + TAU * side / sides) * radius)
	item.draw_colored_polygon(points, color)
