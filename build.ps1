# Builds the standalone Windows app into dist\ScreenDraw\ScreenDraw.exe, then smoke-tests it.
#
#   .\build.ps1             build + self-test
#   .\build.ps1 -Package    also write dist\ScreenDraw-<version>-win64.zip and a .sha256 file
#
# Exit codes are checked explicitly: with ErrorActionPreference=Stop, Windows
# PowerShell 5.1 aborts on any stderr text from native tools, even warnings.
param([switch]$Package)

Set-Location $PSScriptRoot

python -m pip install --quiet -r requirements.txt -r requirements-build.txt
if ($LASTEXITCODE -ne 0) { throw "pip install failed" }

python tools\make_icon.py assets\icon.ico
if ($LASTEXITCODE -ne 0) { throw "icon generation failed" }

# --onedir starts instantly; --onefile would unpack itself on every launch.
python -m PyInstaller --noconfirm --clean --windowed --onedir `
    --name ScreenDraw --icon assets\icon.ico --paths . screen_draw\__main__.py
if ($LASTEXITCODE -ne 0) { throw "PyInstaller failed" }

# PySide6 bundles Qt parts this app never touches (QML/Quick, PDF, software
# OpenGL, TLS, translations). Dropping them roughly halves the install size.
$qt = "dist\ScreenDraw\_internal\PySide6"
$unused = @(
    "$qt\opengl32sw.dll", "$qt\Qt6Quick.dll", "$qt\Qt6Qml*.dll", "$qt\Qt6Pdf.dll",
    "$qt\Qt6VirtualKeyboard*.dll", "$qt\translations",
    "$qt\plugins\platforminputcontexts", "$qt\plugins\imageformats\qpdf.dll",
    "$qt\plugins\tls", "$qt\plugins\networkinformation",
    "dist\ScreenDraw\_internal\libssl-3-x64.dll", "dist\ScreenDraw\_internal\libcrypto-3-x64.dll"
)
Remove-Item $unused -Recurse -Force -ErrorAction SilentlyContinue
$mb = (Get-ChildItem dist\ScreenDraw -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
Write-Host ("Trimmed build: {0:N0} MB" -f $mb)

# The trim above deletes files after the fact, so prove the result still starts: --self-test
# builds every window and the tray icon without showing them and checks that the real Win32
# click-through switch works. A broken trim fails here instead of on a user's machine.
$exe = Join-Path $PSScriptRoot "dist\ScreenDraw\ScreenDraw.exe"
$test = Start-Process -FilePath $exe -ArgumentList "--self-test" -PassThru
if (-not $test.WaitForExit(60000)) {
    $test.Kill()
    throw "Self-test timed out; the built app does not start."
}
if ($test.ExitCode -ne 0) { throw "Self-test failed with exit code $($test.ExitCode)." }
Write-Host "Self-test passed."

Write-Host "Built dist\ScreenDraw\ScreenDraw.exe - run .\install.ps1 to install it."

if ($Package) {
    $version = (python -c "import screen_draw; print(screen_draw.__version__)").Trim()
    if ($LASTEXITCODE -ne 0 -or -not $version) { throw "could not read the version" }
    $zip = Join-Path $PSScriptRoot "dist\ScreenDraw-$version-win64.zip"
    Remove-Item $zip, "$zip.sha256" -ErrorAction SilentlyContinue
    Compress-Archive -Path "dist\ScreenDraw" -DestinationPath $zip
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    "$hash  $(Split-Path $zip -Leaf)" | Set-Content "$zip.sha256" -Encoding ascii
    Write-Host "Package:  $zip"
    Write-Host "SHA-256:  $hash"
}
