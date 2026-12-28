"""Decide whether a CI run has anything new to test. When in doubt, it does.

    ci_plan.py gdsuite    ci.yml: did anything outside GDSuite Workbench change?
    ci_plan.py workbench  workbench.yml on main: did the pull request test this already?
"""
import json
import os
import subprocess
import sys

import nightly


def git(*args):
    return nightly.output("git", *args)


def api(path):
    return json.loads(nightly.output("gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"))


def is_ancestor(sha):
    return subprocess.run(["git", "merge-base", "--is-ancestor", sha, "HEAD"], stderr=subprocess.DEVNULL).returncode == 0


def last_passed():
    """The newest commit of main in our history that ci passed on.

    Not just the previous commit: if that one failed, a Workbench commit on top
    of it must not turn main green, since Nightly and Cut release trust that.
    """
    runs = api("actions/workflows/ci.yml/runs?branch=main&status=success&per_page=50")["workflow_runs"]
    # A fork's branch can be called main too.
    return next((run["head_sha"] for run in runs if run["event"] != "pull_request" and is_ancestor(run["head_sha"])), None)


def gdsuite():
    event = os.environ["GITHUB_EVENT_NAME"]
    if event == "pull_request":
        # The checkout is the merge of the pull request into its base.
        base = git("rev-parse", "HEAD^1")
    elif event == "push" and os.environ["GITHUB_REF"] == "refs/heads/main":
        base = last_passed()
    else:
        return True, "started by hand, or on a release branch"
    if not base:
        return True, "no earlier passing run on main"
    if nightly.only_apps(base, "HEAD"):
        return False, f"only Workbench changed since {base[:7]}"
    return True, f"GDSuite changed since {base[:7]}"


def workbench():
    # The caches pull requests restore are only saved from main.
    for key in os.environ["CACHE_KEYS"].split():
        caches = api(f"actions/caches?key={key}&ref=refs/heads/main")["actions_caches"]
        if not any(cache["key"] == key for cache in caches):
            return True, f"main has no cache {key}"
    tree = git("rev-parse", "HEAD^{tree}")
    for pull in api(f"commits/{git('rev-parse', 'HEAD')}/pulls"):
        head = pull["head"]["sha"]
        # The same files: main did not move under the pull request.
        if api(f"git/commits/{head}")["tree"]["sha"] != tree:
            continue
        runs = api(f"actions/workflows/workbench.yml/runs?head_sha={head}&event=pull_request&status=success")
        for run in runs["workflow_runs"]:
            jobs = api(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
            passed = {job["name"] for job in jobs if job["conclusion"] == "success"}
            # An outdated PR can have green Linux checks and a skipped macOS job.
            if {"Linux fast feedback", "modes", "check"} <= passed:
                return False, f"#{pull['number']} passed on Linux and macOS with exactly these files"
    return True, "no pull request passed with exactly these files"


def main(command):
    try:
        run, why = command()
    except subprocess.CalledProcessError as error:
        run, why = True, f"could not tell ({error})"
    line = f"{'Testing' if run else 'Nothing to test'}: {why}"
    print(line)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(line, file=summary)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print(f"run={str(run).lower()}", file=out)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["gdsuite"]:
            main(gdsuite)
        case ["workbench"]:
            main(workbench)
        case _:
            raise SystemExit("usage: ci_plan.py gdsuite|workbench")
