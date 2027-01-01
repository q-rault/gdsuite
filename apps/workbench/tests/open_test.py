"""Which build open.sh runs, with programs that only say what they are."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

EDITOR = Path(__file__).resolve().parent.parent
# Windows does not run a script by its first line.
SHELL = ["bash"] if os.name == "nt" else []
LEFT = {"WORKBENCH_HEADLESS": "1", "WORKBENCH_DEMO_DIR": "/nowhere"}


class Opened(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.program("Godot.app/Contents/MacOS/Godot", "echo 4.8.stable")
        says = 'echo "{} $* [${{WORKBENCH_HEADLESS-}}] [${{WORKBENCH_DEMO_DIR-}}]"'
        app = "GDSuite Workbench.app/Contents/MacOS/gdsuite-workbench"
        self.program(f"cache/{app}", says.format("users"))
        self.program(f"cache/demo/{app}", says.format("test"))

    def program(self, name, script):
        path = self.root / name
        path.parent.mkdir(parents=True)
        path.write_text(f"#!/bin/sh\n{script}\n")
        path.chmod(0o755)

    def open(self, *arguments, **environment):
        env = {
            **os.environ, "WORKBENCH_STEP": "prebuilt", **environment,
            "WORKBENCH_CACHE": str(self.root / "cache"),
            "CARGO_TARGET_DIR": str(self.root / "target"),
            "GODOT_APP": str(self.root / "Godot.app"),
        }
        run = subprocess.run([*SHELL, EDITOR / "open.sh", *arguments], env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        return run.stdout.strip()

    def test_a_normal_launch_ignores_what_tests_set(self):
        self.assertEqual(self.open("--start", **LEFT), "users --start [] []")
        self.assertEqual(self.open(**LEFT), "users --start [] []")

    def test_only_the_first_argument_picks_the_test_build(self):
        self.assertEqual(self.open("--test", "--start", "new", **LEFT), "test --start new [1] [/nowhere]")

    def test_a_source_that_left_the_repository_leaves_the_build(self):
        build = self.root / "cache/build"
        gone = [build / folder / "gone.rs" for folder in ("engine/src", "kept_import/src", "shared/src", "host/src")]
        for path in gone:
            path.parent.mkdir(parents=True)
            path.touch()
        self.open("--start", WORKBENCH_STEP="sources", GODOT_APP=str(self.root / "no-godot"))
        self.assertEqual([path for path in gone if path.exists()], [])
        for path in "Cargo.toml", "host/Cargo.toml", "host/src/main.rs", "host/icons", "engine/src/lib.rs":
            self.assertTrue((build / path).exists(), path)


if __name__ == "__main__":
    unittest.main()
