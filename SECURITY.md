# Security policy

## Reporting a vulnerability

Please report security problems privately rather than in a public issue: use the repository's **Security** tab →
**Report a vulnerability** if it is available. If it is not, open an issue that says only that you have a security
report and asks for a private way to send it, with no details. Include the version (`python -m screen_draw --version`), your Windows version,
and steps to reproduce.

This is a one-person hobby project, so there is no guaranteed response time, but reports are read.

## What the application does that is relevant to security

- Runs with the current user's rights; it never asks for administrator rights. `install.ps1` writes only to
  `%LOCALAPPDATA%\Programs\ScreenDraw`, the current user's Start Menu, and `HKCU`.
- Opens a per-user local pipe/socket and a shared-memory name (`screen-draw-<user>`) so a second launch can ask the
  first to show its toolbar. The only message it accepts is a connection, which shows the toolbar.
- Writes a log to `%LOCALAPPDATA%\ScreenDraw\screen-draw.log`. It records start-up, warnings and tracebacks, not
  drawings or screen contents.
- Makes no network connections and collects no data.
- Does not capture, save, or transmit what is on the screen.

## Supported versions

Only the latest commit on `main` and the latest release are supported.
