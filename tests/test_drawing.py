"""Drawing: the document's begin/extend/finish cycle and the overlay's mouse handling."""

import pytest
from PySide6.QtCore import QEvent, QPointF, Qt
from PySide6.QtGui import QColor, QMouseEvent
from PySide6.QtWidgets import QApplication

from screen_draw.drawing import Document
from screen_draw.drawing.tools import (
    COLORS,
    ELLIPSE,
    ERASER,
    HIGHLIGHTER,
    LINE,
    PEN,
    RECT,
    WIDTHS,
)

RED = QColor("#ff453a")


def P(x, y):
    return QPointF(x, y)


class TestDocument:
    def test_freehand_records_every_point(self):
        doc = Document()
        doc.begin(PEN, RED, 6, P(0, 0))
        for pt in [(1, 1), (2, 3), (4, 4)]:
            doc.extend(P(*pt))
        stroke = doc.finish()
        assert [(p.x(), p.y()) for p in stroke.points] == [(0, 0), (1, 1), (2, 3), (4, 4)]

    def test_shape_keeps_only_start_and_latest_end(self):
        doc = Document()
        doc.begin(RECT, RED, 6, P(10, 10))
        for pt in [(20, 20), (40, 15), (60, 50)]:
            doc.extend(P(*pt))
        stroke = doc.finish()
        assert [(p.x(), p.y()) for p in stroke.points] == [(10, 10), (60, 50)]

    def test_stroke_takes_a_copy_of_the_color(self):
        doc = Document()
        color = QColor(RED)
        stroke = doc.begin(PEN, color, 6, P(0, 0))
        color.setRgb(0, 0, 0)
        assert stroke.color == RED

    def test_stroke_carries_tool_and_width(self):
        doc = Document()
        stroke = doc.begin(HIGHLIGHTER, RED, 12, P(0, 0))
        assert (stroke.tool, stroke.width) == (HIGHLIGHTER, 12)

    def test_finishing_commits_the_stroke_and_clears_current(self):
        doc = Document()
        doc.begin(LINE, RED, 6, P(0, 0))
        doc.extend(P(30, 30))
        stroke = doc.finish()
        assert doc.strokes == [stroke]
        assert doc.current is None

    def test_extend_without_a_stroke_does_nothing(self):
        doc = Document()
        assert not doc.extend(P(5, 5))

    def test_finish_without_a_stroke_returns_none(self):
        assert Document().finish() is None

    def test_cancel_discards_without_recording(self):
        doc = Document()
        doc.begin(PEN, RED, 6, P(0, 0))
        doc.extend(P(9, 9))
        doc.cancel()
        assert doc.current is None
        assert doc.strokes == []
        assert not doc.can_undo

    @pytest.mark.parametrize("tool", [LINE, RECT, ELLIPSE])
    def test_a_click_with_a_shape_tool_records_nothing(self, tool):
        doc = Document()
        doc.begin(tool, RED, 6, P(40, 40))
        assert doc.finish() is None
        assert doc.strokes == []
        assert not doc.can_undo

    def test_a_click_with_the_pen_records_a_dot(self):
        doc = Document()
        doc.begin(PEN, RED, 6, P(40, 40))
        assert doc.finish() is not None
        assert len(doc.strokes) == 1


@pytest.fixture
def drawing_overlay(overlay):
    overlay.setGeometry(0, 0, 400, 300)
    overlay.set_drawing(True)
    return overlay


def send(widget, kind, pos, button=Qt.NoButton, buttons=Qt.NoButton):
    """Deliver a real QMouseEvent, so the held-button state is what the overlay sees."""
    event = QMouseEvent(kind, QPointF(*pos), QPointF(*pos), button, buttons, Qt.NoModifier)
    QApplication.sendEvent(widget, event)


def press(widget, pos, button=Qt.LeftButton):
    send(widget, QEvent.MouseButtonPress, pos, button, button)


def move(widget, pos, buttons=Qt.LeftButton):
    send(widget, QEvent.MouseMove, pos, Qt.NoButton, buttons)


def release(widget, pos, button=Qt.LeftButton):
    send(widget, QEvent.MouseButtonRelease, pos, button, Qt.NoButton)


def drag(widget, start, moves):
    press(widget, start)
    for pt in moves:
        move(widget, pt)
    release(widget, moves[-1] if moves else start)


class TestOverlayMouse:
    def test_dragging_with_the_pen_draws_a_stroke(self, drawing_overlay):
        drag(drawing_overlay, (10, 10), [(20, 20), (30, 25)])
        assert len(drawing_overlay.doc.strokes) == 1
        assert len(drawing_overlay.doc.strokes[0].points) == 3

    def test_the_stroke_uses_the_selected_tool_color_and_width(self, drawing_overlay):
        drawing_overlay.set_tool(RECT)
        drawing_overlay.set_color(QColor(COLORS[3]))
        drawing_overlay.set_width(WIDTHS["L"])
        drag(drawing_overlay, (10, 10), [(90, 70)])
        stroke = drawing_overlay.doc.strokes[0]
        assert (stroke.tool, stroke.color, stroke.width) == (RECT, QColor(COLORS[3]), WIDTHS["L"])

    def test_the_stroke_is_in_progress_until_the_button_is_released(self, drawing_overlay):
        press(drawing_overlay, (5, 5))
        move(drawing_overlay, (40, 40))
        assert drawing_overlay.doc.current is not None
        assert drawing_overlay.doc.strokes == []
        release(drawing_overlay, (40, 40))
        assert drawing_overlay.doc.current is None
        assert len(drawing_overlay.doc.strokes) == 1

    def test_moving_without_the_button_held_does_not_draw(self, drawing_overlay):
        move(drawing_overlay, (50, 50), buttons=Qt.NoButton)
        assert drawing_overlay.doc.current is None

    def test_right_button_does_not_draw(self, drawing_overlay):
        press(drawing_overlay, (5, 5), button=Qt.RightButton)
        assert drawing_overlay.doc.current is None

    def test_a_click_with_a_shape_tool_leaves_nothing_and_no_undo_step(self, drawing_overlay):
        drawing_overlay.set_tool(RECT)
        drag(drawing_overlay, (40, 40), [])
        assert drawing_overlay.doc.strokes == []
        assert not drawing_overlay.doc.can_undo

    def test_eraser_drag_removes_the_stroke_it_crosses(self, drawing_overlay):
        drag(drawing_overlay, (10, 50), [(100, 50), (200, 50)])
        drawing_overlay.set_tool(ERASER)
        drag(drawing_overlay, (100, 20), [(100, 50), (100, 80)])
        assert drawing_overlay.doc.strokes == []
        drawing_overlay.undo()
        assert len(drawing_overlay.doc.strokes) == 1

    def test_undo_and_clear_act_on_the_document(self, drawing_overlay):
        drag(drawing_overlay, (10, 10), [(50, 50)])
        drag(drawing_overlay, (10, 80), [(50, 120)])
        drawing_overlay.undo()
        assert len(drawing_overlay.doc.strokes) == 1
        drawing_overlay.clear()
        assert drawing_overlay.doc.strokes == []
        drawing_overlay.undo()
        assert len(drawing_overlay.doc.strokes) == 1
