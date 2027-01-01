"""Real messages of Windows for a window on the hidden desktop: clicks, moves, keys, picture.

    hidden_input.py PID list
    hidden_input.py PID down|move|up X Y        in pixels of the window
    hidden_input.py PID click X Y
    hidden_input.py PID key VK [ctrl]
    hidden_input.py PID picture FILE.bmp

They go to that window only, through its message queue: neither the pointer nor the focus of
the user is touched."""
import ctypes
from ctypes import wintypes
import struct
import sys
import time

NAME = "gdsuite-workbench-tests"
user = ctypes.WinDLL("user32", use_last_error=True)
gdi = ctypes.WinDLL("gdi32")
user.OpenDesktopW.restype = wintypes.HANDLE
for function in (user.GetDC, gdi.CreateCompatibleDC, gdi.CreateCompatibleBitmap):
    function.restype = ctypes.c_void_p
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user.GetDC.argtypes = [wintypes.HWND]
user.PrintWindow.argtypes = [wintypes.HWND, ctypes.c_void_p, wintypes.UINT]
gdi.CreateCompatibleDC.argtypes = [ctypes.c_void_p]
gdi.CreateCompatibleBitmap.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
gdi.SelectObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
gdi.GetDIBits.argtypes = [ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT]

desktop = user.OpenDesktopW(NAME, 0, False, 0x10000000)
assert desktop, ctypes.WinError(ctypes.get_last_error())
assert user.SetThreadDesktop(wintypes.HANDLE(desktop)), ctypes.WinError(ctypes.get_last_error())
pid, what, *rest = sys.argv[1:]

windows = []


@ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
def each(window, _):
    owner = wintypes.DWORD()
    user.GetWindowThreadProcessId(window, ctypes.byref(owner))
    if owner.value == int(pid) and user.IsWindowVisible(window):
        rect, title = wintypes.RECT(), ctypes.create_unicode_buffer(200)
        user.GetClientRect(window, ctypes.byref(rect))
        user.GetWindowTextW(window, title, 200)
        windows.append((rect.right * rect.bottom, window, rect.right, rect.bottom, title.value))
    return True


user.EnumDesktopWindows(wintypes.HANDLE(desktop), each, 0)
windows.sort(reverse=True)
if what == "list":
    print(windows)
    sys.exit()
_, window, width, height, _ = windows[0]


def mouse(message, held):
    x, y = (int(float(value)) for value in rest[:2])
    user.PostMessageW(window, message, held, y << 16 | x)
    time.sleep(0.03)


if what in ("down", "click"):
    mouse(0x200, 0)
    mouse(0x201, 1)
if what == "move":
    mouse(0x200, 1)
if what in ("up", "click"):
    mouse(0x202, 0)
if what == "key":
    key = int(rest[0], 0)
    if "ctrl" in rest:
        # The state of the keys belongs to the thread of the window: joined, ours counts too.
        ours, theirs = ctypes.windll.kernel32.GetCurrentThreadId(), user.GetWindowThreadProcessId(window, None)
        user.AttachThreadInput(ours, theirs, True)
        state = (ctypes.c_ubyte * 256)()
        user.GetKeyboardState(state)
        state[0x11] = state[0xA2] = 0x80
        user.SetKeyboardState(state)
        user.PostMessageW(window, 0x100, 0x11, 1)
    user.PostMessageW(window, 0x100, key, 1)
    time.sleep(0.15)
    user.PostMessageW(window, 0x101, key, 0xC0000001)
    if "ctrl" in rest:
        user.PostMessageW(window, 0x101, 0x11, 0xC0000001)
        state[0x11] = state[0xA2] = 0
        user.SetKeyboardState(state)
        user.AttachThreadInput(ours, theirs, False)
if what == "picture":
    screen = user.GetDC(window)
    memory, bitmap = gdi.CreateCompatibleDC(screen), gdi.CreateCompatibleBitmap(screen, width, height)
    gdi.SelectObject(memory, bitmap)
    done = user.PrintWindow(window, memory, 3)
    header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels, info = ctypes.create_string_buffer(width * height * 4), ctypes.create_string_buffer(header, 1100)
    gdi.GetDIBits(memory, bitmap, 0, height, pixels, info, 0)
    with open(rest[0], "wb") as file:
        file.write(b"BM" + struct.pack("<IHHI", 54 + len(pixels), 0, 0, 54) + header + pixels.raw)
    print("printed", bool(done), width, height, "colors", len(set(pixels.raw[i:i + 3] for i in range(0, len(pixels), 4 * 997))))
