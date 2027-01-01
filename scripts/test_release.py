"""Exercise the crate bumps of release.py without invoking Cargo or contacting crates.io."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import release


def crate(version="0.3.0", published="0.3.0", changed=(), deps=()):
    return {"version": version, "published": published, "changed": list(changed), "deps": list(deps)}


class PlanBumps(unittest.TestCase):
    def plan(self, crates, force=(), breaking=()):
        rows = release.plan_bumps(crates, set(force), lambda name, _: name in breaking)
        return {row["name"]: row["version"] for row in rows if row["bumped"]}

    def test_dependents_follow(self):
        crates = {
            "gdc": crate(deps=["gdb"]),
            "gdb": crate(deps=["gda"]),
            "gda": crate(changed=["src/lib.rs"]),
            "gdother": crate(),
        }
        self.assertEqual(self.plan(crates), {"gda": "0.3.1", "gdb": "0.3.1", "gdc": "0.3.1"})

    def test_breaking_is_minor_and_dependents_stay_patch(self):
        crates = {"gda": crate(changed=["src/lib.rs"]), "gdb": crate(deps=["gda"])}
        self.assertEqual(self.plan(crates, breaking=["gda"]), {"gda": "0.4.0", "gdb": "0.3.1"})
        stable = {"gda": crate("1.2.3", "1.2.3", ["src/lib.rs"])}
        self.assertEqual(self.plan(stable, breaking=["gda"]), {"gda": "2.0.0"})

    def test_forced_minor(self):
        crates = {"gda": crate(changed=["src/lib.rs"]), "gdb": crate()}
        self.assertEqual(self.plan(crates, force=["gda", "gdb"]), {"gda": "0.4.0"})
        with self.assertRaisesRegex(SystemExit, "unknown workspace crate: gdz"):
            self.plan(crates, force=["gdz"])

    def test_already_bumped(self):
        crates = {"gda": crate("0.3.1", changed=["src/lib.rs"])}
        self.assertEqual(self.plan(crates), {})
        # Too low for a break that landed after the hand bump.
        self.assertEqual(self.plan(crates, breaking=["gda"]), {"gda": "0.4.0"})
        self.assertEqual(self.plan({"gda": crate("0.4.0", changed=["src/lib.rs"])}), {})

    def test_never_published(self):
        self.assertEqual(self.plan({"gda": crate(published=None)}), {})


class SetCrateVersion(unittest.TestCase):
    def test_every_file(self):
        lock = '[[package]]\nname = "gdtest"\nversion = "0.4.3"\n'
        registry = lock + 'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        files = {
            "Cargo.toml": '[workspace.dependencies]\ngdtest = { path = "crates/gdtest", version = "=0.4.3" }\n'
                          'gdtest-analysis = { path = "crates/gdtest-analysis", version = "=0.4.3" }\n',
            "crates/gdtest/Cargo.toml": '[package]\nname = "gdtest"\nversion = "0.4.3"\n',
            ".gdsuite-release.toml": '[tools.gdtest]\nacquire = { kind = "bundled" }\ntested = "==0.4.3"\n\n'
                                     '[contracts.gdtest]\nrequired_harness = "==0.4.3"\n',
            "crates/gdtest/addons/gdtest/gdtest_worker.gd": 'const HARNESS_VERSION := "0.4.3"\n',
            "crates/gdtest/addons/gdtest_editor/plugin.cfg": '[plugin]\nversion="0.4.3"\n',
            "Cargo.lock": lock,
            "apps/workbench/host/Cargo.lock": lock,
            "other/Cargo.lock": registry,
        }
        with tempfile.TemporaryDirectory() as root:
            for path, text in files.items():
                file = Path(root, path)
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(text.encode())
            locks = [path for path in files if path.endswith("Cargo.lock")]
            with patch("builtins.print"), patch.object(release, "ROOT", Path(root)), \
                    patch.object(release, "lockfiles", return_value=locks):
                release.set_crate_version("gdtest", "crates/gdtest/Cargo.toml", "0.5.0")
            for path, text in files.items():
                expected = text if path == "other/Cargo.lock" else text.replace("0.4.3", "0.5.0")
                if path == "Cargo.toml":
                    expected = text.replace("0.4.3", "0.5.0", 1)
                self.assertEqual(Path(root, path).read_text(), expected, path)


if __name__ == "__main__":
    unittest.main()
