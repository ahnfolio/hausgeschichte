//! Suche nach Hausnummern, Personen und in den Fundstellen.

use crate::hausnummer::normalisieren;
use crate::{Projekt, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrefferArt {
    Haus,
    Person,
    /// Beruf, Zusatz, Wortlaut oder Bemerkung einer Fundstelle.
    Fundstelle,
}

/// Ein Suchtreffer; `haus` ist die Hausnummer, die sich öffnen lässt, bei einer Fundstelle ihr Ort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    pub art: TrefferArt,
    pub text: String,
    pub haus: String,
    pub fundstelle: Option<i64>,
}

/// So viele Zeilen der Trefferliste bleiben für Fundstellen frei, wenn es dort etwas gibt.
const FUER_STELLEN: usize = 3;
/// So viele Zeichen stehen höchstens vor und nach dem Gefundenen.
const UMFELD: usize = 24;

/// Wo in einer Fundstelle der Text steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fundort {
    Beruf,
    Zusatz,
    Wortlaut,
    Bemerkung,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StellenTreffer {
    pub fundstelle: i64,
    /// „B 12, Nr. 102“
    pub ort: String,
    pub haus: Option<String>,
    pub worin: Fundort,
    /// Das Gefundene mit etwas Text darum; bei Beruf und Zusatz mit dem Namen.
    pub ausschnitt: String,
}

/// Die Zeile um das Gefundene, gekürzt auf [`UMFELD`].
fn ausschnitt(text: &str, klein: &str) -> Option<String> {
    let zeile = text
        .lines()
        .find(|z| z.to_lowercase().contains(klein))
        .or_else(|| text.to_lowercase().contains(klein).then_some(text))?
        .trim();
    let zeichen: Vec<char> = zeile.chars().collect();
    // Kleingeschrieben kann ein Text länger werden: Anfang an den Zeichen suchen, nicht an Bytes
    let anfang = (0..zeichen.len())
        .rev()
        .find(|i| {
            zeichen[*i..]
                .iter()
                .collect::<String>()
                .to_lowercase()
                .contains(klein)
        })
        .unwrap_or(0);
    let von = anfang.saturating_sub(UMFELD);
    let bis = (anfang + klein.chars().count() + UMFELD).min(zeichen.len());
    let mitte: String = zeichen[von..bis].iter().collect();
    Some(format!(
        "{}{}{}",
        if von > 0 { "…" } else { "" },
        mitte.trim(),
        if bis < zeichen.len() { "…" } else { "" }
    ))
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

    /// Fundstellen, in denen der Text als Beruf, Zusatz, im Wortlaut oder in der Bemerkung steht,
    /// je Fundstelle einmal. Steht er im Wortlaut nur als Name einer genannten Person, findet ihn
    /// [`Projekt::personen_suchen`].
    pub fn stellen_suchen(&self, text: &str) -> Result<Vec<StellenTreffer>> {
        let klein = text.trim().to_lowercase();
        let mut aus = Vec::new();
        if klein.is_empty() {
            return Ok(aus);
        }
        struct Genannt {
            name: String,
            original: String,
            beruf: String,
            zusatz: String,
        }
        let mut genannte: std::collections::HashMap<i64, Vec<Genannt>> = Default::default();
        let mut stmt = self.conn.prepare_cached(
            "SELECT ec.citation_id, trim(p.vorname || ' ' || p.nachname), \
             coalesce(e.name_original, ''), coalesce(e.beruf, ''), coalesce(e.zusatz, '') \
             FROM event_citations ec JOIN events e ON e.id = ec.event_id \
             JOIN persons p ON p.id = e.person_id ORDER BY e.reihenfolge, e.id",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            genannte.entry(z.get(0)?).or_default().push(Genannt {
                name: z.get(1)?,
                original: z.get(2)?,
                beruf: z.get(3)?,
                zusatz: z.get(4)?,
            });
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.id, coalesce(s.signatur, s.titel) || ', ' || c.angabe, h.hausnummer, \
             coalesce(c.originaltext, ''), coalesce(c.bemerkung, '') FROM citations c \
             JOIN sources s ON s.id = c.source_id LEFT JOIN houses h ON h.id = c.haus_id \
             ORDER BY s.von, s.id, c.id",
        )?;
        let mut zeilen = stmt.query([])?;
        let hat = |t: &str| t.to_lowercase().contains(&klein);
        while let Some(z) = zeilen.next()? {
            let id: i64 = z.get(0)?;
            let leute = genannte.get(&id).map(Vec::as_slice).unwrap_or_default();
            let (wortlaut, bemerkung): (String, String) = (z.get(3)?, z.get(4)?);
            let bei = |ort: Fundort, feld: fn(&Genannt) -> &str| {
                leute
                    .iter()
                    .find(|g| hat(feld(g)))
                    .map(|g| (ort, format!("{}, {}", g.name, feld(g))))
            };
            let fund = bei(Fundort::Beruf, |g| &g.beruf)
                .or_else(|| bei(Fundort::Zusatz, |g| &g.zusatz))
                .or_else(|| {
                    let name = leute.iter().any(|g| hat(&g.name) || hat(&g.original));
                    let t = ausschnitt(&wortlaut, &klein).filter(|_| !name)?;
                    Some((Fundort::Wortlaut, t))
                })
                .or_else(|| Some((Fundort::Bemerkung, ausschnitt(&bemerkung, &klein)?)));
            if let Some((worin, ausschnitt)) = fund {
                aus.push(StellenTreffer {
                    fundstelle: id,
                    ort: z.get(1)?,
                    haus: z.get(2)?,
                    worin,
                    ausschnitt,
                });
            }
        }
        Ok(aus)
    }

    /// Für die Trefferliste der App: wie [`Projekt::suchen`], dazu Fundstellen.
    pub fn suchen_ueberall(&self, text: &str, max: usize) -> Result<Vec<Treffer>> {
        // Ein einzelner Buchstabe steht überall
        let stellen = match text.trim().chars().count() {
            0..=2 => Vec::new(),
            _ => self.stellen_suchen(text)?,
        };
        let mut aus = self.suchen(text, max - stellen.len().min(FUER_STELLEN).min(max))?;
        for s in stellen.into_iter().take(max - aus.len()) {
            aus.push(Treffer {
                art: TrefferArt::Fundstelle,
                text: s.ausschnitt,
                haus: s.ort,
                fundstelle: Some(s.fundstelle),
            });
        }
        Ok(aus)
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
                    fundstelle: None,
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
                    fundstelle: None,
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
                haus: "101 ½".into(),
                fundstelle: None,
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
                haus: "102".into(),
                fundstelle: None,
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

    #[test]
    fn in_berufen_und_im_wortlaut() {
        let b = beispiel();
        let p = &b.projekt;
        let alle: Vec<_> = p
            .pruef_ids(None)
            .unwrap()
            .into_iter()
            .filter_map(|id| p.fundstelle(id).unwrap())
            .collect();
        let f = &alle[0];
        let wort = f.original.join("\n");
        let name = f.nennungen[0].name();
        // der Name einer genannten Person ist kein Treffer im Wortlaut
        assert!(
            !p.stellen_suchen(&name)
                .unwrap()
                .iter()
                .any(|t| t.worin == Fundort::Wortlaut && t.fundstelle == f.id)
        );
        p.conn
            .execute(
                "UPDATE events SET beruf = 'Küfermeister' WHERE id = ?1",
                [f.nennungen[0].ereignis_id],
            )
            .unwrap();
        let t = p.stellen_suchen("KÜFER").unwrap();
        assert_eq!((t.len(), t[0].worin), (1, Fundort::Beruf));
        assert_eq!(t[0].ausschnitt, format!("{name}, Küfermeister"));
        p.conn
            .execute(
                "UPDATE citations SET originaltext = ?1 WHERE id = ?2",
                (
                    format!("{wort}\n{}Ziegelhütte{}", "a ".repeat(40), " b".repeat(40)),
                    f.id,
                ),
            )
            .unwrap();
        let t = p.stellen_suchen("ziegelhütte").unwrap();
        assert_eq!((t.len(), t[0].worin), (1, Fundort::Wortlaut));
        assert!(t[0].ausschnitt.starts_with('…') && t[0].ausschnitt.contains("Ziegelhütte"));
        let t = p.suchen_ueberall("ziegelhütte", 8).unwrap();
        assert_eq!(t[0].fundstelle, Some(f.id));
        assert!(
            p.suchen_ueberall("zi", 8)
                .unwrap()
                .iter()
                .all(|t| t.fundstelle.is_none())
        );
        assert!(p.stellen_suchen(" ").unwrap().is_empty());
    }
}
