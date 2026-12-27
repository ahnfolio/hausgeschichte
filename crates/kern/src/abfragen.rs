//! Abfragen für Prüfliste und Bilanz.

use crate::{Projekt, Result};

/// Eine Fundstelle mit Status „pruefen“.
#[derive(Debug, Clone, PartialEq)]
pub struct PruefEintrag {
    /// Titel der Quelle.
    pub quelle: String,
    pub angabe: String,
    pub hausnummer: Option<String>,
    pub zeilen: Option<(u32, u32)>,
    pub pruefgrund: String,
}

/// Bilanz einer Projektdatei.
#[derive(Debug, Clone, PartialEq)]
pub struct Zaehler {
    pub haeuser: u64,
    pub personen: u64,
    pub gebaeude: u64,
    /// (Titel der Quelle, Fundstellen gesamt, davon zu prüfen)
    pub fundstellen_je_quelle: Vec<(String, u64, u64)>,
}

/// Reihenfolge der Quellen überall gleich: Beginn, dann Signatur.
pub(crate) const QUELLEN_REIHENFOLGE: &str = "s.von, s.signatur, s.id";

fn zeilen(von: Option<u32>, bis: Option<u32>) -> Option<(u32, u32)> {
    Some((von?, bis?))
}

impl Projekt {
    /// Alle Fundstellen mit Status „pruefen“, nach Quelle und Zeile sortiert.
    pub fn pruefliste(&self) -> Result<Vec<PruefEintrag>> {
        let sql = format!(
            "SELECT s.titel, c.angabe, h.hausnummer, c.zeilen_von, c.zeilen_bis, \
             coalesce(c.pruefgrund, '') FROM citations c JOIN sources s ON s.id = c.source_id \
             LEFT JOIN houses h ON h.id = c.haus_id WHERE c.status = 'pruefen' \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen) \
             ORDER BY {QUELLEN_REIHENFOLGE}, c.zeilen_von, c.id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let liste = stmt
            .query_map([], |r| {
                Ok(PruefEintrag {
                    quelle: r.get(0)?,
                    angabe: r.get(1)?,
                    hausnummer: r.get(2)?,
                    zeilen: zeilen(r.get(3)?, r.get(4)?),
                    pruefgrund: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    pub fn zaehler(&self) -> Result<Zaehler> {
        let zahl = |sql: &str| -> Result<u64> {
            Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64)
        };
        let sql = format!(
            "SELECT s.titel, count(c.id), coalesce(sum(c.status = 'pruefen' \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen)), 0) FROM sources s \
             LEFT JOIN citations c ON c.source_id = s.id GROUP BY s.id \
             ORDER BY {QUELLEN_REIHENFOLGE}"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let fundstellen_je_quelle = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, i64>(2)? as u64,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Zaehler {
            haeuser: zahl("SELECT count(*) FROM houses")?,
            personen: zahl("SELECT count(*) FROM persons")?,
            gebaeude: zahl("SELECT count(*) FROM buildings")?,
            fundstellen_je_quelle,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn pruefliste_sortiert() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&dir.path().join("p.hausgeschichte")).unwrap();
        p.transaktion(|s| {
            let q = s.quelle_anlegen(&NeueQuelle {
                titel: "Brandkataster B VII 1".into(),
                signatur: Some("B VII 1".into()),
                von: Some(1796),
                ..Default::default()
            })?;
            let h = s.haus("192")?;
            for (angabe, zeilen) in [("Nr. 192", (769, 772)), ("Nr. 3", (8, 11))] {
                s.fundstelle_anlegen(&NeueFundstelle {
                    quelle: q,
                    haus: Some(h),
                    angabe: angabe.into(),
                    originaltext: None,
                    zeilen: Some(zeilen),
                    pruefgruende: vec!["Gesamtwert".into()],
                    lage: None,
                    bemerkung: None,
                })?;
            }
            s.fundstelle_anlegen(&NeueFundstelle {
                quelle: q,
                haus: Some(h),
                angabe: "Nr. 4".into(),
                originaltext: None,
                zeilen: Some((12, 13)),
                pruefgruende: vec![],
                lage: None,
                bemerkung: None,
            })?;
            Ok(())
        })
        .unwrap();
        let liste = p.pruefliste().unwrap();
        assert_eq!(liste.len(), 2);
        assert_eq!(liste[0].angabe, "Nr. 3");
        assert_eq!(liste[0].zeilen, Some((8, 11)));
        assert_eq!(liste[0].quelle, "Brandkataster B VII 1");
        assert_eq!(liste[1].angabe, "Nr. 192");
        assert_eq!(liste[1].pruefgrund, "Gesamtwert");

        let z = p.zaehler().unwrap();
        assert_eq!(z.haeuser, 1);
        assert_eq!(
            z.fundstellen_je_quelle,
            vec![("Brandkataster B VII 1".to_string(), 3, 2)]
        );
    }
}
