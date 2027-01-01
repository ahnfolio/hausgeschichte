//! Schreiben in die Projektdatei, immer innerhalb einer Transaktion.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::hausnummer::{normalisieren, sortierung};
use crate::{Fehler, Projekt, Result};

macro_rules! id_typ {
    ($($name:ident),*) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name(pub i64);
    )*};
}
id_typ!(QuelleId, HausId, FundstelleId, PersonId, EreignisId);

/// Eine Quelle: das Buch oder der Bestand.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NeueQuelle {
    pub titel: String,
    pub typ: Option<String>,
    pub signatur: Option<String>,
    pub archiv: Option<String>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub bearbeitung: Option<String>,
}

/// Eine Fundstelle: die Stelle in der Quelle mit ihrem Originaltext.
#[derive(Debug, Clone)]
pub struct NeueFundstelle {
    pub quelle: QuelleId,
    pub haus: Option<HausId>,
    pub angabe: String,
    pub originaltext: Option<String>,
    pub zeilen: Option<(u32, u32)>,
    /// Nicht leer = Status „pruefen“.
    pub pruefgruende: Vec<String>,
    pub lage: Option<String>,
    pub bemerkung: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct NeuePerson {
    pub vorname: String,
    pub nachname: String,
    pub zusatz: Option<String>,
    /// Teil des Schlüssels beim Zusammenführen (z. B. „ledig“, „Witwe“).
    pub stand: Option<String>,
    pub beruf: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NeuesEreignis {
    pub person: PersonId,
    pub haus: Option<HausId>,
    pub typ: String,
    pub jahr: Option<i32>,
    pub datum_text: Option<String>,
    pub datum: Option<String>,
    pub reihenfolge: Option<u32>,
    pub name_original: Option<String>,
    /// Beruf an dieser Fundstelle.
    pub beruf: Option<String>,
    /// Zusatz an dieser Fundstelle.
    pub zusatz: Option<String>,
    pub notizen: Option<String>,
    /// Wie die Nennung zur vorigen ihrer Fundstelle steht (gemeinsam, Nachfolger).
    pub folge: Option<crate::Folge>,
}

#[derive(Debug, Clone)]
pub struct NeuesGebaeude {
    pub fundstelle: FundstelleId,
    pub haus: Option<HausId>,
    pub bezeichnung: String,
    pub wert_fl: Option<i64>,
    pub wert_text: Option<String>,
    pub datum_text: Option<String>,
    pub datum: Option<String>,
}

/// Schreibzugriff innerhalb einer laufenden Transaktion.
pub struct Schreiber<'a> {
    pub(crate) tx: Transaction<'a>,
}

impl Projekt {
    /// Führt `f` in einer Transaktion aus. Gibt `f` einen Fehler zurück, bleibt nichts geschrieben.
    pub fn transaktion<T>(&mut self, f: impl FnOnce(&Schreiber) -> Result<T>) -> Result<T> {
        let schreiber = Schreiber {
            // sofort zum Schreiben: Ein zweites Programm wartet, statt mittendrin zu scheitern
            tx: self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?,
        };
        let ergebnis = f(&schreiber)?;
        schreiber.tx.commit()?;
        Ok(ergebnis)
    }
}

pub(crate) fn schluessel(teil: &str) -> String {
    teil.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Schreiber<'_> {
    /// Zahl der Fundstellen einer Quelle.
    pub fn fundstellen_zahl(&self, quelle: i64) -> Result<usize> {
        let n: i64 = self.tx.query_row(
            "SELECT count(*) FROM citations WHERE source_id = ?1",
            [quelle],
            |r| r.get(0),
        )?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    pub fn quelle_anlegen(&self, q: &NeueQuelle) -> Result<QuelleId> {
        self.tx.execute(
            "INSERT INTO sources (titel, typ, signatur, archiv, von, bis, bearbeitung, zaehlung_id) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (SELECT min(id) FROM zaehlungen))",
            params![
                q.titel,
                q.typ,
                q.signatur,
                q.archiv,
                q.von,
                q.bis,
                q.bearbeitung
            ],
        )?;
        Ok(QuelleId(self.tx.last_insert_rowid()))
    }

    /// Holt das Haus mit dieser Nummer in der ersten Zählung des Projekts oder legt es an.
    pub fn haus(&self, nummer: &str) -> Result<HausId> {
        let z: i64 = self
            .tx
            .query_row("SELECT min(id) FROM zaehlungen", [], |r| r.get(0))?;
        self.haus_in(z, nummer)
    }

    /// Zählung, zu der eine Quelle gehört.
    pub fn quelle_zaehlung(&self, quelle: QuelleId) -> Result<i64> {
        Ok(self.tx.query_row(
            "SELECT zaehlung_id FROM sources WHERE id = ?1",
            [quelle.0],
            |r| r.get(0),
        )?)
    }

    /// Legt eine (neue) Quelle in eine Zählung.
    pub fn quelle_in_zaehlung(&self, quelle: QuelleId, zaehlung: i64) -> Result<()> {
        self.tx.execute(
            "UPDATE sources SET zaehlung_id = ?1 WHERE id = ?2",
            params![zaehlung, quelle.0],
        )?;
        Ok(())
    }

    /// Holt das Haus mit dieser Nummer in dieser Zählung oder legt es an.
    pub fn haus_in(&self, zaehlung: i64, nummer: &str) -> Result<HausId> {
        let nr = normalisieren(nummer).ok_or_else(|| {
            Fehler::Ungueltig(trf!(
                "„{nummer}“ ist keine Hausnummer.",
                "“{nummer}” is not a house number."
            ))
        })?;
        if let Some(id) = self
            .tx
            .query_row(
                "SELECT id FROM houses WHERE zaehlung_id = ?1 AND hausnummer = ?2",
                params![zaehlung, &nr],
                |r| r.get(0),
            )
            .optional()?
        {
            return Ok(HausId(id));
        }
        self.tx.execute(
            "INSERT INTO houses (zaehlung_id, hausnummer, sortierung) VALUES (?1, ?2, ?3)",
            params![zaehlung, nr, sortierung(&nr)],
        )?;
        Ok(HausId(self.tx.last_insert_rowid()))
    }

    pub fn fundstelle_anlegen(&self, f: &NeueFundstelle) -> Result<FundstelleId> {
        let (status, grund) = if f.pruefgruende.is_empty() {
            ("ok", None)
        } else {
            ("pruefen", Some(f.pruefgruende.join("; ")))
        };
        self.tx.execute(
            "INSERT INTO citations (source_id, haus_id, angabe, originaltext, zeilen_von, \
             zeilen_bis, status, pruefgrund, lage, bemerkung) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                f.quelle.0,
                f.haus.map(|h| h.0),
                f.angabe,
                f.originaltext,
                f.zeilen.map(|z| z.0),
                f.zeilen.map(|z| z.1),
                status,
                grund,
                f.lage,
                f.bemerkung
            ],
        )?;
        Ok(FundstelleId(self.tx.last_insert_rowid()))
    }

    /// Dieselbe Person im selben Haus (gleicher Vorname, Nachname und Stand) wird wiederverwendet.
    /// Steht beim einen „alt“, beim anderen „jung“ (auch „sen.“, „jun.“ …), sind es zwei
    /// Personen, meist Vater und Sohn. Wer dort nur aus dem Lesepult bekannt ist, zählt nicht:
    /// Damit verbindet erst ein Mensch beim Prüfen.
    pub fn person_im_haus(&self, haus: HausId, p: &NeuePerson) -> Result<PersonId> {
        use crate::zusatz::{alt_und_jung, generation_aus};
        let gesucht = (
            schluessel(&p.vorname),
            schluessel(&p.nachname),
            schluessel(p.stand.as_deref().unwrap_or("")),
        );
        let generation = generation_aus(
            [p.stand.as_deref(), p.zusatz.as_deref()]
                .into_iter()
                .flatten(),
        );
        let mut stmt = self.tx.prepare_cached(
            "SELECT DISTINCT p.id, p.vorname, p.nachname, coalesce(p.stand, ''), \
             coalesce(p.zusatz, ''), (SELECT group_concat(coalesce(x.zusatz, ''), ', ') \
             FROM events x WHERE x.person_id = p.id) FROM persons p \
             JOIN events e ON e.person_id = p.id WHERE e.haus_id = ?1 \
             AND e.id NOT IN (SELECT id FROM lesepult_ereignisse)",
        )?;
        let mut zeilen = stmt.query([haus.0])?;
        while let Some(z) = zeilen.next()? {
            let stand: String = z.get(3)?;
            let kandidat = (
                schluessel(&z.get::<_, String>(1)?),
                schluessel(&z.get::<_, String>(2)?),
                schluessel(&stand),
            );
            let zusatz: String = z.get(4)?;
            let ereignisse: String = z.get::<_, Option<String>>(5)?.unwrap_or_default();
            let andere = generation_aus([stand.as_str(), zusatz.as_str(), ereignisse.as_str()]);
            if kandidat == gesucht && !alt_und_jung(generation, andere) {
                return Ok(PersonId(z.get(0)?));
            }
        }
        self.tx.execute(
            "INSERT INTO persons (vorname, nachname, zusatz, stand, beruf) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                p.vorname.trim(),
                p.nachname.trim(),
                p.zusatz,
                p.stand,
                p.beruf
            ],
        )?;
        Ok(PersonId(self.tx.last_insert_rowid()))
    }

    /// Wie [`Schreiber::person_im_haus`], rät aber nicht: Gibt es mehrere dieses Namens oder
    /// passt die eine nicht sicher (Stand, „alt“ und „jung“), entsteht eine neue Person. `true`
    /// heißt, dass es so war.
    pub(crate) fn person_im_haus_eindeutig(
        &self,
        haus: HausId,
        p: &NeuePerson,
    ) -> Result<(PersonId, bool)> {
        let mut stmt = self.tx.prepare_cached(
            "SELECT DISTINCT p.id, p.vorname, p.nachname FROM persons p \
             JOIN events e ON e.person_id = p.id WHERE e.haus_id = ?1 \
             AND e.id NOT IN (SELECT id FROM lesepult_ereignisse)",
        )?;
        let gesucht = (schluessel(&p.vorname), schluessel(&p.nachname));
        let gleiche: Vec<i64> = stmt
            .query_map([haus.0], |r| {
                let name = (r.get::<_, String>(1)?, r.get::<_, String>(2)?);
                Ok((r.get(0)?, (schluessel(&name.0), schluessel(&name.1))))
            })?
            .collect::<rusqlite::Result<Vec<(i64, _)>>>()?
            .into_iter()
            .filter(|(_, n)| *n == gesucht)
            .map(|(id, _)| id)
            .collect();
        if gleiche.len() > 1 {
            return Ok((self.person_anlegen(p)?, true));
        }
        let person = self.person_im_haus(haus, p)?;
        Ok((person, gleiche.first().is_some_and(|g| *g != person.0)))
    }

    /// Legt eine Person an, ohne nach einer vorhandenen zu suchen (für Nennungen ohne Haus).
    pub fn person_anlegen(&self, p: &NeuePerson) -> Result<PersonId> {
        self.tx.execute(
            "INSERT INTO persons (vorname, nachname, zusatz, stand, beruf) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                p.vorname.trim(),
                p.nachname.trim(),
                p.zusatz,
                p.stand,
                p.beruf
            ],
        )?;
        Ok(PersonId(self.tx.last_insert_rowid()))
    }

    /// Legt das Ereignis an und verknüpft es mit seiner Fundstelle.
    pub fn ereignis_anlegen(
        &self,
        e: &NeuesEreignis,
        fundstelle: FundstelleId,
    ) -> Result<EreignisId> {
        self.tx.execute(
            "INSERT INTO events (person_id, haus_id, typ, jahr, datum_text, datum, reihenfolge, \
             name_original, beruf, zusatz, notizen, folge) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                e.person.0,
                e.haus.map(|h| h.0),
                e.typ,
                e.jahr,
                e.datum_text,
                e.datum,
                e.reihenfolge,
                e.name_original,
                e.beruf,
                e.zusatz,
                e.notizen,
                e.folge.map(crate::Folge::als_text)
            ],
        )?;
        let id = self.tx.last_insert_rowid();
        self.tx.execute(
            "INSERT INTO event_citations (event_id, citation_id) VALUES (?1, ?2)",
            params![id, fundstelle.0],
        )?;
        Ok(EreignisId(id))
    }

    pub fn gebaeude_anlegen(&self, g: &NeuesGebaeude) -> Result<i64> {
        self.tx.execute(
            "INSERT INTO buildings (citation_id, haus_id, bezeichnung, wert_fl, wert_text, \
             datum_text, datum) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                g.fundstelle.0,
                g.haus.map(|h| h.0),
                g.bezeichnung,
                g.wert_fl,
                g.wert_text,
                g.datum_text,
                g.datum
            ],
        )?;
        Ok(self.tx.last_insert_rowid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fehler, Projekt};

    fn projekt() -> (tempfile::TempDir, Projekt) {
        let dir = tempfile::tempdir().unwrap();
        let p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
        (dir, p)
    }

    fn quelle(s: &Schreiber) -> QuelleId {
        s.quelle_anlegen(&NeueQuelle {
            titel: "Brandkataster B VII 4".into(),
            typ: Some("Brandkataster".into()),
            signatur: Some("B VII 4".into()),
            archiv: Some("Gemeindearchiv Zellingen".into()),
            von: Some(1817),
            bis: Some(1871),
            bearbeitung: Some("Abschrift".into()),
        })
        .unwrap()
    }

    fn fundstelle(s: &Schreiber, q: QuelleId, haus: HausId, gruende: Vec<String>) -> FundstelleId {
        s.fundstelle_anlegen(&NeueFundstelle {
            quelle: q,
            haus: Some(haus),
            angabe: "Nr. 102".into(),
            originaltext: None,
            zeilen: Some((1, 2)),
            pruefgruende: gruende,
            lage: None,
            bemerkung: None,
        })
        .unwrap()
    }

    fn person(vorname: &str, nachname: &str, stand: Option<&str>) -> NeuePerson {
        NeuePerson {
            vorname: vorname.into(),
            nachname: nachname.into(),
            zusatz: stand.map(str::to_string),
            stand: stand.map(str::to_string),
            beruf: None,
        }
    }

    fn besitzer(s: &Schreiber, p: PersonId, haus: HausId, f: FundstelleId) {
        s.ereignis_anlegen(
            &NeuesEreignis {
                person: p,
                haus: Some(haus),
                typ: "Besitzer".into(),
                jahr: None,
                datum_text: None,
                datum: None,
                reihenfolge: Some(1),
                name_original: None,
                beruf: None,
                zusatz: None,
                notizen: None,
                folge: None,
            },
            f,
        )
        .unwrap();
    }

    #[test]
    fn haus_wird_einmal_angelegt() {
        let (_d, mut p) = projekt();
        p.transaktion(|s| {
            let a = s.haus("101 1/2")?;
            let b = s.haus("101 ½")?;
            assert_eq!(a, b);
            Ok(())
        })
        .unwrap();
        let (nr, sort): (String, f64) = p
            .conn
            .query_row("SELECT hausnummer, sortierung FROM houses", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(nr, "101 ½");
        assert_eq!(sort, 101.5);
    }

    #[test]
    fn ungueltige_hausnummer_ist_fehler() {
        let (_d, mut p) = projekt();
        let r = p.transaktion(|s| s.haus("x"));
        assert!(matches!(r, Err(Fehler::Ungueltig(_))));
    }

    #[test]
    fn person_im_selben_haus_zusammengefuehrt() {
        let (_d, mut p) = projekt();
        p.transaktion(|s| {
            let q = quelle(s);
            let h102 = s.haus("102")?;
            let h230 = s.haus("230")?;
            let f = fundstelle(s, q, h102, vec![]);
            let a = s.person_im_haus(h102, &person("Georg", "Weber", None))?;
            besitzer(s, a, h102, f);
            let b = s.person_im_haus(h102, &person("georg ", " weber", None))?;
            assert_eq!(a, b, "gleicher Name im selben Haus");
            let c = s.person_im_haus(h230, &person("Georg", "Weber", None))?;
            assert_ne!(a, c, "anderes Haus");
            let d = s.person_im_haus(h102, &person("Georg", "Weber", Some("ledig")))?;
            assert_ne!(a, d, "anderer Stand");
            Ok(())
        })
        .unwrap();
    }

    /// Tabellen-Import: „sen.“ und „jun.“ stehen nur im Zusatz, nicht im Stand.
    #[test]
    fn alt_und_jung_nie_zusammen() {
        let (_d, mut p) = projekt();
        p.transaktion(|s| {
            let q = quelle(s);
            let h = s.haus("102")?;
            let f = fundstelle(s, q, h, vec![]);
            let mit = |zusatz: Option<&str>| NeuePerson {
                vorname: "Georg".into(),
                nachname: "Kilian".into(),
                zusatz: zusatz.map(str::to_string),
                ..Default::default()
            };
            let alt = s.person_im_haus(h, &mit(Some("sen.")))?;
            besitzer(s, alt, h, f);
            let jung = s.person_im_haus(h, &mit(Some("jun.")))?;
            assert_ne!(alt, jung, "alt und jung sind zwei Personen");
            besitzer(s, jung, h, f);
            let wieder = s.person_im_haus(h, &mit(Some("der Alt")))?;
            assert_eq!(wieder, alt);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn ereignis_hat_seine_fundstelle() {
        let (_d, mut p) = projekt();
        p.transaktion(|s| {
            let q = quelle(s);
            let h = s.haus("102")?;
            let f = fundstelle(s, q, h, vec![]);
            let a = s.person_im_haus(h, &person("Georg", "Weber", None))?;
            besitzer(s, a, h, f);
            Ok(())
        })
        .unwrap();
        let n: i64 = p
            .conn
            .query_row("SELECT count(*) FROM event_citations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn pruefgruende_setzen_status() {
        let (_d, mut p) = projekt();
        p.transaktion(|s| {
            let q = quelle(s);
            let h = s.haus("1")?;
            fundstelle(
                s,
                q,
                h,
                vec!["Datum ohne Person".into(), "Gesamtwert".into()],
            );
            fundstelle(s, q, h, vec![]);
            Ok(())
        })
        .unwrap();
        let mut stmt = p
            .conn
            .prepare("SELECT status, pruefgrund FROM citations ORDER BY id")
            .unwrap();
        let zeilen: Vec<(String, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|z| z.unwrap())
            .collect();
        assert_eq!(
            zeilen,
            vec![
                (
                    "pruefen".to_string(),
                    Some("Datum ohne Person; Gesamtwert".to_string())
                ),
                ("ok".to_string(), None),
            ]
        );
    }

    #[test]
    fn fehler_rollt_alles_zurueck() {
        let (_d, mut p) = projekt();
        let r: crate::Result<()> = p.transaktion(|s| {
            quelle(s);
            Err(Fehler::Ungueltig("Abbruch".into()))
        });
        assert!(r.is_err());
        assert!(p.ist_leer().unwrap());
    }
}
