extends RefCounted
## Changes a TileSet for the host. Each change is made on a copy, and answered
## as the lines Godot would write differently: the host owns the file.

## What the host may set on the TileSet, a source or a tile.
const SET_PROPERTIES := ["tile_shape", "tile_layout", "tile_offset_axis", "tile_size", "uv_clipping"]
const SOURCE_PROPERTIES := ["texture_region_size", "margins", "separation", "use_texture_padding", "resource_name"]
const TILE_PROPERTIES := ["flip_h", "flip_v", "transpose", "texture_origin", "modulate", "z_index", "y_sort_origin", "probability"]
const ANIMATION_PROPERTIES := ["columns", "separation", "speed", "mode", "frames", "duration"]
const LAYERS := ["physics", "terrain_set", "terrain", "custom_data", "occlusion", "navigation"]
const NEIGHBORS := ["right_side", "right_corner", "bottom_right_side", "bottom_right_corner", "bottom_side", "bottom_corner",
	"bottom_left_side", "bottom_left_corner", "left_side", "left_corner", "top_left_side", "top_left_corner", "top_side",
	"top_corner", "top_right_side", "top_right_corner"]
## A click must not create more tiles than this.
const LIMIT := 65536
const NOWHERE := Vector2i(-1, -1)

## What the panel shows of a TileSet. `id` gives the id of a resource in its file, or "".
static func describe(set: TileSet) -> Dictionary:
	var physics := []
	for index in set.get_physics_layers_count():
		physics.append({"layer": set.get_physics_layer_collision_layer(index), "mask": set.get_physics_layer_collision_mask(index)})
	var terrain_sets := []
	for index in set.get_terrain_sets_count():
		var terrains := []
		for terrain in set.get_terrains_count(index):
			terrains.append({"name": set.get_terrain_name(index, terrain), "color": set.get_terrain_color(index, terrain).to_html(false)})
		terrain_sets.append({"mode": set.get_terrain_set_mode(index), "terrains": terrains, "bits": _bits(set, index)})
	var custom := []
	for index in set.get_custom_data_layers_count():
		custom.append({"name": set.get_custom_data_layer_name(index), "type": set.get_custom_data_layer_type(index)})
	return {"shape": set.tile_shape, "size": [set.tile_size.x, set.tile_size.y], "outline": _pairs(outline(set)), "physics": physics,
		"terrain_sets": terrain_sets, "custom_data": custom, "occlusion": set.get_occlusion_layers_count(), "navigation": set.get_navigation_layers_count()}

## The tiles of an atlas with what the panel can change.
static func describe_atlas(set: TileSet, source: TileSetAtlasSource) -> Dictionary:
	var grid := source.get_atlas_grid_size()
	var tiles := []
	for index in source.get_tiles_count():
		var at := source.get_tile_id(index)
		var size := source.get_tile_size_in_atlas(at)
		var versions := []
		for other in source.get_alternative_tiles_count(at):
			versions.append(_tile(set, source, at, source.get_alternative_tile_id(at, other)))
		var separation := source.get_tile_animation_separation(at)
		tiles.append({"at": [at.x, at.y], "size": [size.x, size.y], "versions": versions, "animation": {
			"frames": source.get_tile_animation_frames_count(at), "columns": source.get_tile_animation_columns(at),
			"separation": [separation.x, separation.y], "speed": source.get_tile_animation_speed(at),
			"mode": source.get_tile_animation_mode(at), "duration": source.get_tile_animation_frame_duration(at, 0)}})
	return {"region": _pair(source.texture_region_size), "margins": _pair(source.margins), "separation": _pair(source.separation),
		"grid": _pair(grid), "outside": source.has_tiles_outside_texture(), "tiles": tiles}

static func _tile(set: TileSet, source: TileSetAtlasSource, at: Vector2i, alternative: int) -> Dictionary:
	var data := source.get_tile_data(at, alternative)
	var bits := {}
	if data.terrain_set >= 0:
		for bit in NEIGHBORS.size():
			if data.is_valid_terrain_peering_bit(bit) and data.get_terrain_peering_bit(bit) >= 0:
				bits[str(bit)] = data.get_terrain_peering_bit(bit)
	var polygons := []
	for layer in set.get_physics_layers_count():
		var list := []
		for index in data.get_collision_polygons_count(layer):
			list.append({"points": _pairs(data.get_collision_polygon_points(layer, index)), "one_way": data.is_collision_polygon_one_way(layer, index)})
		polygons.append(list)
	var custom := []
	for layer in set.get_custom_data_layers_count():
		var value: Variant = data.get_custom_data_by_layer_id(layer)
		custom.append(value if value is String else var_to_str(value))
	return {"id": alternative, "terrain_set": data.terrain_set, "terrain": data.terrain, "bits": bits, "polygons": polygons, "custom_data": custom,
		"flip_h": data.flip_h, "flip_v": data.flip_v, "transpose": data.transpose, "texture_origin": _pair(data.texture_origin),
		"modulate": data.modulate.to_html(), "z_index": data.z_index, "y_sort_origin": data.y_sort_origin, "probability": data.probability}

static func _pair(value: Vector2i) -> Array:
	return [value.x, value.y]

static func _pairs(points: PackedVector2Array) -> Array:
	return Array(points).map(func(point: Vector2) -> Array: return [point.x, point.y])

## The places of the terrain bits a set uses, from the tile's center, in tiles.
static func _bits(set: TileSet, terrain_set: int) -> Array:
	var probe := TileSetAtlasSource.new()
	var copy := TileSet.new()
	copy.tile_shape = set.tile_shape
	copy.tile_offset_axis = set.tile_offset_axis
	copy.add_terrain_set()
	copy.set_terrain_set_mode(0, set.get_terrain_set_mode(terrain_set))
	copy.add_source(probe)
	probe.texture = PlaceholderTexture2D.new()
	(probe.texture as PlaceholderTexture2D).size = Vector2(16, 16)
	probe.create_tile(Vector2i.ZERO)
	var data := probe.get_tile_data(Vector2i.ZERO, 0)
	data.terrain_set = 0
	var found := []
	for bit in NEIGHBORS.size():
		if data.is_valid_terrain_peering_bit(bit):
			var place := _place(set, NEIGHBORS[bit])
			found.append([bit, place.x, place.y])
	return found

static func _place(set: TileSet, name: String) -> Vector2:
	var way := Vector2(int("right" in name) - int("left" in name), int("bottom" in name) - int("top" in name))
	var slanted := way.x != 0.0 and way.y != 0.0
	match set.tile_shape:
		TileSet.TILE_SHAPE_SQUARE:
			return way / 3.0
		TileSet.TILE_SHAPE_ISOMETRIC:
			return way * (0.18 if slanted else 0.34)
	# Six neighbours: sides and corners take turns every 30 degrees.
	if slanted:
		var flat := set.tile_offset_axis == TileSet.TILE_OFFSET_AXIS_VERTICAL
		way *= Vector2(0.87, 0.5) if name.ends_with("side") == flat else Vector2(0.5, 0.87)
	return way * 0.34

## The outline of a cell, from its center, in pixels.
static func outline(set: TileSet) -> PackedVector2Array:
	var corners := [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)]
	if set.tile_shape == TileSet.TILE_SHAPE_ISOMETRIC:
		corners = [Vector2(0, -1), Vector2(1, 0), Vector2(0, 1), Vector2(-1, 0)]
	elif set.tile_shape == TileSet.TILE_SHAPE_HEXAGON:
		corners = [Vector2(0, -1), Vector2(1, -0.5), Vector2(1, 0.5), Vector2(0, 1), Vector2(-1, 0.5), Vector2(-1, -0.5)]
		if set.tile_offset_axis == TileSet.TILE_OFFSET_AXIS_VERTICAL:
			corners = corners.map(func(corner: Vector2) -> Vector2: return Vector2(corner.y, corner.x))
	return PackedVector2Array(corners.map(func(corner: Vector2) -> Vector2: return corner * Vector2(set.tile_size) / 2.0))

## Makes one change on a copy of `set`. Answers `error`, or `steps` for the host.
## `id_of` names a source in the file that holds the TileSet, or "" outside of it.
static func change(set: TileSet, request: Dictionary, id_of: Callable) -> Dictionary:
	var copy := set.duplicate() as TileSet
	# A change of one source leaves the others as they are: a large atlas is slow to list.
	var only := int(request.source) if request.has("source") else -1
	var before := _stored(set)
	var olds := _sources(set, only)
	# Godot must read back the copy as the file has it, else a line could be lost.
	if _stored(copy) != before or _sources(copy, only) != olds:
		return {"error": "Ce TileSet ne se recopie pas à l’identique : il reste intact."}
	var added := {}
	var error := _apply(copy, request, added)
	if not error.is_empty():
		return {"error": error}
	var steps := []
	var after := _stored(copy)
	# A source that goes leaves with its section.
	for index in set.get_source_count():
		var id := set.get_source_id(index)
		if not copy.has_source(id):
			steps.append({"kind": "drop", "property": "sources/%d" % id})
	var changes := _changes(before, after)
	if not changes.is_empty():
		steps.append({"kind": "lines", "resource": id_of.call(set), "changes": changes, "order": _names(copy)})
	for index in copy.get_source_count():
		var id := copy.get_source_id(index)
		if set.has_source(id) and not olds.has(id):
			continue
		var source := copy.get_source(id)
		var old: Dictionary = olds.get(id, {})
		var new := _stored(source)
		if not set.has_source(id):
			steps.append({"kind": "new", "property": "sources/%d" % id, "class": source.get_class(), "order": _names(copy)})
		var files: Dictionary = added.get(id, {})
		for name: String in files:
			steps.append({"kind": "file", "resource": "" if not set.has_source(id) else id_of.call(set.get_source(id)), "new": not set.has_source(id),
				"property": name, "path": files[name], "order": _names(source)})
		changes = _changes(old, new)
		if not changes.is_empty():
			steps.append({"kind": "lines", "resource": "" if not set.has_source(id) else id_of.call(set.get_source(id)), "new": not set.has_source(id),
				"changes": changes, "order": _names(source)})
	return {"steps": steps}

static func _sources(set: TileSet, only: int) -> Dictionary:
	var found := {}
	for index in set.get_source_count():
		var id := set.get_source_id(index)
		if only < 0 or id == only:
			found[id] = _stored(set.get_source(id))
	return found

## The lines Godot writes for a resource, in its order. An object is itself.
static func _stored(resource: Resource) -> Dictionary:
	var lines := {}
	for info in resource.get_property_list():
		if int(info.usage) & PROPERTY_USAGE_STORAGE == 0:
			continue
		var name := str(info.name)
		if name in ["resource_local_to_scene", "script"] or name.begins_with("sources/"):
			continue
		var value: Variant = resource.get(name)
		if int(info.type) == TYPE_OBJECT:
			if value != null:
				lines[name] = value
			continue
		# The lines of a tile, 1:0/…, are listed only when they are stored.
		var fallback: Variant = null if ":" in name else ClassDB.class_get_property_default_value(resource.get_class(), name)
		if name == "resource_name":
			fallback = ""
		if fallback == null or typeof(fallback) != typeof(value) or fallback != value:
			lines[name] = var_to_str(value)
	return lines

## Every stored name, with the sources and the files, to place a new line.
static func _names(resource: Resource) -> Array:
	var names := []
	for info in resource.get_property_list():
		if int(info.usage) & PROPERTY_USAGE_STORAGE:
			names.append(str(info.name))
	return names

## `before` is null for a line the file leaves out, `after` for one that goes. A
## resource has no text here: `held` says a line held one, `from` where one was.
static func _changes(before: Dictionary, after: Dictionary) -> Array:
	var changes := []
	for name: String in before:
		var old: Variant = before[name]
		var new: Variant = after.get(name)
		if typeof(old) == typeof(new) and old == new:
			continue
		var entry := {"name": name, "before": old if old is String else null, "held": old is Object, "after": new if new is String else null, "from": ""}
		if new is Object:
			entry.from = _name_of(before, new)
		changes.append(entry)
	for name: String in after:
		if before.has(name):
			continue
		var new: Variant = after[name]
		var from := _name_of(before, new) if new is Object else ""
		# A file just added has its own step.
		if new is Object and from.is_empty():
			continue
		changes.append({"name": name, "before": null, "held": false, "after": new if new is String else null, "from": from})
	return changes

static func _name_of(lines: Dictionary, object: Object) -> String:
	for name: String in lines:
		if lines[name] is Object and lines[name] == object:
			return name
	return ""

static func _apply(set: TileSet, request: Dictionary, added: Dictionary) -> String:
	var op := str(request.get("op", ""))
	var value: Variant = request.get("value")
	var index := int(request.get("index", -1))
	var group := int(request.get("set", -1))
	match op:
		"set":
			return _set_on_set(set, str(request.get("property", "")), value)
		"layer_add":
			return _add_layer(set, str(request.get("layer", "")), group)
		"layer_remove":
			return _remove_layer(set, str(request.get("layer", "")), group, index)
		"source_add":
			var file := str(request.get("file", ""))
			var loaded := ResourceLoader.load(file) if ResourceLoader.exists(file) else null
			if loaded is PackedScene:
				return _add_scene(set, int(request.get("source", -1)), loaded, file, added)
			if not loaded is Texture2D:
				return "Choisissez une image ou une scène du projet."
			var atlas := TileSetAtlasSource.new()
			atlas.texture = loaded
			atlas.texture_region_size = set.tile_size
			var id := set.add_source(atlas)
			added[id] = {"texture": file}
			return _create_visible(atlas)
	var source_id := int(request.get("source", -1))
	if not set.has_source(source_id):
		return "Cette source n’est plus dans le TileSet."
	var source := set.get_source(source_id)
	if op == "source_remove":
		set.remove_source(source_id)
		return ""
	if op == "scene_remove" and source is TileSetScenesCollectionSource:
		if not source.has_scene_tile_id(index):
			return "Cette scène n’est plus dans la source."
		source.remove_scene_tile(index)
		return ""
	var atlas := source as TileSetAtlasSource
	if op == "source_set":
		var name := str(request.get("property", ""))
		if not name in SOURCE_PROPERTIES or not atlas and name != "resource_name":
			return "Ce réglage ne se modifie pas ici."
		var typed: Variant = _typed(value, source.get(name))
		if typed == null or name == "texture_region_size" and (typed.x < 1 or typed.y < 1) \
				or name in ["margins", "separation"] and (typed.x < 0 or typed.y < 0):
			return "Cette valeur ne convient pas."
		source.set(name, typed)
		return ""
	if not atlas:
		return "Cette source n’a pas de tuiles à modifier."
	match op:
		"tiles_visible":
			return _create_visible(atlas)
		"tiles_outside":
			atlas.clear_tiles_outside_texture()
			return ""
		"tile_create":
			return _create(atlas, _corner(request.get("from")), _corner(request.get("to")), bool(request.get("merged", false)))
	var tiles: Array = request.get("tiles", [])
	if tiles.is_empty():
		return "Choisissez d’abord une tuile."
	for tile: Array in tiles:
		if tile.size() < 3 or not atlas.has_tile(_corner(tile)) or not atlas.has_alternative_tile(_corner(tile), int(tile[2])):
			return "Cette tuile n’est plus dans la source."
	for tile: Array in tiles:
		var at := _corner(tile)
		var error := ""
		if op == "tile_remove":
			# A tile chosen with its versions goes once.
			if int(tile[2]) != 0 and atlas.has_tile(at):
				atlas.remove_alternative_tile(at, int(tile[2]))
			elif atlas.has_tile(at):
				atlas.remove_tile(at)
		elif op == "alternative_add":
			atlas.create_alternative_tile(at)
		elif op == "animation":
			error = _animate(atlas, at, str(request.get("property", "")), value)
		else:
			error = _change_tile(set, atlas.get_tile_data(at, int(tile[2])), op, request, tile)
		if not error.is_empty():
			return error
	return ""

static func _change_tile(set: TileSet, data: TileData, op: String, request: Dictionary, tile: Array) -> String:
	var value: Variant = request.get("value")
	var layer := int(request.get("index", -1))
	match op:
		"tile_set":
			var name := str(request.get("property", ""))
			var typed: Variant = _typed(value, data.get(name)) if name in TILE_PROPERTIES else null
			if typed == null or name == "probability" and typed < 0.0:
				return "Cette valeur ne convient pas."
			data.set(name, typed)
		"custom_data":
			if layer < 0 or layer >= set.get_custom_data_layers_count():
				return "Cette donnée n’est plus dans le TileSet."
			var type := set.get_custom_data_layer_type(layer)
			var typed: Variant = str(value)
			if not type in [TYPE_STRING, TYPE_NIL]:
				typed = str_to_var(str(value).strip_edges())
				if type == TYPE_FLOAT and typed is int:
					typed = float(typed)
				if typeof(typed) != type:
					return "Cette valeur n’est pas du type %s." % type_string(type)
			elif type == TYPE_NIL:
				typed = str_to_var(str(value).strip_edges())
			data.set_custom_data_by_layer_id(layer, typed)
		"polygons":
			if layer < 0 or layer >= set.get_physics_layers_count():
				return "Cette couche de collision n’est plus dans le TileSet."
			var polygons: Array = value if value is Array else []
			for polygon: Dictionary in polygons:
				if (polygon.points as Array).size() < 3:
					return "Un polygone de collision a au moins trois points."
			data.set_collision_polygons_count(layer, polygons.size())
			for index in polygons.size():
				var points := PackedVector2Array()
				for point: Array in polygons[index].points:
					points.append(Vector2(point[0], point[1]))
				data.set_collision_polygon_points(layer, index, points)
				data.set_collision_polygon_one_way(layer, index, bool(polygons[index].one_way))
		"terrain":
			return _paint_terrain(set, data, int(request.get("set", -1)), int(request.get("index", -1)), tile)
		_:
			return "Modification inconnue."
	return ""

## Gives a terrain to the center of a tile (bit -1) or to one of its bits.
static func _paint_terrain(set: TileSet, data: TileData, group: int, terrain: int, tile: Array) -> String:
	var bit := int(tile[3]) if tile.size() > 3 else -1
	if terrain < 0:
		if data.terrain_set < 0:
			return ""
		if bit < 0:
			# Without a center, the tile leaves its terrain set.
			data.terrain_set = -1
		elif data.is_valid_terrain_peering_bit(bit):
			data.set_terrain_peering_bit(bit, -1)
		return ""
	if group < 0 or group >= set.get_terrain_sets_count() or terrain >= set.get_terrains_count(group):
		return "Ce terrain n’est plus dans le TileSet."
	if data.terrain_set != group:
		data.terrain_set = group
	if bit < 0:
		data.terrain = terrain
	elif data.is_valid_terrain_peering_bit(bit):
		data.set_terrain_peering_bit(bit, terrain)
	return ""

static func _corner(value: Variant) -> Vector2i:
	return Vector2i(int(value[0]), int(value[1])) if value is Array and value.size() >= 2 else Vector2i(-1, -1)

## A value of the host with the type of the one it replaces, or null.
static func _typed(value: Variant, current: Variant) -> Variant:
	match typeof(current):
		TYPE_VECTOR2I:
			return Vector2i(int(value[0]), int(value[1])) if value is Array and value.size() == 2 else null
		TYPE_INT:
			return int(value) if value is float or value is int else null
		TYPE_FLOAT:
			return float(value) if value is float or value is int else null
		TYPE_BOOL:
			return value if value is bool else null
		TYPE_STRING, TYPE_STRING_NAME:
			return str(value)
		TYPE_COLOR:
			return Color.html(str(value)) if Color.html_is_valid(str(value)) else null
	return null

static func _set_on_set(set: TileSet, name: String, value: Variant) -> String:
	var parts := name.split("/")
	var known := name in SET_PROPERTIES or parts.size() > 1 and parts[-1] in ["collision_layer", "collision_mask", "mode", "name", "color", "type", "light_mask", "layers"]
	var typed: Variant = _typed(value, set.get(name)) if known else null
	if typed == null or name == "tile_size" and (typed.x < 1 or typed.y < 1):
		return "Cette valeur ne convient pas."
	set.set(name, typed)
	return ""

static func _add_layer(set: TileSet, layer: String, group: int) -> String:
	match layer:
		"physics": set.add_physics_layer()
		"occlusion": set.add_occlusion_layer()
		"navigation": set.add_navigation_layer()
		"custom_data":
			set.add_custom_data_layer()
			var last := set.get_custom_data_layers_count() - 1
			set.set_custom_data_layer_name(last, "donnee_%d" % (last + 1))
			set.set_custom_data_layer_type(last, TYPE_STRING)
		"terrain_set":
			set.add_terrain_set()
			set.add_terrain(set.get_terrain_sets_count() - 1)
			_name_terrain(set, set.get_terrain_sets_count() - 1)
		"terrain":
			if group < 0 or group >= set.get_terrain_sets_count():
				return "Ce groupe de terrains n’est plus dans le TileSet."
			set.add_terrain(group)
			_name_terrain(set, group)
		_: return "Couche inconnue."
	return ""

static func _name_terrain(set: TileSet, group: int) -> void:
	var last := set.get_terrains_count(group) - 1
	set.set_terrain_name(group, last, "Terrain %d" % (last + 1))

static func _remove_layer(set: TileSet, layer: String, group: int, index: int) -> String:
	var counts := {"physics": set.get_physics_layers_count(), "occlusion": set.get_occlusion_layers_count(), "navigation": set.get_navigation_layers_count(),
		"custom_data": set.get_custom_data_layers_count(), "terrain_set": set.get_terrain_sets_count(),
		"terrain": set.get_terrains_count(group) if group >= 0 and group < set.get_terrain_sets_count() else 0}
	if index < 0 or index >= int(counts.get(layer, 0)):
		return "Cette couche n’est plus dans le TileSet."
	match layer:
		"physics": set.remove_physics_layer(index)
		"occlusion": set.remove_occlusion_layer(index)
		"navigation": set.remove_navigation_layer(index)
		"custom_data": set.remove_custom_data_layer(index)
		"terrain_set": set.remove_terrain_set(index)
		"terrain": set.remove_terrain(group, index)
	return ""

static func _add_scene(set: TileSet, source_id: int, scene: PackedScene, file: String, added: Dictionary) -> String:
	var source := set.get_source(source_id) as TileSetScenesCollectionSource if set.has_source(source_id) else null
	if not source:
		source = TileSetScenesCollectionSource.new()
		source_id = set.add_source(source)
	var id := source.create_scene_tile(scene)
	added[source_id] = {"scenes/%d/scene" % id: file}
	return ""

## A tile for each cell of the image that shows something, as in Godot.
static func _create_visible(atlas: TileSetAtlasSource) -> String:
	var image := atlas.texture.get_image() if atlas.texture else null
	if not image or image.is_empty():
		return "Cette source n’a pas d’image."
	image = image.duplicate()
	if image.is_compressed():
		image.decompress()
	var grid := atlas.get_atlas_grid_size()
	if grid.x * grid.y > LIMIT:
		return "Cette image donnerait trop de tuiles (%d au plus)." % LIMIT
	for y in grid.y:
		for x in grid.x:
			var at := Vector2i(x, y)
			if atlas.get_tile_at_coords(at) == NOWHERE:
				var region := Rect2i(atlas.margins + at * (atlas.texture_region_size + atlas.separation), atlas.texture_region_size)
				if not image.get_region(region).is_invisible():
					atlas.create_tile(at)
	return ""

## One tile for each free cell between two of them, or a single large one.
static func _create(atlas: TileSetAtlasSource, from: Vector2i, to: Vector2i, merged: bool) -> String:
	var low := from.min(to)
	var size := from.max(to) - low + Vector2i.ONE
	if merged:
		if not atlas.has_room_for_tile(low, size, 1, Vector2i.ZERO, 1):
			return "Une grande tuile demande des cellules libres."
		atlas.create_tile(low, size)
		return ""
	if low.x < 0 or low.y < 0 or size.x * size.y > LIMIT:
		return "Ces cellules sont hors de l’image."
	var made := false
	for x in size.x:
		for y in size.y:
			var at := low + Vector2i(x, y)
			if atlas.has_room_for_tile(at, Vector2i.ONE, 1, Vector2i.ZERO, 1):
				atlas.create_tile(at)
				made = true
	return "" if made else "Il n’y a pas de cellule libre ici."

static func _animate(atlas: TileSetAtlasSource, at: Vector2i, name: String, value: Variant) -> String:
	var size := atlas.get_tile_size_in_atlas(at)
	var columns := atlas.get_tile_animation_columns(at)
	var separation := atlas.get_tile_animation_separation(at)
	var frames := atlas.get_tile_animation_frames_count(at)
	var number := float(value) if value is float or value is int else -1.0
	match name:
		"speed":
			if number <= 0.0:
				return "Cette valeur ne convient pas."
			atlas.set_tile_animation_speed(at, number)
			return ""
		"mode":
			atlas.set_tile_animation_mode(at, clampi(int(number), 0, 1))
			return ""
		"duration":
			if number <= 0.0:
				return "Cette valeur ne convient pas."
			for frame in frames:
				atlas.set_tile_animation_frame_duration(at, frame, number)
			return ""
		"columns": columns = int(number)
		"frames": frames = int(number)
		"separation":
			var typed: Variant = _typed(value, separation)
			if typed == null:
				return "Cette valeur ne convient pas."
			separation = typed
		_: return "Ce réglage ne se modifie pas ici."
	if columns < 0 or frames < 1 or separation.x < 0 or separation.y < 0:
		return "Cette valeur ne convient pas."
	if not atlas.has_room_for_tile(at, size, columns, separation, frames, at):
		return "L’animation n’a pas la place : ses images sortent de l’atlas ou recouvrent une autre tuile."
	# The frames go last when they grow, first when they shrink: Godot checks the room each time.
	if frames < atlas.get_tile_animation_frames_count(at):
		atlas.set_tile_animation_frames_count(at, frames)
	atlas.set_tile_animation_columns(at, columns)
	atlas.set_tile_animation_separation(at, separation)
	atlas.set_tile_animation_frames_count(at, frames)
	return ""
