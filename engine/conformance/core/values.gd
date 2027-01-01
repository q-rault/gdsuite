extends Node2D

func _ready():
	var object := Object.new()
	var alias := object
	print(object.get_class(), " ", alias == object)
	object.free()
	var shared := RefCounted.new()
	print(shared.is_class("Object"))
	var resource := Resource.new()
	print(resource.get_class(), " ", resource.is_class("RefCounted"))
	var first = preload("res://badge.tres")
	var second = preload("res://badge.tres")
	print(first.get_name(), " ", first == second)
	print(ClassDB.class_exists("Resource"), " ", ClassDB.is_parent_class("Resource", "Object"))
	var small = var_to_bytes(-42)
	var large = var_to_bytes(4_294_967_296 + 3)
	print(small, " ", bytes_to_var(small))
	print(large, " ", bytes_to_var(large))
