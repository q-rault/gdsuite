"""The rules of tools/e2e_report.py, without Godot."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
import e2e_report

MODES = ["grid", "late", "tree"]


class Report(unittest.TestCase):
    def report(self, codes, known="", modes=MODES, ours=MODES):
        with tempfile.TemporaryDirectory() as folder:
            for part, (mode, code) in enumerate(codes.items()):
                logs = Path(folder) / f"modes-{part}"
                logs.mkdir()
                (logs / f"{mode}.result").write_text(f"{mode} exit={code} warn=0 12s\n")
                (logs / f"{mode}.log").write_text("LATE DELETE PASS\nthread 'main' panicked at late.rs:306:\nthe copy is there\n")
            return e2e_report.report(e2e_report.read_known(known), e2e_report.read_results(Path(folder)), modes, ours)

    def test_all_pass(self):
        text, right = self.report({"grid": 0, "late": 0, "tree": 0})
        self.assertTrue(right)
        self.assertIn("3 of 3 modes pass", text)

    def test_a_failure_is_named_with_its_cause(self):
        text, right = self.report({"grid": 0, "late": 1, "tree": 124})
        self.assertFalse(right)
        self.assertIn("- `late`: exit 1 after 12 s: `thread 'main' panicked at late.rs:306: the copy is there`", text)
        self.assertIn("- `tree`: stopped at its time limit", text)
        self.assertNotIn("- `grid`", text)

    def test_a_listed_mode_may_fail_but_not_pass(self):
        known = "# Why.\n\ngrid: the light differs: see there\n"
        text, right = self.report({"grid": 1, "late": 0, "tree": 0}, known)
        self.assertTrue(right)
        self.assertIn("- `grid`: the light differs: see there (exit 1", text)
        self.assertFalse(self.report({"grid": 0, "late": 0, "tree": 0}, known)[1])
        self.assertFalse(self.report({"grid": 1, "late": 1, "tree": 0}, known)[1])

    def test_a_mode_without_a_result_fails(self):
        text, right = self.report({"grid": 0, "late": 0}, "tree: slow\n")
        self.assertFalse(right)
        self.assertIn("- `tree`: not run to its end", text)

    def test_the_list_names_real_modes(self):
        self.assertFalse(self.report({"grid": 0, "late": 0, "tree": 0}, "gird: a typo\n")[1])
        # A part knows of the modes that another part runs.
        self.assertTrue(self.report({"grid": 0}, "late: slow\n", modes=["grid"])[1])

    def test_a_reason_is_needed(self):
        for wrong in ("grid", "grid:", "grid: one\ngrid: two"):
            with self.subTest(wrong), self.assertRaises(SystemExit):
                e2e_report.read_known(wrong)

    def test_the_list_of_linux_is_read(self):
        e2e_report.read_known((Path(__file__).parent / "linux-known.txt").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
