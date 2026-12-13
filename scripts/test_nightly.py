"""Offline checks for nightly selection, packaging and stable promotion."""
import os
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
                         GITHUB_EVENT_NAME="schedule", GITHUB_RUN_NUMBER="9", GITHUB_RUN_ATTEMPT="1")
        env.start()
        self.addCleanup(env.stop)

    def test_docs_only(self):
        with patch.object(nightly, "output", side_effect=["docs", "nightly", "docs/index.mdx\ncrates/gdtest/docs/x.mdx"]), \
             patch.object(nightly, "candidate", return_value=(TAG, "previous")):
            nightly.plan()
        self.assertFalse(self.out.exists())

    def test_no_ci_no_publish(self):
        for result in ('[]', '[{"conclusion":"failure"}]', '[{"conclusion":null}]'):
            with patch.object(nightly, "output", side_effect=["new", "", result]), self.assertRaises(SystemExit):
                nightly.plan()
        self.assertFalse(self.out.exists())

    def test_new_build(self):
        with patch.object(nightly, "candidate", return_value=(TAG, "previous")), \
             patch.object(nightly, "output", side_effect=["fix", "nightly", "crates/gdtest/crates/gdtest/src/lib.rs",
                                                        '[{"conclusion":"success"}]']), \
             patch.object(release, "cargo_version", return_value="0.19.0"):
            nightly.plan()
        self.assertRegex(self.out.read_text(), r"^tag=v0\.19\.1-nightly\.\d{8}\.9\.1\n$")

    def test_promote_only_the_tested_commit(self):
        with patch.object(nightly, "output", side_effect=[f'version="{TAG[1:]}"', "abc"]):
            nightly.promote()
        with patch.object(nightly, "candidate", return_value=(TAG, "other")), self.assertRaises(SystemExit):
            nightly.promote()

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
