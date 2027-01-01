extends Node

const Leaf = preload("res://leaf.gd")

func names(node: Node) -> Array:
	return node.get_children().map(func(n): return str(n.name))

func watch(node: Node, signals: Array):
	for s in signals:
		node.connect(s, func(..._args): print("  signal ", s, " of ", node.name))

func _ready():
	var box: Node2D = $Box
	var tree := get_tree()
	tree.node_added.connect(func(n): print("  added ", n.name))
	tree.node_removed.connect(func(n): print("  removed ", n.name))
	tree.node_renamed.connect(func(n): print("  renamed ", n.name))
	watch(box, ["child_entered_tree", "child_exiting_tree", "child_order_changed", "tree_entered", "tree_exiting", "tree_exited", "renamed", "visibility_changed", "hidden", "draw"])
	Leaf.quiet = false
	var leaf := Leaf.new()
	leaf.name = "One"
	watch(leaf, ["ready", "tree_entered", "tree_exiting", "tree_exited", "visibility_changed"])
	print("add")
	box.add_child(leaf)
	print(leaf.name.begins_with("@Node2D@"), " ", leaf.get_index(), " ", leaf.is_node_ready())
	leaf.name = "One"
	print(leaf.name)
	leaf.name = "a.b:c@d/e\"f%g"
	print(leaf.name)
	print("move")
	box.move_child(leaf, 0)
	print(names(box))
	box.move_child(leaf, -1)
	print(names(box))
	print("remove")
	box.remove_child(leaf)
	print(leaf.is_inside_tree(), " ", leaf.get_parent(), " ", box.get_child_count())
	box.add_child(leaf)
	leaf.request_ready()
	box.remove_child(leaf)
	box.add_child(leaf)
	var more := Node2D.new()
	more.name = "Leaf9"
	box.add_child(more, true)
	for i in 2:
		var same := Node2D.new()
		same.name = "Leaf9"
		box.add_child(same, true)
	var unnamed := Node2D.new()
	box.add_child(unnamed, true)
	var sibling := Node.new()
	sibling.name = "Sibling"
	more.add_sibling(sibling)
	print(names(box))
	print("hide")
	box.hide()
	print(box.visible, " ", $Box/One.visible, " ", $Box/One.is_visible_in_tree())
	$Box/Two.show()
	box.visible = true
	print("owner")
	print($Box/One.owner.name, " ", more.owner)
	more.owner = self
	$Box/One.reparent(self)
	print(has_node("One"), " ", $One.owner.name, " ", names(self))
	$One.reparent(more)
	print(find_child("O*").get_path(), " ", find_children("Leaf*").map(func(n): return n.name), " ", get_node("/root/World/Box").name)
	print(more.is_ancestor_of(find_child("One")), " ", more.get_path_to($Solid), " ", $Solid.get_path_to(more))
	print("free")
	leaf.wait_for_it()
	leaf.free()
	print(is_instance_valid(leaf), " ", names(box))
	$Box/Two.wait_for_it()
	$Box/Two.finished.emit()
	more.propagate_notification(4321)
	box.queue_redraw()
	print("script sent")
	$Box/Two.notification(1234)
	sibling.tree_exited.connect(func(): print("sibling is out ", sibling.get_parent()))
	sibling.queue_free()
	queue_free.call_deferred()
	print("end of ready")

func _exit_tree():
	print("world exits")
