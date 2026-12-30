# Screen Draw in Rust

A rewrite of the Python app in this repository, aimed at Windows and macOS. It is an **alpha**: on Windows it does
everything the Python app does and a little more, but few people have used it. The Python app is unchanged and is still
the one to install.

```bash
cargo run --release
```

The first build takes a few minutes. The result is one file, `target/release/ScreenDraw.exe`, that needs no installing.

On a Mac, `bash package-mac.sh` makes `target/Screen Draw.app` for Apple and Intel Macs. It is not signed by a registered
developer, so a downloaded copy is blocked at first: allow it under System Settings > Privacy & Security.

## What it does

- **Tools:** pen, fading ink, highlighter, line, arrow, rectangle, ellipse, eraser, 7 colors, 3 sizes, undo, clear.
- **New: fading ink** disappears by itself after about 2 seconds, in the order it was drawn. Undo skips it.
- **New: Ctrl+Alt+D** switches draw mode on and off from any app.
- **New look:** a glass toolbar that blurs what is behind it, with animated buttons and ink.
- Tray icon with a menu, a single running copy, optional start with Windows, tooltips, brush-sized cursor.

It covers the primary screen only, like the Python app. Overlapping strokes of the highlighter no longer get darker.

Both versions use the same "start with Windows" entry, so turning it on in one replaces the other. They can run at the
same time, which is only confusing: quit one first.

Problems are logged to `%LOCALAPPDATA%\ScreenDraw\screen-draw.log` (`~/Library/Application Support/ScreenDraw` on macOS).

`--version` prints the version, `--self-test` checks that this computer can run the app, and `--exit-after <seconds>`
makes it quit by itself.

## Numbers

Windows 11, Intel Iris Xe, 100% scaling, December 2026.

| | Python app | Rust |
| --- | --- | --- |
| Size on disk | 70 MB folder | 2.8 MB, one file |
| Start-up, warm | about 0.6 s | about 0.25 s |
| Memory (working set / private) | 90 / 41 MB | 107 / 97 MB |
| CPU when idle | none measurable | none measurable |

Start-up is not measured identically: for Python it is when both windows are visible, for Rust when its graphics are
ready, just before the first frame. **Memory is not a reason to switch**: this version uses more, not less.

## Checked

- `cargo test`: every tool, erasing, undo, fading, toolbar layout, animations coming to rest (so nothing runs when
  idle), the shader, icons, the log, the startup entry (in a throwaway registry key), and the single-copy rule.
- `python tests/desktop_probe.py <exe>` on a real Windows desktop: every tool leaves the right pixels on the screen,
  clicks go to the app underneath or to the overlay as they should, hide, second launch, hotkey, tray click and quit
  work, and the app never takes focus. It needs Pillow, and about 45 seconds without touching the computer.
- The macOS code passes `cargo clippy --target aarch64-apple-darwin`.
- `.github/workflows/rust.yml` is set up to build and test on Windows and macOS, package the Mac app, run its self-test
  and take a screenshot of it. It has not run yet.

## Not checked

- **macOS has never been run**, only type-checked. Click-through, glass, staying on top and the menu bar icon all need
  a real Mac.
- The desktop test posts messages to the app instead of using real input. Real key presses, the tray menu, touch, and
  how drawing and dragging feel need a person.
- Windows 10, other graphics cards, display scaling above 100%, several monitors, a real change of resolution.

## Known gaps

- The Windows blur uses `SetWindowCompositionAttribute`, which Microsoft does not document. The documented effect turns
  flat whenever a window is not active, and this toolbar never is. If the call fails, the toolbar loses its blur.
- The hotkey can't be changed. If another app already has it, that is logged and everything else works.
- On macOS there are no tooltips, a second launch does not show the toolbar, and clicking the toolbar may take focus
  from the app in front; avoiding that needs a native panel.
- There is no installer.

## Layout

| File | Role |
| --- | --- |
| `main.rs` | windows, input, frame pacing, what each button does |
| `tray.rs`, `log.rs` | tray icon, its menu and the hotkey; the log file |
| `platform/` | everything specific to Windows or macOS, behind the same functions |
| `gpu.rs`, `shader.wgsl`, `shape.rs` | one shader that draws every shape, and a CPU copy of it for icons and tests |
| `ink.rs`, `toolbar.rs`, `icons.rs`, `anim.rs` | drawing, toolbar and springs; no window or GPU, so testable anywhere |
