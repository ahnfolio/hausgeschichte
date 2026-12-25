-- Abschrift: eine Quelle kann die Zweitschrift einer anderen sein (B VII 2 von B VII 1).
ALTER TABLE sources ADD COLUMN abschrift_von INTEGER REFERENCES sources(id) ON DELETE SET NULL;

-- Folge in der Besitzerfolge: wie eine Nennung zur vorigen Nennung ihrer Fundstelle steht.
-- 'gemeinsam': gleichzeitig Besitzer (eine Stufe, „und“); 'nachfolger': ausdrücklich der
-- nächste Besitzer („nun“, neue Zeile nach einer Gebäudezeile); NULL: nicht bestimmt, die
-- Reihenfolge der Quelle gilt.
ALTER TABLE events ADD COLUMN folge TEXT CHECK (folge IN ('gemeinsam', 'nachfolger'));

-- Zuordnungsregeln für Verbindungswörter und Zeilenmuster, je Projekt einstellbar.
-- Muster: ganze Zeile, ohne Rücksicht auf Groß- und Kleinschreibung; „JJJJ“ steht für eine
-- Jahreszahl, „…“ für beliebigen Text. Die Bedeutung sagt, was die Zeile bewirkt.
CREATE TABLE zuordnungsregeln (
    id          INTEGER PRIMARY KEY,
    muster      TEXT NOT NULL,
    bedeutung   TEXT NOT NULL CHECK (bedeutung IN ('nachfolger', 'gemeinsam',
                    'nachfolger_nach_gebaeude', 'dieselbe', 'erben', 'abgang', 'bemerkung')),
    reihenfolge INTEGER NOT NULL
);
INSERT INTO zuordnungsregeln (muster, bedeutung, reihenfolge) VALUES
    ('nun', 'nachfolger', 1),
    ('nunc', 'nachfolger', 2),
    ('nc.', 'nachfolger', 3),
    ('und', 'gemeinsam', 4),
    ('u.', 'gemeinsam', 5),
    ('gemeinschaftlich mit', 'gemeinsam', 6),
    ('Name nach Gebäudezeile', 'nachfolger_nach_gebaeude', 7),
    ('derselbe', 'dieselbe', 8),
    ('dieselbe', 'dieselbe', 9),
    ('Erben', 'erben', 10),
    ('Consorten', 'erben', 11),
    ('abg. JJJJ', 'abgang', 12),
    ('JJJJ abg.', 'abgang', 13),
    ('siehe …', 'bemerkung', 14),
    ('vid. …', 'bemerkung', 15);
