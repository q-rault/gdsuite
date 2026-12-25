"""The rules of preview_cache.py, without Godot."""
import os
from pathlib import Path
import socket
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import preview_cache as cache


class Copies(unittest.TestCase):
    def setUp(self):
        # A short path: a socket's cannot be long.
        folder = tempfile.TemporaryDirectory(dir="/private/tmp", prefix="swb-test.")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.project = self.root / "project"
        self.write("project.godot", "")
        self.write("a.tscn", '[gd_scene format=3 uid="uid://a"]\n')
        self.write("a.gd", "extends Node\n")

    def write(self, path, text):
        path = self.project / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def open(self, key="k"):
        scratch = Path(tempfile.mkdtemp(dir=self.root))
        state = cache.copy(self.project, scratch, self.root / "imports", key)
        return scratch, state

    def import_and_keep(self):
        scratch, _ = self.open()
        (scratch / "project/.godot").mkdir(exist_ok=True)
        (scratch / "import-output.log").write_text("WARNING: x\n")
        cache.save(self.project, scratch, self.root / "imports", "k")
        return scratch

    def test_what_needs_an_import(self):
        self.write("ignored/.gdignore", "")
        self.write("ignored/big.png", "1")
        self.import_and_keep()
        self.assertEqual(self.open()[1], "ready")
        self.assertEqual(self.open("other Godot")[1], "new")
        for path, text, state in [
            ("a.gd", "extends Node\nvar x = 1\n", "ready"),
            ("a.gd", "extends Node2D\n", "update"),
            ("a.gd", "extends Node\n", "ready"),
            ("a.tscn", '[gd_scene format=3 uid="uid://a"]\n[node]\n', "ready"),
            ("a.tscn", '[gd_scene format=3 uid="uid://b"]\n', "update"),
            ("a.tscn", '[gd_scene format=3 uid="uid://a"]\n', "ready"),
            ("notes.md", "x", "ready"),
            ("ignored/big.png", "2", "ready"),
            ("project.godot", "[x]\n", "update"),
        ]:
            self.write(path, text)
            self.assertEqual(self.open()[1], state, (path, text))

    def test_new_files_need_an_import(self):
        self.import_and_keep()
        self.write("b.gd", "")
        self.assertEqual(self.open()[1], "update")

    def test_a_session_cannot_change_the_kept_import(self):
        self.import_and_keep()
        scratch, _ = self.open()
        (scratch / "project/.godot/x").write_text("x")
        (scratch / "project/a.gd").write_text("x")
        scratch, state = self.open()
        self.assertEqual(state, "ready")
        self.assertFalse((scratch / "project/.godot/x").exists())
        self.assertEqual((self.project / "a.gd").read_text(), "extends Node\n")
        self.assertEqual((scratch / "import-output.log").read_text(), "WARNING: x\n")

    def test_settings_godot_wrote_come_back_until_the_project_changes_them(self):
        self.write("i.png", "")
        self.write("i.png.import", "old")
        scratch, _ = self.open()
        (scratch / "project/.godot").mkdir()
        (scratch / "import-output.log").write_text("")
        (scratch / "project/i.png.import").write_text("by Godot")
        cache.save(self.project, scratch, self.root / "imports", "k")
        read = lambda scratch: (scratch / "project/i.png.import").read_text()
        self.assertEqual(read(self.open()[0]), "by Godot")
        self.write("i.png.import", "mine")
        scratch, state = self.open()
        self.assertEqual((read(scratch), state), ("mine", "update"))

    def test_the_copy_leaves_out_links_outside_and_godot_folders(self):
        self.write("sub/.godot/x", "")
        self.write(".git/x", "")
        os.symlink("a.gd", self.project / "inside.gd")
        os.symlink("../outside", self.project / "outside")
        os.symlink("/private/tmp", self.project / "absolute")
        os.chflags(self.project / "a.gd", 2)
        self.addCleanup(os.chflags, self.project / "a.gd", 0)
        copy = self.open()[0] / "project"
        names = {str(path.relative_to(copy)) for path in copy.rglob("*")}
        self.assertEqual(names, {"project.godot", "a.tscn", "a.gd", "inside.gd", "sub"})
        (copy / "a.gd").write_text("writable")

    def test_a_socket_does_not_prevent_the_copy(self):
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(str(self.project / "s"))
            copy = self.open()[0] / "project"
        self.assertTrue((copy / "a.gd").is_file())

    def test_projects_that_are_gone_are_dropped(self):
        self.import_and_keep()
        entries = lambda: [path for path in (self.root / "imports").iterdir() if path.is_dir()]
        self.assertEqual(len(entries()), 1)
        self.project.rename(self.root / "moved")
        cache.prune(self.root / "imports")
        self.assertEqual(entries(), [])


if __name__ == "__main__":
    unittest.main()
