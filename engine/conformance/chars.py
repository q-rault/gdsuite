"""Write engine/src/gdscript/chars.txt: what Godot's strings know of each character.

    python -B engine/conformance/chars.py GODOT_SOURCE

GODOT_SOURCE is the source of the pinned Godot. Each line is a table. The ranges are
"first-last", or "first" for one character. The cases are "first-last/step:change",
where the change goes from a character to its other case. Every number is hexadecimal.
"""

from pathlib import Path
import re
import sys

OUTPUT = Path(__file__).resolve().parents[1] / "src/gdscript/chars.txt"
RANGES = ["xid_start", "xid_continue", "uppercase_letter", "lowercase_letter"]
CASES = {"to_upper": "caps_table", "to_lower": "reverse_caps_table"}


def table(source, name):
    body = re.search(rf"\b{name}\[\w*\](?:\[2\])? = \{{(.*?)\n\}};", source, re.S)[1]
    return [(int(a, 16), int(b, 16)) for a, b in re.findall(r"\{ (0x\w+), (0x\w+) \}", body)]


def span(first, last):
    return f"{first:x}" if first == last else f"{first:x}-{last:x}"


def changes(pairs):
    """Characters that follow each other and change by the same amount, in one."""
    runs = []
    for char, other in pairs:
        change = other - char
        if runs and runs[-1][3] == change:
            first, last, step, _ = runs[-1]
            if step in (None, char - last) and char - last <= 2:
                runs[-1] = (first, char, char - last, change)
                continue
        runs.append((char, char, None, change))
    return [f"{span(first, last)}/{step or 1}:{change:x}" for first, last, step, change in runs]


def main():
    strings = Path(sys.argv[1]) / "core/string"
    source = (strings / "char_range.cpp").read_text(encoding="utf-8")
    cases = (strings / "ucaps.h").read_text(encoding="utf-8")
    lines = [" ".join([name, *(span(*pair) for pair in table(source, name))]) for name in RANGES]
    lines += [" ".join([name, *changes(table(cases, of))]) for name, of in CASES.items()]
    OUTPUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
