# Builds target\ScreenDraw.exe for giving to others. Run on Windows.
# Unlike a normal build, it runs on computers without Microsoft's C++ runtime, and the folder names of
# this computer, which often hold the name of its user, are left out.
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
$before = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $flags = @(
        "-Ctarget-feature=+crt-static",
        "--remap-path-prefix=$env:USERPROFILE=~",
        "--remap-path-prefix=$cargo=cargo",
        "--remap-path-prefix=$PSScriptRoot=screen-draw"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    cargo build --release --locked --target x86_64-pc-windows-msvc --target-dir target\package
    if ($LASTEXITCODE) { throw "the build failed" }

    $exe = "target\package\x86_64-pc-windows-msvc\release\ScreenDraw.exe"
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$PSScriptRoot\$exe"))
    foreach ($unwanted in "vcruntime140", $env:USERPROFILE) {
        if ($text.IndexOf($unwanted, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "the program still contains '$unwanted'"
        }
    }
    Copy-Item $exe target\ScreenDraw.exe
    Write-Output "made target\ScreenDraw.exe"
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $before
    Pop-Location
}
