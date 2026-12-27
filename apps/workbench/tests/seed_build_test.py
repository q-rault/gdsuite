"""The rules of tools/seed_build.py, without Cargo."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
TOOLS = Path(__file__).resolve().parent.parent / "tools"
sys.path.insert(0, str(TOOLS))
import seed_build

fcntl = seed_build.fcntl


@unittest.skipUnless(fcntl, "on Windows, Cargo compiles everything")
class Seeds(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.target = self.root / "new/.build/target"

    def built(self, name, when):
        """An editor directory whose build finished at `when`."""
        target = self.root / name / ".build/target"
        (target / "release").mkdir(parents=True)
        (target / "release/.cargo-lock").touch()
        host = target / "release/gdsuite-workbench"
        host.write_text(name)
        os.utime(host, (when, when))
        return self.root / name

    def seed(self, *editors):
        return seed_build.seed(self.target, seed_build.sources(editors))

    def test_takes_the_most_recent_build_with_its_dates(self):
        old, recent = self.built("old", 1000), self.built("recent", 2000)
        self.assertEqual(self.seed(old, recent), recent / ".build/target")
        host = self.target / "release/gdsuite-workbench"
        self.assertEqual((host.read_text(), host.stat().st_mtime), ("recent", 2000))
        self.assertEqual([path.name for path in self.target.parent.iterdir()], ["target"])

    def test_skips_a_build_that_cargo_is_writing(self):
        old, busy = self.built("old", 1000), self.built("busy", 2000)
        with open(busy / ".build/target/release/.cargo-lock") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            self.assertEqual(self.seed(old, busy), old / ".build/target")

    def test_leaves_an_existing_target_alone(self):
        self.target.mkdir(parents=True)
        self.assertIsNone(self.seed(self.built("other", 1000)))
        self.assertEqual(list(self.target.iterdir()), [])

    def test_without_a_finished_build(self):
        (self.root / "unfinished/.build/target/release").mkdir(parents=True)
        self.assertIsNone(self.seed(self.root / "unfinished", self.root / "missing"))
        self.assertFalse(self.target.exists())

    def test_finds_the_same_directory_in_the_other_worktrees(self):
        repo, other = self.root / "repo", self.root / "other"
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t", "-C", str(repo)]
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        subprocess.run([*git, "commit", "-q", "--allow-empty", "-m", "x"], check=True)
        subprocess.run([*git, "worktree", "add", "-q", str(other)], check=True, capture_output=True)
        editor = other / "apps/workbench"
        editor.mkdir(parents=True)
        self.assertEqual(seed_build.worktrees(editor), [repo / "apps/workbench"])

    def test_the_demo_build_starts_from_the_normal_one(self):
        editor = self.built("editor", 1000)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        demo = editor / ".build/target-demo"
        subprocess.run([sys.executable, str(TOOLS / "seed_build.py"), str(editor), str(demo)], check=True, capture_output=True)
        self.assertEqual((demo / "release/gdsuite-workbench").read_text(), "editor")

    def test_compiles_our_code_again_and_keeps_the_rest(self):
        """The clone comes from a build of other code, finished after this code was written."""
        code = {
            "Cargo.toml": '[workspace]\nmembers = ["host", "ours"]\nresolver = "2"\n',
            "host/Cargo.toml": '[package]\nname = "gdsuite-workbench"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\nours = { path = "../ours" }\n',
            "host/src/main.rs": 'fn main() { println!("{}", ours::NAME) }\n',
            "ours/Cargo.toml": '[package]\nname = "ours"\nversion = "0.1.0"\nedition = "2021"\n',
        }
        for name in "new", "other":
            for path, text in {**code, "ours/src/lib.rs": f'pub const NAME: &str = "{name}";\n'}.items():
                path = self.root / name / path
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
                os.utime(path, (1000, 1000))

        def build(name):
            command = ["cargo", "build", "--release", "--offline", "--target-dir", str(self.root / name / ".build/target")]
            environment = {key: value for key, value in os.environ.items() if key != "CARGO_TARGET_DIR"}
            subprocess.run(command, cwd=self.root / name, env=environment, check=True, capture_output=True)
            program = self.root / name / ".build/target/release/gdsuite-workbench"
            return subprocess.run([program], check=True, capture_output=True, text=True).stdout.strip()

        self.assertEqual(build("other"), "other")
        # Stands for a dependency from outside.
        kept = self.root / "other/.build/target/release/build/outside"
        kept.mkdir(parents=True, exist_ok=True)
        # As in a target directory that Cargo did not create.
        (self.root / "other/.build/target/CACHEDIR.TAG").unlink()
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=self.root / "new", check=True, capture_output=True)
        manifest = self.root / "new/Cargo.toml"
        self.assertIsNotNone(seed_build.seed(self.target, seed_build.sources([self.root / "other"]), [manifest]))
        self.assertTrue((self.target / "release/build/outside").is_dir())
        self.assertEqual(build("new"), "new")

        # A target directory cloned before that rule: once, then Cargo keeps what it compiled.
        (self.target / "release/gdsuite-workbench").write_text("")
        tool = [sys.executable, str(TOOLS / "seed_build.py"), str(self.root / "new"), str(self.target), str(manifest)]
        for left in False, True:
            subprocess.run(tool, check=True)
            self.assertEqual(any(self.target.glob("release/build/ours")), left)
            self.assertTrue((self.target / "release/build/outside").is_dir())
            self.assertEqual(build("new"), "new")

    def test_drops_a_clone_whose_own_code_it_cannot_tell(self):
        other = self.built("other", 1000)
        self.assertIsNone(seed_build.seed(self.target, seed_build.sources([other]), [self.root / "missing.toml"]))
        self.assertEqual(list(self.target.parent.iterdir()), [])

    def test_never_fails_the_build(self):
        run = subprocess.run(
            [sys.executable, str(TOOLS / "seed_build.py"), str(self.root), str(self.target)],
            capture_output=True, text=True,
        )
        self.assertEqual((run.returncode, run.stdout, run.stderr), (0, "", ""))
        # Not a clone: the next build has nothing to forget.
        self.assertEqual([path.name for path in self.target.iterdir()], [seed_build.OURS])


if __name__ == "__main__":
    unittest.main()
