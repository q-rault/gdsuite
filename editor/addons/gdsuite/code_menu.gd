@tool
extends EditorContextMenuPlugin
## The script editor's right-click menu: Rename Symbol for the name at the
## caret, and Fix, Ignore and Turn off for the problems of its line.

signal rename_requested(code_edit: CodeEdit)
## An action of the Problems dock, on a problem: "fix", "ignore_here"...
signal problem_action(action: String, problem: Dictionary)

const Problem = preload("problem.gd")
const Ui = preload("ui.gd")
const ScriptEdits = preload("script_edits.gd")
const Settings = preload("settings.gd")

## The title of GDSuite's part of the menu.
const SECTION := "GDSuite"

## The frame of the last menu given a title: one title per menu.
static var _titled_frame := -1
## Shortcut -> what it does, given the CodeEdit: for Godot before 4.8,
## which runs the menus' shortcuts only from 4.8.
static var _bound := {}

## The problems of a script, as the dock has them: Callable(path) -> Array.
var problems_for: Callable

var _rename_shortcut: Shortcut


## Rename Symbol from its shortcut, which the user binds (Editor Settings >
## Shortcuts) and the menu shows beside it.
func bind_shortcut(rename: Shortcut) -> void:
	_rename_shortcut = rename
	bind(self, rename, func(target: Variant) -> void:
		if Settings.value(Settings.RENAME):
			rename_requested.emit(code_edit_of(target)))


## Gives `plugin`'s menu the shortcut, which does `action`.
static func bind(plugin: EditorContextMenuPlugin, shortcut: Shortcut, action: Callable) -> void:
	plugin.add_menu_shortcut(shortcut, action)
	_bound[shortcut] = action


## Before Godot 4.8, does what a shortcut bound in the script editor's menu
## does, as Godot does from 4.8. Whether it did.
static func run_shortcut(event: InputEvent) -> bool:
	if has_godot_rename():
		return false
	for shortcut: Shortcut in _bound:
		if shortcut.matches_event(event):
			_bound[shortcut].call(ScriptEdits.current_code_edit())
			return true
	return false


## The CodeEdit a menu's item or shortcut is for: given as it is by the
## menus of Godot 4.6 and 4.7, in a Dictionary by later ones.
static func code_edit_of(target: Variant) -> CodeEdit:
	if target is Dictionary:
		return target.get("code_edit") as CodeEdit
	return target as CodeEdit


## Starts GDSuite's part of the menu once, with a small grey title, as the
## separators of Godot's menus have: an item, made a titled separator once
## the menu is built, in place of the plain one Godot puts before addons'.
static func start_section(plugin: EditorContextMenuPlugin, code_edit: CodeEdit) -> void:
	var frame := Engine.get_process_frames()
	if frame == _titled_frame:
		return
	_titled_frame = frame
	plugin.add_context_menu_item(SECTION, func(_target: Variant) -> void: pass)
	(func() -> void: _make_title(code_edit)).call_deferred()


static func _make_title(code_edit: CodeEdit) -> void:
	var editor: Node = code_edit
	for _level in 4:
		if editor.get_parent() != null:
			editor = editor.get_parent()
	for node: Node in editor.find_children("*", "PopupMenu", true, false):
		var menu := node as PopupMenu
		for index in menu.item_count:
			if menu.get_item_text(index) != SECTION or menu.is_item_separator(index):
				continue
			menu.set_item_as_separator(index, true)
			if index > 0 and menu.is_item_separator(index - 1):
				if menu.get_item_text(index - 1) == "":
					menu.remove_item(index - 1)
			menu.reset_size()
			return


## GDSuite's mark, the Check icon in the colour of the editor's text, for
## its Symbols dock: what tells it from Godot's own Rename Symbol.
static func mark_icon() -> Texture2D:
	var svg := Ui.CHECK_ICON.replace(
		'stroke="#fff"', 'stroke="#%s"' % Ui.text_color().to_html(false)
	)
	return Ui.svg_icon(svg)


static func has_godot_rename() -> bool:
	var version := Engine.get_version_info()
	return int(version.major) > 4 or (int(version.major) == 4 and int(version.minor) >= 8)


func _popup_menu(paths: PackedStringArray) -> void:
	if paths.is_empty():
		return
	var code_edit := Engine.get_main_loop().root.get_node_or_null(NodePath(paths[0])) as CodeEdit
	var script := ScriptEdits.current_path()
	if code_edit == null or not script.ends_with(".gd"):
		return
	var on_name := code_edit.get_word_under_caret() != ""
	if on_name and Settings.value(Settings.RENAME):
		start_section(self, code_edit)
		_add_item("Rename Symbol", _rename_shortcut, rename_requested.emit.bind(code_edit))
	if Settings.value(Settings.QUICK_FIXES) and problems_for.is_valid():
		_add_fixes(code_edit, script)


## An item with its shortcut, shown beside it, or without one when none is
## bound.
func _add_item(label: String, shortcut: Shortcut, action: Callable) -> void:
	if shortcut != null:
		add_context_menu_item_from_shortcut(label, shortcut)
	else:
		add_context_menu_item(label, func(_target: Variant) -> void: action.call())


func _add_fixes(code_edit: CodeEdit, script: String) -> void:
	var line := code_edit.get_caret_line() + 1
	var seen := {}
	for problem: Dictionary in problems_for.call(script):
		if int(problem.line) != line or problem.source != Problem.SOURCE_LINT:
			continue
		if seen.has(problem.rule):
			continue
		seen[problem.rule] = true
		start_section(self, code_edit)
		var act := func(_target: Variant, action: String) -> void:
			problem_action.emit(action, problem)
		if problem.get("fixable", false):
			add_context_menu_item('Fix "%s"' % problem.rule, act.bind("fix"))
		add_context_menu_item('Ignore "%s" on This Line' % problem.rule, act.bind("ignore_here"))
		add_context_menu_item('Turn Off "%s"' % problem.rule, act.bind("disable_rule"))
