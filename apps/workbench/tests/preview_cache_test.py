"""The rules of preview_cache.py, without Godot."""
import os
from pathlib import Path
import shutil
import socket
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import preview_cache as cache


class Copies(unittest.TestCase):
    def setUp(self):
        # A short path: a socket's cannot be long.
        folder = tempfile.TemporaryDirectory(dir=os.environ.get("WORKBENCH_TEMPORARY") or os.path.realpath("/tmp"), prefix="swb-test.")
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

    def test_a_damaged_import_is_made_again(self):
        def damage(change):
            scratch, state = self.open()
            if state == "new":
                (scratch / "project/.godot/imported").mkdir(parents=True)
                (scratch / "project/.godot/imported/a.ctex").write_text("image")
                (scratch / "import-output.log").write_text("")
                cache.save(self.project, scratch, self.root / "imports", "k")
            self.assertEqual(self.open()[1], "ready")
            [entry] = [path for path in (self.root / "imports").iterdir() if path.is_dir()]
            change(entry / "godot/imported/a.ctex")
            scratch, state = self.open()
            self.assertEqual(state, "new")
            self.assertFalse((scratch / "project/.godot").exists())

        damage(lambda file: file.write_text(""))
        damage(lambda file: file.write_text("other"))
        damage(lambda file: file.unlink())
        damage(lambda file: file.with_name("b.ctex").write_text(""))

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

    @unittest.skipIf(os.name == "nt", "Windows lets only an administrator make links")
    def test_the_copy_leaves_out_links_outside_and_godot_folders(self):
        self.write("sub/.godot/x", "")
        self.write(".git/x", "")
        os.symlink("a.gd", self.project / "inside.gd")
        os.symlink("../outside", self.project / "outside")
        os.symlink("/private/tmp", self.project / "absolute")
        # Locked, as in the Finder: only macOS has it.
        if hasattr(os, "chflags"):
            os.chflags(self.project / "a.gd", 2)
            self.addCleanup(os.chflags, self.project / "a.gd", 0)
        copy = self.open()[0] / "project"
        names = {path.relative_to(copy).as_posix() for path in copy.rglob("*")}
        self.assertEqual(names, {"project.godot", "a.tscn", "a.gd", "inside.gd", "sub"})
        (copy / "a.gd").write_text("writable")

    @unittest.skipUnless(hasattr(socket, "AF_UNIX"), "Python has no such socket on Windows")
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

    def test_forget(self):
        scratch = self.import_and_keep()
        # macOS may delete it under a session left open for days.
        (scratch / "entry").unlink()
        cache.main("forget", self.project, self.root / "imports", scratch)
        self.assertEqual(self.open()[1], "new")


class ByContent(Copies):
    """As the end-to-end tests use it: a new copy of the same files each time."""

    def setUp(self):
        patch = mock.patch.object(cache, "BY_CONTENT", True)
        patch.start()
        self.addCleanup(patch.stop)
        super().setUp()

    def entries(self):
        return {path.name for path in (self.root / "imports").iterdir() if path.is_dir()}

    def move(self):
        """The same content in another folder, with other dates."""
        moved = Path(tempfile.mkdtemp(dir=self.root)) / "project"
        shutil.copytree(self.project, moved, copy_function=shutil.copyfile)
        shutil.rmtree(self.project)
        self.project = moved

    def test_another_folder_with_the_same_content(self):
        self.import_and_keep()
        self.move()
        self.assertEqual(self.open()[1], "ready")
        self.assertEqual(self.open("other Godot")[1], "new")

    def test_what_needs_an_import(self):
        self.import_and_keep()
        # The same size: only the content tells.
        self.write("a.gd", "extends Nodf\n")
        self.assertEqual(self.open()[1], "new")
        self.write("a.gd", "extends Node\n")
        self.assertEqual(self.open()[1], "ready")

    def test_new_files_need_an_import(self):
        self.import_and_keep()
        self.write("b.gd", "")
        self.assertEqual(self.open()[1], "new")

    def test_settings_godot_wrote_come_back_until_the_project_changes_them(self):
        self.write("i.png", "")
        self.write("i.png.import", "old")
        scratch, _ = self.open()
        (scratch / "project/.godot").mkdir()
        (scratch / "import-output.log").write_text("")
        (scratch / "project/i.png.import").write_text("by Godot")
        cache.save(self.project, scratch, self.root / "imports", "k")
        self.move()
        self.assertEqual((self.open()[0] / "project/i.png.import").read_text(), "by Godot")

    def test_forget(self):
        self.import_and_keep()
        scratch, state = self.open()
        self.assertEqual(state, "ready")
        # The editor saved before it failed: the entry it opened on still goes.
        self.write("a.gd", "extends Node2D\n")
        cache.main("forget", self.project, self.root / "imports", scratch)
        self.assertEqual(self.entries(), set())

    def test_projects_that_are_gone_are_dropped(self):
        """Not here: a test's copy goes away, the next one holds the same."""
        self.import_and_keep()
        shutil.rmtree(self.project)
        cache.prune(self.root / "imports")
        self.assertEqual(len(self.entries()), 1)

    def test_the_entries_unused_for_longest_are_dropped(self):
        def keep(key):
            scratch, state = self.open(key)
            (scratch / "project/.godot").mkdir(exist_ok=True)
            (scratch / "import-output.log").write_text("")
            before = self.entries()
            cache.save(self.project, scratch, self.root / "imports", key)
            (name,) = self.entries() - before
            return self.root / "imports" / name

        with mock.patch.object(cache, "KEPT_BY_CONTENT", 2):
            old, used = keep("old"), keep("used")
            os.utime(old, (1, 1))
            os.utime(used, (0, 0))
            # A hit counts as a use.
            self.assertEqual(self.open("used")[1], "ready")
            new = keep("new")
        self.assertEqual(self.entries(), {used.name, new.name})


if __name__ == "__main__":
    unittest.main()
