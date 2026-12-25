# Hausgeschichte

Wer lebte wann in welchem Haus, und woher wissen wir das? Hausgeschichte führt alte Quellen wie Brandkataster, Steuerlisten und Bürgerbücher Haus für Haus zusammen. Jede Angabe bleibt mit ihrer Stelle in der Quelle verbunden. Für Mac, Windows und Linux.

*Hausgeschichte is a desktop app for house and local history research: who lived in which house, when, and according to which source. The interface is in German.*

Hausgeschichte ist noch eine Vorschau. Die erste öffentliche Fassung ist in Vorbereitung, bis dahin lässt sich das Programm [selbst bauen](#selbst-bauen).

## Was es kann

- **Häuser:** alle Hausnummern auf einen Blick, je Haus die fortlaufende Besitzerfolge und die Werte seiner Gebäude. Jede Nennung führt zur Zeile im Originaltext.
- **Selbst erfassen:** Quellen und Fundstellen mit Personen, Rollen, Berufen, Jahren und Gebäuden. Jede Änderung lässt sich zurücknehmen.
- **Tabellen importieren:** .ods, .xlsx oder .csv. Du ordnest die Spalten zu und siehst vorher, was unklar ist.
- **Prüfen:** Unsicheres wird nicht geraten, sondern vorgelegt: unklare Zeilen, ähnlich geschriebene Namen, dieselbe Person in mehreren Häusern, Vater und Sohn.
- **Karte:** einen Plan als SVG oder einen Scan als PNG oder JPG laden und die Häuser per Klick setzen.
- **Mehrere Zählungen:** Wurden die Hausnummern neu vergeben, schlägt das Programm vor, welches alte Haus welchem neuen entspricht.
- **Suchen** nach Hausnummer und Name, **Export** als JSON für eine eigene Website ([Format](docs/export-format.md)).

Ein Projekt ist eine einzige Datei auf dem eigenen Rechner. Hausgeschichte braucht kein Konto und schickt nichts ins Internet.

## Installieren

Die fertigen Dateien stehen unter [Releases](../../releases):

| Rechner | Datei |
| --- | --- |
| **Mac** (ab macOS 11) | `Hausgeschichte-macos.zip` |
| **Windows** (64 Bit) | `Hausgeschichte-windows.zip` |
| **Linux** (64 Bit, Intel/AMD) | `Hausgeschichte-linux-x86_64.tar.gz` |

Hausgeschichte ist nicht bei Apple oder Microsoft angemeldet. Deshalb warnen Mac und Windows beim ersten Start. Was dann zu klicken ist, steht in den [Hinweisen zum Release](packaging/release-hinweise.md).

## Selbst bauen

[Rust](https://rustup.rs) installieren, dann:

```sh
cargo run --release -p hausgeschichte-app
cargo test --workspace
```

| Ordner | Inhalt |
| --- | --- |
| `crates/app` | Oberfläche |
| `crates/kern` | Projektdatei, Datenmodell, Prüfregeln, Karte, Export |
| `crates/import-tabelle` | Import beliebiger Tabellen ([Regeln](docs/import-regeln.md)) |
| `crates/import-brandkataster` | Leser für die Zellinger Brandkataster-Abschriften |
| `crates/cli` | Kommandozeile `hausgeschichte` |
| `packaging` | Pakete für Mac, Windows und Linux |

Entwickelt wird in einem eigenen Arbeitsbereich, hier erscheinen die fertigen Fassungen. Dort liegen auch die echten Abschriften und die Tests, die sie brauchen. Hinweise wie „Issue #6“ im Quelltext meinen diesen Arbeitsbereich. Fehler und Wünsche gern unter „Issues“.

## Lizenz

Copyright © 2026 Joberndo

Hausgeschichte ist freie Software unter der [GNU General Public License, Version 3](LICENSE) (nur diese Version). Es kommt ohne jede Gewährleistung. Fremde Bausteine und ihre Lizenzen: [packaging/FREMDLIZENZEN.txt](packaging/FREMDLIZENZEN.txt), Schriften: [OFL.txt](crates/app/assets/fonts/OFL.txt).

Entstanden mit Hilfe von KI.
