"""check.sh fails a mode during which a Godot took a Dock icon, whatever the logs. Without Godot:
the modes are programs that write what the engine library would. See shared::DOCK_REPORT."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

EDITOR = Path(__file__).resolve().parent.parent
MESSAGE = "Godot took a Dock icon while it started."


class Mode(unittest.TestCase):
    def run_mode(self, mode, report, code=0):
        """The result of a mode that writes `report`, and its log."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "tests").mkdir()
            shutil.copy(EDITOR / "check.sh", root)
            program = f'import os, sys\nopen(os.environ["WORKBENCH_DOCK_REPORT"], "a").write({report!r})\nsys.exit({code})\n'
            (root / "tests/session.py").write_text(program)
            (root / "tests/platformer.sh").write_text('#!/bin/sh\nexec python3 "$(dirname "$0")/session.py"\n')
            (root / "tests/platformer.sh").chmod(0o755)
            environment = {**os.environ, "WORKBENCH_CACHE": str(root / "cache")}
            subprocess.run([root / "check.sh", "_mode", mode], env=environment, check=True)
            logs = root / "cache/check"
            return (logs / f"{mode}.result").read_text(), (logs / f"{mode}.log").read_text()

    def test_no_mode_passes_with_a_dock_icon(self):
        # Neither writes the log of an editor here, as `session` never does.
        for mode in ("session", "start"):
            result, log = self.run_mode(mode, f"{MESSAGE}\n")
            self.assertIn("exit=1 ", result)
            self.assertIn(f"FAIL {MESSAGE}", log)

    def test_a_mode_without_one_keeps_its_own_result(self):
        self.assertIn("exit=0 ", self.run_mode("start", "")[0])
        self.assertIn("exit=3 ", self.run_mode("start", "", 3)[0])
        self.assertIn("exit=3 ", self.run_mode("start", f"{MESSAGE}\n", 3)[0])

    def test_a_script_that_stops_on_an_unset_variable_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "tests").mkdir()
            shutil.copy(EDITOR / "check.sh", root)
            (root / "tests/platformer.sh").write_text('#!/bin/sh\nset -eu\ntrap true EXIT\n"$nothing" checks\n')
            (root / "tests/platformer.sh").chmod(0o755)
            environment = {**os.environ, "WORKBENCH_CACHE": str(root / "cache")}
            subprocess.run([root / "check.sh", "_mode", "start"], env=environment, check=True)
            self.assertNotIn("exit=0 ", (root / "cache/check/start.result").read_text())


if __name__ == "__main__":
    unittest.main()
