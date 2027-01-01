"""The rules of tools/e2e_modes.py, without Godot."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
import e2e_modes
import features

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


class Order(unittest.TestCase):
    def test_the_longest_and_the_unknown_start_first(self):
        with tempfile.TemporaryDirectory() as folder:
            logs = Path(folder)
            for mode, seconds in {"canvas": 3, "tree": 12, "sprites": 9}.items():
                (logs / f"{mode}.result").write_text(f"{mode} exit=0 warn=0 {seconds}s\n")
            self.assertEqual(e2e_modes.longest(logs, ["canvas", "tree", "tileset", "sprites"]), ["tileset", "tree", "sprites", "canvas"])

    def test_a_seed_gives_its_own_order_of_the_same_modes(self):
        first, again, second = (e2e_modes.shuffled(seed, MODES) for seed in ("1", "1", "2"))
        self.assertEqual(first, again)
        self.assertNotEqual(first, second)
        self.assertEqual(sorted(first), sorted(MODES))


class Part(unittest.TestCase):
    def test_the_parts_hold_every_mode_once(self):
        parts = [e2e_modes.part(f"{number}/3", MODES) for number in (1, 2, 3)]
        self.assertEqual(sorted(sum(parts, [])), sorted(MODES))
        self.assertLessEqual(max(map(len, parts)) - min(map(len, parts)), 1)
        for wrong in ("4/3", "0/3", "-1/3", "1/999", "3", "/3", "a/3", ""):
            with self.subTest(wrong), self.assertRaises(SystemExit):
                e2e_modes.part(wrong, MODES)

    def test_the_readable_tests_are_shared_whole(self):
        shared = features.parts()
        self.assertEqual(sorted(test.name for tests in shared.values() for test in tests), sorted(test.name for test in features.all_features()))
        # One gesture more than a mode takes: a second mode, and both have about as many.
        tests = [features.Feature(str(number), "", [features.Step(["select", "."], ["."])] * gestures) for number, gestures in enumerate([features.MOST // 2, 1, *[1] * (features.MOST // 2)])]
        grown = features.parts({"un": tests, "deux": tests[:1]})
        self.assertEqual(list(grown), ["features-un-1", "features-un-2", "features-deux-1", features.CHAINS])
        one, two = (sum(test.gestures() for test in grown[f"features-un-{number}"]) for number in (1, 2))
        self.assertEqual((one + two, abs(one - two)), (features.MOST + 1, 1))
        self.assertEqual(e2e_modes.changed(["tests/features.py"], list(shared)), (list(shared), []))


if __name__ == "__main__":
    unittest.main()
