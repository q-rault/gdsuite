"""Builds the editor addon zip of a release, for the Asset Store and the GitHub release.

    python scripts/addon_zip.py v0.9.0 artifacts/ dist/ --repo q-rault/gdsuite

The zip holds addons/gdsuite/ alone, as the Asset Store asks, plus
addons/gdsuite/download.cfg: the release's archive and SHA-256 for each
platform. On first enable, an addon with no gdsuite downloads its platform's
archive and uses it only when the SHA-256 matches, so a given addon version
always installs the same gdsuite. download.cfg is also written next to the
zip, as a release file of its own: the addon `gdsuite init` installs has no
download.cfg, and gets it from the release of its version. Publish release
(.github/workflows/release.yml) runs this once the archives are built.
"""

import argparse
import hashlib
import pathlib
import re
import sys
import zipfile


ROOT = pathlib.Path(__file__).resolve().parent.parent
ADDON = ROOT / "editor" / "addons" / "gdsuite"
# Each target installer.gd maps a platform to. The release builds them all.
TARGETS = [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
]
# Written by gdsuite in a project (and by CI in editor/): not part of the addon.
SKIPPED = {"files.sha256"}
# Fixed, so the same sources make the same zip.
TIMESTAMP = (2020, 1, 1, 0, 0, 0)


def archive_for(archives: pathlib.Path, tag: str, target: str) -> pathlib.Path:
    for extension in ("tar.gz", "zip"):
        path = archives / f"gdsuite-{tag}-{target}.{extension}"
        if path.is_file():
            return path
    raise SystemExit(f"ERROR: no gdsuite-{tag}-{target} archive in {archives}")


def sha256(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def download_cfg(tag: str, archives: pathlib.Path, repo: str) -> str:
    version = tag.removeprefix("v")
    lines = [
        "; Written by scripts/addon_zip.py: the gdsuite this addon downloads when",
        "; the computer has none, and the SHA-256 the download must have.",
        "",
        "[release]",
        "",
        f'version="{version}"',
        f'url="https://github.com/{repo}/releases/download/{tag}/"',
    ]
    for target in TARGETS:
        path = archive_for(archives, tag, target)
        lines += [
            "",
            f"[{target}]",
            "",
            f'file="{path.name}"',
            f'sha256="{sha256(path)}"',
            f"size={path.stat().st_size}",
        ]
    return "\n".join(lines) + "\n"


def addon_files() -> list[pathlib.Path]:
    files = []
    for path in sorted(ADDON.rglob("*")):
        relative = path.relative_to(ADDON)
        if path.is_dir() or path.name in SKIPPED:
            continue
        if any(part.startswith(".") for part in relative.parts):
            continue
        files.append(path)
    return files


def check_plugin_version(version: str) -> None:
    text = (ADDON / "plugin.cfg").read_text(encoding="utf8")
    found = re.search(r'^version="([^"]*)"', text, re.MULTILINE)
    if found is None or found.group(1) != version:
        actual = found.group(1) if found else "none"
        raise SystemExit(f"ERROR: plugin.cfg has version {actual}, not {version}")


def add(zip_file: zipfile.ZipFile, name: str, data: bytes) -> None:
    info = zipfile.ZipInfo(name, TIMESTAMP)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = 0o644 << 16
    zip_file.writestr(info, data)


def build(tag: str, archives: pathlib.Path, out: pathlib.Path, repo: str) -> pathlib.Path:
    check_plugin_version(tag.removeprefix("v"))
    manifest = download_cfg(tag, archives, repo)
    out.mkdir(parents=True, exist_ok=True)
    path = out / f"gdsuite-addon-{tag}.zip"
    with zipfile.ZipFile(path, "w") as zip_file:
        for file in addon_files():
            # LF everywhere: gdsuite compares the files it wrote by their hash.
            data = file.read_bytes().replace(b"\r\n", b"\n")
            add(zip_file, f"addons/gdsuite/{file.relative_to(ADDON).as_posix()}", data)
        add(zip_file, "addons/gdsuite/download.cfg", manifest.encode("utf8"))
    (out / "download.cfg").write_text(manifest, encoding="utf8", newline="\n")
    return path


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("tag", help="the release tag, such as v0.9.0")
    parser.add_argument("archives", type=pathlib.Path, help="folder of the release archives")
    parser.add_argument("out", type=pathlib.Path, help="folder to write the zip to")
    parser.add_argument("--repo", default="q-rault/gdsuite", help="GitHub repository of the release")
    args = parser.parse_args(argv)
    print(build(args.tag, args.archives, args.out, args.repo))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
