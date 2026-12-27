"""Where the time of the end-to-end modes went, in their last run.

    e2e_times.py <logs> <mode…>

Each part of a mode leaves an empty file in <logs>/<mode>.times when it ends, so
its date is the end of that part. A part that a mode does not have counts in the
next one: a test that opens several editors has only the last one here.
"""
from pathlib import Path
import sys

# In the order they end, with what each one is.
PARTS = {
    "prepared": "copy",      # the copy of the project and its test files
    "found": "launch",       # open.sh, until it knows which import it needs
    "copied": "preview",     # the preview's copy, with its kept import
    "imported": "import",    # Godot's import, when none was kept
    "editor": "editor",      # the editor's own start
    "connected": "godot",    # the start of the preview's Godot
    "shown": "scene",        # the first image and the tree
    "ended": "scenario",     # what the mode does in the editor
    "closed": "close",
    "end": "checks",         # the files, and Godot reading them again
}


def parts(folder):
    """Seconds of each part, and of the whole mode."""
    ends = {file.name: file.stat().st_mtime for file in folder.iterdir()} if folder.is_dir() else {}
    if "start" not in ends or "end" not in ends:
        return None
    spent, last = {}, ends["start"]
    for mark, part in PARTS.items():
        spent[part] = max(0, ends.get(mark, last) - last)
        last = max(last, ends.get(mark, last))
    return {**spent, "total": ends["end"] - ends["start"]}


def table(rows):
    names = [*PARTS.values(), "total"]
    lines = ["mode".ljust(24) + "".join(name.rjust(10) for name in names)]
    whole = {name: sum(row[name] for _, row in rows) for name in names}
    for mode, row in [*sorted(rows, key=lambda row: -row[1]["total"]), ("all", whole)]:
        lines.append(mode.ljust(24) + "".join(f"{row[name]:10.1f}" for name in names))
    return "\n".join(lines)


def main(logs, *modes):
    rows = [(mode, parts(Path(logs) / f"{mode}.times")) for mode in modes]
    print(table([(mode, row) for mode, row in rows if row]))


if __name__ == "__main__":
    main(*sys.argv[1:])
