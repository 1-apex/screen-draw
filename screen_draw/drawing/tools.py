"""Tool names and the fixed drawing parameters."""

PEN, HIGHLIGHTER, LINE, ARROW, RECT, ELLIPSE, ERASER = (
    "pen",
    "highlighter",
    "line",
    "arrow",
    "rect",
    "ellipse",
    "eraser",
)

#: Tools that record every mouse position. The others (shapes) use first and last only.
FREEHAND = (PEN, HIGHLIGHTER)

COLORS = ["#ff453a", "#ffd60a", "#30d158", "#0a84ff", "#bf5af2", "#ffffff", "#1c1c1e"]
WIDTHS = {"S": 3, "M": 6, "L": 12}

HIGHLIGHTER_ALPHA = 90
HIGHLIGHTER_SCALE = 4  # highlighter is this many times wider than the pen
ERASER_RADIUS = 10
