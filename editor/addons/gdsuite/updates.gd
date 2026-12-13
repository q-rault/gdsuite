@tool
extends Node
## "Check for Updates", in the ⚙ menu of the Problems and Tests docks: asks
## GitHub for the latest release, only when clicked, never on its own. When
## it is newer than the project's addon, a bar at the top of both docks offers
## to update: gdsuite downloads it, sets the project up with it, which brings
## its addon, and the plugin reloads.

const Installer = preload("installer.gd")
const ScriptEdits = preload("script_edits.gd")
const Ui = preload("ui.gd")

const LATEST := "https://github.com/q-rault/gdsuite/releases/latest/download/download.cfg"
const NIGHTLY := "https://github.com/q-rault/gdsuite/releases/download/nightly/download.cfg"
const NOTES := "https://github.com/q-rault/gdsuite/releases/tag/v%s"

## The ProgramSetup that downloads gdsuite and sets the project up.
var program_setup: Node

var _http: HTTPRequest
var _bars: Array[HBoxContainer] = []
var _latest := ""


## Puts the hidden update bar at the top of `dock`.
func add_bar(dock: Control) -> void:
	var bar := HBoxContainer.new()
	bar.visible = false
	var label := Label.new()
	label.name = "Text"
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	bar.add_child(label)
	var update := Button.new()
	update.text = "Update"
	update.pressed.connect(_update)
	bar.add_child(update)
	Ui.button(bar, "", "What's New", "The release notes, on GitHub", func() -> void:
		OS.shell_open(NOTES % _latest))
	Ui.button(bar, "Close", "", "Not now", _hide_bars)
	dock.add_child(bar)
	dock.move_child(bar, 0)
	_bars.append(bar)


## Asks GitHub for the latest release, then says whether it is newer.
func check() -> void:
	if _http != null:
		return
	_http = HTTPRequest.new()
	_http.use_threads = true
	_http.max_redirects = 8
	_http.timeout = 30.0
	Installer._use_proxy(_http)
	_http.request_completed.connect(_on_checked)
	add_child(_http)
	var current: String = program_setup.wanted_version()
	if _http.request(NIGHTLY if current.contains("-nightly.") else LATEST) != OK:
		_done_checking()
		ScriptEdits.toast("Could not check for updates", true)
		return
	ScriptEdits.toast("Checking for updates…")


func _on_checked(
	result: int, code: int, _headers: PackedStringArray, body: PackedByteArray
) -> void:
	_done_checking()
	if result != HTTPRequest.RESULT_SUCCESS or code != 200:
		var why := "HTTP %d" % code if result == HTTPRequest.RESULT_SUCCESS else "no connection"
		ScriptEdits.toast("Could not check for updates (%s)" % why, true)
		return
	var config := ConfigFile.new()
	var latest := ""
	if config.parse(body.get_string_from_utf8()) == OK:
		latest = str(config.get_value("release", "version", ""))
	var current: String = program_setup.wanted_version()
	if latest == "":
		ScriptEdits.toast("Could not check for updates: GitHub's answer has no version", true)
	elif is_newer(latest, current):
		_latest = latest
		for bar in _bars:
			var label := bar.get_node("Text") as Label
			label.text = "GDSuite %s is out; this project uses %s." % [latest, current]
			bar.visible = true
	else:
		_hide_bars()
		ScriptEdits.toast("GDSuite %s is the latest release" % current)


func _done_checking() -> void:
	if _http != null:
		_http.queue_free()
		_http = null


func _update() -> void:
	_hide_bars()
	program_setup.update_to(_latest)


func _hide_bars() -> void:
	for bar in _bars:
		bar.visible = false


## Whether version `a` comes after `b`: major.minor.patch, then a release
## after its prereleases (0.9.0-rc.2 < 0.9.0), as gdsuite compares them.
static func is_newer(a: String, b: String) -> bool:
	var a_core := a.get_slice("-", 0).split(".")
	var b_core := b.get_slice("-", 0).split(".")
	if a_core.size() != 3 or b_core.size() != 3:
		return false
	for index in 3:
		if int(a_core[index]) != int(b_core[index]):
			return int(a_core[index]) > int(b_core[index])
	var a_pre := a.contains("-")
	var b_pre := b.contains("-")
	if a_pre != b_pre:
		return b_pre
	return a_pre and a.get_slice("-", 1).naturalnocasecmp_to(b.get_slice("-", 1)) > 0
