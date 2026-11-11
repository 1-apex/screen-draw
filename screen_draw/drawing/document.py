"""The set of strokes on screen, with undo."""

from __future__ import annotations

from PySide6.QtCore import QPointF
from PySide6.QtGui import QColor

from screen_draw.drawing.stroke import Stroke
from screen_draw.drawing.tools import FREEHAND


class Document:
    """Finished strokes, the stroke being drawn, and snapshot-based undo.

    Every action that changes `strokes` (finishing a stroke, an eraser drag, clearing) first
    pushes a copy of the list, so one `undo()` reverts exactly one user action.
    """

    def __init__(self) -> None:
        self.strokes: list[Stroke] = []
        self.current: Stroke | None = None
        self._history: list[list[Stroke]] = []
        self._erase_snapshot_taken = False

    @property
    def can_undo(self) -> bool:
        return bool(self._history)

    def _snapshot(self) -> None:
        self._history.append(list(self.strokes))

    # --- drawing ----------------------------------------------------------

    def begin(self, tool: str, color: QColor, width: float, point: QPointF) -> Stroke:
        """Start a stroke at `point`. Shapes start with both ends on the point."""
        points = [point] if tool in FREEHAND else [point, point]
        self.current = Stroke(tool, QColor(color), width, points)
        return self.current

    def extend(self, point: QPointF) -> bool:
        """Move the stroke being drawn to `point`. Returns False if no stroke is in progress."""
        if self.current is None:
            return False
        if self.current.tool in FREEHAND:
            self.current.append_point(point)
        else:
            self.current.set_end(point)
        return True

    def finish(self) -> Stroke | None:
        """Commit the stroke being drawn. Strokes that would draw nothing are dropped.

        Returns the committed stroke, or None if there was nothing to commit.
        """
        stroke, self.current = self.current, None
        if stroke is None or stroke.is_empty():
            return None
        self._snapshot()
        self.strokes.append(stroke)
        return stroke

    def cancel(self) -> None:
        """Abandon the stroke being drawn without recording it."""
        self.current = None

    # --- erasing ----------------------------------------------------------

    def begin_erase(self) -> None:
        """Mark the start of an eraser drag; everything erased until the next call is one undo step."""
        self._erase_snapshot_taken = False

    def erase_at(self, point: QPointF) -> bool:
        """Remove every stroke the eraser touches at `point`. Returns True if any were removed."""
        hits = [s for s in self.strokes if s.hit(point)]
        if not hits:
            return False
        if not self._erase_snapshot_taken:
            self._snapshot()
            self._erase_snapshot_taken = True
        self.strokes = [s for s in self.strokes if all(s is not h for h in hits)]
        return True

    # --- history ----------------------------------------------------------

    def undo(self) -> bool:
        if not self._history:
            return False
        self.strokes = self._history.pop()
        return True

    def clear(self) -> bool:
        """Remove all strokes (undoable). Returns False if there was nothing to clear."""
        if not self.strokes:
            return False
        self._snapshot()
        self.strokes = []
        return True
