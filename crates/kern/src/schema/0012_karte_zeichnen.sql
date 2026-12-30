-- In der App gezeichnete Grundstücke und Straßen eines Plans. `punkte` ist eine JSON-Liste in
-- Plankoordinaten: beim Grundstück die Ecken [x, y], bei der Straße die Mittellinie mit der
-- Breite an jedem Punkt [x, y, breite]. `von` und `bis`: ab diesem Jahr, bis vor dieses Jahr.
CREATE TABLE plan_zeichnungen (
    id      INTEGER PRIMARY KEY,
    plan_id INTEGER NOT NULL REFERENCES plaene(id) ON DELETE CASCADE,
    art     TEXT NOT NULL CHECK (art IN ('grundstueck', 'strasse')),
    -- Straßenname, beim Grundstück Name oder Flurnummer
    name    TEXT,
    punkte  TEXT NOT NULL,
    von     INTEGER,
    bis     INTEGER
);
CREATE INDEX plan_zeichnungen_plan ON plan_zeichnungen(plan_id);

-- Zu welchen Häusern ein Grundstück gehört (keines, eines oder mehrere)
CREATE TABLE plan_zeichnung_haeuser (
    zeichnung_id INTEGER NOT NULL REFERENCES plan_zeichnungen(id) ON DELETE CASCADE,
    haus_id      INTEGER NOT NULL REFERENCES houses(id) ON DELETE CASCADE,
    PRIMARY KEY (zeichnung_id, haus_id)
);
CREATE INDEX plan_zeichnung_haeuser_haus ON plan_zeichnung_haeuser(haus_id);

-- Flächen lassen sich ändern. `pfad_plan`, `text_plan_x`, `text_plan_y`: Form und Lage der
-- Beschriftung aus dem geladenen Plan, festgehalten bei der ersten Änderung.
ALTER TABLE plan_flaechen ADD COLUMN pfad_plan TEXT;
ALTER TABLE plan_flaechen ADD COLUMN text_plan_x REAL;
ALTER TABLE plan_flaechen ADD COLUMN text_plan_y REAL;
-- 1: in der App gezeichnet, nicht aus dem geladenen Plan
ALTER TABLE plan_flaechen ADD COLUMN gezeichnet INTEGER NOT NULL DEFAULT 0;
