"""Application lifecycle: logging, single-instance handling, wiring and the event loop."""

from __future__ import annotations

import getpass
import logging
import logging.handlers
import os
import sys
import time
from pathlib import Path

from PySide6.QtCore import QSharedMemory
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtWidgets import QApplication

from screen_draw import APP_NAME, __version__, windows
from screen_draw.icons import app_icon
from screen_draw.overlay import Overlay
from screen_draw.toolbar import Toolbar
from screen_draw.tray import Tray

log = logging.getLogger("screen_draw")

APP_STYLE = """
QToolTip {
    background: #24262e;
    color: #eceef4;
    border: 1px solid #3c3f4a;
    border-radius: 6px;
    padding: 4px 8px;
    font-size: 12px;
}
"""


def instance_key() -> str:
    try:
        user = getpass.getuser()
    except Exception:  # no username in the environment; one shared key is still correct
        user = "default"
    return f"screen-draw-{user}"


def log_path() -> Path:
    base = os.environ.get("LOCALAPPDATA") or str(Path.home())
    return Path(base) / "ScreenDraw" / "screen-draw.log"


def setup_logging() -> None:
    """Log to a small rotating file. The packaged app has no console, so this is the only trace."""
    handlers: list[logging.Handler] = []
    try:
        path = log_path()
        path.parent.mkdir(parents=True, exist_ok=True)
        handlers.append(
            logging.handlers.RotatingFileHandler(path, maxBytes=256_000, backupCount=1, encoding="utf-8")
        )
    except OSError:
        pass  # unwritable profile: run without a log rather than not at all
    if sys.stderr is not None:
        handlers.append(logging.StreamHandler(sys.stderr))
    logging.basicConfig(
        level=logging.INFO,
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
        handlers=handlers,
    )

    def log_uncaught(exc_type, exc, tb):
        log.critical("Uncaught exception", exc_info=(exc_type, exc, tb))

    sys.excepthook = log_uncaught


# --- single instance --------------------------------------------------------


def acquire_instance(key: str) -> QSharedMemory | None:
    """Claim the right to be the one running copy.

    Creating a named shared-memory segment is atomic: exactly one process can succeed, so two
    launches at the same instant cannot both win. (A second QLocalServer.listen() on the same
    name also succeeds on Windows, so it cannot be used for this.) Windows frees the segment when
    the owner exits or crashes. The caller must keep the returned object alive until it exits.
    """
    guard = QSharedMemory(f"{key}-lock")
    if guard.create(1):
        return guard
    if guard.error() != QSharedMemory.AlreadyExists:
        log.warning("Instance lock failed (%s); continuing without it", guard.errorString())
        return guard  # not a clash, so do not refuse to start
    return None


def notify_running_instance(key: str, timeout_ms: int = 300, attempts: int = 1) -> bool:
    """Ask the running copy to show its toolbar. True if one answered.

    `attempts` > 1 covers a copy that holds the lock but has not started listening yet.
    """
    for attempt in range(attempts):
        probe = QLocalSocket()
        probe.connectToServer(key)
        if probe.waitForConnected(timeout_ms):
            probe.write(b"show")
            probe.waitForBytesWritten(timeout_ms)
            probe.disconnectFromServer()
            return True
        if attempt + 1 < attempts:
            time.sleep(0.2)
    return False


def start_instance_server(key: str, on_show) -> QLocalServer | None:
    """Listen for later launches and call `on_show` for each. Returns None if listening failed."""
    QLocalServer.removeServer(key)  # clears a stale socket file on POSIX; a no-op on Windows
    server = QLocalServer()

    def on_connection() -> None:
        while server.hasPendingConnections():
            sock = server.nextPendingConnection()
            sock.disconnected.connect(sock.deleteLater)
            on_show()

    server.newConnection.connect(on_connection)
    if not server.listen(key):
        log.warning("Could not listen on %r: %s", key, server.errorString())
        return None
    return server


# --- entry points -----------------------------------------------------------


def self_test() -> int:
    """Build every component without showing anything and exercise the click-through switch.

    Used by build.ps1 to check a packaged exe: it proves the bundled Qt modules load and, on
    Windows, that the real Win32 style change round-trips. Returns a process exit code.
    """
    app = QApplication.instance() or QApplication(sys.argv[:1])
    overlay = Overlay()
    toolbar = Toolbar(overlay)
    Tray(overlay, toolbar)
    app_icon()
    if windows.IS_WINDOWS:
        hwnd = int(overlay.winId())
        overlay.set_drawing(True)
        drawing_style = windows.get_ex_style(hwnd)
        overlay.set_drawing(False)
        passthrough_style = windows.get_ex_style(hwnd)
        if drawing_style is None or passthrough_style is None:
            print("self-test failed: could not read window style", file=sys.stderr)
            return 1
        if drawing_style & windows.WS_EX_TRANSPARENT or not passthrough_style & windows.WS_EX_TRANSPARENT:
            print("self-test failed: click-through style did not toggle", file=sys.stderr)
            return 1
    app.processEvents()
    return 0


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv if argv is None else argv
    if "--version" in argv:
        if sys.stdout is not None:
            print(f"{APP_NAME} {__version__}")
        return 0

    setup_logging()
    log.info("%s %s starting", APP_NAME, __version__)
    windows.set_app_id()

    app = QApplication(argv)
    app.setApplicationName(APP_NAME)
    app.setWindowIcon(app_icon())
    app.setStyleSheet(APP_STYLE)
    app.setQuitOnLastWindowClosed(False)  # hiding the toolbar must not quit

    if "--self-test" in argv:
        return self_test()

    # Already running? Ask that copy to show its toolbar and get out of the way.
    key = instance_key()
    guard = acquire_instance(key)
    if guard is None:
        if not notify_running_instance(key, attempts=10):
            log.warning("Another copy holds the instance lock but did not answer")
        return 0

    overlay = Overlay()
    toolbar = Toolbar(overlay)
    tray = Tray(overlay, toolbar)

    server = start_instance_server(key, toolbar.show_toolbar)  # noqa: F841 - must outlive exec()

    # Keep the startup entry pointing at wherever this copy now lives.
    if windows.startup_enabled():
        try:
            windows.set_startup(True)
        except OSError:
            log.exception("Could not refresh the startup entry")

    overlay.show()
    toolbar.show_toolbar()
    tray.show()
    app.aboutToQuit.connect(tray.hide)  # don't leave a ghost icon in the tray
    return app.exec()
