# Improvement report

Companion to [ENGINEERING_AUDIT.md](ENGINEERING_AUDIT.md), which describes the repository before these changes
(commit `0bdfc14`). Everything below is in the working tree and **uncommitted**; nothing has been pushed, tagged
or released.

Environment used: Windows 11 (10.0.26200), Python 3.13.2, PySide6 6.12.0, pytest 9.2, Ruff 0.17, mypy 2.4.

## 1. Original state

A working, single-file (870-line) PySide6 app with a README and two PowerShell scripts. Every README feature
existed. There were no tests, no CI, no lint configuration, no docs beyond the README, no logging, and no
version number. The audit found no CRITICAL issues, two HIGH issues (unguarded registry write at startup;
overlay not following screen changes) and a set of MEDIUM/LOW items.

## 2. Changes made

**Architecture** (behaviour preserved; see section 3)
- Split `screen_draw.py` into the `screen_draw/` package: `drawing/` (tools, stroke, document), `overlay.py`,
  `toolbar.py`, `tray.py`, `icons.py`, `windows.py`, `app.py`. Icon painters, QSS, tool set, colors and sizes
  were moved as they were.
- Removed `screen_draw.py`. **Run with `python -m screen_draw`** (or run `screen_draw/__main__.py` directly).
- Added `__version__` (`0.1.0`, a placeholder for the maintainer to confirm) and `--version`.

**Bugs and reliability fixes**
| Audit ID | Fix | Verified by |
| --- | --- | --- |
| B1 (HIGH) | Startup-entry refresh and the tray toggle catch `OSError`, log it, and carry on; the checkbox is reset to the real state | `test_app.py::test_startup_refresh_failure_does_not_prevent_launch`, `test_modes.py::TestTray` |
| B2 (HIGH) | Overlay refits on `QScreen.geometryChanged` and `primaryScreenChanged`; toolbar is pulled back on screen | `test_modes.py::TestScreenGeometry` (simulated, see section 4) |
| B3 | Strokes that paint nothing (a shape clicked without dragging) are not recorded and take no undo step; this covers line and arrow too | `test_strokes.py` (renders pixels), `test_undo.py`, `test_drawing.py` |
| B4 | Atomic `QSharedMemory` instance lock replaces the racy probe; a later launch retries for up to 2 s to reach a starting copy | `test_app.py`, `test_windows_integration.py` (two real processes) |
| B5 | Accepted sockets are closed (`deleteLater` on disconnect) | by inspection |
| B6 | Strokes compare by identity; eraser removes by identity | `test_eraser.py` |
| B8 | `Overlay.width` renamed `pen_width` (it shadowed `QWidget.width()`) | mypy finding; `test_modes.py`, `test_drawing.py` |
| W1 | Win32 calls have `argtypes`/`restype`, and the style change is read back; failure is logged, not silent | `test_modes.py`, `--self-test`, integration test |
| W2 | Rotating log at `%LOCALAPPDATA%\ScreenDraw\screen-draw.log`; uncaught exceptions are logged | `test_app.py` (path only) |
| P1 | Freehand paths extend incrementally instead of being rebuilt per paint | `test_strokes.py`; benchmark below |
| P3 | Eraser outline is cached per stroke | `test_eraser.py::test_hit_tracks_a_stroke_that_keeps_growing` |

Benchmark (3000-point stroke, keeping the path current after every point): rebuild 542 ms vs incremental 1 ms.
That is the path-building cost only; it was not measured end to end on screen, and the full-surface repaint (P2) is unchanged.

**Packaging**
- `build.ps1`: builds from the package entry point, then runs `ScreenDraw.exe --self-test` and fails if it does not
  exit 0 within 60 s. New `-Package` switch writes `dist\ScreenDraw-<version>-win64.zip` and a `.sha256`.
- `install.ps1`: validates and copies to a side folder before stopping or deleting anything; asks the running copy
  to close before force-stopping; only touches copies inside the install folder; uninstall removes the startup
  entry only if it points at that install, and the log folder only if it holds nothing but log files. New
  `-InstallDir` / `-ShortcutDir` parameters.
- `.gitignore`: tool caches, release artifacts, logs.

**Tooling, CI, docs**
- `pyproject.toml` (pytest + Ruff config), `requirements-dev.txt`, `.github/workflows/tests.yml` (Windows, Python
  3.10 and 3.13: lint, format check, tests).
- README rewritten (problem, features, install, usage, how it works, limitations, troubleshooting, roadmap,
  development); `docs/architecture.md`, `docs/development.md`, `docs/releasing.md`, `CONTRIBUTING.md`,
  `SECURITY.md`, issue templates (bug, feature), PR template.

**Deliberately not done**
- No `utils/settings.py`: the app has no settings.
- No multi-monitor support: it cannot be validated on this machine.
- No new features, no keyboard shortcuts, no redo.
- No mypy in CI (see 5).
- No Linux/macOS CI job: I cannot verify one here and the app is Windows-only.

## 3. Architecture

```
app â”€â”€â–º tray â”€â”€â”
   â”œâ”€â”€â–º toolbar â”€â”€â–º overlay â”€â”€â–º windows   (Win32, registry)
   â””â”€â”€â–º overlay      â”‚  â””â”€â”€â–º drawing/     (Document, Stroke, tools; no widgets)
                     â””â”€â”€â–º icons
```

| Module | Responsibility |
| --- | --- |
| `app.py` | lifecycle: logging, instance lock, wiring, event loop, `--self-test` |
| `overlay.py` | transparent window, drawing/click-through modes, mouse input, painting |
| `toolbar.py` | palette UI; translates clicks into overlay calls |
| `tray.py` | tray icon and menu |
| `icons.py` | vector icon painters |
| `windows.py` | all Win32/registry code; imports on any OS |
| `drawing/` | the stroke model: geometry, hit testing, undo. Testable without a display |

Details: [architecture.md](architecture.md).

**Behaviour changes users could notice** (all intended):
1. A click without dragging using line/arrow/rectangle/ellipse no longer creates an invisible stroke or an undo step.
2. The app writes a log file under `%LOCALAPPDATA%\ScreenDraw`.
3. A second launch within a fraction of a second of the first is now handled correctly instead of starting two copies.
4. `python screen_draw.py` is now `python -m screen_draw`.

## 4. Testing

**Added:** 139 tests in 8 files: strokes 37, modes (overlay, toolbar, tray, screen refit) 34, drawing 20,
eraser 16, app 11, windows 10, undo 9, Windows integration 2.

**Executed:** the full suite, on Windows 11 / Python 3.13: **139 passed, 0 failed, 0 skipped** (about 11 s).
Ruff lint and `ruff format --check` pass. `python -m screen_draw --self-test` passes from source and from the
packaged exe.

**Do the tests detect breakage?** I applied six deliberate mutations (inverted click-through flag, removed
alpha-1 fill, removed the empty-stroke check, removed the one-undo-per-drag flag, inverted the style-bit logic,
disabled incremental path extension); each was caught by at least one test. The code was restored after each.
Separately, a build with `qwindows.dll` deleted made `--self-test` hang rather than exit 0, which `build.ps1`
treats as a failure (after its 60 s timeout).

**What is real Windows and what is not**

| Behaviour | How it was checked | Status |
| --- | --- | --- |
| `WS_EX_TRANSPARENT` is set/cleared on the real overlay HWND | child process, real platform plugin, style read back | **tested** |
| Windows stops hit-testing the overlay in click-through mode and hit-tests it in draw mode | same child, `WindowFromPoint` at a screen point, 5 alternating switches | **tested** |
| Instance lock across two OS processes | two child processes | **tested** |
| Startup registry entry round trip | real registry API under a throwaway key | **tested** |
| Built exe starts, builds all windows, toggles the real style | `--self-test` on the freshly built exe | **tested** |
| install / upgrade / uninstall | run end to end into temporary folders (your real install, shortcut and startup entry were not touched) | **tested** |
| A physical click reaches the app underneath, and a stroke is drawn by a real drag | no automated way; no input is injected | **unverified** (manual checklist in development.md) |
| Overlay resizing on a real resolution / primary-monitor change | simulated by emitting the screen's signal; the display was not changed | **unverified on hardware** |
| Windows 10, mixed-DPI multi-monitor, administrator windows, exclusive-fullscreen apps | not available here | **unverified** |
| Python 3.10 compatibility, and the GitHub Actions workflow itself | only 3.13 was run; the workflow was YAML-validated but has never run | **unverified** until CI runs |
| `install.ps1` on the *default* paths, and Start Menu pinning | the default-path code is the same as the tested path but was not run, to avoid replacing your installed copy | **unverified** |

## 5. Code quality

- **Separation of concerns:** the stroke model, undo and eraser no longer need a widget; Win32 calls live in one
  module; lifecycle is separate from UI.
- **Error handling:** registry failures, failed style changes, a missing `LOCALAPPDATA`, an unwritable log folder,
  and a failed install copy are handled and reported.
- **Maintainability:** identity semantics for strokes, no attribute shadowing a Qt method, type hints on the
  non-Qt-heavy code, docstrings on public classes and functions.
- **Type checking:** mypy was evaluated and **not adopted**. PySide6's stubs reject the short enum names used
  throughout (`Qt.LeftButton`), giving about 50 non-bug errors. Switching to `Qt.MouseButton.LeftButton` style would
  make it usable.
- Ruff rules: E, W, F, I, B, UP, SIM. No rules were disabled or ignored to pass.

## 6. Build and release

Ready: `build.ps1 -Package` produced `dist\ScreenDraw-0.1.0-win64.zip` (69 MB unpacked) with SHA-256
`af1070281e30f25bcbf2cb1c963f17b69fabc18b3a4442e589350872e74a7787`, and the exe passed its self-test. These
artifacts are git-ignored and were **not published**. The checksum is of a local build that was not the final
commit, so it should be regenerated at release time.

Needs a person: choose the version number, run the manual checklist on the build, write release notes, tag, and
publish (all in [releasing.md](releasing.md)). The exe is unsigned, dependency versions are lower-bounded only,
and builds are not bit-for-bit reproducible.

## 7. Remaining issues

- Behaviour above administrator windows is untested (W4); primary monitor only (W5); topmost-ordering limits (W3).
- Full-surface repaint on every update (P2); unbounded undo history and no redo (B7).
- `requirements.txt` is floor-pinned (K3).
- mypy not in use (above). Python 3.10 and CI unverified until the workflow runs.
- `screen_draw.py` is deleted, so any external shortcut or script that ran it by path must change.

## 8. Recommended next steps

1. Review and commit the working tree (suggested split: package refactor + tests; tooling and CI; docs; build
   scripts), push, and confirm the Actions run is green on both Python versions.
2. Run the manual click-through checklist on the built exe, ideally on a second monitor and at 125%/150% scaling,
   then decide on `0.1.0` and cut a first release.
3. Test a real display change and an elevated window; fix or document what you find.
4. Move to fully qualified Qt enums and turn on mypy.
5. Then features: global hotkey, copy/save the annotated screen, text tool, multi-monitor (each needs a decision on
   how to validate it first).
