extends SceneTree

func _initialize() -> void:
	call_deferred(&"verify")

func verify() -> void:
	var interface := (load("res://canvas/interface.tscn") as PackedScene).instantiate() as Control
	root.add_child(interface)
	var card := interface.get_node("Card") as ColorRect
	var preserved := card.get_rect().is_equal_approx(Rect2(20, 30, 160, 80))
	interface.size += Vector2(100, 60)
	var responsive := card.get_rect().is_equal_approx(Rect2(20, 30, 210, 110))
	interface.free()
	var board := (load("res://canvas/build.tscn") as PackedScene).instantiate() as Control
	root.add_child(board)
	var node := board.get_node_or_null("Node2D") as Node2D
	var fill := board.get_node_or_null("ColorRect") as ColorRect
	var tray := board.get_node_or_null("Tray") as VBoxContainer
	var button := board.get_node_or_null("Tray/Button") as Button
	var instance := board.get_node_or_null("Node2D/World") as Node2D
	var correct := node and fill and tray and button and instance \
		and node.position.is_equal_approx(Vector2(160, 120)) \
		and instance.has_node("Tile") and button.text == "Bouton" \
		and fill.get_rect().is_equal_approx(Rect2(Vector2.ZERO, board.size))
	board.size += Vector2(40, 20)
	if fill:
		correct = correct and fill.get_rect().is_equal_approx(Rect2(Vector2.ZERO, board.size))
	await process_frame
	correct = correct and button.size.x >= 120 and button.size.y >= 36 and button.position == Vector2.ZERO
	board.free()
	var valid := preserved and responsive and correct
	if valid:
		print("CANVAS GODOT PASS the saved nodes, instances, container layout and full-rect preset reopen and resize correctly")
	quit(0 if valid else 1)
