extends SceneTree
# Writes host/src/debugger/variants.txt: every type as Godot's debugger sends
# it, and the text that the Débogueur panel shows.
# godot --headless --path <any project> --script tests/variants.gd > variants.txt

func _init() -> void:
	var node := Node.new()
	var typed: Array[int] = [1, 2]
	var nodes: Array[Node] = [node]
	var dictionary: Dictionary[String, Node] = {"a": node}
	var rows := [
		[null, "null"],
		[true, "true"],
		[-3, "-3"],
		[5000000000, "5000000000"],
		[0.5, "0.5"],
		[2.0, "2.0"],
		[0.1, "0.1"],
		["é\nb", "\"é\\nb\""],
		[Vector2(0.1, 2), "(0.1, 2.0)"],
		[Vector2i(-1, 2), "(-1, 2)"],
		[Rect2(1, 2, 3, 4), "(1.0, 2.0, 3.0, 4.0)"],
		[Rect2i(1, 2, 3, 4), "(1, 2, 3, 4)"],
		[Vector3(1, 2, 3), "(1.0, 2.0, 3.0)"],
		[Vector3i(1, 2, 3), "(1, 2, 3)"],
		[Transform2D(Vector2(1, 2), Vector2(3, 4), Vector2(5, 6)), "[X: (1.0, 2.0), Y: (3.0, 4.0), O: (5.0, 6.0)]"],
		[Vector4(1, 2, 3, 4), "(1.0, 2.0, 3.0, 4.0)"],
		[Vector4i(1, 2, 3, 4), "(1, 2, 3, 4)"],
		[Plane(0, 1, 0, 2), "(0.0, 1.0, 0.0, 2.0)"],
		[Quaternion(0, 0, 0, 1), "(0.0, 0.0, 0.0, 1.0)"],
		[AABB(Vector3(1, 2, 3), Vector3(4, 5, 6)), "(1.0, 2.0, 3.0, 4.0, 5.0, 6.0)"],
		[Basis(Vector3(1, 2, 3), Vector3(4, 5, 6), Vector3(7, 8, 9)), "[X: (1.0, 2.0, 3.0), Y: (4.0, 5.0, 6.0), Z: (7.0, 8.0, 9.0)]"],
		[Transform3D(Basis.IDENTITY, Vector3(7, 8, 9)), "[X: (1.0, 0.0, 0.0), Y: (0.0, 1.0, 0.0), Z: (0.0, 0.0, 1.0), O: (7.0, 8.0, 9.0)]"],
		[Projection.IDENTITY, "(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0)"],
		[Color(1, 0, 0.5), "(1.0, 0.0, 0.5, 1.0)"],
		[&"name", "&\"name\""],
		[^"/root/Main:position:x", "^\"/root/Main:position:x\""],
		[^"../Box", "^\"../Box\""],
		[RID(), "RID"],
		[node, "Objet #%d" % node.get_instance_id()],
		[node.queue_free, "Callable"],
		[node.renamed, "Signal"],
		[{"a": 1, 2: [3]}, "Dictionary (2)"],
		[dictionary, "Dictionary (1)"],
		[[1, "a", node], "Array (3)"],
		[typed, "Array (2)"],
		[nodes, "Array (1)"],
		[PackedByteArray([1, 2, 3]), "PackedByteArray (3)"],
		[PackedInt32Array([1, -2]), "PackedInt32Array (2)"],
		[PackedInt64Array([1, -2]), "PackedInt64Array (2)"],
		[PackedFloat32Array([1, 2]), "PackedFloat32Array (2)"],
		[PackedFloat64Array([1, 2]), "PackedFloat64Array (2)"],
		[PackedStringArray(["a", "bcdef"]), "PackedStringArray (2)"],
		[PackedVector2Array([Vector2.ONE]), "PackedVector2Array (1)"],
		[PackedVector3Array([Vector3.ONE]), "PackedVector3Array (1)"],
		[PackedColorArray([Color.RED]), "PackedColorArray (1)"],
		[PackedVector4Array([Vector4.ONE]), "PackedVector4Array (1)"],
	]
	for row: Array in rows:
		print(Marshalls.variant_to_base64(row[0]), " ", row[1])
	node.free()
	quit()
