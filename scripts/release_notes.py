"""Release notes for GDSuite, Workbench or Engine: GitHub's list of pull requests, without
those that change nothing in that product.

    release_notes.py gdsuite v0.24.0 [COMMIT]
    release_notes.py workbench workbench-v0.1.0-alpha.2 [COMMIT]
    release_notes.py engine engine-v0.1.0-alpha.1 [COMMIT]

Prints them. COMMIT is the source of a release that has no tag yet, HEAD by default.
Needs every tag and the whole history, and a GH_TOKEN that can write contents: GitHub
asks for that, but the request creates nothing.
"""
import json
import os
import re
import subprocess
import sys

import nightly


REPO = os.environ.get("GITHUB_REPOSITORY", "q-rault/gdsuite")
NAMES = {"gdsuite": "GDSuite", "workbench": "GDSuite Workbench", "engine": "GDSuite Engine"}
TAGS = {"gdsuite": "v[0-9]*", "workbench": "workbench-v[0-9]*", "engine": "engine-v[0-9]*"}
STABLE = re.compile(r"v(\d+)\.(\d+)\.(\d+)")

# A change to these files alone is not in GDSuite's notes. A file that no line knows
# is, so a new folder shows too much rather than too little.
NOT_GDSUITE = re.compile("|".join([
    *(rf"{re.escape(path)}(/|$)" for path in nightly.NOT_SHIPPED),
    r"engine/", r"docs/content/(workbench|engine)/", r"docs/scripts/(workbench|product-docs)\.mjs$",
    # Upkeep of the repository, except what builds the archives and the install scripts.
    r"\.github/(?!workflows/build-artifacts\.yml$)", r"scripts/(?!addon_zip\.py$|install\.)",
    r"(AGENTS|MONOREPO|RELEASING)\.md$", r"(crates/[^/]+/)?tests/",
]))
# Workbench's notes only have the changes to these files: its own, and the code it
# compiles from GDSuite's crates.
WORKBENCH = re.compile(r"apps/workbench/(?!AGENTS\.md$|host/Cargo\.lock$)|docs/content/workbench/"
                       r"|crates/(gdanalyzer|gdsyntax|gdtidy)/(src|data)/")
ENGINE = re.compile(r"engine/|docs/content/engine/|\.github/workflows/engine(?:-release)?\.yml$"
                    r"|crates/gdsyntax/(src/|Cargo\.toml$)")
ENTRY = re.compile(r"\* .* in https://\S+/pull/(\d+)")


def concerns(product, paths):
    """Whether a change to these files belongs in the notes of a product."""
    if product == "workbench":
        return any(WORKBENCH.match(path) for path in paths)
    if product == "engine":
        return any(ENGINE.match(path) for path in paths)
    return any(not NOT_GDSUITE.match(path) for path in paths)


def select(product, body, changed):
    """GitHub's notes without the other entries. `changed` maps a pull request to its files."""
    def keep(line):
        entry = ENTRY.fullmatch(line)
        if not entry:
            return True
        if line.startswith("* release: v"):
            return False
        # A pull request without a commit of its own stays: hiding it could hide a change.
        return entry[1] not in changed or concerns(product, changed[entry[1]])

    sections = []
    for section in re.split(r"(?m)^(?=## |\*\*Full Changelog)", body.replace("\r", "")):
        lines = [line for line in section.strip().split("\n") if keep(line)]
        # A title alone: all its entries are gone.
        if lines != [""] and not (len(lines) == 1 and lines[0].startswith("## ")):
            sections.append("\n".join(lines))
    return sections


def changed_files(start, end):
    """The files of each pull request merged between two commits, from its squash commit."""
    log = nightly.output("git", "-c", "core.quotePath=false", "log", "--no-renames", "--name-only",
                         "--format=%x01%s", f"{start}..{end}")
    changed = {}
    for commit in log.split("\x01")[1:]:
        subject, _, paths = commit.partition("\n")
        number = re.search(r"\(#(\d+)\)$", subject)
        if number:
            changed.setdefault(number[1], []).extend(filter(None, paths.split("\n")))
    return changed


def nearest(product, tag, commit, nightlies, *, optional=False):
    """The last release of a product in the history of a commit."""
    skip = [f"--exclude={tag}", *([] if nightlies else ["--exclude=*-nightly.*"])]
    if product == "gdsuite":
        skip += [f"--exclude=*-{kind}.*" for kind in ("alpha", "beta", "rc")]
    found = subprocess.run(["git", "describe", "--tags", "--abbrev=0", f"--match={TAGS[product]}", *skip, commit],
                           capture_output=True, text=True)
    if found.returncode:
        if optional and ("No names found" in found.stderr or "No tags can describe" in found.stderr):
            return None
        raise SystemExit(f"No release of {product} before {tag}: {found.stderr.strip()}")
    return found.stdout.strip()


def last_release(product, tag, commit):
    """The release before this one, other than a nightly."""
    if product != "gdsuite":
        return nearest(product, tag, commit, nightlies=False, optional=product == "engine")
    # A promoted nightly is tagged beside main, where `git describe` doesn't see it.
    version = tuple(map(int, STABLE.match(tag).groups()))
    stable = [tuple(map(int, match.groups())) for name in nightly.output("git", "tag", "--list", "v*").split()
              if (match := STABLE.fullmatch(name))]
    return "v{}.{}.{}".format(*max(other for other in stable if other < version))


def notes(product, tag, commit):
    """The notes of a release: since the last one, or for a nightly since the last nightly."""
    release = last_release(product, tag, commit)
    if release is None:
        log = nightly.output("git", "log", "--reverse", "--format=%s", commit, "--",
                             "engine/", "docs/content/engine/", ".github/workflows/engine.yml",
                             ".github/workflows/engine-release.yml")
        entries = []
        for line in log.splitlines():
            match = re.fullmatch(r"(.*) \(#(\d+)\)", line)
            if match:
                entries.append(f"* {match[1]} ([#{match[2]}](https://github.com/{REPO}/pull/{match[2]}))")
        return "\n".join(["## What's Changed", "", "First GDSuite Engine release.", "", *entries]).rstrip()
    is_nightly = "-nightly." in tag
    start = nearest(product, tag, commit, nightlies=True) if is_nightly else release
    answer = nightly.output("gh", "api", f"repos/{REPO}/releases/generate-notes", "-f", f"tag_name={tag}",
                            "-f", f"target_commitish={commit}", "-f", f"previous_tag_name={start}")
    sections = select(product, json.loads(answer)["body"], changed_files(start, commit))
    if not any(section.startswith("## What's Changed") for section in sections):
        sections.insert(0, f"No change to {NAMES[product]} itself since {start}.")
    if is_nightly and start != release:
        sections.append(f"**Since {release}**: https://github.com/{REPO}/compare/{release}...{tag}")
    return "\n\n".join(sections)


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4) or sys.argv[1] not in NAMES:
        raise SystemExit("usage: release_notes.py gdsuite|workbench|engine TAG [COMMIT]")
    sys.stdout.reconfigure(encoding="utf8", newline="\n")
    print(notes(sys.argv[1], sys.argv[2], nightly.output("git", "rev-parse", (sys.argv[3:] or ["HEAD"])[0] + "^{commit}")))
