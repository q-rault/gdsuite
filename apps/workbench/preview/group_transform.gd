extends RefCounted

var roots: Array[Node3D] = []
var snapshots: Array[Dictionary] = []
var anchor := Transform3D.IDENTITY
var last_proxy := Transform3D.IDENTITY
var previewed := false

func configure(selection: Array[Node3D], proxy: Node3D, global_axes: bool) -> bool:
	roots.clear()
	var included := {}
	for node in selection:
		included[node] = true
	for node in selection:
		var parent := _parent(node)
		while parent and not included.has(parent):
			parent = _parent(parent)
		if not parent:
			roots.append(node)
	if roots.is_empty():
		return false

	var pivot := Vector3.ZERO
	for node in roots:
		if not node.global_transform.is_finite():
			return false
		pivot += node.global_position
	var axes := Basis.IDENTITY
	if not global_axes:
		var active_basis: Basis = selection.back().global_basis
		if active_basis.is_finite() and active_basis.determinant() != 0.0:
			axes = active_basis.orthonormalized()
			if axes.determinant() < 0.0:
				axes.z = -axes.z
	var pose := Transform3D(axes, pivot / float(roots.size()))
	if not pose.is_finite():
		return false
	proxy.transform = pose
	return true

func begin(proxy: Node3D) -> bool:
	var captured: Array[Dictionary] = []
	for node in roots:
		var parent := _parent(node)
		var parent_basis := parent.global_basis if parent else Basis.IDENTITY
		if not parent_basis.is_finite() or parent_basis.determinant() == 0.0:
			return false
		var inverse := parent_basis.inverse()
		if not inverse.is_finite() or not node.transform.is_finite():
			return false
		captured.append({"node": node, "local": node.transform, "world": node.global_transform, "parent_inverse": inverse})
	snapshots = captured
	anchor = proxy.transform
	last_proxy = anchor
	previewed = false
	return true

func update(proxy: Node3D) -> void:
	var pose := proxy.transform
	var basis_changed := pose.basis != anchor.basis
	var operation := pose.basis * anchor.basis.transposed() if basis_changed else Basis.IDENTITY
	var transforms: Array[Transform3D] = []
	for snapshot in snapshots:
		var original: Transform3D = snapshot.local
		var world: Transform3D = snapshot.world
		var inverse: Basis = snapshot.parent_inverse
		var next := original
		if basis_changed:
			next.basis = inverse * (operation * world.basis)
			var moved := pose.origin + operation * (world.origin - anchor.origin)
			next.origin += inverse * (moved - world.origin)
		else:
			next.origin += inverse * (pose.origin - anchor.origin)
		if not next.is_finite():
			proxy.transform = last_proxy
			return
		transforms.append(next)
	for i in snapshots.size():
		var node: Node3D = snapshots[i].node
		node.transform = transforms[i]
		previewed = previewed or transforms[i] != snapshots[i].local
	last_proxy = pose

func cancel() -> void:
	for snapshot in snapshots:
		snapshot.node.transform = snapshot.local

func _parent(node: Node3D) -> Node3D:
	return null if node.top_level else node.get_parent_node_3d()
