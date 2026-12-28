//! Beruf und Familie einer Person, und was zwei Personen davon gemeinsam haben: die Angaben,
//! mit denen man entscheidet, ob es dieselbe ist.

use std::collections::HashMap;

use rusqlite::Connection;

use crate::personen::Vergleichsname;
use crate::zaehlungen::vereinfachen;
use crate::{Projekt, Result};

/// Name eines Angehörigen, Vor- und Nachname getrennt.
type Name = (String, String);

/// Beruf und Familie einer Person aus allen ihren Nennungen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Umfeld {
    pub berufe: Vec<String>,
    ehepartner: Vec<Name>,
    kinder: Vec<Name>,
    vater: Option<Name>,
    mutter: Option<Name>,
}

fn voll(n: &Name) -> String {
    format!("{} {}", n.0, n.1).trim().to_string()
}

impl Umfeld {
    pub fn ehepartner(&self) -> Vec<String> {
        self.ehepartner.iter().map(voll).collect()
    }

    pub fn kinder(&self) -> Vec<String> {
        self.kinder.iter().map(voll).collect()
    }

    pub fn vater(&self) -> Option<String> {
        self.vater.as_ref().map(voll)
    }

    pub fn mutter(&self) -> Option<String> {
        self.mutter.as_ref().map(voll)
    }

    /// Nichts bekannt.
    pub fn ist_leer(&self) -> bool {
        *self == Umfeld::default()
    }

    /// Gleiche Angehörige, für Menschen: „beide mit Eva Beispiel verheiratet“. Ein Hinweis,
    /// keine Entscheidung.
    pub fn familie_gemeinsam(&self, b: &Umfeld) -> Vec<String> {
        let gleich = |x: &Name, y: &Name| match (
            Vergleichsname::neu(&x.0, &x.1),
            Vergleichsname::neu(&y.0, &y.1),
        ) {
            (Some(x), Some(y)) => x.aehnlich(&y),
            _ => false,
        };
        let treffer = |x: &[Name], y: &[Name]| -> Option<String> {
            x.iter().find(|n| y.iter().any(|m| gleich(n, m))).map(voll)
        };
        let eins = |x: &Option<Name>, y: &Option<Name>| -> Option<String> {
            x.as_ref()
                .zip(y.as_ref())
                .filter(|(x, y)| gleich(x, y))
                .map(|(x, _)| voll(x))
        };
        let mut aus = Vec::new();
        if let Some(n) = treffer(&self.ehepartner, &b.ehepartner) {
            aus.push(trf!("beide mit {n} verheiratet", "both married to {n}"));
        }
        if let Some(n) = treffer(&self.kinder, &b.kinder) {
            aus.push(trf!("beide mit einem Kind {n}", "both with a child {n}"));
        }
        if let Some(n) = eins(&self.vater, &b.vater) {
            aus.push(trf!("beide mit Vater {n}", "both with father {n}"));
        }
        if let Some(n) = eins(&self.mutter, &b.mutter) {
            aus.push(trf!("beide mit Mutter {n}", "both with mother {n}"));
        }
        aus
    }

    /// Ein Beruf, den beide haben.
    pub fn beruf_gemeinsam(&self, b: &Umfeld) -> Option<String> {
        let gleich = |x: &&String| {
            let x = vereinfachen(x);
            !x.is_empty() && b.berufe.iter().any(|y| vereinfachen(y) == x)
        };
        self.berufe
            .iter()
            .find(gleich)
            .map(|n| trf!("beide {n}", "both {n}"))
    }

    /// Familie und Beruf zusammen.
    pub fn gemeinsam(&self, b: &Umfeld) -> Vec<String> {
        let mut aus = self.familie_gemeinsam(b);
        aus.extend(self.beruf_gemeinsam(b));
        aus
    }
}

/// Umfeld aller Personen, zu denen es etwas gibt.
pub(crate) fn umfelder(conn: &Connection) -> Result<HashMap<i64, Umfeld>> {
    let mut aus: HashMap<i64, Umfeld> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT person_id, beruf FROM (\
         SELECT id AS person_id, beruf, 0 AS nr FROM persons \
         UNION ALL SELECT person_id, beruf, id FROM events) \
         WHERE person_id IS NOT NULL AND trim(coalesce(beruf, '')) != '' ORDER BY person_id, nr",
    )?;
    let mut zeilen = stmt.query([])?;
    while let Some(z) = zeilen.next()? {
        let u = aus.entry(z.get(0)?).or_default();
        let b: String = z.get(1)?;
        if !u.berufe.contains(&b) {
            u.berufe.push(b);
        }
    }
    drop(zeilen);
    drop(stmt);
    // Art, Person, Angehöriger
    let mut stmt = conn.prepare(
        "SELECT a.art, a.person, p.vorname, p.nachname FROM (\
         SELECT 0 AS art, x.person_id AS person, y.person_id AS wer FROM ehepaare e \
         JOIN events x ON x.id = e.a JOIN events y ON y.id = e.b \
         UNION SELECT 0, y.person_id, x.person_id FROM ehepaare e \
         JOIN events x ON x.id = e.a JOIN events y ON y.id = e.b \
         UNION SELECT 1, vater_id, id FROM persons WHERE vater_id IS NOT NULL \
         UNION SELECT 1, mutter_id, id FROM persons WHERE mutter_id IS NOT NULL \
         UNION SELECT 2, id, vater_id FROM persons WHERE vater_id IS NOT NULL \
         UNION SELECT 3, id, mutter_id FROM persons WHERE mutter_id IS NOT NULL) a \
         JOIN persons p ON p.id = a.wer ORDER BY a.art, a.person, a.wer",
    )?;
    let mut zeilen = stmt.query([])?;
    while let Some(z) = zeilen.next()? {
        let u = aus.entry(z.get(1)?).or_default();
        let name: Name = (z.get(2)?, z.get(3)?);
        if voll(&name).is_empty() {
            continue;
        }
        match z.get::<_, i64>(0)? {
            0 if !u.ehepartner.contains(&name) => u.ehepartner.push(name),
            1 if !u.kinder.contains(&name) => u.kinder.push(name),
            2 => u.vater = Some(name),
            3 => u.mutter = Some(name),
            _ => {}
        }
    }
    Ok(aus)
}

impl Projekt {
    /// Beruf und Familie einer Person.
    pub fn umfeld(&self, person: i64) -> Result<Umfeld> {
        Ok(umfelder(&self.conn)?.remove(&person).unwrap_or_default())
    }
}
