import os
import unittest
from unittest import mock

import mac

HOME = "q-rault/gdsuite"


class Find(unittest.TestCase):
    """Each run is a list of (seconds, state): its state from that moment on."""

    def find(self, own, spare=None, token="token", task="archives"):
        self.now = 0
        self.asked, self.cancelled = [], []
        runs = {HOME: own, mac.SPARE: spare}

        def start(repo, workflow, ref, inputs):
            self.asked.append((self.now, repo, workflow, inputs))
            return None if runs[repo] is None else repo

        def state(repo, run):
            return [what for since, what in runs[repo] if since <= self.now][-1]

        def sleep(seconds):
            self.now += seconds

        env = {"TASK": task, "SHA": "abc", "GITHUB_REPOSITORY": HOME, "GITHUB_REF_NAME": "main", "SPARE_MAC_TOKEN": token}
        with mock.patch.multiple(mac, start=start, state=state, log=lambda text: None,
                                 cancel=lambda repo, run: self.cancelled.append(repo)), mock.patch.dict(os.environ, env):
            found = mac.find(lambda repo, run: None, clock=lambda: self.now, sleep=sleep)
        return found and found[0]

    def test_github_comes_soon(self):
        self.assertEqual(self.find([(0, "waiting"), (30, "started")]), HOME)
        self.assertEqual(len(self.asked), 1)
        self.assertEqual(self.cancelled, [])

    def test_the_spare_mac_takes_over(self):
        self.assertEqual(self.find([(0, "waiting")], [(0, "waiting"), (320, "started")]), mac.SPARE)
        self.assertEqual(self.asked[1][0], mac.HEAD_START)
        self.assertEqual(self.cancelled, [HOME])

    def test_github_comes_while_the_spare_mac_is_off(self):
        self.assertEqual(self.find([(0, "waiting"), (600, "started")], [(0, "waiting")]), HOME)
        self.assertEqual(self.cancelled, [mac.SPARE])

    def test_no_mac_at_all(self):
        self.assertIsNone(self.find([(0, "waiting"), (900, "cancelled")], [(0, "waiting")]))
        self.assertEqual(self.cancelled, [mac.SPARE])
        self.assertEqual(self.now, mac.GIVE_UP)

    def test_without_the_token_only_github_is_asked(self):
        self.assertIsNone(self.find([(0, "waiting"), (900, "cancelled")], token=""))
        self.assertEqual(len(self.asked), 1)

    def test_a_refusal_of_the_spare_mac_leaves_github(self):
        self.assertEqual(self.find([(0, "waiting"), (600, "started")], [(0, "failure")]), HOME)
        self.assertEqual(self.find([(0, "waiting"), (600, "started")], None), HOME)

    def test_an_error_before_the_mac_is_not_a_missing_mac(self):
        with self.assertRaises(SystemExit):
            self.find([(0, "waiting"), (20, "failure")])

    def test_the_windowed_suite_has_its_own_workflow(self):
        self.find([(0, "waiting")], [(0, "started")], task="workbench-release")
        self.assertEqual(self.asked[1][2:], ("workbench-native.yml", {"gdsuite_sha": "abc", "suite": "full"}))


class State(unittest.TestCase):
    def state(self, jobs, run=None):
        with mock.patch.object(mac, "api", lambda repo, path: {"jobs": jobs} if "/jobs" in path else run):
            return mac.state(HOME, "1")

    def job(self, label, status, steps):
        return {"labels": [label], "status": status, "steps": [{}] * steps}

    def test_only_a_mac_that_runs_a_step_has_started(self):
        running = {"status": "in_progress", "conclusion": None}
        linux = self.job("ubuntu-latest", "completed", 3)
        self.assertEqual(self.state([linux, self.job("macos-latest", "queued", 0)], running), "waiting")
        self.assertEqual(self.state([linux, self.job("macos-latest", "in_progress", 1)], running), "started")
        self.assertEqual(self.state([self.job("self-hosted", "completed", 4)], running), "started")

    def test_a_run_that_no_runner_took(self):
        ended = {"status": "completed", "conclusion": "cancelled"}
        self.assertEqual(self.state([self.job("macos-latest", "completed", 0)], ended), "cancelled")

    def test_an_outage_is_a_wait(self):
        with mock.patch.object(mac, "api", lambda repo, path: None):
            self.assertEqual(mac.state(HOME, "1"), "waiting")


if __name__ == "__main__":
    unittest.main()
