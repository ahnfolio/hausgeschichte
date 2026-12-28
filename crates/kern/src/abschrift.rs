//! Abschriften: Eine Quelle kann die Zweitschrift einer anderen sein (Zellingen: B VII 2 von
//! B VII 1). Wer nur in der Abschrift steht und im selben Haus der Vorlage ähnlich geschrieben
//! vorkommt, ist dieselbe Nennung und wird beim Markieren mit der Person der Vorlage
//! zusammengeführt. So erscheinen solche Paare weder in „Ähnliche Namen“ noch in „Personen“.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};

use crate::personen::{aehnlich, zusammenfuehren_in};
use crate::zusatz::{alt_und_jung, generationen};
use crate::{Fehler, Projekt, Result};

/// Eine Person der Vorlage in einem Haus: Kennung, Vorname, Nachname, Vater.
type Vorlage = (i64, String, String, Option<i64>);

impl Projekt {
    /// Markiert `quelle` als Abschrift von `original` (`None` hebt die Markierung auf) und
    /// führt Personen, die nur in der Abschrift stehen, mit ihrer Person der Vorlage im selben
    /// Haus zusammen: nur, wenn es dort genau eine ähnlich geschriebene gibt, die nicht als
    /// verschieden markiert, nicht Vater oder Sohn und nicht „alt“ gegen „jung“ ist. Die
    /// Schreibweise der Abschrift bleibt in jeder Nennung. Gibt die Zahl der zusammengeführten
    /// Personen zurück.
    pub fn abschrift_setzen(&mut self, quelle: i64, original: Option<i64>) -> Result<usize> {
        if original == Some(quelle) {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Eine Quelle kann nicht Abschrift von sich selbst sein.",
                    "A source cannot be a copy of itself."
                )
                .into(),
            ));
        }
        let gens = generationen(&self.conn)?;
        self.transaktion(|s| {
            let da = |id: i64| -> Result<bool> {
                Ok(s.tx
                    .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
                    .optional()?
                    .is_some())
            };
            if !da(quelle)? || original.is_some_and(|o| !da(o).unwrap_or(false)) {
                return Err(Fehler::Ungueltig(tr!("Diese Quelle gibt es nicht.", "This source does not exist.").into()));
            }
            let aus_lesepult: bool = s.tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM lesepult_baende WHERE source_id = ?1 OR source_id = ?2)",
                params![quelle, original],
                |r| r.get(0),
            )?;
            if original.is_some() && aus_lesepult {
                return Err(Fehler::Ungueltig(
                    tr!("Bei Quellen aus dem Lesepult geht das nicht: Personen würden ohne Nachfrage \
                     zusammengeführt.", "This does not work with sources from Lesepult: persons would be merged without asking.")
                        .into(),
                ));
            }
            // kein Kreis: die Vorlage darf nicht selbst (mittelbar) Abschrift dieser Quelle sein
            let mut weiter = original;
            let mut schritte = 0;
            while let Some(o) = weiter {
                if o == quelle || schritte > 100 {
                    return Err(Fehler::Ungueltig(
                        tr!("Die Vorlage ist schon eine Abschrift dieser Quelle.", "The original is already a copy of this source.").into(),
                    ));
                }
                weiter =
                    s.tx.query_row(
                        "SELECT abschrift_von FROM sources WHERE id = ?1",
                        [o],
                        |r| r.get(0),
                    )
                    .optional()?
                    .flatten();
                schritte += 1;
            }
            s.tx.execute(
                "UPDATE sources SET abschrift_von = ?1 WHERE id = ?2",
                params![original, quelle],
            )?;
            let Some(original) = original else {
                return Ok(0);
            };

            // Personen, deren Nennungen alle aus der Abschrift stammen, mit ihren Häusern
            let mut stmt = s.tx.prepare(
                "SELECT DISTINCT e.person_id, e.haus_id, p.vorname, p.nachname, p.vater_id \
                 FROM events e JOIN persons p ON p.id = e.person_id \
                 JOIN event_citations ec ON ec.event_id = e.id \
                 JOIN citations c ON c.id = ec.citation_id \
                 WHERE c.source_id = ?1 AND e.haus_id IS NOT NULL AND NOT EXISTS ( \
                   SELECT 1 FROM events e2 JOIN event_citations ec2 ON ec2.event_id = e2.id \
                   JOIN citations c2 ON c2.id = ec2.citation_id \
                   WHERE e2.person_id = e.person_id AND c2.source_id != ?1) \
                 ORDER BY e.person_id",
            )?;
            type Zeile = (i64, i64, String, String, Option<i64>);
            let nur_abschrift: Vec<Zeile> = stmt
                .query_map([quelle], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            drop(stmt);
            let verschieden: HashSet<(i64, i64)> =
                s.tx.prepare("SELECT a, b FROM personen_verschieden")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
            let mut stmt = s.tx.prepare(
                "SELECT DISTINCT p.id, p.vorname, p.nachname, p.vater_id FROM events e \
                 JOIN persons p ON p.id = e.person_id \
                 JOIN event_citations ec ON ec.event_id = e.id \
                 JOIN citations c ON c.id = ec.citation_id \
                 WHERE c.source_id = ?1 AND e.haus_id = ?2",
            )?;
            let mut vorlage: HashMap<i64, Vec<Vorlage>> = HashMap::new();
            let mut zusammen: Vec<(i64, i64)> = Vec::new();
            let mut weg: HashSet<i64> = HashSet::new();
            for (person, haus, vor, nach, vater) in &nur_abschrift {
                if weg.contains(person) {
                    continue;
                }
                if !vorlage.contains_key(haus) {
                    let liste = stmt
                        .query_map(params![original, haus], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                        })?
                        .collect::<rusqlite::Result<_>>()?;
                    vorlage.insert(*haus, liste);
                }
                let passend: Vec<i64> = vorlage[haus]
                    .iter()
                    .filter(|(o, ov, on, ovater)| {
                        aehnlich(&(vor.clone(), nach.clone()), &(ov.clone(), on.clone()))
                            && !verschieden.contains(&(*o.min(person), *o.max(person)))
                            && *ovater != Some(*person)
                            && *vater != Some(*o)
                            && !alt_und_jung(gens.get(o).copied(), gens.get(person).copied())
                    })
                    .map(|x| x.0)
                    .collect();
                if let [o] = passend[..] {
                    zusammen.push((o, *person));
                    weg.insert(*person);
                }
            }
            drop(stmt);
            for (behalten, o) in &zusammen {
                zusammenfuehren_in(s, *behalten, *o)?;
            }
            Ok(zusammen.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::ueber_haeuser::tests::{nennen, person_ids};
    use crate::*;

    /// B VII 1 und ihre Zweitschrift B VII 2 in einer Zählung, dazu B VII 3.
    fn projekt() -> (tempfile::TempDir, Projekt, [QuelleId; 3]) {
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("a.hausgeschichte")).unwrap();
        let q = p
            .transaktion(|s| {
                let q = |sig: &str| {
                    s.quelle_anlegen(&NeueQuelle {
                        titel: format!("Brandkataster {sig}"),
                        signatur: Some(sig.into()),
                        von: Some(1796),
                        bis: Some(1805),
                        ..Default::default()
                    })
                };
                let q = [q("B VII 1")?, q("B VII 2")?, q("B VII 3")?];
                let z = s.quelle_zaehlung(q[0])?;
                let n = |q, nr: &str, vor: &str, nach: &str| {
                    nennen(s, q, z, nr, vor, nach, "Besitzer", None)
                };
                // nur durch die Abschrift doppelt: zusammenführen
                n(q[0], "192", "Michel", "Seubert")?;
                n(q[1], "192", "Michael", "Seubert")?;
                // zwei ähnliche in der Vorlage: nicht entscheidbar
                n(q[0], "10", "Hans", "Graus")?;
                n(q[0], "10", "Johann", "Graus")?;
                n(q[1], "10", "Joh.", "Graus")?;
                // auch in B VII 3 genannt: ein Fall für „Ähnliche Namen“
                n(q[0], "20", "Georg", "Hofmann")?;
                n(q[1], "20", "Georg", "Hoffmann")?;
                n(q[2], "20", "Georg", "Hoffmann")?;
                // anderes Haus: bleibt
                n(q[1], "30", "Peter", "Kunz")?;
                Ok(q)
            })
            .unwrap();
        (d, p, q)
    }

    #[test]
    fn abschrift_fuehrt_nur_eindeutige_zusammen() {
        let (_d, mut p, [b1, b2, _]) = projekt();
        let vorher = p.aehnliche_namen().unwrap().len();
        assert_eq!(vorher, 3, "Seubert, Graus, Hofmann");
        assert_eq!(p.abschrift_setzen(b2.0, Some(b1.0)).unwrap(), 1);
        assert_eq!(person_ids(&p, "Seubert").len(), 1);
        let gruppen = p.aehnliche_namen().unwrap();
        assert_eq!(gruppen.len(), 2, "{gruppen:?}");
        assert!(gruppen.iter().all(|g| g.nr != "192"));
        let info = p.quellen_info().unwrap();
        assert_eq!(info[1].abschrift_von, Some(b1.0));
        // Schreibweise der Abschrift bleibt
        let h = p.haus_ansicht("192").unwrap().unwrap();
        let original: Vec<&str> = h
            .quellen
            .iter()
            .flat_map(|q| &q.fundstellen)
            .flat_map(|f| &f.nennungen)
            .filter_map(|n| n.name_original.as_deref())
            .collect();
        assert_eq!(original, ["Michel Seubert", "Michael Seubert"]);
    }

    #[test]
    fn abschrift_pruefen_und_aufheben() {
        let (_d, mut p, [b1, b2, b3]) = projekt();
        assert!(p.abschrift_setzen(b1.0, Some(b1.0)).is_err());
        p.abschrift_setzen(b2.0, Some(b1.0)).unwrap();
        assert!(p.abschrift_setzen(b1.0, Some(b2.0)).is_err(), "kein Kreis");
        assert!(p.abschrift_setzen(b3.0, Some(9999)).is_err());
        assert_eq!(p.abschrift_setzen(b2.0, None).unwrap(), 0);
        assert_eq!(p.quellen_info().unwrap()[1].abschrift_von, None);
    }
}
