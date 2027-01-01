"""Offline checks of which commit becomes a Workbench nightly."""
from contextlib import chdir
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import ci_plan
import release
import workbench_nightly


class Plan(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.org")
        move = chdir(self.root)
        move.__enter__()
        self.addCleanup(move.__exit__, None, None, None)
        for patched in (patch.object(release, "ROOT", self.root),
                        patch.dict(os.environ, GITHUB_RUN_NUMBER="7", GITHUB_RUN_ATTEMPT="1")):
            patched.start()
            self.addCleanup(patched.stop)
        self.first = self.change("apps/workbench/host/Cargo.toml.in", '[package]\nname = "w"\nversion = "0.1.0"\n')
        self.git("tag", "--no-sign", "workbench-v0.1.0-alpha.1")

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.root), *args], text=True).strip()

    def change(self, name, text="x"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        self.git("add", ".")
        self.git("-c", "commit.gpgsign=false", "commit", "-qm", "change")
        return self.git("rev-parse", "HEAD")

    def plan(self, macos, *linux, event="push"):
        runs = {"workflow_runs": [{"event": event, "head_sha": sha} for sha in linux]}
        with patch.object(ci_plan, "last_passed", return_value=macos), patch.object(ci_plan, "api", return_value=runs):
            return workbench_nightly.plan()[0]

    def test_a_tested_change_is_published_once(self):
        changed = self.change("apps/workbench/host/src/main.rs")
        found = self.plan(changed, changed)
        self.assertEqual(found["sha"], changed)
        self.assertRegex(found["tag"], r"^workbench-v0\.1\.0-nightly\.\d{8}\.7\.1$")
        self.git("tag", "--no-sign", found["tag"])
        self.assertIsNone(self.plan(changed, changed))

    def test_both_systems_must_pass(self):
        changed = self.change("apps/workbench/host/src/main.rs")
        self.assertIsNone(self.plan(None, changed))
        self.assertIsNone(self.plan(changed))
        self.assertIsNone(self.plan(changed, self.first))
        self.assertIsNone(self.plan(changed, changed, event="pull_request"))
        # workbench.yml doesn't run on a commit that leaves Workbench alone.
        later = self.change("src/main.rs")
        self.assertEqual(self.plan(later, changed)["sha"], later)

    def test_changes_elsewhere_publish_nothing(self):
        other = self.change("src/main.rs")
        self.assertIsNone(self.plan(other, other))
        crate = self.change("crates/gdanalyzer/src/lib.rs")
        self.assertIsNotNone(self.plan(crate, crate))

    def test_nothing_older_than_a_release(self):
        changed = self.change("apps/workbench/a.rs")
        self.change("apps/workbench/b.rs")
        self.git("tag", "--no-sign", "workbench-v0.1.0")
        self.assertIsNone(self.plan(changed, changed))
        after = self.change("apps/workbench/c.rs")
        self.assertTrue(self.plan(after, after)["tag"].startswith("workbench-v0.1.1-nightly."))


if __name__ == "__main__":
    unittest.main()
