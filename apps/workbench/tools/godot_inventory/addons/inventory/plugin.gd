@tool
extends EditorPlugin
## Lists what Godot's editor shows: its docks, its menus, its settings, and the
## tools that come with each class of node or resource. Writes them as JSON in
## the file that INVENTORY names, then quits.
##
## Some classes make the editor crash when nothing is set in them. The class
## under way is written beside the result, so that the next run can skip it.

var _shown_with := {}


func _enter_tree() -> void:
	if OS.has_environment("INVENTORY"):
		_run.call_deferred()


func _run() -> void:
	await _frames(30)
	var base := EditorInterface.get_base_control()
	var result := {
		"docks": _dock_names(base),
		"menus": _menus(base),
		"settings": _settings(),
		"classes": await _classes(),
	}
	var file := FileAccess.open(OS.get_environment("INVENTORY"), FileAccess.WRITE)
	file.store_string(JSON.stringify(result, "\t"))
	file.close()
	get_tree().quit()


func _frames(count: int) -> void:
	for _i in count:
		await get_tree().process_frame


func _sorted(names: Dictionary) -> Array:
	var list := names.keys()
	list.sort()
	return list


## The menus of the bar at the top.
func _menus(base: Control) -> Array:
	var names := {}
	for bar in base.find_children("*", "MenuBar", true, false):
		for i in bar.get_menu_count():
			_entries(bar.get_menu_popup(i), bar.get_menu_title(i), names)
	return _sorted(names)


func _entries(menu: PopupMenu, path: String, names: Dictionary) -> void:
	for i in menu.item_count:
		var text := menu.get_item_text(i)
		var inner := menu.get_item_submenu_node(i)
		if text and inner:
			_entries(inner, path + " > " + text, names)
		elif text and not menu.is_item_separator(i):
			names[path + " > " + text] = true


## Every setting of the editor with its value, which is the one by default in a
## home where nobody ever changed it.
func _settings() -> Dictionary:
	var settings := EditorInterface.get_editor_settings()
	var values := {}
	for property in settings.get_property_list():
		if property.usage & PROPERTY_USAGE_EDITOR and "/" in property.name:
			values[property.name] = var_to_str(settings.get_setting(property.name))
	return values


## The names in each dock, shown or not. The 2D and 3D views are docks too.
func _dock_names(base: Control) -> Dictionary:
	var docks := {}
	for dock in base.find_children("*", "EditorDock", true, false):
		var names := {}
		_look(dock, names, true)
		docks[dock.title if dock.title else str(dock.name)] = _sorted(names)
	return docks


## For each class, the buttons and menu entries that come when one is chosen,
## without those that come with its parent class.
func _classes() -> Dictionary:
	var skipped := OS.get_environment("INVENTORY_SKIP").split(",")
	var names := Array(ClassDB.get_class_list()).filter(func(name: String) -> bool:
		return (ClassDB.class_get_api_type(name) == ClassDB.API_CORE and ClassDB.can_instantiate(name) and name not in skipped
			and not name.begins_with("Missing") and not ClassDB.is_parent_class(name, "Window")
			and (ClassDB.is_parent_class(name, "Node") or ClassDB.is_parent_class(name, "Resource"))))
	# A parent before its children, then by name.
	names.sort_custom(func(a: String, b: String) -> bool:
		return [_depth(a), a] < [_depth(b), b])
	var scene := PackedScene.new()
	var root := Node.new()
	root.name = "Root"
	scene.pack(root)
	root.free()
	ResourceSaver.save(scene, "res://all.tscn")
	EditorInterface.open_scene_from_path("res://all.tscn")
	await _frames(3)
	for name: String in names:
		var note := FileAccess.open(OS.get_environment("INVENTORY") + ".now", FileAccess.WRITE)
		note.store_string(name)
		note.close()
		if ClassDB.is_parent_class(name, "Node"):
			_shown_with[name] = await _with_node(name)
		else:
			_shown_with[name] = await _with_resource(name)
	var classes := {}
	for name: String in names:
		var own: Dictionary = _shown_with[name].duplicate()
		# The button that opens the class in the inspector has its name.
		own.erase(name)
		var parent := ClassDB.get_parent_class(name)
		while parent:
			for label: String in _shown_with.get(parent, {}):
				own.erase(label)
			parent = ClassDB.get_parent_class(parent)
		if not own.is_empty():
			classes[name] = _sorted(own)
	return classes


func _depth(name: String) -> int:
	var depth := 0
	while name:
		depth += 1
		name = ClassDB.get_parent_class(name)
	return depth


func _with_node(name: String) -> Dictionary:
	# Every node stays: an editor that still holds a freed one can crash.
	var root := EditorInterface.get_edited_scene_root()
	var node: Node = ClassDB.instantiate(name)
	node.name = name
	root.add_child(node)
	node.owner = root
	EditorInterface.set_main_screen_editor("2D" if ClassDB.is_parent_class(name, "CanvasItem") or ClassDB.is_parent_class(name, "CanvasLayer") else "3D")
	return await _gained(func() -> void: EditorInterface.edit_node(node))


func _with_resource(name: String) -> Dictionary:
	EditorInterface.set_main_screen_editor("3D")
	var resource: Resource = ClassDB.instantiate(name)
	return await _gained(func() -> void: EditorInterface.edit_resource(resource))


## What the interface shows more after the choice than with nothing chosen.
func _gained(choose: Callable) -> Dictionary:
	EditorInterface.get_selection().clear()
	EditorInterface.edit_node(null)
	await _frames(2)
	var before := {}
	_look(EditorInterface.get_base_control(), before)
	choose.call()
	await _frames(2)
	var after := {}
	_look(EditorInterface.get_base_control(), after)
	for label: String in before:
		after.erase(label)
	return after


## The names of what can be pressed under a node of the interface. The
## inspector and the scene tree are left out: they show the object, not tools.
func _look(node: Node, names: Dictionary, hidden := false) -> void:
	if not hidden and node is Control and not node.visible or node is EditorInspector or node is Tree or node is Window and not node is PopupMenu:
		return
	if node is MenuButton:
		var menu: PopupMenu = node.get_popup()
		var title: String = node.text if node.text else _first(node.tooltip_text)
		if title:
			names[title] = true
		_entries(menu, title, names)
	elif node is BaseButton:
		var text: String = node.get("text") if node.get("text") else ""
		if text or node.tooltip_text:
			names[text if text else _first(node.tooltip_text)] = true
	for child in node.get_children(true):
		_look(child, names, hidden)


func _first(text: String) -> String:
	return text.get_slice("\n", 0).strip_edges()
