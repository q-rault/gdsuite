extends Node

func show2(n: Node2D):
	print(n.name, " ", n.position, " ", n.rotation, " ", n.rotation_degrees, " ", n.scale, " ", n.skew)
	print("  ", n.transform, " ", n.global_transform)
	print("  ", n.global_position, " ", n.global_rotation, " ", n.global_scale, " ", n.global_skew, " ", n.global_rotation_degrees)

func show3(n: Node3D):
	print(n.name, " ", n.position, " ", n.rotation, " ", n.rotation_degrees, " ", n.scale)
	print("  ", n.transform, " ", n.basis)
	print("  ", n.global_transform, " ", n.global_position)
	print("  ", n.global_rotation, " ", n.global_rotation_degrees, " ", n.global_basis)

func _ready():
	var plane: Node2D = $Plane
	var arm: Node2D = $Plane/Arm
	var hand: Node2D = $Plane/Arm/Hand
	for n in [plane, arm, hand]:
		show2(n)
	arm.rotate(0.25)
	arm.translate(Vector2(1, 2))
	arm.apply_scale(Vector2(-1, 2))
	show2(arm)
	hand.global_position = Vector2(-7, 11)
	show2(hand)
	hand.global_rotation = 1.25
	show2(hand)
	hand.global_scale = Vector2(1, 1)
	hand.global_translate(Vector2(1, 0))
	show2(hand)
	hand.position.x = 42
	plane.scale = Vector2(0, 1)
	show2(plane)
	plane.scale = Vector2(1, 1)
	plane.rotation_degrees = -30
	print(hand.to_global(Vector2(1, 2)), " ", hand.to_local(Vector2(1, 2)))
	hand.reparent(plane)
	show2(hand)
	hand.reparent(self, false)
	show2(hand)
	arm.global_transform = Transform2D(1.5, Vector2(5, 6))
	show2(arm)
	var loose := Node2D.new()
	loose.position = Vector2(3, 4)
	var child := Node2D.new()
	loose.add_child(child)
	child.position = Vector2(1, 1)
	print(child.global_position)
	loose.rotation = PI / 2
	print(child.global_position)
	loose.free()

	var space: Node3D = $Space
	var joint: Node3D = $Space/Joint
	var end: Node3D = $Space/Joint/End
	for n in [space, joint, end]:
		show3(n)
	end.global_position = Vector3(4, 5, 6)
	show3(end)
	end.rotation.y = 0.5
	end.scale = Vector3(2, 2, 2)
	show3(end)
	joint.global_rotation = Vector3(0.4, -0.3, 0.2)
	show3(joint)
	joint.basis = Basis(Vector3(0, 1, 0), Vector3(-1, 0, 0), Vector3(0, 0, 1))
	joint.scale.x = 3
	show3(joint)
	print(joint.to_global(Vector3(1, 2, 3)), " ", joint.to_local(Vector3(1, 2, 3)))
	end.reparent(self)
	show3(end)
	end.global_transform = Transform3D(Basis(), Vector3(9, 8, 7))
	show3(end)
