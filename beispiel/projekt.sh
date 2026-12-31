#!/usr/bin/env bash
# Baut die gefüllte Beispieldatei aus den Tabellen und dem Plan in diesem Ordner:
#   beispiel/projekt.sh [Ziel]      (sonst beispiel/Haselbronn.hausgeschichte)
# Gibt es das Ziel schon, wird es nur auf das neueste Schema umgestellt: So behalten Projekt und
# Personen ihre Kennungen, auf die sich eine Übergabe des Lesepults bezieht. Zum Neubauen löschen.
# Danach laufen dieselben Prüfungen wie beim Import von Hand; nur Archiv und Bearbeiter werden ersetzt.
set -euo pipefail
cd "$(dirname "$0")/.."
ziel=$(realpath -m "${1:-beispiel/Haselbronn.hausgeschichte}")
cargo build -q -p hausgeschichte
hg="${CARGO_TARGET_DIR:-target}/debug/hausgeschichte"
# Der Leser für die echten Brandkataster trägt deren Archiv und Bearbeiter ein. Hier ist alles
# erfunden, also gehört beides nicht hinein; VACUUM entfernt es auch aus dem freien Platz der Datei.
erfunden() {
  python3 - "$1" <<'PY'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1], isolation_level=None)
c.execute("UPDATE sources SET archiv = 'Gemeindearchiv Haselbronn (erfunden)', bearbeitung = NULL WHERE archiv IS NOT NULL")
c.execute("VACUUM")
c.close()
PY
}
if [ -e "$ziel" ]; then
  ordner=$(mktemp -d)
  cp "$ziel" "$ordner/umstellen.hausgeschichte"
  # Schreibendes Öffnen stellt um; Name und Jahre der Zählung bleiben dieselben.
  "$hg" zaehlung "$ordner/umstellen.hausgeschichte" "Zählung 1817" --von 1817
  erfunden "$ordner/umstellen.hausgeschichte"
  mv "$ordner/umstellen.hausgeschichte" "$ziel"
  rm -r "$ordner"
  exit
fi
"$hg" neu "$ziel"
"$hg" import brandkataster "$ziel" beispiel/Brandkataster*.ods
"$hg" zaehlung "$ziel" "Zählung 1796" --von 1796 --bis 1817 --quelle "B VII 1" --quelle "B VII 2" --quelle "B VII 3"
"$hg" zaehlung "$ziel" "Zählung 1817" --von 1817 --quelle "B VII 4" --quelle "B VII 5"
"$hg" import tabelle "$ziel" "beispiel/Bürgerbuch Verzeichnis 1875 bis 1885.ods" --titel "Bürgerbuch" --von 1875 --bis 1885 --rolle Bürger --zaehlung "Zählung 1817"
"$hg" zuordnen "$ziel" "Zählung 1796" "Zählung 1817"
"$hg" karte "$ziel" "beispiel/Hausnummernplan 1833.svg" --name "Plan 1833" --zaehlung "Zählung 1817" --jahr 1833 --herkunft "erfunden"
erfunden "$ziel"
