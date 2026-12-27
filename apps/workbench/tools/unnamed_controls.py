"""The controls that take a click and have no name for the tests: `check.sh
session` cannot press them, and `check.sh layout` does not check them.

unnamed_controls.py          how many, by file
unnamed_controls.py list     each one, as file:line
unnamed_controls.py check    fails on those that tests/unnamed-controls.txt does not
                             excuse, and on an excuse that no longer serves

It reads the source, so it counts places in the code: one place can draw many
controls, such as the rows of a list. A handler that only keeps the click from what
is behind, such as the shade around a dialog, is no control."""
from collections import Counter
from functools import cache
from pathlib import Path
import re
import sys

SOURCE = Path(__file__).resolve().parent.parent / "host/src"
# These are not part of the interface.
SKIPPED = ("verify/", "layout_check/")
KNOWN = Path(__file__).resolve().parent.parent / "tests/unnamed-controls.txt"
CLICK = re.compile(r"\.(on_click|on_mouse_down)\(")
# The editor's helpers for named probes.
GIVES = r"(?:point_of|mark_point|property_point|verify_point|debug_point|tab_point|ramp_point|banner_point|test_point)"
NAME = re.compile(rf"\b{GIVES}\(")
# The start of what names the control itself, in a `child` or `children`.
DIRECT = re.compile(rf"\s*(?:[\w.]+\.|(?:\w+::)+)?{GIVES}\(")
BOX = re.compile(r"\s*(?:(?:\w+::)+)?hit_box\(")
ONLY_STOPS = re.compile(r"\|[^|]*\|\s*\{?\s*cx\.stop_propagation\(\);?\s*\}?\s*\)")
METHOD = re.compile(r"\s*\.\w+\s*\(")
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
    while (call := METHOD.match(text, end)):
        end = ahead(text, call.end() - 1)
    return start, end


def own_calls(text):
    """Without what the children of the control hold, nor what its clicks do."""
    out, at = [], 0
    for call in re.finditer(r"\.(child|children|on_\w+|capture_\w+)\s*\(", text):
        if call.start() < at:
            continue
        end = ahead(text, call.end() - 1)
        inner = text[call.end():end]
        # `.child(self.point_of(…))` names the control itself, but `.children(rows.map(…))` its rows.
        mapped_name = re.match(rf"\s*\w+(?:\.\w+)*\.map\(\|[^|]+\|\s*{GIVES}\(", inner)
        nested_child = re.search(r"\.child(?:ren)?\s*\(", inner)
        kept = DIRECT.match(inner) or BOX.match(inner) or call[1] == "children" and (
            mapped_name or ".map(" not in inner and not nested_child
        )
        out.append(text[at:end] if kept else text[at:call.end()] + ")")
        at = end
    return "".join(out) + text[at:]


def has_name(calls):
    return bool(NAME.search(calls) or re.search(r"\bhit_box\(.*?\.(?:test\.mark|points\.insert)\(", calls, re.S))


def statement(text, start):
    """The `let` at `start`, to its end."""
    at = start
    while at < len(text) and text[at] != ";":
        at = ahead(text, at) if text[at] in PAIRS.values() else at + 1
    return text[start:at]


def made_by(text, word, before):
    """What the last `let word = …` before this place says, in the same function."""
    top = max((found.start() for found in re.finditer(r"\bfn \w+", text[:before])), default=0)
    lets = list(re.finditer(rf"\blet (?:mut )?{word}\b[^=;]*=", text[top:before]))
    return (top + lets[-1].start(), statement(text, top + lets[-1].start())) if lets else None


@cache
def functions_of(text):
    """The functions of this text, and whether each names what it returns."""
    found = {}
    for made in re.finditer(r"\bfn (\w+)\b", text):
        body = re.compile(r"[{;]").search(text, made.end())
        if body and body[0] == "{":
            calls = own_calls(text[made.start():ahead(text, body.start())])
            found[made[1]] = found.get(made[1], True) and has_name(calls)
    return found


def names(text, start, calls, others, depth=0):
    """Whether these calls, at `start`, name the control that they make."""
    calls = own_calls(calls)
    if has_name(calls):
        return True
    if depth > 3:
        return False
    # The name, or the control itself, can come from a variable or a closure.
    head = re.match(r"\s*(?:let (?:mut )?\w+[^=]*=\s*)?(self\.|Self::|self::)?(\w+)\b(?!::|!)", calls)
    words = [found[1] for found in re.finditer(r"\.children\((\w+)\b[^:.]", calls)]
    if head and not head[1]:
        words.append(head[2])
    for word in words:
        made = made_by(text, word, start)
        if made and names(text, *made, others, depth + 1):
            return True
    # So can a function: any of this file, a method of any file.
    return bool(head) and (functions_of(text).get(head[2], False) or bool(head[1]) and others.get(head[2], False))


def named(text, at, others):
    """Whether the control of the call at `at` has a name, and where it starts."""
    start, end = chain(text, at)
    if names(text, start, text[start:end], others):
        return start, True
    word = re.match(r"\w+", text[start:end])
    # `.when(enabled, |button| button.on_click(…))`: the control is outside.
    if word and re.search(rf"\|{word[0]}(?:, [^|]*)?\|\s*(?:\{{[^{{}}]*)?$", text[:start]):
        outer = opened(text, start)
        while outer and text[outer] != "(":
            outer = opened(text, outer)
        call = re.search(r"\.\w+$", text[:outer])
        if call:
            return named(text, call.start(), others)
    # `div().children(self.point_of(…)).child(button.on_click(…))`: a box of the same size.
    outer = opened(text, start)
    if text[:outer].endswith(".child"):
        child_end = ahead(text, outer) - 1
        only_child = not text[outer + 1:start].strip() and not text[end:child_end].strip(" \n,")
        first, last = chain(text, outer - len(".child"))
        around = own_calls(text[first:last])
        if only_child and around.count(".child(") == 1 and has_name(around):
            return start, True
    return start, False


def opened(text, at):
    """The bracket around this place."""
    depth = 0
    for at in range(at - 1, -1, -1):
        if text[at] in PAIRS:
            depth += 1
        elif text[at] in PAIRS.values():
            if depth == 0:
                return at
            depth -= 1
    return 0


def code(text):
    # The unit tests of a file come last.
    text = blank(text).split("#[cfg(test)]\nmod tests")[0]
    return re.sub(r"::<[\w: ,]+>", lambda found: " " * len(found[0]), text)


def controls(text, others=None):
    """The line of each control that takes a click, and whether it has a name.
    `others` tells which methods of the other files name what they return."""
    text = code(text)
    others = {} if others is None else others
    found = {}
    for click in CLICK.finditer(text):
        handler = text[click.end():ahead(text, click.end() - 1)]
        if ONLY_STOPS.search(handler) and handler.count(";") <= 1 and "listener" not in handler:
            continue
        start, has = named(text, click.start(), others)
        found[start] = (text.count("\n", 0, click.start()) + 1, has)
    return sorted(found.values())


def unnamed_controls(source):
    unnamed, total = [], 0
    files = {file.relative_to(source).as_posix(): file.read_text() for file in sorted(source.rglob("*.rs"))}
    files = {name: text for name, text in files.items() if not name.startswith(SKIPPED)}
    others = {}
    for text in files.values():
        for name, names_it in functions_of(code(text)).items():
            others[name] = others.get(name, True) and names_it
    for name, text in files.items():
        found = controls(text, others)
        total += len(found)
        unnamed += [f"host/src/{name}:{line}" for line, named in found if not named]
    return unnamed, total


def check(unnamed, exceptions):
    remaining = set(exceptions)
    failures = []
    for location in unnamed:
        if location in remaining:
            remaining.remove(location)
        else:
            failures.append(f"{location}: clickable control has no test name")
    failures.extend(f"{location}: remove the unused exception" for location in sorted(remaining))
    return failures


def main():
    unnamed, total = unnamed_controls(SOURCE)
    if sys.argv[1:] == ["check"]:
        exceptions = {}
        for line in KNOWN.read_text().splitlines():
            if line.strip() and not line.startswith("#"):
                location, reason = line.split(maxsplit=1)
                if location in exceptions:
                    sys.exit(f"{location}: duplicate unnamed control exception")
                exceptions[location] = reason
        failures = check(unnamed, exceptions)
        for failure in failures:
            print(failure, file=sys.stderr)
        return int(bool(failures))
    if sys.argv[1:] == ["list"]:
        for location in unnamed:
            print(location)
    else:
        for name, count in Counter(location.rsplit(":", 1)[0].removeprefix("host/src/") for location in unnamed).most_common():
            print(f"{count:4} {name}")
    print(f"{len(unnamed)} of {total} places that take a click have no name")
    return 0


if __name__ == "__main__":
    sys.exit(main())
