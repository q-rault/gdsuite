"""Runs a command on a Windows desktop of its own, that no screen shows.

    hidden_desktop.py stay|stop COMMAND…

What the command starts opens its windows there too: the games of the tests cannot
appear in front of the user, nor take the focus. With `stop`, all of it ends with
this process. With `stay`, what the command leaves in the background goes on, as a
session does.
"""
import ctypes
from ctypes import wintypes
import subprocess
import sys

NAME = "gdsuite-workbench-tests"
GENERIC_ALL = 0x10000000
CREATE_SUSPENDED = 0x4
STARTF_USESTDHANDLES = 0x100
HANDLE_FLAG_INHERIT = 1
JOB_LIMITS, KILL_ON_JOB_CLOSE = 9, 0x2000
INFINITE = 0xFFFFFFFF

kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)
for function in (user.CreateDesktopW, kernel.CreateJobObjectW, kernel.GetStdHandle):
    function.restype = wintypes.HANDLE


class Startup(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD), ("reserved", wintypes.LPWSTR), ("desktop", wintypes.LPWSTR), ("title", wintypes.LPWSTR),
        *((name, wintypes.DWORD) for name in ("x", "y", "width", "height", "columns", "rows", "fill", "flags")),
        ("show", wintypes.WORD), ("reserved_size", wintypes.WORD), ("reserved_data", ctypes.c_void_p),
        *((name, wintypes.HANDLE) for name in ("input", "output", "error")),
    ]


class Process(ctypes.Structure):
    _fields_ = [("process", wintypes.HANDLE), ("thread", wintypes.HANDLE), ("id", wintypes.DWORD), ("thread_id", wintypes.DWORD)]


class Limits(ctypes.Structure):
    """JOBOBJECT_EXTENDED_LIMIT_INFORMATION: only its flags are used."""
    _fields_ = [("times", ctypes.c_int64 * 2), ("flags", wintypes.DWORD), ("rest", ctypes.c_size_t * 15)]


def checked(result):
    if not result:
        raise ctypes.WinError(ctypes.get_last_error())
    return result


def main(ending, *command):
    # Kept open: the desktop goes with its last handle or process.
    checked(user.CreateDesktopW(NAME, None, None, 0, GENERIC_ALL, None))
    startup, child = Startup(desktop=NAME, flags=STARTF_USESTDHANDLES), Process()
    startup.cb = ctypes.sizeof(startup)
    for name, number in (("input", -10), ("output", -11), ("error", -12)):
        handle = kernel.GetStdHandle(wintypes.DWORD(number))
        kernel.SetHandleInformation(wintypes.HANDLE(handle), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)
        setattr(startup, name, handle)
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline(command))
    checked(kernel.CreateProcessW(None, line, None, None, True, CREATE_SUSPENDED, None, None, ctypes.byref(startup), ctypes.byref(child)))
    if ending == "stop":
        # Windows closes the job with this process, however it ends.
        job, limits = wintypes.HANDLE(checked(kernel.CreateJobObjectW(None, None))), Limits(flags=KILL_ON_JOB_CLOSE)
        checked(kernel.SetInformationJobObject(job, JOB_LIMITS, ctypes.byref(limits), ctypes.sizeof(limits)))
        checked(kernel.AssignProcessToJobObject(job, child.process))
    kernel.ResumeThread(child.thread)
    kernel.WaitForSingleObject(child.process, wintypes.DWORD(INFINITE))
    code = wintypes.DWORD()
    checked(kernel.GetExitCodeProcess(child.process, ctypes.byref(code)))
    return code.value


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
