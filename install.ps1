# Installs the built app for the current user (no admin needed):
#   - copies dist\ScreenDraw to %LOCALAPPDATA%\Programs\ScreenDraw
#   - adds a "Screen Draw" Start Menu shortcut (right-click it to pin to taskbar)
# Run with -Uninstall to remove it again, including the "Start with Windows" entry and the log.
# Nothing is stopped or deleted until the new files are known to be good, and only the copy
# installed at -InstallDir is ever stopped or removed.
#
#   -InstallDir   where to install (default: %LOCALAPPDATA%\Programs\ScreenDraw)
#   -ShortcutDir  where to put the shortcut (default: your Start Menu Programs folder)
param(
    [switch]$Uninstall,
    [string]$InstallDir = $(Join-Path $env:LOCALAPPDATA "Programs\ScreenDraw"),
    [string]$ShortcutDir = [Environment]::GetFolderPath("Programs")
)
$ErrorActionPreference = "Stop"

if (-not $InstallDir) { throw "No install location: LOCALAPPDATA is not set and -InstallDir was not given." }

$source = Join-Path $PSScriptRoot "dist\ScreenDraw"
$target = $InstallDir
$staging = "$target.new"
$shortcut = Join-Path $ShortcutDir "Screen Draw.lnk"
$logDir = Join-Path $env:LOCALAPPDATA "ScreenDraw"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

# Ask a running copy from the install folder to close (its tray icon goes away cleanly);
# force-stop only if it won't. Copies running from elsewhere are left alone.
function Stop-ScreenDraw {
    $running = @(Get-Process ScreenDraw -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($target, [StringComparison]::OrdinalIgnoreCase) })
    if (-not $running) { return }
    $running | ForEach-Object { [void]$_.CloseMainWindow() }
    $running | Wait-Process -Timeout 3 -ErrorAction SilentlyContinue
    $running | Where-Object { -not $_.HasExited } | Stop-Process -Force
    Start-Sleep -Milliseconds 300
}

if ($Uninstall) {
    Stop-ScreenDraw
    if (Test-Path $target) { Remove-Item $target -Recurse -Force }
    if (Test-Path $shortcut) { Remove-Item $shortcut -Force }
    # Remove the startup entry only if it points at this install.
    $startup = (Get-ItemProperty -Path $runKey -Name "Screen Draw" -ErrorAction SilentlyContinue)."Screen Draw"
    if ($startup -and $startup.Contains($target)) {
        Remove-ItemProperty -Path $runKey -Name "Screen Draw"
    }
    # The log folder only ever holds the app's own log files; leave it alone if anything else is in it.
    if ((Test-Path $logDir) -and -not (Get-ChildItem $logDir -File | Where-Object { $_.Name -notlike "screen-draw.log*" }) `
            -and -not (Get-ChildItem $logDir -Directory)) {
        Remove-Item $logDir -Recurse -Force
    }
    Write-Host "Screen Draw uninstalled."
    return
}

if (-not (Test-Path (Join-Path $source "ScreenDraw.exe"))) {
    throw "No build found. Run .\build.ps1 first."
}

# Copy to a side folder first, so a failed copy leaves the current install untouched.
if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
Copy-Item $source $staging -Recurse
if (-not (Test-Path (Join-Path $staging "ScreenDraw.exe"))) {
    Remove-Item $staging -Recurse -Force
    throw "Copy was incomplete; the existing install was not touched."
}

Stop-ScreenDraw
if (Test-Path $target) { Remove-Item $target -Recurse -Force }
Move-Item $staging $target

New-Item -ItemType Directory -Force $ShortcutDir | Out-Null
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = Join-Path $target "ScreenDraw.exe"
$link.WorkingDirectory = $target
$link.Description = "Draw on top of anything on your screen"
$link.Save()

Write-Host "Installed to $target"
Write-Host "Start Menu shortcut: $shortcut"
