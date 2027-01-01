import copy
import unittest

from performance import regressions, SAMPLES, WORKLOADS


class Comparison(unittest.TestCase):
    def setUp(self):
        self.old = {"environment": {"system": "test"}, "workloads": {
            name: {"identity": name, "samples_ns": [100] * SAMPLES} for name in WORKLOADS}}
        self.new = copy.deepcopy(self.old)

    def test_isolated_outlier_and_median_slowdown(self):
        samples = self.new["workloads"]["core"]["samples_ns"]
        samples[0] = 900
        self.assertEqual(regressions(self.old, self.new, 20), {})
        samples[1:] = [125] * (SAMPLES - 1)
        self.assertEqual(regressions(self.old, self.new, 20), {"core": 25})

    def test_rejects_noncomparable_samples(self):
        for key, value in [("identity", "changed"), ("samples_ns", []), ("samples_ns", [0] * SAMPLES)]:
            with self.subTest(key=key):
                new = copy.deepcopy(self.old)
                new["workloads"]["core"][key] = value
                with self.assertRaises(ValueError):
                    regressions(self.old, new, 20)

    def test_rejects_other_targets(self):
        self.new["environment"]["system"] = "other"
        with self.assertRaises(ValueError):
            regressions(self.old, self.new, 20)


if __name__ == "__main__":
    unittest.main()
