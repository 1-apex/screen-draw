"""Checks the running app against real Windows. Needs Python 3 with Pillow.

    python tests/desktop_probe.py <path to ScreenDraw.exe> [folder for screenshots]

A patterned test window is put on every screen and the app started on top of it. The mouse pointer is
moved for real, because hovering and dragging depend on it, and put back at the end. Clicks and keys are
messages posted straight to the app's windows, so what happens between a real key press and the app
hearing of it is not covered. The screenshots only cover the test windows. Everything closes by itself
within two and a half minutes. Exits with 1 if a check fails, or with 2 if somebody used the mouse or keyboard
meanwhile, which mixes with the test's own input: leave them alone and run it again.
"""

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
    ("GetCursorPos", wintypes.BOOL, ctypes.POINTER(wintypes.POINT)),
    ("SetCursorPos", wintypes.BOOL, ctypes.c_int, ctypes.c_int),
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

MOVE, DOWN, UP, RIGHT_UP = 0x200, 0x201, 0x202, 0x205
KEY_DOWN, KEY_UP, HOTKEY, DISPLAY_CHANGE = 0x100, 0x101, 0x312, 0x7E
TRAY = 6002  # what the tray-icon library has Windows send for clicks on the icon
CTRL_SHIFT, D, SPACE = 0x0006, 0x44, 0x20
# The ids that the global-hotkey library gives to Ctrl+Shift+D and Ctrl+Shift+Space.
HOTKEY_IDS = {"d": 34078742, "space": 34078782}
NOACTIVATE, TOOLWINDOW = 0x08000000, 0x80
RED, YELLOW, BLUE = (255, 69, 58), (255, 214, 10), (10, 132, 255)
W, H = 760, 800

# The island in logical pixels, laid out as in src/island.rs.
CX, CY, TOP = 300, 212, 180
PRIMARY = ["pen", "highlighter", "shapes", "text", "eraser"]
STYLE = [("red", 26), ("yellow", 26), ("green", 26), ("blue", 26), ("purple", 26), ("white", 26)]
STYLE += [
    ("wheel", 34),
    (None, 12),
    ("small", 24),
    ("medium", 24),
    ("large", 24),
    (None, 12),
    ("opacity", 72),
]
OPTIONS = {
    "pen": [*STYLE, (None, 6), ("fades", 34)],
    "highlighter": [*STYLE, (None, 6), ("fades", 34)],
    "text": STYLE,
    "shapes": [("arrow", 40), ("rect", 40), ("circle", 40), ("line", 40), ("laser", 40)],
    "eraser": [("strokes", 40), ("pixels", 40), (None, 12), ("undo", 40), ("clear", 40), ("pin", 40)],
}
PILL = {name: (CX - 118 + 50 * i, TOP + 31) for i, name in enumerate(PRIMARY)} | {
    "core": (CX + 125, TOP + 31)
}
DISC = {
    name: (CX + 58 * math.sin(math.tau * i / 5), CY - 58 * math.cos(math.tau * i / 5))
    for i, name in enumerate(PRIMARY)
} | {"core": (CX, CY)}


def option(primary, name):
    """Where an option is below the open pill."""
    s = -sum(room for _, room in OPTIONS[primary]) / 2
    for item, room in OPTIONS[primary]:
        if item == name:
            return CX + s + room / 2, TOP + 62 + 8 + 22
        s += room
    raise KeyError(name)


exe = str(Path(sys.argv[1]).resolve())
shots = Path(sys.argv[2]) if len(sys.argv) > 2 else None
failures = []


def check(what, ok, detail=""):
    print("ok  " if ok else "FAIL", what, detail)
    if not ok:
        failures.append(what)


class Backdrop:
    """A test window at the top middle of a screen."""

    def __init__(self, root, screen):
        left, top, right, _ = screen
        self.x, self.y = (left + right - W) // 2, top
        window = tkinter.Toplevel(root)
        window.overrideredirect(True)
        window.geometry(f"{W}x{H}+{self.x}+{self.y}")
        window.attributes("-topmost", True)
        canvas = tkinter.Canvas(window, width=W, height=H, highlightthickness=0, bg="#f4f1ea")
        canvas.pack()
        palette = ["#e4572e", "#17bebb", "#ffc914", "#2e282a", "#76b041", "#5b5fef"]
        for i in range(16):
            canvas.create_oval(i * 50 - 30, -70, i * 50 + 20, 130, fill=palette[i % 6], outline="")
        for i in range(16):
            text = "The quick brown fox jumps over the lazy dog"
            canvas.create_text(150, 160 + i * 42, text=text, anchor="w", font=("Segoe UI", -21))
        root.update()
        self.hwnd = user32.GetAncestor(window.winfo_id(), 2)

    def pixel(self, x, y):
        box = (self.x + x, self.y + y, self.x + x + 1, self.y + y + 1)
        return ImageGrab.grab(box, all_screens=True).getpixel((0, 0))[:3]

    def is_ink(self, x, y, color):
        return all(abs(a - b) <= 10 for a, b in zip(self.pixel(x, y), color, strict=True))

    def shot(self, name):
        if shots:
            shots.mkdir(parents=True, exist_ok=True)
            box = (self.x, self.y, self.x + W, self.y + H)
            ImageGrab.grab(box, all_screens=True).save(shots / f"{name}.png")


def screens():
    """The rectangles of all screens, the primary one first."""
    found = []
    kind = ctypes.WINFUNCTYPE(
        wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.LPARAM
    )

    @kind
    def add(_monitor, _hdc, r, _):
        found.append((r.contents.left, r.contents.top, r.contents.right, r.contents.bottom))
        return True

    user32.EnumDisplayMonitors(None, None, add, 0)
    return sorted(found, key=lambda r: r[:2] != (0, 0))


def windows(title):
    hwnd, found = None, []
    while hwnd := user32.FindWindowExW(None, hwnd, None, title):
        found.append(hwnd)
    return found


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
    if windows("Screen Draw overlay"):
        sys.exit("Screen Draw is already running; quit it first")
    kernel32 = ctypes.WinDLL("kernel32")
    print("waiting until the mouse and keyboard have been idle for 15 seconds", flush=True)
    while kernel32.GetTickCount() - last_real_input() < 15_000:
        time.sleep(0.5)
    own_input = last_real_input()
    original, expected = wintypes.POINT(), None
    user32.GetCursorPos(ctypes.byref(original))
    root = tkinter.Tk()
    root.withdraw()
    drops = [Backdrop(root, screen) for screen in screens()]
    page = drops[0]
    for _ in range(20):
        root.update()
        time.sleep(0.02)
    for drop in drops:
        middle = user32.WindowFromPoint(wintypes.POINT(drop.x + W // 2, drop.y + H // 2))
        if user32.GetAncestor(middle, 2) != drop.hwnd:
            print("not reliable: something covers the test windows, perhaps the lock screen")
            sys.exit(2)
    left = page.x + W // 2  # the middle of the primary screen
    disturbed = False

    def settle(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            root.update()
            time.sleep(0.008)

    def watch():
        """Notice input that is not ours."""
        nonlocal disturbed
        disturbed = disturbed or last_real_input() - own_input > 50

    def mouse(x, y):
        """Move the real pointer to a place on the desktop."""
        nonlocal expected, own_input
        watch()
        now = wintypes.POINT()
        user32.GetCursorPos(ctypes.byref(now))
        if expected and max(abs(now.x - expected[0]), abs(now.y - expected[1])) > 2:
            own_input = 0
        expected = round(x), round(y)
        user32.SetCursorPos(*expected)
        if own_input:
            own_input = kernel32.GetTickCount()  # Windows counts this as input too

    def rect(hwnd):
        r = wintypes.RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(r))
        return r.left, r.top, r.right, r.bottom

    foreground = user32.GetForegroundWindow()
    app = subprocess.Popen([exe, "--exit-after", "150"], stderr=subprocess.PIPE, text=True)
    started = time.monotonic()
    try:
        for _ in range(200):
            settle(0.03)
            if (bar := user32.FindWindowW(None, "Screen Draw toolbar")) and user32.IsWindowVisible(bar):
                break
        overlays = windows("Screen Draw overlay")
        check("every screen is covered", sorted(map(rect, overlays)) == sorted(screens()), str(len(overlays)))
        overlay = {rect(hwnd): hwnd for hwnd in overlays}[screens()[0]]
        mouse(left, page.y + 600)
        settle(3.4)  # it opens for a moment when it starts

        def scale():
            r = rect(bar)
            return (r[2] - r[0]) / 600

        def spot(place):
            r = rect(bar)
            return r[0] + place[0] * scale(), r[1] + place[1] * scale()

        def post(hwnd, message, x, y, down=False):
            """x and y are on the desktop."""
            r = rect(hwnd)
            at = (int(y - r[1]) & 0xFFFF) << 16 | int(x - r[0]) & 0xFFFF
            user32.PostMessageW(hwnd, message, 1 if down else 0, at)

        def hover(place, wait=0.45):
            mouse(*spot(place))
            settle(wait)

        def click(place, wait=0.4):
            x, y = spot(place)
            mouse(x, y)
            settle(0.06)
            post(bar, MOVE, x, y)
            post(bar, DOWN, x, y, True)
            settle(0.05)
            post(bar, UP, x, y)
            settle(wait)

        def choose(primary, name=None, places=PILL):
            """Open the pill, click a tool and one of its options."""
            hover((CX, TOP + 12))
            click(places[primary])
            if name:
                click(option(primary, name))

        def drag(*points, on=page, window=None):
            window = window or overlay
            points = [(on.x + x, on.y + y) for x, y in points]
            mouse(*points[0])
            settle(0.03)
            post(window, MOVE, *points[0])
            post(window, DOWN, *points[0], True)
            for p in points[1:]:
                mouse(*p)
                post(window, MOVE, *p, True)
                settle(0.008)
            # The real pointer sends messages of its own, which may be late.
            settle(0.05)
            post(window, MOVE, *points[-1], True)
            post(window, UP, *points[-1])
            settle(0.15)

        def key(code):
            scan = user32.MapVirtualKeyW(code, 0) << 16
            user32.PostMessageW(overlay, KEY_DOWN, code, scan | 1)
            settle(0.03)  # let Windows make a letter of it first
            user32.PostMessageW(overlay, KEY_UP, code, scan | 0xC0000001)
            settle(0.03)

        def hotkey(index):
            keys = helper_window(app.pid, "global_hotkey_app")
            code = {"d": D, "space": SPACE}[index]
            user32.PostMessageW(keys, HOTKEY, HOTKEY_IDS[index], code << 16 | CTRL_SHIFT)

        def hit(on=page, y=500):
            found = user32.GetAncestor(user32.WindowFromPoint(wintypes.POINT(on.x + 380, on.y + y)), 2)
            if found in overlays:
                return "overlay"
            if found == on.hwnd:
                return "app underneath"
            title = ctypes.create_unicode_buffer(80)
            user32.GetWindowTextW(found, title, 80)
            return f"something else: {title.value!r}"

        # --- the pill ---
        page.shot("01-idle")
        beside = user32.WindowFromPoint(wintypes.POINT(left - 90, page.y + 10))
        check("clicks beside the small pill go to the app", user32.GetAncestor(beside, 2) == page.hwnd)
        hover(PILL["shapes"], 0.6)
        page.shot("02-open")
        mouse(left, page.y + 600)
        settle(1.4)
        beside = user32.WindowFromPoint(wintypes.POINT(left - 90, page.y + 10))
        check("it closes when the mouse leaves", user32.GetAncestor(beside, 2) == page.hwnd)
        seen = [hit()]
        for _ in range(3):
            hover((CX, TOP + 12))
            click(PILL["core"], 0.2)
            seen.append(hit())
        check("the dot switches draw mode", seen == ["app underneath", "overlay"] * 2, str(seen))

        # --- tools --- (draw mode is on)
        choose("pen", "medium")
        page.shot("03-pen-options")
        drag(*[(150 + i * 8, 190 + 30 * math.sin(i / 5)) for i in range(56)])
        settle(0.4)
        check("pen", page.is_ink(150, 190, RED))
        beside = user32.WindowFromPoint(wintypes.POINT(left - 90, page.y + 10))
        check("it gets out of the way of the pen", beside in overlays)
        choose("highlighter", "yellow")
        before = page.pixel(560, 250)
        there = [(x, 250) for x in range(150, 581, 10)]
        drag(*there, *reversed(there))
        wanted = [b + (c - b) * 90 / 255 for b, c in zip(before, YELLOW, strict=True)]
        check("highlighter", page.is_ink(560, 250, wanted), str(page.pixel(560, 250)))
        choose("pen", "blue")
        choose("shapes", "line")
        page.shot("04-shape-options")
        drag((150, 300), (400, 330), (600, 300))
        check("line", page.is_ink(400, 300, BLUE))
        choose("shapes", "arrow")
        drag((150, 350), (600, 350))
        check("arrow", page.is_ink(400, 350, BLUE) and page.is_ink(584, 359, BLUE))
        choose("shapes", "rect")
        drag((150, 390), (330, 480))
        check("rectangle", page.is_ink(150, 440, BLUE) and page.is_ink(300, 480, BLUE))
        choose("shapes", "circle")
        drag((400, 390), (600, 480))
        check("circle", page.is_ink(400, 435, BLUE) and page.is_ink(500, 390, BLUE))

        # --- erasers, undo, clear ---
        choose("eraser", "pixels")
        page.shot("05-eraser-options")
        drag((250, 280), (250, 320))
        gap = not page.is_ink(250, 300, BLUE) and page.is_ink(300, 300, BLUE)
        check("the pixel eraser makes a gap", gap)
        choose("eraser", "strokes")
        drag((300, 335), (300, 365))
        settle(0.25)
        check(
            "the stroke eraser takes the arrow",
            not page.is_ink(400, 350, BLUE) and page.is_ink(300, 300, BLUE),
        )
        post(overlay, RIGHT_UP, page.x + 300, page.y + 600)
        settle(0.2)
        check("a right click undoes it", page.is_ink(400, 350, BLUE))

        # --- text ---
        check("never took focus", user32.GetForegroundWindow() == foreground)
        choose("text", "red")
        drag((150, 540))
        for letter in "HELLO WORLD":
            key(ord(letter))
        settle(0.2)
        page.shot("06-text")
        key(0x1B)
        settle(0.2)
        area = page.x + 150, page.y + 546, page.x + 300, page.y + 570
        letters = ImageGrab.grab(area, all_screens=True).convert("RGB")
        red = sum(count for count, color in letters.getcolors(9999) if color == RED)
        check("typing leaves text", 100 < red < 2400, f"{red} of 3600 pixels")

        # --- laser, fading ink ---
        choose("shapes", "laser")
        points = [(150 + i * 9, 640 + 30 * math.sin(i / 5)) for i in range(45)]
        mouse(page.x + 150, page.y + 640)
        post(overlay, DOWN, page.x + 150, page.y + 640, True)
        for x, y in points:
            mouse(page.x + x, page.y + y)
            post(overlay, MOVE, page.x + x, page.y + y, True)
            settle(0.01)
        page.shot("07-laser")
        post(overlay, UP, page.x + points[-1][0], page.y + points[-1][1])
        choose("pen", "fades")
        drag(*[(150 + i * 11, 720 + 20 * math.sin(i / 4)) for i in range(42)])
        check("fading ink shows", page.is_ink(150, 720, RED), str(page.pixel(150, 720)))
        settle(2.6)
        check("fading ink goes by itself", not page.is_ink(150, 720, RED) and page.is_ink(150, 190, RED))

        # --- the disc ---
        hover((CX, TOP + 12))
        x, y = spot((CX - 143, TOP + 12))
        mouse(x, y)
        settle(0.1)
        post(bar, MOVE, x, y)
        post(bar, DOWN, x, y, True)
        for i in range(30):
            to = x + i * 6, y + i * 17
            mouse(*to)
            post(bar, MOVE, *to, True)
            settle(0.012)
            if i == 9:
                page.shot("08-morphing")
        post(bar, UP, *to)
        settle(0.7)
        cx, cy = spot((CX, CY))
        check("pulling the pill off makes a disc", math.hypot(cx - to[0], cy - to[1]) < 50 * scale())
        hover(DISC["text"])
        click(DISC["highlighter"], 0.7)
        page.shot("09-disc")
        hotkey("space")
        settle(0.9)
        check("the hotkey sends the disc back up", abs(rect(bar)[1] + TOP * scale() - page.y) < 2)

        # --- the other screen ---
        if len(drops) > 1:
            other, there = drops[1], {rect(hwnd): hwnd for hwnd in overlays}[screens()[1]]
            hotkey("d")
            settle(0.3)
            check(
                "the hotkey leaves draw mode",
                hit() == "app underneath" == hit(other),
                hit() + ", " + hit(other),
            )
            mouse(other.x + 380, other.y + 600)
            hotkey("d")
            settle(0.9)
            other.shot("10-other-screen")
            r = rect(bar)
            docked = abs((r[0] + r[2]) / 2 - other.x - W / 2) < 3
            check(
                "it comes to the screen being used",
                docked and hit(other) == "overlay",
                f"at scale {scale():.2f}",
            )
            choose("shapes", "line")
            drag((150, 300), (600, 300), on=other, window=there)
            check("drawing there", other.is_ink(400, 300, RED) and page.is_ink(400, 300, BLUE))
            choose("eraser", "clear")
            settle(0.6)
            check(
                "clear all clears both", not other.is_ink(400, 300, RED) and not page.is_ink(400, 300, BLUE)
            )
            click(option("eraser", "undo"))  # the options are still open
            check("one undo brings both back", other.is_ink(400, 300, RED) and page.is_ink(400, 300, BLUE))

        # --- hide, come back, quit ---
        tray = helper_window(app.pid, "tray_icon_app")
        user32.PostMessageW(tray, TRAY, 0, UP)
        settle(0.8)
        hidden = not user32.IsWindowVisible(bar) and hit() == "app underneath"
        check("clicking the tray icon hides it", hidden and page.is_ink(400, 300, BLUE), hit())
        second = subprocess.run([exe], timeout=10)
        settle(0.8)
        check("a second launch shows it again", second.returncode == 0 and user32.IsWindowVisible(bar))
        placed = rect(bar)
        user32.SendMessageW(overlay, DISPLAY_CHANGE, 32, 0)
        settle(0.5)
        check("a display change message is harmless", rect(bar) == placed)
        wanted = NOACTIVATE | TOOLWINDOW
        styles = [user32.GetWindowLongW(w, -20) & wanted == wanted for w in (*overlays, bar)]
        check("no window can take focus by a click", all(styles))
    finally:
        print(f"took {time.monotonic() - started:.0f} seconds; the app", end=" ")
        print("was still running" if app.poll() is None else f"had ended with code {app.poll()}")
        if app.poll() is None:
            app.terminate()
        watch()
        user32.SetCursorPos(original.x, original.y)
        root.destroy()
    print(app.stderr.read().strip())
    if disturbed:
        print("not reliable: somebody used the mouse or keyboard during the test")
        sys.exit(2)
    sys.exit(1 if failures else 0)


main()
