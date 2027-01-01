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
        env = patch.dict(os.environ, GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/main", CACHE_KEYS="tests-1 unit-1",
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
            return any(ci_plan.gdsuite()[0].values())

    def in_pull_request(self, command, *names):
        """What a pull request that changes these files tests."""
        base = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", "--detach")
        for name in names:
            self.change(name)
        head = self.git("rev-parse", "HEAD")
        self.git("checkout", "-q", base)
        self.git("merge", "-q", "--no-ff", "-m", "merge", head)
        with patch.dict(os.environ, GITHUB_EVENT_NAME="pull_request"):
            outputs = command()[0]
        self.git("checkout", "-q", base)
        return outputs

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
            self.assertTrue(all(ci_plan.gdsuite()[0].values()))

    def test_pull_request_is_compared_with_its_base(self):
        linux, windows = "ubuntu-latest", "windows-latest"
        for names, lint, unit, godot, install in [
            (["apps/workbench/open.sh", "AGENTS.md", ".github/workflows/docs.yml", "docs/app/page.tsx"], False, [], False, False),
            (["docs/content/docs/index.mdx"], False, [linux], False, False),
            (["engine/src/main.rs", "docs/content/engine/index.mdx", ".github/workflows/engine.yml"], False, [], False, False),
            (["engine/src/main.rs", "crates/gdsyntax/src/lib.rs"], True, [linux, windows], True, False),
            (["crates/gdcompile/docs/cli-reference.mdx", "crates/gdtidy/README.md"], False, [linux], False, False),
            (["src/main.rs"], True, [linux, windows], False, False),
            (["crates/gdtidy/src/lib.rs"], True, [linux, windows], False, False),
            (["crates/gdsyntax/src/lib.rs"], True, [linux, windows], True, False),
            (["Cargo.lock"], True, [linux, windows], True, False),
            (["scripts/source_times.py"], True, [linux, windows], True, False),
            (["scripts/install.sh", "scripts/nightly.py"], False, [], False, True),
            ([".github/actions/setup-godot/action.yml", "docs/content/docs/index.mdx"], False, [linux], True, False),
            ([".github/workflows/ci.yml"], True, [linux, windows], True, True),
            (["a-new-folder/file"], True, [linux, windows], True, True),
        ]:
            with self.subTest(names):
                self.assertEqual(self.in_pull_request(ci_plan.gdsuite, *names),
                                 {"lint": lint, "package": lint, "unit": unit, "test": godot, "install-scripts": install})

    def test_a_file_that_is_gone_can_break_a_link_of_the_docs(self):
        passed = self.change("rfcs/install.md")
        self.git("mv", "rfcs/install.md", "rfcs/setup.md")
        self.git("commit", "-qm", "rename")
        self.assertTrue(self.on_main(passed))

    def test_a_pull_request_on_the_crates_skips_workbenchs_end_to_end_tests(self):
        for names, modes in [
            (["crates/gdanalyzer/src/lib.rs", "Cargo.lock"], False),
            (["crates/gdanalyzer/src/lib.rs", "apps/workbench/README.md", "apps/workbench/godot-tools.toml"], False),
            (["crates/gdanalyzer/src/lib.rs", "apps/workbench/open.sh"], True),
            (["apps/workbench/tests/features/arbre-de-scene.md"], True),
            ([".github/workflows/workbench.yml"], True),
        ]:
            with self.subTest(names):
                self.assertEqual(self.in_pull_request(ci_plan.workbench, *names), {"run": True, "modes": modes})

    def test_each_docs_site_is_built_for_its_own_changes(self):
        for names, gdsuite, engine in [
            (["docs/content/engine/index.mdx", "docs/components/engine-coverage.tsx", "engine/conformance/coverage.json"], False, True),
            (["docs/content/docs/index.mdx", "crates/gdtidy/src/lib.rs", "docs/playground/Cargo.toml"], True, False),
            (["docs/content/engine/index.mdx", "crates/gdtidy/docs/rules.mdx"], True, True),
            (["docs/components/mdx.tsx"], True, True),
            ([".github/workflows/docs.yml"], True, True),
        ]:
            with self.subTest(names):
                self.assertEqual(self.in_pull_request(ci_plan.docs, *names), {"gdsuite": gdsuite, "engine": engine})
        self.assertEqual(ci_plan.docs()[0], {"gdsuite": True, "engine": True})

    def test_macos_runs_once_for_what_changed(self):
        def needed(event="schedule"):
            runs = {"workflow_runs": [{"head_sha": self.first, "event": "schedule"}]}
            with patch.object(ci_plan, "api", return_value=runs), patch.dict(os.environ, GITHUB_EVENT_NAME=event):
                return ci_plan.macos()[0]["run"]

        self.change("apps/workbench/README.md")
        self.change("crates/gdanalyzer/tests/project.rs")
        self.assertFalse(needed())
        self.assertTrue(needed("workflow_dispatch"))
        self.change("crates/gdanalyzer/src/lib.rs")
        self.assertTrue(needed())

    def test_by_hand_and_release_branches_test_everything(self):
        with patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch"):
            self.assertTrue(all(ci_plan.gdsuite()[0].values()))
        with patch.dict(os.environ, GITHUB_REF="refs/heads/release-1"):
            self.assertTrue(all(ci_plan.gdsuite()[0].values()))

    def test_workbench_trusts_a_pull_request_with_the_same_files(self):
        tree = self.git("rev-parse", "HEAD^{tree}")

        def needed(caches=("tests-1", "unit-1"), tested=tree, runs=({"id": 42},), modes="success"):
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
                        {"name": "modes", "conclusion": modes},
                    ]}
                return {"workflow_runs": list(runs)}
            with patch.object(ci_plan, "api", api):
                outputs = ci_plan.workbench()[0]
                self.assertEqual(outputs["run"], outputs["modes"])
                return outputs["run"]

        self.assertFalse(needed())
        self.assertTrue(needed(caches=("tests-10", "unit-1")))
        self.assertTrue(needed(caches=("tests-1",)))
        self.assertTrue(needed(tested="other"))
        self.assertTrue(needed(runs=()))
        self.assertTrue(needed(modes="skipped"))

    def test_an_error_tests_everything(self):
        with patch.object(ci_plan, "api", side_effect=subprocess.CalledProcessError(1, "gh")):
            ci_plan.main(ci_plan.gdsuite)
            ci_plan.main(ci_plan.workbench)
        self.assertEqual(self.out.read_text().splitlines(), [
            "lint=true", "package=true", 'unit=["ubuntu-latest", "windows-latest"]', "test=true", "install-scripts=true",
            "run=true", "modes=true",
        ])


if __name__ == "__main__":
    unittest.main()
