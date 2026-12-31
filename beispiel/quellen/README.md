# Quellenseiten aus Haselbronn

Neun erfundene Seiten aus dem Dorf in [`beispiel/`](../README.md), als Material für das Beispielprojekt des Lesepults. Acht haben ein Bild, eine ist nur Text.

| Seite | Jahr | Inhalt |
|---|---|---|
| `Taufbuch/Seite 1` | 1824 | 7 Taufen |
| `Taufbuch/Seite 2` | 1825–1826 | 7 Taufen, eine ohne Hausnummer |
| `Traubuch/Seite 1` | 1827 | 5 Trauungen mit Zeugen |
| `Sterbebuch/Seite 1` | 1825–1826 | 7 Sterbefälle, ein Beruf unter einem Tintenfleck |
| `Häuserverzeichnis/Seite 1`, `Seite 2` | 1828 | 18 Häuser in fünf Spalten: Hausnummer, Besitzer, Gewerbe, Gebäude, Anschlag |
| `Briefe/Bittschrift` | 1828 | Brief ohne Spalten |
| `Gemeinderechnung/Seite 1` | 1828 | Doppelseite, links Einnahmen, rechts Ausgaben |
| `Bürgerbuch/Seite 1` | 1829 | nur Text, kein Bild |

- **`….jpg`**: lange Kante 2000 Pixel, unter 250 KB.
- **`….txt`**: vollständige Abschrift, buchstabengetreu, eine Textzeile je Zeile der Seite in Lesereihenfolge. Spalten trennt ein Tabulator, leere Spalten davor bleiben erhalten. `[?Wort]` ist unsicher gelesen, `[?]` nicht lesbar. UTF-8.
- **`seiten.json`**: je Seite Quelle, Ort, Jahr, die gemeinten Personen und Häuser (Namen und Berufe ausgeschrieben), Hinweise auf Besonderheiten und in `zeilenlage` die Lage jeder Zeile im Bild als Anteil von Höhe und Breite. `abkuerzungen` löst alle Abkürzungen auf.
- **`../Haselbronn.hausgeschichte`**: die gefüllte Projektdatei der Hausgeschichte, zu der die Seiten passen (Schema 12, lesbar ab Schema 5; `../projekt.sh` baut sie und stellt sie um). Die Hausnummern der Seiten gehören zur „Zählung 1817“.

## Was sich daran zeigen lässt

- Dieselbe Familie in mehreren Quellen: Martin Falkner, Haus 102, in Taufbuch, Traubuch, Sterbebuch, Häuserverzeichnis, Bittschrift und Gemeinderechnung.
- Gleicher Name, verschiedene Personen: Martin Falkner in Haus 17 und 102, Andreas Steinhübel in 43 und 68, Friedrich Immergrün in 61 und 128, Caspar Grasmück in 85 und 138.
- Eine Geschichte über mehrere Seiten: Joseph Hollerbach, Haus 108, lässt 1825 taufen, stirbt 1826, seine Witwe heiratet 1827 Matthäus Mohrenweiser, der 1828 als Besitzer im Häuserverzeichnis steht.
- Unsichere Stellen, „dto.“, mehrdeutige Abkürzung („Chr.“ für Christoph und Christina) und eine fehlende Hausnummer (19. April 1825, gemeint ist Haus 24).

Erzeugt mit `python3 beispiel/quellen/erzeugen.py`. Rechte und Schriften: [LIZENZ.md](LIZENZ.md).
