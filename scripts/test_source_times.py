"""Offline checks for the reuse of a target folder."""
from contextlib import chdir
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import source_times


class SourceTimes(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.saved = str(Path(tmp.name) / "sources")
        repo = Path(tmp.name) / "repo"
        repo.mkdir()
        self.enterContext(chdir(repo))
        self.git("init", "-q")
        self.write("same/a.rs", "a")
        self.write("same/é b.rs", "b")
        self.write("other/changed.rs", "one")
        self.write("other/same.rs", "same")
        self.write("gone/file.rs", "x")
        self.write("gone/kept.rs", "x")
        self.commit()

    def git(self, *args):
        subprocess.check_call(["git", "-c", "user.name=Test", "-c", "user.email=test@example.org",
                               "-c", "commit.gpgsign=false", *args], stdout=subprocess.DEVNULL)

    def write(self, name, text):
        Path(name).parent.mkdir(exist_ok=True)
        Path(name).write_text(text)

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qm", "change")

    def old(self):
        return {path.as_posix() for path in Path().rglob("*")
                if ".git" not in path.parts and os.stat(path).st_mtime == source_times.PAST}

    def test_only_what_is_the_same_is_dated_in_the_past(self):
        source_times.save(self.saved)
        self.write("other/changed.rs", "two")
        self.write("new/file.rs", "new")
        Path("gone/file.rs").unlink()
        self.commit()
        self.assertEqual(source_times.restore(self.saved), {"other/changed.rs", "new/file.rs", "gone/file.rs"})
        self.assertEqual(self.old(), {"same", "same/a.rs", "same/é b.rs", "other/same.rs", "gone/kept.rs"})

    def test_a_file_back_to_what_was_built_is_the_same(self):
        source_times.save(self.saved)
        self.write("other/changed.rs", "two")
        self.commit()
        self.write("other/changed.rs", "one")
        self.commit()
        self.assertEqual(source_times.restore(self.saved), set())
        self.assertIn("other/changed.rs", self.old())

    def test_without_a_folder_every_file_stays_new(self):
        self.assertIsNone(source_times.restore(self.saved))
        self.assertEqual(self.old(), set())


if __name__ == "__main__":
    unittest.main()
