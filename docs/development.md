# Development

## Set up

You need Windows, Python 3.10 or newer, and Git. A virtual environment keeps PySide6 (about 600 MB) out of your
global Python:

```powershell
git clone https://github.com/1-apex/screen-draw.git
cd screen-draw
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements-dev.txt
```

`requirements-dev.txt` adds pytest and Ruff to the runtime requirements. Building the exe additionally needs
`requirements-build.txt` (PyInstaller, Pillow); `build.ps1` installs those itself.

## Run

```powershell
python -m screen_draw            # the app
python -m screen_draw --version
python -m screen_draw --self-test; $LASTEXITCODE   # builds everything hidden, checks the click-through switch
```

Running it twice does not start a second copy: the second launch asks the first to show its toolbar. Quit the first
copy (toolbar power button or tray menu) before testing startup behaviour. Logs go to
`%LOCALAPPDATA%\ScreenDraw\screen-draw.log`.

## Tests

```powershell
python -m pytest                         # everything
python -m pytest -m "not windows_desktop" # skip the test that shows a real (invisible) full-screen window
python -m pytest tests/test_eraser.py -v # one file
```

| File | Covers |
| --- | --- |
| `tests/test_strokes.py` | stroke geometry, pen/highlighter appearance, arrow heads, empty strokes, incremental paths |
| `tests/test_eraser.py` | hit reach, erase semantics, one undo step per drag |
| `tests/test_undo.py` | undo and clear on the document |
| `tests/test_drawing.py` | the begin/extend/finish cycle and the overlay's mouse handling with real `QMouseEvent`s |
| `tests/test_modes.py` | drawing vs. click-through, mode transitions, the alpha-1 fill, screen refit, toolbar and tray state |
| `tests/test_windows.py` | style-bit logic, launch command, startup entry round trip (in a throwaway registry key) |
| `tests/test_app.py` | single-instance lock and forwarding, `--version`, startup failure does not block launch |
| `tests/test_windows_integration.py` | **real Windows**, in child processes: the overlay's actual extended style and `WindowFromPoint` result in both modes; cross-process instance lock |

### What the tests do and do not prove

Most tests run on Qt's `offscreen` platform (set in `tests/conftest.py`), so they need no desktop. The overlay's
Win32 call is replaced by a recorder there. Those tests prove *the overlay asks Windows for the right state*.

`test_windows_integration.py` proves more: it starts a child process on the real Windows platform, shows the
overlay, and asks Windows for the overlay's extended style and which window is at a screen point. That checks that
`WS_EX_TRANSPARENT` really is set and cleared, and that Windows really stops hit-testing the overlay in click-through
mode.

Nothing automated sends a physical mouse click. A real click landing in the app underneath is a manual check:

1. Run the app. Put any window (Notepad, a browser) behind the overlay.
2. Pick the pen, draw a stroke, then click the pointer button (draw mode off). The stroke stays.
3. Click a button or text field in the window underneath. It should respond; the stroke stays.
4. Turn draw mode on and click the same spot. Nothing underneath should react.
5. Hide the toolbar to the tray while drawing: draw mode must turn off, and the apps must be clickable.

## Lint and format

```powershell
python -m ruff check .            # lint (add --fix for safe fixes)
python -m ruff format .           # format
python -m ruff format --check .   # what CI runs
```

Configuration is in `pyproject.toml` (line length 110; rules E, W, F, I, B, UP, SIM).

### Type checking

mypy is not configured. It was tried: PySide6's type stubs do not accept the short enum names this code uses
(`Qt.LeftButton` instead of `Qt.MouseButton.LeftButton`), which produced about 50 errors that are not bugs. It
did find one real problem (the overlay's `width` attribute shadowed `QWidget.width()`; now `pen_width`). Moving to
fully qualified enums would make mypy usable; that is a possible future change.

## Build

```powershell
.\build.ps1            # build dist\ScreenDraw\ScreenDraw.exe, trim unused Qt, run --self-test on it
.\build.ps1 -Package   # also write dist\ScreenDraw-<version>-win64.zip and its .sha256
.\install.ps1          # install for the current user
.\install.ps1 -Uninstall
```

`build.ps1` fails if the self-test fails or hangs for 60 seconds. `dist/`, `build/`, `*.zip`, `*.sha256` and
`ScreenDraw.spec` are git-ignored.

`install.ps1` copies the build to a side folder first and only then closes a running copy and swaps folders, so a
failed install leaves the existing one working. It touches only `%LOCALAPPDATA%\Programs\ScreenDraw`, the Start
Menu shortcut, the `HKCU` startup value and the app's own log folder.

## Releasing

See [releasing.md](releasing.md).

## Where things go

- A new drawing behaviour → `screen_draw/drawing/` with a test; keep it free of widgets and OS calls.
- Anything that calls Win32 or the registry → `screen_draw/windows.py`, so the rest stays portable and mockable.
- A new toolbar control → `toolbar.py` (and `icons.py` for its icon), with a state test in `tests/test_modes.py`.
