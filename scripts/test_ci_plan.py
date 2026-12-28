"""Offline checks for what CI skips."""
from contextlib import chdir
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import ci_plan


class Plan(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "repo"
        self.root.mkdir()
        self.out = Path(tmp.name) / "output"
        env = patch.dict(os.environ, GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/main", CACHE_KEYS="workbench-1 workbench-linux-1",
                         GITHUB_OUTPUT=str(self.out), GITHUB_STEP_SUMMARY=os.devnull)
        env.start()
        self.addCleanup(env.stop)
        self.enterContext(chdir(self.root))
        self.git("init", "-q")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.org")
        self.git("config", "commit.gpgsign", "false")
        self.first = self.change("src/main.rs")

    def git(self, *args):
        return subprocess.check_output(["git", *args], text=True).strip()

    def change(self, name):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(path.read_text() + "x" if path.exists() else "x")
        self.git("add", ".")
        self.git("commit", "-qm", name)
        return self.git("rev-parse", "HEAD")

    def on_main(self, *passed):
        runs = [{"head_sha": sha, "event": "push"} for sha in passed]
        with patch.object(ci_plan, "api", return_value={"workflow_runs": runs}):
            return ci_plan.gdsuite()[0]

    def test_workbench_alone_is_skipped_on_main(self):
        self.change("apps/workbench/open.sh")
        self.assertFalse(self.on_main(self.first))
        self.change("docs/content/docs/index.mdx")
        self.assertTrue(self.on_main(self.first))

    def test_workbench_does_not_hide_an_untested_commit(self):
        self.change("src/main.rs")
        self.change("apps/workbench/open.sh")
        self.assertTrue(self.on_main(self.first))
        self.assertTrue(self.on_main())

    def test_only_mains_own_history_counts(self):
        self.change("apps/workbench/open.sh")
        self.assertTrue(self.on_main("0" * 40))
        fork = {"workflow_runs": [{"head_sha": self.first, "event": "pull_request"}]}
        with patch.object(ci_plan, "api", return_value=fork):
            self.assertTrue(ci_plan.gdsuite()[0])

    def test_pull_request_is_compared_with_its_base(self):
        base = self.git("branch", "--show-current")
        for name, needed in [("apps/workbench/open.sh", False), ("src/main.rs", True)]:
            self.git("checkout", "-qb", f"pr-{needed}", base)
            self.change(name)
            self.git("checkout", "-q", "--detach", base)
            self.git("merge", "-q", "--no-ff", "-m", "merge", f"pr-{needed}")
            with patch.dict(os.environ, GITHUB_EVENT_NAME="pull_request"):
                self.assertEqual(ci_plan.gdsuite()[0], needed)

    def test_by_hand_and_release_branches_test_everything(self):
        with patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch"):
            self.assertTrue(ci_plan.gdsuite()[0])
        with patch.dict(os.environ, GITHUB_REF="refs/heads/release-1"):
            self.assertTrue(ci_plan.gdsuite()[0])

    def test_workbench_trusts_a_pull_request_with_the_same_files(self):
        tree = self.git("rev-parse", "HEAD^{tree}")

        def needed(caches=("workbench-1", "workbench-linux-1"), tested=tree, runs=({"id": 42},), macos="success"):
            def api(path):
                if path.startswith("actions/caches"):
                    return {"actions_caches": [{"key": cache} for cache in caches]}
                if path.endswith("/pulls"):
                    return [{"number": 1, "head": {"sha": "abc"}}]
                if path.startswith("git/commits/"):
                    return {"tree": {"sha": tested}}
                if path == "actions/runs/42/jobs?per_page=100":
                    return {"jobs": [
                        {"name": "Linux fast feedback", "conclusion": "success"},
                        {"name": "modes", "conclusion": "success"},
                        {"name": "check", "conclusion": macos},
                    ]}
                return {"workflow_runs": list(runs)}
            with patch.object(ci_plan, "api", api):
                return ci_plan.workbench()[0]

        self.assertFalse(needed())
        self.assertTrue(needed(caches=("workbench-10", "workbench-linux-1")))
        self.assertTrue(needed(caches=("workbench-1",)))
        self.assertTrue(needed(tested="other"))
        self.assertTrue(needed(runs=()))
        self.assertTrue(needed(macos="skipped"))

    def test_an_error_tests_everything(self):
        def fail():
            raise subprocess.CalledProcessError(1, "gh")
        ci_plan.main(fail)
        self.assertEqual(self.out.read_text(), "run=true\n")


if __name__ == "__main__":
    unittest.main()
