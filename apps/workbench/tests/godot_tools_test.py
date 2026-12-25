"""Tests of tools/godot_tools.py, on small lists."""
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
sys.dont_write_bytecode = True
import godot_tools as tools  # noqa: E402


def a_list(**changes):
    return {"docks": {"3D": ["Bake", "View > Grid"]}, "menus": ["Scene > Save"], "classes": {}, "settings": {}, "plugins": {"GridPlugin": "editor/grid.cpp"},
            "shortcuts": {"grid/show": {"name": "Show", "keys": "Key::G", "mac": "", "file": "editor/grid.cpp"}}, **changes}


GRID = {"name": "Grille", "domain": "3D", "state": "done", "tests": ["grid"], "godot": ["dock:3D", "dock:3D > View > *", "plugin:Grid*", "shortcut:grid/*"]}
REST = {"name": "Reste", "domain": "3D", "state": "missing", "godot": ["dock:3D > *", "menu:*"]}


class GodotTools(unittest.TestCase):
    def test_each_item_goes_to_the_most_precise_entry(self):
        owners, errors = tools.sort_items(tools.items(a_list()), [GRID, REST])
        self.assertEqual(errors, [])
        self.assertEqual(owners["dock:3D > View > Grid"]["name"], "Grille")
        self.assertEqual(owners["dock:3D > Bake"]["name"], "Reste")

    def test_what_is_in_no_entry_or_in_two_is_an_error(self):
        _, errors = tools.sort_items({"menu:Scene > Save"}, [GRID])
        self.assertIn("à classer : menu:Scene > Save", errors)
        self.assertTrue(any(error.startswith("ne désigne rien") for error in errors))
        _, errors = tools.sort_items({"menu:A"}, [{**REST, "godot": ["menu:A"]}, {**GRID, "godot": ["menu:A"]}])
        self.assertTrue(errors[0].startswith("classé deux fois"))

    def test_an_entry_cites_what_exists(self):
        errors = tools.check_tools([{**GRID, "tests": ["no-such-mode"], "commands": ["NoSuchCommand"]}, {**REST, "state": "partial"}])
        self.assertEqual(len(errors), 4, errors)
        self.assertEqual(tools.check_tools([{**GRID, "commands": ["ShowGrid"]}]), [])

    def test_a_partial_tool_says_which_items_are_not_there(self):
        partial = {**GRID, "state": "partial", "lacks": "le bouton", "without": ["dock:3D > View > *"]}
        owners, errors = tools.sort_items(tools.items(a_list()), [partial, REST])
        self.assertEqual(errors, [])
        self.assertEqual({name for name, tool in owners.items() if tools.we_have(name, tool)}, {"dock:3D", "plugin:GridPlugin", "shortcut:grid/show"})
        _, errors = tools.sort_items(tools.items(a_list()), [{**partial, "without": ["menu:*"]}, REST])
        self.assertTrue(errors[0].startswith("without ne désigne rien"))

    def test_names_keep_nothing_of_the_computer(self):
        self.assertEqual(tools.tidy("Command+Drag: Turn"), "Ctrl+Drag: Turn")
        self.assertIsNone(tools.tidy("100.0 %"))
        self.assertEqual(tools.tidy(" > Edit X"), "Edit X")

    def test_shortcuts_are_read_in_the_code(self):
        code = '''menu->add_item(ED_SHORTCUT("a/one", TTRC("One (1)"), KeyModifierMask::SHIFT | Key::A), ONE);
            ED_SHORTCUT("a/two", TTRC("Say \\"two\\""), Key::B);
            ED_SHORTCUT_OVERRIDE("a/two", "macos", Key::C);
            EditorPlugins::add_by_type<TwoPlugin>();'''
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "editor").mkdir()
            (Path(folder) / "editor/two.cpp").write_text(code)
            (Path(folder) / "editor/two.h").write_text("class TwoPlugin : public EditorPlugin {")
            data = tools.read_source(Path(folder))
        self.assertEqual(data["plugins"], {"TwoPlugin": "editor/two.cpp"})
        self.assertEqual(data["shortcuts"]["a/one"]["keys"], "KeyModifierMask::SHIFT | Key::A")
        self.assertEqual(data["shortcuts"]["a/two"], {"name": 'Say "two"', "keys": "Key::B", "mac": "Key::C", "file": "editor/two.cpp"})

    def test_another_godot_shows_what_to_look_at(self):
        old = a_list()
        new = a_list(menus=["Scene > Save", "Scene > New tool"], shortcuts={"grid/show": {**old["shortcuts"]["grid/show"], "keys": "Key::H"}})
        owners, _ = tools.sort_items(tools.items(old), [GRID, REST])
        report = tools.differences(old, new, owners, {"editor/grid.cpp": "link", "editor/other.cpp": "link"})
        for text in ("`menu:Scene > New tool`", "`Key::G` → `Key::H`", "**Grille** : [`editor/grid.cpp`](link)"):
            self.assertIn(text, report)
        self.assertNotIn("other.cpp", report)
        self.assertEqual(tools.differences(old, old, owners, {}), "")


if __name__ == "__main__":
    unittest.main()
