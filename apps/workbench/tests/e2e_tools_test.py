"""What the end-to-end modes keep for each other, and their times, without Godot."""
import io
import os
import shutil
from contextlib import redirect_stdout
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
EDITOR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EDITOR / "tools"))
import check_import
import e2e_times
import kept_shaders

# `check.sh unit` compiles it first.
KEPT_IMPORT = os.environ.get("WORKBENCH_KEPT_IMPORT") or str(EDITOR / ".build/target/release/kept-import")

# Lists what it is given to import, like Godot's cache, and counts its runs.
GODOT = '''#!/usr/bin/env python3
import os, sys
if "--version" in sys.argv:
    print("4.8")
    sys.exit()
project = sys.argv[sys.argv.index("--path") + 1]
names = sorted(name for name in os.listdir(project) if name != ".godot")
os.makedirs(project + "/.godot", exist_ok=True)
open(project + "/.godot/list", "w").write(" ".join(names))
open(os.path.dirname(os.path.abspath(__file__)) + "/runs", "a").write("x")
if "broken.gd" in names:
    print("ERROR: broken")
if "stop.gd" in names:
    sys.exit(3)
'''


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def write(self, path, text=""):
        path = self.root / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path


class Imports(Folder):
    def setUp(self):
        super().setUp()
        self.godot = self.write("godot", GODOT)
        self.godot.chmod(0o755)
        if os.name == "nt":
            # Windows does not run a script by its first line.
            self.godot = self.write("godot.bat", f'@"{sys.executable}" "%~dp0godot" %*')
        self.log = self.root / "import.log"

    def check(self, before, after):
        """What an import gives for AFTER, from a mode that began with BEFORE."""
        folder = Path(tempfile.mkdtemp(dir=self.root))
        for name, files in {"started": before, "project": after}.items():
            for path, text in {"project.godot": "", **files}.items():
                self.write(folder / name / path, text)
        said = io.StringIO()
        with redirect_stdout(said):
            check_import.main(folder / "started", folder / "project", self.root / "kept", str(self.godot), self.log, KEPT_IMPORT)
        return said.getvalue().strip(), (folder / "project/.godot/list").read_text()

    def runs(self):
        runs = self.root / "runs"
        count = len(runs.read_text()) if runs.exists() else 0
        runs.write_text("")
        return count

    def test_godot_imports_a_project_once_then_only_what_a_mode_changed(self):
        scene = {"a.tscn": "[gd_scene]\n"}
        self.assertEqual(self.check(scene, scene), ("IMPORT kept", "a.tscn project.godot"))
        self.assertEqual(self.runs(), 1)
        # An import reads nothing of the nodes of a scene.
        self.assertEqual(self.check(scene, {"a.tscn": "[gd_scene]\n[node]\n"})[0], "IMPORT kept")
        self.assertEqual(self.runs(), 0)
        self.assertEqual(self.check(scene, {**scene, "b.png": ""}), ("IMPORT by Godot of what changed", "a.tscn b.png project.godot"))
        self.assertEqual(self.runs(), 1)
        self.assertEqual(self.check(scene, {})[1], "project.godot")

    def test_a_damaged_import_is_made_again(self):
        scene = {"a.png": "", "b.png.import": "", "b.png": ""}
        self.check(scene, scene)
        [entry] = [path for path in (self.root / "kept").iterdir() if path.is_dir()]
        damages = {
            "a lost file": lambda: (entry / "godot/list").unlink(),
            "a lost folder": lambda: shutil.rmtree(entry / "godot"),
            "a cut file": lambda: (entry / "godot/list").write_text("a.p"),
            "a changed file": lambda: (entry / "godot/list").write_text((entry / "godot/list").read_text().replace("a", "o")),
            "a lost state": lambda: (entry / "state.json").write_text("{"),
        }
        for name, damage in damages.items():
            with self.subTest(name):
                self.runs()
                damage()
                for made in 1, 0:
                    self.assertEqual(self.check(scene, scene), ("IMPORT kept", "a.png b.png b.png.import project.godot"))
                    self.assertEqual(self.runs(), made)
        # Nothing of a damaged import goes into the new one: Godot keeps what it finds.
        self.write(entry / "godot/imported", "damaged")
        for _ in range(2):
            self.check(scene, scene)
            self.assertFalse((entry / "godot/imported").exists())

    def test_an_import_made_by_other_code_is_not_used(self):
        code = check_import.CODE
        self.addCleanup(setattr, check_import, "CODE", code)
        self.assertEqual({path.name for path in code}, {"check_import.py"})
        self.check({}, {})
        self.assertEqual(self.runs(), 1)
        check_import.CODE = (*code, self.write("changed.py", "x"))
        self.check({}, {})
        self.assertEqual(self.runs(), 1)

    def test_an_import_with_errors_says_them_each_time(self):
        broken = {"broken.gd": ""}
        for _ in range(2):
            self.assertEqual(self.check(broken, broken)[0], "IMPORT by Godot from scratch")
            self.assertIn("ERROR: broken", self.log.read_text())

    def test_an_import_that_fails_fails_the_mode(self):
        with self.assertRaises(SystemExit):
            self.check({}, {"stop.gd": ""})


class Shaders(Folder):
    def test_a_mode_gets_what_the_others_compiled_and_nothing_else(self):
        kept, first, second = (self.root / name for name in ("kept", "first", "second"))
        self.write(first / kept_shaders.DATA / "Game/shader_cache/Sky/a/b.cache", "sky")
        self.write(first / kept_shaders.DATA / "Game/logs/godot.log", "log")
        kept_shaders.main("take", kept, first)
        kept_shaders.main("give", kept, second)
        self.assertEqual([str(path.relative_to(second / kept_shaders.DATA)) for path in second.rglob("*") if path.is_file()], [os.path.join("Game", "shader_cache", "Sky", "a", "b.cache")])
        # Its own copy: another mode may be reading the kept one.
        self.write(second / kept_shaders.DATA / "Game/shader_cache/Sky/a/b.cache", "other")
        kept_shaders.main("give", kept, self.root / "third")
        self.assertEqual((self.root / "third" / kept_shaders.DATA / "Game/shader_cache/Sky/a/b.cache").read_text(), "sky")

    def test_a_damaged_shader_is_not_given_and_the_next_one_replaces_it(self):
        name = "Game/shader_cache/Sky/a/b.cache"
        kept, first = self.root / "kept", self.root / "first"
        given = self.write(first / kept_shaders.DATA / name, "sky")
        for damaged in b"", b"s", b"sky", b"sly" + b"0000":
            with self.subTest(damaged):
                kept_shaders.main("take", kept, first)
                (kept / name).write_bytes(damaged)
                home = Path(tempfile.mkdtemp(dir=self.root))
                kept_shaders.main("give", kept, home)
                self.assertFalse((home / kept_shaders.DATA / name).exists())
                kept_shaders.main("take", kept, first)
                kept_shaders.main("give", kept, home)
                self.assertEqual((home / kept_shaders.DATA / name).read_text(), "sky")
        # Godot refused the one it was given, and compiled it again.
        given.write_text("new sky")
        kept_shaders.main("take", kept, first)
        kept_shaders.main("give", kept, self.root / "last")
        self.assertEqual((self.root / "last" / kept_shaders.DATA / name).read_text(), "new sky")

    def test_nothing_is_kept_yet(self):
        kept_shaders.main("give", self.root / "kept", self.root / "home")
        self.assertFalse((self.root / "home").exists())


class Times(Folder):
    def test_a_part_ends_at_its_mark_and_a_missing_one_counts_in_the_next(self):
        for name, at in {"start": 10, "prepared": 12, "editor": 15, "ended": 20, "end": 21}.items():
            os.utime(self.write(f"mode.times/{name}"), (at, at))
        parts = e2e_times.parts(self.root / "mode.times")
        self.assertEqual({name: spent for name, spent in parts.items() if spent}, {"copy": 2, "editor": 3, "scenario": 5, "checks": 1, "total": 11})

    def test_a_mode_that_was_stopped_has_no_times(self):
        self.write("mode.times/start")
        self.assertIsNone(e2e_times.parts(self.root / "mode.times"))


if __name__ == "__main__":
    unittest.main()
