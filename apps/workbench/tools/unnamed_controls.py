"""The controls that take a click and have no name for the tests: `check.sh
session` cannot press them, and `check.sh layout` does not check them.

unnamed_controls.py          how many, by file
unnamed_controls.py list     each one, as file:line

It reads the source, so it counts places in the code: one place can draw many
controls, such as the rows of a list."""
from collections import Counter
from pathlib import Path
import re
import sys

SOURCE = Path(__file__).resolve().parent.parent / "host/src"
# These are not part of the interface.
SKIPPED = ("verify/", "layout_check/")
CLICK = re.compile(r"\.(on_click|on_mouse_down)\(")
NAME = re.compile(r"\b(\w*point_of|\w+_point|hit_box|hit_point)\(")
PAIRS = {")": "(", "]": "[", "}": "{"}
# Comments, strings and characters: what they hold is not code.
WORDS = re.compile(r'//[^\n]*|r#".*?"#|"(?:\\.|[^"\\])*"|\'(?:\\.[^\']*|[^\'\\])\'', re.S)


def blank(text):
    """The same text, with nothing in its comments and strings."""
    return WORDS.sub(lambda found: re.sub(r"[^\n]", " ", found[0]), text)


def back(text, end):
    """Where the bracket closed just before `end` opens."""
    depth = 0
    for at in range(end - 1, -1, -1):
        if text[at] in PAIRS:
            depth += 1
        elif text[at] in PAIRS.values():
            depth -= 1
            if depth == 0:
                return at
    return 0


def ahead(text, start):
    """After the bracket that opens at `start`."""
    depth = 0
    for at in range(start, len(text)):
        if text[at] in PAIRS.values():
            depth += 1
        elif text[at] in PAIRS:
            depth -= 1
            if depth == 0:
                return at + 1
    return len(text)


def chain(text, at):
    """The calls around the one at `at`: `div().id(…).on_click(…)`."""
    start = at
    while True:
        while start and text[start - 1].isspace():
            start -= 1
        if start and text[start - 1] in PAIRS:
            start = back(text, start)
        elif start and (text[start - 1].isalnum() or text[start - 1] in "_.:!"):
            start -= 1
        else:
            break
        # A word before a space, such as `let`, is another thing.
        if text[start].isalnum() and start and text[start - 1].isspace():
            break
    end = at
    while (call := re.compile(r"\s*\.\w+(::<[^>]*>)?\(").match(text, end)):
        end = ahead(text, call.end() - 1)
    return start, end


def own_calls(text):
    """Without what the children of the control hold."""
    out, at = [], 0
    for call in re.finditer(r"\.(child)\(", text):
        if call.start() < at:
            continue
        end = ahead(text, call.end() - 1)
        out.append(text[at:call.end()])
        inner = text[call.end():end]
        # `.child(self.point_of(…))` names the control itself.
        if re.match(r"\s*(self\.|crate::|workspaces::)*(point_of|\w+_point|hit_box)\(", inner):
            out.append(inner)
        at = end
    return "".join(out) + text[at:]


def named(text, at):
    """Whether the control of the call at `at` has a name, and where it starts."""
    start, end = chain(text, at)
    if NAME.search(own_calls(text[start:end])):
        return start, True
    head = re.match(r"(?:self\.|Self::|self::)?(\w+)", text[start:end])
    if head:
        word = head[1]
        # `.when(enabled, |button| button.on_click(…))`: the control is outside.
        if re.search(rf"\|{word}\|\s*\{{?\s*$", text[:start]):
            outer = start
            while outer and not re.match(r"\.\w+\(", text[outer:outer + 40]):
                outer -= 1
            return named(text, outer)
        # A function or a closure of this file can make the control and name it.
        for made in re.finditer(rf"\b(?:fn {word}\b|let {word} = )", text):
            body = text.index("{", made.start()) if made[0].startswith("fn") else made.end()
            stop = ahead(text, body) if made[0].startswith("fn") else text.index(";\n", body)
            if NAME.search(text[made.start():stop]):
                return start, True
    return start, False


def controls(text):
    """The line of each control that takes a click, and whether it has a name."""
    text = blank(text)
    # The unit tests of a file come last.
    text = text.split("#[cfg(test)]\nmod tests")[0]
    found = {}
    for click in CLICK.finditer(text):
        start, has = named(text, click.start())
        found[start] = (text.count("\n", 0, click.start()) + 1, has)
    return sorted(found.values())


def main():
    unnamed, total = [], 0
    for file in sorted(SOURCE.rglob("*.rs")):
        name = file.relative_to(SOURCE).as_posix()
        if name.startswith(SKIPPED):
            continue
        found = controls(file.read_text())
        total += len(found)
        unnamed += [(name, line) for line, named in found if not named]
    if sys.argv[1:] == ["list"]:
        for name, line in unnamed:
            print(f"host/src/{name}:{line}")
    else:
        for name, count in Counter(name for name, _ in unnamed).most_common():
            print(f"{count:4} {name}")
    print(f"{len(unnamed)} of {total} places that take a click have no name")


if __name__ == "__main__":
    main()
