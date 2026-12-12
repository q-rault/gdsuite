@tool
extends Node
## Gets the gdsuite program the project's addon was made for, the version the
## team committed. Nothing is downloaded without a click, unless one turned on
## "Always download the project's version": the first time, a window asks;
## when a pull brings another version, a bar at the top of the Problems dock
## says so, with a Download button, and the old gdsuite keeps running until
## then. A version already on
## this computer is used without asking, and a gdsuite chosen in Editor
## Settings is never replaced.

## gdsuite is there: what needs it can start.
signal started

const Installer = preload("installer.gd")
const Runner = preload("runner.gd")
const Settings = preload("settings.gd")
const ScriptEdits = preload("script_edits.gd")
const Problem = preload("problem.gd")
## The addon's folder: the plugin's name for EditorInterface.
const PLUGIN := "gdsuite"

var runner: Runner
## The Problems dock: its status line, and the bar this puts at its top.
var dock: Control

var _installer := Installer.new()
## Asks before downloading gdsuite, and lets one choose an install instead.
var _setup_dialog: ConfirmationDialog
var _program_dialog: EditorFileDialog
var _bar: HBoxContainer
var _bar_label: Label
var _update_button: Button
var _always: CheckBox
## While `gdsuite setup` runs.
var _setting_up := false
## While updating to a newer gdsuite: once set up, the plugin reloads.
var _updating := false


func _ready() -> void:
	_installer.progress.connect(dock.set_status)
	_installer.finished.connect(_on_downloaded)
	add_child(_installer)
	_bar = HBoxContainer.new()
	_bar.visible = false
	_bar_label = Label.new()
	_bar_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_bar_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_bar.add_child(_bar_label)
	_update_button = Button.new()
	_update_button.text = "Download"
	_update_button.pressed.connect(_on_download_pressed)
	_bar.add_child(_update_button)
	_always = CheckBox.new()
	_always.text = Settings.LABELS[Settings.DOWNLOAD]
	_always.tooltip_text = Settings.TOOLTIPS[Settings.DOWNLOAD]
	_bar.add_child(_always)
	dock.add_child(_bar)
	dock.move_child(_bar, 0)


func _exit_tree() -> void:
	_installer.cancel()
	for dialog: Window in [_setup_dialog, _program_dialog]:
		if dialog != null:
			dialog.queue_free()


## Finds gdsuite, then looks again once the editor has drawn itself (a dialog
## before would be off-centre). Returns whether one was found.
func begin() -> bool:
	runner.downloaded = _installer.downloaded_program()
	runner.find_program()
	get_program.call_deferred()
	return runner.program != ""


## Files changed, maybe in a pull that brought the addon of another version.
func files_changed() -> void:
	if _installer.wanted_version() != runner.version:
		get_program()


## Makes sure GDSuite runs the version the project's addon was made for. With
## `set_up`, sets the project up in any case.
func get_program(set_up := false) -> void:
	if _installer.is_downloading() or _setting_up:
		return
	var wanted := _installer.wanted_version()
	var downloaded := _installer.downloaded_program()
	runner.downloaded = downloaded
	var was_shown := _bar.visible
	_bar.visible = false
	if runner.program != "" and (runner.version == wanted or wanted == ""):
		var has_link := FileAccess.file_exists(Runner.project_link())
		if set_up or (not has_link and runner.program == downloaded):
			# Downloaded for another project: this one is not set up yet.
			_set_up(runner.program)
		return
	if runner.chosen:
		_show_bar("the gdsuite chosen in Editor Settings is %s" % runner.version, false)
	elif downloaded != "":
		_set_up(downloaded)
	elif runner.program == "":
		_ask()
	elif Settings.get_personal(Settings.DOWNLOAD) and _installer.can_download():
		_download()
	else:
		_show_bar("this computer has %s" % runner.version, _installer.can_download())
		if not was_shown:
			ScriptEdits.toast(_bar_label.text)


## Downloads; ticked, the box makes the next downloads go on their own.
func _on_download_pressed() -> void:
	Settings.set_personal(Settings.DOWNLOAD, _always.button_pressed)
	_download()


func _show_bar(what: String, can_update: bool) -> void:
	_bar_label.text = "This project uses GDSuite %s; %s." % [_installer.wanted_version(), what]
	_update_button.visible = can_update
	_always.visible = can_update
	_always.set_pressed_no_signal(bool(Settings.get_personal(Settings.DOWNLOAD)))
	_bar.visible = true


## Asks to download gdsuite, or to choose one, when there is none.
func _ask() -> void:
	var release := _installer.release()
	var text := ""
	var ok := "Download"
	if release.has("error"):
		text = (
			"This project uses GDSuite %s, which needs the gdsuite program. "
			+ "Install it, then choose it here."
		) % release.version
		ok = "Open install guide"
	else:
		var size := " (%s)" % Installer.mb(release.size) if release.has("size") else ""
		text = "GDSuite needs to download its program%s to check, format and test your scripts."
		text = text % size
	if _setup_dialog == null:
		_setup_dialog = ConfirmationDialog.new()
		_setup_dialog.title = "Set up GDSuite"
		_setup_dialog.cancel_button_text = "Not now"
		_setup_dialog.dialog_autowrap = true
		_setup_dialog.add_button("Choose the gdsuite program…", true, "choose")
		_setup_dialog.confirmed.connect(_on_setup_confirmed)
		_setup_dialog.custom_action.connect(
			func(_action: StringName) -> void:
				_setup_dialog.hide()
				choose_program()
		)
		EditorInterface.get_base_control().add_child(_setup_dialog)
	_setup_dialog.dialog_text = text
	_setup_dialog.ok_button_text = ok
	_setup_dialog.popup_centered(Vector2i(480, 0) * EditorInterface.get_editor_scale())


func _on_setup_confirmed() -> void:
	if not _installer.can_download():
		OS.shell_open(Problem.INSTALL_DOCS)
		return
	_download()


func _download() -> void:
	_bar.visible = false
	ScriptEdits.toast("Downloading gdsuite %s…" % _installer.wanted_version())
	_installer.download()


## Lets one choose the gdsuite program, which then stays in Editor Settings.
func choose_program() -> void:
	if _program_dialog == null:
		_program_dialog = EditorFileDialog.new()
		_program_dialog.title = "Choose the gdsuite program"
		_program_dialog.file_mode = EditorFileDialog.FILE_MODE_OPEN_FILE
		_program_dialog.access = EditorFileDialog.ACCESS_FILESYSTEM
		_program_dialog.file_selected.connect(_on_program_chosen)
		EditorInterface.get_base_control().add_child(_program_dialog)
	if runner.program != "":
		_program_dialog.current_path = runner.program
	_program_dialog.popup_file_dialog()


func _on_program_chosen(path: String) -> void:
	var output := []
	if OS.execute(path, PackedStringArray(["--version"]), output) != 0:
		ScriptEdits.toast("%s does not answer as gdsuite does" % path, true)
		return
	Settings.set_personal(Settings.PROGRAM, path)
	runner.use(path, Runner.version_of(output))
	_bar.visible = false
	_set_up(path)


## The version of gdsuite the project's addon was made for.
func wanted_version() -> String:
	return _installer.wanted_version()


## Downloads gdsuite `version`, sets the project up with it, which brings its
## addon, then reloads the plugin.
func update_to(version: String) -> void:
	if _installer.is_downloading() or _setting_up:
		return
	_updating = true
	var program := Installer.program_path(version)
	if FileAccess.file_exists(program):
		_on_downloaded(program, "")
		return
	ScriptEdits.toast("Downloading gdsuite %s…" % version)
	_installer.download(version)


func _on_downloaded(program: String, error: String) -> void:
	if program == "":
		_updating = false
		dock.set_status("Could not download gdsuite: %s." % error)
		ScriptEdits.toast("Could not download gdsuite: " + error, true)
		return
	runner.downloaded = program
	_set_up(program)


## Sets the project up with the gdsuite at `program`, then starts.
func _set_up(program: String) -> void:
	_setting_up = true
	var output := []
	OS.execute(program, PackedStringArray(["--version"]), output)
	runner.use(program, Runner.version_of(output))
	dock.set_status("Setting the project up…")
	var godot := OS.get_executable_path()
	runner.run(
		PackedStringArray(["setup", "--godot-exe", godot]),
		func(result: Dictionary) -> void:
			_setting_up = false
			var updated: bool = _updating and result.code == 0
			_updating = false
			if result.code != 0:
				var why := str(result.output).strip_edges()
				ScriptEdits.toast("gdsuite setup failed: " + why, true)
			elif updated:
				_reload_plugin()
				return
			else:
				ScriptEdits.toast("GDSuite uses gdsuite %s" % runner.version)
			_scan_then_start()
	)


## Loads the addon gdsuite setup just wrote: the editor reads its files
## again, then the plugin is turned off and on, from the editor itself.
func _reload_plugin() -> void:
	ScriptEdits.toast("GDSuite is now %s: commit addons/ for your team" % runner.version)
	var filesystem := EditorInterface.get_resource_filesystem()
	filesystem.scan()
	while filesystem.is_scanning():
		await get_tree().process_frame
	var tree := get_tree()
	EditorInterface.set_plugin_enabled.call_deferred(PLUGIN, false)
	tree.create_timer(0.5).timeout.connect(EditorInterface.set_plugin_enabled.bind(PLUGIN, true))


## Lets the editor find the files setup wrote, the test addon's classes
## included, before anything is checked: a check during the scan would find
## scripts whose base class isn't known yet.
func _scan_then_start() -> void:
	var filesystem := EditorInterface.get_resource_filesystem()
	filesystem.scan()
	while filesystem.is_scanning():
		await get_tree().process_frame
	await get_tree().process_frame
	started.emit()
