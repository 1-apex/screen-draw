"""Windows helpers that can be checked without touching the real desktop or the user's settings."""

import contextlib
import sys
import uuid

import pytest

from screen_draw import windows

windows_only = pytest.mark.skipif(not windows.IS_WINDOWS, reason="needs the Windows registry")


class TestClickThroughStyle:
    BASE = 0x00000008  # WS_EX_TOPMOST, an unrelated bit that must be preserved

    def test_on_sets_transparent_and_layered(self):
        style = windows.click_through_style(self.BASE, True)
        assert style & windows.WS_EX_TRANSPARENT
        assert style & windows.WS_EX_LAYERED

    def test_off_clears_transparent_but_keeps_layered(self):
        style = windows.click_through_style(self.BASE | windows.WS_EX_TRANSPARENT, False)
        assert not style & windows.WS_EX_TRANSPARENT
        assert style & windows.WS_EX_LAYERED

    def test_other_bits_are_untouched(self):
        for on in (True, False):
            assert windows.click_through_style(self.BASE, on) & self.BASE == self.BASE

    def test_applying_twice_changes_nothing(self):
        once = windows.click_through_style(self.BASE, True)
        assert windows.click_through_style(once, True) == once


class TestLaunchCommand:
    def test_packaged_app_launches_its_own_exe(self, monkeypatch):
        monkeypatch.setattr(sys, "frozen", True, raising=False)
        monkeypatch.setattr(sys, "executable", r"C:\Apps\ScreenDraw\ScreenDraw.exe")
        assert windows.launch_command() == r'"C:\Apps\ScreenDraw\ScreenDraw.exe"'

    def test_source_checkout_launches_the_package_with_pythonw(self, monkeypatch):
        monkeypatch.delattr(sys, "frozen", raising=False)
        monkeypatch.setattr(sys, "executable", r"C:\Python\python.exe")
        command = windows.launch_command()
        assert command.startswith('"')
        assert "pythonw.exe" in command
        assert command.rstrip('"').endswith("__main__.py")


@windows_only
class TestStartupEntry:
    """Round-trips through the real registry API, but under a throwaway key, never the real Run key."""

    @pytest.fixture
    def scratch_run_key(self, monkeypatch):
        import winreg

        path = rf"Software\ScreenDrawTests\{uuid.uuid4().hex}"
        winreg.CreateKey(winreg.HKEY_CURRENT_USER, path).Close()
        monkeypatch.setattr(windows, "RUN_KEY", path)
        yield path
        with contextlib.suppress(OSError):
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, path)
        with contextlib.suppress(OSError):
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\ScreenDrawTests")

    def test_enable_then_disable(self, scratch_run_key):
        assert not windows.startup_enabled()
        windows.set_startup(True)
        assert windows.startup_enabled()
        windows.set_startup(False)
        assert not windows.startup_enabled()

    def test_the_entry_holds_the_launch_command(self, scratch_run_key):
        import winreg

        windows.set_startup(True)
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, scratch_run_key) as key:
            value, _ = winreg.QueryValueEx(key, "Screen Draw")
        assert value == windows.launch_command()

    def test_disabling_when_not_enabled_is_harmless(self, scratch_run_key):
        windows.set_startup(False)
        assert not windows.startup_enabled()

    def test_a_missing_key_reads_as_disabled(self, monkeypatch):
        monkeypatch.setattr(windows, "RUN_KEY", rf"Software\ScreenDrawTests\{uuid.uuid4().hex}")
        assert not windows.startup_enabled()
