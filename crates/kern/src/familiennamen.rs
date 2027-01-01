//! Einen Familiennamen in allen Häusern auf einmal gleich schreiben. Was in der Quelle steht,
//! bleibt an jeder Nennung (`name_original`).

use std::collections::HashMap;

use rusqlite::{Connection, params};

use crate::personen::abstand_hoechstens_eins;
use crate::zaehlungen::vereinfachen;
use crate::{Fehler, Projekt, Result, Schreiber};

/// Eine Schreibung eines Familiennamens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Namensform {
    pub name: String,
    pub personen: usize,
    pub haeuser: usize,
    /// Nur fast gleich geschrieben: kann eine andere Familie sein (Graus, Kraus).
    pub nur_aehnlich: bool,
}

/// Schreibungen, die derselbe Familienname sein können, die häufigste zuerst.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Familienname {
    pub formen: Vec<Namensform>,
}

/// Hält an Nennungen ohne Schreibung der Quelle den bisherigen Namen fest.
pub(crate) fn schreibung_festhalten(
    conn: &Connection,
    wo: &str,
    wert: impl rusqlite::ToSql,
) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE events SET name_original = (SELECT trim(vorname || ' ' || nachname) \
             FROM persons WHERE id = person_id) WHERE name_original IS NULL AND {wo}"
        ),
        [wert],
    )?;
    Ok(())
}

/// Siehe [`Projekt::familienname_vereinheitlichen`].
pub(crate) fn familienname_in(s: &Schreiber, formen: &[String], neu: &str) -> Result<usize> {
    let neu = neu.trim();
    if neu.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Der Nachname darf nicht leer sein.",
                "The last name must not be empty."
            )
            .into(),
        ));
    }
    let mut zahl = 0;
    for alt in formen.iter().filter(|f| f.as_str() != neu) {
        schreibung_festhalten(
            &s.tx,
            "person_id IN (SELECT id FROM persons WHERE nachname = ?1)",
            alt,
        )?;
        zahl += s.tx.execute(
            "UPDATE persons SET nachname = ?1 WHERE nachname = ?2",
            params![neu, alt],
        )?;
    }
    Ok(zahl)
}

impl Projekt {
    /// Familiennamen mit mehr als einer Schreibung. Fast gleiche (ein Zeichen Unterschied, ab
    /// fünf Buchstaben) stehen beim häufigeren Namen und sind gekennzeichnet.
    pub fn familiennamen(&self) -> Result<Vec<Familienname>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.nachname, count(DISTINCT p.id), count(DISTINCT e.haus_id) FROM persons p \
             LEFT JOIN events e ON e.person_id = p.id WHERE trim(p.nachname) != '' \
             GROUP BY p.nachname ORDER BY 2 DESC, 1",
        )?;
        let formen: Vec<Namensform> = stmt
            .query_map([], |r| {
                Ok(Namensform {
                    name: r.get(0)?,
                    personen: r.get::<_, i64>(1)? as usize,
                    haeuser: r.get::<_, i64>(2)? as usize,
                    nur_aehnlich: false,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        // gleich nach vereinfachter Schreibung
        let mut gruppen: Vec<(String, Vec<Namensform>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for f in formen {
            let k = vereinfachen(&f.name);
            let i = *index.entry(k.clone()).or_insert_with(|| {
                gruppen.push((k, Vec::new()));
                gruppen.len() - 1
            });
            gruppen[i].1.push(f);
        }
        let zahl = |g: &[Namensform]| g.iter().map(|f| f.personen).sum::<usize>();
        gruppen.sort_by_key(|g| std::cmp::Reverse(zahl(&g.1)));
        let mut aus = Vec::new();
        for (i, (k, eigene)) in gruppen.iter().enumerate() {
            let mut formen = eigene.clone();
            if k.chars().count() >= 5 {
                for (l, andere) in &gruppen[i + 1..] {
                    if abstand_hoechstens_eins(k, l) {
                        formen.extend(andere.iter().cloned().map(|f| Namensform {
                            nur_aehnlich: true,
                            ..f
                        }));
                    }
                }
            }
            if formen.len() > 1 {
                aus.push(Familienname { formen });
            }
        }
        // zuerst, was nur verschieden geschrieben ist
        aus.sort_by_key(|f| f.formen.get(1).is_none_or(|x| x.nur_aehnlich));
        Ok(aus)
    }

    /// Schreibt den Familiennamen aller Personen, die `formen` heißen, als `neu`. Fehlt an einer
    /// Nennung noch die Schreibung der Quelle, wird sie vorher festgehalten. Führt niemanden
    /// zusammen. Gibt die Zahl der geänderten Personen zurück.
    pub fn familienname_vereinheitlichen(&mut self, formen: &[String], neu: &str) -> Result<usize> {
        self.transaktion(|s| familienname_in(s, formen, neu))
    }
}

#[cfg(test)]
mod tests {
    use crate::ansicht::tests::beispiel;
    use crate::ueber_haeuser::tests::person_ids;

    #[test]
    fn vereinheitlichen_behaelt_die_schreibung_der_quelle() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let mut ids = person_ids(p, "Rein");
        p.person_umbenennen(ids[0], "Georg", "Webber").unwrap();
        ids.extend(person_ids(p, "Weber"));
        p.conn
            .execute(
                "UPDATE events SET name_original = NULL WHERE person_id = ?1",
                [ids[0]],
            )
            .unwrap();
        let g = p.familiennamen().unwrap();
        let weber = g
            .iter()
            .find(|f| f.formen.iter().any(|x| x.name == "Webber"))
            .unwrap();
        let namen: Vec<&str> = weber
            .formen
            .iter()
            .filter(|f| !f.nur_aehnlich)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(namen, ["Webber", "Weber"]);
        let personen: i64 = p
            .conn
            .query_row("SELECT count(*) FROM persons", [], |r| r.get(0))
            .unwrap();
        let n = p
            .familienname_vereinheitlichen(&["Weber".into(), "Webber".into()], "Weber")
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(person_ids(p, "Weber").len(), ids.len());
        let original: String = p
            .conn
            .query_row(
                "SELECT name_original FROM events WHERE person_id = ?1 LIMIT 1",
                [ids[0]],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(original, "Georg Webber");
        let danach: i64 = p
            .conn
            .query_row("SELECT count(*) FROM persons", [], |r| r.get(0))
            .unwrap();
        assert_eq!(danach, personen, "niemand wird zusammengeführt");
        assert!(
            p.familienname_vereinheitlichen(&["Weber".into()], " ")
                .is_err()
        );
    }

    #[test]
    fn fast_gleiche_sind_gekennzeichnet() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let ids = person_ids(p, "Rein");
        p.person_umbenennen(ids[0], "Georg", "Waber").unwrap();
        let g = p.familiennamen().unwrap();
        let formen: Vec<(&str, bool)> = g
            .iter()
            .find(|f| f.formen.iter().any(|x| x.name == "Waber"))
            .unwrap()
            .formen
            .iter()
            .map(|f| (f.name.as_str(), f.nur_aehnlich))
            .collect();
        assert_eq!(formen, [("Waber", false), ("Weber", true)]);
    }
}
