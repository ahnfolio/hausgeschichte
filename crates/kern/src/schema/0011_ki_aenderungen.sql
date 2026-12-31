-- Was eine KI an Vorhandenem selbst geändert hat. Es gilt sofort; `offen` heißt, kein Mensch hat
-- es angesehen. `titel`, `zeilen` (JSON): bisher und neu, festgehalten vor der Änderung.
-- `umkehr` (JSON): jede geänderte Zeile vorher und nachher, zum Zurücknehmen (`umkehr.rs`).
CREATE TABLE ki_aenderungen (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    durchgang_id INTEGER NOT NULL REFERENCES durchgaenge(id),
    inhalt       TEXT NOT NULL,
    titel        TEXT NOT NULL,
    zeilen       TEXT NOT NULL,
    grund        TEXT NOT NULL,
    zeit         TEXT NOT NULL,
    umkehr       TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'offen' CHECK (status IN ('offen', 'geprueft', 'zurueckgenommen'))
);

-- Einträge aus dem Lesepult, die dort eine KI gelesen hat. `ki_offen`: NULL von einem Menschen,
-- 1 von keinem Menschen bestätigt, 0 dort bestätigt.
ALTER TABLE lesepult_eintraege ADD COLUMN ki_offen INTEGER;
ALTER TABLE lesepult_eintraege ADD COLUMN ki_programm TEXT;
-- `inhalt_summe`: Prüfsumme des Eintrags, wie er zuletzt kam. `geprueft_hier`: die, zu der ein
-- Mensch den Eintrag hier geprüft hat; kommt derselbe Inhalt wieder, bleibt er geprüft.
ALTER TABLE lesepult_eintraege ADD COLUMN inhalt_summe TEXT;
ALTER TABLE lesepult_eintraege ADD COLUMN geprueft_hier TEXT;

-- Fundstellen, die hier ein Mensch ansehen soll. `sicher`: Eine KI hat sie ohne Zweifel gelesen;
-- sie zählt schon. Die übrigen zählen erst nach dem Prüfen. Sonst Offenes aus dem Lesepult fehlt,
-- das klärt das Lesepult.
CREATE VIEW zu_pruefen AS
    SELECT c.id AS id, c.durchgang_id IS NOT NULL AND c.pruefgrund IS 'von KI eingetragen' AS sicher
    FROM citations c
    WHERE c.status = 'pruefen' AND c.id NOT IN (SELECT id FROM lesepult_fundstellen)
    UNION ALL
    SELECT c.id, c.status = 'ok' FROM lesepult_eintraege l JOIN citations c ON c.id = l.citation_id
    WHERE l.ki_offen = 1;
