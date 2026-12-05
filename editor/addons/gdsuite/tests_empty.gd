@tool
extends CenterContainer
## What the Tests dock shows in place of an empty list: what a test is, and
## a button that writes a first one, so that a project with no test has a
## way in without reading the docs first. Before the project is set up, a
## button that sets it up.

## Asks the plugin to set the project up: gdtest is not there yet.
signal setup_requested
## The user chose the folder their tests are in, as "res://tests/".
signal folder_chosen(folder: String)
## A first test was written at `path`.
signal created(path: String)

const Runner = preload("runner.gd")
const Ui = preload("ui.gd")

## What "Create a first test" writes: it passes, and shows the shape of a
## test file to copy.
const FIRST_TEST := """# A first test. GDSuite runs every function named test_* in the scripts
# named test_*.gd in the tests folder. Each assert_* checks a result: when
# one fails, the test turns red and the Tests dock says what it expected
# and what it got.
#
# Replace these with tests of your own game, for example:
#
#     func test_health_never_goes_below_zero() -> void:
#         var player := Player.new()
#         player.take_damage(500)
#         assert_eq(player.health, 0)
#         player.free()
extends GdTest


func test_addition() -> void:
	assert_eq(2 + 2, 4)


func test_inventory_has_the_sword() -> void:
	var inventory := ["sword", "shield"]
	assert_has(inventory, "sword")
"""
const FIRST_TEST_NAMES := ["test_addition", "test_inventory_has_the_sword"]
const TESTING_DOCS := "https://q-rault.github.io/gdsuite/testing"

## The folder the tests are in, as "res://test/".
var _folder := "res://test/"
var _title: Label
var _text: Label
var _error: Label
var _create_button: Button
var _folder_button: Button
var _setup_button: Button
var _folder_dialog: EditorFileDialog


func _ready() -> void:
	size_flags_vertical = SIZE_EXPAND_FILL
	var editor_scale := EditorInterface.get_editor_scale()
	var box := VBoxContainer.new()
	box.custom_minimum_size = Vector2(360 * editor_scale, 0)
	box.add_theme_constant_override("separation", roundi(8 * editor_scale))
	add_child(box)
	_title = Label.new()
	_title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var bold := EditorInterface.get_editor_theme().get_font("bold", "EditorFonts")
	_title.add_theme_font_override("font", bold)
	box.add_child(_title)
	_text = _paragraph(box)
	_text.modulate.a = Ui.FADED_ALPHA + 0.2
	var buttons := HFlowContainer.new()
	buttons.alignment = FlowContainer.ALIGNMENT_CENTER
	box.add_child(buttons)
	_setup_button = _button(buttons, "Tools", "Set up GDSuite…", setup_requested.emit)
	_create_button = _button(buttons, "Add", "Create a first test", _create)
	_folder_button = _button(buttons, "Folder", "My tests are elsewhere…", _choose_folder)
	_folder_button.tooltip_text = (
		"Choose the folder your tests are in. It is saved in gdsuite.toml, "
		+ "[commands] default_test_target, which `gdsuite test` runs too."
	)
	_error = _paragraph(box)
	_error.add_theme_color_override("font_color", Ui.error_color())
	var docs := LinkButton.new()
	docs.text = "How to write tests"
	docs.uri = TESTING_DOCS
	docs.size_flags_horizontal = SIZE_SHRINK_CENTER
	box.add_child(docs)


## Shows itself, and returns true, when there is nothing to list:
## gdtest is not set up, or `empty` (gdtest found no test in `folder`).
func refresh(empty: bool, folder: String) -> bool:
	var no_gdtest := Runner.gdtest_program() == ""
	visible = no_gdtest or empty
	if not visible or _title == null:
		return visible
	_folder = folder
	_setup_button.visible = no_gdtest
	_create_button.visible = not no_gdtest
	_folder_button.visible = not no_gdtest
	_error.visible = _error.text != ""
	if no_gdtest:
		_title.text = "Set GDSuite up to run tests"
		_text.text = (
			"Setting the project up installs the test addon in addons/gdtest/. "
			+ "In a terminal, gdsuite setup does the same."
		)
	else:
		_title.text = "No tests in %s yet" % folder
		_text.text = (
			"A test is a script named test_*.gd that extends GdTest. Each of its "
			+ "func test_*() uses a piece of your game and checks the result, so a "
			+ "change never quietly breaks it. Create one to see how it works."
		)
	return true


## Writes a first test in the tests folder, under a name no file has.
func _create() -> void:
	var error := DirAccess.make_dir_recursive_absolute(_folder)
	var path := _folder.path_join("test_example.gd")
	var number := 2
	while FileAccess.file_exists(path):
		path = _folder.path_join("test_example_%d.gd" % number)
		number += 1
	var file := FileAccess.open(path, FileAccess.WRITE) if error == OK else null
	if file == null:
		var why := error_string(error if error != OK else FileAccess.get_open_error())
		_error.text = "Could not write %s: %s" % [path, why]
		_error.visible = true
		return
	file.store_string(FIRST_TEST)
	file.close()
	_error.text = ""
	created.emit(path)


func _choose_folder() -> void:
	if _folder_dialog == null:
		_folder_dialog = EditorFileDialog.new()
		_folder_dialog.title = "Choose the folder of your tests"
		_folder_dialog.file_mode = EditorFileDialog.FILE_MODE_OPEN_DIR
		_folder_dialog.access = EditorFileDialog.ACCESS_RESOURCES
		_folder_dialog.dir_selected.connect(
			func(dir: String) -> void: folder_chosen.emit(dir if dir.ends_with("/") else dir + "/")
		)
		add_child(_folder_dialog)
	_folder_dialog.current_dir = _folder if DirAccess.dir_exists_absolute(_folder) else "res://"
	_folder_dialog.popup_file_dialog()


func _paragraph(box: Container) -> Label:
	var label := Label.new()
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(label)
	return label


func _button(box: Container, icon_name: String, text: String, pressed: Callable) -> Button:
	var button := Button.new()
	button.text = text
	button.icon = Ui.icon(icon_name)
	button.pressed.connect(pressed)
	box.add_child(button)
	return button
