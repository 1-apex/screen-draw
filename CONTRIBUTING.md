# Contributing

Thanks for helping. Screen Draw is a small Windows utility; changes that keep it small and reliable are the best ones.

## Before you start

- For anything bigger than a bug fix, open an issue first so we can agree on the approach.
- Read [docs/architecture.md](docs/architecture.md) and [docs/development.md](docs/development.md).

## Workflow

1. Fork, then create a branch from `main`.
2. Set up as described in [docs/development.md](docs/development.md).
3. Make your change with a test. A bug fix should include a test that fails without the fix.
4. Run what CI runs:
   ```powershell
   python -m ruff check .
   python -m ruff format --check .
   python -m pytest
   ```
5. Open a pull request using the template. Describe what you tested, and be explicit about anything you could not
   test (for example, behaviour that needs a real desktop or a second monitor).

## Guidelines

- Keep drawing logic in `screen_draw/drawing/` free of widgets and OS calls; keep Win32 and registry calls in
  `screen_draw/windows.py`.
- Do not change how draw mode and click-through mode work without reading the *Drawing mode vs. click-through mode*
  section of the architecture doc, and run the manual checklist in the development doc.
- No new dependencies without a clear reason.
- Do not disable lint rules to get a green run; fix the code or explain why the rule does not apply.
- Document only what exists. Do not add README claims for features that are not implemented.

## Reporting bugs

Use the bug report template. For crashes, attach `%LOCALAPPDATA%\ScreenDraw\screen-draw.log`.
For security problems, see [SECURITY.md](SECURITY.md) instead of opening a public issue.
