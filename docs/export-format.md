# Exportformat `hausgeschichte/1`

`hausgeschichte export <projekt> <ziel.json>` schreibt eine JSON-Datei (UTF-8, Umlaute unmaskiert). Die Website liest sie, um die Häuserliste, die Hausseiten und den Plan zu erzeugen. Sie enthält nur, was angezeigt wird: keine Notizen, keine SVG-Grundlage der Pläne und keine Datenbank-Kennungen von Häusern, Quellen oder Fundstellen. Häuser werden über Zählung und Nummer angesprochen, Personen über eine `person_id` (siehe unten). Die Projektdatei wird dabei nur gelesen und nicht verändert, auch nicht auf ein neueres Schema gehoben.

## Versionen

`format` bleibt `hausgeschichte/1`, solange nur Felder dazukommen: Ein Leser, der die neuen Felder nicht kennt, liest die Datei unverändert weiter. Erst wenn ein Feld wegfällt, umbenannt wird oder seine Bedeutung ändert, steigt die Nummer.

| Stand | Neu |
|---|---|
| erste Fassung | `quellen`, `haeuser` mit `fundstellen` |
| Issue #7 | `zaehlungen`, `zuordnungen`, `personen`, `plaene`; je Quelle `abschrift_von`; je Haus `zaehlung` und `besitzerfolge`; je Fundstelle `pruefgrund`; je Nennung `person_id` |
| KI zählt mit | `unsicher` je Fundstelle und Beleg, `gesichert` je Besitzer; `ab`, `bis` und `genannt` ohne Unsicheres; `von_ki` auch bei Fundstellen, die im Lesepult eine KI gelesen hat |
| Karte zeichnen | je Plan `zeichnungen` (Grundstücke und Straßen) |

## Aufbau

```json
{
  "format": "hausgeschichte/1",
  "erzeugt": "2026-11-24T10:00:00Z",
  "quellen": [
    { "id": "bvii1", "titel": "Brandkataster B VII 1", "signatur": "B VII 1",
      "archiv": "Gemeindearchiv Zellingen", "von": 1796, "bis": 1817,
      "bearbeitung": null, "typ": "Brandkataster", "abschrift_von": null },
    { "id": "bvii2", "titel": "Brandkataster B VII 2", "signatur": "B VII 2",
      "archiv": "Gemeindearchiv Zellingen", "von": 1796, "bis": 1817,
      "bearbeitung": null, "typ": "Brandkataster", "abschrift_von": "bvii1" },
    { "id": "bvii4", "titel": "Brandkataster B VII 4", "signatur": "B VII 4",
      "archiv": "Gemeindearchiv Zellingen", "von": 1817, "bis": 1871,
      "bearbeitung": "Abschrift", "typ": "Brandkataster",
      "abschrift_von": null }
  ],
  "zaehlungen": [
    { "name": "Zählung 1796", "von": 1796, "bis": 1817 },
    { "name": "Zählung 1817", "von": 1817, "bis": null }
  ],
  "haeuser": [
    { "nr": "180", "sort": 180.0, "zaehlung": "Zählung 1817",
      "fundstellen": [
        { "quelle": "bvii4", "angabe": "Nr. 180, fortl. Nr. 77",
          "zeilen": [1500, 1504], "status": "pruefen",
          "pruefgrund": ["unbekannter Zusatz: jun. („Adam Hepp jun.“)"],
          "original": ["180\t77\tJoseph Hepp u. Joseph Miltenberger", "\t\tnun Adam Hepp jun."],
          "lage": null, "bemerkung": null,
          "personen": [
            { "person_id": "p812", "name": "Joseph Hepp", "original": "Joseph Hepp",
              "zusatz": null, "beruf": "Bäcker", "rolle": "Besitzer", "reihenfolge": 1,
              "datum_text": null, "jahr": null },
            { "person_id": "p813", "name": "Joseph Miltenberger",
              "original": "Joseph Miltenberger", "zusatz": null, "beruf": null,
              "rolle": "Besitzer", "reihenfolge": 1, "datum_text": null, "jahr": null },
            { "person_id": "p814", "name": "Adam Hepp", "original": "Adam Hepp jun.",
              "zusatz": null, "beruf": null, "rolle": "Besitzer", "reihenfolge": 2,
              "datum_text": null, "jahr": null }
          ],
          "gebaeude": [
            { "bezeichnung": "Wohnhaus", "wert_fl": 370, "wert_text": "370",
              "datum_text": "1. Oktober 1817", "jahr": 1817 }
          ] } ],
      "besitzerfolge": [
        { "nachfolger": false,
          "besitzer": [
            { "name": "Hans Graus", "person_ids": ["p31"], "berufe": [],
              "ab": null, "bis": null, "genannt": null, "zeitraum_quellen": [1796, 1817],
              "belege": [
                { "quelle": "bvii1", "angabe": "Nr. 179 ½", "rolle": "Besitzer",
                  "jahr": null, "name_original": "Hans Graus",
                  "als": { "zaehlung": "Zählung 1796", "nr": "179 ½" } } ] } ] },
        { "nachfolger": false,
          "besitzer": [
            { "name": "Joseph Hepp", "person_ids": ["p812"], "berufe": ["Bäcker"],
              "ab": null, "bis": null, "genannt": null, "zeitraum_quellen": [1817, 1871],
              "belege": [
                { "quelle": "bvii4", "angabe": "Nr. 180, fortl. Nr. 77", "rolle": "Besitzer",
                  "jahr": null, "name_original": "Joseph Hepp", "als": null } ] },
            { "name": "Joseph Miltenberger", "person_ids": ["p813"], "berufe": [],
              "ab": null, "bis": null, "genannt": null, "zeitraum_quellen": [1817, 1871],
              "belege": [ "…" ] } ] },
        { "nachfolger": true,
          "besitzer": [
            { "name": "Adam Hepp", "person_ids": ["p814"], "berufe": [],
              "ab": null, "bis": null, "genannt": null, "zeitraum_quellen": [1817, 1871],
              "belege": [ "…" ] } ] }
      ] }
  ],
  "zuordnungen": [
    { "alt": { "zaehlung": "Zählung 1796", "nr": "179 ½" },
      "neu": { "zaehlung": "Zählung 1817", "nr": "180" },
      "status": "sicher", "begruendung": "Belege: Hans Graus" }
  ],
  "personen": [
    { "id": "p812", "name": "Joseph Hepp", "vorname": "Joseph", "nachname": "Hepp",
      "berufe": ["Bäcker"], "vater": null, "soehne": ["p814"] },
    { "id": "p814", "name": "Adam Hepp", "vorname": "Adam", "nachname": "Hepp",
      "berufe": [], "vater": "p812", "soehne": [] }
  ],
  "plaene": [
    { "name": "Hausnummernplan 1833", "zaehlung": "Zählung 1817", "jahr": 1833,
      "von": null, "bis": null, "herkunft": "nach der Uraufnahme, nachgezeichnet",
      "rahmen": [0.0, 0.0, 1200.0, 800.0],
      "flaechen": [
        { "art": "haus", "pfad": "M 410 220 L 450 220 L 450 260 L 410 260 Z",
          "nr": "180", "beschriftung": "180", "name": null, "text": [428.5, 243.0],
          "von": null, "bis": null },
        { "art": "gebaeude", "pfad": "M 500 100 L 540 100 L 540 130 L 500 130 Z",
          "nr": null, "beschriftung": "Kirche", "name": "Kirche", "text": [520.0, 118.0],
          "von": null, "bis": null },
        { "art": "wasser", "pfad": "M 0 700 L 1200 690 L 1200 760 L 0 770 Z",
          "nr": null, "beschriftung": null, "name": null, "text": null,
          "von": null, "bis": null }
      ],
      "beschriftungen": [
        { "text": "Hauptstraße", "x": 600.0, "y": 300.0, "groesse": 12.0, "winkel": -8.5 }
      ],
      "zeichnungen": [
        { "art": "grundstueck", "name": "Fl.-Nr. 112", "haeuser": ["180"],
          "punkte": [[400.0, 210.0], [460.0, 210.0], [460.0, 270.0], [400.0, 270.0]],
          "breiten": [], "von": null, "bis": 1861 },
        { "art": "strasse", "name": "Kirchgasse", "haeuser": [],
          "punkte": [[380.0, 280.0], [600.0, 275.0]], "breiten": [8.0, 12.0],
          "von": null, "bis": null }
      ] }
  ]
}
```

(„…“ steht im Beispiel für weggelassene Einträge; im Export stehen dort vollständige Belege.)

## Felder

**Oben**
- `format`: `hausgeschichte/1` (siehe „Versionen“).
- `erzeugt`: Zeitpunkt des Exports (RFC 3339, UTC).
- `quellen`: alle Quellen (Bücher, Bestände), sortiert nach Beginn und Signatur.
- `zaehlungen`: die Hausnummerierungen, die im Export vorkommen (mit Häusern oder Plänen), nach Beginn.
- `haeuser`: alle Häuser mit mindestens einer Fundstelle, nach Hausnummer sortiert (bei gleicher Nummer nach Zählung). Dieselbe Nummer kann in mehreren Zählungen vorkommen; ein Haus ist eindeutig durch `zaehlung` und `nr`.
- `zuordnungen`: dasselbe Haus in zwei Zählungen, früher → später.
- `personen`: alle Personen mit mindestens einer Nennung bei einem Haus.
- `plaene`: die Karten mit ihren Flächen und Beschriftungen.

**Hausverweis** (in `zuordnungen` und Belegen)
- `{ "zaehlung": "Zählung 1796", "nr": "179 ½" }`: Name der Zählung und Hausnummer, wie `haeuser[].zaehlung` und `haeuser[].nr`.

**Quelle**
- `id`: Kennung im Export, aus der Signatur gebildet („B VII 4“ → `bvii4`), ohne Signatur `q<n>`.
- `titel`, `signatur`, `archiv`, `typ`: wie in der Projektdatei erfasst.
- `von`, `bis`: Zeitraum der Quelle in Jahren.
- `bearbeitung`: wer die Abschrift oder Erfassung gemacht hat.
- `abschrift_von`: `id` der Vorlage, wenn die Quelle eine Zweitschrift ist (B VII 2 von B VII 1), sonst `null`.

**Zählung**
- `name`: Name der Zählung („Zählung 1817“), zugleich der Wert von `haeuser[].zaehlung`.
- `von`, `bis`: Zeitraum, in dem die Nummern galten, oder `null`.

**Haus**
- `nr`: Hausnummer in einheitlicher Schreibweise („101“, „101 ½“, „109 a“).
- `sort`: Sortierschlüssel („101 ½“ = 101.5, „109 b“ = 109.02).
- `zaehlung`: Name der Zählung, in der die Nummer gilt (Eintrag in `zaehlungen`, dort mit Zeitraum). Ein Text und kein Objekt, damit Leser, die das Feld schon als Text erwarten, weiterlaufen.
- `fundstellen`: die Stellen in den Quellen, die dieses Haus nennen, nach Quelle und Zeile sortiert.
- `besitzerfolge`: die fortlaufende Besitzerfolge in Stufen (siehe unten).

**Fundstelle**
- `quelle`: `id` der Quelle.
- `angabe`: die Stelle in der Quelle, so wie man sie zitiert („Nr. 101“, „Fol. 51, Nr. 101“, „Beigelegte Urkunden Nr. 3“). Kommt dieselbe Nummer in einem Buch mehrmals vor, steht „(Eintrag k)“ dahinter.
- `zeilen`: erste und letzte Zeile in der Abschrift (Tabellenzeilen wie in LibreOffice), oder `null`.
- `status`: `ok` oder `pruefen`, wenn eine Deutung unsicher ist. Die Website kennzeichnet solche Angaben als „Lesung unsicher“.
- `pruefgrund`: die offenen Prüfgründe als Liste, etwa `["unbekannter Zusatz: Ki. („Killian Graus Ki.“)", "Zeile 3: nicht zugeordnet"]`; leer bei `ok`. Ein Grund kann am Ende in „(„…“)“ den Namen nennen, an dem er auffiel.
- `von_ki`: `true`, wenn eine KI die Fundstelle eingetragen hat, sonst `false`. Auch, wenn eine KI sie im Lesepult gelesen hat.
- `unsicher`: `true`, wenn die Fundstelle erst nach dem Prüfen zählen soll, gleich ob eine KI oder ein Mensch sie eingetragen hat. Was eine KI ohne Zweifel eingetragen hat, steht mit `status: "pruefen"`, aber `unsicher: false` da: Es zählt und gehört als „KI, ungeprüft“ gekennzeichnet.
- `original`: der Wortlaut der Abschrift, eine Zeile pro Eintrag, Spalten mit Tabulator getrennt.
- `lage`: Lagehinweise aus der Quelle („in der Kirchgasse“), oder `null`.
- `bemerkung`: Inhalt der Bemerkungsspalte, ungedeutet, oder `null`.
- `personen`: die genannten Personen in der Reihenfolge der Quelle.
- `gebaeude`: die genannten Gebäude in der Reihenfolge der Quelle.

**Person (eine Nennung an dieser Fundstelle)**
- `person_id`: die Person hinter der Nennung (Eintrag in `personen`). Gleiche `person_id` an zwei Fundstellen heißt: in der Projektdatei als dieselbe Person geführt. Gleicher Name allein heißt das nicht (Vater und Sohn tragen oft denselben).
- `name`: Vorname und Nachname, wie gedeutet.
- `original`: der Name so, wie er in der Quelle steht, mit allen Zusätzen.
- `zusatz`: Stand, Amt oder Institution („Witwe des Kilian“, „Schultheis“), oder `null`.
- `beruf`: der genannte Beruf, oder `null`.
- `rolle`: Art der Nennung: `Besitzer`, `Eintritt`, `Austritt`, `Urkunde`, `Attest`.
- `reihenfolge`: Stelle in der Besitzerfolge dieser Fundstelle (gleiche Zahl = gemeinsam genannt).
- `datum_text`: das Datum so, wie es in der Quelle bei dieser Person steht, oder `null`.
- `jahr`: das Jahr, nur wenn die Quelle es dieser Person eindeutig zuordnet.

**Gebäude**
- `bezeichnung`: wie in der Quelle („Scheuer“, „Stallung an der Langgasse“); eine Bemerkung wie die Nebennummer steht in Klammern dahinter („Scheuer (Nr. 306)“).
- Eine Neuschätzung (zweiter Wert) ist ein eigener Eintrag mit derselben Bezeichnung direkt hinter dem ersten; das Datum steht bei der Neuschätzung.
- `wert_fl`: Versicherungswert in ganzen Gulden, wenn er sich lesen lässt („400“, „100 fl.“, „1.200“; bei „37 1/2“ oder „12 fl. 30 kr.“ die ganzen Gulden).
- `wert_text`: der Wert, wie er dasteht (auch „600/1400“ oder „370 240“).
- `datum_text`, `jahr`: Datum zum Gebäude, wie in der Quelle, und dessen Jahr.

**Besitzerfolge** (je Haus, wie in der App unter „Folge“)

Jede Person steht einmal, mit allen ihren Nennungen als Belegen, über alle Quellen des Hauses und über die Häuser anderer Zählungen, die ihm *sicher* zugeordnet sind. Die Reihenfolge kommt aus der Folge der Namen in einer Fundstelle („X nun Y“), sonst aus den Jahren in den Quellen. Benachbarte Einträge mit gleich klingendem Namen sind zusammengefasst.
- Stufe:
  - `nachfolger`: `true`, wenn die Stufe in der Quelle ausdrücklich als Nachfolger der vorigen genannt ist („nun“, neue Zeile nach einer Gebäudezeile); ein Jahr steht dafür nicht in der Quelle.
  - `besitzer`: die gleichzeitig („und“) genannten Besitzer; meist einer.
- Besitzer:
  - `name`: Name aus der ersten Nennung, die kein Eintritt oder Austritt ist.
  - `person_ids`: die Personen (`personen[].id`), die dieser Eintrag zusammenfasst; mehrere, wenn gleich klingende Nennungen in der Projektdatei getrennte Personen sind.
  - `berufe`: alle genannten Berufe, in der Reihenfolge der Nennung.
  - `ab`: frühestes Jahr eines Eintritts, `bis`: spätestes Jahr eines Austritts; sonst `null`.
  - `genannt`: `[kleinstes, größtes]` Jahr der übrigen Nennungen, nur wenn die Quelle ein Jahr angibt, sonst `null`.
  - `gesichert`: `false`, wenn alle Belege noch unsicher sind. Sonst stammen `ab`, `bis` und `genannt` nur aus den sicheren.
  - `zeitraum_quellen`: `[frühestes von, spätestes bis]` der Quellen mit Belegen, oder `null`. Ein Anhaltspunkt, keine Besitzzeit.
  - `belege`: die Nennungen in der Reihenfolge der Folge, je mit `quelle` (`id`), `angabe`, `rolle`, `jahr`, `name_original` und `als`: der Hausverweis, wenn die Fundstelle bei einem anderen Haus steht (frühere Nummer in einer anderen Zählung), sonst `null`. `ki_offen` ist `true`, wenn eine KI die Fundstelle eingetragen und noch kein Mensch sie bestätigt hat, `unsicher` wie bei der Fundstelle. Über `quelle`, `angabe` und das Haus (`als` oder das eigene) findet man die Fundstelle in `haeuser`.

**Zuordnung**
- `alt`, `neu`: Hausverweise auf die frühere und die spätere Nummer. Meist stehen beide Häuser in `haeuser`; ein Haus ohne Fundstelle fehlt dort.
- `status`: `vorschlag` (aus dem Abgleich der Hausfolgen, noch nicht geprüft) oder `sicher`. Abgelehnte Zuordnungen fehlen. Nur sichere fließen in die `besitzerfolge` ein.
- `begruendung`: warum die Häuser zusammengehören („Belege: Hans Graus, Eva Kraus“), oder `null`.

**Person (Eintrag in `personen`)**
- `id`: Kennung im Export, `p<n>`. Sie bleibt über Exporte gleich, solange die Person in der Projektdatei nicht mit einer anderen zusammengeführt und die Projektdatei nicht neu aufgebaut wird. Sie taugt zum Verknüpfen innerhalb einer Datei, nicht für dauerhafte Adressen (URLs).
- `name`, `vorname`, `nachname`: wie in der Projektdatei gedeutet.
- `berufe`: Beruf der Person und alle Berufe ihrer Nennungen, ohne Doppelte.
- `vater`: `id` des Vaters, wenn in der App als Vater und Sohn verknüpft, sonst `null`.
- `soehne`: `id`s der so verknüpften Söhne.

**Plan**
- `name`, `jahr`, `herkunft`: wie in der App erfasst.
- `zaehlung`: Name der Zählung, in der die Hausnummern des Plans gelten.
- `von`, `bis`: Gültigkeit des Plans in Jahren, oder `null` (für einen späteren Zeitregler).
- `rahmen`: sichtbarer Ausschnitt in Plankoordinaten `[x, y, Breite, Höhe]`, passend als SVG-`viewBox`.
- `flaechen`: die Flächen in Zeichenfolge (spätere liegen oben).
- `beschriftungen`: Texte außerhalb der Flächen (Straßennamen, Titel, Hinweise).
- `zeichnungen`: in der App gezeichnete Grundstücke und Straßen; sie liegen unter den Häusern, die Straßen zuunterst.

Die Grundlage selbst (SVG oder Bild) steht nicht im Export; bei einem Bild sind die Plankoordinaten Pixel, und ohne das Bild bleiben nur die gesetzten Punkte. Bei einer SVG lässt sich der Plan aus `rahmen`, `flaechen` und `beschriftungen` zeichnen.

**Fläche**
- `art`: `haus`, `gebaeude` (besonderes Gebäude mit Namen, etwa die Kirche), `wasser`, `strasse`, `punkt` (von Hand gesetztes Haus ohne eigene Fläche im Plan, kleiner Kreis an ungefährer Stelle) oder `sonstiges`. Weitere Arten können dazukommen; Unbekanntes wie `sonstiges` behandeln.
- `pfad`: SVG-Pfad (`d`) in Plankoordinaten, alle Transformationen schon angewandt.
- `nr`: Hausnummer des zugeordneten Hauses in der Zählung des Plans, nur wenn dieses Haus in `haeuser` steht; sonst `null`.
- Teilen sich mehrere Häuser eine Fläche, steht sie je Haus einmal da, mit gleichem `pfad` und eigenem `text`.
- `beschriftung`: Text in der Fläche, wie im Plan (Hausnummer oder Name), oder `null`.
- `name`: Name eines besonderen Gebäudes, oder `null`.
- `text`: Lage der Beschriftung `[x, y]` (Mitte des Textes), oder `null`.
- `von`, `bis`: Gültigkeit der Fläche in Jahren, oder `null`.

**Zeichnung**
- `art`: `grundstueck` oder `strasse`.
- `name`: Straßenname, beim Grundstück Name oder Flurnummer, oder `null`.
- `haeuser`: Hausnummern in der Zählung des Plans, zu denen das Grundstück gehört; nur Häuser, die in `haeuser` oben stehen. Bei Straßen leer.
- `punkte`: Ecken des Grundstücks (Vieleck, ohne Wiederholung der ersten) oder Mittellinie der Straße.
- `breiten`: Breite der Straße an jedem Punkt, dazwischen gleichmäßig; beim Grundstück leer.
- `von`, `bis`: gibt es seit diesem Jahr und bis vor dieses Jahr, oder `null`.

**Beschriftung**
- `text`; `x`, `y`: geschätzte Mitte des Textes (zeichnen mit `text-anchor="middle"` und `dominant-baseline="central"`); `groesse`: Schriftgröße in Plankoordinaten; `winkel`: Drehung in Grad im Uhrzeigersinn um diesen Punkt.

## Personendaten

Der Export filtert nichts: Was angezeigt wird, entscheidet die Website (Schutzfristen für Lebende und jüngst Verstorbene). Personenbezogene Daten stehen in diesen Feldern:

| Ort | Felder |
|---|---|
| `haeuser[].fundstellen[]` | `original` (Wortlaut mit Namen, Berufen, Daten), `bemerkung`, `lage`, `pruefgrund` (kann den Namen nennen, an dem der Grund auffiel) |
| `haeuser[].fundstellen[].personen[]` | alle Felder: `person_id`, `name`, `original`, `zusatz`, `beruf`, `rolle`, `datum_text`, `jahr` |
| `haeuser[].fundstellen[].gebaeude[]` | `datum_text`, `jahr` (Zeitpunkt einer Schätzung, oft ein Besitzwechsel) |
| `haeuser[].besitzerfolge[].besitzer[]` | alle Felder, auch in `belege[]` (`name_original`, `jahr`) |
| `personen[]` | alle Felder, dazu die Verwandtschaft über `vater` und `soehne` |
| `zuordnungen[]` | `begruendung` (nennt Namen) |

Keine Personendaten tragen `quellen`, `zaehlungen` und `plaene` (die Beschriftungen sind Hausnummern, Gebäude- und Straßennamen).

Wer Fundstellen schwärzt, muss dieselben Personen auch in `besitzerfolge`, `personen` und `zuordnungen[].begruendung` schwärzen: Die Besitzerfolge fasst Nennungen aus mehreren Fundstellen (auch anderer Häuser) zusammen; ein Besitzer ist geschützt, sobald einer seiner Belege auf eine geschützte Fundstelle zeigt.
