"""Build the latest release of every tool into gdsuite.

    python scripts/pin_tools.py                # pin
    python scripts/pin_tools.py --dry-run      # only say what would change

The tools are built into gdsuite from crates.io, at exact versions. For each
tool whose latest crates.io release differs from its pin, this updates the
dependency in Cargo.toml and Cargo.lock (`cargo update --precise`) and the
tested version in .gdsuite-release.toml (and gdtest's harness contract). The
test fixtures read the versions from the manifest. Releasing gdsuite is a
separate step, Cut release: the PR says which bump it suggests, minor when a
tool's major or minor version changed, patch otherwise.

With --github-output FILE (GitHub Actions), it writes `changed`, `title` and
`body` for the pin-tools workflow.

The docs' playground (docs/playground) builds gdanalyzer and gdtidy as
WebAssembly: it follows the versions in gdsuite's Cargo.lock.
`--check-playground` only checks that it does (CI); `--sync-playground`
only makes it (after a gdanalyzer update, update-gdanalyzer.yml).
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / ".gdsuite-release.toml"
CARGO_TOML = ROOT / "Cargo.toml"
PLAYGROUND_TOML = ROOT / "docs" / "playground" / "Cargo.toml"
PLAYGROUND_CRATES = ("gdanalyzer", "gdtidy")
# Libraries gdsuite uses itself as well as through the tools: a tool that
# moves to a new minor version of one (0.10 -> 0.11, not compatible) moves
# gdsuite's own requirement with it, or Cargo.lock would hold both.
SHARED_LIBRARIES = ("gdanalyzer",)
TOOL = re.compile(
    r'^\[tools\.(?P<tool>[a-z0-9_-]+)\]\s*\n'
    r'acquire = \{ kind = "bundled" \}\s*\n'
    r'tested = "==(?P<tested>[^"]+)"',
    re.MULTILINE,
)


def locked_version(crate: str) -> str:
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    versions = re.findall(rf'^name = "{crate}"\nversion = "([^"]+)"', lock, flags=re.MULTILINE)
    if len(versions) != 1:
        raise SystemExit(f"ERROR: {crate} is in Cargo.lock {len(versions)} times")
    return versions[0]


def locked_versions(crate: str) -> list[str]:
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    return re.findall(rf'^name = "{crate}"\nversion = "([^"]+)"', lock, flags=re.MULTILINE)


def follow_shared_libraries() -> list[str]:
    """For each shared library in Cargo.lock twice (the tools need a newer,
    incompatible version than gdsuite asks for), moves gdsuite's own
    requirement to the newest: `crate old -> new` for each one moved."""
    moved = []
    for crate in SHARED_LIBRARIES:
        versions = locked_versions(crate)
        if len(versions) < 2:
            continue
        newest = max(versions, key=version_tuple)
        text = CARGO_TOML.read_text(encoding="utf-8")
        text, count = re.subn(
            rf'^{crate} = "[^"]+"', f'{crate} = "{newest}"', text, count=1, flags=re.MULTILINE
        )
        if count == 0:
            raise SystemExit(f"ERROR: `{crate} = \"...\"` not found in {CARGO_TOML.name}")
        CARGO_TOML.write_text(text, encoding="utf-8", newline="\n")
        for old in versions:
            if old != newest:
                subprocess.run(["cargo", "update", "-p", f"{crate}@{old}"], cwd=ROOT, check=True)
        moved.append(f"{crate}: {', '.join(v for v in versions if v != newest)} -> {newest} "
                     "(gdsuite's own requirement, with the tools)")
    return moved


def sync_playground(write: bool) -> list[str]:
    """The playground's requirements that differ from gdsuite's Cargo.lock,
    as `crate old -> new`; with `write`, sets them."""
    text = PLAYGROUND_TOML.read_text(encoding="utf-8")
    changed = []
    for crate in PLAYGROUND_CRATES:
        new = locked_version(crate)
        match = re.search(rf'^{crate} = "([^"]+)"', text, flags=re.MULTILINE)
        if match is None:
            raise SystemExit(f"ERROR: `{crate} = \"...\"` not found in {PLAYGROUND_TOML}")
        if match.group(1) != new:
            changed.append(f"{crate} {match.group(1)} -> {new}")
            text = text[: match.start(1)] + new + text[match.end(1) :]
    if write and changed:
        PLAYGROUND_TOML.write_text(text, encoding="utf-8", newline="\n")
    return changed


def latest_version(crate: str) -> str | None:
    """The crate's latest stable version, or None when crates.io doesn't have it."""
    request = urllib.request.Request(
        f"https://crates.io/api/v1/crates/{crate}",
        headers={"User-Agent": "gdsuite-pin-tools (https://github.com/q-rault/gdsuite)"},
    )
    try:
        with urllib.request.urlopen(request) as response:
            return json.load(response)["crate"]["max_stable_version"]
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def version_tuple(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in re.findall(r"\d+", version)[:3])


def replace_once(text: str, old: str, new: str, where: Path) -> str:
    if old not in text:
        raise SystemExit(f"ERROR: `{old}` not found in {where.name}")
    return text.replace(old, new, 1)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--github-output", type=Path)
    parser.add_argument("--check-playground", action="store_true")
    parser.add_argument("--sync-playground", action="store_true")
    args = parser.parse_args()

    if args.sync_playground:
        for line in sync_playground(write=True):
            print(f"playground: {line}")
        return 0

    if args.check_playground:
        stale = sync_playground(write=False)
        for line in stale:
            print(f"error: docs/playground builds {line} (gdsuite's Cargo.lock); run scripts/pin_tools.py")
        return 1 if stale else 0

    manifest = MANIFEST.read_text(encoding="utf-8")
    changes = []
    for match in TOOL.finditer(manifest):
        tool, tested = match.group("tool", "tested")
        latest = latest_version(tool)
        if latest is None:
            # gdcompile, until its first release under that name.
            print(f"warning: {tool} is not on crates.io yet, its pin is kept")
            continue
        if latest != tested:
            changes.append((tool, tested, latest))

    if not changes:
        print("every tool is pinned to its latest release")
        if args.github_output:
            with args.github_output.open("a", encoding="utf-8") as out:
                out.write("changed=false\n")
        return 0

    cargo_toml = CARGO_TOML.read_text(encoding="utf-8")
    minor = any(version_tuple(old)[:2] != version_tuple(new)[:2] for _, old, new in changes)
    suggested = "minor" if minor else "patch"
    pins = ", ".join(f"{tool} {new}" for tool, _, new in changes)
    title = f"Build in {pins}"
    for tool, old, new in changes:
        print(f"{tool}: {old} -> {new}")
    print(f"then Cut release with bump: {suggested}")
    if args.dry_run:
        return 0

    for tool, old, new in changes:
        manifest = replace_once(
            manifest,
            f'[tools.{tool}]\nacquire = {{ kind = "bundled" }}\ntested = "=={old}"',
            f'[tools.{tool}]\nacquire = {{ kind = "bundled" }}\ntested = "=={new}"',
            MANIFEST,
        )
        if tool == "gdtest":
            manifest = re.sub(
                r'^required_harness = "==[^"]+"',
                f'required_harness = "=={new}"',
                manifest,
                flags=re.MULTILINE,
            )
        # Also replaces a pin written as a table, such as
        # `{ version = "...", package = "..." }`.
        cargo_toml, count = re.subn(
            rf"^{tool} = .*$", f'{tool} = "={new}"', cargo_toml, count=1, flags=re.MULTILINE
        )
        if count == 0:
            raise SystemExit(f"ERROR: `{tool} = ` not found in {CARGO_TOML.name}")
    changes_note: list[str] = []
    MANIFEST.write_text(manifest, encoding="utf-8", newline="\n")
    CARGO_TOML.write_text(cargo_toml, encoding="utf-8", newline="\n")
    # Moves the tools, and what they need, in Cargo.lock; fails when the new
    # versions can't build together.
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    for tool, _, new in changes:
        if f'name = "{tool}"\n' in lock:
            subprocess.run(["cargo", "update", "-p", tool, "--precise", new], cwd=ROOT, check=True)
        else:
            # A crate new to Cargo.lock: resolve it, and only it.
            subprocess.run(["cargo", "update", "--workspace"], cwd=ROOT, check=True)
    for line in follow_shared_libraries():
        print(line)
        changes_note.append(line)
    for line in sync_playground(write=True):
        print(f"playground: {line}")

    if args.github_output:
        lines = [
            "Builds the latest tool releases into gdsuite. Merging it releases nothing: "
            f"then run **Cut release** with bump **{suggested}** "
            "(minor when a tool's major or minor version changed, patch otherwise).",
            "",
            "| Tool | Built in | Latest |",
            "|---|---|---|",
        ]
        lines += [
            f"| {tool} | {old} | [{new}](https://crates.io/crates/{tool}/{new}) |"
            for tool, old, new in changes
        ]
        if changes_note:
            lines += [""] + [f"- {line}" for line in changes_note]
        lines += [
            "",
            "This PR is updated in place when another tool is released before it is merged.",
        ]
        body = "\n".join(lines)
        with args.github_output.open("a", encoding="utf-8") as out:
            out.write("changed=true\n")
            out.write(f"title={title}\n")
            out.write(f"body<<PIN_TOOLS_EOF\n{body}\nPIN_TOOLS_EOF\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
