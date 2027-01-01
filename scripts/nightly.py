"""Plan a nightly from main, verify its archives or check a promotion."""
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import zipfile

import addon_zip
import release


def output(*args):
    return subprocess.check_output(args, text=True).strip()


NIGHTLY = re.compile(r"v(\d+)\.(\d+)\.(\d+)-nightly\.(\d{8})\.(\d+)\.(\d+)")
GAP = timedelta(hours=12)
# Workbench and Engine have their own releases.
NOT_SHIPPED = ("apps", "engine", "docs/content/engine", ".github/actions/workbench-linux", *(f".github/workflows/{name}.yml" for name in (
    "workbench", "workbench-godot-tools", "workbench-macos", "workbench-nightly", "workbench-package",
    "workbench-release", "engine", "engine-release")))
# Only fetch release metadata, including older pages after retries.
QUERY = """
query($owner: String!, $name: String!, $endCursor: String) {
  repository(owner: $owner, name: $name) {
    releases(first: 100, after: $endCursor) {
      nodes { tagName isDraft publishedAt }
      pageInfo { hasNextPage endCursor }
    }
  }
}
"""


def history():
    pages = json.loads(output("gh", "api", "graphql", "--paginate", "--slurp",
                              "-F", "owner={owner}", "-F", "name={repo}", "-f", f"query={QUERY}"))
    return [item for page in pages for item in page["data"]["repository"]["releases"]["nodes"]
            if not item["isDraft"] and item["publishedAt"] and NIGHTLY.fullmatch(item["tagName"])]


def order(tag):
    match = NIGHTLY.fullmatch(tag)
    if not match:
        raise SystemExit(f"Invalid nightly tag: {tag}")
    return tuple(map(int, match.groups()))


def latest(items):
    return max((item["tagName"] for item in items), key=order, default=None)


def commit(tag):
    return output("git", "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}")


def require_ancestor(previous, sha):
    if subprocess.run(["git", "merge-base", "--is-ancestor", previous, sha]).returncode:
        raise SystemExit(f"{previous} is not in the history of {sha}")


def only_apps(previous, sha):
    """Whether everything that changed between two commits is outside GDSuite's own releases."""
    paths = [".", *(f":(exclude){path}" for path in NOT_SHIPPED)]
    code = subprocess.run(["git", "diff", "--quiet", previous, sha, "--", *paths]).returncode
    if code > 1:
        raise SystemExit(f"git diff {previous} {sha} failed")
    return code == 0


def due(items, sha, now):
    tag = latest(items)
    if not tag:
        return True
    published = max(datetime.fromisoformat(item["publishedAt"]) for item in items)
    if now - published < GAP:
        print(f"Waiting until {published + GAP} before another automatic nightly")
        return False
    previous = commit(tag)
    require_ancestor(previous, sha)
    if previous == sha:
        print(f"No new commits since {tag}")
        return False
    if only_apps(previous, sha):
        print(f"No toolchain files changed since {tag}")
        return False
    return True


def check_main(sha, main):
    """Refuse a build if main has newer changes to toolchain files."""
    require_ancestor(sha, main)
    if not only_apps(sha, main):
        raise SystemExit("main moved during the build. Run Nightly again.")


def check_order(tag, items):
    version = order(tag)
    for item in items:
        other = order(item["tagName"])
        # A retry after midnight keeps its original run number.
        if version <= other or version[-2:] <= other[-2:]:
            raise SystemExit(f"Refusing stale nightly {tag}, already published {item['tagName']}")


def plan():
    sha = os.environ["GITHUB_SHA"]
    scheduled = os.environ["GITHUB_EVENT_NAME"] == "schedule"
    now = datetime.now(timezone.utc)
    items = history()
    if scheduled and not due(items, sha, now):
        return
    runs = json.loads(output("gh", "run", "list", "--workflow", "ci.yml", "--commit", sha,
                             "--branch", "main", "--json", "conclusion,event"))
    if not runs or runs[0]["conclusion"] != "success":
        if scheduled:
            print("No passing CI result for this commit yet. Checking again next hour.")
            return
        raise SystemExit("No green ci.yml run for this commit on main. Run CI first.")
    core = release.next_version(release.cargo_version(), "patch", "none")
    date = now.strftime("%Y%m%d")
    tag = f"v{core}-nightly.{date}.{os.environ['GITHUB_RUN_NUMBER']}.{os.environ['GITHUB_RUN_ATTEMPT']}"
    check_order(tag, items)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print(f"tag={tag}", file=out)
    print(f"Building {tag} from {sha}")


def verify(dist, tag, repo):
    expected = addon_zip.download_cfg(tag, dist, repo).encode()
    if (dist / "download.cfg").read_bytes() != expected:
        raise SystemExit("Archive checksums and download.cfg disagree")
    with zipfile.ZipFile(dist / f"gdsuite-addon-{tag}.zip") as addon:
        if addon.read("addons/gdsuite/download.cfg") != expected:
            raise SystemExit("The addon contains a different download.cfg")
        if f'version="{tag[1:]}"' not in addon.read("addons/gdsuite/plugin.cfg").decode().splitlines():
            raise SystemExit("Wrong addon version")


def promote():
    tag = latest(history())
    if not tag:
        raise SystemExit("No published nightly to promote")
    sha = commit(tag)
    require_ancestor(sha, os.environ["GITHUB_SHA"])
    version = tomllib.loads(output("git", "show", f"{sha}:Cargo.toml"))["package"]["version"]
    if version != release.cargo_version():
        raise SystemExit("A release changed the version since this nightly. Build a fresh nightly.")
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        print(f"sha={sha}", file=out)
    print(f"Promoting the sources of {tag} ({sha})")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan"]:
            plan()
        case ["check-main", main]:
            check_main(os.environ["GITHUB_SHA"], main)
        case ["check-order"]:
            # Re-running only failed jobs can reuse a previous plan.
            items = history()
            check_order(os.environ["TAG"], items)
            if os.environ["GITHUB_EVENT_NAME"] == "schedule" and not due(
                items, os.environ["GITHUB_SHA"], datetime.now(timezone.utc)
            ):
                raise SystemExit("This scheduled build is no longer eligible")
        case ["verify"]:
            verify(Path("dist"), os.environ["TAG"], os.environ["GITHUB_REPOSITORY"])
        case ["promote"]:
            promote()
        case _:
            raise SystemExit("usage: nightly.py plan|check-main REF|check-order|verify|promote")
