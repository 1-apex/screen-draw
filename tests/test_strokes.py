"""Stroke geometry and appearance. No display or QApplication needed."""

import math

import pytest
from PySide6.QtCore import QPointF
from PySide6.QtGui import QColor, QImage, QPainter

from screen_draw.drawing.stroke import Stroke
from screen_draw.drawing.tools import (
    ARROW,
    ELLIPSE,
    HIGHLIGHTER,
    HIGHLIGHTER_ALPHA,
    HIGHLIGHTER_SCALE,
    LINE,
    PEN,
    RECT,
)

RED = QColor("#ff453a")


def P(x, y):
    return QPointF(x, y)


def stroke(tool, *points, width=6):
    return Stroke(tool, QColor(RED), width, [P(*p) for p in points])


class TestAppearance:
    def test_pen_uses_color_and_width_unchanged(self):
        pen = stroke(PEN, (0, 0), (5, 5), width=6).pen()
        assert pen.widthF() == 6
        assert pen.color() == RED
        assert pen.color().alpha() == 255

    def test_highlighter_is_translucent_and_wider(self):
        pen = stroke(HIGHLIGHTER, (0, 0), (5, 5), width=6).pen()
        assert pen.widthF() == 6 * HIGHLIGHTER_SCALE
        assert pen.color().alpha() == HIGHLIGHTER_ALPHA
        assert pen.color().red() == RED.red()

    def test_pen_does_not_modify_the_stroke_color(self):
        s = stroke(HIGHLIGHTER, (0, 0), (5, 5))
        s.pen()
        assert s.color.alpha() == 255


class TestFreehand:
    def test_path_visits_every_point_in_order(self):
        s = stroke(PEN, (0, 0), (10, 0), (10, 10))
        path = s.path()
        assert [(path.elementAt(i).x, path.elementAt(i).y) for i in range(path.elementCount())] == [
            (0, 0),
            (10, 0),
            (10, 10),
        ]

    def test_click_without_moving_leaves_a_dot(self):
        s = stroke(PEN, (30, 30))
        assert not s.is_empty()
        assert s.path().boundingRect().width() == pytest.approx(0.5)

    def test_append_point_extends_the_path(self):
        s = stroke(PEN, (0, 0), (10, 0))
        before = s.path().elementCount()
        s.append_point(P(10, 10))
        assert s.path().elementCount() == before + 1
        assert s.path().boundingRect().height() == 10

    def test_incrementally_built_path_equals_a_fresh_one(self):
        pts = [(0, 0), (4, 3), (9, 1), (12, 8), (3, 15)]
        incremental = stroke(PEN, pts[0])
        incremental.path()  # build the cache so appends take the incremental route
        for pt in pts[1:]:
            incremental.append_point(P(*pt))
        fresh = stroke(PEN, *pts)
        assert incremental.path() == fresh.path()

    def test_dot_stroke_that_starts_moving_drops_the_dot_segment(self):
        s = stroke(PEN, (5, 5))
        s.path()  # a click: the path currently holds the 0.5px dot
        s.append_point(P(5, 5))  # still not moved
        assert not s.is_empty()
        s.append_point(P(25, 5))
        path = s.path()
        assert path.boundingRect().right() == pytest.approx(25)
        assert path.boundingRect().left() == pytest.approx(5)


class TestShapes:
    def test_line_is_one_segment_between_the_ends(self):
        path = stroke(LINE, (1, 2), (11, 12)).path()
        assert path.elementCount() == 2
        assert (path.elementAt(1).x, path.elementAt(1).y) == (11, 12)

    def test_line_ignores_middle_points(self):
        s = stroke(LINE, (0, 0), (50, 50), (10, 0))
        assert s.path().boundingRect().right() == 10

    def test_rect_is_normalized_when_dragged_backwards(self):
        rect = stroke(RECT, (50, 40), (10, 20)).path().boundingRect()
        assert (rect.left(), rect.top(), rect.width(), rect.height()) == (10, 20, 40, 20)

    def test_ellipse_fits_the_drag_box(self):
        rect = stroke(ELLIPSE, (10, 20), (50, 40)).path().boundingRect()
        assert (rect.left(), rect.top(), rect.width(), rect.height()) == pytest.approx((10, 20, 40, 20))

    def test_arrow_head_wings_start_at_the_tip_and_are_symmetric(self):
        s = stroke(ARROW, (0, 0), (100, 0), width=3)
        path = s.path()
        # shaft: move, line; then for each wing: move to tip, line to the wing end
        assert path.elementCount() == 6
        tip = (path.elementAt(1).x, path.elementAt(1).y)
        assert (path.elementAt(2).x, path.elementAt(2).y) == tip
        assert (path.elementAt(4).x, path.elementAt(4).y) == tip
        wing_a = (path.elementAt(3).x - tip[0], path.elementAt(3).y - tip[1])
        wing_b = (path.elementAt(5).x - tip[0], path.elementAt(5).y - tip[1])
        assert wing_a[0] == pytest.approx(wing_b[0])
        assert wing_a[1] == pytest.approx(-wing_b[1])
        assert math.hypot(*wing_a) == pytest.approx(12.0)  # minimum head size for thin pens
        assert wing_a[0] < 0  # wings sweep back toward the tail

    def test_arrow_head_grows_with_the_pen_width(self):
        path = stroke(ARROW, (0, 0), (200, 0), width=12).path()
        wing = (path.elementAt(3).x - 200, path.elementAt(3).y)
        assert math.hypot(*wing) == pytest.approx(12 * 4)

    def test_arrow_with_no_length_has_no_head(self):
        assert stroke(ARROW, (5, 5), (5, 5)).path().elementCount() == 1

    def test_set_end_moves_the_free_end_only(self):
        s = stroke(RECT, (10, 10), (20, 20))
        s.path()
        s.set_end(P(60, 50))
        rect = s.path().boundingRect()
        assert (rect.left(), rect.top(), rect.right(), rect.bottom()) == (10, 10, 60, 50)


class TestEmptyStrokes:
    @pytest.mark.parametrize("tool", [LINE, ARROW, RECT, ELLIPSE])
    def test_a_shape_clicked_without_dragging_draws_nothing(self, tool):
        assert stroke(tool, (40, 40), (40, 40)).is_empty()

    @pytest.mark.parametrize("tool", [RECT, ELLIPSE])
    def test_a_box_dragged_in_a_straight_line_still_draws(self, tool):
        assert not stroke(tool, (40, 40), (90, 40)).is_empty()

    @pytest.mark.parametrize("tool", [PEN, HIGHLIGHTER])
    def test_freehand_tools_leave_a_dot_on_a_click(self, tool):
        assert not stroke(tool, (40, 40), (40, 40)).is_empty()

    @pytest.mark.parametrize("tool", [PEN, HIGHLIGHTER, LINE, ARROW, RECT, ELLIPSE])
    @pytest.mark.parametrize("points", [[(50, 50), (50, 50)], [(20, 20), (80, 70)]])
    def test_is_empty_agrees_with_what_actually_gets_painted(self, tool, points):
        image = QImage(100, 100, QImage.Format_ARGB32)
        image.fill(0)
        painter = QPainter(image)
        s = stroke(tool, *points)
        s.draw(painter)
        painter.end()
        painted = any(image.pixelColor(x, y).alpha() for x in range(100) for y in range(100))
        assert painted != s.is_empty()


def test_strokes_compare_by_identity():
    a = stroke(PEN, (0, 0), (5, 5))
    b = stroke(PEN, (0, 0), (5, 5))
    assert a != b
    assert a == a
