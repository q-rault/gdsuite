"""Versions for Cut release (.github/workflows/cut-release.yml).

    python scripts/release.py next-version minor rc   # the version a release would get
    python scripts/release.py bump 0.6.0              # set it in every file that has it
    python scripts/release.py bump-crates             # bump the workspace crates that changed
    python scripts/release.py check-version-sync
"""

import os
import pathlib
import re
import subprocess
import sys
import tomllib

import publish_workspace


SEMVER_RE = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?")
ROOT = pathlib.Path(__file__).resolve().parent.parent
PACKAGE_VERSION = r'^(\[package\]\s*\n(?:[^\[\n].*\n)*?version\s*=\s*)"([^"]+)"'
PLUGIN_CFG = "editor/addons/gdsuite/plugin.cfg"
# Other files that have to report a crate's version: (path, what precedes it).
VERSION_COPIES = {
    "gdtest": (
        ("crates/gdtest/addons/gdtest/gdtest_worker.gd", r'^(const HARNESS_VERSION := )'),
        ("crates/gdtest/addons/gdtest_editor/plugin.cfg", r'^(version=)'),
    ),
}


def read(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf8")


def replace(path: str, pattern: str, repl: str, *, flags: int = re.MULTILINE, count: int = 1) -> None:
    file_path = ROOT / path
    # Read and write without newline translation: the repo is LF on every platform.
    original = file_path.read_bytes().decode("utf8").replace(chr(13), "")
    text, changed = re.subn(pattern, repl, original, count=count, flags=flags)
    if changed < 1:
        raise SystemExit(f"ERROR: pattern not found in {path}")
    file_path.write_bytes(text.encode("utf8"))
    print(f"  {path}")


def check_release_version(version: str) -> None:
    if not SEMVER_RE.fullmatch(version):
        raise SystemExit(
            f"ERROR: invalid release version '{version}'. Expected semver like 0.2.0 or 0.2.0-beta.1"
        )


def cargo_version() -> str:
    match = re.search(PACKAGE_VERSION, read("Cargo.toml"), re.MULTILINE)
    if match is None:
        raise SystemExit("ERROR: failed to read version from Cargo.toml")
    return match.group(2)


def suite_version() -> str:
    """The version .gdsuite-release.toml records, which doctor shows."""
    match = re.search(r'^\[suite\]\s*\nversion\s*=\s*"([^"]+)"', read(".gdsuite-release.toml"), re.MULTILINE)
    if match is None:
        raise SystemExit("ERROR: failed to read [suite] version from .gdsuite-release.toml")
    return match.group(1)


def plugin_version() -> str:
    """The version of the editor addon, which Godot shows in Project Settings → Plugins."""
    match = re.search(r'^version="([^"]+)"', read(PLUGIN_CFG), re.MULTILINE)
    if match is None:
        raise SystemExit(f"ERROR: failed to read version from {PLUGIN_CFG}")
    return match.group(1)


def check_version_sync() -> None:
    expected = cargo_version()
    for name, version in ((".gdsuite-release.toml [suite]", suite_version()), (PLUGIN_CFG, plugin_version())):
        if version != expected:
            sys.stderr.write(f"ERROR: {name} version {version} does not match Cargo.toml {expected}\n")
            raise SystemExit(1)

    release = tomllib.loads(read(".gdsuite-release.toml"))
    dependencies = tomllib.loads(read("Cargo.toml"))["workspace"]["dependencies"]
    for tool, spec in release["tools"].items():
        dependency = dependencies[tool]
        manifest = tomllib.loads(read(f"{dependency['path']}/Cargo.toml"))
        version = manifest["package"]["version"]
        if spec["tested"] != f"=={version}" or dependency["version"] != f"={version}":
            raise SystemExit(f"ERROR: {tool} {version} does not match the workspace and release pins")
    if release["contracts"]["gdtest"]["required_harness"] != release["tools"]["gdtest"]["tested"]:
        raise SystemExit("ERROR: gdtest harness contract does not match the bundled gdtest")
    for name, copies in VERSION_COPIES.items():
        version = dependencies[name]["version"].lstrip("=")
        for path, prefix in copies:
            if not re.search(f'{prefix}"{re.escape(version)}"', read(path), re.MULTILINE):
                raise SystemExit(f"ERROR: {path} does not report {name} {version}")


def bump(version: str) -> None:
    check_release_version(version)
    print(f"bumping to {version}")
    replace("Cargo.toml", PACKAGE_VERSION, f'\\g<1>"{version}"')
    replace(".gdsuite-release.toml", r'^(\[suite\]\s*\nversion\s*=\s*)"[^"]+"', f'\\g<1>"{version}"')
    replace(PLUGIN_CFG, r'^(version=)"[^"]+"', f'\\g<1>"{version}"')


PRE_KINDS = ("alpha", "beta", "rc")
PARTS_RE = re.compile(r"([0-9]+)\.([0-9]+)\.([0-9]+)(?:-(alpha|beta|rc)\.([0-9]+))?")


def next_version(current: str, level: str, pre: str) -> str:
    """The version after `current` for a `level` bump (patch, minor, major),
    as a prerelease when `pre` is alpha, beta or rc, else a release.

    From a release, the level bump comes first: 0.3.2 + minor + beta -> 0.4.0-beta.1.
    From a prerelease, a level whose bump already leads to its version stays on it:
    0.4.0-beta.1 + minor + beta -> 0.4.0-beta.2, + rc -> 0.4.0-rc.1, + none -> 0.4.0.
    A level it does not cover starts a new version: 0.4.0-rc.1 + major -> 1.0.0.
    """
    if level not in ("patch", "minor", "major"):
        raise SystemExit(f"ERROR: unknown bump '{level}', expected patch, minor or major")
    if pre not in ("none", *PRE_KINDS):
        raise SystemExit(f"ERROR: unknown prerelease '{pre}', expected none, alpha, beta or rc")
    match = PARTS_RE.fullmatch(current)
    if match is None:
        raise SystemExit(f"ERROR: cannot bump '{current}': expected X.Y.Z or X.Y.Z-(alpha|beta|rc).N")
    major, minor, patch = (int(part) for part in match.group(1, 2, 3))
    cur_pre, cur_num = match.group(4), int(match.group(5) or 0)

    # A prerelease of X.Y.Z already counts as a bump to X.Y.Z when the level
    # does not reach further: any level for X.0.0, minor or patch for X.Y.0.
    stays = cur_pre is not None and (
        level == "patch"
        or (level == "minor" and patch == 0)
        or (level == "major" and minor == 0 and patch == 0)
    )
    if not stays:
        if level == "major":
            major, minor, patch = major + 1, 0, 0
        elif level == "minor":
            minor, patch = minor + 1, 0
        else:
            patch += 1

    core = f"{major}.{minor}.{patch}"
    if pre == "none":
        return core
    if stays:
        if PRE_KINDS.index(pre) < PRE_KINDS.index(cur_pre):
            raise SystemExit(f"ERROR: {current} is already past {pre}: pick {cur_pre} or later")
        if pre == cur_pre:
            return f"{core}-{pre}.{cur_num + 1}"
    return f"{core}-{pre}.1"


def version_key(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def plan_bumps(crates: dict, force_minor: set[str], is_breaking) -> list[dict]:
    """Which version each workspace crate releases as, dependencies first.

    `crates` maps a name to its `version` here, the latest one `published` (None:
    never), what it ships differently from it (`changed`) and the workspace
    crates it depends on (`deps`). `is_breaking(name, published)` tells whether
    its public API breaks. A crate ships again when it changed or a dependency
    takes a new version, which changes its requirement.
    """
    unknown = force_minor - crates.keys()
    if unknown:
        raise SystemExit(f"ERROR: unknown workspace crate: {', '.join(sorted(unknown))}")
    rows, seen, bumped = [], set(), set()

    def visit(name: str) -> None:
        if name in seen:
            return
        seen.add(name)
        crate = crates[name]
        for dependency in crate["deps"]:
            visit(dependency)
        current, latest, changed = crate["version"], crate["published"], crate["changed"]
        deps = sorted(bumped.intersection(crate["deps"]))
        row = {"name": name, "published": latest, "version": current, "bumped": False, "why": "unchanged"}
        rows.append(row)
        if latest is None:
            row["why"] = "never published"
            return
        if not changed and not deps:
            if version_key(current) > version_key(latest):
                row["why"] = "bumped, not published yet"
            elif name in force_minor:
                row["why"] = "unchanged: forced minor ignored"
            return
        why = [f"changed: {', '.join(changed[:3])}{', …' if len(changed) > 3 else ''}"] if changed else []
        why += [f"new {', '.join(deps)}"] if deps else []
        level = "patch"
        if name in force_minor:
            level = "minor"
            why.append("forced minor")
        elif changed and is_breaking(name, latest):
            # Below 1.0, the minor number is the one that says "breaking".
            level = "minor" if version_key(latest)[0] == 0 else "major"
            why.append("breaking API")
        # A version already raised by hand stays when it is high enough.
        target = max(current, next_version(latest, level, "none"), key=version_key)
        row.update(version=target, bumped=target != current, why="; ".join(why))
        if row["bumped"]:
            bumped.add(name)

    for name in sorted(crates):
        visit(name)
    return rows


def lockfiles() -> list[str]:
    # apps/workbench/host has a lockfile but no Cargo.toml: cargo cannot update it.
    return subprocess.check_output(["git", "ls-files", "*Cargo.lock"], cwd=ROOT, text=True).split()


def set_crate_version(name: str, manifest: str, version: str) -> None:
    """Set a crate's version in every file that has it."""
    replace(manifest, PACKAGE_VERSION, f'\\g<1>"{version}"')
    replace("Cargo.toml", rf'^({name} = \{{[^}}\n]*\bversion = "=?)[^"]+"', f'\\g<1>{version}"')
    release = tomllib.loads(read(".gdsuite-release.toml"))
    for table, key in (("tools", "tested"), ("contracts", "required_harness")):
        if key in release.get(table, {}).get(name, {}):
            pattern = rf'^(\[{table}\.{name}\]\n(?:[^\[\n].*\n|\n)*?{key} = )"[^"]+"'
            replace(".gdsuite-release.toml", pattern, f'\\g<1>"=={version}"')
    for path, prefix in VERSION_COPIES.get(name, ()):
        replace(path, f'{prefix}"[^"]+"', f'\\g<1>"{version}"')
    # A package with a source comes from a registry: only the local one moves.
    entry = rf'^(name = "{name}"\nversion = )"[^"]+"(?!\nsource = )'
    for path in lockfiles():
        if re.search(entry, read(path), re.MULTILINE):
            replace(path, entry, f'\\g<1>"{version}"', count=0)


def breaks_api(name: str, baseline: str) -> bool:
    """Ask cargo-semver-checks. It does not see changes of behavior."""
    code = subprocess.run(
        ["cargo", "semver-checks", "check-release", "-p", name,
         "--baseline-version", baseline, "--release-type", "minor"],
        cwd=ROOT,
    ).returncode
    # 100 is a failed check. Anything else is a failure of the tool itself.
    if code not in (0, 100):
        raise SystemExit(f"ERROR: cargo semver-checks failed on {name} (exit {code})")
    return code == 100


def version_table(rows: list[dict]) -> str:
    lines = ["| Crate | Published | Releases as | Why |", "| --- | --- | --- | --- |"]
    for row in rows:
        version = f"**{row['version']}**" if row["version"] != row["published"] else row["version"]
        lines.append(f"| {row['name']} | {row['published'] or '—'} | {version} | {row['why']} |")
    return "\n".join(lines) + "\n"


def bump_crates(force_minor: set[str]) -> None:
    """Bump the workspace crates that differ from crates.io, and their dependents."""
    os.chdir(ROOT)
    metadata, directory = publish_workspace.package_workspace(allow_dirty=True)
    # Cut release picks GDSuite's own version.
    packages = {p["name"]: p for p in metadata["packages"] if p["name"] != "gdsuite"}
    crates = {}
    for name, package in packages.items():
        releases = [r["vers"] for r in publish_workspace.index(name) if "-" not in r["vers"]]
        latest = max(releases, key=version_key, default=None)
        changed = []
        if latest is not None:
            archive = publish_workspace.published(name, latest)
            changed = publish_workspace.changes(directory, name, package["version"], archive)
        crates[name] = {
            "version": package["version"],
            "published": latest,
            "changed": changed,
            "deps": [d["name"] for d in package["dependencies"] if d["name"] in packages and d["kind"] != "dev"],
        }
    libraries = {n for n, p in packages.items() if any("lib" in t["kind"] for t in p["targets"])}
    rows = plan_bumps(crates, force_minor, lambda n, v: n in libraries and breaks_api(n, v))
    for row in rows:
        if row["bumped"]:
            name = row["name"]
            print(f"bumping {name} to {row['version']}")
            manifest = pathlib.Path(packages[name]["manifest_path"]).relative_to(ROOT).as_posix()
            set_crate_version(name, manifest, row["version"])
    table = version_table(rows)
    print(table)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf8") as out:
            out.write(f"\n{table}")


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        raise SystemExit("usage: python scripts/release.py <bump VERSION|check-release-version VERSION|check-version-sync|next-version LEVEL [PRE]|bump-crates [--minor CRATES]>")
    command = argv[1]
    if command == "check-release-version":
        check_release_version(argv[2])
    elif command == "check-version-sync":
        check_version_sync()
    elif command == "bump":
        bump(argv[2])
    elif command == "bump-crates":
        # bump-crates [--minor "gdtidy gdhealth"]
        if argv[2:] and (len(argv) != 4 or argv[2] != "--minor"):
            raise SystemExit("usage: python scripts/release.py bump-crates [--minor CRATES]")
        bump_crates(set(re.split(r"[\s,]+", argv[3] if argv[2:] else "")) - {""})
    elif command == "next-version":
        # next-version <patch|minor|major> [none|alpha|beta|rc]
        print(next_version(cargo_version(), argv[2], argv[3] if len(argv) > 3 else "none"))
    else:
        raise SystemExit(f"unknown command: {command}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
