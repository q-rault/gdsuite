@tool
extends EditorPlugin
## Asks Godot about its export presets, which only its editor knows, during an
## export of the preset. EXPORT_PROBE says what it does:
## `options` writes res://<platform>.json, every option and the ones that show in a few cases;
## `save` makes Godot write export_presets.cfg again.

const CASES := [{}, {"codesign/enable": true}, {"application/modify_resources": true}, {"ssh_remote_deploy/enabled": true},
	{"codesign/codesign": 0}, {"codesign/codesign": 1}, {"codesign/codesign": 2}, {"codesign/codesign": 3},
	{"notarization/notarization": 1}, {"notarization/notarization": 2}, {"export/distribution_type": 0}, {"export/distribution_type": 2},
	{"codesign/entitlements/app_sandbox/enabled": true}, {"codesign/entitlements/custom_file": "res://a.entitlements"},
	{"variant/thread_support": true}, {"gradle_build/use_gradle_build": true}]

class Probe extends EditorExportPlugin:
	func _get_name() -> String:
		return "Probe"

	func _export_begin(_features: PackedStringArray, _debug: bool, _path: String, _flags: int) -> void:
		var preset := get_export_preset()
		if OS.get_environment("EXPORT_PROBE") == "options":
			_options(preset)
		else:
			_save()

	func _save() -> void:
		for timer: Timer in EditorInterface.get_base_control().get_tree().root.find_children("*", "Timer", true, false):
			if timer.get_parent().get_class() == "EditorExport":
				timer.timeout.emit()

	func _shown(preset: EditorExportPreset, advanced: bool) -> Array:
		EditorInterface.get_editor_settings().set_setting("_export_preset_advanced_mode", advanced)
		return preset.get_property_list().filter(func(info: Dictionary) -> bool: return "/" in info.name and info.usage & PROPERTY_USAGE_STORAGE)

	func _options(preset: EditorExportPreset) -> void:
		_save()
		var defaults := ConfigFile.new()
		defaults.load("res://export_presets.cfg")
		var section := ""
		for each in defaults.get_sections():
			if defaults.get_value(each, "platform", "") == OS.get_environment("EXPORT_PLATFORM"):
				section = each + ".options"
		var infos := {}
		var basic := {}
		var cases := []
		for changes: Dictionary in CASES:
			if changes.keys().any(func(name: String) -> bool: return not infos.has(name)) and not changes.is_empty():
				continue
			var before := {}
			for name: String in changes:
				before[name] = preset.get(name)
				preset.set(name, changes[name])
			var all := _shown(preset, true)
			for info: Dictionary in all:
				infos[info.name] = info
			var few := _shown(preset, false)
			for info: Dictionary in few:
				basic[info.name] = true
			var names := func(list: Array) -> Array: return list.map(func(info: Dictionary) -> String: return info.name)
			cases.append({"values": changes, "advanced": names.call(all), "basic": names.call(few)})
			for name: String in before:
				preset.set(name, before[name])
		var rows := []
		var order := Array(defaults.get_section_keys(section))
		var secret := infos.keys().filter(func(name: String) -> bool: return not name in order)
		for name: String in order + secret:
			# An option that never shows here, for .NET or another system, is written all the same.
			var info: Dictionary = infos.get(name, {"type": typeof(preset.get(name)), "hint": 0, "hint_string": "", "usage": 0})
			var flags := (1 if name in secret else 0) | (2 if not basic.has(name) else 0) | (4 if not infos.has(name) else 0)
			rows.append([name, info.type, info.hint, info.hint_string, var_to_str(preset.get(name)), flags])
		var file := FileAccess.open("res://%s.json" % OS.get_environment("EXPORT_PLATFORM"), FileAccess.WRITE)
		file.store_string(JSON.stringify({"options": rows, "cases": cases}))

var probe := Probe.new()

func _enter_tree() -> void:
	add_export_plugin(probe)

func _exit_tree() -> void:
	remove_export_plugin(probe)
