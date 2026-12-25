extends RefCounted
## The keys of an animation that call a method or play a sound: what they hold,
## how they are written, and the sounds heard while the preview plays.

const PLAYERS := ["AudioStreamPlayer", "AudioStreamPlayer2D", "AudioStreamPlayer3D"]
## Without news of the playhead for this long, in milliseconds, sounds stop.
const SILENCE := 200
const HOLDER := "@workbench-resource:%d@"

## The sound of each audio track, by its number, and where the playhead was.
var playing := {}
var last := -1.0
var told := 0
var clip := ""
var heard := 0
var muted := false

static func plays(node: Node) -> bool:
	return PLAYERS.any(func(type: String) -> bool: return node.is_class(type))

## `value` as a scene file writes it. An embedded resource takes the id that
## `id_of` gives; a file stands as ExtResource("res://…") and joins `files`, for
## the host to put its id. Answers "" for a resource that is in neither.
static func text(value: Variant, id_of: Callable, files: Dictionary) -> String:
	var held := []
	var written := var_to_str(_without_resources(value, held))
	for index in held.size():
		var resource: Resource = held[index]
		var id := str(id_of.call(resource))
		var reference := ""
		if not id.is_empty():
			reference = "SubResource(\"%s\")" % id
		elif resource.resource_path.begins_with("res://") and not "::" in resource.resource_path:
			reference = "ExtResource(\"%s\")" % resource.resource_path
			files[resource.resource_path] = resource
		else:
			return ""
		written = written.replace("\"%s\"" % (HOLDER % index), reference)
	return written

static func _without_resources(value: Variant, held: Array) -> Variant:
	if value is Resource:
		held.append(value)
		return HOLDER % (held.size() - 1)
	if value is Dictionary and _holds_resource(value):
		var copy := {}
		for key: Variant in value:
			copy[_without_resources(key, held)] = _without_resources(value[key], held)
		return copy
	if value is Array and _holds_resource(value):
		return Array((value as Array).map(func(item: Variant) -> Variant: return _without_resources(item, held)))
	return value

static func _holds_resource(value: Variant) -> bool:
	if value is Dictionary:
		return _holds_resource((value as Dictionary).values()) or _holds_resource((value as Dictionary).keys())
	return value is Resource or (value is Array and (value as Array).any(_holds_resource))

## The methods an animation can call on a node: those of its script, then
## Godot's, from its class to the most general one.
static func methods(node: Node, script: Script) -> Array:
	var virtual := {}
	var native := []
	for info in node.get_method_list():
		if int(info.flags) & METHOD_FLAG_VIRTUAL:
			virtual[str(info.name)] = true
		elif not str(info.name).begins_with("_"):
			native.append(info)
	var found := []
	var seen := {}
	for info: Dictionary in (script.get_script_method_list() if script else []) + native:
		var name := str(info.name)
		if seen.has(name) or virtual.has(name) or name.begins_with("@"):
			continue
		seen[name] = true
		var types := (info.args as Array).map(func(argument: Dictionary) -> String:
			var type := type_string(int(argument.type)) if int(argument.type) != TYPE_NIL else "Variant"
			return "%s: %s" % [argument.name, str(argument.class_name) if not str(argument.class_name).is_empty() else type])
		found.append({"name": name, "signature": "%s(%s)" % [name, ", ".join(types)]})
	return found

static func method_info(node: Node, script: Script, name: String) -> Dictionary:
	for info: Dictionary in (script.get_script_method_list() if script else []) + (node.get_method_list() if node else []):
		if str(info.name) == name:
			return info
	return {}

## The arguments of a new key, as Godot gives them: the method's own defaults,
## else the empty value of each type.
static func first_arguments(info: Dictionary) -> Array:
	var arguments := []
	var defaults: Array = info.default_args
	for index in info.args.size():
		var given: int = index - (info.args.size() - defaults.size())
		var type := int(info.args[index].type)
		arguments.append(defaults[given] if given >= 0 else null if type in [TYPE_NIL, TYPE_OBJECT] else type_convert(null, type))
	return arguments

## The arguments as they are typed: 1.5, "hop", Vector2(1, 2).
static func arguments_text(arguments: Array) -> String:
	return ", ".join(arguments.map(func(value: Variant) -> String:
		return "\"%s\"" % str(value).c_escape().replace("\\'", "'") if value is String else var_to_str(value).replace("\n", " ")))

## What is wrong with typed arguments, or "". `into` receives them.
static func read_arguments(typed: String, info: Dictionary, into: Array) -> String:
	var value: Variant = str_to_var("[%s]" % typed)
	if not value is Array:
		return "Ces arguments ne se lisent pas. Exemple : 1.5, \"saut\", Vector2(1, 2)"
	if not info.is_empty() and not int(info.flags) & METHOD_FLAG_VARARG:
		var most: int = info.args.size()
		var least: int = most - info.default_args.size()
		if value.size() < least or value.size() > most:
			return "%s attend %s, pas %d." % [info.name, "%d argument%s" % [most, "s" if most > 1 else ""] if least == most \
				else "de %d à %d arguments" % [least, most], value.size()]
	into.assign(value)
	return ""

## How long a key of an audio track is heard, in seconds.
static func heard_for(animation: Animation, track: int, key: int) -> float:
	var stream := animation.audio_track_get_key_stream(track, key) as AudioStream
	var length: float = stream.get_length() if stream else 0.0
	var start := animation.track_get_key_time(track, key)
	# A sound without an end, such as a generated one, goes on until the next key.
	var left: float = animation.length - start if length <= 0.0 else \
		length - animation.audio_track_get_key_start_offset(track, key) - animation.audio_track_get_key_end_offset(track, key)
	if key + 1 < animation.track_get_key_count(track):
		left = minf(left, animation.track_get_key_time(track, key + 1) - start)
	return maxf(0.0, left)

## Plays the sounds at the playhead, on players of its own: those of the scene stay as they are.
func hear(animation: Animation, name: String, root: Node, time: float, stage: Node) -> void:
	var jumped := name != clip or last < 0.0 or time < last
	if jumped:
		stop()
	clip = name
	for track in animation.get_track_count():
		if animation.track_get_type(track) != Animation.TYPE_AUDIO or not animation.track_is_enabled(track):
			continue
		var key := animation.track_find_key(track, time, Animation.FIND_MODE_NEAREST)
		# The last key at or before the playhead.
		while key >= 0 and animation.track_get_key_time(track, key) > time:
			key -= 1
		if key < 0:
			continue
		var from := time - animation.track_get_key_time(track, key)
		var sound: Dictionary = playing.get(track, {})
		if from >= heard_for(animation, track, key):
			if not sound.is_empty():
				sound.player.stop()
			continue
		if sound.get("key", -1) == key:
			continue
		var player: AudioStreamPlayer = sound.player if not sound.is_empty() else AudioStreamPlayer.new()
		if sound.is_empty():
			stage.add_child(player)
		var node := root.get_node_or_null(NodePath(animation.track_get_path(track).get_concatenated_names())) if root else null
		if node and plays(node):
			player.volume_db = node.volume_db
			player.pitch_scale = node.pitch_scale
		if muted:
			player.volume_db = -80.0
		player.stream = animation.audio_track_get_key_stream(track, key)
		if player.stream:
			player.play(animation.audio_track_get_key_start_offset(track, key) + from)
			heard += 1
		playing[track] = {"player": player, "key": key}
	last = time
	told = Time.get_ticks_msec()

## The preview paused, stopped, or its host left: silence.
func settle() -> void:
	if last >= 0.0 and Time.get_ticks_msec() - told > SILENCE:
		stop()

func stop() -> void:
	for sound: Dictionary in playing.values():
		sound.player.queue_free()
	playing.clear()
	last = -1.0
