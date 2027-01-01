# Screen Draw

Draw, highlight and annotate directly on top of anything on your screen — then click straight through your drawings to keep working.

Screen Draw puts a transparent, always-on-top canvas over your monitor and gives you a small floating toolbar to control it. Toggle draw mode on to sketch over a video, a slide, code, a website, anything. Toggle it off and your mouse goes back to your apps while the annotations stay visible.

## Download

**[Download the new version for Windows and Mac](https://github.com/1-apex/screen-draw/releases)**. There is nothing to build, and the page explains how to open it.

It is an early version, rewritten in Rust: more tools, a new toolbar and support for several monitors. It is tested on Windows 11, but has hardly been used on a Mac yet. Its code is on the [`rust-prototype`](https://github.com/1-apex/screen-draw/tree/rust-prototype/rust) branch. The rest of this page describes the original Python version, for Windows.

<p align="center">
  <img src="docs/toolbar.png" alt="Screen Draw toolbar: draw mode off (left) and on (right)" height="520">
</p>

> **Demo video:** not published yet. A GIF or video will go here.

## The problem

Annotating a screen usually means taking a screenshot, opening an editor, drawing, and sharing the result — or using a presentation tool that takes over the whole screen. Screen Draw draws on the live screen instead, and, unlike most overlays, it lets you switch back to using the apps underneath without losing what you drew.

## Features

- **Click-through overlay** — with draw mode off, clicks pass to the windows underneath; your drawings stay on screen.
- **Floating toolbar** — compact, vertical, draggable anywhere; always stays above the canvas.
- **Tools** — pen, highlighter, line, arrow, rectangle, ellipse.
- **Stroke eraser** — removes whole strokes it touches, with a ring cursor showing its reach.
- **7 colors and 3 sizes** — icons tint to your current ink color so you always know what you'll draw with.
- **Brush cursor** — a ring the exact size and color of your brush.
- **Undo and clear all** — every stroke, erase and clear can be undone.
- **Lives in the system tray** — hide the toolbar and bring it back from the tray; launching again just re-shows the running copy.
- **Standalone Windows app** — builds to `ScreenDraw.exe` with a Start Menu shortcut you can pin to the taskbar, plus an optional *Start with Windows* toggle.
- **Crisp at any scale** — all icons are drawn as vector art, so they're sharp on high-DPI displays.

<p align="center">
  <img src="docs/tools.png" alt="Pen, highlighter, line, arrow, rectangle and ellipse strokes" width="640">
</p>

## Installation

Screen Draw runs on **Windows**. It has been used on Windows 11; Windows 10 is expected to work but has not been tested.

### Run from source

Requires **Python 3.10+**.

```bash
git clone https://github.com/1-apex/screen-draw.git
cd screen-draw
pip install -r requirements.txt
python -m screen_draw
```

### Install as a Windows app

Build a standalone `ScreenDraw.exe` (no Python needed to run it afterwards) and install it for your user account — no admin rights required:

```powershell
.\build.ps1     # builds dist\ScreenDraw\ScreenDraw.exe and smoke-tests it
.\install.ps1   # copies it to %LOCALAPPDATA%\Programs\ScreenDraw and adds a Start Menu shortcut
```

Then open **Start → Screen Draw**, and to pin it: right-click **Screen Draw** in the Start Menu → **Pin to taskbar**. Clicking the pinned icon while the app is already running simply brings the toolbar back.

To remove it again (including the *Start with Windows* entry):

```powershell
.\install.ps1 -Uninstall
```

> If PowerShell blocks the scripts, run them with `powershell -ExecutionPolicy Bypass -File .\build.ps1` (and the same for `install.ps1`).
>
> The executable is not code-signed, so Windows SmartScreen may warn the first time you run a build from someone else. Building it yourself avoids that.

## Usage

| Toolbar control | What it does |
| --- | --- |
| ⠿ Grip | Drag to move the toolbar |
| Pointer / pen button | Toggle draw mode. Pointer = clicks pass through, pen = drawing |
| Tool buttons | Pick pen, highlighter, line, arrow, rectangle, ellipse or eraser (turns draw mode on) |
| Color swatches | Choose ink color |
| Size dots | Small, medium or large stroke width (highlighter is 4× wider) |
| Undo | Step back one action |
| Trash | Clear everything |
| Down arrow | Hide the toolbar to the tray (drawings stay on screen) |
| Power | Quit |

**Tray icon** — left-click to show or hide the toolbar. Right-click for *Show/Hide toolbar*, *Draw mode*, *Clear all*, *Start with Windows* and *Quit*.

There are **no keyboard shortcuts** yet; everything is on the toolbar or in the tray menu.

## How it works

Two top-level Qt windows: a full-screen transparent **overlay** that holds and paints the strokes, and the small **toolbar**.

- On Windows, the overlay's `WS_EX_TRANSPARENT` extended style is toggled through `ctypes` so it ignores the mouse when draw mode is off. In draw mode it paints an almost-invisible fill (alpha 1) so it can catch clicks across the whole screen.
- Strokes live in a small, GUI-free model (`screen_draw/drawing/`); undo keeps snapshots of the stroke list, and the eraser hit-tests each stroke's outline with `QPainterPathStroker`.
- Only one copy runs: an atomic named lock decides which launch wins, and a local socket lets later launches ask the running copy to show its toolbar.
- *Start with Windows* writes a per-user entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- Errors are written to `%LOCALAPPDATA%\ScreenDraw\screen-draw.log` (the packaged app has no console).

See [docs/architecture.md](docs/architecture.md) for the details.

```
screen_draw/
├── app.py            application lifecycle: logging, single instance, wiring
├── overlay.py        the transparent canvas and its two modes
├── toolbar.py        the floating palette
├── tray.py           system tray icon and menu
├── icons.py          vector icons
├── windows.py        all Win32 / registry code
└── drawing/          GUI-free model: tools, strokes, document with undo
tests/                pytest suite
docs/                 architecture, development, releasing, audit
build.ps1  install.ps1  tools/make_icon.py
```

## Known limitations

- Covers the **primary monitor only**. Multi-monitor support is on the roadmap.
- Drawings are not saved; they last until you clear them or quit.
- No keyboard shortcuts.
- The overlay is a topmost window. It cannot draw above exclusive-fullscreen games or anything else that forces itself above all other windows.
- Whether the overlay behaves correctly above windows running as administrator has not been tested.
- The overlay follows a change of the primary screen's size, but that has only been exercised in automated tests, not on a physical display change. Mixed-DPI multi-monitor setups are untested.
- The click-through fallback for non-Windows platforms (Qt's `WindowTransparentForInput`) exists but is untested; Screen Draw is a Windows tool.

## Troubleshooting

| Problem | What to try |
| --- | --- |
| Nothing appears after launching | Look for the tray icon (it may be in the overflow `^`). Left-click it, or launch the app again: that shows the toolbar. |
| The toolbar is missing or off-screen | Launch the app again, or left-click the tray icon. The toolbar is moved back onto the screen when shown. |
| I can't click anything | Draw mode is on. Click the pointer/pen button on the toolbar, or untick *Draw mode* in the tray menu. |
| *Start with Windows* does not stick | A policy or security tool may be blocking the `HKCU\...\Run` entry. The reason is written to the log. |
| `build.ps1` fails with a self-test error | The trimmed build does not start. Re-run it; if it keeps failing, open an issue with the output. |
| Something crashed | Attach `%LOCALAPPDATA%\ScreenDraw\screen-draw.log` to a bug report. |

## Roadmap

- Global hotkey to toggle draw mode
- Save or copy the annotated screen as an image
- Text tool
- Multi-monitor support

## Development

```powershell
pip install -r requirements-dev.txt
python -m pytest          # tests
python -m ruff check .    # lint
python -m ruff format .   # format
```

See [docs/development.md](docs/development.md) for the full guide and [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request. Releases are described in [docs/releasing.md](docs/releasing.md).

## License

[MIT](LICENSE)
