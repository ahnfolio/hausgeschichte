#!/bin/sh
# Packt target/Hausgeschichte.app (vorher packaging/macos/app-bauen.sh) in ein Abbild zum Öffnen
# per Doppelklick: die App und daneben „Programme“, in das man sie zieht.
#   packaging/macos/dmg-bauen.sh  → target/Hausgeschichte-macos.dmg
set -eu
cd "$(dirname "$0")/../.."
APP=target/Hausgeschichte.app
DMG=target/Hausgeschichte-macos.dmg
[ -d "$APP" ] || { echo "Es fehlt $APP; zuerst packaging/macos/app-bauen.sh ausführen." >&2; exit 1; }

INHALT=$(mktemp -d)
trap 'rm -rf "$INHALT"' EXIT
ditto "$APP" "$INHALT/Hausgeschichte.app"
ln -s /Applications "$INHALT/Programme"
mkdir "$INHALT/Lizenzen"
cp LICENSE "$INHALT/Lizenzen/Hausgeschichte (GPL 3).txt"
cp crates/gestalt/assets/fonts/OFL.txt "$INHALT/Lizenzen/Schriften.txt"
cp packaging/FREMDLIZENZEN.txt "$INHALT/Lizenzen/Fremde Bausteine.txt"

# hdiutil meldet auf ausgelasteten Rechnern manchmal „Resource busy“; dann noch einmal.
versuch=1
until hdiutil create -volname Hausgeschichte -srcfolder "$INHALT" -fs HFS+ -format UDZO -ov "$DMG"; do
  [ "$versuch" -lt 4 ] || exit 1
  versuch=$((versuch + 1))
  sleep 5
done
hdiutil verify -quiet "$DMG"
echo "Gebaut: $DMG"
