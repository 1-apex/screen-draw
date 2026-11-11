# Engineering audit

Snapshot of the repository at commit `0bdfc14` ("Document tray usage and Windows app install"),
taken before any of the changes described in [IMPROVEMENT_REPORT.md](IMPROVEMENT_REPORT.md).

**How this was produced.** Every file in the repository was read (`screen_draw.py`, `build.ps1`,
`install.ps1`, `tools/make_icon.py`, requirements, README, `.gitignore`). Where a finding says
*verified*, I reproduced it by running the code (offscreen Qt, Python 3.13, PySide6 6.12, Windows 11).
Where it says *by inspection*, I only read the code and did not reproduce the failure.

Severity: **CRITICAL** data loss / crash / major functional failure Â· **HIGH** important
reliability or correctness issue Â· **MEDIUM** maintainability or quality Â· **LOW** optional refinement.

There are no CRITICAL findings. The application works; its core behaviour (draw mode vs. click-through)
is sound.

## 1. Current architecture

One file, `screen_draw.py` (870 lines), with these parts:

| Part | Lines | Responsibility |
| --- | --- | --- |
| Constants | 51-70 | Tool names, colours, widths, Win32 style flags |
| `Stroke` | 73-132 | One drawn item: pen, `QPainterPath` construction, path cache, eraser hit-test |
| Icon functions | 135-362 | ~15 `QPainter` vector drawings plus pixmap/icon helpers |
| `Overlay` | 364-530 | Full-screen translucent widget: owns the strokes, the undo history, the active tool, the mode (draw / click-through), mouse handling, painting, the Win32 click-through toggle |
| Styles | 532-584 | QSS for the toolbar |
| `Toolbar` | 587-755 | Draggable vertical palette, drives the overlay |
| Startup / launch | 758-783 | `HKCU\...\Run` registry entry |
| `Tray` | 786-829 | `QSystemTrayIcon` and menu |
| `main()` | 832-866 | AppUserModelID, single-instance probe, wiring, event loop |

Data flow: `Toolbar` buttons call methods on `Overlay`; `Overlay` emits `drawing_changed`, which the
toolbar and tray listen to. The overlay and toolbar are separate top-level windows, both
`WindowStaysOnTopHint`; the overlay is also `WindowDoesNotAcceptFocus` and `WA_ShowWithoutActivating`.

Mode switching:

* **Click-through** (draw mode off): `WS_EX_LAYERED | WS_EX_TRANSPARENT` is set on the overlay's HWND, so
  the window is skipped by mouse hit-testing. Existing strokes keep painting.
* **Drawing** (draw mode on): `WS_EX_TRANSPARENT` is cleared, and `paintEvent` fills the surface with
  alpha 1, because fully transparent pixels of a layered window are not hit-testable on Windows.

Persistence: none. There is no settings file, no saved drawings. (So there is no "invalid
configuration" failure mode to handle, and the suggested `utils/settings.py` would be an abstraction
without a use.)

## 2. Strengths

* Small, readable, and every feature in the README exists in the code.
* The alpha-1 catch layer is the correct way to get a hit-testable, visually invisible layered window.
* The overlay never takes focus, so drawing does not steal focus from the app being annotated.
* Per-user install (no admin), `HKCU` startup entry, no writes outside `%LOCALAPPDATA%` and `HKCU`.
* Vector icons and `devicePixelRatio`-aware pixmaps; Qt 6 handles per-monitor DPI.
* The toolbar is repositioned if a monitor change left it off-screen (`show_toolbar`).
* Entering click-through mode is forced before the toolbar hides (`hide_to_tray`), so the user cannot
  get stuck behind an invisible, input-capturing overlay.

## 3. Architectural weaknesses

| ID | Sev | Finding |
| --- | --- | --- |
| A1 | MEDIUM | Everything in one module. The stroke model, undo logic and Win32 calls are only reachable through a `QWidget`, so none of it can be unit-tested without building the GUI. |
| A2 | MEDIUM | Undo/eraser/clear logic lives inside `Overlay` next to input handling and painting. |
| A3 | MEDIUM | Win32 code (`ctypes`, `winreg`) is interleaved with widget code behind `sys.platform` checks. |
| A4 | LOW | `tools/make_icon.py` imports a private function (`screen_draw._pixmap`). |

## 4. Potential bugs

| ID | Sev | Finding | Status |
| --- | --- | --- | --- |
| B1 | HIGH | `main()` calls `set_startup(True)` unguarded when the startup entry exists. If the registry write raises `OSError` (locked-down policy, AV), the app dies before showing anything. The tray's *Start with Windows* toggle has the same unguarded call inside a Qt slot. | by inspection |
| B2 | HIGH | The overlay's geometry is set once in `__init__`. A resolution or primary-monitor change leaves it covering the old rectangle, so part of the screen cannot be drawn on (or, shrinking, the overlay overhangs). No `geometryChanged` / `primaryScreenChanged` handling. | by inspection |
| B3 | MEDIUM | Clicking without dragging with the rectangle, ellipse, line or arrow tool appends a stroke that paints nothing **and** pushes an undo snapshot. The user sees nothing drawn, and the next Undo appears to do nothing. (Initially found for rectangles; rendering all tools to an image later showed line and arrow are affected too.) | **verified** |
| B4 | MEDIUM | Single-instance check races: two launches within ~300 ms both fail the probe and both start. `listen()`'s result is never checked. (Correction after implementation: I expected the second `listen()` to fail on a taken name; a test showed it **succeeds** on Windows, so a failed `listen()` cannot be used to detect the race. The fix uses an atomic `QSharedMemory` lock instead.) | race by inspection; `listen()` behaviour **verified** |
| B5 | LOW | Sockets accepted in `newConnection` (`server.nextPendingConnection()`) are discarded but not closed, so they live until the server is destroyed. | by inspection |
| B6 | LOW | Eraser does `[s for s in strokes if s not in hits]`, which uses the dataclass `__eq__` (deep comparison of colour, point lists and cached paths) rather than identity. Two identical strokes compare equal. | **verified** (`a == b` is `True`) |
| B8 | MEDIUM | `Overlay.width` was assigned as an `int` attribute, shadowing `QWidget.width()` on that instance. Nothing called `width()` on it today, but any Python code that did would have crashed. Found by running mypy after the refactor, not during the initial read. | **verified** (mypy) |
| B7 | LOW | The undo history is an unbounded list of full copies of the stroke list: O(n^2) references after n strokes. Not a problem at human drawing scale; noted only. | by inspection |

## 5. Windows-specific risks

| ID | Sev | Finding |
| --- | --- | --- |
| W1 | MEDIUM | `GetWindowLongW` / `SetWindowLongW` are called without `argtypes`/`restype` and their return values are not checked. A failed call (invalid HWND) is silent, so the UI would claim click-through while the window still blocks input. |
| W2 | MEDIUM | No logging. `build.ps1` builds with `--windowed`, so any traceback goes nowhere; a crash on a user's machine leaves no evidence. |
| W3 | LOW | Always-on-top does not beat exclusive-fullscreen apps or other topmost windows that are re-raised. This is inherent to the approach; it should be documented, not "fixed". |
| W4 | LOW | Windows with higher integrity (elevated apps) can be drawn over, but this has not been tested, and the behaviour of click-through into them is unverified. |
| W5 | LOW | Only the primary screen is covered. This is a documented product decision (README, scope), not a defect. Mixed-DPI multi-monitor setups are untested. |

## 6. Performance concerns

Not benchmarked at audit time; both items are by inspection and are re-measured in the improvement report.

| ID | Sev | Finding |
| --- | --- | --- |
| P1 | MEDIUM | While drawing, `current.path()` rebuilds the full `QPainterPath` from every point on every paint, so a long freehand stroke costs O(n) per mouse move (O(n^2) total). |
| P2 | LOW | Every `update()` repaints the whole screen-sized surface. |
| P3 | LOW | `Stroke.hit` creates a new `QPainterPathStroker` and strokes the path for every stroke on every eraser move. |

## 7. Testing gaps

* No tests at all; no pytest configuration; no CI.
* The stroke geometry, hit testing, undo, and mode logic have no coverage.
* Nothing exercises the actual Win32 style change.

## 8. Documentation gaps

* No architecture or development docs; no troubleshooting section; no contribution guide.
* README says "Built and tested on Windows 10/11"; only Windows 11 has actually been used.
* No version number is exposed anywhere.

## 9. Packaging weaknesses

| ID | Sev | Finding |
| --- | --- | --- |
| K1 | MEDIUM | `build.ps1` deletes Qt DLLs after PyInstaller finishes and never starts the result. A trim that removes something needed would ship a broken app unnoticed. |
| K2 | MEDIUM | `install.ps1` force-kills running `ScreenDraw` processes *before* checking that a build exists, so a failed install still closes the user's running app. It also deletes the existing install before copying, with no rollback if the copy fails. (No user data lives in the install folder, so this is a robustness issue, not data loss.) |
| K3 | LOW | Build dependencies are floor-pinned only (`PySide6>=6.6`); builds are not reproducible across time. |
| K4 | LOW | No release procedure, checksum, or version stamp. |
| K5 | LOW | `install.ps1` derives its target from `$env:LOCALAPPDATA` without checking that it is set. |

## 10. Prioritised recommendations

1. **HIGH** B1, B2: guard registry writes; follow screen geometry changes.
2. **MEDIUM** A1-A3: split the model (strokes, undo, eraser) out of the widget and isolate Win32 calls, so both are testable. Keep behaviour identical.
3. **MEDIUM** Add pytest tests for the model and for the mode logic; add one real-Windows integration test for the click-through style.
4. **MEDIUM** B3, B4, W1, W2: discard degenerate shapes, harden single-instance, check Win32 return values, add a crash log.
5. **MEDIUM** K1, K2: add a post-build smoke test; make install validate before it stops or deletes anything.
6. **MEDIUM** Add Ruff, CI on Windows, dev docs, architecture docs, contributing and security files.
7. **LOW** P1, P3, B5-B7, K3-K5, versioning, release process.

Not recommended: a settings layer (nothing to configure), multi-monitor support (cannot be validated
in a single-monitor environment), and new features. The roadmap items in the README stay roadmap items.
