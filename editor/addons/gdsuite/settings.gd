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
const TEST_ON_SAVE := "gdsuite/on_save/test"
## The quick buttons of the editor's top bar.
const TOP_BAR_CHECK := "gdsuite/top_bar/check"
const TOP_BAR_TESTS := "gdsuite/top_bar/tests"
const PROGRAM := "gdsuite/program"
## Whether the addon downloads the gdsuite version a project uses without
## asking. Off: the Problems dock offers to download it.
const DOWNLOAD := "gdsuite/always_download_project_version"
## In the script editor: problems underlined, and shown on hover.
const UNDERLINE := "gdsuite/code/underline"
const COMPILE_IN_CODE := "gdsuite/code/compile_problems"
const UNUSED := "gdsuite/code/unused"
## What running the project (F5) does with errors in the Problems dock: one
## of RUN, WARN and STOP.
const RUN_ON_ERRORS := "gdsuite/run/on_errors"
const RUN := "run"
const WARN := "warn"
const STOP := "stop"

const DEFAULTS := {
	AUTOFIX: true,
	CHECK_FORMAT: true,
	CHECK_LINT: true,
	CHECK_COMPILE: true,
	CHECK_HEALTH: true,
	CHECK_ON_SAVE: true,
	TEST_ON_SAVE: false,
	TOP_BAR_CHECK: true,
	TOP_BAR_TESTS: true,
	PROGRAM: "",
	DOWNLOAD: false,
	UNDERLINE: true,
	COMPILE_IN_CODE: false,
	UNUSED: true,
	RUN_ON_ERRORS: RUN,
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
	UNDERLINE: "underline",
	COMPILE_IN_CODE: "compile_in_code",
	UNUSED: "unused",
	RUN_ON_ERRORS: "run_on_errors",
}

const LABELS := {
	AUTOFIX: "Autofix",
	CHECK_FORMAT: "Format",
	CHECK_LINT: "Lint",
	CHECK_COMPILE: "Compile",
	CHECK_HEALTH: "Health",
	CHECK_ON_SAVE: "On save",
	TEST_ON_SAVE: "On save",
	TOP_BAR_CHECK: "Check in the top bar",
	TOP_BAR_TESTS: "Test all in the top bar",
	DOWNLOAD: "Always download the project's version",
	UNDERLINE: "Problems in the code",
	COMPILE_IN_CODE: "Compile problems in the code",
	UNUSED: "Mark what nothing uses",
}

## Settings with a choice among values: setting -> [[value, label], ...],
## shown as one radio item each.
const CHOICES := {
	RUN_ON_ERRORS: [[RUN, "Run anyway"], [WARN, "Warn, then run"], [STOP, "Don't run"]],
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
	TEST_ON_SAVE: "Saving a script, a scene or a resource runs the tests it can affect",
	TOP_BAR_CHECK: "The Check icon in the editor's top bar, which shows where the project stands",
	TOP_BAR_TESTS: "The flask in the editor's top bar, which shows where the tests stand",
	DOWNLOAD: (
		"When the project uses another version of gdsuite than this computer has, download it"
		+ " without asking"
	),
	UNDERLINE: (
		"Underlines what each problem is about in the script editor; hovering it shows the"
		+ " problem, in Godot's tooltip when there is one"
	),
	COMPILE_IN_CODE: (
		"Godot's errors and warnings underlined in the code like the other problems, in place of"
		+ " Godot's tinted lines and the error under the code: errors as you type, warnings once"
		+ ' checked. Godot still lists them under the code. Needs "Problems in the code"'
	),
	UNUSED: "Marks the functions, signals and constants nothing in the project names",
	RUN_ON_ERRORS: "What running the project (F5) does while the Problems dock lists errors",
}

## What these settings were before gdsuite 0.8: setting -> its old settings,
## and its old keys of [editor]. On when one of the old ones is.
const OLD_SETTINGS := {
	# The margin marks of GDSuite 0.18 and earlier.
	UNDERLINE: ["gdsuite/problems/show_in_gutter"],
	CHECK_ON_SAVE: ["gdsuite/on_save/lint"],
	TEST_ON_SAVE: ["gdsuite/on_save/run_tests"],
}
## Settings no longer used, removed: those Autofix replaces, which say
## nothing about Check, and those of what is now always there.
const DROPPED_SETTINGS := [
	"gdsuite/on_save/format",
	"gdsuite/on_save/autofix",
	"gdsuite/check/lint_as_you_type",
	"gdsuite/code/hover",
	"gdsuite/code/quick_fixes",
	"gdsuite/code/rename",
	"gdsuite/code/typing_in_status_bar",
	"gdsuite/code/underline_godot_errors",
]
## The two settings RUN_ON_ERRORS replaces, before gdsuite 0.23: warn, stop.
const OLD_RUN_SETTINGS := ["gdsuite/run/warn_on_errors", "gdsuite/run/stop_on_errors"]
## Their keys of [editor]: warn, stop.
const OLD_RUN_KEYS := ["warn_before_play", "stop_play_on_errors"]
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
	["Check", [AUTOFIX, CHECK_ON_SAVE]],
	["A check covers", [
		CHECK_FORMAT, CHECK_LINT, CHECK_COMPILE, CHECK_HEALTH,
	]],
	["Show", [TOP_BAR_CHECK]],
	["In the script editor", [
		UNDERLINE, COMPILE_IN_CODE, UNUSED,
	]],
	["Running the project with errors", [RUN_ON_ERRORS]],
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
	_replace_old_run(settings)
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


## Gives RUN_ON_ERRORS the choice of the two settings it replaces, and
## removes them.
static func _replace_old_run(settings: EditorSettings) -> void:
	var on := []
	for old: String in OLD_RUN_SETTINGS:
		on.append(settings.has_setting(old) and bool(settings.get_setting(old)))
		if settings.has_setting(old):
			settings.erase(old)
	if (on[0] or on[1]) and not settings.has_setting(RUN_ON_ERRORS):
		settings.set_setting(RUN_ON_ERRORS, STOP if on[1] else WARN)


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
	return _old_project_value(key)


## The value the older [editor] keys of `key` give, or null.
static func _old_project_value(key: String) -> Variant:
	if key == RUN_ON_ERRORS:
		return _old_run_value()
	var old: Array = OLD_PROJECT_KEYS.get(key, [])
	old = old.filter(func(name: String) -> bool: return project_values.has(name))
	if old.is_empty():
		return null
	return old.any(func(name: String) -> bool: return bool(project_values[name]))


## RUN_ON_ERRORS from the [editor] keys it replaces, or null.
static func _old_run_value() -> Variant:
	var warn := OLD_RUN_KEYS[0] as String
	var stop := OLD_RUN_KEYS[1] as String
	if not (project_values.has(warn) or project_values.has(stop)):
		return null
	if bool(project_values.get(stop, false)):
		return STOP
	return WARN if bool(project_values.get(warn, false)) else RUN
