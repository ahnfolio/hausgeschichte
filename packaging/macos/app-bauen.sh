#!/bin/sh
# Baut Hausgeschichte.app für macOS.
#   packaging/macos/app-bauen.sh            → target/Hausgeschichte.app
#   packaging/macos/app-bauen.sh ~/Applications  → zusätzlich dorthin installieren
# Das Symbol (AppIcon.icns) erzeugt packaging/macos/symbol-bauen.sh aus symbol.svg.
set -eu
cd "$(dirname "$0")/../.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)
APP=target/Hausgeschichte.app

# HG_BINARY: fertiges Programm (z. B. Universal-Build der CI); sonst hier bauen
if [ -z "${HG_BINARY:-}" ]; then
  cargo build --release -p hausgeschichte-app
  HG_BINARY=target/release/hausgeschichte-app
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$HG_BINARY" "$APP/Contents/MacOS/hausgeschichte-app"

cp packaging/macos/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
mkdir -p "$APP/Contents/Resources/Lizenzen"
cp LICENSE packaging/FREMDLIZENZEN.txt crates/gestalt/assets/fonts/OFL.txt "$APP/Contents/Resources/Lizenzen/"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Hausgeschichte</string>
  <key>CFBundleDisplayName</key><string>Hausgeschichte</string>
  <key>CFBundleIdentifier</key><string>io.github.joberndo.hausgeschichte</string>
  <key>CFBundleExecutable</key><string>hausgeschichte-app</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleDevelopmentRegion</key><string>de</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.reference</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Ohne Apple-Konto nur „ad hoc“ signiert. Nötig ist das trotzdem: Eine heruntergeladene App
# ohne gültige Signatur des ganzen Bündels nennt macOS „beschädigt“ und bietet kein Öffnen an.
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"

echo "Gebaut: $APP"
if [ "${1:-}" != "" ]; then
  mkdir -p "$1"
  rm -rf "$1/Hausgeschichte.app"
  cp -R "$APP" "$1/"
  echo "Installiert: $1/Hausgeschichte.app"
fi
