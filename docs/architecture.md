# Architecture

Screen Draw is a small PySide6 (Qt 6) application. This document describes what the code does today.

## Module map

```
screen_draw/
├── __main__.py       entry point (`python -m screen_draw`, or run the file directly)
├── __init__.py       version and app name
├── app.py            main(): logging, single instance, wiring, event loop, --self-test
├── overlay.py        Overlay: the full-screen transparent window; modes, mouse, painting
├── toolbar.py        Toolbar: the floating palette that drives the overlay
├── tray.py           Tray: system tray icon and menu
├── icons.py          vector icon painters and pixmap helpers
├── windows.py        the only module that calls Win32 or touches the registry
└── drawing/          no widgets, no OS calls
    ├── tools.py      tool names, colors, widths, constants
    ├── stroke.py     Stroke: pen, geometry, hit testing
    └── document.py   Document: strokes, the stroke in progress, erase, undo, clear
```

Dependencies point one way: `app` → `tray`, `toolbar`, `overlay` → `windows`, `drawing`. `drawing` imports only Qt's
non-widget classes (`QPainterPath`, `QColor`, ...), so it can be tested with no display.

## Application lifecycle (`app.main`)

1. `--version` prints and exits. `--self-test` is handled after Qt starts (see *Self-test*).
2. Set up logging to `%LOCALAPPDATA%\ScreenDraw\screen-draw.log` (rotating, 256 KB) and install an
   `sys.excepthook` that logs uncaught exceptions.
3. Set the Windows AppUserModelID so the taskbar groups the app under its own identity.
4. Create `QApplication` with `setQuitOnLastWindowClosed(False)`: hiding the toolbar must not quit.
5. **Single instance.** `acquire_instance` creates a named `QSharedMemory` segment. Creation is atomic, so only
   one process can win. A losing launch calls `notify_running_instance`, which connects to the winner's
   `QLocalServer` and sends `show`, then exits. The winner's server calls `Toolbar.show_toolbar` for every
   connection. (A second `QLocalServer.listen()` on an existing name *succeeds* on Windows, so the server alone
   cannot decide who is first; this was verified by test.)
6. Build `Overlay`, `Toolbar`, `Tray`. If *Start with Windows* is on, rewrite the registry entry so it points at
   the current location; a failure there is logged and ignored.
7. Show the overlay and toolbar, show the tray icon, run the event loop. `aboutToQuit` hides the tray icon so no
   ghost icon is left behind.

### Self-test

`ScreenDraw.exe --self-test` builds the overlay, toolbar and tray without showing anything, flips the overlay
between modes, reads the real window style back from Windows, and exits 0 on success. `build.ps1` runs it
against the freshly built exe, because the build deletes unused Qt DLLs after PyInstaller and this proves the
result still starts.

## Overlay window

`Overlay` is a frameless, translucent, always-on-top tool window (`Qt.FramelessWindowHint | WindowStaysOnTopHint |
Tool | WindowDoesNotAcceptFocus`, plus `WA_TranslucentBackground` and `WA_ShowWithoutActivating`). It never takes
keyboard focus, so annotating does not pull focus away from the app underneath.

It is sized to the **primary screen** (`screen.geometry()`). It re-fits when that screen's `geometryChanged`
fires or when a different screen becomes primary (`fit_to_screen`).

It owns a `Document`, the current tool, color and pen width (`pen_width`), and the mode flag `drawing`.

## Drawing mode vs. click-through mode

This is the application's central behaviour. `Overlay.set_drawing(enabled)` switches between two states:

| | Drawing | Click-through |
| --- | --- | --- |
| `WS_EX_TRANSPARENT` | cleared | set |
| `WS_EX_LAYERED` | set | set |
| Paint | alpha-1 fill + strokes | strokes only |
| Mouse events | handled (draw / erase) | never delivered; Windows routes them to the window below |
| Cursor | brush ring or crosshair | whatever the app underneath shows |

**Why the alpha-1 fill.** Qt's translucent windows are Windows *layered* windows with per-pixel alpha. Windows
lets mouse input fall through pixels whose alpha is 0, so a fully transparent overlay would pass clicks to the
apps below even with `WS_EX_TRANSPARENT` cleared. Painting `QColor(0, 0, 0, 1)` over the whole surface keeps it
catching input while being visually indistinguishable from nothing. (This is the design the project was built on;
the automated tests check that the fill is painted, and that Windows hit-tests the overlay in draw mode, but they
cannot send a real click, so "alpha 0 would pass the click through" has not been re-verified independently.)

**Switching.** `set_drawing` does nothing if the mode is unchanged; otherwise it discards a half-drawn stroke,
applies the window style, repaints and emits `drawing_changed`. The toolbar and tray listen to that signal, so
all three always agree. Finished strokes are never touched by a mode switch. `showEvent` re-applies the current
mode every time the window is shown, because the native window can be recreated.

**The style change** is `windows.set_click_through(hwnd, on)`: read the extended style, set/clear
`WS_EX_TRANSPARENT` (always keeping `WS_EX_LAYERED`), write it, read it back, and return whether it matches. The
call has explicit `argtypes`/`restype`. If it fails, the overlay logs an error instead of silently claiming a
state it is not in. On other operating systems the overlay uses Qt's `WindowTransparentForInput` flag instead
(untested).

**You cannot get stuck.** Hiding the toolbar (`Toolbar.hide_to_tray`) leaves draw mode first, and choosing
*Draw mode* from the tray shows the toolbar first, so the overlay is never left capturing input with no visible
control to release it.

## Mouse input

Only the left button draws. In draw mode:

- **press**: eraser → `Document.begin_erase()` then `erase_at`; any other tool → `Document.begin(...)`.
- **move** (left button held): eraser → `erase_at`; otherwise `Document.extend`.
- **release**: `Document.finish()` commits the stroke.

The overlay calls `update()` after each change; painting is a full repaint of the overlay surface.

## Drawing engine (`screen_draw/drawing`)

**Stroke.** `tool`, `color`, `width`, `points`. Freehand tools (pen, highlighter) store every point; shapes (line,
arrow, rectangle, ellipse) store the start and the current end. The `QPainterPath` is built lazily and cached;
`append_point` extends it in place and `set_end` invalidates it, so a long freehand stroke is not rebuilt on every
repaint. The highlighter is the pen at 4× width and alpha 90, drawn as one path so overlaps within a stroke do
not darken. Arrow heads are two segments at ±150° whose length is `max(12, 4 × width)`. A stroke compares by
identity.

**Empty strokes.** A line, arrow, rectangle or ellipse that is clicked without dragging paints nothing (Qt
collapses the zero-length path). `Document.finish` drops these, so they are not recorded and do not consume an
undo step. Freehand clicks leave a dot.

**Eraser.** `Stroke.hit(point)` tests the point against the stroke's outline widened by the pen width plus the
eraser radius (10 px), using a cached `QPainterPathStroker` result. Shapes are hit on their outline, not their
interior. One eraser drag is one undo step, and nothing is recorded when the drag touches no stroke.

**Undo.** `Document` pushes a copy of the stroke *list* (not the strokes) before every change: finishing a stroke,
the first hit of an eraser drag, and clear. `undo()` pops one. There is no redo. History is unbounded.

## Toolbar

A frameless, translucent, topmost tool window with a rounded panel, a drop shadow, a draggable grip, the mode
toggle, seven tool buttons, seven color swatches, three size buttons and undo / clear / hide / quit. Icons are
vector painters in `icons.py`, rendered at the primary screen's device pixel ratio and tinted with the current ink
color. Picking a tool turns draw mode on; picking a color while the eraser is active switches back to the pen.
If a screen change leaves the toolbar outside the visible area, `show_toolbar` moves it back.

## Tray

`QSystemTrayIcon` with a menu: show/hide toolbar, *Draw mode* (checkable, mirrors the overlay), clear all, *Start
with Windows* (checkable), quit. Left-click toggles the toolbar. If writing the startup entry fails, the error is
logged and the checkbox is reset to the real state.

## Windows integration (`windows.py`)

| Concern | Mechanism |
| --- | --- |
| Click-through | `GetWindowLongW` / `SetWindowLongW` on `GWL_EXSTYLE`, verified by read-back |
| Taskbar identity | `SetCurrentProcessExplicitAppUserModelID("1apex.ScreenDraw")` |
| Start with Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `Screen Draw` |
| Launch command | packaged: the exe; from source: `pythonw.exe <package>\__main__.py` |

The module imports on any OS; its Win32 functions only work on Windows.

## DPI and monitors

Qt 6 enables per-monitor DPI awareness, and the code uses device-independent coordinates with a
`devicePixelRatio`-aware icon renderer. Only the primary screen is covered. DPI changes at runtime and mixed-DPI
multi-monitor layouts have not been tested.

## Current technical limitations

- Primary monitor only.
- Full-surface repaint on every change; fine at hand-drawing rates, not profiled for very long sessions.
- Unbounded undo history; no redo.
- No persistence of drawings or settings (there are no settings).
- Topmost-window ordering is best effort; exclusive-fullscreen apps win.
- Behaviour above elevated (administrator) windows is untested.
