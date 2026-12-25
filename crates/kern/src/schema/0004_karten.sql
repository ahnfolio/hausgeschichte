-- Karten: Pläne eines Ortes und ihre Flächen. Ein Plan gehört zu einer Zählung (seine
-- Hausnummern gelten dort); mehrere Pläne sind Ebenen über die Zeit. „von“ und „bis“ an Plan
-- und Fläche bereiten den Zeitregler vor (Issue #4) und werden vorerst nur gespeichert.
CREATE TABLE plaene (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    zaehlung_id INTEGER NOT NULL REFERENCES zaehlungen(id),
    jahr        INTEGER,
    von         INTEGER,
    bis         INTEGER,
    -- Quelle oder Herkunft, etwa „nach der Uraufnahme, nachgezeichnet“
    herkunft    TEXT,
    -- Art der Grundlage: heute 'svg', später auch Bild oder PDF (Issue #3)
    format      TEXT NOT NULL DEFAULT 'svg',
    grundlage   BLOB NOT NULL,
    -- sichtbarer Ausschnitt in Plankoordinaten: x, y, Breite, Höhe
    rahmen_x    REAL NOT NULL,
    rahmen_y    REAL NOT NULL,
    rahmen_b    REAL NOT NULL,
    rahmen_h    REAL NOT NULL,
    notizen     TEXT
);

-- Eine Fläche des Plans. Die Art ist absichtlich ohne CHECK, damit später Arten wie
-- Flurstücke dazukommen können, ohne die Tabelle umzubauen.
CREATE TABLE plan_flaechen (
    id           INTEGER PRIMARY KEY,
    plan_id      INTEGER NOT NULL REFERENCES plaene(id) ON DELETE CASCADE,
    art          TEXT NOT NULL,
    -- SVG-Pfad in Plankoordinaten (Transformationen schon angewandt)
    pfad         TEXT NOT NULL,
    -- id des Elements in der SVG-Grundlage
    kennung      TEXT,
    -- Hausnummer aus dem Plan, sonst der Name
    beschriftung TEXT,
    -- Name eines besonderen Gebäudes (Kirche, Rathaus), auch wenn es eine Nummer hat
    name         TEXT,
    -- Lage der Beschriftung (Mitte) in Plankoordinaten
    text_x       REAL,
    text_y       REAL,
    haus_id      INTEGER REFERENCES houses(id) ON DELETE SET NULL,
    von          INTEGER,
    bis          INTEGER,
    -- Zeichenfolge wie in der SVG: spätere Flächen liegen oben
    reihenfolge  INTEGER NOT NULL
);
CREATE INDEX plan_flaechen_plan ON plan_flaechen(plan_id);
CREATE INDEX plan_flaechen_haus ON plan_flaechen(haus_id);

-- Beschriftungen außerhalb der Flächen: Straßennamen, Titel, Hinweise
CREATE TABLE plan_beschriftungen (
    id      INTEGER PRIMARY KEY,
    plan_id INTEGER NOT NULL REFERENCES plaene(id) ON DELETE CASCADE,
    text    TEXT NOT NULL,
    x       REAL NOT NULL,
    y       REAL NOT NULL,
    groesse REAL NOT NULL,
    -- Drehung in Grad im Uhrzeigersinn
    winkel  REAL NOT NULL DEFAULT 0
);
CREATE INDEX plan_beschriftungen_plan ON plan_beschriftungen(plan_id);
