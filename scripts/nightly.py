"""Plan a nightly from main, verify its archives or check a promotion."""
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import zipfile

import addon_zip
import release


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def candidate():
    cfg = output("gh", "release", "download", "nightly", "--pattern", "download.cfg", "--output", "-")
    match = re.search(r'^version="(\d+\.\d+\.\d+-nightly\.\d{8}\.\d+\.\d+)"$', cfg, re.M)
    if not match:
        raise SystemExit("Invalid nightly channel manifest")
    tag = "v" + match[1]
    return tag, output("git", "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}")


def relevant(path):
    if path.startswith("crates/"):
        return "/src/" in path or "/data/" in path or "/assets/" in path or path.endswith("/Cargo.toml")
    return path.startswith(("src/", "editor/addons/", "examples/starter/")) or path in {
        "Cargo.lock", "Cargo.toml", ".gdsuite-release.toml", "godot-versions.json",
        "scripts/install.sh", "scripts/install.ps1", "scripts/addon_zip.py",
    }


def plan():
    sha = os.environ["GITHUB_SHA"]
    scheduled = os.environ["GITHUB_EVENT_NAME"] == "schedule"
    if scheduled and output("git", "log", "-1", "--format=%s").startswith("release: v"):
        print("Skipping the version-only release commit")
        return
    if scheduled and output("git", "tag", "--list", "nightly"):
        tag, previous = candidate()
        changes = output("git", "diff", "--name-only", previous, sha).splitlines()
        if not any(map(relevant, changes)):
            print(f"No product changes since {tag}")
            return
    runs = json.loads(output("gh", "run", "list", "--workflow", "ci.yml", "--commit", sha,
                             "--branch", "main", "--json", "conclusion,event"))
    if not runs or runs[0]["conclusion"] != "success":
        raise SystemExit("No green ci.yml run for this commit on main. Run CI first.")
    core = release.next_version(release.cargo_version(), "patch", "none")
    date = datetime.now(timezone.utc).strftime("%Y%m%d")
    tag = f"v{core}-nightly.{date}.{os.environ['GITHUB_RUN_NUMBER']}.{os.environ['GITHUB_RUN_ATTEMPT']}"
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
    tag, sha = candidate()
    if sha != os.environ["GITHUB_SHA"]:
        raise SystemExit(f"{tag} was built from {sha}. Publish a nightly of current main first.")
    print(f"Promoting the sources of {tag} ({sha})")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan"]:
            plan()
        case ["verify"]:
            verify(Path("dist"), os.environ["TAG"], os.environ["GITHUB_REPOSITORY"])
        case ["promote"]:
            promote()
        case _:
            raise SystemExit("usage: nightly.py plan|verify|promote")
