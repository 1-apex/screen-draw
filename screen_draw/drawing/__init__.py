"""The drawing model: tools, strokes and the document that holds them.

Nothing in this package creates a widget or touches the operating system, so it can be tested
without a display.
"""

from screen_draw.drawing.document import Document
from screen_draw.drawing.stroke import Stroke

__all__ = ["Document", "Stroke"]
