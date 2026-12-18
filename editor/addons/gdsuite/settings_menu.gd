@tool
extends MenuButton
## The ⚙ of a dock's toolbar, the same in the Problems and Tests docks: the
## settings under a title each, then the dock's own items, then gdsuite.toml
## and a way to report a problem.

## A setting was turned on or off.
signal setting_toggled(key: String)
signal open_config_requested

const Settings = preload("settings.gd")
const Ui = preload("ui.gd")

const ID_CONFIG := 1000
const ID_REPORT := 1001
const ID_UPDATES := 1003
## A new issue on the Problem form, with the versions already filled in.
const NEW_ISSUE := "https://github.com/q-rault/gdsuite/issues/new?template=bug.yml"

## What "Check for Updates…" does, set by the plugin: the same in both docks.
static var check_for_updates := Callable()

## [[title, [setting, ...]], ...]
var _sections: Array
## Adds the dock's own items to the menu, after its settings.
var _extra: Callable
## Item id -> its setting, or [setting, value] for one of a choice's values.
var _keys: Array = []


func _init(sections: Array, extra := Callable()) -> void:
	_sections = sections
	_extra = extra
	flat = true
	icon = Ui.icon("Tools")
	tooltip_text = "GDSuite settings"
	about_to_popup.connect(_fill)
	# After Godot has placed it below the button.
	about_to_popup.connect(_fit_popup.call_deferred)
	get_popup().id_pressed.connect(_on_pressed)


func _fill() -> void:
	var popup := get_popup()
	popup.clear()
	_keys.clear()
	for section: Array in _sections:
		popup.add_separator(section[0])
		for key: String in section[1]:
			if Settings.CHOICES.has(key):
				_add_choice(popup, key)
				continue
			var label: String = Settings.LABELS[key]
			var by_project := Settings.is_set_by_project(key)
			if by_project:
				label += " (set by this project)"
			var id := _keys.size()
			_keys.append(key)
			popup.add_check_item(label, id)
			var index := popup.get_item_index(id)
			popup.set_item_checked(index, bool(Settings.value(key)))
			popup.set_item_disabled(index, by_project)
			popup.set_item_tooltip(index, Settings.TOOLTIPS[key])
	if _extra.is_valid():
		popup.add_separator()
		_extra.call(popup)
	popup.add_separator()
	popup.add_item("Open gdsuite.toml", ID_CONFIG)
	if check_for_updates.is_valid():
		popup.add_item("Check for Updates…", ID_UPDATES)
		popup.set_item_tooltip(
			popup.get_item_index(ID_UPDATES),
			"Asks GitHub for the latest release of GDSuite, now: GDSuite never checks on its own.",
		)
	popup.add_item("Report a Problem…", ID_REPORT)
	popup.set_item_tooltip(
		popup.get_item_index(ID_REPORT),
		"Opens a new GitHub issue with the versions of GDSuite, Godot and the system filled in.",
	)


## A radio item for each value of the choice `key`.
func _add_choice(popup: PopupMenu, key: String) -> void:
	var by_project := Settings.is_set_by_project(key)
	for choice: Array in Settings.CHOICES[key]:
		var label: String = choice[1]
		if by_project:
			label += " (set by this project)"
		var id := _keys.size()
		_keys.append([key, choice[0]])
		popup.add_radio_check_item(label, id)
		var index := popup.get_item_index(id)
		popup.set_item_checked(index, str(Settings.value(key)) == choice[0])
		popup.set_item_disabled(index, by_project)
		popup.set_item_tooltip(index, Settings.TOOLTIPS[key])


func _on_pressed(id: int) -> void:
	if id == ID_CONFIG:
		open_config_requested.emit()
	elif id == ID_REPORT:
		OS.shell_open(report_url())
	elif id == ID_UPDATES:
		check_for_updates.call()
	elif id < _keys.size() and _keys[id] is Array:
		Settings.set_personal(_keys[id][0], _keys[id][1])
		setting_toggled.emit(_keys[id][0])
	elif id < _keys.size():
		var key: String = _keys[id]
		Settings.set_personal(key, not bool(Settings.value(key)))
		setting_toggled.emit(key)


## Opens the menu, which Godot just opened below the button, above it
## instead when there is more room there, as high as fits: a long menu then
## scrolls rather than being cut off by the window's or screen's edge.
func _fit_popup() -> void:
	var button := self
	var popup := get_popup()
	if not popup.visible:
		return
	var area: Rect2
	var at: Rect2
	if popup.is_embedded():
		area = button.get_viewport().get_visible_rect()
		at = button.get_global_transform_with_canvas() * Rect2(Vector2.ZERO, button.size)
	else:
		area = Rect2(DisplayServer.screen_get_usable_rect(popup.current_screen))
		at = Rect2(button.get_screen_position(), button.get_global_rect().size)
	var full := popup.get_contents_minimum_size().y
	var below := area.end.y - at.end.y
	var above := at.position.y - area.position.y
	if full <= below or below >= above:
		return
	var height := int(minf(full, above))
	popup.max_size.y = height
	popup.size.y = height
	popup.position.y = int(at.position.y - height)


## The new issue's address, with this addon's, Godot's and the system's
## versions in their fields of the form.
func report_url() -> String:
	var config := ConfigFile.new()
	config.load(get_script().resource_path.get_base_dir().path_join("plugin.cfg"))
	var system := "%s %s" % [OS.get_name(), OS.get_version_alias()]
	if OS.get_name() == "Linux":
		system = OS.get_distribution_name()
	var fields := {
		"version": str(config.get_value("plugin", "version", "")),
		"godot": str(Engine.get_version_info()["string"]),
		"os": "%s, %s" % [system, Engine.get_architecture_name()],
	}
	var url := NEW_ISSUE
	for field: String in fields:
		url += "&%s=%s" % [field, str(fields[field]).uri_encode()]
	return url
