//! Suche nach Hausnummern und Personen.

use crate::hausnummer::normalisieren;
use crate::{Projekt, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrefferArt {
    Haus,
    Person,
}

/// Ein Suchtreffer; `haus` ist die Hausnummer, die sich öffnen lässt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    pub art: TrefferArt,
    pub text: String,
    pub haus: String,
}

/// Eine gefundene Person mit den Hausnummern ihrer Nennungen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonTreffer {
    pub id: i64,
    pub name: String,
    pub haeuser: Vec<String>,
}

impl Projekt {
    /// Personen, deren Name den Text enthält (ohne Rücksicht auf Groß- und Kleinschreibung),
    /// auch solche ohne Haus, nach Name.
    pub fn personen_suchen(&self, text: &str) -> Result<Vec<PersonTreffer>> {
        let klein = text.trim().to_lowercase();
        let mut treffer: Vec<PersonTreffer> = Vec::new();
        if klein.is_empty() {
            return Ok(treffer);
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT p.id, trim(p.vorname || ' ' || p.nachname), h.hausnummer, h.sortierung \
             FROM persons p LEFT JOIN events e ON e.person_id = p.id \
             LEFT JOIN houses h ON h.id = e.haus_id ORDER BY 2, p.id, h.sortierung",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let name: String = z.get(1)?;
            if !name.to_lowercase().contains(&klein) {
                continue;
            }
            let id = z.get(0)?;
            if treffer.last().is_none_or(|t| t.id != id) {
                treffer.push(PersonTreffer {
                    id,
                    name,
                    haeuser: Vec::new(),
                });
            }
            if let (Some(t), Some(nr)) = (treffer.last_mut(), z.get::<_, Option<String>>(2)?)
                && !t.haeuser.contains(&nr)
            {
                t.haeuser.push(nr);
            }
        }
        Ok(treffer)
    }

    /// Sucht eine Hausnummer (auch „101 1/2“) und Personen, deren Name den Text enthält
    /// (ohne Rücksicht auf Groß- und Kleinschreibung). Höchstens `max` Treffer.
    pub fn suchen(&self, text: &str, max: usize) -> Result<Vec<Treffer>> {
        let text = text.trim();
        let mut treffer = Vec::new();
        if text.is_empty() || max == 0 {
            return Ok(treffer);
        }
        if let Some(nr) = normalisieren(text) {
            let da: bool = self.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM houses h JOIN citations c ON c.haus_id = h.id WHERE h.hausnummer = ?1)",
                [&nr],
                |r| r.get(0),
            )?;
            if da {
                treffer.push(Treffer {
                    art: TrefferArt::Haus,
                    text: trf!("Haus {nr}", "House {nr}"),
                    haus: nr,
                });
            }
        }
        let klein = text.to_lowercase();
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT trim(p.vorname || ' ' || p.nachname), h.hausnummer, h.sortierung FROM persons p \
             JOIN events e ON e.person_id = p.id JOIN houses h ON h.id = e.haus_id ORDER BY h.sortierung, 1",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            if treffer.len() >= max {
                break;
            }
            let name: String = z.get(0)?;
            if name.to_lowercase().contains(&klein) {
                treffer.push(Treffer {
                    art: TrefferArt::Person,
                    text: name,
                    haus: z.get(1)?,
                });
            }
        }
        treffer.truncate(max);
        Ok(treffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansicht::tests::beispiel;

    #[test]
    fn hausnummer_und_teilnummer() {
        let b = beispiel();
        let t = b.projekt.suchen("101 1/2", 8).unwrap();
        assert_eq!(
            t[0],
            Treffer {
                art: TrefferArt::Haus,
                text: "Haus 101 ½".into(),
                haus: "101 ½".into()
            }
        );
        let t = b.projekt.suchen(" 102 ", 8).unwrap();
        assert_eq!(t[0].haus, "102");
    }

    #[test]
    fn personen_ohne_gross_klein() {
        let b = beispiel();
        let t = b.projekt.suchen("hofmann", 8).unwrap();
        assert_eq!(
            t,
            vec![Treffer {
                art: TrefferArt::Person,
                text: "Georg Hofmann".into(),
                haus: "102".into()
            }]
        );
        let t = b.projekt.suchen("GÜNTHER", 8).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].text, "Wilhelm Günther");
    }

    #[test]
    fn personen_mit_nummer_und_haeusern() {
        let b = beispiel();
        let t = b.projekt.personen_suchen("HOFMANN").unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].name, "Georg Hofmann");
        assert_eq!(t[0].haeuser, ["102"]);
        let ansicht = b.projekt.person_ansicht(t[0].id).unwrap().unwrap();
        assert_eq!(ansicht.name, "Georg Hofmann");
        assert!(b.projekt.personen_suchen(" ").unwrap().is_empty());
    }

    #[test]
    fn leer_und_grenze() {
        let b = beispiel();
        assert!(b.projekt.suchen("  ", 8).unwrap().is_empty());
        assert_eq!(b.projekt.suchen("e", 2).unwrap().len(), 2);
        assert!(b.projekt.suchen("999", 8).unwrap().is_empty());
    }
}
