"""Runs in a child process on the REAL Windows platform plugin (not offscreen) and prints JSON.

It shows the overlay (invisible: fully transparent, or alpha 1 in draw mode), then asks Windows
which window is at a screen point and what extended style the overlay has, in both modes.
It never sends mouse input and never shows the toolbar.
"""

import ctypes
import json
import sys
import time
from ctypes import wintypes

from PySide6.QtWidgets import QApplication

from screen_draw import windows
from screen_draw.overlay import Overlay


def settle(app, seconds=0.25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        app.processEvents()
        time.sleep(0.01)


def main() -> int:
    app = QApplication(sys.argv[:1])
    user32 = ctypes.WinDLL("user32")
    user32.WindowFromPoint.argtypes = [wintypes.POINT]
    user32.WindowFromPoint.restype = wintypes.HWND

    overlay = Overlay()
    overlay.show()
    settle(app)
    hwnd = int(overlay.winId())

    # A point near the middle of the screen, away from the toolbar's default spot at the left edge.
    geo = overlay.geometry()
    point = wintypes.POINT(geo.center().x(), geo.center().y() + 150)

    results = []
    for drawing in (False, True, False, True, False):
        overlay.set_drawing(drawing)
        settle(app)
        style = windows.get_ex_style(hwnd)
        under_cursor = user32.WindowFromPoint(point)
        results.append(
            {
                "drawing": drawing,
                "style_transparent": bool(style & windows.WS_EX_TRANSPARENT),
                "style_layered": bool(style & windows.WS_EX_LAYERED),
                "overlay_is_hit": (under_cursor or 0) == hwnd,
                "visible": overlay.isVisible(),
            }
        )
    overlay.hide()
    print(json.dumps(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
