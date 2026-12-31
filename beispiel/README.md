# Haselbronn, ein erfundenes Dorf

Zum Ausprobieren und für die Tests. Alle Personen, Häuser und Werte sind ausgedacht; ihr Aufbau folgt echten Abschriften.

1. In Hausgeschichte **Neues Projekt …** wählen und einen Ort zum Speichern angeben.
2. **Quellen › Tabelle importieren**, alle fünf Dateien `Brandkataster BVII …ods` zusammen auswählen. Hausgeschichte erkennt sie und liest sie ein.
3. **Karte › Karte importieren …** und `Hausnummernplan 1833.svg` wählen.
4. Wer mag: **Tabelle importieren** mit `Bürgerbuch Verzeichnis 1875 bis 1885.ods`; hier fragt Hausgeschichte, welche Spalte was enthält.

Zum Ansehen: Haus 102 (Besitzerfolge und Werte), Haus 108 (gemeinsame Besitzer) und **Prüfen** (unklare Stellen).

Fertig eingelesen steckt das alles in `Haselbronn.hausgeschichte`; `beispiel/projekt.sh` baut sie neu. Seiten zum Abschreiben, mit Bildern und Abschriften, liegen in [`quellen/`](quellen/README.md).

Die Dateien erzeugt `python3 beispiel/erzeugen.py`.
