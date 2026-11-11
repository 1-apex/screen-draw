"""Shared fixtures. Qt runs on the offscreen platform so no test needs a visible desktop."""

import os

# Must be set before the first QApplication is created.
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from screen_draw import windows  # noqa: E402
from screen_draw.overlay import Overlay  # noqa: E402


@pytest.fixture(scope="session")
def qapp():
    app = QApplication.instance() or QApplication([])
    app.setQuitOnLastWindowClosed(False)
    return app


@pytest.fixture
def click_through_calls(monkeypatch):
    """Replace the Win32 call with a recorder.

    The overlay then runs its Windows code path on any OS, and tests can assert which
    click-through state it asked for. This checks the overlay's logic only; whether Windows
    really routes the mouse that way is covered by test_windows_integration.py.
    """
    calls: list[tuple[int, bool]] = []

    def record(hwnd: int, on: bool) -> bool:
        calls.append((hwnd, on))
        return True

    monkeypatch.setattr(windows, "IS_WINDOWS", True)
    monkeypatch.setattr(windows, "set_click_through", record)
    return calls


@pytest.fixture
def overlay(qapp, click_through_calls):
    widget = Overlay()
    yield widget
    widget.deleteLater()
