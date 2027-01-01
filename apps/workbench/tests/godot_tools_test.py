"""Tests of tools/godot_tools.py, on small lists."""
import sys
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
sys.dont_write_bytecode = True
import godot_tools as tools  # noqa: E402
from features import Action  # noqa: E402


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
        errors = tools.check_tools([{**GRID, "tests": ["no-such-mode"]}, {**REST, "state": "partial"}])
        self.assertEqual(len(errors), 3, errors)
        self.assertEqual(tools.check_tools([GRID]), [])

    def test_a_gesture_gives_its_action_with_arguments(self):
        known = tools.features.actions()
        gives = lambda step, *selected: tools.features.read_step(step, known).as_action(selected)
        self.assertEqual(gives("rename Porte", "Mur"), {"action": "rename", "node": "Mur", "name": "Porte"})
        self.assertEqual(gives("drag Mur Maison"), {"action": "reparent", "node": "Mur", "parent": "Maison"})
        self.assertEqual(gives("set wait_time 2.5", "A"), {"action": "set_property", "node": "A", "property": "wait_time", "value": 2.5})
        self.assertEqual(gives("set mesh›size 1,2,3", "A")["value"], [1, 2, 3])
        self.assertEqual(gives("new mesh BoxMesh", "A"), {"action": "set_property", "node": "A", "property": "mesh", "value": {"new": "BoxMesh"}})
        self.assertEqual(gives("choose mesh a/mur.tres", "A")["value"], {"file": "res://a/mur.tres"})
        self.assertIsNone(gives("clear mesh", "A")["value"])
        self.assertEqual(gives("place position 1,2,-3.5", "A"), {"action": "transform", "node": "A", "position": [1, 2, -3.5]})
        self.assertEqual(gives("place rotation 30", "A"), {"action": "transform", "node": "A", "rotation": 30})
        self.assertEqual(gives("run Duplicate", "A", "B"), {"action": "duplicate", "nodes": ["A", "B"]})
        self.assertEqual(gives("run Delete", "A"), {"action": "delete", "nodes": ["A"]})
        self.assertIsNone(gives("run Save", "Mur"))
        self.assertIsNone(gives("rename Porte", "Mur", "Lampe"))

    def test_the_list_of_actions_agrees_with_what_we_have(self):
        owners, _ = tools.sort_items(tools.items(a_list()), [GRID, {**REST, "state": "declined"}])
        whole = Action("Grille", "3D", ("dock:3D", "dock:3D > View > *", "plugin:Grid*", "shortcut:grid/*"), command="ShowGrid", keys="g", mac="g", tests=("grid",))
        tests = [tools.features.Feature("Un test", "3D")]
        self.assertEqual(tools.check_actions([whole], owners, tests), [])

        def problem(text, *actions, owners=owners):
            errors = tools.check_actions(actions, owners, tests)
            self.assertTrue(any(text in error for error in errors), errors)

        problem("n’existe pas", replace(whole, command="NoSuchCommand"))
        problem("n’existe pas", replace(whole, tests=("no-such-mode",)))
        problem("ses deux touches", replace(whole, mac=""))
        problem("ne désigne rien", replace(whole, godot=(*whole.godot, "menu:Nowhere")))
        problem("est déjà dans", whole, replace(whole, name="Encore"))
        problem("ont le nom", whole, replace(whole, godot=()))
        problem("rien ne dit de quel domaine", replace(whole, group="2D", godot=()))
        other, _ = tools.sort_items(tools.items(a_list()), [GRID, {**REST, "domain": "2D"}])
        problem("est du domaine 2D, et son groupe de 3D", whole, replace(whole, name="Bake", godot=("dock:3D > Bake",)), owners=other)
        problem("aucune fonction pour shortcut:grid/show", replace(whole, godot=whole.godot[:3]))
        absent, _ = tools.sort_items(tools.items(a_list()), [{**GRID, "state": "missing"}, REST])
        problem("n’avons aucun", whole, owners=absent)

    def test_a_function_counts_once_whatever_leads_to_it(self):
        owners, _ = tools.sort_items(tools.items(a_list()), [GRID, REST])
        show = Action("Montrer", "3D", ("dock:3D > View > Grid", "shortcut:grid/show"), command="ShowGrid")
        bake, bare = Action("Cuire", "3D", ("dock:3D > Bake",)), Action("Panneau", "3D", ("dock:3D",))
        ours = Action("En plus", "3D", ())
        test = tools.features.Feature("Un test", "3D", [tools.features.Step(["run", "ShowGrid"], [], show)])
        row = lambda test: next(line for line in tools.functions_table(owners, [test], [show, bake, bare, ours]) if line.startswith("| 3D |"))
        self.assertEqual(row(test), "| 3D | 3 | 1 | 0 | 0 | 1 | 1 |")
        self.assertEqual(row(replace(test, differs="autrement")), "| 3D | 3 | 0 | 1 | 0 | 1 | 1 |")
        self.assertEqual(row(replace(test, refused=True)), "| 3D | 3 | 0 | 0 | 0 | 2 | 1 |")

    def test_a_table_is_read_or_refused(self):
        known = [Action("Dupliquer", "", (), command="Duplicate", replay="dock 16"), Action("Renommer", "", (), command="Rename", verb="rename", replay="dock 8"),
            Action("Cadrer", "", (), command="Frame"), Action("Instancier", "", (), drag="scene")]

        def read(row, rest=""):
            with tempfile.TemporaryDirectory() as folder:
                path = Path(folder, "domaine.md")
                path.write_text(f"# Domaine\n\n{tools.features.HEAD}\n| --- | --- | --- |\n{row}\n\n{rest}", encoding="utf-8")
                return tools.features.read(path, known)

        [test] = read("| Copier A | `select A B` `run Duplicate` `rename C` | identique |")
        self.assertEqual((test.domain, test.name, test.refused, test.differs), ("Domaine", "Copier A", False, ""))
        self.assertEqual([action.name for action in test.actions()], ["Dupliquer", "Renommer"])
        self.assertEqual(test.steps[-1].answer, "C")
        self.assertEqual(read("| Poser | `drag a.tscn A` | refusé |")[0].actions(), [known[3]])
        gap = "### Un\n\n```diff\n- A2: Node\n```\n"
        [test] = read("| Un | `menu A Duplicate` | refusé, écart : son nom |", gap)
        self.assertEqual((test.refused, test.differs, test.gap), (True, "son nom", ["- A2: Node"]))
        for row, rest in (("| Un | `saute A` | identique |", ""), ("| Un | `select A` | identique |", ""), ("| Un | `run Nothing` | identique |", ""),
                ("| Un | `run Frame` | identique |", ""), ("| Un | `run Duplicate` | presque |", ""), ("| Un | `run Duplicate` | écart : son nom |", ""),
                ("| Un | `run Duplicate` | identique |", gap), ("| Deux | `run Duplicate` | identique |", gap), ("| Un | `run Duplicate` | identique |\n" * 2, "")):
            self.assertRaises(ValueError, read, row.strip(), rest)

    def test_a_result_is_judged(self):
        def judge(before, ours, theirs, answer="", **test):
            return tools.features.judge(tools.features.Feature("Un", "", **test), before, ours, theirs, answer, lambda one, other: f"{one}{other}")

        self.assertEqual(judge(["a"], ["b"], ["b"]), [])
        # The same on both sides, because nothing happened on either.
        self.assertEqual(judge(["a"], ["a"], ["a"]), [f"{tools.features.NOTHING}, ni ici ni dans Godot"])
        self.assertEqual(len(judge(["a"], ["a"], ["b"])), 2)
        self.assertEqual(len(judge(["a"], ["b"], ["c"])), 1)
        self.assertEqual(len(judge(["a"], ["b"], ["b"], "Non")), 1)
        self.assertEqual(judge(["a"], ["a"], ["a"], "Non", refused=True), [])
        self.assertEqual(len(judge(["a"], ["a"], ["b"], refused=True)), 1)
        gap = {"differs": "son nom", "gap": ["['c']['b']"]}
        self.assertEqual(judge(["a"], ["b"], ["c"], **gap), [])
        self.assertEqual(len(judge(["a"], ["b"], ["b"], **gap)), 1)
        self.assertEqual(len(judge(["a"], ["b"], ["d"], **gap)), 1)
        self.assertEqual(len(judge(["a"], ["a"], ["c"], differs="son nom", gap=["['c']['a']"])), 1)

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
