"""Drawing mode vs. click-through mode, and the toolbar/tray state that follows it.

The Win32 call is replaced by a recorder (see `click_through_calls` in conftest.py), so these tests
prove what the overlay asks Windows for, not what Windows does. The real thing is covered by
test_windows_integration.py.
"""

import logging

import pytest
from PySide6.QtCore import QEvent, QPointF, QRect, Qt
from PySide6.QtGui import QColor, QGuiApplication, QMouseEvent
from PySide6.QtWidgets import QApplication

from screen_draw import windows
from screen_draw.drawing.tools import COLORS, ELLIPSE, ERASER, HIGHLIGHTER, PEN, WIDTHS
from screen_draw.overlay import Overlay
from screen_draw.toolbar import Toolbar
from screen_draw.tray import Tray


def mouse(widget, kind, pos, button=Qt.LeftButton, buttons=Qt.LeftButton):
    event = QMouseEvent(kind, QPointF(*pos), QPointF(*pos), button, buttons, Qt.NoModifier)
    QApplication.sendEvent(widget, event)


def alpha_at(widget, x, y):
    return widget.grab().toImage().pixelColor(x, y).alpha()


class TestOverlayModes:
    def test_starts_in_click_through_mode(self, overlay):
        assert overlay.drawing is False

    def test_entering_draw_mode_stops_click_through(self, overlay, click_through_calls):
        overlay.set_drawing(True)
        assert overlay.drawing is True
        assert click_through_calls[-1][1] is False

    def test_leaving_draw_mode_restores_click_through(self, overlay, click_through_calls):
        overlay.set_drawing(True)
        overlay.set_drawing(False)
        assert overlay.drawing is False
        assert click_through_calls[-1][1] is True

    def test_setting_the_same_mode_again_does_nothing(self, overlay, click_through_calls):
        seen = []
        overlay.drawing_changed.connect(seen.append)
        overlay.set_drawing(False)
        assert click_through_calls == [] and seen == []
        overlay.set_drawing(True)
        overlay.set_drawing(True)
        assert len(click_through_calls) == 1 and seen == [True]

    def test_every_change_is_announced_once(self, overlay):
        seen = []
        overlay.drawing_changed.connect(seen.append)
        for enabled in (True, False, True, False):
            overlay.set_drawing(enabled)
        assert seen == [True, False, True, False]

    def test_rapid_toggling_always_ends_in_the_requested_state(self, overlay, click_through_calls):
        for i in range(101):
            overlay.set_drawing(i % 2 == 0)
        assert overlay.drawing is True  # 101 toggles starting with True
        assert click_through_calls[-1][1] is False
        assert len(click_through_calls) == 101
        # every call alternates, so the window never got stuck in one state
        states = [on for _, on in click_through_calls]
        assert states == [i % 2 != 0 for i in range(101)]

    def test_the_requested_state_is_applied_to_the_overlays_own_window(self, overlay, click_through_calls):
        overlay.set_drawing(True)
        assert click_through_calls[-1][0] == int(overlay.winId())

    def test_showing_the_window_applies_the_current_mode(self, overlay, click_through_calls):
        overlay.show()
        assert click_through_calls[-1][1] is True
        overlay.hide()
        overlay.set_drawing(True)
        overlay.show()
        assert click_through_calls[-1][1] is False
        overlay.hide()

    def test_a_failed_style_change_is_logged(self, overlay, monkeypatch, caplog):
        monkeypatch.setattr(windows, "set_click_through", lambda hwnd, on: False)
        with caplog.at_level(logging.ERROR):
            overlay.set_drawing(True)
        assert "click-through" in caplog.text

    def test_other_platforms_use_the_qt_transparent_for_input_flag(self, overlay, monkeypatch):
        monkeypatch.setattr(windows, "IS_WINDOWS", False)
        overlay.set_drawing(True)
        assert not overlay.windowFlags() & Qt.WindowTransparentForInput
        overlay.set_drawing(False)
        assert overlay.windowFlags() & Qt.WindowTransparentForInput
        overlay.hide()


class TestInputPerMode:
    def test_mouse_is_ignored_in_click_through_mode(self, overlay):
        overlay.setGeometry(0, 0, 300, 300)
        mouse(overlay, QEvent.MouseButtonPress, (10, 10))
        mouse(overlay, QEvent.MouseMove, (50, 50), Qt.NoButton)
        mouse(overlay, QEvent.MouseButtonRelease, (50, 50), buttons=Qt.NoButton)
        assert overlay.doc.strokes == [] and overlay.doc.current is None

    def test_leaving_draw_mode_mid_stroke_drops_that_stroke_only(self, overlay):
        overlay.setGeometry(0, 0, 300, 300)
        overlay.set_drawing(True)
        mouse(overlay, QEvent.MouseButtonPress, (10, 10))
        mouse(overlay, QEvent.MouseMove, (60, 60), Qt.NoButton)
        mouse(overlay, QEvent.MouseButtonRelease, (60, 60), buttons=Qt.NoButton)
        mouse(overlay, QEvent.MouseButtonPress, (100, 100))
        mouse(overlay, QEvent.MouseMove, (150, 150), Qt.NoButton)
        overlay.set_drawing(False)
        mouse(overlay, QEvent.MouseButtonRelease, (150, 150), buttons=Qt.NoButton)
        assert len(overlay.doc.strokes) == 1  # the finished one stays
        assert overlay.doc.current is None

    def test_drawings_stay_when_draw_mode_is_switched_off_and_on(self, overlay):
        overlay.setGeometry(0, 0, 300, 300)
        overlay.set_drawing(True)
        mouse(overlay, QEvent.MouseButtonPress, (10, 10))
        mouse(overlay, QEvent.MouseMove, (60, 60), Qt.NoButton)
        mouse(overlay, QEvent.MouseButtonRelease, (60, 60), buttons=Qt.NoButton)
        for _ in range(5):
            overlay.set_drawing(False)
            overlay.set_drawing(True)
        assert len(overlay.doc.strokes) == 1


class TestPainting:
    """The alpha-1 catch layer is what makes the draw-mode window hit-testable on Windows."""

    def test_draw_mode_paints_a_barely_visible_fill(self, overlay):
        overlay.setGeometry(0, 0, 120, 120)
        overlay.set_drawing(True)
        assert alpha_at(overlay, 5, 5) == 1

    def test_click_through_mode_is_fully_transparent_where_nothing_is_drawn(self, overlay):
        overlay.setGeometry(0, 0, 120, 120)
        assert alpha_at(overlay, 5, 5) == 0

    def test_strokes_are_still_painted_in_click_through_mode(self, overlay):
        overlay.setGeometry(0, 0, 120, 120)
        overlay.set_drawing(True)
        mouse(overlay, QEvent.MouseButtonPress, (10, 60))
        mouse(overlay, QEvent.MouseMove, (100, 60), Qt.NoButton)
        mouse(overlay, QEvent.MouseButtonRelease, (100, 60), buttons=Qt.NoButton)
        overlay.set_drawing(False)
        assert alpha_at(overlay, 50, 60) == 255
        assert alpha_at(overlay, 5, 5) == 0


class TestScreenGeometry:
    def test_fit_to_screen_matches_the_primary_screen(self, overlay, monkeypatch):
        class FakeScreen:
            def geometry(self):
                return QRect(0, 0, 2560, 1440)

        monkeypatch.setattr(QGuiApplication, "primaryScreen", staticmethod(lambda: FakeScreen()))
        overlay.fit_to_screen()
        assert overlay.geometry() == QRect(0, 0, 2560, 1440)

    def test_overlay_refits_when_the_screen_geometry_changes(self, overlay):
        screen = QGuiApplication.primaryScreen()
        overlay.setGeometry(0, 0, 10, 10)  # as if the screen had been a different size
        screen.geometryChanged.emit(screen.geometry())
        assert overlay.geometry() == screen.geometry()


class TestToolbar:
    @pytest.fixture
    def toolbar(self, overlay):
        bar = Toolbar(overlay)
        yield bar
        bar.deleteLater()

    def test_defaults_match_the_overlay(self, toolbar, overlay):
        assert toolbar.tool_buttons[PEN].isChecked()
        assert toolbar.size_buttons[WIDTHS["M"]].isChecked()
        assert toolbar.color_buttons[COLORS[0]].isChecked()
        assert not toolbar.toggle.isChecked()

    def test_the_toggle_button_switches_draw_mode(self, toolbar, overlay):
        toolbar.toggle.click()
        assert overlay.drawing
        toolbar.toggle.click()
        assert not overlay.drawing

    def test_the_toggle_button_follows_changes_made_elsewhere(self, toolbar, overlay):
        overlay.set_drawing(True)
        assert toolbar.toggle.isChecked()
        overlay.set_drawing(False)
        assert not toolbar.toggle.isChecked()

    def test_picking_a_tool_turns_draw_mode_on(self, toolbar, overlay):
        toolbar.tool_buttons[ELLIPSE].click()
        assert overlay.tool == ELLIPSE
        assert overlay.drawing

    def test_picking_a_color_changes_the_ink_but_not_the_mode(self, toolbar, overlay):
        toolbar.color_buttons[COLORS[3]].click()
        assert overlay.color == QColor(COLORS[3])
        assert not overlay.drawing

    def test_picking_a_color_while_erasing_switches_back_to_the_pen(self, toolbar, overlay):
        toolbar.tool_buttons[ERASER].click()
        toolbar.color_buttons[COLORS[1]].click()
        assert overlay.tool == PEN
        assert toolbar.tool_buttons[PEN].isChecked()

    def test_picking_a_color_keeps_the_highlighter(self, toolbar, overlay):
        toolbar.tool_buttons[HIGHLIGHTER].click()
        toolbar.color_buttons[COLORS[1]].click()
        assert overlay.tool == HIGHLIGHTER

    def test_size_buttons_set_the_width(self, toolbar, overlay):
        toolbar.size_buttons[WIDTHS["L"]].click()
        assert overlay.pen_width == WIDTHS["L"]

    def test_hiding_the_toolbar_leaves_draw_mode_first(self, toolbar, overlay):
        toolbar.show()
        overlay.set_drawing(True)
        toolbar.hide_to_tray()
        assert not overlay.drawing
        assert not toolbar.isVisible()

    def test_toggle_visible_round_trips(self, toolbar):
        toolbar.show_toolbar()
        assert toolbar.isVisible()
        toolbar.toggle_visible()
        assert not toolbar.isVisible()
        toolbar.toggle_visible()
        assert toolbar.isVisible()
        toolbar.hide()

    def test_a_toolbar_stranded_off_screen_is_brought_back(self, toolbar):
        toolbar.move(-9000, -9000)
        toolbar.show_toolbar()
        available = QGuiApplication.primaryScreen().availableGeometry()
        assert available.intersects(toolbar.frameGeometry())
        toolbar.hide()


class TestTray:
    @pytest.fixture
    def tray(self, overlay, monkeypatch):
        monkeypatch.setattr(windows, "startup_enabled", lambda: False)
        bar = Toolbar(overlay)
        yield Tray(overlay, bar)
        bar.deleteLater()

    def test_draw_mode_menu_item_follows_the_overlay(self, tray, overlay):
        overlay.set_drawing(True)
        assert tray.draw_action.isChecked()
        overlay.set_drawing(False)
        assert not tray.draw_action.isChecked()

    def test_choosing_draw_mode_shows_the_toolbar_and_starts_drawing(self, tray, overlay):
        tray.toolbar.hide()
        tray.draw_action.setChecked(True)
        assert overlay.drawing
        assert tray.toolbar.isVisible()
        tray.toolbar.hide()

    def test_a_failed_startup_change_puts_the_checkbox_back(self, tray, monkeypatch, caplog):
        def refuse(enabled):
            raise PermissionError("registry is locked")

        monkeypatch.setattr(windows, "set_startup", refuse)
        with caplog.at_level(logging.ERROR):
            tray.startup_action.setChecked(True)
        assert not tray.startup_action.isChecked()
        assert "startup entry" in caplog.text

    def test_a_successful_startup_change_is_kept(self, tray, monkeypatch):
        state = {"on": False}
        monkeypatch.setattr(windows, "set_startup", lambda enabled: state.update(on=enabled))
        monkeypatch.setattr(windows, "startup_enabled", lambda: state["on"])
        tray.startup_action.setChecked(True)
        assert state["on"] and tray.startup_action.isChecked()


def test_the_overlay_class_is_what_the_toolbar_drives(overlay):
    assert isinstance(overlay, Overlay)
