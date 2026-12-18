@tool
## Godot's own marks of its GDScript warnings in the code: its tint of the
## line, and from Godot 4.8 its underline. Hidden while "Compile problems in
## the code" underlines the same warnings, by making those colours
## transparent in Editor Settings: Godot still finds the warnings and lists
## them under the code, and the project's warning settings are untouched.
## Shown again, the colours you had come back.

## The Editor Settings that draw Godot's warnings in the code.
const COLOR_SETTINGS := [
	"text_editor/theme/highlighting/warning_color",
	"text_editor/theme/highlighting/warning_underline_color",
]
## Where the colours are kept while hidden.
const KEPT := "gdsuite/code/godot_warning_colors"


## Hides Godot's marks of its warnings, or shows again those this hid.
static func follow(hide: bool) -> void:
	if hide and shown():
		set_shown(false)
	elif not hide and EditorInterface.get_editor_settings().has_setting(KEPT):
		set_shown(true)


static func shown() -> bool:
	var settings := EditorInterface.get_editor_settings()
	for key: String in COLOR_SETTINGS:
		if settings.has_setting(key) and (settings.get_setting(key) as Color).a > 0.0:
			return true
	return false


static func set_shown(on: bool) -> void:
	var settings := EditorInterface.get_editor_settings()
	if on:
		var kept: Variant = settings.get_setting(KEPT) if settings.has_setting(KEPT) else {}
		for key: String in COLOR_SETTINGS:
			if not settings.has_setting(key):
				continue
			var color: Color = settings.get_setting(key)
			if kept is Dictionary and kept.has(key):
				color = kept[key]
			elif color.a == 0.0:
				color.a = 1.0
			settings.set_setting(key, color)
		if settings.has_setting(KEPT):
			settings.erase(KEPT)
		return
	var kept := {}
	for key: String in COLOR_SETTINGS:
		if not settings.has_setting(key):
			continue
		var color: Color = settings.get_setting(key)
		kept[key] = color
		color.a = 0.0
		settings.set_setting(key, color)
	settings.set_setting(KEPT, kept)
