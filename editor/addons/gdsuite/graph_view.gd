@tool
extends RefCounted
## What the two views of the Graph share: the whole project's map
## (`project_map.gd`) and one script between its neighbours
## (`script_columns.gd`). The Graph view moves and zooms them, and they draw
## on it.

const Ui = preload("ui.gd")
const Problem = preload("problem.gd")
const GraphData = preload("graph_data.gd")
## How far a link bends, for its length.
const CURVE_BEND := 0.15

var data: GraphData
## The control they draw on.
var canvas: Control
## path -> Vector2: where each script shown is, before zoom.
var places := {}
## What says why nothing is shown, or "".
var message := ""
var zoom := 1.0
var offset := Vector2.ZERO
## The zoom that shows all of the layout.
var fit_zoom := 1.0


func _init(graph_data: GraphData, on: Control) -> void:
	data = graph_data
	canvas = on


## Where `at`, in the layout, is on the canvas.
func screen(at: Vector2) -> Vector2:
	return at * zoom + offset


## The script at `at` on the canvas, or "".
func script_at(at: Vector2) -> String:
	for path: String in places:
		if rect(path).has_point(at):
			return path
	return ""


## What `path` takes on the canvas.
func rect(_path: String) -> Rect2:
	return Rect2()


## What the layout takes, before zoom, and the room it needs above it.
func bounds() -> Rect2:
	return Rect2()


func top_room() -> float:
	return 0.0


## Whether `path` is drawn faded: neither `lit` nor one of its neighbours.
func is_faded(path: String, lit: String) -> bool:
	if lit == "" or path == lit:
		return false
	return not (path in data.uses(lit) or path in data.used_by(lit))


## The colour that says how bad a script's problems are, `fallback` without.
func problems_color(path: String, fallback: Color) -> Color:
	var worst := data.worst_problem(path)
	return Problem.severity_color(worst) if worst != "" else fallback


func draw_head(end: Vector2, direction: Vector2, color: Color) -> void:
	var head := maxf(8 * zoom, 4.0)
	var back := end - direction * head
	var side := direction.orthogonal() * head / 2
	canvas.draw_colored_polygon(PackedVector2Array([end, back + side, back - side]), color)


## A gentle curve from `start` to `end`, bending to the left as it goes:
## from `a` to `b` and from `b` to `a` are two curves, not one line.
static func curve(start: Vector2, end: Vector2, steps: int) -> PackedVector2Array:
	var control := (start + end) / 2 - (end - start).orthogonal() * CURVE_BEND
	var points := PackedVector2Array()
	for step in steps + 1:
		var t := float(step) / steps
		points.append(start.lerp(control, t).lerp(control.lerp(end, t), t))
	return points


static func editor_scale() -> float:
	return EditorInterface.get_editor_scale()
