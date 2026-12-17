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
var radius := {}
var places := { "folder": {}, "cluster": {} }
## path -> {errors, warnings}: the problems listed for each script.
var counts := {}
## [from, to, line, signal]: `from` connects, at `line`, to `signal` of `to`.
var signals := []

## "res://a.gd" -> [the scripts it uses], and -> [those that use it].
var _uses := {}
var _used_by := {}
## Every script of the project -> its number of lines.
var _lines := {}


## Reads `graph`.
func load_graph(graph: Dictionary) -> void:
	for table: Dictionary in [_uses, _used_by, _lines, cycle_edges, how, line, folder, cluster]:
		table.clear()
	radius.clear()
	signals.clear()
	for grouping: String in places:
		places[grouping].clear()
	for script: Dictionary in graph.get("scripts", []):
		var path := "res://" + str(script.path)
		_lines[path] = int(script.get("lines", 0))
		folder[path] = str(script.get("folder", ""))
		cluster[path] = str(script.get("cluster", folder[path]))
		# An older gdsuite program gives no map.
		if script.has("radius"):
			radius[path] = float(script.radius)
			places.folder[path] = Vector2(script.place[0], script.place[1])
			places.cluster[path] = Vector2(script.cluster_place[0], script.cluster_place[1])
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


func is_linked(path: String) -> bool:
	return _uses.has(path) or _used_by.has(path)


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
