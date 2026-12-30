"""Checks the running app against real Windows. Needs Python 3 with Pillow.

    python tests/desktop_probe.py <path to ScreenDraw.exe> [folder for screenshots]

A patterned test window is put on the screen and the app started on top of it. Mouse messages are
posted straight to the app's windows, so the real mouse pointer is never moved, and no keys are
sent (so what happens between a real key press and the app hearing of it is not covered). The
screenshots only cover the test window. Everything closes by itself within 40 seconds.
Exits with 1 if a check fails, or with 2 if the real mouse or keyboard was used
meanwhile, which mixes with the test's own input: leave them alone and run it again.
"""

import contextlib
import ctypes
import math
import subprocess
import sys
import time
import tkinter
from ctypes import wintypes
from pathlib import Path

from PIL import ImageGrab

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # physical pixels, like the app
for name, result, *arguments in [
    ("WindowFromPoint", wintypes.HWND, wintypes.POINT),
    ("GetAncestor", wintypes.HWND, wintypes.HWND, wintypes.UINT),
    ("PostMessageW", wintypes.BOOL, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM),
    ("SendMessageW", ctypes.c_ssize_t, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM),
    ("GetForegroundWindow", wintypes.HWND),
    ("FindWindowW", wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR),
    ("FindWindowExW", wintypes.HWND, wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR),
    ("GetWindowThreadProcessId", wintypes.DWORD, wintypes.HWND, ctypes.POINTER(wintypes.DWORD)),
    ("RegisterHotKey", wintypes.BOOL, wintypes.HWND, ctypes.c_int, wintypes.UINT, wintypes.UINT),
    ("GetLastInputInfo", wintypes.BOOL, ctypes.c_void_p),
    ("GetWindowRect", wintypes.BOOL, wintypes.HWND, ctypes.POINTER(wintypes.RECT)),
    ("GetWindowLongW", wintypes.LONG, wintypes.HWND, ctypes.c_int),
    ("IsWindowVisible", wintypes.BOOL, wintypes.HWND),
]:
    function = getattr(user32, name)
    function.restype, function.argtypes = result, arguments

MOVE, DOWN, UP, HOTKEY, DISPLAY_CHANGE = 0x200, 0x201, 0x202, 0x312, 0x7E
TRAY = 6002  # what the tray-icon library has Windows send for clicks on the icon
CTRL_ALT, D = 0x0003, 0x44
NOACTIVATE, TOOLWINDOW = 0x08000000, 0x80
RED, YELLOW, BLUE = (255, 69, 58), (255, 214, 10), (10, 132, 255)
W, H = 760, 860
LOGICAL_WIDTH = 54

# Centers of the toolbar's items, laid out as in src/toolbar.rs.
ITEMS = {}
y = 22
for group, height in [
    (["toggle"], 38),
    (["pen", "fading", "highlighter", "line", "arrow", "rect", "ellipse", "eraser"], 31),
    (["red", "yellow", "green", "blue", "purple", "white", "black"], 26),
    (["small", "medium", "large"], 27),
    (["undo", "clear", "hide", "quit"], 30),
]:
    for item in group:
        ITEMS[item] = y + height / 2
        y += height
    y += 9

exe = str(Path(sys.argv[1]).resolve())
shots = Path(sys.argv[2]) if len(sys.argv) > 2 else None
failures = []


def check(what, ok, detail=""):
    print("ok  " if ok else "FAIL", what, detail)
    if not ok:
        failures.append(what)


def backdrop():
    root = tkinter.Tk()
    root.overrideredirect(True)
    top = (root.winfo_screenheight() - H) // 2
    root.geometry(f"{W}x{H}+0+{top}")
    root.attributes("-topmost", True)
    canvas = tkinter.Canvas(root, width=W, height=H, highlightthickness=0, bg="#f4f1ea")
    canvas.pack()
    palette = ["#e4572e", "#17bebb", "#ffc914", "#2e282a", "#76b041", "#5b5fef"]
    for i in range(15):
        canvas.create_oval(-60, i * 60 - 20, 90, i * 60 + 35, fill=palette[i % 6], outline="")
    for i in range(20):
        text = "The quick brown fox jumps over the lazy dog"
        canvas.create_text(150, 30 + i * 42, text=text, anchor="w", font=("Segoe UI", 16))
    root.update()
    return root, top


def last_real_input():
    info = (wintypes.DWORD * 2)(8, 0)
    user32.GetLastInputInfo(info)
    return info[1]


def helper_window(process_id, class_name):
    """A hidden window of the app itself; other apps use the same libraries and class names."""
    hwnd = None
    while hwnd := user32.FindWindowExW(None, hwnd, class_name, None):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == process_id:
            return hwnd
    return None


def main():
    if user32.FindWindowW(None, "Screen Draw overlay"):
        sys.exit("Screen Draw is already running; quit it first")
    kernel32 = ctypes.WinDLL("kernel32")
    print("waiting until the mouse and keyboard have been idle for 15 seconds", flush=True)
    while kernel32.GetTickCount() - last_real_input() < 15_000:
        time.sleep(0.5)
    last_input = last_real_input()
    root, top = backdrop()
    under = user32.GetAncestor(root.winfo_id(), 2)

    def settle(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            root.update()
            time.sleep(0.01)

    def shot(name):
        if shots:
            shots.mkdir(parents=True, exist_ok=True)
            ImageGrab.grab((0, top, W, top + H)).save(shots / f"{name}.png")

    foreground = user32.GetForegroundWindow()
    app = subprocess.Popen([exe, "--exit-after", "38"], stderr=subprocess.PIPE, text=True)
    try:
        overlay = bar = None
        for _ in range(200):
            settle(0.03)
            overlay = user32.FindWindowW(None, "Screen Draw overlay")
            bar = user32.FindWindowW(None, "Screen Draw toolbar")
            if overlay and bar:
                break
        settle(2.2)

        def rect(hwnd):
            r = wintypes.RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(r))
            return r.left, r.top, r.right, r.bottom

        left, bar_top, right, bottom = rect(bar)
        scale = (right - left) / LOGICAL_WIDTH
        screen_height = root.winfo_screenheight()
        check("toolbar fits the screen", bar_top >= 0 and bottom <= screen_height, f"at scale {scale:.2f}")

        def post(hwnd, message, x, y, down=False):
            user32.PostMessageW(hwnd, message, 1 if down else 0, (int(y) << 16) | (int(x) & 0xFFFF))

        def click(item, wait=0.45):
            x, y = 27 * scale, ITEMS[item] * scale
            post(bar, MOVE, x, y)
            post(bar, DOWN, x, y, True)
            settle(0.05)
            post(bar, MOVE, x, y, True)
            post(bar, UP, x, y)
            settle(wait)

        def drag(*points):
            points = [(x, y + top) for x, y in points]
            post(overlay, MOVE, *points[0])
            post(overlay, DOWN, *points[0], True)
            for p in points[1:]:
                post(overlay, MOVE, *p, True)
                settle(0.01)
            post(overlay, UP, *points[-1])
            settle(0.15)

        def hit():
            found = user32.GetAncestor(user32.WindowFromPoint(wintypes.POINT(450, top + 350)), 2)
            if found in (overlay, under):
                return "overlay" if found == overlay else "app underneath"
            title = ctypes.create_unicode_buffer(80)
            user32.GetWindowTextW(found, title, 80)
            return f"something else: {title.value!r}"

        def pixel(x, y):
            box = (x, y + top, x + 1, y + top + 1)
            return ImageGrab.grab(box).getpixel((0, 0))[:3]

        def is_ink(x, y, color):
            return all(abs(a - b) <= 8 for a, b in zip(pixel(x, y), color, strict=True))

        def styles_ok():
            wanted = NOACTIVATE | TOOLWINDOW
            return all(user32.GetWindowLongW(w, -20) & wanted == wanted for w in (overlay, bar))

        # --- modes ---
        seen = [hit()]
        for _ in range(3):
            click("toggle")
            seen.append(hit())
        check("clicks go to the right window", seen == ["app underneath", "overlay"] * 2, str(seen))

        # --- tools --- (the toggle left draw mode on)
        drag(*[(200 + i * 8, 100 + 40 * math.sin(i / 5)) for i in range(56)])
        check("pen", is_ink(200, 100, RED))
        click("highlighter")
        click("yellow")
        before = pixel(640, 198)
        there = [(x, 198) for x in range(180, 661, 10)]
        drag(*there, *reversed(there))
        one = pixel(640, 198)
        expected = [b + (c - b) * 90 / 255 for b, c in zip(before, YELLOW, strict=True)]
        ok = all(abs(a - b) <= 8 for a, b in zip(one, expected, strict=True))
        check("highlighter is see-through, also where it overlaps", ok, str(one))
        click("blue")
        click("line")
        drag((180, 260), (400, 300), (640, 260))
        check("line", is_ink(400, 260, BLUE))
        click("arrow")
        drag((180, 330), (640, 330))
        check("arrow", is_ink(400, 330, BLUE) and is_ink(624, 339, BLUE))
        click("rect")
        drag((180, 380), (360, 500))
        check("rectangle", is_ink(180, 440, BLUE) and is_ink(300, 500, BLUE) and not is_ink(270, 422, BLUE))
        click("ellipse")
        click("large")
        drag((440, 380), (640, 500))
        check("ellipse", is_ink(440, 440, BLUE) and is_ink(540, 380, BLUE))
        shot("1-tools")

        # --- eraser, undo, clear ---
        click("eraser")
        drag((300, 240), (300, 290))
        settle(0.25)
        check("eraser removes only what it touches", not is_ink(400, 260, BLUE) and is_ink(400, 330, BLUE))
        click("undo")
        check("undo brings it back", is_ink(400, 260, BLUE))
        click("clear", wait=0.2)
        shot("2-clearing")
        settle(0.7)
        check("clear", not is_ink(200, 100, RED) and not is_ink(400, 330, BLUE))
        click("undo")
        check("undo after clear", is_ink(200, 100, RED) and is_ink(400, 330, BLUE))

        # --- fading ink ---
        click("fading")
        click("red")
        drag(*[(190 + i * 11, 600 + 50 * math.sin(i / 4)) for i in range(42)])
        check("fading ink shows", is_ink(190, 600, RED), str(pixel(190, 600)))
        settle(1.75)
        shot("3-fading")
        settle(1.3)
        check("fading ink goes by itself", not is_ink(190, 600, RED) and is_ink(200, 100, RED))

        # --- hide, and come back when launched again ---
        click("hide", wait=0.9)
        check("hide", not user32.IsWindowVisible(bar) and hit() == "app underneath", hit())
        check("drawings stay when hidden", is_ink(200, 100, RED))
        second = subprocess.run([exe], timeout=10)
        settle(1.2)
        check(
            "a second launch exits and shows the toolbar",
            second.returncode == 0 and user32.IsWindowVisible(bar),
        )
        check("toolbar is still usable", hit() == "app underneath" and styles_ok(), hit())
        click("toggle")
        check("and draw mode works again", hit() == "overlay", hit())

        # --- the hotkey and the tray icon ---
        taken = not user32.RegisterHotKey(None, 1, CTRL_ALT, D)
        check("Ctrl+Alt+D is registered", taken)
        keys = helper_window(app.pid, "global_hotkey_app")
        tray = helper_window(app.pid, "tray_icon_app")
        user32.PostMessageW(keys, HOTKEY, 0, D << 16 | CTRL_ALT)
        settle(0.4)
        check("the hotkey leaves draw mode", hit() == "app underneath", hit())
        user32.PostMessageW(tray, TRAY, 0, UP)
        settle(0.9)
        check("clicking the tray icon hides the toolbar", not user32.IsWindowVisible(bar))
        user32.PostMessageW(keys, HOTKEY, 0, D << 16 | CTRL_ALT)
        settle(1.0)
        check("the hotkey starts drawing and shows it", user32.IsWindowVisible(bar) and hit() == "overlay")

        # --- a resolution change message --- (nothing changed, so nothing may move)
        placed = rect(overlay), rect(bar)
        user32.SendMessageW(overlay, DISPLAY_CHANGE, 32, 0)
        settle(0.4)
        check(
            "a display change message is harmless",
            (rect(overlay), rect(bar)) == placed and hit() == "overlay",
        )

        check("never took focus", user32.GetForegroundWindow() == foreground)
        click("quit", wait=0.1)
        with contextlib.suppress(subprocess.TimeoutExpired):
            app.wait(5)
        check("quit", app.poll() == 0, f"exit code {app.poll()}")
    finally:
        if app.poll() is None:
            app.kill()
        root.destroy()
    print(app.stderr.read().strip())
    if last_real_input() != last_input:
        print("not reliable: the real mouse or keyboard was used during the test")
        sys.exit(2)
    sys.exit(1 if failures else 0)


main()
