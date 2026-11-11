"""System tray icon and menu."""

from __future__ import annotations

import logging

from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from screen_draw import APP_NAME, windows
from screen_draw.icons import app_icon
from screen_draw.overlay import Overlay
from screen_draw.toolbar import Toolbar

log = logging.getLogger(__name__)


class Tray(QSystemTrayIcon):
    """Tray icon: left-click shows/hides the toolbar, right-click opens the menu."""

    def __init__(self, overlay: Overlay, toolbar: Toolbar) -> None:
        super().__init__(app_icon())
        self.toolbar = toolbar
        self.setToolTip(APP_NAME)

        self.menu = QMenu()
        self.show_action = self.menu.addAction("Show toolbar", toolbar.toggle_visible)
        self.draw_action = self.menu.addAction("Draw mode")
        self.draw_action.setCheckable(True)
        self.draw_action.toggled.connect(self._set_drawing)
        overlay.drawing_changed.connect(self._on_drawing_changed)
        self.menu.addAction("Clear all", overlay.clear)
        self.menu.addSeparator()
        self.startup_action = None
        if windows.IS_WINDOWS:
            self.startup_action = self.menu.addAction("Start with Windows")
            self.startup_action.setCheckable(True)
            self.startup_action.setChecked(windows.startup_enabled())
            self.startup_action.toggled.connect(self._set_startup)
            self.menu.addSeparator()
        self.menu.addAction("Quit", QApplication.quit)
        self.menu.aboutToShow.connect(self._sync_labels)
        self.setContextMenu(self.menu)

        self.activated.connect(self._on_activated)

    def _set_drawing(self, enabled: bool) -> None:
        if enabled:
            self.toolbar.show_toolbar()  # drawing needs the toolbar to get back out
        self.toolbar.overlay.set_drawing(enabled)

    def _set_startup(self, enabled: bool) -> None:
        try:
            windows.set_startup(enabled)
        except OSError:
            log.exception("Could not %s the startup entry", "add" if enabled else "remove")
            # Show the real state again instead of a checkbox that lies.
            self.startup_action.blockSignals(True)
            self.startup_action.setChecked(windows.startup_enabled())
            self.startup_action.blockSignals(False)

    def _on_drawing_changed(self, enabled: bool) -> None:
        self.draw_action.blockSignals(True)
        self.draw_action.setChecked(enabled)
        self.draw_action.blockSignals(False)

    def _sync_labels(self) -> None:
        self.show_action.setText("Hide toolbar" if self.toolbar.isVisible() else "Show toolbar")

    def _on_activated(self, reason) -> None:
        if reason == QSystemTrayIcon.Trigger:
            self.toolbar.toggle_visible()
