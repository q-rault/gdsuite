@tool
extends RefCounted
## The project's scripts and which uses which, as `gdsuite health --quick
## --report json` gives them, for the Graph view of the Problems dock and the
## views it draws them with.

## [from, to] of the arrows within a cycle, as keys.
var cycle_edges := {}
## [from, to] -> how `from` uses `to`: "extends", "class"... and the first
## line of `from` that uses `to`.
var how := {}
var line := {}
## Every script -> its folder and its community (see `script_map.rs`), its
## circle's radius, and its place in the map of each.
var folder := {}
var cluster := {}
## Every script and file -> its group of one's own, when there are some.
var custom := {}
var radius := {}
var places := { "folder": {}, "cluster": {}, "custom": {} }
## path -> {errors, warnings}: the problems listed for each script.
var counts := {}
## [from, to, line, signal]: `from` connects, at `line`, to `signal` of `to`.
var signals := []
## The scenes, resources and other files on the map -> their kind: "scene",
## "resource", "image", "shader", "audio", "font" or "file".
var kinds := {}
## [from, to] -> how a file uses another: "script", "instance", "uses" or
## "load"; and the line.
var file_how := {}

## "res://a.gd" -> [the scripts it uses], and -> [those that use it].
var _uses := {}
var _used_by := {}
## Every script of the project -> its number of lines.
var _lines := {}
## Each file or script -> the files it uses, and -> those that use it.
var _file_uses := {}
var _file_used_by := {}


## Reads `graph`.
func load_graph(graph: Dictionary) -> void:
	for table: Dictionary in [_uses, _used_by, _lines, cycle_edges, how, line, folder, cluster]:
		table.clear()
	radius.clear()
	signals.clear()
	for table: Dictionary in [kinds, file_how, _file_uses, _file_used_by, custom]:
		table.clear()
	for grouping: String in places:
		places[grouping].clear()
	for script: Dictionary in graph.get("scripts", []):
		var path := "res://" + str(script.path)
		_lines[path] = int(script.get("lines", 0))
		folder[path] = str(script.get("folder", ""))
		cluster[path] = str(script.get("cluster", folder[path]))
		# An older gdsuite program gives no map.
		if script.has("radius"):
			_read_place(path, script)
	for file: Dictionary in graph.get("files", []):
		var path := "res://" + str(file.path)
		kinds[path] = str(file.kind)
		folder[path] = str(file.folder)
		cluster[path] = str(file.cluster)
		_read_place(path, file)
	for link: Array in graph.get("file_links", []):
		var from := "res://" + str(link[0])
		var to := "res://" + str(link[1])
		file_how[[from, to]] = [str(link[3]), int(link[2])]
		if not _file_uses.has(from):
			_file_uses[from] = []
		if not _file_used_by.has(to):
			_file_used_by[to] = []
		_file_uses[from].append(to)
		_file_used_by[to].append(from)
	for edge: Array in graph.get("edges", []):
		var from := "res://" + str(edge[0])
		var to := "res://" + str(edge[1])
		line[[from, to]] = int(edge[2])
		if edge.size() > 3:
			how[[from, to]] = str(edge[3])
		if not _uses.has(from):
			_uses[from] = []
		if not _used_by.has(to):
			_used_by[to] = []
		_uses[from].append(to)
		_used_by[to].append(from)
	for link: Array in graph.get("signals", []):
		var ends := ["res://" + str(link[0]), "res://" + str(link[1])]
		signals.append(ends + [int(link[2]), str(link[3])])
	for cycle: Array in graph.get("cycles", []):
		var members := {}
		for path: Variant in cycle:
			members["res://" + str(path)] = true
		for from: String in members:
			for to: String in uses(from):
				if members.has(to):
					cycle_edges[[from, to]] = true


## The radius of `path` and its place in the map of each grouping, from
## `entry` of the graph.
func _read_place(path: String, entry: Dictionary) -> void:
	radius[path] = float(entry.radius)
	places.folder[path] = Vector2(entry.place[0], entry.place[1])
	places.cluster[path] = Vector2(entry.cluster_place[0], entry.cluster_place[1])
	if entry.has("custom"):
		custom[path] = str(entry.custom)
		places.custom[path] = Vector2(entry.custom_place[0], entry.custom_place[1])


func is_empty() -> bool:
	return _lines.is_empty()


## Whether the program gave the map of the project.
func has_map() -> bool:
	return not radius.is_empty()


func has_script(path: String) -> bool:
	return _lines.has(path)


func scripts() -> Array:
	return _lines.keys()


## What `path` uses, and what uses it.
func uses(path: String) -> Array:
	return _uses.get(path, [])


func used_by(path: String) -> Array:
	return _used_by.get(path, [])


## Whether some script uses another.
func has_links() -> bool:
	return not _uses.is_empty()


## Whether `path` is linked to a script or file: where gdsuite placed it.
func is_linked(path: String) -> bool:
	return _uses.has(path) or _used_by.has(path) or has_file_links(path)


func has_file_links(path: String) -> bool:
	return _file_uses.has(path) or _file_used_by.has(path)


## Whether `path` is a scene, resource or other file, not a script.
func is_file(path: String) -> bool:
	return kinds.has(path)


## The files `path` uses, and those using it: scenes holding a script, the
## scripts a scene holds...
func file_uses(path: String) -> Array:
	return _file_uses.get(path, [])


func file_used_by(path: String) -> Array:
	return _file_used_by.get(path, [])


## The signals `path` connects to, and those of `path` others connect to:
## [from, to, line, signal] each.
func listens_to(path: String) -> Array:
	return signals.filter(func(link: Array) -> bool: return link[0] == path)


func heard_by(path: String) -> Array:
	return signals.filter(func(link: Array) -> bool: return link[1] == path)


func lines_of(path: String) -> int:
	return _lines.get(path, 0)


func in_cycle(path: String) -> bool:
	return cycle_edges.keys().any(func(edge: Array) -> bool: return path in edge)


func problems_count(path: String) -> int:
	var count: Dictionary = counts.get(path, {})
	return count.get("errors", 0) + count.get("warnings", 0)


## "error", "warning", or "" for a script without problems.
func worst_problem(path: String) -> String:
	var count: Dictionary = counts.get(path, {})
	if count.get("errors", 0) > 0:
		return "error"
	if count.get("warnings", 0) > 0:
		return "warning"
	return ""
