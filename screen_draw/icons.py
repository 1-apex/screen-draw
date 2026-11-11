"""Vector icons for the toolbar, the tray and the app.

Every icon is drawn as vector art on a 24x24 grid, so it stays crisp at any display scale.
`fg` is the line color, `accent` is the current ink color.
"""

from __future__ import annotations

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import (
    QColor,
    QGuiApplication,
    QIcon,
    QLinearGradient,
    QPainter,
    QPainterPath,
    QPen,
    QPixmap,
    QPolygonF,
    QRadialGradient,
)

from screen_draw.drawing.tools import ARROW, ELLIPSE, ERASER, HIGHLIGHTER, LINE, PEN, RECT

ICON_SIZE = 22
ICON_FG = QColor("#c9ccd6")
ICON_FG_ON = QColor("#ffffff")


def _line(color, width=1.8) -> QPen:
    return QPen(color, width, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin)


def _alpha(color, alpha) -> QColor:
    c = QColor(color)
    c.setAlpha(alpha)
    return c


def _poly(*pts) -> QPolygonF:
    return QPolygonF([QPointF(x, y) for x, y in pts])


def draw_cursor(p, fg, accent):
    p.setPen(_line(_alpha(QColor("#000000"), 140), 1.2))
    p.setBrush(fg)
    p.drawPolygon(
        _poly((6, 3), (6, 19.5), (10.2, 15.4), (13, 21.6), (15.8, 20.4), (13.1, 14.3), (18.6, 14.3))
    )


def draw_pen(p, fg, accent):
    p.translate(12, 12)
    p.rotate(-45)
    p.setPen(_line(fg, 1.6))
    p.setBrush(Qt.NoBrush)
    p.drawRoundedRect(QRectF(-7.5, -2.8, 12.5, 5.6), 1, 1)
    p.setBrush(fg)
    p.drawRoundedRect(QRectF(5, -2.8, 3.5, 5.6), 1.2, 1.2)
    p.setBrush(accent)
    p.drawPolygon(_poly((-7.5, -2.8), (-11.8, 0), (-7.5, 2.8)))


def draw_highlighter(p, fg, accent):
    p.setPen(Qt.NoPen)
    p.setBrush(_alpha(accent, 120))
    p.drawRoundedRect(QRectF(2, 18.5, 19, 4), 2, 2)
    p.translate(13, 11)
    p.rotate(-45)
    p.setPen(_line(fg, 1.6))
    p.setBrush(Qt.NoBrush)
    p.drawRoundedRect(QRectF(-4, -4, 12, 8), 2, 2)
    p.drawPolygon(_poly((-4, -3.2), (-7.5, -2.4), (-7.5, 2.4), (-4, 3.2)))
    p.setBrush(accent)
    p.drawPolygon(_poly((-7.5, -2.4), (-10.5, -0.6), (-10.5, 2.4), (-7.5, 2.4)))


def draw_line(p, fg, accent):
    p.setPen(_line(fg, 2))
    p.drawLine(QPointF(5.5, 18.5), QPointF(18.5, 5.5))
    p.setPen(Qt.NoPen)
    p.setBrush(accent)
    p.drawEllipse(QPointF(5.5, 18.5), 2.6, 2.6)
    p.drawEllipse(QPointF(18.5, 5.5), 2.6, 2.6)


def draw_arrow(p, fg, accent):
    p.setPen(_line(accent, 2.2))
    p.drawLine(QPointF(5, 19), QPointF(18, 6))
    p.setPen(_line(fg, 2.2))
    p.setBrush(Qt.NoBrush)
    p.drawPolyline(_poly((10, 6), (18, 6), (18, 14)))


def draw_rect(p, fg, accent):
    p.setPen(_line(fg, 1.9))
    p.setBrush(_alpha(accent, 70))
    p.drawRoundedRect(QRectF(4, 6, 16, 12), 2.5, 2.5)


def draw_ellipse(p, fg, accent):
    p.setPen(_line(fg, 1.9))
    p.setBrush(_alpha(accent, 70))
    p.drawEllipse(QRectF(3.5, 5.5, 17, 13))


def draw_eraser(p, fg, accent):
    p.setPen(_line(_alpha(fg, 110), 1.6))
    p.drawLine(QPointF(9, 20.5), QPointF(20, 20.5))
    p.translate(12, 12)
    p.rotate(-45)
    p.setPen(_line(fg, 1.6))
    p.setBrush(Qt.NoBrush)
    p.drawRoundedRect(QRectF(-8, -4.2, 16, 8.4), 2, 2)
    p.setBrush(_alpha(fg, 170))
    path = QPainterPath()
    path.addRoundedRect(QRectF(-8, -4.2, 7, 8.4), 2, 2)
    p.drawPath(path)


def draw_undo(p, fg, accent):
    p.setPen(_line(fg, 2))
    p.setBrush(Qt.NoBrush)
    path = QPainterPath(QPointF(5.5, 9))
    path.lineTo(14, 9)
    path.cubicTo(20.5, 9, 20.5, 19, 14, 19)
    path.lineTo(9, 19)
    p.drawPath(path)
    p.drawPolyline(_poly((9, 5.2), (5.2, 9), (9, 12.8)))


def draw_trash(p, fg, accent):
    p.setPen(_line(fg, 1.8))
    p.setBrush(Qt.NoBrush)
    p.drawLine(QPointF(4.5, 7), QPointF(19.5, 7))
    p.drawPolyline(_poly((9.5, 7), (9.5, 4.3), (14.5, 4.3), (14.5, 7)))
    p.drawPolygon(_poly((6.3, 7), (7.4, 20), (16.6, 20), (17.7, 7)))
    p.drawLine(QPointF(10.3, 10.5), QPointF(10.3, 16.5))
    p.drawLine(QPointF(13.7, 10.5), QPointF(13.7, 16.5))


def draw_power(p, fg, accent):
    p.setPen(_line(fg, 2))
    p.setBrush(Qt.NoBrush)
    p.drawArc(QRectF(5, 6, 14, 14), 125 * 16, 290 * 16)
    p.drawLine(QPointF(12, 3.5), QPointF(12, 11))


def draw_hide(p, fg, accent):
    p.setPen(_line(fg, 2))
    p.setBrush(Qt.NoBrush)
    p.drawLine(QPointF(12, 4), QPointF(12, 15))
    p.drawPolyline(_poly((7.5, 10.5), (12, 15), (16.5, 10.5)))
    p.drawLine(QPointF(5, 19.5), QPointF(19, 19.5))


def draw_app_icon(p, fg, accent):
    """Gradient tile with a white pen, matching the draw-mode button."""
    tile = QLinearGradient(0, 0, 24, 24)
    tile.setColorAt(0, QColor("#7b5cff"))
    tile.setColorAt(1, QColor("#2f8bff"))
    p.setPen(Qt.NoPen)
    p.setBrush(tile)
    p.drawRoundedRect(QRectF(1, 1, 22, 22), 5.5, 5.5)
    p.translate(12, 12)
    p.scale(0.75, 0.75)
    p.translate(-12, -12)
    white = QColor("#ffffff")
    draw_pen(p, white, white)


def render_pixmap(draw, fg, accent, size=ICON_SIZE) -> QPixmap:
    """Render an icon function to a pixmap at the primary screen's device pixel ratio."""
    dpr = QGuiApplication.primaryScreen().devicePixelRatio()
    pm = QPixmap(round(size * dpr), round(size * dpr))
    pm.setDevicePixelRatio(dpr)
    pm.fill(Qt.transparent)
    p = QPainter(pm)
    p.setRenderHint(QPainter.Antialiasing)
    p.scale(size / 24, size / 24)
    draw(p, QColor(fg), QColor(accent))
    p.end()
    return pm


def make_icon(draw, accent=None, size=ICON_SIZE) -> QIcon:
    """Icon with a dimmer 'off' look and a bright 'on' (checked) look."""
    icon = QIcon()
    icon.addPixmap(render_pixmap(draw, ICON_FG, accent or ICON_FG, size), QIcon.Normal, QIcon.Off)
    icon.addPixmap(render_pixmap(draw, ICON_FG_ON, accent or ICON_FG_ON, size), QIcon.Normal, QIcon.On)
    return icon


def make_size_icon(diameter, accent) -> QIcon:
    def draw(p, fg, ac):
        p.setPen(_line(_alpha(QColor("#ffffff"), 60), 1))
        p.setBrush(ac)
        p.drawEllipse(QPointF(12, 12), diameter / 2, diameter / 2)

    return make_icon(draw, accent)


def make_swatch_icon(hex_color, size=26) -> QIcon:
    def draw(p, ring):
        color = QColor(hex_color)
        if ring:
            p.setPen(_line(QColor("#ffffff"), 1.8))
            p.setBrush(Qt.NoBrush)
            p.drawEllipse(QPointF(12, 12), 10.6, 10.6)
        radius = 7.6 if ring else 9
        sheen = QRadialGradient(QPointF(9.5, 9), radius * 1.6)
        sheen.setColorAt(0, color.lighter(135))
        sheen.setColorAt(1, color.darker(110))
        p.setPen(_line(_alpha(QColor("#ffffff"), 55), 1))
        p.setBrush(sheen)
        p.drawEllipse(QPointF(12, 12), radius, radius)

    icon = QIcon()
    for ring, state in ((False, QIcon.Off), (True, QIcon.On)):
        icon.addPixmap(
            render_pixmap(lambda p, fg, ac, r=ring: draw(p, r), "#ffffff", "#ffffff", size),
            QIcon.Normal,
            state,
        )
    return icon


def grip_pixmap() -> QPixmap:
    def draw(p, fg, accent):
        p.setPen(Qt.NoPen)
        p.setBrush(_alpha(fg, 130))
        for x in (6, 12, 18):
            for y in (9, 15):
                p.drawEllipse(QPointF(x, y), 1.5, 1.5)

    return render_pixmap(draw, ICON_FG, ICON_FG, 24)


def app_icon() -> QIcon:
    icon = QIcon()
    for size in (16, 20, 24, 32, 48, 64, 128, 256):
        icon.addPixmap(render_pixmap(draw_app_icon, "#ffffff", "#ffffff", size))
    return icon


#: Tool -> (icon function, tooltip)
TOOL_ICONS = {
    PEN: (draw_pen, "Pen"),
    HIGHLIGHTER: (draw_highlighter, "Highlighter"),
    LINE: (draw_line, "Line"),
    ARROW: (draw_arrow, "Arrow"),
    RECT: (draw_rect, "Rectangle"),
    ELLIPSE: (draw_ellipse, "Ellipse"),
    ERASER: (draw_eraser, "Eraser (removes whole strokes)"),
}
