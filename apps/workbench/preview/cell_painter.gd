extends Node2D
## Paints the cells of the open scene's TileMapLayer or GridMap, on the live
## node. The host chooses the brush and writes each stroke as one edit.

## A rectangle or a fill stops here rather than freeze the preview.
const LIMIT := 65536
## Godot looks around each cell of a terrain, which takes longer.
const TERRAIN_LIMIT := 16384
## Cells are saved on 16 bits.
const FARTHEST := 32000
## The floor's grid goes this many cells around the pointer.
const GRID_SPAN := 8
## Godot writes a longer array as base64.
const PLAIN_BYTES := 64
const FLAGS := TileSetAtlasSource.TRANSFORM_FLIP_H | TileSetAtlasSource.TRANSFORM_FLIP_V | TileSetAtlasSource.TRANSFORM_TRANSPOSE
const PAINT := Color("ff9d59")
const ERASE := Color("ff626b")
const CHOSEN := Color("5fb2ff")
## A larger area would make a brush too slow to send and to draw.
const BRUSH_LIMIT := 1024
## The keys of a press, as the host sends them.
const COMMAND := 1
const SHIFT := 2

## The path of the node being painted, or "".
var path := ""
var layer: TileMapLayer
var grid: GridMap
var camera: Camera3D
## The mesh the next click puts, shown at its cell.
var ghost := MeshInstance3D.new()
var tool := "paint"
var erasing := false
## The tiles of the brush: {source, atlas, alt, offset}.
var tiles: Array[Dictionary] = []
## The terrain of the brush, set and number, or a negative set for the tiles.
var terrain := Vector2i(-1, -1)
## Whether a terrain joins only the cells of the stroke, as a path does.
var along := false
var pattern_size := Vector2i.ONE
var item := -1
var turn := Basis.IDENTITY
var level := 0
## Whether each cell takes one tile of the brush, drawn at random.
var random := false
## How many cells stay empty then, for one that gets a tile.
var scattering := 0.0
## Whether a fill stops at other tiles, or replaces the same ones everywhere.
var contiguous := true
## What chance gave each cell: what shows under the pointer is what a click puts.
var rolls := {}
## The selected cells, and the outline around them in the layer's space.
var chosen := {}
var outline := PackedVector2Array()
## The selection that went with each state of the cells, so that an undo brings it back.
var memory := {}
## Kept from one layer or scene to another.
var clipboard: TileMapPattern
var pasting := false
## Where the pointer is, in the view.
var pointer := Vector2.ZERO
var hovered: Variant = null
var stroke: Dictionary = {}

func active() -> bool:
	return is_instance_valid(layer) or is_instance_valid(grid)

func start(world: Node, target: String) -> void:
	path = target
	turn = Basis.IDENTITY
	pasting = false
	memory.clear()
	_choose([])
	attach(world)

## Finds the node again, such as after the scene was loaded again.
func attach(world: Node) -> void:
	stroke = {}
	hovered = null
	var node := world.get_node_or_null(NodePath(path)) if world and not path.is_empty() else null
	layer = node as TileMapLayer
	grid = node as GridMap
	if is_instance_valid(layer):
		_recall()
	refresh()

func stop() -> void:
	path = ""
	pasting = false
	memory.clear()
	_choose([])
	attach(null)

func set_brush(brush: Dictionary) -> void:
	tool = str(brush.tool)
	erasing = bool(brush.erase)
	item = int(brush.item)
	level = int(brush.floor)
	terrain = Vector2i(int(brush.terrain[0]), int(brush.terrain[1])) if brush.terrain else Vector2i(-1, -1)
	along = bool(brush.along)
	random = bool(brush.random)
	scattering = float(brush.scattering)
	contiguous = bool(brush.contiguous)
	rolls.clear()
	tiles.clear()
	pattern_size = Vector2i.ONE
	for tile: Array in brush.tiles:
		var offset := Vector2i(int(tile[4]), int(tile[5]))
		tiles.append({"source": int(tile[0]), "atlas": Vector2i(int(tile[1]), int(tile[2])), "alt": int(tile[3]), "offset": offset})
		pattern_size = pattern_size.max(offset + Vector2i.ONE)
	refresh()

func turn_item(axis: int) -> void:
	turn = Basis([Vector3.RIGHT, Vector3.UP, Vector3.BACK][axis], PI / 2) * turn
	refresh()

func node() -> Node:
	return layer if is_instance_valid(layer) else grid

func property() -> String:
	return "tile_map_data" if is_instance_valid(layer) else "data"

func _data() -> Variant:
	if is_instance_valid(layer):
		# Erased cells leave the data at this moment, not before.
		layer.update_internals()
	return node().get(property())

## The cell under a point of the view, or null.
func cell_at(point: Vector2) -> Variant:
	if is_instance_valid(layer):
		var transform := layer.get_global_transform_with_canvas()
		if not layer.tile_set or transform.determinant() == 0.0:
			return null
		var cell := layer.local_to_map(transform.affine_inverse() * point)
		return cell if maxi(absi(cell.x), absi(cell.y)) <= FARTHEST else null
	if not is_instance_valid(grid) or grid.global_basis.determinant() == 0.0:
		return null
	var inverse := grid.global_transform.affine_inverse()
	var from := inverse * camera.project_ray_origin(point)
	var ray := inverse.basis * camera.project_ray_normal(point)
	if absf(ray.y) < 0.00001:
		return null
	var length := (level * grid.cell_size.y - from.y) / ray.y
	if length <= 0.0:
		return null
	var at := (from + ray * length) / grid.cell_size
	if maxf(absf(at.x), absf(at.z)) > FARTHEST:
		return null
	return Vector3i(floori(at.x), level, floori(at.z))

## The tool of the stroke, which keys may change, or the chosen one.
func _tool() -> String:
	return stroke.get("tool", "paste" if pasting else tool)

func begin(id: int, point: Vector2, keys: int) -> void:
	pointer = point
	hovered = cell_at(point)
	stroke = {"id": id, "before": _data(), "start": hovered, "cell": null, "last": point, "error": "", "keys": keys, "tool": _gesture(keys)}
	match stroke.tool:
		"paint":
			if hovered != null:
				_paint(hovered)
		"fill":
			if hovered != null:
				_fill(hovered)
		"move":
			stroke.pattern = layer.get_pattern(_cells())
			stroke.corner = _corner(_cells())
			stroke.from = _local(point)
			for cell: Vector2i in chosen:
				layer.erase_cell(cell)
	refresh()

## As in Godot: ⌘ picks, ⇧ draws a line and both a rectangle. A press on the selection moves it.
func _gesture(keys: int) -> String:
	if not is_instance_valid(layer):
		return tool
	if pasting:
		return "paste"
	if tool == "select":
		return "move" if hovered != null and chosen.has(hovered) and keys & (COMMAND | SHIFT) == 0 else "select"
	if tool == "paint" and keys & SHIFT:
		return "rect" if keys & COMMAND else "line"
	return "pick" if keys & COMMAND and not keys & SHIFT else tool

## Does what a key asks, without the pointer: it ends as a stroke does.
func act(id: int, action: String) -> void:
	stroke = {"id": id, "before": _data(), "start": null, "cell": null, "last": pointer, "error": "", "keys": 0, "tool": action}

func move(point: Vector2) -> void:
	pointer = point
	var cell_before: Variant = hovered
	hovered = cell_at(point)
	if stroke.is_empty() and hovered != cell_before:
		rolls.clear()
	if not stroke.is_empty() and stroke.tool == "paint":
		# A fast pointer jumps over cells: the stroke goes through them.
		var from: Vector2 = stroke.last
		var steps := clampi(ceili(from.distance_to(point) / 4.0), 1, 1000)
		for step in steps:
			var cell: Variant = cell_at(from.lerp(point, float(step + 1) / steps))
			if cell != null and cell != stroke.cell:
				if stroke.start == null:
					stroke.start = cell
				_paint(cell)
		stroke.last = point
	refresh()

## Ends a stroke: {before, after} when the cells changed, and `picked` for the brush.
func finish(cancelled: bool) -> Dictionary:
	var result := {}
	var before: Variant = stroke.before
	if cancelled:
		node().set(property(), before)
		pasting = false
	else:
		_end(result)
		var after: Variant = _data()
		if after != before:
			result.merge({"before": before, "after": after})
		if not chosen.is_empty() or not memory.is_empty():
			if memory.size() > 64:
				memory.erase(memory.keys()[0])
			memory[hash(after)] = _cells()
	if not str(stroke.error).is_empty():
		result.error = stroke.error
	result.chosen = chosen.size()
	result.pasting = pasting
	stroke = {}
	rolls.clear()
	refresh()
	return result

func _end(result: Dictionary) -> void:
	var both: bool = stroke.start != null and hovered != null
	match stroke.tool:
		"rect":
			if both:
				_fill_rect(stroke.start, hovered)
		"line":
			if both:
				_draw_line_of_cells()
		"pick":
			if both and is_instance_valid(layer):
				_take(result, _used_between(stroke.start, hovered))
			elif hovered != null and is_instance_valid(grid):
				result.picked = _pick(hovered)
		"select":
			if both:
				_select(_used_between(stroke.start, hovered))
				# As in Godot, the selection is also the next brush.
				if not chosen.is_empty() and chosen.size() <= BRUSH_LIMIT:
					_take(result, _cells())
		"move":
			_choose(_put_pattern(stroke.pattern, stroke.corner + _moved()))
		"paste":
			pasting = false
			if hovered != null:
				_put_pattern(clipboard, _paste_corner())
		"copy", "cut", "delete":
			if chosen.is_empty():
				stroke.error = "Choisissez d’abord des cellules avec l’outil Sélection (S)."
				return
			if stroke.tool != "delete":
				clipboard = layer.get_pattern(_cells())
			if stroke.tool != "copy":
				for cell: Vector2i in chosen:
					layer.erase_cell(cell)
				_choose([])
		"hold":
			if clipboard == null:
				stroke.error = "Copiez d’abord des cellules."
			else:
				pasting = true
		"clear":
			if pasting:
				pasting = false
			else:
				_choose([])

## The cells of the selection.
func _cells() -> Array[Vector2i]:
	var cells: Array[Vector2i] = []
	cells.assign(chosen.keys())
	return cells

func _corner(cells: Array[Vector2i]) -> Vector2i:
	var corner := cells[0]
	for cell in cells:
		corner = corner.min(cell)
	return corner

func _choose(cells: Array[Vector2i]) -> void:
	chosen.clear()
	for cell in cells:
		chosen[cell] = true
	outline = _outline_of(chosen)

func _select(cells: Array[Vector2i]) -> void:
	var next: Dictionary = chosen.duplicate() if stroke.keys & (COMMAND | SHIFT) else {}
	for cell in cells:
		if stroke.keys & COMMAND:
			next.erase(cell)
		else:
			next[cell] = true
	var list: Array[Vector2i] = []
	list.assign(next.keys())
	_choose(list)

## After a reload: the selection that these cells had, or what is left of it.
func _recall() -> void:
	if chosen.is_empty() and memory.is_empty():
		return
	var cells: Array[Vector2i] = []
	cells.assign(memory.get(hash(_data()), _cells()))
	_choose(cells.filter(func(cell: Vector2i) -> bool: return layer.get_cell_source_id(cell) >= 0))

## The cells that hold a tile between two of them.
func _used_between(from: Vector2i, to: Vector2i) -> Array[Vector2i]:
	var area := Rect2i(from.min(to), (to - from).abs() + Vector2i.ONE)
	return layer.get_used_cells().filter(func(cell: Vector2i) -> bool: return area.has_point(cell))

## Gives cells to the host as a brush: source, place in the atlas, alternative, place in the pattern.
func _take(result: Dictionary, cells: Array[Vector2i]) -> void:
	if cells.is_empty():
		return
	if cells.size() > BRUSH_LIMIT:
		stroke.error = "Un motif a %d cellules au plus." % BRUSH_LIMIT
		return
	var pattern := layer.get_pattern(cells)
	var rows := []
	for at in pattern.get_used_cells():
		var atlas := pattern.get_cell_atlas_coords(at)
		rows.append([pattern.get_cell_source_id(at), atlas.x, atlas.y, pattern.get_cell_alternative_tile(at), at.x, at.y])
	result.picked = {"tiles": rows}

## A point of the view, in the layer's space.
func _local(point: Vector2) -> Vector2:
	return layer.get_global_transform_with_canvas().affine_inverse() * point

## How far the selection goes. Rows of hexagons shift: only positions can tell.
func _moved() -> Vector2i:
	var from: Vector2 = stroke.from
	var offset := from - layer.map_to_local(stroke.corner)
	return layer.local_to_map(_local(pointer) - offset) - layer.local_to_map(from - offset)

## The copied cells come with their middle under the pointer.
func _paste_corner() -> Vector2i:
	var middle := (Vector2(clipboard.get_size()) / 2.0 - Vector2(0.5, 0.5)) * Vector2(layer.tile_set.tile_size)
	return layer.local_to_map(_local(pointer) - middle)

## Writes a pattern, and tells its cells.
func _put_pattern(pattern: TileMapPattern, corner: Vector2i) -> Array[Vector2i]:
	var cells: Array[Vector2i] = []
	for at in pattern.get_used_cells():
		var cell := layer.map_pattern(corner, at, pattern)
		var source := pattern.get_cell_source_id(at)
		if maxi(absi(cell.x), absi(cell.y)) > FARTHEST:
			stroke.error = "Des cellules trop éloignées n’ont pas été posées."
		elif not layer.tile_set.has_source(source):
			stroke.error = "Le TileSet de cette couche n’a pas toutes les images copiées."
		else:
			layer.set_cell(cell, source, pattern.get_cell_atlas_coords(at), pattern.get_cell_alternative_tile(at))
			cells.append(cell)
	return cells

func restore(value: Variant) -> void:
	node().set(property(), value)
	if is_instance_valid(layer):
		_recall()
		refresh()

## Puts one cell: nothing, a tile of the pattern, or the mesh.
func _put(cell: Variant, tile := {}) -> void:
	if is_instance_valid(grid):
		grid.set_cell_item(cell, GridMap.INVALID_CELL_ITEM if erasing else item, grid.get_orthogonal_index_from_basis(turn))
	elif erasing:
		layer.erase_cell(cell)
	elif not tile.is_empty():
		layer.set_cell(cell, tile.source, tile.atlas, tile.alt)

## Whether the brush paints a terrain of the TileSet: its tiles join by themselves.
func _joins() -> bool:
	return is_instance_valid(layer) and layer.tile_set != null and terrain.x >= 0 and terrain.x < layer.tile_set.get_terrain_sets_count() \
		and terrain.y < layer.tile_set.get_terrains_count(terrain.x)

## Gives a terrain to cells, or empties them: Godot chooses the tiles, theirs and those around.
func _join(cells: Array) -> void:
	if cells.size() > TERRAIN_LIMIT:
		stroke.error = "Un terrain se pose sur %d cellules au plus à la fois." % TERRAIN_LIMIT
	elif along and not erasing and _tool() in ["paint", "line"]:
		layer.set_cells_terrain_path(cells, terrain.x, terrain.y, false)
	else:
		layer.set_cells_terrain_connect(cells, terrain.x, -1 if erasing else terrain.y, false)

func _paint(cell: Variant) -> void:
	if _joins():
		# A path goes on from the cell before, when they touch.
		var last: Variant = stroke.cell
		var follows: bool = along and last != null and maxi(absi(cell.x - last.x), absi(cell.y - last.y)) == 1
		_join([last, cell] if follows else [cell])
		stroke.cell = cell
		return
	stroke.cell = cell
	for placed in _placed(cell):
		_put(placed[0], placed[1])

## The cells a click changes, with their tiles.
func _placed(cell: Variant) -> Array:
	if is_instance_valid(grid):
		return [[cell, {}]] if erasing or item >= 0 else []
	if erasing or _joins():
		return [[cell, {}]]
	if random:
		return [[cell, _roll(cell)]]
	# A drag repeats the pattern side by side from where it began.
	var first: Vector2i = stroke.start if stroke.get("start") != null else cell
	var steps := Vector2i((Vector2(cell - first) / Vector2(pattern_size)).floor())
	var corner := first + steps * pattern_size
	return tiles.map(func(tile: Dictionary) -> Array: return [_pattern_cell(corner, tile.offset), tile])

## The cell of a pattern's tile. Rows of hexagons and half offsets shift: Godot knows how.
func _pattern_cell(corner: Vector2i, offset: Vector2i) -> Vector2i:
	if layer.tile_set.tile_shape == TileSet.TILE_SHAPE_SQUARE or offset == Vector2i.ZERO:
		return corner + offset
	var pattern := TileMapPattern.new()
	pattern.set_size(pattern_size)
	return layer.map_pattern(corner, offset, pattern)

## One tile of the brush for a cell, as its TileSet weighs it, or none.
func _roll(cell: Vector2i) -> Dictionary:
	if not rolls.has(cell):
		var weights := tiles.map(func(tile: Dictionary) -> float:
			var source := layer.tile_set.get_source(tile.source) as TileSetAtlasSource if layer.tile_set.has_source(tile.source) else null
			var data := source.get_tile_data(tile.atlas, tile.alt & ~FLAGS) if source and source.has_tile(tile.atlas) else null
			return data.probability if data else 1.0)
		var sum: float = weights.reduce(func(total: float, weight: float) -> float: return total + weight, 0.0)
		var left := randf() * sum * (1.0 + scattering)
		var found := {}
		for index in tiles.size():
			left -= weights[index]
			if left <= 0.0:
				found = tiles[index]
				break
		rolls[cell] = found
	return rolls[cell]

## The cells of a straight line, and their tiles.
func _line_cells() -> Array:
	var from: Vector2i = stroke.start
	var to: Vector2i = hovered
	if erasing or _joins() or random or pattern_size == Vector2i.ONE:
		return _between(from, to).map(func(cell: Vector2i) -> Array: return [cell, {} if erasing or _joins() else _tile_at(cell, Vector2i.ZERO)])
	# A pattern goes by whole steps, as when it is dragged.
	var steps := Vector2i((Vector2(to - from) / Vector2(pattern_size)).floor())
	var placed := []
	for step in Geometry2D.bresenham_line(Vector2i.ZERO, steps):
		placed.append_array(_placed(from + step * pattern_size))
	return placed

func _between(from: Vector2i, to: Vector2i) -> Array:
	if layer.tile_set.tile_shape == TileSet.TILE_SHAPE_SQUARE:
		return Array(Geometry2D.bresenham_line(from, to))
	# Other shapes have shifted rows: the line goes through the cells it crosses.
	var start := layer.map_to_local(from)
	var end := layer.map_to_local(to)
	var side := layer.tile_set.tile_size
	var steps := clampi(ceili(start.distance_to(end) / (mini(side.x, side.y) / 4.0)), 1, LIMIT)
	var cells := {}
	for step in steps + 1:
		cells[layer.local_to_map(start.lerp(end, float(step) / steps))] = true
	return cells.keys()

func _draw_line_of_cells() -> void:
	var placed := _line_cells()
	if _joins():
		_join(placed.map(func(entry: Array) -> Vector2i: return entry[0]))
		return
	for entry: Array in placed:
		_put(entry[0], entry[1])

func _tile_at(cell: Vector2i, offset: Vector2i) -> Dictionary:
	return _roll(cell) if random else _tile_for(offset)

func _tile_for(offset: Vector2i) -> Dictionary:
	var wrapped := Vector2i(posmod(offset.x, pattern_size.x), posmod(offset.y, pattern_size.y))
	for tile in tiles:
		if tile.offset == wrapped:
			return tile
	return {}

func _fill_rect(from: Variant, to: Variant) -> void:
	if not erasing and not _joins() and (item < 0 if is_instance_valid(grid) else tiles.is_empty()):
		return
	var low: Variant = from.min(to)
	var high: Variant = from.max(to)
	var flat := is_instance_valid(layer)
	var width: int = high.x - low.x + 1
	var depth: int = (high.y - low.y if flat else high.z - low.z) + 1
	if width * depth > LIMIT:
		stroke.error = "Ce rectangle a trop de cellules (%d au plus)." % LIMIT
		return
	if _joins():
		var cells := []
		for x in width:
			for y in depth:
				cells.append(low + Vector2i(x, y))
		_join(cells)
		return
	for x in width:
		for y in depth:
			if flat:
				_put(low + Vector2i(x, y), {} if erasing else _tile_at(low + Vector2i(x, y), Vector2i(x, y)))
			else:
				_put(low + Vector3i(x, 0, y))

func _content(cell: Variant) -> Variant:
	if is_instance_valid(grid):
		return [grid.get_cell_item(cell), grid.get_cell_item_orientation(cell)]
	return [layer.get_cell_source_id(cell), layer.get_cell_atlas_coords(cell), layer.get_cell_alternative_tile(cell)]

## What a fill follows: the tile of a cell, or its terrain when the brush paints one.
func _kind(cell: Variant) -> Variant:
	if not _joins():
		return _content(cell)
	var data := layer.get_cell_tile_data(cell)
	return [data.terrain_set, data.terrain] if data and data.terrain_set >= 0 else _content(cell)

## Fills the neighbours that hold the same thing. Empty cells go no farther
## than the painted area, as in Godot.
func _fill(first: Variant) -> void:
	if not erasing and not _joins() and (item < 0 if is_instance_valid(grid) else tiles.is_empty()):
		return
	var used: Variant
	if is_instance_valid(layer):
		used = layer.get_used_rect()
	else:
		used = _used_box()
		# A box holds the points of its far sides, which are the next cells.
		used = AABB(Vector3(used.position.x, level, used.position.z), Vector3(used.size.x - 0.5, 0.5, used.size.z - 0.5))
	if not used.has_point(first):
		stroke.error = "Le remplissage reste dans la zone déjà peinte."
		return
	var wanted: Variant = _kind(first)
	var found := {first: true}
	var queue := [first] if contiguous or is_instance_valid(grid) else []
	if queue.is_empty():
		_find_same(first, wanted, used, found)
		if found.size() > LIMIT:
			stroke.error = "Cette zone a trop de cellules (%d au plus)." % LIMIT
			return
	while not queue.is_empty():
		var cell: Variant = queue.pop_back()
		var around: Array = layer.get_surrounding_cells(cell) if is_instance_valid(layer) else \
			[cell + Vector3i.LEFT, cell + Vector3i.RIGHT, cell + Vector3i.FORWARD, cell + Vector3i.BACK]
		for next: Variant in around:
			if not found.has(next) and used.has_point(next) and _kind(next) == wanted:
				found[next] = true
				queue.append(next)
		if found.size() > LIMIT:
			stroke.error = "Cette zone a trop de cellules (%d au plus)." % LIMIT
			return
	if _joins():
		_join(found.keys())
		return
	for cell: Variant in found:
		_put(cell, {} if is_instance_valid(grid) or erasing else _tile_at(cell, cell - first))

## The cells of the painted area that hold the same thing, wherever they are.
func _find_same(first: Vector2i, wanted: Variant, used: Rect2i, found: Dictionary) -> void:
	if layer.get_cell_source_id(first) >= 0:
		for cell in layer.get_used_cells():
			if _kind(cell) == wanted:
				found[cell] = true
		return
	for x in range(used.position.x, used.end.x):
		for y in range(used.position.y, used.end.y):
			if layer.get_cell_source_id(Vector2i(x, y)) < 0:
				found[Vector2i(x, y)] = true
				if found.size() > LIMIT:
					return

## The box of the cells in use, in cells.
func _used_box() -> AABB:
	return used_cells(grid)

static func used_cells(map: GridMap) -> AABB:
	var cells := map.get_used_cells()
	if cells.is_empty():
		return AABB()
	var low := cells[0]
	var high := cells[0]
	for cell in cells:
		low = low.min(cell)
		high = high.max(cell)
	return AABB(low, high - low + Vector3i.ONE)

## The mesh of a cell for the brush, turned as it is, or null when it is empty.
func _pick(cell: Variant) -> Variant:
	var found := grid.get_cell_item(cell)
	if found == GridMap.INVALID_CELL_ITEM:
		return null
	turn = grid.get_cell_item_basis(cell)
	return {"item": found}

## The palette: the tiles of each source, or the meshes of the library. Empty
## when it is the one that has this signature.
func palette(known: String) -> Dictionary:
	var found := {"path": path, "library": "", "sources": [], "items": [], "terrains": []}
	var library: Resource = null
	var keys := []
	if is_instance_valid(layer) and layer.tile_set:
		library = layer.tile_set
		for index in layer.tile_set.get_source_count():
			var id := layer.tile_set.get_source_id(index)
			var source := layer.tile_set.get_source(id)
			if source is TileSetAtlasSource:
				found.sources.append(_atlas(id, source))
				keys.append(picture_key(source))
			elif source is TileSetScenesCollectionSource:
				found.sources.append({"id": id, "name": name_of(id, source), "size": [0, 0], "tile": 0, "tiles": [], "scenes": scenes_of(source), "png": ""})
		for group in layer.tile_set.get_terrain_sets_count():
			found.terrains.append(range(layer.tile_set.get_terrains_count(group)).map(func(index: int) -> Dictionary:
				return {"name": layer.tile_set.get_terrain_name(group, index), "color": layer.tile_set.get_terrain_color(group, index).to_html(false)}))
	elif is_instance_valid(grid) and grid.mesh_library:
		library = grid.mesh_library
		for id in grid.mesh_library.get_item_list():
			var title := grid.mesh_library.get_item_name(id)
			found.items.append({"id": id, "name": title if not title.is_empty() else "Mesh %d" % id})
	if library:
		found.library = library.resource_path if library.resource_path.begins_with("res://") and not "::" in library.resource_path \
			else library.resource_scene_unique_id
	found.signature = (JSON.stringify(found) + str(keys)).md5_text()
	if found.signature == known:
		return {}
	for entry: Dictionary in found.sources:
		if entry.scenes.is_empty() and entry.size != [0, 0]:
			entry.png = picture(layer.tile_set.get_source(entry.id)).png
	return found

func name_of(id: int, source: TileSetSource) -> String:
	var fallback := "Scènes" if source is TileSetScenesCollectionSource else "Source %d" % id
	var atlas := source as TileSetAtlasSource
	if atlas and atlas.texture and not atlas.texture.resource_path.get_file().is_empty():
		fallback = atlas.texture.resource_path.get_file()
	return source.resource_name if not source.resource_name.is_empty() else fallback

func _atlas(id: int, source: TileSetAtlasSource) -> Dictionary:
	var rows := []
	for index in source.get_tiles_count():
		var at := source.get_tile_id(index)
		var region := source.get_tile_texture_region(at)
		var alternatives := []
		for other in source.get_alternative_tiles_count(at):
			alternatives.append(source.get_alternative_tile_id(at, other))
		rows.append({"at": [at.x, at.y], "region": [region.position.x, region.position.y, region.size.x, region.size.y], "alternatives": alternatives})
	var size := source.texture.get_size() if source.texture else Vector2.ZERO
	return {"id": id, "name": name_of(id, source), "size": [int(size.x), int(size.y)], "tile": source.texture_region_size.x, "tiles": rows, "scenes": [], "png": ""}

## Names the picture of an atlas: another one after its file or its tiles' size changed.
static func picture_key(source: TileSetAtlasSource) -> String:
	if not source or not source.texture:
		return ""
	var file := source.texture.resource_path
	var place := file if not file.is_empty() else str(source.texture.get_instance_id())
	return "%s|%d|%d" % [place, FileAccess.get_modified_time(file) if FileAccess.file_exists(file) else 0, source.texture_region_size.x]

## The image of an atlas, {size, png}, enlarged when its tiles are small.
static func picture(source: TileSetAtlasSource) -> Dictionary:
	var image := source.texture.get_image() if source.texture else null
	if not image or image.is_empty():
		return {"size": [0, 0], "png": ""}
	image = image.duplicate()
	if image.is_compressed():
		image.decompress()
	image.convert(Image.FORMAT_RGBA8)
	image.clear_mipmaps()
	var size := [image.get_width(), image.get_height()]
	var longest := maxi(image.get_width(), image.get_height())
	# Small tiles are enlarged here, so that their pixels stay sharp.
	var factor := mini(ceili(64.0 / maxi(1, source.texture_region_size.x)), 2048 / longest)
	if factor > 1:
		image.resize(image.get_width() * factor, image.get_height() * factor, Image.INTERPOLATE_NEAREST)
	elif longest > 2048:
		image.resize(maxi(1, image.get_width() * 2048 / longest), maxi(1, image.get_height() * 2048 / longest), Image.INTERPOLATE_BILINEAR)
	return {"size": size, "png": Marshalls.raw_to_base64(image.save_png_to_buffer())}

func scenes_of(source: TileSetScenesCollectionSource) -> Array:
	var scenes := []
	for index in source.get_scene_tiles_count():
		var scene_id := source.get_scene_tile_id(index)
		var scene := source.get_scene_tile_scene(scene_id)
		scenes.append({"id": scene_id, "name": scene.resource_path.get_file().get_basename() if scene else "Scène %d" % scene_id})
	return scenes

func refresh() -> void:
	queue_redraw()
	var shown := is_instance_valid(grid) and hovered != null and not erasing and tool != "pick" and grid.mesh_library != null \
		and item in grid.mesh_library.get_item_list() and stroke.is_empty()
	ghost.visible = shown
	if shown:
		ghost.mesh = grid.mesh_library.get_item_mesh(item)
		ghost.transparency = 0.4
		ghost.global_transform = grid.global_transform * Transform3D(turn.scaled(Vector3.ONE * grid.cell_scale), grid.map_to_local(hovered)) \
			* grid.mesh_library.get_item_mesh_transform(item)

func _draw() -> void:
	if not active():
		return
	if is_instance_valid(grid):
		_draw_floor()
	var using := _tool()
	if is_instance_valid(layer) and using == "select" and not chosen.is_empty():
		_draw_outline(outline)
	if hovered == null:
		return
	var color := ERASE if erasing else PAINT
	if using == "move":
		_draw_pattern(stroke.pattern, stroke.corner + _moved())
		return
	if using == "paste":
		_draw_pattern(clipboard, _paste_corner())
		return
	if stroke.get("start") != null and is_instance_valid(layer):
		if using in ["select", "pick"]:
			var cells := {}
			for cell in _used_between(stroke.start, hovered):
				cells[cell] = true
			_draw_outline(_outline_of(cells))
			_draw_corners(stroke.start.min(hovered), stroke.start.max(hovered), CHOSEN)
			return
		if using == "line":
			for entry: Array in _line_cells().slice(0, 1024):
				if not entry[1].is_empty():
					_draw_tile(entry[0], entry[1])
				_draw_cell(entry[0], color)
			return
	if using == "rect" and stroke.get("start") != null:
		if is_instance_valid(grid):
			var low: Vector3i = stroke.start.min(hovered)
			_draw_floor_rect(low, stroke.start.max(hovered) - low + Vector3i.ONE, color)
		else:
			var low: Vector2i = stroke.start.min(hovered)
			var high: Vector2i = stroke.start.max(hovered)
			if (high.x - low.x + 1) * (high.y - low.y + 1) <= 1024:
				for x in range(low.x, high.x + 1):
					for y in range(low.y, high.y + 1):
						var cell := Vector2i(x, y)
						var tile := {} if erasing or _joins() else _tile_at(cell, cell - low)
						if not tile.is_empty():
							_draw_tile(cell, tile)
						_draw_cell(cell, color)
			else:
				_draw_corners(low, high, color)
		return
	if is_instance_valid(grid):
		_draw_floor_rect(hovered, Vector3i.ONE, color)
		return
	if using in ["select", "pick"]:
		_draw_cell(hovered, CHOSEN if using == "select" else color)
		return
	var placed := _placed(hovered) if using in ["paint", "line"] else [[hovered, {} if erasing or _joins() else _tile_at(hovered, Vector2i.ZERO)]]
	for entry: Array in placed:
		if stroke.is_empty() and not entry[1].is_empty():
			_draw_tile(entry[0], entry[1])
		_draw_cell(entry[0], color)

func _draw_corners(low: Vector2i, high: Vector2i, color: Color) -> void:
	for corner: Vector2i in [low, high, Vector2i(low.x, high.y), Vector2i(high.x, low.y)]:
		_draw_cell(corner, color)

## Cells on their way, with their outline.
func _draw_pattern(pattern: TileMapPattern, corner: Vector2i) -> void:
	var cells := {}
	for at in pattern.get_used_cells():
		var cell := layer.map_pattern(corner, at, pattern)
		cells[cell] = true
		if cells.size() <= 4096:
			_draw_tile(cell, {"source": pattern.get_cell_source_id(at), "atlas": pattern.get_cell_atlas_coords(at), "alt": pattern.get_cell_alternative_tile(at)})
	_draw_outline(_outline_of(cells))

func _draw_outline(sides: PackedVector2Array) -> void:
	if not sides.is_empty():
		draw_multiline(layer.get_global_transform_with_canvas() * sides, CHOSEN, 2.0)

## The sides that cells do not share, two points each, in the layer's space.
func _outline_of(cells: Dictionary) -> PackedVector2Array:
	var sides := {}
	for cell: Vector2i in cells:
		var corners := _corners(cell)
		for index in corners.size():
			var from := corners[index]
			var to := corners[(index + 1) % corners.size()]
			var middle := Vector2i(((from + to) * 4.0).round())
			if not sides.erase(middle):
				sides[middle] = [from, to]
	var points := PackedVector2Array()
	for side: Array in sides.values():
		points.append_array(side)
	return points

## The next tile, half transparent, at its cell.
func _draw_tile(cell: Vector2i, tile: Dictionary) -> void:
	var source := layer.tile_set.get_source(tile.source) as TileSetAtlasSource if layer.tile_set.has_source(tile.source) else null
	if not source or not source.texture or not source.has_tile(tile.atlas):
		return
	var alternative: int = tile.alt & ~FLAGS
	if not source.has_alternative_tile(tile.atlas, alternative):
		return
	var region := source.get_tile_texture_region(tile.atlas)
	var data := source.get_tile_data(tile.atlas, alternative)
	var flags: int = tile.alt
	var turned := Transform2D.IDENTITY
	if flags & TileSetAtlasSource.TRANSFORM_TRANSPOSE:
		turned = Transform2D(Vector2.DOWN, Vector2.RIGHT, Vector2.ZERO)
	turned = Transform2D().scaled(Vector2(-1 if flags & TileSetAtlasSource.TRANSFORM_FLIP_H else 1, -1 if flags & TileSetAtlasSource.TRANSFORM_FLIP_V else 1)) * turned
	var center := layer.map_to_local(cell) - Vector2(data.texture_origin)
	draw_set_transform_matrix(layer.get_global_transform_with_canvas() * Transform2D(0.0, center) * turned)
	draw_texture_rect_region(source.texture, Rect2(-Vector2(region.size) / 2.0, region.size), region, Color(1, 1, 1, 0.6))
	draw_set_transform_matrix(Transform2D.IDENTITY)

func _draw_cell(cell: Vector2i, color: Color) -> void:
	var points := layer.get_global_transform_with_canvas() * _corners(cell)
	points.append(points[0])
	draw_polyline(points, color, 2.0, true)

## The corners of a cell, in the layer's space.
func _corners(cell: Vector2i) -> PackedVector2Array:
	var set := layer.tile_set
	var half := Vector2(set.tile_size) / 2.0
	var corners := PackedVector2Array([Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)])
	if set.tile_shape == TileSet.TILE_SHAPE_ISOMETRIC:
		corners = PackedVector2Array([Vector2(0, -1), Vector2(1, 0), Vector2(0, 1), Vector2(-1, 0)])
	elif set.tile_shape == TileSet.TILE_SHAPE_HEXAGON:
		corners = PackedVector2Array([Vector2(0, -1), Vector2(1, -0.5), Vector2(1, 0.5), Vector2(0, 1), Vector2(-1, 0.5), Vector2(-1, -0.5)])
		if set.tile_offset_axis == TileSet.TILE_OFFSET_AXIS_VERTICAL:
			corners = PackedVector2Array(Array(corners).map(func(corner: Vector2) -> Vector2: return Vector2(corner.y, corner.x)))
	return Transform2D(0.0, half, 0.0, layer.map_to_local(cell)) * corners

func _draw_floor() -> void:
	var middle: Vector3i = hovered if hovered != null else Vector3i(0, level, 0)
	var low := middle - Vector3i(GRID_SPAN, 0, GRID_SPAN)
	var side := GRID_SPAN * 2 + 1
	var color := Color(0.6, 0.75, 0.9, 0.35)
	for index in side + 1:
		_draw_edge(low + Vector3i(index, 0, 0), low + Vector3i(index, 0, side), color, 1.0)
		_draw_edge(low + Vector3i(0, 0, index), low + Vector3i(side, 0, index), color, 1.0)

func _draw_floor_rect(low: Vector3i, size: Vector3i, color: Color) -> void:
	for height in [0, 1]:
		var corner := low + Vector3i(0, height, 0)
		var ring := [corner, corner + Vector3i(size.x, 0, 0), corner + Vector3i(size.x, 0, size.z), corner + Vector3i(0, 0, size.z)]
		for index in 4:
			_draw_edge(ring[index], ring[(index + 1) % 4], color, 2.0)
			if height == 0:
				_draw_edge(ring[index], ring[index] + Vector3i.UP, color, 2.0)

## A line between two corners of cells, cut where it goes behind the camera.
func _draw_edge(from: Vector3i, to: Vector3i, color: Color, width: float) -> void:
	var a := grid.global_transform * (Vector3(from) * grid.cell_size)
	var b := grid.global_transform * (Vector3(to) * grid.cell_size)
	var plane := Plane(-camera.global_basis.z, camera.global_position - camera.global_basis.z * maxf(camera.near, 0.05) * 1.01)
	var front := plane.is_point_over(a)
	if front != plane.is_point_over(b):
		var cut: Variant = plane.intersects_segment(a, b)
		if cut == null:
			return
		if front:
			b = cut
		else:
			a = cut
	elif not front:
		return
	draw_line(camera.unproject_position(a), camera.unproject_position(b), color, width, true)
