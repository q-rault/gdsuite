extends Node3D

func _ready():
	print(position, " ", global_position)
	var surface = preload("res://beacon.gdshader")
	print(surface.get_class(), " ", surface.get_mode())
	var graph = AStar3D.new()
	graph.add_point(0, Vector3(0, 0, 0))
	graph.add_point(1, Vector3(1, 4, 3))
	graph.add_point(2, Vector3(1, 0, 0))
	graph.add_point(3, Vector3(2, 0, 0))
	graph.connect_points(0, 1)
	graph.connect_points(1, 3)
	graph.connect_points(0, 2)
	graph.connect_points(2, 3, false)
	print(graph.get_id_path(0, 3))
	print(graph.get_id_path(3, 0))
