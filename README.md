# Hausgeschichte

Wer lebte wann in welchem Haus, und woher wissen wir das? Hausgeschichte führt alte Quellen wie Brandkataster, Steuerlisten und Bürgerbücher Haus für Haus zusammen. Jede Angabe bleibt mit ihrer Stelle in der Quelle verbunden. Für Mac, Windows und Linux.

Hausgeschichte gehört zusammen mit [Lesepult](https://github.com/ahnfolio/lesepult): Mit Lesepult schreibst du handschriftliche Quellen vom Foto ab, mit Hausgeschichte führst du die Angaben Haus für Haus zusammen. Jedes Programm lässt sich auch allein benutzen. Mehr dazu auf der [Webseite](https://ahnfolio.github.io/hausgeschichte/).

*Hausgeschichte is a desktop app for house and local history research: who lived in which house, when, and according to which source. The interface is available in English and German.*

![Ein Haus mit Besitzerfolge und Werten](bilder/haus.png)

Hausgeschichte ist noch eine Vorschau. Die Bilder hier zeigen ein [erfundenes Dorf](beispiel/README.md), mit dem man das Programm auch gleich ausprobieren kann.

## Was es kann

- **Häuser:** alle Hausnummern auf einen Blick, je Haus die fortlaufende Besitzerfolge und die Werte seiner Gebäude. Jede Nennung führt zur Zeile im Originaltext.
- **Selbst erfassen:** Quellen und Fundstellen mit Personen, Rollen, Berufen, Jahren und Gebäuden. Jede Änderung lässt sich zurücknehmen.
- **Tabellen importieren:** .ods, .xlsx oder .csv. Du ordnest die Spalten zu und siehst vorher, was unklar ist.
- **Prüfen:** Unsicheres wird nicht geraten, sondern vorgelegt: unklare Zeilen, ähnlich geschriebene Namen, dieselbe Person in mehreren Häusern, Vater und Sohn.
- **Karte:** einen Plan als SVG oder einen Scan als PNG oder JPG laden und die Häuser per Klick setzen.
- **Mehrere Zählungen:** Wurden die Hausnummern neu vergeben, schlägt das Programm vor, welches alte Haus welchem neuen entspricht.
- **Suchen** nach Hausnummer und Name, **Export** als JSON für eine eigene Website ([Format](docs/export-format.md)).
- **KI-Hilfe, wenn man möchte:** Über eine Schnittstelle (MCP) kann ein KI-Programm im Projekt nachlesen und Fragen mit Beleg beantworten. Auf Wunsch trägt es auch ein; ein Mensch prüft danach. Das ist optional und von Haus aus nicht verbunden.

**Sprache:** Hausgeschichte gibt es auf Deutsch und Englisch. Beim ersten Start richtet es sich nach der Sprache des Rechners (weder Deutsch noch Englisch: Englisch); umstellen unter Datei › Einstellungen … (Mac: Hausgeschichte › Einstellungen …), ohne Neustart. Noch nur auf Deutsch: die Auskünfte an KI-Programme (MCP). Projektdateien sind in beiden Sprachen gleich.

Ein Projekt ist eine einzige Datei auf dem eigenen Rechner. Hausgeschichte braucht kein Konto, und deine Daten bleiben auf dem Rechner. Ins Internet geht von sich aus nur die Frage nach einer neuen Fassung: beim Start, höchstens einmal am Tag, bei GitHub; in den Einstellungen lässt sie sich abschalten.

![Der Hausnummernplan als Karte](bilder/karte.png)

## Installieren

Die fertigen Dateien stehen unter [Releases](../../releases):

| Rechner | Datei |
| --- | --- |
| **Mac** (ab macOS 11) | `Hausgeschichte-macos.dmg` |
| **Windows** 10 oder 11 (64 Bit) | `Hausgeschichte-Setup.exe` |
| **Linux** (64 Bit, Intel/AMD) | `Hausgeschichte-x86_64.AppImage` |

Hausgeschichte ist nicht bei Apple oder Microsoft angemeldet. Deshalb warnen Mac und Windows beim ersten Start. Was dann zu klicken ist, steht in den [Hinweisen zum Release](packaging/release-hinweise.md). Neue Fassungen meldet Hausgeschichte danach selbst und baut sie auf Klick ein.

Zum Ausprobieren gibt es auf der Startseite **Beispiel öffnen**: ein erfundenes Dorf mit Häusern, Besitzern, Quellen und Ortsplan. Man arbeitet darin in einer eigenen Kopie.

## KI anbinden (optional)

Hausgeschichte lässt sich ganz ohne KI-Programm nutzen, dann bleiben alle Daten auf dem eigenen Rechner. Wer möchte, verbindet ein KI-Programm, das MCP unterstützt (zum Beispiel Claude Desktop): **Einstellungen › KI › Verbinden**, dann das Programm neu starten. Bei einem anderen Programm den Eintrag dort kopieren und in dessen Konfiguration einfügen. Er sieht so aus:

```json
{
  "mcpServers": {
    "hausgeschichte": {
      "command": "/Applications/Hausgeschichte.app/Contents/MacOS/hausgeschichte-app",
      "args": ["--mcp"]
    }
  }
}
```

Unter Windows steht dort der Pfad zu `Hausgeschichte.exe`, mit doppelten `\\`, meist `C:\\Users\\NAME\\AppData\\Local\\Programs\\Hausgeschichte\\Hausgeschichte.exe`; unter Linux der Pfad zur AppImage-Datei.

Danach kann man zum Beispiel fragen: „Wer besaß in Haselbronn das Haus 102 nach 1825, und woher wissen wir das?“

- Die KI sieht die Projekte, die zuletzt in Hausgeschichte geöffnet waren. Von Haus aus kann sie nur lesen.
- Eintragen darf sie erst, wenn es für das Projekt eingeschaltet ist: Prüfen › Von KI › „KI darf hier eintragen“. Das gilt nur auf diesem Rechner.
- Was sie sicher weiß, gilt sofort und steht als „KI, ungeprüft“ unter Prüfen, bis ein Mensch es bestätigt. Unsicheres zählt erst danach.
- Sie darf dann auch ändern, zusammenführen und löschen, aber nicht, was ein Mensch eingetragen oder entschieden hat; das kann sie nur vorschlagen. Jede Änderung und jeder ganze Durchgang lässt sich zurücknehmen; vorher legt Hausgeschichte eine Kopie der Projektdatei daneben.
- Tabellen und Pläne liest sie nur aus dem Ordner `Dokumente/Hausgeschichte/Austausch`. Neue Projekte legt sie nur an, wenn es in den Einstellungen erlaubt ist.
- Was sie liest, geht an ihren Anbieter. Das gilt auch für Namen und Wortlaut aus den Quellen.
- Eine KI irrt sich: Antworten an der genannten Fundstelle nachprüfen.

## Selbst bauen

[Rust](https://rustup.rs) installieren, dann:

```sh
cargo run --release -p hausgeschichte-app
cargo test --workspace
```

| Ordner | Inhalt |
| --- | --- |
| `crates/app` | Oberfläche und MCP-Schnittstelle |
| `crates/gestalt` | Farben, Schriften und Bauteile, gemeinsam mit dem Lesepult |
| `crates/kern` | Projektdatei, Datenmodell, Prüfregeln, Karte, Export |
| `crates/import-tabelle` | Import beliebiger Tabellen ([Regeln](docs/import-regeln.md)) |
| `crates/import-brandkataster` | Leser für die Zellinger Brandkataster-Abschriften |
| `crates/cli` | Kommandozeile `hausgeschichte` |
| `packaging` | Installationsdateien für Mac, Windows und Linux |
| `beispiel` | erfundenes Dorf zum Ausprobieren und für die Tests |

Entwickelt wird in einem eigenen Arbeitsbereich, hier erscheinen die fertigen Fassungen. Dort liegen auch die echten Abschriften und einige Tests, die sie brauchen; alle übrigen Tests laufen hier mit dem erfundenen Dorf. Hinweise wie „Issue #6“ im Quelltext meinen diesen Arbeitsbereich. Fehler und Wünsche gern unter „Issues“.

## Lizenz

Copyright © 2026 Joberndo

Hausgeschichte ist freie Software unter der [GNU General Public License, Version 3](LICENSE) (nur diese Version). Es kommt ohne jede Gewährleistung. Fremde Bausteine und ihre Lizenzen: [packaging/FREMDLIZENZEN.txt](packaging/FREMDLIZENZEN.txt), Schriften: [OFL.txt](crates/gestalt/assets/fonts/OFL.txt).

Entstanden mit Hilfe von KI.
