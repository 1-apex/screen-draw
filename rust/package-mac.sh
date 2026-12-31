#!/bin/bash
# Builds "target/Screen Draw.app" and a zip of it, for both Apple and Intel Macs. Run on a Mac.
set -euo pipefail
cd "$(dirname "$0")"

targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${targets[@]}"
for target in "${targets[@]}"; do
    cargo build --release --locked --target "$target"
done

app="target/Screen Draw.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/ScreenDraw" \
    "target/${targets[0]}/release/ScreenDraw" "target/${targets[1]}/release/ScreenDraw"
cp ../assets/icon.icns "$app/Contents/Resources/"

# Bundle versions may only hold numbers, so "0.2.0-alpha.1" becomes "0.2.0".
version=$(sed -n 's/^version = "\([0-9.]*\).*/\1/p' Cargo.toml | head -1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Screen Draw</string>
<key>CFBundleIdentifier</key><string>com.1apex.screendraw</string>
<key>CFBundleExecutable</key><string>ScreenDraw</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSUIElement</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

# An ad-hoc signature: enough to run on Apple chips, but not to satisfy Gatekeeper after a download.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" target/ScreenDraw-mac.zip
echo "made target/ScreenDraw-mac.zip"
