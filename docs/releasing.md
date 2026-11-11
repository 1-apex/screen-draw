# Releasing

Nothing here publishes anything by itself. The maintainer runs each step and decides when to tag and upload.

The version lives in one place: `__version__` in `screen_draw/__init__.py`. The current value is `0.1.0`;
there is no tag or GitHub release for it yet.

## Checklist

1. **Choose the version** and edit `screen_draw/__init__.py`. Update the roadmap/limitations in the README if they
   changed.
2. **Green checks** on a Windows machine:
   ```powershell
   python -m ruff check . ; python -m ruff format --check . ; python -m pytest
   ```
3. **Build and package**:
   ```powershell
   .\build.ps1 -Package
   ```
   This produces `dist\ScreenDraw-<version>-win64.zip` and `dist\ScreenDraw-<version>-win64.zip.sha256`, and
   refuses to finish if the built exe fails its self-test.
4. **Manual check on the build** (the self-test does not click anything): install it with `.\install.ps1` and walk
   through the checklist in [development.md](development.md#what-the-tests-do-and-do-not-prove). Then
   `.\install.ps1 -Uninstall`.
5. **Verify the checksum** of the file you will upload:
   ```powershell
   (Get-FileHash dist\ScreenDraw-<version>-win64.zip -Algorithm SHA256).Hash.ToLower()
   Get-Content dist\ScreenDraw-<version>-win64.zip.sha256
   ```
   The two must match.
6. **Write the release notes** (below).
7. **Tag and publish** — only when you are ready:
   ```powershell
   git tag v<version>
   git push origin v<version>
   gh release create v<version> dist\ScreenDraw-<version>-win64.zip dist\ScreenDraw-<version>-win64.zip.sha256 --notes-file notes.md
   ```

## Release notes template

```markdown
## Screen Draw <version>

### Changes
- ...

### Install
1. Download `ScreenDraw-<version>-win64.zip` and check it against the SHA-256 below.
2. Unzip, then run `ScreenDraw\ScreenDraw.exe`.
   (To get a Start Menu shortcut, build from source and use `install.ps1`.)

SHA-256: `<hash>`

### Known issues
- The executable is not code-signed; Windows SmartScreen may warn.
- Primary monitor only. No keyboard shortcuts. Drawings are not saved.
- Not tested above administrator windows, on mixed-DPI multi-monitor setups, or on Windows 10.
```

## Not done yet

- Builds are not reproducible bit-for-bit, and dependency versions are only lower-bounded in `requirements.txt`.
  For a release, record `pip freeze` output in the release notes.
- The exe is unsigned.
- There is no CI job that builds the exe or publishes releases; both are manual on purpose.
