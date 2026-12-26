"""Offline checks for nightly selection, packaging and stable promotion."""
from contextlib import chdir
from datetime import datetime, timezone
import os
import subprocess
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import addon_zip
import nightly
import release


TAG = "v0.19.1-nightly.20261213.9.1"
REPO = "q-rault/gdsuite"


class Nightly(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.out = self.root / "output"
        env = patch.dict(os.environ, GITHUB_OUTPUT=str(self.out), GITHUB_SHA="abc",
                         GITHUB_EVENT_NAME="schedule", GITHUB_RUN_NUMBER="10", GITHUB_RUN_ATTEMPT="1")
        env.start()
        self.addCleanup(env.stop)

    def test_twelve_hours_and_new_commits(self):
        items = [{"tagName": TAG, "publishedAt": "2026-12-13T00:00:00Z"}]
        noon = datetime(2026, 12, 13, 12, tzinfo=timezone.utc)
        self.assertTrue(nightly.due([], "abc", noon))
        self.assertFalse(nightly.due(items, "abc", noon.replace(hour=11, minute=59)))
        with patch.object(nightly, "commit", return_value="abc"), patch.object(nightly, "require_ancestor"), \
             patch.object(nightly, "only_apps", return_value=False):
            self.assertFalse(nightly.due(items, "abc", noon))
            self.assertTrue(nightly.due(items, "docs-only", noon))

    def test_workbench_alone_does_not_make_a_nightly(self):
        def git(*args):
            return subprocess.check_output(["git", "-C", str(self.root), *args], text=True).strip()

        def change(*names):
            for name in names:
                path = self.root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(path.read_text() + "x" if path.exists() else "x")
            git("add", ".")
            git("-c", "commit.gpgsign=false", "commit", "-qm", "change")
            return git("rev-parse", "HEAD")

        git("init", "-q")
        git("config", "user.name", "Test")
        git("config", "user.email", "test@example.org")
        first = change("src/main.rs")
        workbench = change("apps/workbench/open.sh", ".github/workflows/workbench.yml")
        both = change("apps/workbench/open.sh", "src/main.rs")
        items = [{"tagName": TAG, "publishedAt": "2026-12-13T00:00:00Z"}]
        noon = datetime(2026, 12, 13, 12, tzinfo=timezone.utc)
        with chdir(self.root), patch.object(nightly, "commit", return_value=first):
            self.assertFalse(nightly.due(items, workbench, noon))
            self.assertTrue(nightly.due(items, both, noon))
            # The same for commits merged while a nightly builds.
            nightly.check_main(first, first)
            nightly.check_main(first, workbench)
            for sha, main in [(first, both), (workbench, first)]:
                with self.assertRaises(SystemExit):
                    nightly.check_main(sha, main)

    def test_no_ci_no_publish(self):
        for result in ('[]', '[{"conclusion":"failure"}]', '[{"conclusion":null}]'):
            with patch.object(nightly, "history", return_value=[]), patch.object(nightly, "output", return_value=result):
                nightly.plan()
        self.assertFalse(self.out.exists())

    def test_manual_bypasses_interval_but_not_ci(self):
        with patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch"), \
             patch.object(nightly, "history", return_value=[{"tagName": TAG}]), \
             patch.object(nightly, "output", side_effect=["[]", '[{"conclusion":"success"}]']), \
             patch.object(release, "cargo_version", return_value="0.19.0"), \
             patch.object(nightly, "datetime") as clock:
            clock.now.return_value = datetime(2026, 12, 13, tzinfo=timezone.utc)
            with self.assertRaises(SystemExit):
                nightly.plan()
            nightly.plan()
        self.assertEqual(self.out.read_text().strip(), "tag=v0.19.1-nightly.20261213.10.1")

    def test_old_run_cannot_overwrite_newer_publication(self):
        items = [{"tagName": TAG}, {"tagName": TAG.replace(".9.", ".10.")}]
        self.assertEqual(nightly.latest(items), items[1]["tagName"])
        for tag in [TAG, TAG.replace("1213.9", "1214.9"), TAG.replace("1213.9", "1212.11")]:
            with self.assertRaises(SystemExit):
                nightly.check_order(tag, items)
        nightly.check_order(TAG.replace(".9.1", ".10.2"), items)

    def test_promote_pins_the_ancestor_even_after_main_advances(self):
        def git(*args):
            return subprocess.check_output(["git", "-C", str(self.root), *args], text=True).strip()

        git("init", "-q")
        git("config", "user.name", "Test")
        git("config", "user.email", "test@example.org")
        (self.root / "Cargo.toml").write_text('[package]\nversion = "0.19.0"\n')
        git("add", "Cargo.toml")
        git("-c", "commit.gpgsign=false", "commit", "-qm", "nightly source")
        sha = git("rev-parse", "HEAD")
        git("tag", "--no-sign", TAG)
        git("-c", "commit.gpgsign=false", "commit", "-qm", "new work", "--allow-empty")
        with patch.dict(os.environ, GITHUB_SHA=git("rev-parse", "HEAD")), \
             patch.object(nightly, "history", return_value=[{"tagName": TAG}]), \
             patch.object(release, "cargo_version", return_value="0.19.0"), \
             chdir(self.root):
            nightly.promote()
            self.assertEqual(self.out.read_text().strip(), f"sha={sha}")
            with patch.object(release, "cargo_version", return_value="0.19.1"), self.assertRaises(SystemExit):
                nightly.promote()
            with self.assertRaises(SystemExit):
                nightly.require_ancestor("HEAD", sha)

    def test_zip_and_checksums(self):
        addon = self.root / "addon"
        addon.mkdir()
        (addon / "plugin.cfg").write_text(f'version="{TAG[1:]}"\n')
        for target in addon_zip.TARGETS:
            ext = "zip" if "windows" in target else "tar.gz"
            archive = self.root / f"gdsuite-{TAG}-{target}.{ext}"
            archive.write_bytes(target.encode())
        with patch.object(addon_zip, "ADDON", addon):
            addon_zip.build(TAG, self.root, self.root, REPO)
        nightly.verify(self.root, TAG, REPO)
        archive.write_bytes(b"corrupt")
        with self.assertRaises(SystemExit):
            nightly.verify(self.root, TAG, REPO)


if __name__ == "__main__":
    unittest.main()
