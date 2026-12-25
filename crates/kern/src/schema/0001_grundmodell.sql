-- Grundmodell: Quelle (Buch) und Fundstelle (Stelle darin) getrennt.
CREATE TABLE sources (
    id          INTEGER PRIMARY KEY,
    titel       TEXT NOT NULL,
    typ         TEXT,
    signatur    TEXT,
    archiv      TEXT,
    von         INTEGER,
    bis         INTEGER,
    bearbeitung TEXT,
    notizen     TEXT
);

CREATE TABLE houses (
    id           INTEGER PRIMARY KEY,
    hausnummer   TEXT NOT NULL UNIQUE,
    sortierung   REAL NOT NULL,
    beschreibung TEXT
);

CREATE TABLE citations (
    id           INTEGER PRIMARY KEY,
    source_id    INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    haus_id      INTEGER REFERENCES houses(id),
    angabe       TEXT NOT NULL,
    originaltext TEXT,
    zeilen_von   INTEGER,
    zeilen_bis   INTEGER,
    status       TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'pruefen')),
    pruefgrund   TEXT,
    lage         TEXT,
    bemerkung    TEXT,
    notizen      TEXT
);
CREATE INDEX citations_source ON citations(source_id);
CREATE INDEX citations_haus ON citations(haus_id);

CREATE TABLE persons (
    id          INTEGER PRIMARY KEY,
    vorname     TEXT NOT NULL DEFAULT '',
    nachname    TEXT NOT NULL,
    zusatz      TEXT,
    stand       TEXT,
    beruf       TEXT,
    geburtsjahr INTEGER,
    sterbejahr  INTEGER,
    geschlecht  TEXT,
    vater_id    INTEGER REFERENCES persons(id),
    mutter_id   INTEGER REFERENCES persons(id),
    notizen     TEXT
);

CREATE TABLE events (
    id            INTEGER PRIMARY KEY,
    person_id     INTEGER NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    haus_id       INTEGER REFERENCES houses(id),
    typ           TEXT NOT NULL,
    jahr          INTEGER,
    datum_text    TEXT,
    datum         TEXT,
    reihenfolge   INTEGER,
    name_original TEXT,
    -- Beruf und Zusatz, wie sie an dieser Fundstelle stehen (die Person trägt den ersten)
    beruf         TEXT,
    zusatz        TEXT,
    notizen       TEXT
);
CREATE INDEX events_haus ON events(haus_id);
CREATE INDEX events_person ON events(person_id);

CREATE TABLE event_citations (
    event_id    INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    citation_id INTEGER NOT NULL REFERENCES citations(id) ON DELETE CASCADE,
    PRIMARY KEY (event_id, citation_id)
);
CREATE INDEX event_citations_citation ON event_citations(citation_id);

CREATE TABLE buildings (
    id          INTEGER PRIMARY KEY,
    citation_id INTEGER NOT NULL REFERENCES citations(id) ON DELETE CASCADE,
    haus_id     INTEGER REFERENCES houses(id),
    bezeichnung TEXT NOT NULL,
    wert_fl     INTEGER,
    wert_text   TEXT,
    datum_text  TEXT,
    datum       TEXT
);
CREATE INDEX buildings_citation ON buildings(citation_id);
