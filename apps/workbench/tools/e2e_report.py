"""Tell which end-to-end modes failed, against those known not to pass on a system.

    e2e_report.py <known> <logs> <mode…> [--all <mode…>]

<logs> holds the `<mode>.result` that check.sh e2e writes, in any folder below it: the parts
of a run on several computers are read together. After `--all` comes every mode there is,
when those before are one part. Each line of <known> is `mode: reason`, or
a comment after `#`. Prints Markdown. Fails when a mode that is not listed did not pass, when
one that is listed passes, when a mode has no result, and when the list names no mode.
"""
from pathlib import Path
import re
import sys


def read_known(text):
    known = {}
    for line in text.splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        mode, colon, reason = line.partition(":")
        if not colon or not reason.strip() or mode.strip() in known:
            sys.exit(f"Not `mode: reason`, or listed twice: {line}")
        known[mode.strip()] = reason.strip()
    return known


def read_results(logs):
    """The code and the seconds of each mode, and where its log is."""
    results = {}
    for path in sorted(logs.rglob("*.result")):
        told = re.fullmatch(r"(\S+) exit=(\d+) warn=\d+ (\d+)s", path.read_text().strip())
        if told and told[1] == path.stem:
            results[path.stem] = (int(told[2]), int(told[3]), path.with_suffix(".log"))
    return results


def cause(log):
    """The first line of a log that says what went wrong, and what a panic says after it."""
    lines = log.read_text(errors="replace").splitlines() if log.exists() else []
    for index, line in enumerate(lines):
        if re.search(r"FAIL|panicked|Error|error:|missing ", line):
            return " ".join(lines[index : index + (3 if "panicked" in line else 1)])[:400].replace("`", "'")
    return lines[-1][:400].replace("`", "'") if lines else "no log"


def report(known, results, modes, ours):
    """What to print, and whether all is as it should be. `ours`: every mode there is."""
    passed = [mode for mode in modes if mode in results and results[mode][0] == 0]
    failed = [mode for mode in modes if mode in results and results[mode][0] != 0]
    lines = [f"## End-to-end tests: {len(passed)} of {len(modes)} modes pass", ""]

    def part(title, found, tell):
        if found:
            lines.extend([f"**{title}**", "", *(f"- `{mode}`: {tell(mode)}" for mode in found), ""])
        return bool(found)

    def told(mode):
        code, seconds, log = results[mode]
        return f"{'stopped at its time limit' if code == 124 else f'exit {code}'} after {seconds} s: `{cause(log)}`"

    wrong = [
        part("Failed", [mode for mode in failed if mode not in known], told),
        part("No result: the run stopped before", [mode for mode in modes if mode not in results], lambda _: "not run to its end"),
        part("Listed as not passing, but they pass: take them off the list", [mode for mode in passed if mode in known], known.get),
        part("Listed as not passing, but no such mode", [mode for mode in known if mode not in ours], known.get),
    ]
    part("Known not to pass yet", [mode for mode in failed if mode in known], lambda mode: f"{known[mode]} ({told(mode)})")
    slowest = sorted((mode for mode in modes if mode in results), key=lambda mode: -results[mode][1])[:8]
    lines.append("Longest: " + ", ".join(f"`{mode}` {results[mode][1]} s" for mode in slowest))
    return "\n".join(lines), not any(wrong)


def main(known, logs, modes, ours):
    text, right = report(read_known(Path(known).read_text(encoding="utf-8")), read_results(Path(logs)), modes, ours)
    print(text)
    return 0 if right else 1


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    split = sys.argv.index("--all") if "--all" in sys.argv else len(sys.argv)
    modes = sys.argv[3:split]
    sys.exit(main(sys.argv[1], sys.argv[2], modes, sys.argv[split + 1 :] or modes))
