#!/bin/bash
# Builds "Strength DJ.app" in prep/build, with the Player inside for exporting.
set -euo pipefail
cd "$(dirname "$0")/.."

(cd ../player && bun install --frozen-lockfile && bun run build)
cargo build --release

app="build/Strength DJ.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/player"
cp "${CARGO_TARGET_DIR:-target}/release/strength-dj" "$app/Contents/MacOS/"
cp assets/icon.icns "$app/Contents/Resources/"
# Only the Player itself. Tracks come from the collection when exporting.
cp -R ../player/dist/index.html ../player/dist/assets "$app/Contents/Resources/player/"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Strength DJ</string>
  <key>CFBundleDisplayName</key><string>Strength DJ</string>
  <key>CFBundleIdentifier</key><string>dj.strength.prep</string>
  <key>CFBundleExecutable</key><string>strength-dj</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
echo "Built prep/$app"
