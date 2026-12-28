-- Eigene Eintragsarten aus dem Lesepult (`lesepult-aufbereitung/2`). Nur Ergänzungen: Wer Schema 8
-- liest, liest auch 9 (`lesbar_ab` bleibt).

-- `zaehlt`: nennt Besitzer oder Gebäude (eigene Eintragsart) und ein sicheres Haus; dann steht die
-- Fundstelle in Besitzerfolge, Wertgeschichte und Export wie jede andere.
ALTER TABLE lesepult_eintraege ADD COLUMN zaehlt INTEGER NOT NULL DEFAULT 0;

-- `platz`: Reihenfolge im Eintrag. `wohnt` kann jetzt auch 'unbekannt' sein: Die Quelle sagt es
-- nicht, und im Lesepult ist auch nicht danach gefragt.
ALTER TABLE lesepult_nennungen ADD COLUMN platz INTEGER NOT NULL DEFAULT 0;
UPDATE lesepult_nennungen SET platz = (SELECT count(*) FROM lesepult_nennungen x
    WHERE x.eintrag = lesepult_nennungen.eintrag AND x.rowid < lesepult_nennungen.rowid);

-- Eine Gebäudezeile eines Eintrags und das Gebäude hier; `building_id` ist NULL, wenn es hier
-- gelöscht wurde. Hat eine Zeile mehrere Werte, folgt der Kennung ab dem zweiten „/“ und das Feld.
CREATE TABLE lesepult_zeilen (
    kennung     TEXT PRIMARY KEY,
    eintrag     TEXT NOT NULL REFERENCES lesepult_eintraege(kennung) ON DELETE CASCADE,
    building_id INTEGER UNIQUE REFERENCES buildings(id) ON DELETE SET NULL,
    entfallen   INTEGER NOT NULL DEFAULT 0,
    stand       TEXT NOT NULL
);
CREATE INDEX lesepult_zeilen_eintrag ON lesepult_zeilen(eintrag);

-- Was aus dem Lesepult nicht in Besitzerfolge, Wertgeschichte und Export gehört: Kirchenbücher,
-- Einträge mit vermutetem Haus und an den übrigen Fundstellen alle, die dort nicht Besitzer sind.
CREATE VIEW lesepult_fundstellen_daneben AS
    SELECT citation_id AS id FROM lesepult_eintraege WHERE citation_id IS NOT NULL AND zaehlt = 0;
CREATE VIEW lesepult_ereignisse_daneben AS
    SELECT ec.event_id AS id FROM event_citations ec
    JOIN lesepult_eintraege l ON l.citation_id = ec.citation_id
    JOIN events e ON e.id = ec.event_id
    WHERE l.zaehlt = 0 OR e.typ NOT IN ('Besitzer', 'Eintritt', 'Austritt');
