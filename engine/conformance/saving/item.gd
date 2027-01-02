class_name Item
extends "res://base.gd"

const Base = preload("res://base.gd")

@export_group("More")
@export var list := []
@export var table := {}
@export var words: Array[StringName] = [&"one"]
@export var costs: Dictionary[String, float] = {"a": 1}
@export var others: Array[Resource] = []
@export var bases: Array[Base] = []
@export var next: Resource
@export var script_file: Script
@export var scene: PackedScene
@export var bytes := PackedByteArray()
@export var where := Vector2(1, 2)
@export var made := Vector2(1, 2).length()
@export var named := Kind.keys()
@export var __editor_note := ""
@export var counted := 1:
	set(value):
		counted = value
		changes += 1
var changes := 0

class Inner extends Resource:
	@export var size := 1
