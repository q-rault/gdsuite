"""Offline checks of the release notes: which changes each product lists, and since when."""
from contextlib import chdir
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import nightly
import release_notes


URL = "https://github.com/q-rault/gdsuite"


def entry(number, title="Change"):
    return f"* {title} by @someone in {URL}/pull/{number}"


class Concerns(unittest.TestCase):
    def check(self, paths, *products):
        found = [product for product in release_notes.NAMES if release_notes.concerns(product, paths)]
        self.assertEqual(found, list(products), paths)

    def test_changes_of_the_past(self):
        # Pull requests 278, 281, 282, 287, 289, 291 and 292.
        self.check(["apps/workbench/host/src/keys.rs"], "workbench")
        self.check(["docs/app/layout.tsx", "docs/content/workbench/index.mdx", "RELEASING.md"], "gdsuite", "workbench")
        self.check(["apps/workbench/check.sh", ".github/workflows/ci.yml", "scripts/ci_plan.py"], "workbench")
        self.check(["crates/gdanalyzer/src/engine.rs", ".github/workflows/engine-data.yml"], "gdsuite", "workbench")
        self.check(["apps/workbench/AGENTS.md", ".github/workflows/ci.yml", "scripts/nightly.py"])
        self.check(["Cargo.lock", "apps/workbench/host/Cargo.lock", "crates/gdhealth/Cargo.toml"], "gdsuite")
        self.check([".github/workflows/cut-release.yml", "RELEASING.md", "scripts/release.py"])

    def test_what_ships_is_listed(self):
        for path in ("scripts/addon_zip.py", "scripts/install.sh", ".github/workflows/build-artifacts.yml",
                     "action.yml", "action/run.sh", "editor/addons/gdsuite/plugin.gd", "README.md", "a-new-folder/file"):
            self.check([path], "gdsuite")
        self.check(["crates/gdtest/tests/cli.rs", "tests/cli.rs", "AGENTS.md"])
        self.check(["crates/gdcompile/src/lib.rs"], "gdsuite")

    def test_engine_changes_are_separate(self):
        self.check(["engine/src/main.rs", "docs/content/engine/index.mdx"], "engine")
        self.check([".github/workflows/engine-release.yml"], "engine")
        self.check(["crates/gdsyntax/src/lib.rs"], "gdsuite", "workbench", "engine")


class Select(unittest.TestCase):
    CHANGED = {"1": ["src/main.rs"], "2": ["apps/workbench/open.sh"], "3": ["Cargo.toml"]}

    def test_entries(self):
        body = "\n".join(["## What's Changed", entry(1), entry(2), entry(3, "release: v1.0.0"), entry(4), "", "",
                          f"**Full Changelog**: {URL}/compare/v1...v2"])
        end = f"**Full Changelog**: {URL}/compare/v1...v2"
        # No commit tells what 4 changed: it stays.
        self.assertEqual(release_notes.select("gdsuite", body, self.CHANGED),
                         [f"## What's Changed\n{entry(1)}\n{entry(4)}", end])
        self.assertEqual(release_notes.select("workbench", body.replace("\n", "\r\n"), self.CHANGED),
                         [f"## What's Changed\n{entry(2)}\n{entry(4)}", end])

    def test_a_title_goes_with_its_last_entry(self):
        body = "\n".join(["## What's Changed", entry(1), entry(2), "", "## New Contributors",
                          f"* @someone made their first contribution in {URL}/pull/2", "", "**Full Changelog**: link"])
        self.assertEqual(release_notes.select("gdsuite", body, self.CHANGED),
                         [f"## What's Changed\n{entry(1)}", "**Full Changelog**: link"])
        self.assertEqual(len(release_notes.select("workbench", body, self.CHANGED)), 3)


class Start(unittest.TestCase):
    """Which release the notes start from, in a repository with both products."""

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
        self.commit("src/a", "First (#1)", "v0.9.0", "workbench-v0.1.0-alpha.1")
        self.commit("src/b", "Second (#2)", "v0.9.1-nightly.20270101.1.1")
        self.commit("apps/workbench/é", "Third (#3)", "workbench-v0.1.0-nightly.20270101.1.1")

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.root), *args], text=True).strip()

    def commit(self, name, subject, *tags):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(subject)
        self.git("add", ".")
        self.git("-c", "commit.gpgsign=false", "commit", "-qm", subject)
        for tag in tags:
            self.git("tag", "--no-sign", tag)

    def notes(self, product, tag, commit="main"):
        asked = {}

        def output(*args):
            if args[0] != "gh":
                return real(*args)
            asked.update(value.split("=", 1) for value in args if "=" in value)
            numbers = [line.split("(#")[1][:-1] for line in
                       self.git("log", "--format=%s", f"{asked['previous_tag_name']}..{commit}").split("\n") if line]
            return json.dumps({"body": "\n".join(["## What's Changed", *map(entry, numbers)])})

        real = nightly.output
        with patch.object(nightly, "output", output):
            return asked, release_notes.notes(product, tag, commit)

    def test_a_stable_release_skips_the_nightlies(self):
        asked, text = self.notes("gdsuite", "v0.9.1")
        self.assertEqual(asked["previous_tag_name"], "v0.9.0")
        self.assertEqual(text, f"## What's Changed\n{entry(2)}")
        # Its own tag exists when Publish release runs.
        self.git("tag", "--no-sign", "v0.9.1")
        self.assertEqual(self.notes("gdsuite", "v0.9.1")[0]["previous_tag_name"], "v0.9.0")

    def test_a_nightly_starts_from_the_last_one(self):
        asked, text = self.notes("gdsuite", "v0.9.1-nightly.20270102.2.1")
        self.assertEqual(asked["previous_tag_name"], "v0.9.1-nightly.20270101.1.1")
        self.assertIn("No change to GDSuite itself since v0.9.1-nightly.20270101.1.1.", text)
        self.assertIn("/compare/v0.9.0...v0.9.1-nightly.20270102.2.1", text)
        # Or from a release that is newer.
        self.commit("src/c", "Fourth (#4)", "v0.9.1")
        self.commit("src/d", "Fifth (#5)")
        asked, text = self.notes("gdsuite", "v0.9.2-nightly.20270103.3.1")
        self.assertEqual(asked["previous_tag_name"], "v0.9.1")
        self.assertEqual(text, f"## What's Changed\n{entry(5)}")

    def test_a_release_promoted_beside_main(self):
        self.git("checkout", "-q", "--detach", "v0.9.1-nightly.20270101.1.1")
        self.commit("Cargo.toml", "release: v0.10.0", "v0.10.0")
        self.git("checkout", "-q", "main")
        self.commit("src/c", "Fourth (#4)")
        asked, text = self.notes("gdsuite", "v0.10.1")
        self.assertEqual(asked["previous_tag_name"], "v0.10.0")
        self.assertEqual(text, f"## What's Changed\n{entry(4)}")

    def test_workbench_has_its_own_series(self):
        asked, text = self.notes("workbench", "workbench-v0.1.0-alpha.2")
        self.assertEqual(asked["previous_tag_name"], "workbench-v0.1.0-alpha.1")
        self.assertEqual(text, f"## What's Changed\n{entry(3)}")
        asked, text = self.notes("workbench", "workbench-v0.1.0-nightly.20270102.2.1")
        self.assertEqual(asked["previous_tag_name"], "workbench-v0.1.0-nightly.20270101.1.1")
        self.assertIn("No change to GDSuite Workbench itself", text)

    def test_first_and_following_engine_releases(self):
        self.commit("engine/main.rs", "First engine (#4)")
        asked, text = self.notes("engine", "engine-v0.1.0-alpha.1")
        self.assertEqual(asked, {})
        self.assertIn(f"{URL}/pull/4", text)
        self.assertNotIn(f"{URL}/pull/3", text)
        self.git("tag", "--no-sign", "engine-v0.1.0-alpha.1")
        self.commit("src/c", "Toolchain change (#5)")
        self.commit("engine/lib.rs", "Second engine (#6)")
        asked, text = self.notes("engine", "engine-v0.1.0-alpha.2")
        self.assertEqual(asked["previous_tag_name"], "engine-v0.1.0-alpha.1")
        self.assertEqual(text, f"## What's Changed\n{entry(6)}")


if __name__ == "__main__":
    unittest.main()
