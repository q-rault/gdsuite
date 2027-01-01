"""Find a Mac for a job, then follow it: GitHub's, or the spare one when none comes.

    mac.py find     start the work on GitHub's Mac, and after 5 minutes on the spare one too.
                    The first that starts keeps it. Writes `repo` and `run` to GITHUB_OUTPUT.
    mac.py follow   wait for its end, and download what it made.
    mac.py cancel   stop what `find` started.

The spare Mac belongs to a private repository, which pull requests cannot reach. It only
takes commits that are on main, or tagged as a release: see RELEASING.md.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

SPARE = "q-rault/gdsuite-workbench"
# GitHub's runners come within 30 seconds, or after 5 to 10 minutes, or never.
HEAD_START = 5 * 60
# GitHub gives up after 15 minutes. The spare Mac gets 5 minutes at least.
GIVE_UP = 16 * 60


def log(text):
    print(text, flush=True)


def gh(repo, *args, check=True):
    """What gh prints, with the token of this repository."""
    token = os.environ["SPARE_MAC_TOKEN"] if repo == SPARE else os.environ["GH_TOKEN"]
    done = subprocess.run(["gh", *args], env={**os.environ, "GH_TOKEN": token}, stdout=subprocess.PIPE, text=True)
    if check and done.returncode:
        raise SystemExit(f"::error::gh {args[0]} {args[1]} failed on {repo}")
    return done.stdout


def api(repo, path):
    """An answer of the API, or None when it gave none: a wait goes on after an outage."""
    try:
        return json.loads(gh(repo, "api", f"repos/{repo}/{path}", check=False))
    except json.JSONDecodeError:
        return None


def start(repo, workflow, ref, inputs):
    fields = [part for name, value in inputs.items() if value for part in ("-f", f"{name}={value}")]
    answer = gh(repo, "workflow", "run", workflow, "-R", repo, "--ref", ref, *fields, check=False)
    found = re.search(r"/actions/runs/(\d+)", answer)
    if not found:
        return None
    log(f"Asked {repo} for a Mac: https://github.com/{repo}/actions/runs/{found[1]}")
    return found[1]


def state(repo, run):
    """waiting, started once a Mac runs a step, or how the run ended without any."""
    jobs = api(repo, f"actions/runs/{run}/jobs?per_page=100")
    if jobs is None:
        return "waiting"
    on_mac = [job for job in jobs["jobs"] if {"macos-latest", "self-hosted"} & set(job["labels"])]
    if any(job["status"] in ("in_progress", "completed") and job["steps"] for job in on_mac):
        return "started"
    answer = api(repo, f"actions/runs/{run}")
    return answer["conclusion"] if answer and answer["status"] == "completed" else "waiting"


def cancel(repo, run):
    gh(repo, "run", "cancel", run, "-R", repo, check=False)


def find(started, clock=time.monotonic, sleep=time.sleep):
    """The repository and the run that a Mac took, or None when no Mac came."""
    task = os.environ["TASK"]
    inputs = {name: os.environ.get(name.upper(), "") for name in ("sha", "tag", "nightly", "run")}
    home = os.environ["GITHUB_REPOSITORY"]
    own = start(home, "mac.yml", os.environ["GITHUB_REF_NAME"], {"task": task, **inputs})
    if not own:
        raise SystemExit("::error::mac.yml could not be started")
    waiting = {home: own}
    started(home, own)
    spare_asked = not os.environ.get("SPARE_MAC_TOKEN")
    if spare_asked:
        log("::warning::SPARE_MAC_TOKEN is not set: only GitHub's Macs can take this")
    begin = clock()
    while True:
        for repo, run in list(waiting.items()):
            now = state(repo, run)
            if now == "started":
                for other, its_run in waiting.items():
                    if other != repo:
                        cancel(other, its_run)
                return repo, run
            if now != "waiting":
                del waiting[repo]
                # A run that no runner took is cancelled. Anything else went wrong before the Mac.
                if repo == home and now != "cancelled":
                    for other, its_run in waiting.items():
                        cancel(other, its_run)
                    raise SystemExit(f"::error::The run ended with {now} before it reached a Mac")
                log(f"{repo}: {now} before a Mac took it")
        passed = clock() - begin
        if not spare_asked and (passed >= HEAD_START or not waiting):
            spare_asked = True
            # The whole suite in real windows has its own workflow there, which guards the session.
            if task == "workbench-release":
                run = start(SPARE, "workbench-native.yml", "main", {"gdsuite_sha": inputs["sha"], "suite": "full"})
            else:
                run = start(SPARE, "spare-mac.yml", "main", {"task": task, **inputs})
            if run:
                waiting[SPARE] = run
                started(SPARE, run)
            else:
                log("::warning::The spare Mac could not be asked")
        if spare_asked and not waiting or passed >= GIVE_UP:
            for repo, run in waiting.items():
                cancel(repo, run)
            return None
        sleep(10)


def follow(repo, run, sleep=time.sleep):
    while True:
        answer = api(repo, f"actions/runs/{run}")
        if answer and answer["status"] == "completed":
            break
        sleep(20)
    url = f"https://github.com/{repo}/actions/runs/{run}"
    if answer["conclusion"] != "success":
        raise SystemExit(f"::error::The Mac ended with {answer['conclusion']}: {url}")
    log(f"The Mac passed: {url}")
    if os.environ["TASK"] == "archives":
        gh(repo, "run", "download", run, "-R", repo, "-n", "gdsuite-apple-darwin", "-D", "dist")


def main(command):
    asked = Path(os.environ["RUNNER_TEMP"]) / "mac-runs"
    if command == "find":
        def started(repo, run):
            with asked.open("a") as file:
                print(repo, run, file=file)

        found = find(started)
        with open(os.environ["GITHUB_OUTPUT"], "a") as out:
            print(f"came={json.dumps(bool(found))}", file=out)
            if found:
                print(f"repo={found[0]}\nrun={found[1]}", file=out)
        if found:
            log(f"A Mac of {found[0]} took it")
        elif os.environ.get("OPTIONAL") == "true":
            log("::warning::No Mac came: this was not tried on a Mac")
        else:
            raise SystemExit("::error::No Mac came, neither GitHub's nor the spare one")
    elif command == "follow":
        follow(os.environ["MAC_REPO"], os.environ["MAC_RUN"])
    elif command == "cancel" and asked.exists():
        for line in asked.read_text().splitlines():
            cancel(*line.split())


if __name__ == "__main__":
    main(sys.argv[1])
