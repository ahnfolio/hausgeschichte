Hausgeschichte: Wer lebte wann in welchem Haus, und woher wissen wir das? Desktop-App für Haus- und Ortsforschung (Vorschau).

## Welche Datei brauche ich?

| Rechner | Datei |
| --- | --- |
| **Mac** (alle, ab macOS 11) | `Hausgeschichte-macos.dmg` |
| **Windows** 10 oder 11 (64 Bit) | `Hausgeschichte-Setup.exe` |
| **Linux** (64 Bit, Intel/AMD) | `Hausgeschichte-x86_64.AppImage` |

Die Dateien stehen unten unter „Assets“. Entpacken muss man nichts.

*English: Hausgeschichte is available in English and German. Download the file for your computer under “Assets” below. Step-by-step help in English: [ahnfolio.github.io](https://ahnfolio.github.io/en/hausgeschichte/).*

Hausgeschichte ist nicht bei Apple oder Microsoft angemeldet. Deshalb warnen Mac und Windows **beim ersten Start**. Das ist hier in Ordnung, wenn die Datei von dieser Seite stammt; danach startet Hausgeschichte ohne Nachfrage. Nach einer neuen Fassung kann die Warnung noch einmal kommen.

### Mac

1. `Hausgeschichte-macos.dmg` doppelklicken. Im Fenster das Symbol **Hausgeschichte** auf **Programme** ziehen.
2. Im Ordner „Programme“ **Hausgeschichte** doppelklicken. Es kommt eine Meldung, dass Hausgeschichte nicht geöffnet wurde. Auf **Fertig** klicken (nicht „In den Papierkorb legen“).
3. **Apfel-Menü › Systemeinstellungen … › Datenschutz & Sicherheit** öffnen und ganz nach unten rollen. Neben dem Hinweis auf Hausgeschichte **Dennoch öffnen** klicken, noch einmal **Dennoch öffnen** bestätigen und das Mac-Passwort eingeben.

Bis macOS 14 geht es kürzer: mit der rechten Maustaste auf Hausgeschichte klicken, **Öffnen** wählen und noch einmal **Öffnen** klicken.

### Windows

1. `Hausgeschichte-Setup.exe` herunterladen und doppelklicken. Will der Browser die Datei nicht behalten: bei der Meldung auf **…** klicken, dann **Beibehalten** und **Trotzdem beibehalten**.
2. Erscheint „Der Computer wurde durch Windows geschützt“: auf **Weitere Informationen** klicken, dann auf **Trotzdem ausführen**. Fehlt dieser Knopf und nennt Windows 11 die „Intelligente App-Steuerung“ (Smart App Control), lässt Windows Programme ohne Anmeldung bei Microsoft gar nicht zu. Dann bitte nichts umstellen, sondern unter „Issues“ melden.
3. Den Schritten folgen. Ein Administrator-Passwort ist nicht nötig. Danach steht **Hausgeschichte** im Startmenü.

Entfernen: unter Windows 11 **Einstellungen › Apps › Installierte Apps**, unter Windows 10 **Einstellungen › Apps › Apps & Features**; dort bei Hausgeschichte **Deinstallieren** wählen (vorher Hausgeschichte schließen). Deine Projekte bleiben erhalten.

### Linux

1. Mit der rechten Maustaste auf `Hausgeschichte-x86_64.AppImage` klicken, **Eigenschaften** wählen und **Als Programm ausführbar** einschalten (je nach Schreibtisch unter „Zugriffsrechte“). Im Terminal: `chmod +x Hausgeschichte-x86_64.AppImage`.
2. Die Datei doppelklicken.

Passiert dabei nichts, fehlen meist zwei Bausteine des Systems. Unter Ubuntu, Debian und Linux Mint im Terminal: `sudo apt install fuse3 libxkbcommon-x11-0`. Andere Systeme nennen sie ähnlich (`fuse3`, `libxkbcommon-x11`). Neue Fassungen lädt Hausgeschichte mit `curl`; fehlt es: `sudo apt install curl`. Nötig ist außerdem eine Grafikumgebung.

### Neue Fassung

Hausgeschichte meldet sich selbst: Gibt es eine neue Fassung, erscheint oben rechts **Neue Fassung**. Ein Klick darauf und auf **Jetzt aktualisieren** genügt. Ungefragt wird nichts eingebaut. Nachgesehen wird beim Start, höchstens einmal am Tag, bei GitHub; dabei wird nichts über dich oder deine Projekte verschickt. Abschalten: **Datei › Einstellungen … › Nach neuen Fassungen suchen** (Mac: **Hausgeschichte › Einstellungen …**).

Von Hand geht es auch: Hausgeschichte schließen und die neue Datei genauso öffnen; sie ersetzt die alte Fassung (auf dem Mac beim Ziehen **Ersetzen** wählen).

## Ausprobieren

Auf der Startseite **Beispiel öffnen** wählen. Tabellen zum Einlesen liegen im Ordner [`beispiel`](https://github.com/ahnfolio/hausgeschichte/tree/main/beispiel). Dort steht auch, wie man es einliest.

## Neu in 0.9

- **Beispiel öffnen:** Auf der Startseite wartet ein erfundenes Dorf mit Häusern, Besitzern, Quellen und Ortsplan. Du arbeitest darin in einer eigenen Kopie und kannst nichts kaputt machen.
- **Karte bearbeiten:** Zeichne Grundstücke, Straßen und Häuser direkt in der App und ändere, was schon auf der Karte ist. Grundstücke haben beliebig viele Ecken, Straßen dürfen an jeder Stelle anders breit sein. Mit „seit“ und „bis“ zeigt **Stand im Jahr**, was es damals gab.
- **Karte und Haus nebeneinander:** Klickst du auf der Karte ein Haus an, steht es rechts daneben.
- **Bereiche verschieben:** In Karte, Quellen, Prüfen und Haus lassen sich die Bereiche am Griff mit den sechs Punkten umstellen oder als eigenes Fenster herausziehen. „Standardanordnung“ im Menü Ansicht stellt alles zurück.
- **Die KI arbeitet selbst, du prüfst:** Hast du einer KI das Eintragen erlaubt, gilt jetzt sofort, was sie sicher weiß. Sie darf dann auch ändern, zusammenführen und löschen, aber nicht, was du selbst eingetragen oder entschieden hast. Alles davon steht unter **Prüfen › Von KI** und lässt sich dort bestätigen, bearbeiten oder zurücknehmen.
- **Unsicheres zählt erst nach dem Prüfen:** Unsichere Einträge gehen nicht mehr in Wertsummen und Jahre der Besitzerfolge ein, egal ob sie von dir oder von einer KI sind.
- **Bürger aus Lesepult bleiben Bürger:** Bisher fehlten sie teils in der Besitzerfolge und im Export oder wurden zu „Besitzer“. Jetzt behalten Bürger, Urkunde und Attest ihren Namen und zählen beim Haus mit. Schon Eingelesenes stellt sich um, wenn du die Quelle in Lesepult das nächste Mal änderst und übergibst.

**Projektdateien werden beim ersten Öffnen umgestellt.** Eine Kopie der alten Datei bleibt daneben liegen. Hausgeschichte 0.8 und älter kann die umgestellte Datei nicht mehr öffnen; Lesepult 0.7.0 und neuer liest sie weiter.

*English, new in 0.9: **Open example** on the start page gives you your own copy of an invented village to try things out. You can now draw and edit plots, streets and houses on the map, see a house next to the map, and rearrange the panels. If you allow an AI program to make entries, whatever it is sure of now counts at once; you check, edit or undo it under **Review**. Uncertain entries only count after you have checked them. Citizens imported from Lesepult keep their role and count in the list of owners. Project files are converted when first opened, with a copy of the old file kept next to it; version 0.8 and older cannot open them afterwards.*

## Neu in 0.8

- **Mehrere Personen auf einmal vergleichen:** Unter **Prüfen › Personen** stehen alle Personen eines Falls nebeneinander, Zeile für Zeile mit „passt“ oder „passt nicht“. Hake an, wer zusammengehört, auch mehr als zwei, und führe sie mit einem Klick zusammen. Wer kein Häkchen hat, bleibt offen.
- **Entschiedenes wiederfinden:** „Erledigt“ und „Gleicher Name, verschiedene Personen“ sind eigene Listen. Sind es doch dieselben, lässt sich das dort ändern.
- **Eigene Eintragsarten aus Lesepult:** Einträge, deren Art du in Lesepult selbst angelegt hast, werden jetzt mit eingelesen. Nennt eine Art Besitzer oder Gebäude, zählt sie in der Besitzerfolge und bei den Werten voll mit.
- **Quellen ganz ins Lesepult umziehen:** **Ins Lesepult umziehen …** (unter „Quellen“) gibt eine Quelle mit allen Angaben als Lesepult-Datei aus. Was du dort änderst, kommt nach einer Vorschau zurück. Dafür brauchst du Lesepult 0.7.0 oder neuer.
- **KI-Hilfe bei Personen:** Ein verbundenes KI-Programm kann Personen genauso nebeneinander vergleichen. Darf es eintragen, kann es auch vorschlagen, dass zwei verschiedene Personen sind oder Vater und Sohn. Entscheiden tust du unter **Prüfen › Von KI**.

**Vor dem ersten Umzug:** Lege eine Kopie deiner Projektdatei an. Der Umzug ist neu und bisher nur mit erfundenen Daten erprobt.

**Projektdateien werden beim ersten Öffnen umgestellt.** Eine Kopie der alten Datei bleibt daneben liegen. Hausgeschichte 0.7 und älter kann die umgestellte Datei nicht mehr öffnen; Lesepult 0.7.0 liest sie weiter.

## Neu in 0.7

- **Einträge aus Lesepult einlesen:** Was du in [Lesepult](https://github.com/ahnfolio/lesepult) abgeschrieben und aufbereitet hast, kommt mit **Datei › Aus Lesepult einlesen …** in dein Projekt. Beim ersten Mal zeigt eine Vorschau, was wohin kommt; Späteres wird von selbst übernommen. Wo hier und dort Verschiedenes steht, fragt das Programm.
- **Personen zusammenführen:** Der Vergleich über Häuser hinweg achtet jetzt auch auf Beruf, Ehepartner und Kinder. Einen Familiennamen kannst du in allen Häusern auf einmal vereinheitlichen.
- **Quellen in Lesepult klären:** **Im Lesepult klären …** (unter „Quellen“) gibt eine Quelle ohne Foto als Lesepult-Datei aus. Zurück kommen nach einer Vorschau nur geklärte Namen und Berufe.
- **Deutsch und Englisch:** Die Oberfläche gibt es jetzt in beiden Sprachen. Beim ersten Start richtet sie sich nach dem Rechner; umstellen unter **Datei › Einstellungen …** (Mac: **Hausgeschichte › Einstellungen …**). Noch nur deutsch: die Auskünfte an KI-Programme.
- **Neues Aussehen:** Hausgeschichte und Lesepult sind jetzt gleich aufgebaut. Die Suche nach neuen Fassungen schaltest du in den Einstellungen ab, nicht mehr im Menü Hilfe.

**Vor dem ersten Einlesen aus Lesepult:**

1. **Lege eine Kopie deiner Projektdatei an.** Die Übergabe ist neu und bisher nur mit erfundenen Daten erprobt.
2. **Bring Lesepult auf 0.7.0 oder neuer.** Ältere Fassungen können deine Projektdatei nicht mehr lesen, sobald etwas aus Lesepult darin steht.

Eigene Eintragsarten aus Lesepult liest Hausgeschichte erst ab 0.8 ein.

**Projektdateien werden beim ersten Öffnen umgestellt.** Eine Kopie der alten Datei bleibt daneben liegen. Hausgeschichte 0.6 und älter kann die umgestellte Datei nicht mehr öffnen.

## Neu in 0.6

- **KI darf eintragen, wenn du es erlaubst:** Ein verbundenes KI-Programm kann Quellen und Fundstellen eintragen. Eingeschaltet wird das je Projekt unter **Prüfen › Von KI › KI darf hier eintragen**; von Haus aus ist es aus.
- **Du prüfst, was die KI einträgt:** Alles von ihr ist als „KI, zu prüfen“ gekennzeichnet, bis du es bestätigst. Einen ganzen Durchgang kannst du auf einmal zurücknehmen. Vorhandenes ändern, zusammenführen oder löschen kann die KI nur vorschlagen.
- **Änderungen von außen:** Ändert ein anderes Programm die geöffnete Projektdatei, zeigt Hausgeschichte den neuen Stand von selbst.
- **Automatische Aktualisierung:** wartet auch auf angefangene Zuordnungsregeln und Zählungen, und unter Linux wird nur noch die eigene AppImage-Datei ersetzt.

**Projektdateien werden beim ersten Öffnen umgestellt.** Eine Kopie der alten Datei bleibt daneben liegen. Hausgeschichte 0.5 und älter kann die umgestellte Datei nicht mehr öffnen. Wer auch [Lesepult](https://github.com/ahnfolio/lesepult) benutzt, bringt es zuerst auf 0.5.0 oder neuer: Ältere Fassungen lesen eine Projektdatei nicht mehr, in die eine KI eingetragen hat.

## Neu in 0.5

- **KI-Hilfe, wenn man möchte:** Ein KI-Programm, das MCP unterstützt (zum Beispiel Claude Desktop), kann in deinen Projekten nachlesen und Fragen mit Beleg beantworten: „Wer besaß Haus 102 nach 1825, und woher wissen wir das?“ In 0.5 kann es nur lesen, nichts ändern. Von Haus aus ist nichts verbunden, und was die KI liest, geht an ihren Anbieter. So geht es: [KI anbinden](https://github.com/ahnfolio/hausgeschichte#ki-anbinden-optional).
- **Windows:** Ein verbundenes KI-Programm muss für eine neue Fassung nicht beendet werden.

An den Projektdateien ändert sich gegenüber 0.4 nichts.

## Neu in 0.4

- **Automatische Aktualisierung** und Installationsdateien für Mac, Windows und Linux.
- **Karte:** einen Plan als SVG oder einen Scan (PNG, JPG) laden. Häuser, die im Plan fehlen, setzt du per Klick; ein Klick auf ein Haus öffnet es.
- **Besitzerfolge:** fortlaufend über alle Quellen, mit gemeinsamen Besitzern und Nachfolgern.
- **Gebäude und Werte:** erfassen, importieren und je Haus über die Jahre vergleichen.
- **Personen über Häuser hinweg:** dieselbe Person zusammenführen, Vater und Sohn verknüpfen, Verschiedene getrennt halten.
- **Prüfen nach Art:** gleichartige Fälle mit einer Regel auf einmal erledigen. Quellen lassen sich als Abschrift einer anderen kennzeichnen.

Projektdateien aus Versionen vor 0.4 werden beim Öffnen umgestellt. Ältere Programme können sie danach nicht mehr öffnen, deshalb vorher eine Kopie der Datei anlegen.

Noch nicht: PDF als Karte, Nachzeichnen in der App, Zeitregler.

## Lizenz

GNU General Public License, Version 3. Die Lizenzen der fremden Bausteine liegen jeder Datei bei.
