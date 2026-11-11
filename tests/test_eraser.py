"""Eraser hit detection and erase-drag behaviour."""

import pytest
from PySide6.QtCore import QPointF
from PySide6.QtGui import QColor

from screen_draw.drawing import Document
from screen_draw.drawing.stroke import Stroke
from screen_draw.drawing.tools import ERASER_RADIUS, HIGHLIGHTER, LINE, PEN, RECT

RED = QColor("#ff453a")


def P(x, y):
    return QPointF(x, y)


def line(a, b, width=6, tool=LINE):
    return Stroke(tool, QColor(RED), width, [P(*a), P(*b)])


def doc_with(*strokes):
    doc = Document()
    for s in strokes:
        doc.strokes.append(s)
    return doc


class TestHit:
    def test_touching_the_line_hits(self):
        assert line((0, 0), (100, 0)).hit(P(50, 0))

    def test_reach_is_half_the_pen_plus_the_eraser_radius(self):
        s = line((0, 0), (100, 0), width=6)
        reach = 6 / 2 + ERASER_RADIUS
        assert s.hit(P(50, reach - 0.5))
        assert not s.hit(P(50, reach + 0.5))

    def test_a_wider_pen_is_easier_to_hit(self):
        thin = line((0, 0), (100, 0), width=3)
        wide = line((0, 0), (100, 0), width=12)
        probe = P(50, 14)
        assert not thin.hit(probe)
        assert wide.hit(probe)

    def test_highlighter_reach_uses_its_widened_pen(self):
        s = line((0, 0), (100, 0), width=6, tool=HIGHLIGHTER)
        assert s.hit(P(50, 6 * 4 / 2 + ERASER_RADIUS - 0.5))

    def test_beyond_the_end_of_a_line_uses_a_round_cap(self):
        s = line((0, 0), (100, 0), width=6)
        assert s.hit(P(100 + 6 / 2 + ERASER_RADIUS - 1, 0))
        assert not s.hit(P(100 + 6 / 2 + ERASER_RADIUS + 1, 0))

    def test_rectangle_is_hit_on_its_outline_not_its_inside(self):
        s = Stroke(RECT, QColor(RED), 3, [P(0, 0), P(200, 200)])
        assert s.hit(P(100, 0))
        assert not s.hit(P(100, 100))

    def test_hit_tracks_a_stroke_that_keeps_growing(self):
        s = Stroke(PEN, QColor(RED), 6, [P(0, 0), P(10, 0)])
        assert not s.hit(P(100, 0))
        s.hit(P(0, 0))  # builds the cached outline
        s.append_point(P(100, 0))
        assert s.hit(P(100, 0))


class TestErase:
    def test_removes_only_the_strokes_it_touches(self):
        near, far = line((0, 0), (100, 0)), line((0, 200), (100, 200))
        doc = doc_with(near, far)
        doc.begin_erase()
        assert doc.erase_at(P(50, 0))
        assert doc.strokes == [far]

    def test_removes_every_stroke_under_the_eraser(self):
        a, b = line((0, 0), (100, 0)), line((50, -50), (50, 50))
        doc = doc_with(a, b)
        doc.begin_erase()
        doc.erase_at(P(50, 0))
        assert doc.strokes == []

    def test_two_identical_strokes_are_separate_things(self):
        # Erase works by identity: removing one must not take an unrelated lookalike with it.
        a, twin = line((0, 0), (100, 0)), line((0, 0), (100, 0))
        doc = doc_with(a, twin)
        assert a is not twin and a != twin
        doc.begin_erase()
        doc.erase_at(P(50, 0))
        assert doc.strokes == []  # both are under the eraser, so both go

    def test_missing_everything_changes_nothing_and_records_nothing(self):
        doc = doc_with(line((0, 0), (100, 0)))
        doc.begin_erase()
        assert not doc.erase_at(P(500, 500))
        assert len(doc.strokes) == 1
        assert not doc.can_undo

    def test_one_drag_is_one_undo_step(self):
        a, b, c = line((0, 0), (100, 0)), line((0, 50), (100, 50)), line((0, 100), (100, 100))
        doc = doc_with(a, b, c)
        doc.begin_erase()
        for y in (0, 50, 100):
            doc.erase_at(P(50, y))
        assert doc.strokes == []
        assert doc.undo()
        assert doc.strokes == [a, b, c]
        assert not doc.can_undo

    def test_a_new_drag_is_a_new_undo_step(self):
        a, b = line((0, 0), (100, 0)), line((0, 50), (100, 50))
        doc = doc_with(a, b)
        doc.begin_erase()
        doc.erase_at(P(50, 0))
        doc.begin_erase()
        doc.erase_at(P(50, 50))
        doc.undo()
        assert doc.strokes == [b]
        doc.undo()
        assert doc.strokes == [a, b]

    def test_erasing_keeps_the_order_of_the_survivors(self):
        strokes = [line((0, y), (100, y)) for y in (0, 100, 200, 300)]
        doc = doc_with(*strokes)
        doc.begin_erase()
        doc.erase_at(P(50, 100))
        assert doc.strokes == [strokes[0], strokes[2], strokes[3]]


@pytest.mark.parametrize("tool", [PEN, HIGHLIGHTER])
def test_a_dot_can_be_erased(tool):
    doc = doc_with(Stroke(tool, QColor(RED), 6, [P(30, 30)]))
    doc.begin_erase()
    assert doc.erase_at(P(30, 30))
    assert doc.strokes == []
