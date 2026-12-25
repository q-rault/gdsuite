extends SceneTree
## Opens the buses the audio test left, as a game does, and saves them again.

const FILE := "res://default_bus_layout.tres"

func _init() -> void:
	var names := range(AudioServer.bus_count).map(func(index: int) -> String: return AudioServer.get_bus_name(index))
	# Ambiance now comes before the bus it sends to, as when Godot's editor moves it.
	var effects := range(AudioServer.get_bus_effect_count(2)).map(func(index: int) -> String: return AudioServer.get_bus_effect(2, index).get_class())
	var as_expected: bool = names == ["Master", "Ambiance", "Music"] and effects == ["AudioEffectReverb", "AudioEffectAmplify"] \
		and is_equal_approx(AudioServer.get_bus_volume_db(2), -6.0) and AudioServer.is_bus_mute(2) and not AudioServer.is_bus_effect_enabled(2, 0) \
		and is_equal_approx((AudioServer.get_bus_effect(2, 1) as AudioEffectAmplify).volume_db, 3.0) and AudioServer.get_bus_send(1) == &"Music"
	ResourceSaver.save(AudioServer.generate_bus_layout(), "user://again.tres")
	var lines := func(path: String) -> PackedStringArray: return FileAccess.get_file_as_string(path).split("\n").slice(1)
	if as_expected and lines.call(FILE) == lines.call("user://again.tres"):
		print("AUDIO GODOT PASS the game has these buses, and Godot writes the same file")
	else:
		print("AUDIO GODOT FAIL ", names, effects, "\n", FileAccess.get_file_as_string(FILE), "\n---\n", FileAccess.get_file_as_string("user://again.tres"))
	quit()
