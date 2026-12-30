# Screen Draw in Rust

A rewrite of the Python app in this repository, aimed at Windows and macOS. It is an **alpha**: on Windows it does
everything the Python app does and more, but few people have used it. The Python app is unchanged and is still
the one to install.

```bash
cargo run --release
```

The first build takes a few minutes. The result is one file, `target/release/ScreenDraw.exe`, that needs no installing.

On a Mac, `bash package-mac.sh` makes `target/Screen Draw.app` for Apple and Intel Macs. It is not signed by a registered
developer, so a downloaded copy is blocked at first: allow it under System Settings > Privacy & Security.

## How it works

A small glass pill hangs from the top of the screen and shows the tool and color in use. Point at it and it opens:

- **Pen and highlighter:** 6 colors, any other color, 3 sizes, opacity, and ink that fades by itself.
- **Shapes:** arrow, rectangle, circle, line, and a laser pointer that leaves a short trail.
- **Text:** click where it should go and type. Enter starts a new line, Esc or a click elsewhere finishes.
- **Eraser:** whole strokes, or like a rubber. Undo, "clear all" and a pin that keeps the toolbar open are here too.

Picking a tool starts drawing. The dot on the right switches between drawing and using your apps, and so does clicking
the open tool. The pill closes again as soon as you draw.

**Pull the pill down** and it turns into a disc with the tools around it, which can be anywhere. Drop it near the top of
a screen to turn it back.

| | |
| --- | --- |
| Ctrl+Shift+D (Mac: Cmd+Shift+D) | start or stop drawing, from any app |
| Ctrl+Shift+Space (Mac: Cmd+Shift+Space) | bring the disc to the mouse; press again to send it back up |
| the same, held down | point at a tool and let go to pick it |
| right click while drawing | undo |
| right click on the pill or the tray icon | menu, with "Quit" |

Every monitor can be drawn on, each at its own scale. Drawings on a monitor that is unplugged come back with it.

Both versions use the same "start with Windows" entry, so turning it on in one replaces the other. They can run at the
same time, which is only confusing: quit one first.

Problems are logged to `%LOCALAPPDATA%\ScreenDraw\screen-draw.log` (`~/Library/Application Support/ScreenDraw` on macOS).

`--version` prints the version, `--self-test` checks that this computer can run the app, and `--exit-after <seconds>`
makes it quit by itself.

## Numbers

Windows 11, Intel Iris Xe, two screens at 100% and 125%, December 2026. The Python app only covers the first one.

| | Python app | Rust |
| --- | --- | --- |
| Size on disk | 70 MB folder | 4.2 MB, one file |
| Start-up, warm | about 0.6 s | 0.3 to 0.5 s |
| Memory (working set / private) | 90 / 41 MB | 130 / 117 MB |
| CPU when idle | none measurable | none measurable |

Start-up is not measured identically: for Python it is when both windows are visible, for Rust when its graphics are
ready, just before the first frame. **Memory is not a reason to switch**: this version uses more, not less.

## Checked

- `cargo test`: every tool, erasing, undo, fading, typing, the layout of pill, disc and options in every direction,
  animations coming to rest (so nothing runs when idle), the shader, icons, letters, the log, the startup entry (in a
  throwaway registry key), and the single-copy rule.
- `python tests/desktop_probe.py <exe>` on a real Windows desktop, with two screens at different scales: the pill opens,
  closes and turns into the disc, every tool leaves the right pixels on the screen, typing works, clicks go to the app
  underneath or to the overlay as they should, hotkeys, hiding and a second launch work. It needs Pillow, moves the mouse
  pointer, and takes a minute without touching the computer.
- The macOS code passes `cargo clippy --target aarch64-apple-darwin`.
- `.github/workflows/rust.yml` builds and tests on Windows and macOS, packages the Mac app, runs its self-test and takes
  screenshots of it.

## Not checked

- **Nobody has used it on a Mac.** GitHub runs the app there for a few seconds, which shows that it starts, but not
  whether clicks pass through, the glass and the notch look right, typing works, or it stays above full-screen apps.
- The desktop test sends messages to the app instead of pressing keys. Real key presses, holding the summon keys, the
  menus, touch, and how drawing and dragging feel need a person.
- Windows 10, other graphics cards, plugging in a monitor while it runs, a real change of resolution.

## Known gaps

- The hotkeys can't be changed. If another app already has one, that is logged and everything else works.
- While you type on Windows, the overlay has the keyboard, and gives it back when you finish. Nothing else takes it.
- On macOS there are no tooltips, and a second launch does not show the toolbar.
- There is no tool that blurs or hides part of the screen.
- There is no installer.

## Layout

| File | Role |
| --- | --- |
| `main.rs` | windows, input, frame pacing, what each button does |
| `tray.rs`, `log.rs` | tray icon, its menu and the hotkey; the log file |
| `platform/` | everything specific to Windows or macOS, behind the same functions |
| `gpu.rs`, `shader.wgsl`, `shape.rs` | one shader that draws every shape, and a CPU copy of it for icons and tests |
| `island.rs`, `ink.rs`, `anim.rs` | the pill and disc, the drawing, and springs; no window or GPU, so testable anywhere |
| `art.rs`, `font.rs`, `icons.rs`, `pane.rs` | 3D icons, letters, the tray icon and cursors, and input of one window |

The 3D icons in `assets/icons` are made by a script, `render.py`, that runs in Blender.
