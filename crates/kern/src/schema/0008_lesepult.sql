-- Übergabe aus dem Lesepult (`lesepult-aufbereitung/1` und `/2`). Eine Zeile je Lesepult-Projekt.
-- `automatisch`: spätere Änderungen ohne Nachfrage übernehmen.
CREATE TABLE lesepult_projekte (
    herkunft    TEXT PRIMARY KEY,
    titel       TEXT NOT NULL,
    nummer      INTEGER NOT NULL,
    pruefsumme  TEXT NOT NULL,
    eingelesen  TEXT NOT NULL,
    automatisch INTEGER NOT NULL DEFAULT 1
);

-- Wie Zählungen und Bände dort heißen und was sie hier sind. `von`, `bis`: zuletzt übernommen. `angelegt`: durch das Einlesen
-- entstanden, verschwindet beim Entfernen wieder, wenn sonst nichts daran hängt.
CREATE TABLE lesepult_zaehlungen (
    herkunft    TEXT NOT NULL REFERENCES lesepult_projekte(herkunft) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    zaehlung_id INTEGER NOT NULL REFERENCES zaehlungen(id) ON DELETE CASCADE,
    angelegt    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (herkunft, name)
);
CREATE TABLE lesepult_baende (
    herkunft  TEXT NOT NULL REFERENCES lesepult_projekte(herkunft) ON DELETE CASCADE,
    band      TEXT NOT NULL,
    source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    angelegt  INTEGER NOT NULL DEFAULT 0,
    von       INTEGER,
    bis       INTEGER,
    PRIMARY KEY (herkunft, band)
);

-- Ein Eintrag der Abschrift und seine Fundstelle hier. Wurde sie hier gelöscht, bleibt die Zeile
-- mit `citation_id` NULL, damit der Eintrag nicht von selbst wiederkommt.
-- `platz`: Reihenfolge in der Datei. `stand`: zuletzt übernommener Inhalt als JSON.
-- `entfallen`: im Lesepult weg, hier auf Wunsch behalten. `zaehlt`: nennt Besitzer oder Gebäude
-- (eigene Eintragsart) und ein sicheres Haus; dann steht die Fundstelle in Besitzerfolge,
-- Wertgeschichte und Export wie jede andere.
CREATE TABLE lesepult_eintraege (
    kennung       TEXT PRIMARY KEY,
    herkunft      TEXT NOT NULL REFERENCES lesepult_projekte(herkunft) ON DELETE CASCADE,
    citation_id   INTEGER UNIQUE REFERENCES citations(id) ON DELETE SET NULL,
    band          TEXT NOT NULL,
    seite         TEXT NOT NULL,
    platz         INTEGER NOT NULL,
    haus_vermutet INTEGER NOT NULL DEFAULT 0,
    haus_grund    TEXT,
    zaehlt        INTEGER NOT NULL DEFAULT 0,
    entfallen     INTEGER NOT NULL DEFAULT 0,
    stand         TEXT NOT NULL
);
CREATE INDEX lesepult_eintraege_herkunft ON lesepult_eintraege(herkunft);

-- Eine Nennung darin. `wohnt`: 'ja', 'nein', 'zur_trauung_genannt', 'offen' (im Lesepult ist
-- danach gefragt), 'unbekannt' (die Quelle sagt es nicht). `platz`: Reihenfolge im Eintrag.
-- `namenshilfe`: Der Name wurde mit Hilfe dieser Projektdatei gelesen und ist kein eigener Beleg. `nach_regel`: nur
-- von Regeln, nicht von einem Menschen mit anderen Nennungen zusammengefasst. `vater_gesetzt`,
-- `mutter_gesetzt`: Den Elternteil an der Person hat das Einlesen eingetragen.
CREATE TABLE lesepult_nennungen (
    kennung        TEXT PRIMARY KEY,
    eintrag        TEXT NOT NULL REFERENCES lesepult_eintraege(kennung) ON DELETE CASCADE,
    event_id       INTEGER UNIQUE REFERENCES events(id) ON DELETE SET NULL,
    wohnt          TEXT NOT NULL,
    namenshilfe    INTEGER NOT NULL DEFAULT 0,
    nach_regel     INTEGER NOT NULL DEFAULT 0,
    vater_gesetzt  INTEGER NOT NULL DEFAULT 0,
    mutter_gesetzt INTEGER NOT NULL DEFAULT 0,
    platz          INTEGER NOT NULL DEFAULT 0,
    entfallen      INTEGER NOT NULL DEFAULT 0,
    stand          TEXT NOT NULL
);
CREATE INDEX lesepult_nennungen_eintrag ON lesepult_nennungen(eintrag);

-- Eine Gebäudezeile darin und das Gebäude hier; `building_id` ist NULL, wenn es hier gelöscht
-- wurde. Hat eine Zeile mehrere Werte, folgt der Kennung ab dem zweiten „/“ und das Feld.
CREATE TABLE lesepult_zeilen (
    kennung     TEXT PRIMARY KEY,
    eintrag     TEXT NOT NULL REFERENCES lesepult_eintraege(kennung) ON DELETE CASCADE,
    building_id INTEGER UNIQUE REFERENCES buildings(id) ON DELETE SET NULL,
    entfallen   INTEGER NOT NULL DEFAULT 0,
    stand       TEXT NOT NULL
);
CREATE INDEX lesepult_zeilen_eintrag ON lesepult_zeilen(eintrag);

-- Was nur ein Mensch entscheiden kann. `inhalt`: JSON.
CREATE TABLE lesepult_fragen (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    herkunft   TEXT NOT NULL REFERENCES lesepult_projekte(herkunft) ON DELETE CASCADE,
    art        TEXT NOT NULL,
    gegenstand TEXT NOT NULL,
    inhalt     TEXT NOT NULL,
    status     TEXT NOT NULL DEFAULT 'offen' CHECK (status IN ('offen', 'beantwortet')),
    UNIQUE (herkunft, art, gegenstand)
);

-- Kopien der Projektdatei vor einer Übernahme (Dateiname und Änderungszähler beim Anlegen).
CREATE TABLE lesepult_sicherungen (
    name  TEXT PRIMARY KEY,
    tag   TEXT NOT NULL,
    stand INTEGER
);

-- Quellen von hier, die zum Klären von Abkürzungen ans Lesepult gegeben sind. Ihre Fundstellen
-- bleiben Belege wie vorher und stehen deshalb nicht in `lesepult_eintraege`. `pruefsumme`: der
-- zuletzt zurückgenommenen Übergabe.
CREATE TABLE ausleihen (
    herkunft   TEXT PRIMARY KEY,
    source_id  INTEGER REFERENCES sources(id) ON DELETE SET NULL,
    titel      TEXT NOT NULL,
    ausgegeben TEXT NOT NULL,
    pruefsumme TEXT
);

-- `vorname`, `nachname`, `beruf`: wie ausgegeben oder zuletzt zurückgenommen, für den Vergleich.
CREATE TABLE ausleihe_nennungen (
    kennung  TEXT PRIMARY KEY,
    herkunft TEXT NOT NULL REFERENCES ausleihen(herkunft) ON DELETE CASCADE,
    event_id INTEGER REFERENCES events(id) ON DELETE SET NULL,
    vorname  TEXT NOT NULL,
    nachname TEXT NOT NULL,
    beruf    TEXT NOT NULL
);
CREATE INDEX ausleihe_nennungen_event ON ausleihe_nennungen(event_id);
CREATE INDEX ausleihe_nennungen_herkunft ON ausleihe_nennungen(herkunft);
CREATE INDEX ausleihen_quelle ON ausleihen(source_id);

-- Ehepaare: zwei Nennungen derselben Fundstelle.
CREATE TABLE ehepaare (
    a INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    b INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
CREATE INDEX ehepaare_b ON ehepaare(b);

-- Fundstellen aus dem Lesepult und alle Nennungen daran.
CREATE VIEW lesepult_fundstellen AS
    SELECT citation_id AS id FROM lesepult_eintraege WHERE citation_id IS NOT NULL;
CREATE VIEW lesepult_ereignisse AS
    SELECT ec.event_id AS id FROM event_citations ec
    JOIN lesepult_eintraege l ON l.citation_id = ec.citation_id;

-- Davon, was nicht in Besitzerfolge, Wertgeschichte und Export gehört: Kirchenbücher, Einträge mit
-- vermutetem Haus und an den übrigen Fundstellen alle, die dort nicht Besitzer sind.
CREATE VIEW lesepult_fundstellen_daneben AS
    SELECT citation_id AS id FROM lesepult_eintraege WHERE citation_id IS NOT NULL AND zaehlt = 0;
CREATE VIEW lesepult_ereignisse_daneben AS
    SELECT ec.event_id AS id FROM event_citations ec
    JOIN lesepult_eintraege l ON l.citation_id = ec.citation_id
    JOIN events e ON e.id = ec.event_id
    WHERE l.zaehlt = 0 OR e.typ NOT IN ('Besitzer', 'Eintritt', 'Austritt');
