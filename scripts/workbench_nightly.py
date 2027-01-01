"""Plan a nightly of GDSuite Workbench: which tested commit of main, under which tag.

It writes `tag` and `sha` to GITHUB_OUTPUT, or nothing when there is nothing to publish.
"""
from datetime import datetime, timezone
import os
import re
import subprocess

import ci_plan
import nightly
import release
import release_notes


def differs(base, sha, matches):
    """Whether a file that `matches` changed between two commits."""
    paths = nightly.output("git", "-c", "core.quotePath=false", "diff", "--name-only", "--no-renames", base, sha)
    return any(matches(path) for path in paths.split("\n") if path)


def tested(path):
    """Whether workbench.yml tests this file."""
    return any(pattern.match(path) for pattern in (ci_plan.WORKBENCH_OWN, ci_plan.WORKBENCH_CRATES, ci_plan.WORKBENCH_CI))


def passed_on_linux(sha):
    """Whether workbench.yml passed on main with the Workbench of this commit."""
    runs = ci_plan.api("actions/workflows/workbench.yml/runs?branch=main&status=success&per_page=50")["workflow_runs"]
    # A fork's branch can be called main too.
    return any(run["event"] != "pull_request" and ci_plan.is_ancestor(run["head_sha"])
               and not differs(run["head_sha"], sha, tested) for run in runs)


def version():
    """The version the next release would have: Workbench's own, or the patch after it once released."""
    manifest = (release.ROOT / "apps/workbench/host/Cargo.toml.in").read_text(encoding="utf8")
    current = re.search(release.PACKAGE_VERSION, manifest, re.MULTILINE)[2]
    done = subprocess.run(["git", "rev-parse", "-q", "--verify", f"refs/tags/workbench-v{current}"],
                          stdout=subprocess.DEVNULL).returncode == 0
    return release.next_version(current, "patch", "none") if done else current


def plan():
    # workbench-macos.yml runs once a day. It also passes when Workbench did not change.
    sha = ci_plan.last_passed("workbench-macos.yml")
    if not sha:
        return None, "macOS has not passed on main yet"
    tag = f"workbench-v{version()}-nightly.{datetime.now(timezone.utc):%Y%m%d}" \
          f".{os.environ['GITHUB_RUN_NUMBER']}.{os.environ['GITHUB_RUN_ATTEMPT']}"
    if nightly.output("git", "tag", "--list", release_notes.TAGS["workbench"], "--contains", sha):
        return None, f"a published Workbench already has {sha[:7]}"
    previous = release_notes.nearest("workbench", tag, sha, nightlies=True)
    if not differs(previous, sha, lambda path: release_notes.concerns("workbench", [path])):
        return None, f"Workbench did not change between {previous} and {sha[:7]}"
    if not passed_on_linux(sha):
        return None, f"workbench.yml has not passed on main with the Workbench of {sha[:7]}"
    return {"tag": tag, "sha": sha}, f"{tag} from {sha}"


if __name__ == "__main__":
    outputs, why = plan()
    line = f"{'Planned' if outputs else 'Nothing to publish'}: {why}"
    print(line)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        print(line, file=summary)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        for name, value in (outputs or {}).items():
            print(f"{name}={value}", file=out)
