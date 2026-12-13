import pathlib
import shutil

ROOT = pathlib.Path(__file__).resolve().parent.parent


def sync_assets() -> None:
    """Copy addons/ into the gdtest crate, which embeds them for `gdtest init`."""
    destination = ROOT / "crates/gdtest/assets/addons"
    shutil.rmtree(destination, ignore_errors=True)
    shutil.copytree(ROOT / "addons", destination)


if __name__ == "__main__":
    sync_assets()
