extends Resource
## Exported variables with every kind of default value.

const Item = preload("res://item.gd")
const NAMES = ["a", "b"]

signal told

enum { LOW, HIGH }

@export var integer: int
@export var real := 1
@export var single: float = 1
@export var flag := true
@export var name := &"name"
@export var path := ^"a/b:c"
@export var color := Color.RED
@export var dark := Color(0, 0, 0.5)
@export var plain_enum := HIGH
@export var names := NAMES
@export var first := NAMES[0]
@export var joined := "a" + "b"
@export var packed := PackedStringArray(["a"])
@export var numbers: PackedInt32Array = [1, 2]
@export var typed: Array[int] = [1, 2]
@export var nested := {"a": [1, {"b": 2}]}
@export var item: Item
@export var made: Item = Item.new()
@export var of_call := str(1)
@export var negative := -1.5
@export var chosen := 1 if NAMES else 2
@export var node_path: NodePath
@export var transform := Transform2D()
@export var moved := Transform2D(0, Vector2(1, 2))
@export var untyped = 5
@export var anything: Variant
@export var callable: Callable
@export_multiline var notes := "a\nb"
@export_enum("One", "Two") var choice := 1
@export_flags("A", "B") var flags := 3
@export_file("*.tres") var file := "res://a.tres"
@export_custom(PROPERTY_HINT_NONE, "", PROPERTY_USAGE_STORAGE) var stored := 1
@export_custom(PROPERTY_HINT_NONE, "", PROPERTY_USAGE_EDITOR) var shown := 1
@export_category("Listed")
var listed := 1
var temporary := 2
var later := 3

func _get_property_list() -> Array[Dictionary]:
	return [{"name": "listed", "type": TYPE_INT, "usage": PROPERTY_USAGE_STORAGE}]

func _validate_property(property: Dictionary):
	if property.name == "flags":
		property.usage = PROPERTY_USAGE_EDITOR
	if property.name == "later":
		property.usage |= PROPERTY_USAGE_STORAGE
