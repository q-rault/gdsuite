"""Keep godot-versions.json on the newest stable patch of each Godot series.

    python scripts/godot_releases.py             # update godot-versions.json
    python scripts/godot_releases.py --dry-run   # only say what would change

Reads godotengine/godot's GitHub releases. A newer patch of a supported or
deprecated series (4.6.4) replaces the one in the file: every GD*
repository's CI then tests it. A newer series (4.9) is not added: it needs
gdanalyzer's engine API and analyzer first, so it is only reported
(`new_series`), and the godot-releases workflow opens an issue.

With --github-output FILE (GitHub Actions), it writes `changed`, `title`,
`body` and `new_series`.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSIONS = ROOT / "godot-versions.json"
STABLE = re.compile(r"^(\d+)\.(\d+)(?:\.(\d+))?-stable$")


def key(release: str) -> tuple[int, int, int]:
    parts = [int(p) for p in release.split(".")]
    return (parts + [0, 0])[0], (parts + [0, 0])[1], (parts + [0, 0, 0])[2]


def stable_releases() -> list[str]:
    """Every stable Godot 4 release, such as 4.6.3 or 4.8."""
    found: list[str] = []
    headers = {"Accept": "application/vnd.github+json", "User-Agent": "gdsuite-godot-releases"}
    if token := os.environ.get("GITHUB_TOKEN"):
        headers["Authorization"] = f"Bearer {token}"
    for page in range(1, 6):
        url = f"https://api.github.com/repos/godotengine/godot/releases?per_page=100&page={page}"
        with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=30) as response:
            releases = json.load(response)
        if not releases:
            break
        for release in releases:
            match = STABLE.match(release["tag_name"])
            if match and not release.get("prerelease") and match.group(1) == "4":
                found.append(release["tag_name"].removesuffix("-stable"))
    return found


def newest_by_series(releases: list[str]) -> dict[str, str]:
    newest: dict[str, str] = {}
    for release in releases:
        series = ".".join(release.split(".")[:2])
        if series not in newest or key(release) > key(newest[series]):
            newest[series] = release
    return newest


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--github-output")
    args = parser.parse_args()

    data = json.loads(VERSIONS.read_text(encoding="utf-8"))
    newest = newest_by_series(stable_releases())
    changes: list[str] = []
    for group in ("supported", "deprecated"):
        for series, release in data.get(group, {}).items():
            latest = newest.get(series)
            if latest and key(latest) > key(release):
                changes.append(f"{release} -> {latest}")
                data[group][series] = latest
    top = max(data["supported"], key=lambda s: key(s))
    new_series = sorted((s for s in newest if key(s) > key(top)), key=key)

    for change in changes:
        print(change)
    for series in new_series:
        print(f"new series: Godot {newest[series]} (not added: gdanalyzer needs its engine API first)")
    if not changes and not new_series:
        print("godot-versions.json has the newest patch of every series")
    if changes and not args.dry_run:
        VERSIONS.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")

    if args.github_output:
        title = "Test Godot " + ", ".join(c.split(" -> ")[1] for c in changes)
        body = (
            "Godot released a newer patch. Every GD* repository's CI tests the versions in "
            "`godot-versions.json` (through `.github/actions/godot-versions`): merging this "
            "makes them test it.\n\n" + "\n".join(f"- {c}" for c in changes)
        )
        with open(args.github_output, "a", encoding="utf-8") as out:
            out.write(f"changed={'true' if changes else 'false'}\n")
            out.write(f"title={title}\n")
            out.write(f"body<<EOF\n{body}\nEOF\n")
            out.write(f"new_series={' '.join(newest[s] for s in new_series)}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
