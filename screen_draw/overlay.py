"""The full-screen transparent window that shows the drawings and receives the mouse."""

from __future__ import annotations

import contextlib
import logging

from PySide6.QtCore import QPointF, Qt, Signal
from PySide6.QtGui import QColor, QCursor, QGuiApplication, QPainter, QPen, QPixmap, QScreen
from PySide6.QtWidgets import QWidget

from screen_draw import windows
from screen_draw.drawing import Document
from screen_draw.drawing.tools import (
    COLORS,
    ERASER,
    ERASER_RADIUS,
    FREEHAND,
    HIGHLIGHTER,
    HIGHLIGHTER_SCALE,
    PEN,
    WIDTHS,
)

log = logging.getLogger(__name__)


class Overlay(QWidget):
    """Transparent canvas covering the primary monitor.

    Two modes, switched with `set_drawing`:

    * drawing: the window catches the mouse (an alpha-1 fill makes the whole surface
      hit-testable) and mouse events create or erase strokes.
    * click-through: the window ignores the mouse, so clicks reach the apps underneath,
      while the strokes stay painted.
    """

    drawing_changed = Signal(bool)

    def __init__(self) -> None:
        super().__init__(
            None,
            Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.WindowDoesNotAcceptFocus,
        )
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)

        self.doc = Document()
        self.drawing = False
        self.tool = PEN
        self.color = QColor(COLORS[0])
        self.pen_width = WIDTHS["M"]
        self._tracked_screen: QScreen | None = None

        self.fit_to_screen()
        self._track_primary_screen()
        self._update_cursor()

    # --- screen geometry --------------------------------------------------

    def fit_to_screen(self) -> None:
        """Cover the primary screen exactly."""
        screen = QGuiApplication.primaryScreen()
        if screen is not None:
            self.setGeometry(screen.geometry())

    def _track_primary_screen(self) -> None:
        """Re-fit when the primary screen's size changes or a different screen becomes primary."""
        QGuiApplication.instance().primaryScreenChanged.connect(self._on_primary_screen_changed)
        self._on_primary_screen_changed(QGuiApplication.primaryScreen())

    def _on_primary_screen_changed(self, screen: QScreen | None) -> None:
        if self._tracked_screen is not None:
            with contextlib.suppress(RuntimeError, TypeError):  # the old screen may already be gone
                self._tracked_screen.geometryChanged.disconnect(self.fit_to_screen)
        self._tracked_screen = screen
        if screen is not None:
            screen.geometryChanged.connect(self.fit_to_screen)
        self.fit_to_screen()

    # --- mode -------------------------------------------------------------

    def set_drawing(self, enabled: bool) -> None:
        if enabled == self.drawing:
            return
        self.drawing = enabled
        self.doc.cancel()
        self._apply_click_through(not enabled)
        self.update()
        self.drawing_changed.emit(enabled)

    def set_tool(self, tool: str) -> None:
        self.tool = tool
        self._update_cursor()

    def set_color(self, color: QColor) -> None:
        self.color = QColor(color)
        self._update_cursor()

    def set_width(self, width: float) -> None:
        self.pen_width = width
        self._update_cursor()

    def _update_cursor(self) -> None:
        """Show a ring the size of the brush, or a crosshair for shapes."""
        if self.tool not in FREEHAND + (ERASER,):
            self.setCursor(Qt.CrossCursor)
            return
        if self.tool == ERASER:
            diameter, ring = ERASER_RADIUS * 2, QColor("#ffffff")
        else:
            diameter = self.pen_width * (HIGHLIGHTER_SCALE if self.tool == HIGHLIGHTER else 1)
            ring = QColor(self.color)
        diameter = max(diameter, 6)
        size = int(diameter + 6)
        dpr = self.devicePixelRatioF()
        pm = QPixmap(round(size * dpr), round(size * dpr))
        pm.setDevicePixelRatio(dpr)
        pm.fill(Qt.transparent)
        p = QPainter(pm)
        p.setRenderHint(QPainter.Antialiasing)
        center = QPointF(size / 2, size / 2)
        p.setBrush(Qt.NoBrush)
        p.setPen(QPen(QColor(0, 0, 0, 150), 3))  # dark halo keeps it visible on light apps
        p.drawEllipse(center, diameter / 2, diameter / 2)
        p.setPen(QPen(ring, 1.5))
        p.drawEllipse(center, diameter / 2, diameter / 2)
        p.end()
        self.setCursor(QCursor(pm, size // 2, size // 2))

    def _apply_click_through(self, on: bool) -> None:
        if windows.IS_WINDOWS:
            if not windows.set_click_through(int(self.winId()), on):
                log.error("click-through=%s was not applied; the overlay may block or pass input wrongly", on)
        else:
            self.setWindowFlag(Qt.WindowTransparentForInput, on)
            self.show()

    def showEvent(self, event) -> None:
        super().showEvent(event)
        self._apply_click_through(not self.drawing)

    # --- editing ----------------------------------------------------------

    def undo(self) -> None:
        if self.doc.undo():
            self.update()

    def clear(self) -> None:
        if self.doc.clear():
            self.update()

    # --- events -----------------------------------------------------------

    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        if self.drawing:
            # Fully transparent pixels let clicks fall through on Windows, so
            # draw mode needs a barely-visible fill to catch the mouse.
            painter.fillRect(self.rect(), QColor(0, 0, 0, 1))
        for stroke in self.doc.strokes:
            stroke.draw(painter)
        if self.doc.current:
            self.doc.current.draw(painter)

    def mousePressEvent(self, event) -> None:
        if not self.drawing or event.button() != Qt.LeftButton:
            return
        pos = event.position()
        if self.tool == ERASER:
            self.doc.begin_erase()
            if self.doc.erase_at(pos):
                self.update()
            return
        self.doc.begin(self.tool, self.color, self.pen_width, pos)
        self.update()

    def mouseMoveEvent(self, event) -> None:
        if not self.drawing or not (event.buttons() & Qt.LeftButton):
            return
        pos = event.position()
        if self.tool == ERASER:
            if self.doc.erase_at(pos):
                self.update()
        elif self.doc.extend(pos):
            self.update()

    def mouseReleaseEvent(self, event) -> None:
        if event.button() != Qt.LeftButton or not self.doc.current:
            return
        self.doc.finish()
        self.update()
