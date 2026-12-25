-- Personen, die als verschieden bestätigt sind (gleich oder ähnlich geschrieben, aber nicht dieselbe)
CREATE TABLE personen_verschieden (
    a INTEGER NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    b INTEGER NOT NULL REFERENCES persons(id) ON DELETE CASCADE,
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
