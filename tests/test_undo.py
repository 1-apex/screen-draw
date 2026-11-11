"""Undo and clear on the document."""

from PySide6.QtCore import QPointF
from PySide6.QtGui import QColor

from screen_draw.drawing import Document
from screen_draw.drawing.tools import LINE, PEN, RECT

RED = QColor("#ff453a")


def P(x, y):
    return QPointF(x, y)


def draw(doc, tool, a, b):
    doc.begin(tool, RED, 6, P(*a))
    doc.extend(P(*b))
    return doc.finish()


def test_a_fresh_document_has_nothing_to_undo():
    doc = Document()
    assert not doc.can_undo
    assert not doc.undo()
    assert doc.strokes == []


def test_undo_removes_the_last_stroke_only():
    doc = Document()
    first = draw(doc, LINE, (0, 0), (10, 10))
    draw(doc, LINE, (0, 20), (10, 30))
    assert doc.undo()
    assert doc.strokes == [first]


def test_undo_walks_back_to_empty_then_stops():
    doc = Document()
    for i in range(3):
        draw(doc, LINE, (0, i * 20), (10, i * 20 + 10))
    results = [doc.undo() for _ in range(4)]
    assert results == [True, True, True, False]
    assert doc.strokes == []


def test_clear_is_one_undo_step():
    doc = Document()
    kept = [draw(doc, LINE, (0, i * 20), (10, i * 20 + 10)) for i in range(3)]
    assert doc.clear()
    assert doc.strokes == []
    assert doc.undo()
    assert doc.strokes == kept


def test_clearing_nothing_records_nothing():
    doc = Document()
    assert not doc.clear()
    assert not doc.can_undo


def test_clear_twice_does_not_stack_empty_undo_steps():
    doc = Document()
    draw(doc, LINE, (0, 0), (10, 10))
    doc.clear()
    assert not doc.clear()
    doc.undo()
    assert len(doc.strokes) == 1


def test_a_click_with_a_shape_tool_is_not_an_undo_step():
    doc = Document()
    draw(doc, LINE, (0, 0), (10, 10))
    assert draw(doc, RECT, (50, 50), (50, 50)) is None  # click without dragging
    assert len(doc.strokes) == 1
    doc.undo()  # must undo the line, not the invisible rectangle
    assert doc.strokes == []


def test_undo_does_not_alias_the_history():
    doc = Document()
    first = draw(doc, LINE, (0, 0), (10, 10))
    doc.undo()
    second = draw(doc, LINE, (0, 20), (10, 30))
    assert doc.strokes == [second]
    doc.undo()
    assert doc.strokes == []
    assert first not in doc.strokes


def test_the_stroke_in_progress_is_not_part_of_undo():
    doc = Document()
    draw(doc, LINE, (0, 0), (10, 10))
    doc.begin(PEN, RED, 6, P(5, 5))
    doc.undo()
    assert doc.strokes == []
    assert doc.current is not None
