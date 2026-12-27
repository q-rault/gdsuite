"""Python writes `\\n` as on the other systems: the tests compare whole files."""
import builtins
import io
import sys

_open = io.open


def _plain(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, *rest, **more):
    if newline is None and "b" not in mode and any(letter in mode for letter in "wax+"):
        newline = "\n"
    return _open(file, mode, buffering, encoding, errors, newline, *rest, **more)


io.open = builtins.open = _plain
for _stream in (sys.stdout, sys.stderr):
    if _stream is not None:
        _stream.reconfigure(newline="\n")
