@tool
extends RefCounted
## The addon's settings. Personal preferences live in Editor Settings, under
## GDSuite. A project can set the same choices for everyone in the [editor]
## section of gdsuite.toml, which wins over the personal setting.

## Whether a check, on request or on save, fixes what can be fixed first.
const AUTOFIX := "gdsuite/check/autofix"
## What a check covers.
const CHECK_FORMAT := "gdsuite/check/format"
const CHECK_LINT := "gdsuite/check/lint"
const CHECK_COMPILE := "gdsuite/check/compile"
const CHECK_HEALTH := "gdsuite/check/health"
## What saving a file does.
const CHECK_ON_SAVE := "gdsuite/on_save/check"
## Whether the script being edited is linted as it is typed, before a save.
const LINT_AS_YOU_TYPE := "gdsuite/check/lint_as_you_type"
const TEST_ON_SAVE := "gdsuite/on_save/test"
## The quick buttons of the editor's top bar.
const TOP_BAR_CHECK := "gdsuite/top_bar/check"
const TOP_BAR_TESTS := "gdsuite/top_bar/tests"
const PROGRAM := "gdsuite/program"
## Whether the addon downloads the gdsuite version a project uses without
## asking. Off: the Problems dock offers to download it.
const DOWNLOAD := "gdsuite/always_download_project_version"
## In the script editor.
const RENAME := "gdsuite/code/rename"
const QUICK_FIXES := "gdsuite/code/quick_fixes"
const HOVER := "gdsuite/code/hover"
const UNDERLINE := "gdsuite/code/underline"
const COMPILE_IN_CODE := "gdsuite/code/compile_problems"
## Godot's errors underlined, instead of its red line and error under the code.
const GODOT_ERRORS := "gdsuite/code/underline_godot_errors"
const UNUSED := "gdsuite/code/unused"
const TYPING_STATUS := "gdsuite/code/typing_in_status_bar"
## Before the project runs (F5).
const WARN_BEFORE_PLAY := "gdsuite/run/warn_on_errors"
const BLOCK_PLAY := "gdsuite/run/stop_on_errors"

const DEFAULTS := {
	AUTOFIX: true,
	CHECK_FORMAT: true,
	CHECK_LINT: true,
	CHECK_COMPILE: true,
	CHECK_HEALTH: true,
	CHECK_ON_SAVE: true,
	LINT_AS_YOU_TYPE: true,
	TEST_ON_SAVE: false,
	TOP_BAR_CHECK: true,
	TOP_BAR_TESTS: true,
	PROGRAM: "",
	DOWNLOAD: false,
	RENAME: true,
	QUICK_FIXES: true,
	HOVER: true,
	UNDERLINE: true,
	COMPILE_IN_CODE: false,
	GODOT_ERRORS: false,
	UNUSED: true,
	TYPING_STATUS: true,
	WARN_BEFORE_PLAY: false,
	BLOCK_PLAY: false,
}

## Editor setting -> key of gdsuite.toml's [editor] section.
const PROJECT_KEYS := {
	AUTOFIX: "autofix",
	CHECK_FORMAT: "check_format",
	CHECK_LINT: "check_lint",
	CHECK_COMPILE: "check_compile",
	CHECK_HEALTH: "check_health",
	CHECK_ON_SAVE: "check_on_save",
	TEST_ON_SAVE: "test_on_save",
	RENAME: "rename",
	QUICK_FIXES: "quick_fixes",
	HOVER: "hover",
	UNDERLINE: "underline",
	COMPILE_IN_CODE: "compile_in_code",
	GODOT_ERRORS: "underline_godot_errors",
	UNUSED: "unused",
	TYPING_STATUS: "typing_in_status_bar",
	WARN_BEFORE_PLAY: "warn_before_play",
	BLOCK_PLAY: "stop_play_on_errors",
}

const LABELS := {
	AUTOFIX: "Autofix",
	CHECK_FORMAT: "Format",
	CHECK_LINT: "Lint",
	CHECK_COMPILE: "Compile",
	CHECK_HEALTH: "Health",
	CHECK_ON_SAVE: "On save",
	LINT_AS_YOU_TYPE: "Lint as you type",
	TEST_ON_SAVE: "On save",
	TOP_BAR_CHECK: "Check in the top bar",
	TOP_BAR_TESTS: "Test all in the top bar",
	DOWNLOAD: "Always download the project's version",
	RENAME: "Rename Symbol",
	QUICK_FIXES: "Fixes in the right-click menu",
	HOVER: "Problems when hovering",
	UNDERLINE: "Problems in the code",
	COMPILE_IN_CODE: "Compile problems in the code",
	GODOT_ERRORS: "Underline Godot's errors",
	UNUSED: "Mark what nothing uses",
	TYPING_STATUS: "Typing in the status bar",
	WARN_BEFORE_PLAY: "Warn on errors before running",
	BLOCK_PLAY: "Don't run with errors",
}

const TOOLTIPS := {
	AUTOFIX: (
		"A check formats the scripts first, and applies the lint fixes that are safe: Check on"
		+ " the project, and On save on the saved script"
	),
	CHECK_FORMAT: "Scripts that formatting would change",
	CHECK_LINT: "The linter's rules",
	CHECK_COMPILE: "Godot's compiler: GDScript and shader errors, Godot's warnings, missing files",
	CHECK_HEALTH: "Code health: scripts too big or too tangled, and how they depend on each other",
	CHECK_ON_SAVE: (
		"Saving a script checks it again, fixing it first with Autofix on, and the project a"
		+ " moment later"
	),
	LINT_AS_YOU_TYPE: "The script being edited is linted as you type, before it is saved",
	TEST_ON_SAVE: "Saving a script, a scene or a resource runs the tests it can affect",
	TOP_BAR_CHECK: "The Check icon in the editor's top bar, which shows where the project stands",
	TOP_BAR_TESTS: "The flask in the editor's top bar, which shows where the tests stand",
	DOWNLOAD: (
		"When the project uses another version of gdsuite than this computer has, download it"
		+ " without asking"
	),
	RENAME: (
		"Rename Symbol in the script editor's right-click menu: renames a variable, constant,"
		+ " function or signal everywhere it is used, in the Symbols dock, the doubtful places"
		+ " unticked"
	),
	QUICK_FIXES: "Fix, Ignore and Turn off for the problems of the line, in the right-click menu",
	HOVER: "Hovering a problem shows it, in Godot's tooltip when there is one",
	UNDERLINE: "Underlines what each problem is about in the script editor; hover it to read it",
	COMPILE_IN_CODE: (
		"Also marks Godot's compile warnings in the code. Godot marks them already: turn this on"
		+ " when Godot's own warnings in the code are off (Problems dock's ⚙ menu)"
	),
	GODOT_ERRORS: (
		"Godot's errors in the open script, as you type, get a red wavy underline like GDSuite's"
		+ " problems, instead of Godot's red line and the error under the code. The × under the"
		+ ' code still lists them. Needs "Problems in the code"'
	),
	UNUSED: "Marks the functions, signals and constants nothing in the project names",
	TYPING_STATUS: "How much of the script is typed, in the script editor's status bar",
	WARN_BEFORE_PLAY: "Running the project (F5) with errors in the Problems dock says so",
	BLOCK_PLAY: "Running the project (F5) with errors in the Problems dock doesn't start it",
}

## What these settings were before gdsuite 0.8: setting -> its old settings,
## and its old keys of [editor]. On when one of the old ones is.
const OLD_SETTINGS := {
	# The margin marks of GDSuite 0.18 and earlier.
	UNDERLINE: ["gdsuite/problems/show_in_gutter"],
	CHECK_ON_SAVE: ["gdsuite/on_save/lint"],
	TEST_ON_SAVE: ["gdsuite/on_save/run_tests"],
}
## Old settings Autofix replaces, which say nothing about Check: removed.
const DROPPED_SETTINGS := ["gdsuite/on_save/format", "gdsuite/on_save/autofix"]
const OLD_PROJECT_KEYS := {
	AUTOFIX: ["format_on_save"],
	CHECK_ON_SAVE: ["lint_on_save"],
	TEST_ON_SAVE: ["run_tests_on_save"],
}

## The step of [check] steps each check setting stands for. A step the list
## leaves out is off in the editor too, unless [editor] says otherwise.
const CHECK_STEPS := {
	CHECK_FORMAT: ["fmt"],
	CHECK_LINT: ["lint"],
	CHECK_COMPILE: ["compile"],
	CHECK_HEALTH: ["health"],
}

## The Problems dock's ⚙ menu: titles and settings.
const PROBLEMS_MENU := [
	["Check", [AUTOFIX, CHECK_ON_SAVE, LINT_AS_YOU_TYPE]],
	["A check covers", [
		CHECK_FORMAT, CHECK_LINT, CHECK_COMPILE, CHECK_HEALTH,
	]],
	["Show", [TOP_BAR_CHECK]],
	["In the script editor", [
		UNDERLINE, HOVER, COMPILE_IN_CODE, GODOT_ERRORS, UNUSED,
		TYPING_STATUS, QUICK_FIXES, RENAME,
	]],
	["Running the project", [WARN_BEFORE_PLAY, BLOCK_PLAY]],
	["gdsuite program", [DOWNLOAD]],
]

## The project's [editor] section, read from gdsuite.toml by the plugin.
static var project_values := {}
## The project's [check] steps, or null when gdsuite.toml doesn't set them.
static var check_steps: Variant = null


## Whether the project uses the Tests dock: [editor] tests = false hides it,
## with the flask of the top bar and the tests run on save.
static func tests_enabled() -> bool:
	return bool(project_values.get("tests", true))


static func register() -> void:
	var settings := EditorInterface.get_editor_settings()
	for key: String in OLD_SETTINGS:
		_replace_old(settings, key)
	for old: String in DROPPED_SETTINGS:
		if settings.has_setting(old):
			settings.erase(old)
	for key: String in DEFAULTS:
		if not settings.has_setting(key):
			settings.set_setting(key, DEFAULTS[key])
		settings.set_initial_value(key, DEFAULTS[key], false)
	settings.add_property_info({
		"name": PROGRAM,
		"type": TYPE_STRING,
		"hint": PROPERTY_HINT_GLOBAL_FILE,
		"hint_string": "",
	})


## Gives `key` the value of the settings it replaces, and removes them. One
## left at its default isn't kept in Editor Settings, so it isn't found.
static func _replace_old(settings: EditorSettings, key: String) -> void:
	var on := false
	var found := false
	for old: String in OLD_SETTINGS[key]:
		if settings.has_setting(old):
			found = true
			on = on or bool(settings.get_setting(old))
			settings.erase(old)
		else:
			on = on or DEFAULTS[key]
	if found and not settings.has_setting(key):
		settings.set_setting(key, on)


static func get_personal(key: String) -> Variant:
	var settings := EditorInterface.get_editor_settings()
	if settings.has_setting(key):
		return settings.get_setting(key)
	return DEFAULTS.get(key)


static func set_personal(key: String, value: Variant) -> void:
	EditorInterface.get_editor_settings().set_setting(key, value)


## Whether gdsuite.toml decides this setting for everyone.
static func is_set_by_project(key: String) -> bool:
	return _project_value(key) != null


## The value in effect: the project's, or else yours.
static func value(key: String) -> Variant:
	var project: Variant = _project_value(key)
	return get_personal(key) if project == null else project


## The value [editor] gives, under its name or an old one, or null.
static func _project_value(key: String) -> Variant:
	if key in [TEST_ON_SAVE, TOP_BAR_TESTS] and not tests_enabled():
		return false
	if not PROJECT_KEYS.has(key):
		return null
	if project_values.has(PROJECT_KEYS[key]):
		return project_values[PROJECT_KEYS[key]]
	if CHECK_STEPS.has(key) and check_steps is Array:
		var names: Array = CHECK_STEPS[key]
		if not names.any(func(name: String) -> bool: return name in check_steps):
			return false
	var old: Array = OLD_PROJECT_KEYS.get(key, [])
	old = old.filter(func(name: String) -> bool: return project_values.has(name))
	if old.is_empty():
		return null
	return old.any(func(name: String) -> bool: return bool(project_values[name]))
