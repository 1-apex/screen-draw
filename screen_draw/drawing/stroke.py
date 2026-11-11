"""A single drawn item and its geometry."""

from __future__ import annotations

import math
from dataclasses import dataclass, field

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPainterPath, QPainterPathStroker, QPen

from screen_draw.drawing.tools import (
    ARROW,
    ELLIPSE,
    ERASER_RADIUS,
    FREEHAND,
    HIGHLIGHTER,
    HIGHLIGHTER_ALPHA,
    HIGHLIGHTER_SCALE,
    LINE,
    RECT,
)


@dataclass(eq=False)
class Stroke:
    """One drawn item. Freehand tools use every point; shapes use first and last.

    Equality is identity on purpose: two strokes with the same points are still two strokes.
    The painter path is built lazily and cached; mutating methods keep the cache valid.
    """

    tool: str
    color: QColor
    width: float
    points: list[QPointF]
    _path: QPainterPath | None = field(default=None, init=False, repr=False)
    _outline: QPainterPath | None = field(default=None, init=False, repr=False)
    _is_dot: bool = field(default=False, init=False, repr=False)

    # --- appearance -------------------------------------------------------

    def pen(self) -> QPen:
        color = QColor(self.color)
        width = self.width
        if self.tool == HIGHLIGHTER:
            color.setAlpha(HIGHLIGHTER_ALPHA)
            width *= HIGHLIGHTER_SCALE
        return QPen(color, width, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin)

    def draw(self, painter: QPainter) -> None:
        painter.setPen(self.pen())
        painter.setBrush(Qt.NoBrush)
        painter.drawPath(self.path())

    # --- geometry ---------------------------------------------------------

    def path(self) -> QPainterPath:
        if self._path is None:
            self._path = self._build_path()
        return self._path

    def _build_path(self) -> QPainterPath:
        path = QPainterPath()
        a, b = self.points[0], self.points[-1]
        self._is_dot = False
        if self.tool in FREEHAND:
            path.moveTo(a)
            for pt in self.points[1:]:
                path.lineTo(pt)
            if path.length() == 0:  # a click without moving still leaves a dot
                path.lineTo(a + QPointF(0.5, 0))
                self._is_dot = True
        elif self.tool in (LINE, ARROW):
            path.moveTo(a)
            path.lineTo(b)
            if self.tool == ARROW and a != b:
                angle = math.atan2(b.y() - a.y(), b.x() - a.x())
                head = max(12.0, self.width * 4)
                for offset in (math.radians(150), math.radians(-150)):
                    path.moveTo(b)
                    path.lineTo(b + QPointF(math.cos(angle + offset) * head, math.sin(angle + offset) * head))
        elif self.tool == RECT:
            path.addRect(QRectF(a, b).normalized())
        elif self.tool == ELLIPSE:
            path.addEllipse(QRectF(a, b).normalized())
        return path

    def append_point(self, point: QPointF) -> None:
        """Add a point to a freehand stroke, extending the cached path instead of rebuilding it."""
        self.points.append(point)
        if self._path is not None and not self._is_dot:
            self._path.lineTo(point)
        else:
            self._path = None
        self._outline = None

    def set_end(self, point: QPointF) -> None:
        """Move the free end of a shape (line, arrow, rectangle, ellipse)."""
        self.points[-1] = point
        self._path = None
        self._outline = None

    def is_empty(self) -> bool:
        """True if the stroke would draw nothing, e.g. a rectangle clicked without dragging."""
        return self.path().isEmpty()

    # --- erasing ----------------------------------------------------------

    def hit(self, point: QPointF) -> bool:
        """True if the eraser centred on `point` touches this stroke's outline."""
        if self._outline is None:
            stroker = QPainterPathStroker()
            stroker.setWidth(self.pen().widthF() + ERASER_RADIUS * 2)
            stroker.setCapStyle(Qt.RoundCap)
            self._outline = stroker.createStroke(self.path())
        return self._outline.contains(point)
