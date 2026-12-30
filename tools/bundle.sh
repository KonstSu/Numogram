#!/bin/sh
# Builds target/Numogram.app, signed for this Mac only.
set -e
cd "$(dirname "$0")/.."
cargo build --release
app="target/Numogram.app"
if pgrep -f "$PWD/$app/Contents/MacOS/" > /dev/null; then echo "Quit Numogram first."; exit 1; fi
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/numogram "$app/Contents/MacOS/"
cp assets/icon.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>local.numogram</string>
  <key>CFBundleName</key><string>Numogram</string>
  <key>CFBundleExecutable</key><string>numogram</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>Numogram Notebook</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Owner</string>
    <key>LSItemContentTypes</key><array><string>local.numogram.notebook</string></array>
  </dict></array>
  <key>UTExportedTypeDeclarations</key><array><dict>
    <key>UTTypeIdentifier</key><string>local.numogram.notebook</string>
    <key>UTTypeDescription</key><string>Numogram Notebook</string>
    <key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
    <key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>numogram</string></array></dict>
  </dict></array>
</dict></plist>
P
codesign --force --sign - "$app"
echo "$app"
