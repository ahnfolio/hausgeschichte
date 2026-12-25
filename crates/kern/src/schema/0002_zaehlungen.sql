-- Zählungen: verschiedene Hausnummerierungen eines Ortes. Ein Haus ist „Nummer in einer Zählung“.
CREATE TABLE zaehlungen (
    id      INTEGER PRIMARY KEY,
    name    TEXT NOT NULL UNIQUE,
    von     INTEGER,
    bis     INTEGER,
    notizen TEXT
);
INSERT INTO zaehlungen (id, name) VALUES (1, 'Hausnummern');

ALTER TABLE sources ADD COLUMN zaehlung_id INTEGER NOT NULL DEFAULT 1 REFERENCES zaehlungen(id);

-- houses neu aufbauen: Nummer nur noch je Zählung eindeutig (Ablauf nach der SQLite-Doku)
CREATE TABLE houses_neu (
    id           INTEGER PRIMARY KEY,
    zaehlung_id  INTEGER NOT NULL DEFAULT 1 REFERENCES zaehlungen(id),
    hausnummer   TEXT NOT NULL,
    sortierung   REAL NOT NULL,
    beschreibung TEXT,
    UNIQUE (zaehlung_id, hausnummer)
);
INSERT INTO houses_neu (id, zaehlung_id, hausnummer, sortierung, beschreibung)
    SELECT id, 1, hausnummer, sortierung, beschreibung FROM houses;
DROP TABLE houses;
ALTER TABLE houses_neu RENAME TO houses;

-- Dasselbe Haus in zwei Zählungen (früher → später), mit Belegen
CREATE TABLE haus_zuordnungen (
    id          INTEGER PRIMARY KEY,
    haus_id     INTEGER NOT NULL REFERENCES houses(id) ON DELETE CASCADE,
    ziel_id     INTEGER NOT NULL REFERENCES houses(id) ON DELETE CASCADE,
    status      TEXT NOT NULL DEFAULT 'vorschlag' CHECK (status IN ('vorschlag', 'sicher', 'abgelehnt')),
    begruendung TEXT,
    UNIQUE (haus_id, ziel_id)
);
CREATE INDEX haus_zuordnungen_ziel ON haus_zuordnungen(ziel_id);
