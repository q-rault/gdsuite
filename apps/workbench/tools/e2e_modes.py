"""Pick the end-to-end modes that check.sh runs, one per line.

    e2e_modes.py failed  <logs> <mode…>   those that did not pass on their last run
    e2e_modes.py changed <mode…>          those named after a file this branch changed
    e2e_modes.py longest <logs> <mode…>   all of them, those that took longest last time first
    e2e_modes.py part <n>/<of> <mode…>    one part of them, from 1, for several computers
    e2e_modes.py shuffled <seed> <mode…>  all of them, in an order that the seed gives

A file tells its modes by its name or its folder's: host/src/sprites/cutter.rs
runs sprites and godot-sprites. Many files belong to no single mode: `changed`
lists them on stderr, and picks every mode when no file names one.
"""
from pathlib import Path, PurePosixPath
import random
import re
import subprocess
import sys

WORKBENCH = Path(__file__).resolve().parent.parent
# Files whose mode has another name.
ALIASES = {"treetools": "tree"}


def failed(logs, modes):
    def passed(mode):
        result = logs / f"{mode}.result"
        return " exit=0 " in result.read_text()

    # A log without a result: the run was stopped before the end of the mode.
    ran = [mode for mode in modes if (logs / f"{mode}.log").exists() or (logs / f"{mode}.result").exists()]
    return [mode for mode in ran if not (logs / f"{mode}.result").exists() or not passed(mode)]


def longest(logs, modes):
    """A long mode started last would run alone at the end. An unknown one may be long."""
    def seconds(mode):
        result = logs / f"{mode}.result"
        spent = re.search(r" (\d+)s$", result.read_text().strip()) if result.exists() else None
        return int(spent[1]) if spent else 1000

    return sorted(modes, key=seconds, reverse=True)


def shuffled(seed, modes):
    return random.Random(seed).sample(modes, len(modes))


def part(which, modes):
    """One mode in `of`: those that look alike, and take as long, are next to each other."""
    number, slash, of = which.partition("/")
    if not (slash and number.isdecimal() and of.isdecimal() and 1 <= int(number) <= int(of) <= len(modes)):
        sys.exit(f"no part {which}")
    number, of = int(number), int(of)
    return modes[number - 1 :: of]


def plain(name):
    name = name.replace("_", "").replace("-", "")
    return ALIASES.get(name, name)


def modes_of(path, modes):
    """The modes named after a file of Workbench, also in Godot's interface."""
    path = PurePosixPath(path)
    stem = path.stem.removeprefix("reopen_")
    names = {plain(name) for name in (stem, *path.parent.parts)}

    def named(mode):
        words = mode.removeprefix("godot-").split("-")
        # canvas.rs runs canvas-edit too.
        return any("".join(words[:end]) in names for end in range(1, len(words) + 1))

    return [mode for mode in modes if named(mode)]


def runs_code(path):
    return not path.endswith((".md", ".gif", ".png")) and not path.startswith("docs/")


def changed(paths, modes):
    """The modes to run, and the files that name none."""
    picked, shared = set(), []
    for path in filter(runs_code, paths):
        found = modes_of(path, modes)
        picked.update(found)
        if not found:
            shared.append(path)
    if shared and not picked:
        picked = set(modes)
    return [mode for mode in modes if mode in picked], shared


def git(*args):
    return subprocess.check_output(["git", "-C", str(WORKBENCH), *args], text=True).splitlines()


def branch_files():
    """What changed since main: commits, uncommitted changes and new files."""
    base = git("merge-base", "origin/main", "HEAD")[0]
    tracked = git("diff", "--name-only", "--relative", base, "--", ".")
    return sorted({*tracked, *git("ls-files", "--others", "--exclude-standard", "--", ".")})


def main(args):
    match args:
        case ["failed", logs, *modes]:
            picked = failed(Path(logs), modes)
        case ["longest", logs, *modes]:
            picked = longest(Path(logs), modes)
        case ["part", which, *modes]:
            picked = part(which, modes)
        case ["shuffled", seed, *modes]:
            picked = shuffled(seed, modes)
        case ["changed", *modes]:
            picked, shared = changed(branch_files(), modes)
            if shared:
                print("Shared files, which any mode can use:", *shared, sep="\n  ", file=sys.stderr)
        case _:
            sys.exit(__doc__)
    print(*picked, sep="\n")


if __name__ == "__main__":
    main(sys.argv[1:])
