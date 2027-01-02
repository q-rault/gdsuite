extends Node2D

signal struck(by: String)

@export var item: Resource
@export var target: Node
@export var crowd: Array[Node2D] = []
@export var known: Dictionary[String, Node] = {}
@export var speed := 1.5
@export var limits := [1, 2]
var secret := 3

func _on_struck(by, more = "", last = ""):
	print(name, " struck by ", by, " ", more, " ", last)
