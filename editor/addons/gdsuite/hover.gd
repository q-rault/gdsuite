@tool
extends Node
## Shows the problems under the mouse in the script editor. When Godot opens
## its own tooltip there (the documentation of a name, or Godot's warnings),
## they are added to it, above Godot's text. Otherwise a tooltip of the same
## look shows them. Hovering the problem mark in the gutter shows all the
## problems of the line.

const Problem = preload("problem.gd")
const Underlines = preload("underlines.gd")

## Godot's tooltip in the script editor (internal, but its class name is
## stable since 4.4).
const GODOT_TOOLTIP := "EditorHelpBitTooltip"
## Marks the label added to Godot's tooltip.
const ADDED_META := &"gdsuite_problems"

## The problems shown in the script editor: Callable(code_edit) -> Array.
var problems_of: Callable
## Whether hovering shows problems.
var enabled := true

var _code_edit: CodeEdit
## The line and column under the mouse; the column is -1 over the gutter.
var _at := Vector2i(-1, -1)
var _timer: Timer
var _own: PanelContainer
var _label: RichTextLabel
## Where the mouse was, in the editor's global coordinates, when it stopped.
var _mouse := Vector2.ZERO
## The last tooltip Godot opened.
var _godot_tooltip: WeakRef
## CodeEdit instance id -> [gui_input Callable, mouse_exited Callable].
var _watched := {}


func _ready() -> void:
	_timer = Timer.new()
	_timer.one_shot = true
	var delay := float(ProjectSettings.get_setting("gui/timers/tooltip_delay_sec", 0.5))
	# After Godot's own tooltip would open: that one, when it opens, gets them.
	_timer.wait_time = delay + 0.2
	_timer.timeout.connect(_show_own)
	add_child(_timer)
	get_tree().node_added.connect(_on_node_added)


func _exit_tree() -> void:
	for id: int in _watched:
		var code_edit := instance_from_id(id) as CodeEdit
		if is_instance_valid(code_edit):
			code_edit.gui_input.disconnect(_watched[id][0])
			code_edit.mouse_exited.disconnect(_watched[id][1])
	_watched.clear()
	if is_instance_valid(_own):
		_own.queue_free()


## Shows the problems hovered in `code_edit`.
func watch(code_edit: CodeEdit) -> void:
	var id := code_edit.get_instance_id()
	if _watched.has(id):
		return
	var on_input := _on_input.bind(code_edit)
	code_edit.gui_input.connect(on_input)
	code_edit.mouse_exited.connect(_hide)
	_watched[id] = [on_input, _hide]


## The problems at the mouse: those a name or line under it is about, or the
## whole line's over the gutter.
func problems_here() -> Array:
	if not enabled or not is_instance_valid(_code_edit) or _at.x < 0 or not problems_of.is_valid():
		return []
	var line := _at.x
	var column := _at.y
	var found: Array = []
	for problem: Dictionary in problems_of.call(_code_edit):
		if int(problem.line) - 1 != line:
			continue
		if column < 0 or Underlines.covers(_code_edit, problem, line, column):
			found.append(problem)
	return found


func _on_input(event: InputEvent, code_edit: CodeEdit) -> void:
	if event is InputEventMouseMotion:
		var at := _position_at(code_edit, event.position)
		if at != _at or code_edit != _code_edit:
			_code_edit = code_edit
			_at = at
			_mouse = code_edit.get_global_transform() * (event as InputEventMouseMotion).position
			_hide()
			if enabled and at.x >= 0:
				_timer.start()
	elif event is InputEventMouseButton or event is InputEventKey:
		_hide()


## [line, column] under `mouse`, the column -1 over the gutters, or [-1, -1]
## past the text.
func _position_at(code_edit: CodeEdit, mouse: Vector2) -> Vector2i:
	if mouse.x < code_edit.get_total_gutter_width():
		var row := code_edit.get_line_column_at_pos(Vector2i(mouse), true, true)
		return Vector2i(row.y, -1)
	var at := code_edit.get_line_column_at_pos(Vector2i(mouse), false, false)
	if at.x < 0 or at.y < 0:
		return Vector2i(-1, -1)
	return Vector2i(at.y, at.x)


func _hide() -> void:
	_timer.stop()
	if is_instance_valid(_own):
		_own.visible = false


func _on_node_added(node: Node) -> void:
	if node.get_class() == GODOT_TOOLTIP:
		_godot_tooltip = weakref(node)
		_hide()
		# Its content is added once it is in the tree.
		_add_to_godot_tooltip.call_deferred(node)


## Puts the problems at the mouse at the top of Godot's tooltip, leaving out
## those Godot already says there.
func _add_to_godot_tooltip(tooltip: Node) -> void:
	if not is_instance_valid(tooltip) or tooltip.has_meta(ADDED_META):
		return
	var problems := problems_here()
	if problems.is_empty():
		return
	var said := _text_of(tooltip)
	problems = problems.filter(func(p: Dictionary) -> bool: return not said.contains(p.message))
	if problems.is_empty():
		return
	var content := _first_container(tooltip)
	if content == null:
		return
	tooltip.set_meta(ADDED_META, true)
	var label := _make_label()
	label.text = _text(problems)
	content.add_child(label)
	content.move_child(label, 0)
	var separator := HSeparator.new()
	content.add_child(separator)
	content.move_child(separator, 1)
	_timer.stop()
	_hide()
	if tooltip is Window:
		(tooltip as Window).reset_size.call_deferred()


func _show_own() -> void:
	var problems := problems_here()
	if problems.is_empty() or _godot_tooltip_open():
		return
	if not is_instance_valid(_own):
		_own = PanelContainer.new()
		_own.top_level = true
		_own.mouse_filter = Control.MOUSE_FILTER_IGNORE
		_own.z_index = 100
		_own.add_theme_stylebox_override("panel", _panel_style())
		_label = _make_label()
		_own.add_child(_label)
		EditorInterface.get_base_control().add_child(_own)
	_label.text = _text(problems)
	_own.reset_size()
	var base := EditorInterface.get_base_control()
	var mouse := base.get_global_transform().affine_inverse() * _mouse
	var place := mouse + Vector2(0, 20 * EditorInterface.get_editor_scale())
	var room := base.size - _own.size
	var x := clampf(place.x, 0, maxf(room.x, 0))
	_own.position = Vector2(x, clampf(place.y, 0, maxf(room.y, 0)))
	if place.y > room.y:
		_own.position.y = maxf(mouse.y - _own.size.y - 8, 0)
	_own.visible = true


func _godot_tooltip_open() -> bool:
	var tooltip: Variant = _godot_tooltip.get_ref() if _godot_tooltip != null else null
	return is_instance_valid(tooltip) and tooltip is Window and (tooltip as Window).visible


## A panel like the editor's tooltips: its popup panel, or else one of the
## theme's colours.
static func _panel_style() -> StyleBox:
	var theme := EditorInterface.get_editor_theme()
	if theme.has_stylebox("panel", "PopupPanel"):
		return theme.get_stylebox("panel", "PopupPanel")
	var style := StyleBoxFlat.new()
	style.bg_color = theme.get_color("dark_color_2", "Editor")
	style.set_content_margin_all(8 * EditorInterface.get_editor_scale())
	style.set_corner_radius_all(4)
	return style


func _make_label() -> RichTextLabel:
	var label := RichTextLabel.new()
	label.bbcode_enabled = true
	label.fit_content = true
	label.scroll_active = false
	label.autowrap_mode = TextServer.AUTOWRAP_OFF
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	label.custom_minimum_size.x = 0
	return label


static func _text(problems: Array) -> String:
	var parts := PackedStringArray()
	for problem: Dictionary in problems:
		parts.append(Problem.hover_text(problem))
	return "\n".join(parts)


## The text of every label in `node`, to tell what it says already.
static func _text_of(node: Node) -> String:
	var text := ""
	if node is RichTextLabel:
		text += (node as RichTextLabel).get_parsed_text()
	elif node is Label:
		text += (node as Label).text
	for child in node.get_children():
		text += "\n" + _text_of(child)
	return text


static func _first_container(node: Node) -> Container:
	for child in node.get_children():
		if child is BoxContainer:
			return child
		var inner := _first_container(child)
		if inner != null:
			return inner
	return null
