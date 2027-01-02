class_name Item
extends Resource

const Log = preload("res://log.gd")

@export var label := "none":
	set(value):
		label = value
		Log.lines.append(str("label ", value, " of ", resource_path))
@export var list := []
@export var table := {}
@export var words: Array[StringName] = []
@export var costs: Dictionary[String, float] = {}
@export var others: Array[Resource] = []
@export var next: Resource
@export var scene: PackedScene
@export var bytes := PackedByteArray()
@export var ints := PackedInt32Array()
@export var longs := PackedInt64Array()
@export var singles := PackedFloat32Array()
@export var doubles := PackedFloat64Array()
@export var strings := PackedStringArray()
@export var points := PackedVector2Array()
@export var corners := PackedVector3Array()
@export var fours := PackedVector4Array()
@export var colors := PackedColorArray()
var hidden := 1
