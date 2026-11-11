"""Entry point: `python -m screen_draw`, or run this file directly (the startup entry and the
PyInstaller build both do)."""

import sys
from pathlib import Path

if not __package__:  # run as a script: make the package importable
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from screen_draw.app import main  # noqa: E402

if __name__ == "__main__":
    sys.exit(main())
