"""Exercise the release planner without invoking Cargo or contacting crates.io."""

import json
import unittest
from unittest.mock import patch

import publish_workspace as planner


class PublishPlan(unittest.TestCase):
    def run_plan(self, version, published, changed=False):
        packages = [
            {"name": "gdsuite", "version": version},
            {"name": "gdcompile", "version": "0.8.0"},
            {"name": "gdsyntax", "version": "0.3.0"},
        ]
        metadata = json.dumps({"packages": packages, "target_directory": "target"})
        with (
            patch("builtins.print"),
            patch("sys.argv", ["publish_workspace.py", "--publish"]),
            patch.object(planner.subprocess, "check_output", return_value=metadata),
            patch.object(planner.subprocess, "run") as run,
            patch.object(planner, "published", side_effect=lambda n, v: published.get(n)),
            patch.object(planner.Path, "read_bytes", return_value=b"changed" if changed else b"same"),
            patch.object(planner, "build_inputs", side_effect=lambda archive: {"src/lib.rs": archive}),
        ):
            planner.main()
            return [call.args[0] for call in run.call_args_list if call.args[0][1] == "publish"]

    def test_partial_retry(self):
        self.assertEqual(self.run_plan("0.20.0", {"gdsyntax": b"same"}), [
            ["cargo", "publish", "--locked", "-p", "gdsuite", "-p", "gdcompile"]
        ])

    def test_already_published(self):
        published = dict.fromkeys(["gdsuite", "gdcompile", "gdsyntax"], b"same")
        self.assertEqual(self.run_plan("0.20.0", published), [])

    def test_reused_version(self):
        with self.assertRaisesRegex(SystemExit, "gdsyntax 0.3.0 already published"):
            self.run_plan("0.20.0", {"gdsyntax": b"same"}, changed=True)

    def test_prerelease_waits_for_dependencies(self):
        self.assertEqual(self.run_plan("0.20.0-rc.1", {}), [])
        published = {"gdcompile": b"same", "gdsyntax": b"same"}
        self.assertEqual(self.run_plan("0.20.0-rc.1", published), [
            ["cargo", "publish", "--locked", "-p", "gdsuite"]
        ])


if __name__ == "__main__":
    unittest.main()
