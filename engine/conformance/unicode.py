"""Write engine/src/regex/unicode.txt: what Godot's PCRE2 knows of each character.

    python -B engine/conformance/unicode.py GODOT_SOURCE

GODOT_SOURCE is the source of the pinned Godot. Each line starts with its kind:
"name" is a property for `\\p{}`, with its type and its value; "cases", "scripts" and
"flags" are words of the sets that the records point to; "record" is what some characters
have in common; "chars" gives the first character of each run, and its record.
Every number is hexadecimal.
"""

from pathlib import Path
import re
import sys

OUTPUT = Path(__file__).resolve().parents[1] / "src/regex/unicode.txt"
LAST = 0x10FFFF


def body(source, name):
    found = re.search(rf"\b(?:PRIV\()?{name}\)?\[\][^=]*= *\{{(.*?)\n\}};", source, re.S)[1]
    return re.sub(r"/\*.*?\*/", "", found, flags=re.S)


def numbers(source, name):
    # NOTACHAR ends each set of cases.
    items = body(source, name).replace("NOTACHAR", "0xffffffff")
    return [int(n.rstrip("uU"), 0) for n in re.findall(r"-?\b(?:0x[0-9a-fA-F]+|\d+)[uU]?", items)]


def enums(header):
    values = {}
    header = re.sub(r"/\*.*?\*/", "", header, flags=re.S)
    for names in re.findall(r"enum *\{(.*?)\}", header, re.S):
        values |= {name: n for n, name in enumerate(re.findall(r"\w+", names))}
    return values


def main():
    folder = Path(sys.argv[1]) / "thirdparty/pcre2/src"
    read = lambda name: (folder / name).read_text(encoding="utf-8")
    database, tables = read("pcre2_ucd.c"), read("pcre2_ucptables_inc.h")
    # The first definitions are those of a library without Unicode.
    database = database[database.index("unicode_version"):]
    values = enums(read("pcre2_ucp.h"))
    types = {name: int(n) for name, n in re.findall(r"#define (PT_\w+) +(\d+)", read("pcre2_internal.h"))}
    # Each name ends with a zero, but the last one.
    spelled = {
        name: "".join(re.findall(r"STR_(\w|AMPERSAND)\b", text)).replace("AMPERSAND", "&")
        for name, text in re.findall(r"#define (STRING_\w+?)0? ((?:STR_\w+ ?)+)", tables)
    }
    order = re.search(r"utt_names\)\[\] =(.*?);", tables, re.S)[1]
    names = [spelled[name.removesuffix("0")] for name in re.findall(r"STRING_\w+", order)]
    properties = re.findall(r"\{ *(\d+), (PT_\w+), (\w+) \}", body(tables, "utt"))
    lines, offset = [], 0
    for name, (at, kind, value) in zip(names, properties, strict=True):
        assert offset == int(at), name
        offset += len(name) + 1
        lines.append(f"name {name} {types[kind]:x} {int(value) if value.isdigit() else values[value]:x}")
    for kind, name in [("cases", "ucd_caseless_sets"), ("scripts", "ucd_script_sets"), ("flags", "ucd_boolprop_sets")]:
        lines.append(" ".join([kind, *(f"{n:x}" for n in numbers(database, name))]))
    records = numbers(database, "ucd_records")
    records = [tuple(records[at:at + 7]) for at in range(0, len(records), 7)]
    stages = numbers(database, "ucd_stage1"), numbers(database, "ucd_stage2")
    runs = []
    for char in range(LAST + 1):
        record = stages[1][stages[0][char // 128] * 128 + char % 128]
        if not runs or runs[-1][1] != record:
            runs.append((char, record))
    lines += [" ".join(["record", *(f"{n:x}" for n in record)]) for record in records]
    lines.append(" ".join(["chars", *(f"{char:x}:{record:x}" for char, record in runs)]))
    OUTPUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
