extends RefCounted
## Lists and edits the audio buses from the text of their layout file, which
## the host sends. Every edit goes through Godot's AudioServer, as in its own
## editor: the sounds of the preview follow it, and Godot writes the file.

const PREFIX := "audio:"
## In the preview's own copy of the project.
const SCRATCH := "res://.godot/workbench_bus_layout.tres"
const MASTER := &"Master"
## The peak of a channel that plays nothing, and how fast a meter falls, as in Godot's editor.
const SILENT := -200.0
const FALL := 60.0
const METER := 126.0
const HOLD := 1.5
const MISSING := {"error": "Ce bus ou cet effet n’existe plus."}

## engine.gd, which knows how the inspector shows and reads values.
var engine: Node
## The panel is open: the meters move.
var watched := false
## For each side of each channel of each bus: its peak, the mark that stays, and how long.
var meters := {}
var told := []
var ticked := 0
var tone: AudioStreamPlayer

func _init(owner: Node) -> void:
	engine = owner

func _load(text: String) -> String:
	var layout := AudioBusLayout.new()
	if not text.is_empty():
		var file := FileAccess.open(SCRATCH, FileAccess.WRITE)
		if not file:
			return "L’aperçu ne peut pas préparer les bus audio."
		file.store_string(text)
		file.close()
		layout = ResourceLoader.load(SCRATCH, "AudioBusLayout", ResourceLoader.CACHE_MODE_IGNORE) as AudioBusLayout
	if not layout:
		return "Godot ne peut pas lire la disposition des bus audio. Vérifiez le fichier."
	AudioServer.set_bus_layout(layout)
	return ""

## The file as Godot writes it, with the identifier it had.
func _text(before: String) -> String:
	if ResourceSaver.save(AudioServer.generate_bus_layout(), SCRATCH) != OK:
		return ""
	var text := FileAccess.get_file_as_string(SCRATCH)
	var head := before.get_slice("\n", 0)
	if " uid=\"" in head:
		var uid := head.get_slice(" uid=\"", 1).get_slice("\"", 0)
		text = text.replace(text.get_slice("\n", 0), "[gd_resource type=\"AudioBusLayout\" format=3 uid=\"%s\"]" % uid)
	return text

func _bus(index: int) -> Dictionary:
	var effects := []
	for effect in AudioServer.get_bus_effect_count(index):
		var resource := AudioServer.get_bus_effect(index, effect)
		var type := resource.get_class().trim_prefix("AudioEffect")
		effects.append({"name": resource.resource_name if not resource.resource_name.is_empty() else type, "class": type,
			"enabled": AudioServer.is_bus_effect_enabled(index, effect)})
	return {"name": AudioServer.get_bus_name(index), "volume": AudioServer.get_bus_volume_db(index), "solo": AudioServer.is_bus_solo(index),
		"mute": AudioServer.is_bus_mute(index), "bypass": AudioServer.is_bus_bypassing_effects(index),
		"send": str(AudioServer.get_bus_send(index)), "effects": effects}

func _classes() -> Array:
	var classes := Array(ClassDB.get_inheriters_from_class("AudioEffect")).filter(func(type: String) -> bool:
		return ClassDB.can_instantiate(type) and not type in ["AudioEffectEQ", "AudioEffectFilter", "AudioEffectLimiter"]).map(func(type: String) -> String:
		return type.trim_prefix("AudioEffect"))
	classes.sort()
	return classes

func _effect(at: Variant) -> AudioEffect:
	if not at is Array or at.size() != 2 or int(at[0]) >= AudioServer.bus_count or int(at[1]) >= AudioServer.get_bus_effect_count(int(at[0])):
		return null
	return AudioServer.get_bus_effect(int(at[0]), int(at[1]))

## The settings of an effect, as Godot's inspector lists them.
func _infos(effect: AudioEffect) -> Array:
	return effect.get_property_list().filter(func(info: Dictionary) -> bool:
		return int(info.usage) & PROPERTY_USAGE_EDITOR and not str(info.name).begins_with("resource_") and info.name != "script")

func _properties(effect: AudioEffect) -> Array:
	var properties := []
	for info: Dictionary in _infos(effect):
		var name := str(info.name)
		var value: Variant = effect.get(name)
		var entry: Dictionary = engine._inspector_entry(info, value, true, "", "", PREFIX, [])
		if name == "sidechain":
			# Godot offers the names of the buses.
			entry.merge({"kind": "string", "value": str(value), "editable": true}, true)
		var parts := name.split("/")
		entry.label = engine.project_settings._title(parts[-1])
		entry.group = engine.project_settings._title(parts[0]) if parts.size() > 1 else ""
		var default: Variant = _default(effect, name)
		if default != null and not engine._same_value(value, default):
			entry.revert = {"default": true}
		properties.append(entry)
	return properties

func _default(effect: AudioEffect, name: String) -> Variant:
	return ClassDB.class_get_property_default_value(effect.get_class(), name)

func _free_name(wanted: String, index: int) -> String:
	var name := wanted
	var count := 1
	while AudioServer.get_bus_index(name) >= 0 and AudioServer.get_bus_index(name) != index:
		count += 1
		name = "%s %d" % [wanted, count]
	return name

## Applies one gesture to the server. The error to show, or nothing.
func _apply(payload: Dictionary) -> Dictionary:
	var bus := int(payload.get("bus", 0))
	var op := str(payload.op)
	if bus < 0 or bus >= AudioServer.bus_count:
		return MISSING
	match op:
		"new":
			pass
		"add":
			var index := AudioServer.bus_count
			AudioServer.add_bus()
			AudioServer.set_bus_send(index, MASTER)
		"remove", "move", "rename", "send" when bus == 0:
			return {"error": "Godot garde toujours le bus Master en premier."}
		"remove":
			AudioServer.remove_bus(bus)
		"move":
			var to := clampi(int(payload.to), 1, AudioServer.bus_count - 1)
			if to == bus:
				return {}
			AudioServer.move_bus(bus, to if to < bus else to + 1)
		"duplicate":
			AudioServer.add_bus(bus + 1)
			AudioServer.set_bus_name(bus + 1, _free_name(AudioServer.get_bus_name(bus) + " Copy", bus + 1))
			AudioServer.set_bus_volume_db(bus + 1, AudioServer.get_bus_volume_db(bus))
			AudioServer.set_bus_solo(bus + 1, AudioServer.is_bus_solo(bus))
			AudioServer.set_bus_mute(bus + 1, AudioServer.is_bus_mute(bus))
			AudioServer.set_bus_bypass_effects(bus + 1, AudioServer.is_bus_bypassing_effects(bus))
			AudioServer.set_bus_send(bus + 1, AudioServer.get_bus_send(bus) if bus > 0 else MASTER)
			for effect in AudioServer.get_bus_effect_count(bus):
				AudioServer.add_bus_effect(bus + 1, AudioServer.get_bus_effect(bus, effect).duplicate())
				AudioServer.set_bus_effect_enabled(bus + 1, effect, AudioServer.is_bus_effect_enabled(bus, effect))
		"rename":
			var before := AudioServer.get_bus_name(bus)
			var name := str(payload.value).strip_edges()
			if name.is_empty():
				return {"error": "Entrez un nom pour ce bus."}
			name = _free_name(name, bus)
			AudioServer.set_bus_name(bus, name)
			# The buses that send to it follow, as in Godot's editor.
			for index in AudioServer.bus_count:
				if AudioServer.get_bus_send(index) == before:
					AudioServer.set_bus_send(index, name)
		"volume":
			AudioServer.set_bus_volume_db(bus, float(payload.value))
		"solo":
			AudioServer.set_bus_solo(bus, bool(payload.value))
		"mute":
			AudioServer.set_bus_mute(bus, bool(payload.value))
		"bypass":
			AudioServer.set_bus_bypass_effects(bus, bool(payload.value))
		"send":
			AudioServer.set_bus_send(bus, str(payload.value))
		"effect_add":
			var type := "AudioEffect" + str(payload.value)
			if not str(payload.value) in _classes():
				return {"error": "Godot n’a pas cet effet."}
			var effect: AudioEffect = ClassDB.instantiate(type)
			effect.resource_name = str(payload.value)
			AudioServer.add_bus_effect(bus, effect)
		"effect_remove", "effect_move", "effect_enabled", "effect_property":
			var at := int(payload.get("effect", -1))
			if at < 0 or at >= AudioServer.get_bus_effect_count(bus):
				return MISSING
			if op == "effect_remove":
				AudioServer.remove_bus_effect(bus, at)
			elif op == "effect_enabled":
				AudioServer.set_bus_effect_enabled(bus, at, bool(payload.value))
			elif op == "effect_move":
				var target := int(payload.to_bus)
				if target < 0 or target >= AudioServer.bus_count:
					return MISSING
				var moved := AudioServer.get_bus_effect(bus, at)
				var enabled := AudioServer.is_bus_effect_enabled(bus, at)
				AudioServer.remove_bus_effect(bus, at)
				var to := clampi(int(payload.to), 0, AudioServer.get_bus_effect_count(target))
				AudioServer.add_bus_effect(target, moved, to)
				AudioServer.set_bus_effect_enabled(target, to, enabled)
			else:
				return _set_property(AudioServer.get_bus_effect(bus, at), str(payload.property).trim_prefix(PREFIX), payload.get("value"))
		_:
			return {"error": "Ce geste n’existe pas."}
	return {}

func _set_property(effect: AudioEffect, name: String, raw: Variant) -> Dictionary:
	for info: Dictionary in _infos(effect):
		if info.name != name:
			continue
		var value: Variant = _default(effect, name) if engine._wants_default(raw) else \
			StringName(str(raw)) if int(info.type) == TYPE_STRING_NAME else engine._field_value(int(info.type), raw, null)
		if value == null:
			return {"error": "Valeur invalide pour ce réglage."}
		effect.set(name, value)
		return {}
	return {"error": "Cet effet n’a pas ce réglage."}

## The buses of the file, after one gesture when `op` names it. `text` comes
## back with the file to write.
func answer(payload: Variant) -> Dictionary:
	var before := str(payload.get("text", "")) if payload is Dictionary else ""
	var error := _load(before)
	if not error.is_empty():
		return {"error": error}
	var reply := {}
	if payload.has("op"):
		reply = _apply(payload)
		if reply.has("error"):
			# What a refused gesture did in part goes.
			_load(before)
			return reply
		reply.text = _text(before)
		if reply.text.is_empty():
			return {"error": "Godot n’a pas pu écrire la disposition des bus audio."}
	reply.buses = range(AudioServer.bus_count).map(_bus)
	reply.classes = _classes()
	var chosen: AudioEffect = _effect(payload.get("chosen"))
	if chosen:
		reply.properties = _properties(chosen)
	return reply

## The volume under the pointer, heard before the file has it.
func hear(payload: Variant) -> void:
	if payload is Dictionary and int(payload.bus) < AudioServer.bus_count:
		AudioServer.set_bus_volume_db(int(payload.bus), float(payload.value))

func watch(on: bool) -> void:
	watched = on
	meters.clear()
	told = []
	ticked = Time.get_ticks_msec()

## Where a volume is on the meters, from 0 to 1 (`_scaled_db_to_normalized_volume`).
static func _height(volume: float) -> float:
	if volume > -2.88:
		return (volume + 16.2) / 22.22
	if volume < -38.602:
		return (volume + 80.0) / 830.72
	return 1.0 - pow(absf(volume) / 45.0, 1.0 / 3.0)

func _meter(key: Vector3i, peak: float, delta: float) -> Array:
	var meter: Dictionary = meters.get_or_add(key, {"peak": -100.0, "mark": 0.0, "wait": 0.0})
	meter.peak = maxf(peak, meter.peak - FALL * delta)
	var height := clampf(_height(meter.peak), 0.0, 1.0)
	if height >= meter.mark:
		meter.mark = height
		meter.wait = HOLD
	else:
		meter.wait -= delta
		if meter.wait <= 0.0:
			meter.mark = maxf(height, meter.mark - FALL / METER * delta)
	return [snappedf(height, 0.001), snappedf(meter.mark, 0.001)]

## The levels to show, as Godot's editor draws them: for each channel of each
## bus, whether it plays, then the height and the mark of each side. Nothing
## when they did not move.
func levels() -> Variant:
	if not watched:
		return null
	var now := Time.get_ticks_msec()
	var delta := (now - ticked) / 1000.0
	ticked = now
	var shown := []
	for bus in AudioServer.bus_count:
		var channels := []
		for channel in AudioServer.get_bus_channels(bus):
			var left := AudioServer.get_bus_peak_volume_left_db(bus, channel)
			var right := AudioServer.get_bus_peak_volume_right_db(bus, channel)
			channels.append({"active": left > SILENT or right > SILENT,
				"left": _meter(Vector3i(bus, channel, 0), left, delta), "right": _meter(Vector3i(bus, channel, 1), right, delta)})
		shown.append(channels)
	if shown == told:
		return null
	told = shown
	return shown

## A tone on a bus, for the tests, with Master down so that nobody hears it.
func probe(bus: String) -> void:
	if tone:
		tone.queue_free()
		tone = null
	if bus.is_empty():
		return
	var wave := AudioStreamWAV.new()
	var data := PackedByteArray()
	for sample in 100:
		data.append(90 if sample < 50 else 166)
	wave.data = data
	wave.loop_mode = AudioStreamWAV.LOOP_FORWARD
	wave.loop_end = 100
	AudioServer.set_bus_volume_db(0, -80.0)
	tone = AudioStreamPlayer.new()
	tone.stream = wave
	tone.bus = bus
	engine.add_child(tone)
	tone.play()
