#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="$PWD/build/desk/installer/ZMarkable Installer.app"
mkdir -p "$app/Contents/MacOS"
bash installer/resources.sh "$app/Contents/Resources"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.zmarkable.installer</string>
<key>CFBundleName</key><string>ZMarkable Installer</string>
<key>CFBundleExecutable</key><string>Installer</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.7.0</string>
<key>CFBundleVersion</key><string>7</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
</dict></plist>
PLIST
swiftc -target arm64-apple-macosx13.0 -module-cache-path "$PWD/build/desk/installer/modules" -O installer/Installer.swift -o "$app/Contents/MacOS/Installer"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
