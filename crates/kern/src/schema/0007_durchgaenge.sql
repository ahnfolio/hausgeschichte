-- Durchgänge: Einträge, die ein anderes Programm (art 'ki') auf einmal gemacht hat. Die Nummer
-- wird nie wieder vergeben, auch nicht nach dem Zurücknehmen; die Zeile bleibt.
-- `sicherung`: Dateiname der Kopie vor dem ersten Eintrag, im Ordner der Projektdatei.
-- `sicherung_stand`: Änderungszähler dieser Kopie beim Anlegen; weicht er ab, arbeitet jemand
-- darin, und sie wird nicht mehr gelöscht.
CREATE TABLE durchgaenge (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    art             TEXT NOT NULL,
    programm        TEXT NOT NULL,
    beschreibung    TEXT NOT NULL,
    begonnen        TEXT NOT NULL,
    sicherung       TEXT,
    sicherung_stand INTEGER,
    zurueckgenommen INTEGER NOT NULL DEFAULT 0
);

-- `durchgang_stand`: Prüfsumme des Inhalts beim Eintragen. Weicht der heutige Inhalt ab, hat ihn
-- inzwischen jemand geändert. Fundstellen mit `durchgang_id` und `status = 'pruefen'` hat noch
-- kein Mensch bestätigt; `projekt_angaben.lesbar_ab` ist 7, solange es welche mit `durchgang_id`
-- gibt.
ALTER TABLE sources ADD COLUMN durchgang_id INTEGER REFERENCES durchgaenge(id);
ALTER TABLE sources ADD COLUMN durchgang_stand TEXT;
ALTER TABLE citations ADD COLUMN durchgang_id INTEGER REFERENCES durchgaenge(id);
ALTER TABLE citations ADD COLUMN durchgang_stand TEXT;
CREATE INDEX citations_durchgang ON citations(durchgang_id) WHERE durchgang_id IS NOT NULL;

-- Vorschläge zu Vorhandenem; entschieden wird in der App.
-- `inhalt`: JSON mit Gegenstand und neuem Inhalt; `vorher`: Stand, auf den er sich bezieht.
CREATE TABLE vorschlaege (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    durchgang_id INTEGER NOT NULL REFERENCES durchgaenge(id),
    inhalt       TEXT NOT NULL,
    vorher       TEXT NOT NULL,
    grund        TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'offen' CHECK (status IN ('offen', 'angenommen', 'abgelehnt'))
);
