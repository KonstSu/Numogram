#!/bin/sh
# Builds target/CalcCraft.app, signed for this Mac only.
set -e
cd "$(dirname "$0")/.."
cargo build --release
app="target/CalcCraft.app"
if pgrep -f "$PWD/$app/Contents/MacOS/" > /dev/null; then echo "Quit CalcCraft first."; exit 1; fi
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/calccraft "$app/Contents/MacOS/"
cp assets/icon.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>local.calccraft</string>
  <key>CFBundleName</key><string>CalcCraft</string>
  <key>CFBundleExecutable</key><string>calccraft</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign --force --sign - "$app"
echo "$app"
