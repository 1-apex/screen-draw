"""The floating vertical palette that drives the overlay."""

from __future__ import annotations

from PySide6.QtCore import QSize, Qt
from PySide6.QtGui import QColor, QGuiApplication
from PySide6.QtWidgets import (
    QApplication,
    QButtonGroup,
    QFrame,
    QGraphicsDropShadowEffect,
    QLabel,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from screen_draw.drawing.tools import COLORS, ERASER, PEN, WIDTHS
from screen_draw.icons import (
    ICON_FG_ON,
    ICON_SIZE,
    TOOL_ICONS,
    draw_cursor,
    draw_hide,
    draw_pen,
    draw_power,
    draw_trash,
    draw_undo,
    grip_pixmap,
    make_icon,
    make_size_icon,
    make_swatch_icon,
)
from screen_draw.overlay import Overlay

TOOLBAR_STYLE = """
#panel {
    background: qlineargradient(x1:0, y1:0, x2:0, y2:1,
                                stop:0 #2c2e38, stop:1 #17181e);
    border: 1px solid rgba(255, 255, 255, 22);
    border-radius: 16px;
}
QPushButton {
    background: transparent;
    border: 1px solid transparent;
    border-radius: 9px;
    min-width: 36px; max-width: 36px;
    min-height: 34px; max-height: 34px;
}
QPushButton:hover { background: rgba(255, 255, 255, 18); }
QPushButton:pressed { background: rgba(255, 255, 255, 34); }
QPushButton:checked {
    background: rgba(255, 255, 255, 26);
    border: 1px solid rgba(120, 140, 255, 220);
}
QPushButton#toggle {
    min-height: 38px; max-height: 38px;
    background: rgba(255, 255, 255, 14);
}
QPushButton#toggle:checked {
    border: none;
    background: qlineargradient(x1:0, y1:0, x2:1, y2:1,
                                stop:0 #7b5cff, stop:1 #2f8bff);
}
QPushButton#swatch {
    min-width: 30px; max-width: 30px;
    min-height: 28px; max-height: 28px;
    border: none;
}
QPushButton#swatch:hover, QPushButton#swatch:checked { background: transparent; }
QPushButton#danger:hover { background: rgba(255, 69, 58, 70); }
QFrame#sep {
    background: rgba(255, 255, 255, 20);
    min-height: 1px; max-height: 1px;
    margin: 3px 6px;
}
"""


class Toolbar(QWidget):
    """Draggable vertical palette that drives the overlay."""

    SHADOW_MARGIN = 16

    def __init__(self, overlay: Overlay) -> None:
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setStyleSheet(TOOLBAR_STYLE)
        self.overlay = overlay
        self._drag_offset = None

        panel = QFrame(self)
        panel.setObjectName("panel")
        shadow = QGraphicsDropShadowEffect(panel)
        shadow.setBlurRadius(28)
        shadow.setOffset(0, 6)
        shadow.setColor(QColor(0, 0, 0, 170))
        panel.setGraphicsEffect(shadow)
        outer = QVBoxLayout(self)
        m = self.SHADOW_MARGIN
        outer.setContentsMargins(m, m - 6, m, m + 6)
        outer.addWidget(panel)
        layout = QVBoxLayout(panel)
        layout.setContentsMargins(7, 4, 7, 8)
        layout.setSpacing(3)

        grip = QLabel()
        grip.setPixmap(grip_pixmap())
        grip.setAlignment(Qt.AlignCenter)
        grip.setToolTip("Drag to move")
        grip.setCursor(Qt.SizeAllCursor)
        layout.addWidget(grip)

        self.toggle = self._button("", checkable=True, name="toggle")
        self.toggle.toggled.connect(overlay.set_drawing)
        overlay.drawing_changed.connect(self._on_drawing_changed)
        layout.addWidget(self.toggle)
        layout.addWidget(self._separator())

        self.tools = QButtonGroup(self)
        self.tool_buttons = {}
        for tool, (_, tip) in TOOL_ICONS.items():
            btn = self._button(tip, checkable=True)
            btn.setChecked(tool == overlay.tool)
            btn.clicked.connect(lambda _=False, t=tool: self._pick_tool(t))
            self.tools.addButton(btn)
            self.tool_buttons[tool] = btn
            layout.addWidget(btn)
        layout.addWidget(self._separator())

        self.colors = QButtonGroup(self)
        self.color_buttons = {}
        for hex_color in COLORS:
            btn = self._button(hex_color, checkable=True, name="swatch")
            btn.setIcon(make_swatch_icon(hex_color))
            btn.setIconSize(QSize(26, 26))
            btn.setChecked(hex_color == COLORS[0])
            btn.clicked.connect(lambda _=False, c=hex_color: self._pick_color(c))
            self.colors.addButton(btn)
            self.color_buttons[hex_color] = btn
            layout.addWidget(btn, alignment=Qt.AlignHCenter)
        layout.addWidget(self._separator())

        self.sizes = QButtonGroup(self)
        self.size_buttons = {}
        for label, width in WIDTHS.items():
            btn = self._button(f"Size {label}", checkable=True)
            btn.setChecked(width == overlay.pen_width)
            btn.clicked.connect(lambda _=False, w=width: self.overlay.set_width(w))
            self.sizes.addButton(btn)
            self.size_buttons[width] = btn
            layout.addWidget(btn)
        layout.addWidget(self._separator())

        for draw, tip, slot, name in [
            (draw_undo, "Undo", overlay.undo, ""),
            (draw_trash, "Clear all", overlay.clear, "danger"),
            (draw_hide, "Hide to tray (drawings stay)", self.hide_to_tray, ""),
            (draw_power, "Quit", QApplication.quit, "danger"),
        ]:
            btn = self._button(tip, name=name)
            btn.setIcon(make_icon(draw))
            btn.clicked.connect(slot)
            layout.addWidget(btn)

        self._refresh_icons()
        self._on_drawing_changed(overlay.drawing)

        self.adjustSize()
        self._move_to_default()

    # --- placement --------------------------------------------------------

    @staticmethod
    def _available_geometry():
        screen = QGuiApplication.primaryScreen()
        return screen.availableGeometry() if screen is not None else None

    def _move_to_default(self) -> None:
        screen = self._available_geometry()
        if screen is not None:
            self.move(screen.left() + 8, screen.center().y() - self.height() // 2)

    def show_toolbar(self) -> None:
        # Pull the toolbar back on screen if a monitor change left it outside.
        screen = self._available_geometry()
        if screen is not None and not screen.intersects(self.frameGeometry()):
            self._move_to_default()
        self.show()
        self.raise_()

    def hide_to_tray(self) -> None:
        # Without the toolbar there'd be no way to leave draw mode, so leave it first.
        self.overlay.set_drawing(False)
        self.hide()

    def toggle_visible(self) -> None:
        if self.isVisible():
            self.hide_to_tray()
        else:
            self.show_toolbar()

    # --- construction helpers ---------------------------------------------

    def _button(self, tip, checkable=False, name="") -> QPushButton:
        btn = QPushButton()
        btn.setToolTip(tip)
        btn.setCheckable(checkable)
        btn.setFocusPolicy(Qt.NoFocus)
        btn.setCursor(Qt.PointingHandCursor)
        btn.setIconSize(QSize(ICON_SIZE, ICON_SIZE))
        if name:
            btn.setObjectName(name)
        return btn

    def _separator(self) -> QFrame:
        sep = QFrame()
        sep.setObjectName("sep")
        return sep

    def _refresh_icons(self) -> None:
        """Tool and size icons are tinted with the current ink color."""
        accent = self.overlay.color
        for tool, btn in self.tool_buttons.items():
            btn.setIcon(make_icon(TOOL_ICONS[tool][0], accent))
        for width, btn in self.size_buttons.items():
            btn.setIcon(make_size_icon(min(4 + width, 16), accent))

    # --- reacting to the buttons and the overlay --------------------------

    def _pick_tool(self, tool: str) -> None:
        self.overlay.set_tool(tool)
        self.overlay.set_drawing(True)  # picking a tool implies you want to draw

    def _pick_color(self, hex_color: str) -> None:
        self.overlay.set_color(QColor(hex_color))
        self._refresh_icons()
        if self.overlay.tool == ERASER:
            self.overlay.set_tool(PEN)
            self.tool_buttons[PEN].setChecked(True)

    def _on_drawing_changed(self, enabled: bool) -> None:
        self.toggle.blockSignals(True)
        self.toggle.setChecked(enabled)
        self.toggle.blockSignals(False)
        if enabled:
            self.toggle.setIcon(make_icon(draw_pen, ICON_FG_ON))
            self.toggle.setToolTip("Drawing - click to use your apps again")
        else:
            self.toggle.setIcon(make_icon(draw_cursor))
            self.toggle.setToolTip("Clicks pass through - click to start drawing")
        self.raise_()  # keep the toolbar above the overlay

    # Dragging: the grip label and panel margins don't consume mouse events,
    # so presses there reach this window.
    def mousePressEvent(self, event) -> None:
        if event.button() == Qt.LeftButton:
            self._drag_offset = event.globalPosition().toPoint() - self.frameGeometry().topLeft()

    def mouseMoveEvent(self, event) -> None:
        if self._drag_offset is not None and event.buttons() & Qt.LeftButton:
            self.move(event.globalPosition().toPoint() - self._drag_offset)

    def mouseReleaseEvent(self, event) -> None:
        self._drag_offset = None
