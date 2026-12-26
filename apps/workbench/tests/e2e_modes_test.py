"""The rules of tools/e2e_modes.py, without Godot."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
import e2e_modes

MODES = ["inspector", "canvas", "canvas-edit", "tileset", "tree", "sprites", "godot-tree", "godot-sprites"]


class Changed(unittest.TestCase):
    def pick(self, *paths):
        return e2e_modes.changed(paths, MODES)

    def test_a_file_or_its_folder_names_the_modes_in_both_interfaces(self):
        self.assertEqual(self.pick("host/src/sprites/cutter.rs"), (["sprites", "godot-sprites"], []))
        self.assertEqual(self.pick("tests/reopen_tree.gd"), (["tree", "godot-tree"], []))

    def test_other_spellings(self):
        self.assertEqual(self.pick("host/src/verify/tree_tools.rs"), (["tree", "godot-tree"], []))
        self.assertEqual(self.pick("host/src/tile_set/views.rs"), (["tileset"], []))

    def test_a_name_also_runs_the_modes_it_starts(self):
        self.assertEqual(self.pick("host/src/verify/canvas.rs")[0], ["canvas", "canvas-edit"])
        self.assertEqual(self.pick("host/src/verify/canvas_edit.rs")[0], ["canvas-edit"])

    def test_shared_files_are_listed(self):
        self.assertEqual(self.pick("host/src/main.rs", "host/src/tree_tools.rs"), (["tree", "godot-tree"], ["host/src/main.rs"]))

    def test_shared_files_alone_run_everything(self):
        self.assertEqual(self.pick("host/src/main.rs"), (MODES, ["host/src/main.rs"]))

    def test_documentation_runs_nothing(self):
        self.assertEqual(self.pick("docs/limites.md", "AGENTS.md"), ([], []))


class Failed(unittest.TestCase):
    def test_what_failed_or_was_stopped(self):
        with tempfile.TemporaryDirectory() as folder:
            logs = Path(folder)
            for mode, result in {"canvas": "canvas exit=0 warn=0 9s\n", "tree": "tree exit=1 warn=0 9s\n", "sprites": None}.items():
                (logs / f"{mode}.log").touch()
                if result:
                    (logs / f"{mode}.result").write_text(result)
            self.assertEqual(e2e_modes.failed(logs, MODES), ["tree", "sprites"])


if __name__ == "__main__":
    unittest.main()
