"""Everything that talks to Windows directly: window styles, the startup entry, the app identity.

The module imports cleanly on any OS so the rest of the package (and its tests) can load it; the
functions that need Win32 only work when `IS_WINDOWS` is true.
"""

from __future__ import annotations

import contextlib
import ctypes
import logging
import os
import sys
from ctypes import wintypes

from screen_draw import APP_NAME

IS_WINDOWS = sys.platform == "win32"

if IS_WINDOWS:
    import winreg

log = logging.getLogger(__name__)

APP_ID = "1apex.ScreenDraw"  # AppUserModelID: groups the app's taskbar / tray identity
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"

# Extended window styles used to make the overlay click-through.
GWL_EXSTYLE = -20
WS_EX_LAYERED = 0x00080000
WS_EX_TRANSPARENT = 0x00000020

_user32 = None


def _get_user32():
    """user32 with explicit signatures, so handles and styles are marshalled correctly."""
    global _user32
    if _user32 is None:
        user32 = ctypes.WinDLL("user32", use_last_error=True)
        user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
        user32.GetWindowLongW.restype = ctypes.c_long
        user32.SetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_long]
        user32.SetWindowLongW.restype = ctypes.c_long
        _user32 = user32
    return _user32


def get_ex_style(hwnd: int) -> int | None:
    """The window's extended style bits, or None if the call failed."""
    user32 = _get_user32()
    ctypes.set_last_error(0)
    style = user32.GetWindowLongW(hwnd, GWL_EXSTYLE)
    if style == 0 and ctypes.get_last_error() != 0:
        return None
    return style & 0xFFFFFFFF


def click_through_style(style: int, on: bool) -> int:
    """The extended style with click-through switched on or off. Pure bit logic, no Win32."""
    style |= WS_EX_LAYERED
    return style | WS_EX_TRANSPARENT if on else style & ~WS_EX_TRANSPARENT


def set_click_through(hwnd: int, on: bool) -> bool:
    """Make the window ignore the mouse (`on`) or catch it again.

    Returns True only if the style was applied and reads back as requested, so callers
    do not report click-through while the window still blocks input.
    """
    user32 = _get_user32()
    current = get_ex_style(hwnd)
    if current is None:
        log.warning("GetWindowLongW failed for hwnd %s (error %s)", hwnd, ctypes.get_last_error())
        return False
    wanted = click_through_style(current, on)
    ctypes.set_last_error(0)
    user32.SetWindowLongW(hwnd, GWL_EXSTYLE, ctypes.c_long(wanted).value)
    applied = get_ex_style(hwnd)
    ok = applied is not None and bool(applied & WS_EX_TRANSPARENT) == on
    if not ok:
        log.warning("Could not set click-through=%s on hwnd %s (error %s)", on, hwnd, ctypes.get_last_error())
    return ok


def set_app_id() -> None:
    """Give the process its own taskbar identity instead of python.exe's."""
    if IS_WINDOWS:
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID(APP_ID)


# --- "Start with Windows" ---------------------------------------------------


def launch_command() -> str:
    """Command line that starts this app, for the 'Start with Windows' entry."""
    if getattr(sys, "frozen", False):  # packaged ScreenDraw.exe
        return f'"{sys.executable}"'
    pythonw = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
    entry = os.path.join(os.path.dirname(os.path.abspath(__file__)), "__main__.py")
    return f'"{pythonw}" "{entry}"'


def startup_enabled() -> bool:
    if not IS_WINDOWS:
        return False
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as key:
            winreg.QueryValueEx(key, APP_NAME)
            return True
    except OSError:
        return False


def set_startup(enabled: bool) -> None:
    """Add or remove the per-user startup entry. Raises OSError if the registry refuses."""
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_SET_VALUE) as key:
        if enabled:
            winreg.SetValueEx(key, APP_NAME, 0, winreg.REG_SZ, launch_command())
        else:
            with contextlib.suppress(FileNotFoundError):
                winreg.DeleteValue(key, APP_NAME)
