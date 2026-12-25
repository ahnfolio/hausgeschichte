# Regeln für den Import, gelernt an echten Quellen

Was beim Import der Zellinger Brandkataster und Bürgerbücher aufgefallen ist, und ob es für den allgemeinen Tabellen-Import (`import-tabelle`) gilt. Grundsatz: Was sicher gelesen ist, wird übernommen; nur echte Mehrdeutigkeiten werden ein Prüfgrund.

| Regel | Gelernt an | Allgemeiner Import |
|---|---|---|
| „x“, „/“, „-“, „–“ in einer Zelle heißen „hier steht nichts“ | Bürgerbuch 1875, Brandkataster B VII 2 | umgesetzt |
| „o. Hs.-Nr.“, „o. HsNr.“, „ohne Hausnummer“: ausdrücklich ohne Haus, kein Prüfgrund | Bürgerbücher | umgesetzt |
| Name mit Nachnamen zuerst („Adelmann Georg“); Reihenfolge über häufige Vornamen vorgeschlagen | Bürgerbuch-Register | umgesetzt (Spalte „Nachname Vorname“) |
| Zusätze am Namensende („We.“, „Wt.“, „Wwe.“, „jung“, „alt“, „sen.“, „led.“) gehören in „Zusatz“ | Bürgerbücher, Brandkataster | umgesetzt |
| Einzelbuchstaben-Zeilen („A“, „B“) in alphabetischen Registern sind Zwischenüberschriften | Bürgerbuch-Register | umgesetzt |
| Mehrere Kopfzeilen (Titel, Band, Zeitraum, zweizeilige Überschrift) | Bürgerbuch-Register | umgesetzt („Daten ab Zeile“) |
| Zeilen ohne Inhalt in zugeordneten Spalten (Summenzeilen) sind kein Eintrag | Bürgerbuch 1875 („2132“) | umgesetzt |
| Hausnummer-Brüche ½ ⅓ ⅔ ¼ ¾, Buchstaben („109 a“), Doppelnummern („43/44“, „4 u. 5“, „88/89/90“) | alle | umgesetzt (Kern) |
| Excel/LibreOffice speichern „13 1/2“ als 13,5: in der Hausnummer-Spalte wieder Bruch | Testtabelle | umgesetzt |
| Hausnummer mit weiterer Nummer, die kein Bruch ist („330 1/9“): Haus 330, „weitere Nummer: 1/9“ | Bürgerbuch-Register („Hs.Nr./Besitznr.“) | umgesetzt |
| Zwei ganze Zahlen („151 206“): zwei Häuser oder Haus und Besitznummer, nicht entscheidbar | Bürgerbuch-Register | bleibt Prüfgrund |
| Zwei Werte in einer Zelle („100 80“): alte und neue Schätzung | Brandkataster | nur Brandkataster; im allgemeinen Import, sobald Wert-Spalten kommen |
| Datum ohne Person: als Vermerk behalten, nicht raten, wem es gehört | Brandkataster | Kandidat |
| Zeile mit eigener Nummer innerhalb eines Eintrags („306 b. Scheuer“): Nebengebäude mit eigener Nummer, kein eigenes Haus | Brandkataster B VII 5 | Kandidat („Nebennummer“-Spalte) |
| Einträge am Buchende außer der Reihe sind Nachträge, keine Unregelmäßigkeit | Brandkataster B VII 4 | Kandidat |
| Körperschaften als Besitzer („Das Gemeinds …“, „Gemeinde“, „Kirchenstiftung“): kein Vorname | Brandkataster | Kandidat |

## Zuordnungsregeln (Issue #6, 21.–23. November 2026)

Verbindungswörter und Zeilenmuster stehen je Projekt als Liste „Muster → Bedeutung“ in der Projektdatei (Schema 5, Tabelle `zuordnungsregeln`), einsehbar und änderbar unter Prüfen › Regeln, auf der Kommandozeile mit `hausgeschichte regeln DATEI`. Ein Muster trifft die ganze Zeile (Groß- und Kleinschreibung zählen nicht, „JJJJ“ = Jahreszahl, „…“ = beliebiger Text); Verbindungswörter gelten auch am Anfang („nun Adam Reusner“) oder Ende („Joseph Hepp und“) einer Namenszeile. Sie wirken im Brandkataster-Leser, im Tabellen-Import, bei „Zeile nicht zugeordnet“ (Prüfen › Nach Art, „Regel anwenden“) und in der Besitzerfolge.

| Vorgabe | Bedeutung | Wirkung | Gelernt an |
|---|---|---|---|
| „nun“, „nunc“, „nc.“ | Nachfolger | folgende Person(en) folgen den vorigen, ohne Jahr (Nennung `folge = nachfolger`) | Brandkataster B VII 1, 4 |
| „und“, „u.“, „gemeinschaftlich mit“ | gemeinsame Besitzer | eine Stufe der Besitzerfolge (`folge = gemeinsam`) | B VII 4 (Haus 108, 28, 244, 374 ½) |
| Name nach Gebäudezeile | Nachfolger | Ein Name in eigener Zeile ohne Gebäude nach einer Gebäudezeile ist Nachfolger; ein Name in einer Gebäudezeile (B VII 5: Besitzer je Gebäude) nicht | Kommentar in Issue #6, B VII 4 Nr. 302 |
| „derselbe“, „dieselbe“ | dieselbe Person | kein neuer Besitzer, Zeile als Bemerkung | B VII 4 Nr. 235, 248, 281 |
| „Erben“, „Consorten“ | Erben der vorigen Person | Zusatz an der vorigen Nennung | B VII 4 Nr. 380 |
| „abg. JJJJ“, „JJJJ abg.“ | Abgang | Bemerkung „abgegangen 1805“ | B VII 1 (15 Fälle) |
| „siehe …“, „vid. …“ | Verweis | Zeile als Bemerkung | B VII 4 |

Bestehende Projektdateien: `hausgeschichte regeln DATEI --anwenden` (App: Prüfen › Regeln › „Regeln anwenden“) setzt die Folge aus dem Originaltext, wo sie fehlt, erledigt passende nicht zugeordnete Zeilen und legt „Genitiv-s?“ vor. Personen, Zusammenführungen, „verschieden“, Vater/Sohn, Zuordnungen und geprüfte Fundstellen bleiben; ein zweiter Lauf ändert nichts.

## Personen: Zusätze, Genitiv, Abschriften

| Regel | Gelernt an | Allgemeiner Import |
|---|---|---|
| „alt“, „der Alt“, „d. Ä.“, „sen.“, „senior“ gegen „jung“, „der Jung“, „d. J.“, „jun.“, „junior“, „jg.“: zwei Personen, nie zusammengelegt; Vorschlag „Vater → Sohn?“ (der Alte ist Vater) in Ähnliche Namen und Personen | Brandkataster, Bürgerbücher | umgesetzt (Zusatz der Nennung zählt, nicht nur der Stand) |
| Genitiv-s: Nachname auf -s nach Mitlaut mit Besitzbezug („Haus“, „Hof“, „Erben“, „Wittib“, „Witwe“, „Kinder“, „Töchter“) oder mit dem Namen ohne -s im Projekt → Prüfgrund „Genitiv-s?: Reins → Rein“, Regel „-s entfernen“ / „Belassen“; nie automatisch (Haas, Kraus, Weiß, Fuchs, Voß bleiben) | B VII 5 („Claus Reins Töchter“), B VII 1 | umgesetzt (Brandkataster-Leser, Neu-Deutung) |
| Abschrift einer Quelle („Abschrift von“): Personen, die nur in der Abschrift stehen und im selben Haus der Vorlage genau eine ähnlich geschriebene Person haben, sind dieselbe Nennung und werden beim Markieren zusammengeführt; die Schreibweise bleibt je Nennung | B VII 2 = Zweitschrift von B VII 1 | umgesetzt (App: Quellen › Angaben bearbeiten; CLI `quelle DATEI "B VII 2" --abschrift-von "B VII 1"`) |
