"""Child process for the cross-process single-instance test. Needs no display.

usage: instance_probe.py KEY SECONDS
Tries to take the instance lock; prints "acquired" or "refused"; if acquired, holds it for SECONDS.
"""

import os
import sys
import time

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QCoreApplication

from screen_draw import app


def main() -> int:
    key, seconds = sys.argv[1], float(sys.argv[2])
    qt = QCoreApplication(sys.argv[:1])
    guard = app.acquire_instance(key)
    print("acquired" if guard is not None else "refused", flush=True)
    if guard is not None:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            qt.processEvents()
            time.sleep(0.02)
    return 0


if __name__ == "__main__":
    sys.exit(main())
