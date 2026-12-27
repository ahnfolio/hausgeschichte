-- Dauerhafte Kennung je Person: zufällig, nie an eine andere vergeben (anders als `id`, die
-- SQLite nach dem Löschen wieder nutzt). Der Trigger vergibt sie, damit kein Weg sie vergisst.
ALTER TABLE persons ADD COLUMN kennung TEXT;
UPDATE persons SET kennung = lower(hex(randomblob(16)));
CREATE UNIQUE INDEX persons_kennung ON persons(kennung);
CREATE TRIGGER persons_kennung_vergeben AFTER INSERT ON persons WHEN NEW.kennung IS NULL
BEGIN
    UPDATE persons SET kennung = lower(hex(randomblob(16))) WHERE id = NEW.id;
END;

-- Angaben zur Projektdatei selbst: genau eine Zeile.
-- `lesbar_ab`: Wer dieses Schema oder ein neueres kennt, versteht die Datei auch lesend. Schema 6
-- ergänzt nur, deshalb 5. Eine spätere Umstellung setzt den Wert auf ihre eigene Nummer, sobald
-- Vorhandenes etwas anderes bedeutet oder wegfällt.
CREATE TABLE projekt_angaben (
    id        INTEGER PRIMARY KEY CHECK (id = 1),
    kennung   TEXT NOT NULL,
    lesbar_ab INTEGER NOT NULL
);
INSERT INTO projekt_angaben (id, kennung, lesbar_ab) VALUES (1, lower(hex(randomblob(16))), 5);

-- Wohin frühere oder geteilte Kennungen führen, immer zu einer lebenden Person.
-- 'zusammen': die Person ging in dieser auf; 'abgeteilt': ein Teil ihrer Nennungen ist hier.
CREATE TABLE personen_verlauf (
    kennung   TEXT NOT NULL,
    person_id INTEGER NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    art       TEXT NOT NULL CHECK (art IN ('zusammen', 'abgeteilt')),
    PRIMARY KEY (kennung, person_id)
);
CREATE INDEX personen_verlauf_person ON personen_verlauf(person_id);
