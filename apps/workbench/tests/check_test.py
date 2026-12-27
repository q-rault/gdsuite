"""check.sh fails a mode during which a Godot took a Dock icon, whatever the logs, and one that
stops before its end. Without Godot: the modes are programs that write what the engine library
would. See shared::DOCK_REPORT."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

EDITOR = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(EDITOR / "tools"))
import kept_shaders

# Windows does not run a script by its first line.
SHELL = ["bash"] if os.name == "nt" else []
MESSAGE = "Godot took a Dock icon while it started."


class Mode(unittest.TestCase):
    def run_mode(self, mode, report, code=0):
        """The result of a mode that writes `report`, and its log."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "tests").mkdir()
            shutil.copy(EDITOR / "check.sh", root)
            shutil.copytree(EDITOR / "tools", root / "tools")
            program = f'import os, sys\nopen(os.environ["WORKBENCH_DOCK_REPORT"], "a").write({report!r})\nprint("MODE PASSED")\nsys.exit({code})\n'
            (root / "tests/session.py").write_text(program)
            (root / "tests/platformer.sh").write_text('#!/bin/sh\nexec python3 "$(dirname "$0")/session.py"\n')
            (root / "tests/platformer.sh").chmod(0o755)
            environment = {**os.environ, "WORKBENCH_CACHE": str(root / "cache")}
            subprocess.run([*SHELL, root / "check.sh", "_mode", mode], env=environment, check=True)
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

    def run_script(self, lines):
        """The result of a mode whose script has these lines, then what platformer.sh ends with."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "tests").mkdir()
            shutil.copy(EDITOR / "check.sh", root)
            whole = (EDITOR / "tests/platformer.sh").read_text()
            passed = whole[whole.index("passed() {"):].split("}\n")[0] + "}\n"
            (root / "tests/platformer.sh").write_text(f"#!/bin/sh\nset -eu\n{passed}trap true EXIT\n{lines}\npassed\n")
            (root / "tests/platformer.sh").chmod(0o755)
            shutil.copytree(EDITOR / "tools", root / "tools")
            environment = {**os.environ, "WORKBENCH_CACHE": str(root / "cache")}
            subprocess.run([*SHELL, root / "check.sh", "_mode", "start"], env=environment, check=True)
            self.kept = list(root.glob("cache/shaders-tests/**/*.cache"))
            return (root / "cache/check/start.result").read_text()

    def test_shaders_are_kept_only_after_a_mode_that_passed(self):
        folder = f'"$HOME/{kept_shaders.DATA}/Game/{kept_shaders.FOLDER}"'
        shader = f"mkdir -p {folder}\necho half > {folder}/a.cache"
        self.run_script(shader)
        self.assertEqual(len(self.kept), 1)
        self.run_script(f"{shader}\nexit 0")
        self.assertEqual(self.kept, [])
        self.run_script(f'{shader}\necho icon > "$WORKBENCH_DOCK_REPORT"')
        self.assertEqual(self.kept, [])

    def test_a_script_that_stops_before_its_end_fails(self):
        self.assertIn("exit=0 ", self.run_script("true"))
        for early in ('"$nothing" checks', '{ "$nothing" checks; } > /dev/null 2>&1', ': "${nothing:?no project}"', "if true; then )", "exit 0"):
            with self.subTest(early):
                self.assertNotIn("exit=0 ", self.run_script(early))


class Patience(unittest.TestCase):
    def test_only_a_whole_number_multiplies_the_limits(self):
        def run(patience):
            with tempfile.TemporaryDirectory() as folder:
                environment = {**os.environ, "WORKBENCH_CACHE": folder, "WORKBENCH_PATIENCE": patience}
                return subprocess.run([*SHELL, EDITOR / "check.sh", "leftovers"], env=environment, capture_output=True, text=True)

        for right in ("", "1", "3", "10"):
            with self.subTest(right):
                self.assertNotIn("WORKBENCH_PATIENCE", run(right).stderr)
        for wrong in ("abc", "1.5", "0", "-1", "03", " 2", "99999"):
            with self.subTest(wrong):
                told = run(wrong)
                self.assertEqual(told.returncode, 2)
                self.assertIn(f"from 1 to 9999, not '{wrong}'", told.stderr)


class Part(unittest.TestCase):
    def test_a_part_that_does_not_exist_is_refused(self):
        """Neither every mode instead, nor a report without a failure."""
        with tempfile.TemporaryDirectory() as folder:
            environment = {**os.environ, "WORKBENCH_CACHE": folder}
            for asked in (["e2e", "--part", "10/9"], ["e2e", "--part"], ["report", os.devnull, folder, "10/9"]):
                with self.subTest(asked):
                    told = subprocess.run([*SHELL, EDITOR / "check.sh", *asked], env=environment, capture_output=True, text=True, timeout=60)
                    self.assertEqual(told.returncode, 2, told.stdout + told.stderr)
                    self.assertIn("no part", told.stderr)


class RemovedSession(unittest.TestCase):
    @unittest.skipIf(sys.platform == "darwin", "macOS removes the folder in one go")
    def test_a_folder_that_fills_again_is_removed_in_the_end(self):
        """`rm` fails at first, as when Mesa still writes, under `set -e` in the exit trap."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "session").mkdir()
            script = '''set -eu
. "$editor/tools/system.sh"
sleep() { :; }
rm() { echo x >> "$count"; [ "$(wc -l < "$count")" -gt 2 ] && command rm "$@"; }
trap "remove_session '$1'" EXIT
'''
            environment = {**os.environ, "editor": str(EDITOR), "count": str(root / "count")}
            subprocess.run(["bash", "-c", script, "bash", root / "session"], env=environment, check=True)
            self.assertFalse((root / "session").exists())


class Cells(unittest.TestCase):
    def test_an_error_that_godot_prints_fails_the_mode(self):
        """The script of the mode, with an editor that only prints."""
        steps = "".join(f"CELLS {step} PASS\n" for step in "PAINT SHAPES PATTERN PICKER MESHES HISTORY".split())
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            shutil.copytree(EDITOR / "tests", root / "editor/tests")
            shutil.copytree(EDITOR / "tools", root / "editor/tools")
            (root / "source").mkdir()
            (root / "source/project.godot").write_text("[rendering]\n")
            for name, code in {"editor/open.sh": 'cat "$SAYS"', "Godot.app/Contents/MacOS/Godot": "exit 3"}.items():
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(f"#!/bin/sh\n{code}\n")
                (root / name).chmod(0o755)
            environment = {**os.environ, "GODOT_APP": str(root / "Godot.app"), "WORKBENCH_ISOLATED": "1", "SAYS": str(root / "says")}
            for said, found in (("", False), ("ERROR: The cell is gone.\n", True)):
                (root / "says").write_text(steps + said)
                run = subprocess.run([*SHELL, root / "editor/tests/platformer.sh", root / "source", "cells"], env=environment, capture_output=True, text=True)
                self.assertEqual("Godot reported errors" in run.stdout, found, run.stdout + run.stderr)


class Lint(unittest.TestCase):
    def lint(self, code):
        """The real Clippy, told to colour as on CI, on a small host with this code."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            shutil.copy(EDITOR / "check.sh", root)
            shutil.copytree(EDITOR / "tools", root / "tools")
            (root / "tests").mkdir()
            (root / "tests/unnamed-controls.txt").touch()
            (root / "host/src").mkdir(parents=True)
            (root / "host/src/main.rs").write_text(code)
            (root / "open.sh").write_text("#!/bin/sh\n")
            (root / "open.sh").chmod(0o755)
            host = root / "cache/build/host"
            (host / "src").mkdir(parents=True)
            (host / "Cargo.toml").write_text('[package]\nname = "host"\nversion = "0.1.0"\nedition = "2024"\n[features]\ntesting = []\n[workspace]\n')
            (host / "Cargo.lock").write_text('version = 4\n\n[[package]]\nname = "host"\nversion = "0.1.0"\n')
            (host / "src/main.rs").write_text(code)
            environment = {**os.environ, "WORKBENCH_CACHE": str(root / "cache"), "CARGO_TERM_COLOR": "always"}
            return subprocess.run([*SHELL, root / "check.sh", "lint"], env=environment, capture_output=True, text=True)

    def test_a_warning_counts_when_cargo_colours_its_output(self):
        clean = self.lint("fn main() {}\n")
        self.assertEqual(clean.returncode, 0, clean.stdout + clean.stderr)
        warned = self.lint("fn main() {\n    let unused = 1;\n}\n")
        self.assertEqual(warned.returncode, 1, warned.stdout + warned.stderr)
        self.assertIn("warnings in the editor", warned.stdout)

    def test_an_unnamed_control_fails_lint(self):
        run = self.lint('fn main() {\n    div().child(div().children(self.point_of("child", cx))).on_click(click);\n}\n')
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn("host/src/main.rs:2: clickable control has no test name", run.stderr)


if __name__ == "__main__":
    unittest.main()
