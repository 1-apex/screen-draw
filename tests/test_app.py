"""Application lifecycle: single instance, command-line flags, logging."""

import logging
import time
import uuid

import pytest

from screen_draw import __version__, app, windows


def wait_until(qapp, predicate, timeout=3.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        qapp.processEvents()
        if predicate():
            return True
        time.sleep(0.01)
    return False


@pytest.fixture
def key():
    return f"screen-draw-test-{uuid.uuid4().hex}"


class TestSingleInstance:
    def test_nothing_is_running_so_nobody_answers(self, qapp, key):
        assert not app.notify_running_instance(key, timeout_ms=100)

    def test_a_second_launch_asks_the_first_to_show_its_toolbar(self, qapp, key):
        shown = []
        server = app.start_instance_server(key, lambda: shown.append(1))
        assert server is not None
        assert app.notify_running_instance(key)
        assert wait_until(qapp, lambda: shown)
        server.close()

    def test_every_later_launch_is_forwarded(self, qapp, key):
        shown = []
        server = app.start_instance_server(key, lambda: shown.append(1))
        for _ in range(3):
            assert app.notify_running_instance(key)
        assert wait_until(qapp, lambda: len(shown) == 3)
        server.close()

    def test_a_server_that_cannot_listen_is_reported(self, qapp, key, monkeypatch, caplog):
        monkeypatch.setattr(app.QLocalServer, "listen", lambda self, name: False)
        with caplog.at_level(logging.WARNING):
            assert app.start_instance_server(key, lambda: None) is None
        assert "Could not listen" in caplog.text

    def test_only_one_launch_can_hold_the_instance_lock(self, qapp, key):
        first = app.acquire_instance(key)
        second = app.acquire_instance(key)
        assert first is not None
        assert second is None
        first.detach()

    def test_the_lock_is_free_again_after_the_first_copy_exits(self, qapp, key):
        first = app.acquire_instance(key)
        first.detach()
        again = app.acquire_instance(key)
        assert again is not None
        again.detach()

    def test_different_users_do_not_block_each_other(self, qapp, key):
        mine = app.acquire_instance(key)
        theirs = app.acquire_instance(key + "-other")
        assert mine is not None and theirs is not None
        mine.detach()
        theirs.detach()


def test_each_user_gets_their_own_instance_key():
    assert app.instance_key().startswith("screen-draw-")


def test_version_flag_exits_without_starting_the_app(capsys):
    assert app.main(["screen_draw", "--version"]) == 0
    assert __version__ in capsys.readouterr().out


def test_log_file_lives_under_local_app_data(monkeypatch, tmp_path):
    monkeypatch.setenv("LOCALAPPDATA", str(tmp_path))
    assert app.log_path() == tmp_path / "ScreenDraw" / "screen-draw.log"


def test_startup_refresh_failure_does_not_prevent_launch(qapp, monkeypatch):
    """If the registry refuses the startup-entry refresh, main() must log it and carry on."""
    ran = {}

    monkeypatch.setattr(app, "setup_logging", lambda: None)
    monkeypatch.setattr(windows, "set_app_id", lambda: None)
    monkeypatch.setattr(app, "acquire_instance", lambda key: object())
    monkeypatch.setattr(app, "start_instance_server", lambda key, on_show: object())
    monkeypatch.setattr(windows, "startup_enabled", lambda: True)

    def refuse(enabled):
        ran["tried"] = True
        raise PermissionError("registry is locked")

    monkeypatch.setattr(windows, "set_startup", refuse)
    monkeypatch.setattr(app.Overlay, "show", lambda self: ran.setdefault("overlay_shown", True))
    monkeypatch.setattr(app.Toolbar, "show_toolbar", lambda self: ran.setdefault("toolbar_shown", True))
    monkeypatch.setattr(app.Tray, "show", lambda self: ran.setdefault("tray_shown", True))

    class FakeSignal:
        def connect(self, slot):
            pass

    class FakeApp:
        aboutToQuit = FakeSignal()

        def __getattr__(self, name):  # setApplicationName, setWindowIcon, setStyleSheet, ...
            return lambda *args, **kwargs: None

        def exec(self):
            return 0

    monkeypatch.setattr(app, "QApplication", lambda argv: FakeApp())

    assert app.main(["screen_draw"]) == 0
    assert ran == {"tried": True, "overlay_shown": True, "toolbar_shown": True, "tray_shown": True}
