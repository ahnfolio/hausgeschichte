-- Quellen von hier mit allen Angaben ins Lesepult geben (Umzug). Nur Eigenes der Ausleihe ändert
-- sich; wer Schema 8 liest, liest auch 10 (`lesbar_ab` bleibt).

-- `alles`: umgezogen. 0 ist eine frühere Ausleihe, von der nur Namen und Berufe zurückkommen.
ALTER TABLE ausleihen ADD COLUMN alles INTEGER NOT NULL DEFAULT 0;

-- `stand`: die Angaben, wie ausgegeben oder zuletzt zurückgenommen, für den Vergleich.
-- `eintrag`: Kennung der Fundstelle, `platz`: Reihenfolge darin.
ALTER TABLE ausleihe_nennungen ADD COLUMN stand TEXT NOT NULL DEFAULT '{}';
ALTER TABLE ausleihe_nennungen ADD COLUMN eintrag TEXT NOT NULL DEFAULT '';
ALTER TABLE ausleihe_nennungen ADD COLUMN platz INTEGER NOT NULL DEFAULT 0;
UPDATE ausleihe_nennungen SET stand = json_patch('{}', json_object('vorname', nullif(vorname, ''),
    'nachname', nullif(nachname, ''), 'beruf', nullif(beruf, '')));
ALTER TABLE ausleihe_nennungen DROP COLUMN vorname;
ALTER TABLE ausleihe_nennungen DROP COLUMN nachname;
ALTER TABLE ausleihe_nennungen DROP COLUMN beruf;

CREATE TABLE ausleihe_gebaeude (
    kennung     TEXT PRIMARY KEY,
    herkunft    TEXT NOT NULL REFERENCES ausleihen(herkunft) ON DELETE CASCADE,
    building_id INTEGER REFERENCES buildings(id) ON DELETE SET NULL,
    stand       TEXT NOT NULL
);
CREATE INDEX ausleihe_gebaeude_building ON ausleihe_gebaeude(building_id);
CREATE INDEX ausleihe_gebaeude_herkunft ON ausleihe_gebaeude(herkunft);
