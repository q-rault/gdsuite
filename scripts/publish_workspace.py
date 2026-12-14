"""Check packaged workspace crates against crates.io. Upload only with --publish."""

import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib
from urllib.request import urlopen


def published(name, version):
    # All GD* names have at least four characters. A network error must stop
    # the release, never be treated as evidence that a version is available.
    with urlopen(f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}", timeout=30) as index:
        entry = next((r for r in map(json.loads, index) if r["vers"] == version), None)
    if entry is None:
        return None
    if entry["yanked"]:
        raise SystemExit(f"{name} {version} was yanked. Choose a new version.")
    url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
    with urlopen(url, timeout=30) as response:
        archive = response.read()
    if hashlib.sha256(archive).hexdigest() != entry["cksum"]:
        raise SystemExit(f"Checksum mismatch for {name} {version}")
    return archive


def build_inputs(archive):
    # Ignore repository metadata, README, test fixtures and the generated
    # lockfile. Compare what actually ships, including the harness and data.
    result = {}
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as crate:
        for member in crate:
            if not member.isfile():
                continue
            path = member.name.split("/", 1)[1]
            if path.startswith(("src/", "addons/", "assets/", "data/", "editor/")) or path in (
                "build.rs", ".gdsuite-release.toml"
            ):
                result[path] = crate.extractfile(member).read()
            elif path == "Cargo.toml":
                manifest = tomllib.loads(crate.extractfile(member).read().decode())
                for key in ("dependencies", "build-dependencies", "features", "target", "lib", "bin"):
                    result[key] = manifest.get(key)
                # The original manifests mix equivalent caret requirements.
                for dependency in manifest.get("dependencies", {}).values():
                    version = dependency.get("version")
                    if version and re.fullmatch(r"\d+(?:\.\d+)?", version) and version not in ("0", "0.0"):
                        dependency["version"] = version + ".0" * (2 - version.count("."))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
    ))
    # Cut release has just changed the suite version. Publishing always runs
    # in a separate clean checkout of the final tag.
    subprocess.run(["cargo", "package", "--workspace", "--locked", "--no-verify"]
                   + ([] if args.publish else ["--allow-dirty"]), check=True)
    directory = Path(metadata["target_directory"]) / "package"
    pending = []
    suite = next(p for p in metadata["packages"] if p["name"] == "gdsuite")
    conflicts = []
    for package in metadata["packages"]:
        name, version = package["name"], package["version"]
        archive = published(name, version)
        if archive is None:
            print(f"Pending: {name} {version}")
            pending.append(name)
            continue
        local = build_inputs((directory / f"{name}-{version}.crate").read_bytes())
        remote = build_inputs(archive)
        changed = sorted(k for k in local.keys() | remote.keys() if local.get(k) != remote.get(k))
        if changed:
            conflicts.append(f"{name} {version} already published, bump it (changed: {', '.join(changed[:5])})")
        else:
            print(f"Already published: {name} {version}")
    if conflicts:
        raise SystemExit("\n".join(conflicts))
    if "-" in suite["version"] and set(pending) - {"gdsuite"}:
        print("GitHub prerelease only. New internal crates wait for a stable release.")
        return
    if pending and args.publish:
        # Cargo verifies the selected packages together and publishes them
        # in dependency order, waiting for the registry between uploads.
        selection = [arg for name in pending for arg in ("-p", name)]
        subprocess.run(["cargo", "publish", "--locked", *selection], check=True)


if __name__ == "__main__":
    main()
