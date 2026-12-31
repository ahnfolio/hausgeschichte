//! Fundstellen von Hand anlegen, bearbeiten und löschen.
//!
//! Eine Erfassung ist der Inhalt der Fundstellen-Maske. Beim Bearbeiten behalten
//! bestehende Nennungen ihre Kennung (`ereignis`), damit Datumsangaben, die Schreibung im
//! Original, Zeilen, Prüfstatus und Gebäude erhalten bleiben.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::durchgang::lesbar_ab_setzen;
use crate::kennung::{Uebergang, kennung_weitergeben};
use crate::lesepult::haeuser_der_nennungen;
use crate::schreiben::{
    FundstelleId, HausId, NeueFundstelle, NeuePerson, NeuesEreignis, PersonId, QuelleId, Schreiber,
};
use crate::{Fehler, Projekt, Result};

/// Rolle, wenn keine angegeben ist.
pub const ROLLE_STANDARD: &str = "Genannt";

/// Vorschläge für die Rolle einer Nennung.
pub const ROLLEN: [&str; 8] = [
    "Besitzer", "Eintritt", "Austritt", "Bewohner", "Taufe", "Heirat", "Tod", "Genannt",
];

/// Inhalt der Fundstellen-Maske.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Erfassung {
    pub quelle: i64,
    /// Stelle in der Quelle, etwa „S. 34“ oder „Nr. 102“. Pflicht.
    pub angabe: String,
    /// Hausnummer; leer = Fundstelle ohne Haus.
    pub haus: String,
    pub originaltext: String,
    pub bemerkung: String,
    pub nennungen: Vec<ErfassteNennung>,
    /// Gebäude mit ihren Werten; beim Bearbeiten behalten bestehende ihre Kennung.
    pub gebaeude: Vec<crate::ErfasstesGebaeude>,
}

/// Eine Person, wie sie an der Fundstelle genannt ist.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ErfassteNennung {
    /// Bestehende Nennung (beim Bearbeiten), sonst `None`.
    pub ereignis: Option<i64>,
    pub rolle: String,
    pub vorname: String,
    pub nachname: String,
    pub beruf: String,
    pub zusatz: String,
    pub jahr: Option<i32>,
    /// Gemeinsam mit der vorigen Nennung („und“) oder ihr Nachfolger („nun“).
    pub folge: Option<crate::Folge>,
}

impl ErfassteNennung {
    fn ist_leer(&self) -> bool {
        [&self.vorname, &self.nachname, &self.beruf, &self.zusatz]
            .iter()
            .all(|t| t.trim().is_empty())
    }
}

fn text(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn gleicher_name(a: (&str, &str), b: (&str, &str)) -> bool {
    let n = |t: &str| {
        t.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    n(a.0) == n(b.0) && n(a.1) == n(b.1)
}

impl Projekt {
    /// Die gespeicherte Fundstelle als Inhalt der Maske.
    pub fn erfassung_von(&self, id: i64) -> Result<Option<Erfassung>> {
        let Some(f) = self.fundstelle(id)? else {
            return Ok(None);
        };
        Ok(Some(Erfassung {
            quelle: f.quelle_id,
            angabe: f.angabe,
            haus: f.haus.unwrap_or_default(),
            originaltext: f.original.join("\n"),
            bemerkung: f.bemerkung.unwrap_or_default(),
            nennungen: f
                .nennungen
                .into_iter()
                .map(|n| ErfassteNennung {
                    ereignis: Some(n.ereignis_id),
                    rolle: n.rolle,
                    vorname: n.vorname,
                    nachname: n.nachname,
                    beruf: n.beruf.unwrap_or_default(),
                    zusatz: n.zusatz.unwrap_or_default(),
                    jahr: n.jahr,
                    folge: n.folge,
                })
                .collect(),
            gebaeude: self.erfasste_gebaeude(id)?,
        }))
    }

    /// Legt eine Fundstelle an (`id` = `None`) oder ersetzt den Inhalt einer bestehenden.
    /// Gibt die Kennung der Fundstelle zurück. Bei einem Fehler bleibt nichts geschrieben.
    pub fn fundstelle_speichern(&mut self, id: Option<i64>, e: &Erfassung) -> Result<i64> {
        self.transaktion(|s| {
            let fid = speichern_in(s, id, e, None)?;
            aufraeumen(s)?;
            Ok(fid)
        })
    }

    /// Löscht eine Fundstelle mit ihren Nennungen und Gebäuden.
    pub fn fundstelle_loeschen(&mut self, id: i64) -> Result<()> {
        self.transaktion(|s| {
            loeschen_in(s, id)?;
            aufraeumen(s)?;
            lesbar_ab_setzen(s)
        })
    }
}

/// Schreibt die Fundstelle, ohne danach aufzuräumen. Mit `unklar` wird bei gleichnamigen Personen
/// im Haus nicht geraten ([`Schreiber::person_im_haus_eindeutig`]); die Namen stehen danach darin.
pub(crate) fn speichern_in(
    s: &Schreiber,
    id: Option<i64>,
    e: &Erfassung,
    unklar: Option<&mut Vec<String>>,
) -> Result<i64> {
    let angabe = text(&e.angabe).ok_or_else(|| {
        Fehler::Ungueltig(
            tr!(
                "Bitte die Stelle in der Quelle angeben, etwa „S. 34“.",
                "Please give the place in the source, e.g. “p. 34”."
            )
            .into(),
        )
    })?;
    // Zählung des bisherigen Hauses, wenn die Fundstelle aus dem Lesepult kommt: Ein Band dort
    // kann über den Wechsel der Zählung reichen.
    let aus_lesepult: Option<Option<i64>> = match id {
        Some(id) => {
            s.tx.query_row(
                "SELECT h.zaehlung_id FROM citations c LEFT JOIN houses h ON h.id = c.haus_id \
                 WHERE c.id = ?1 AND c.id IN (SELECT id FROM lesepult_fundstellen)",
                [id],
                |r| r.get(0),
            )
            .optional()?
        }
        None => None,
    };
    // Ein Kind ohne Namen kommt aus dem Lesepult mit leerem Namen
    let ohne_namen = |n: &ErfassteNennung| aus_lesepult.is_some() && n.ereignis.is_some();
    let nennungen: Vec<&ErfassteNennung> = e
        .nennungen
        .iter()
        .filter(|n| !n.ist_leer() || ohne_namen(n))
        .collect();
    for (i, n) in e.nennungen.iter().enumerate() {
        if !ohne_namen(n) && !n.ist_leer() && n.nachname.trim().is_empty() {
            return Err(Fehler::Ungueltig(trf!(
                "In Zeile {} fehlt der Nachname.",
                "The last name is missing in line {}.",
                i + 1
            )));
        }
    }
    let quelle_da: Option<i64> =
        s.tx.query_row("SELECT id FROM sources WHERE id = ?1", [e.quelle], |r| {
            r.get(0)
        })
        .optional()?;
    if quelle_da.is_none() {
        return Err(Fehler::Ungueltig(
            tr!("Bitte eine Quelle wählen.", "Please choose a source.").into(),
        ));
    }
    let zaehlung = match aus_lesepult.flatten() {
        Some(z) => z,
        None => s.quelle_zaehlung(QuelleId(e.quelle))?,
    };
    let haus = match text(&e.haus) {
        Some(nr) => Some(s.haus_in(zaehlung, &nr)?),
        None => None,
    };
    let original = text(&e.originaltext);
    let bemerkung = text(&e.bemerkung);
    let fid = match id {
        None => s.fundstelle_anlegen(&NeueFundstelle {
            quelle: QuelleId(e.quelle),
            haus,
            angabe: angabe.clone(),
            originaltext: original,
            zeilen: None,
            pruefgruende: Vec::new(),
            lage: None,
            bemerkung,
        })?,
        Some(id) => {
            let n = s.tx.execute(
                "UPDATE citations SET source_id = ?1, haus_id = ?2, angabe = ?3, \
                 originaltext = ?4, bemerkung = ?5 WHERE id = ?6",
                params![e.quelle, haus.map(|h| h.0), angabe, original, bemerkung, id],
            )?;
            if n == 0 {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Diese Fundstelle gibt es nicht mehr.",
                        "This source entry no longer exists."
                    )
                    .into(),
                ));
            }
            s.tx.execute(
                "UPDATE buildings SET haus_id = ?1 WHERE citation_id = ?2",
                params![haus.map(|h| h.0), id],
            )?;
            FundstelleId(id)
        }
    };
    nennungen_schreiben(s, fid, haus, &nennungen, unklar, aus_lesepult.is_some())?;
    if aus_lesepult.is_some() {
        haeuser_der_nennungen(s, fid.0)?;
    }
    s.gebaeude_erfassen(fid, haus, &e.gebaeude)?;
    Ok(fid.0)
}

/// Löscht eine Fundstelle mit ihren Nennungen und Gebäuden, ohne danach aufzuräumen.
pub(crate) fn loeschen_in(s: &Schreiber, id: i64) -> Result<()> {
    s.tx.execute(
        "DELETE FROM events WHERE id IN (SELECT event_id FROM event_citations WHERE citation_id = ?1) \
         AND id NOT IN (SELECT event_id FROM event_citations WHERE citation_id != ?1)",
        [id],
    )?;
    if s.tx.execute("DELETE FROM citations WHERE id = ?1", [id])? == 0 {
        return Err(Fehler::Ungueltig(
            tr!(
                "Diese Fundstelle gibt es nicht mehr.",
                "This source entry no longer exists."
            )
            .into(),
        ));
    }
    Ok(())
}

fn nennungen_schreiben(
    s: &Schreiber,
    fid: FundstelleId,
    haus: Option<HausId>,
    nennungen: &[&ErfassteNennung],
    mut unklar: Option<&mut Vec<String>>,
    aus_lesepult: bool,
) -> Result<()> {
    let mut stmt = s.tx.prepare(
        "SELECT e.id, e.person_id, p.vorname, p.nachname, e.haus_id FROM event_citations ec \
         JOIN events e ON e.id = ec.event_id JOIN persons p ON p.id = e.person_id \
         WHERE ec.citation_id = ?1",
    )?;
    type Bisher = (i64, i64, String, String, Option<i64>);
    let bisher: Vec<Bisher> = stmt
        .query_map([fid.0], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut behalten = HashSet::new();
    // (bisherige, neue) Person der Nennungen, die an eine andere gehen
    let mut wechsel: Vec<(i64, i64)> = Vec::new();
    for (i, n) in nennungen.iter().enumerate() {
        let vorname = n.vorname.trim();
        let nachname = n.nachname.trim();
        let rolle = text(&n.rolle).unwrap_or_else(|| ROLLE_STANDARD.into());
        let alt = n.ereignis.and_then(|id| bisher.iter().find(|b| b.0 == id));
        let mut person = |s: &Schreiber| -> Result<PersonId> {
            let p = NeuePerson {
                vorname: vorname.into(),
                nachname: nachname.into(),
                zusatz: text(&n.zusatz),
                ..Default::default()
            };
            // gleiche Namen im selben Haus sagen dort nichts: verbunden wird erst beim Prüfen
            match (haus.filter(|_| !aus_lesepult), unklar.as_deref_mut()) {
                (Some(h), Some(unklar)) => {
                    let (id, mehrdeutig) = s.person_im_haus_eindeutig(h, &p)?;
                    if mehrdeutig {
                        unklar.push(format!("{vorname} {nachname}").trim().to_string());
                    }
                    Ok(id)
                }
                (Some(h), None) => s.person_im_haus(h, &p),
                (None, _) => s.person_anlegen(&p),
            }
        };
        match alt {
            Some((eid, pid, v, nn, alt_haus)) => {
                let gleich = gleicher_name((v, nn), (vorname, nachname));
                // Personen gelten nur innerhalb eines Hauses als dieselbe
                let person_id = if gleich && (aus_lesepult || *alt_haus == haus.map(|h| h.0)) {
                    *pid
                } else {
                    person(s)?.0
                };
                if person_id != *pid {
                    wechsel.push((*pid, person_id));
                }
                s.tx.execute(
                    "UPDATE events SET person_id = ?1, haus_id = ?2, typ = ?3, jahr = ?4, beruf = ?5, \
                     zusatz = ?6, reihenfolge = ?7, \
                     name_original = CASE WHEN ?8 THEN name_original ELSE ?9 END, folge = ?11 \
                     WHERE id = ?10",
                    params![
                        person_id,
                        haus.map(|h| h.0),
                        rolle,
                        n.jahr,
                        text(&n.beruf),
                        text(&n.zusatz),
                        i as u32 + 1,
                        gleich,
                        format!("{vorname} {nachname}").trim(),
                        eid,
                        n.folge.map(crate::Folge::als_text)
                    ],
                )?;
                behalten.insert(*eid);
            }
            None => {
                let p = person(s)?;
                let eid = s.ereignis_anlegen(
                    &NeuesEreignis {
                        person: p,
                        haus,
                        typ: rolle,
                        jahr: n.jahr,
                        datum_text: None,
                        datum: None,
                        reihenfolge: Some(i as u32 + 1),
                        name_original: Some(format!("{vorname} {nachname}").trim().to_string()),
                        beruf: text(&n.beruf),
                        zusatz: text(&n.zusatz),
                        notizen: None,
                        folge: n.folge,
                    },
                    fid,
                )?;
                behalten.insert(eid.0);
            }
        }
    }
    for (eid, ..) in &bisher {
        if !behalten.contains(eid) {
            s.tx.execute("DELETE FROM events WHERE id = ?1", [eid])?;
        }
    }
    // Hat die bisherige Person keine Nennung mehr, führt ihre Kennung zur neuen. Steht sie noch
    // als Vater oder Mutter da, bleibt sie bestehen, und die Kennung ist nicht mehr eindeutig.
    for (alt, neu) in wechsel {
        let (genannt, elternteil): (bool, bool) = s.tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM events WHERE person_id = ?1), \
             EXISTS (SELECT 1 FROM persons WHERE vater_id = ?1 OR mutter_id = ?1)",
            [alt],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if !genannt {
            let art = if elternteil {
                Uebergang::Abgeteilt
            } else {
                Uebergang::Zusammen
            };
            kennung_weitergeben(s, alt, neu, art)?;
        }
    }
    Ok(())
}

/// Entfernt Personen ohne Nennung und Häuser ohne Fundstelle, Nennung, Gebäude und Fläche
/// in einem Plan.
pub(crate) fn aufraeumen(s: &Schreiber) -> Result<()> {
    s.tx.execute(
        "DELETE FROM persons WHERE id NOT IN (SELECT person_id FROM events) \
         AND id NOT IN (SELECT vater_id FROM persons WHERE vater_id IS NOT NULL) \
         AND id NOT IN (SELECT mutter_id FROM persons WHERE mutter_id IS NOT NULL)",
        [],
    )?;
    s.tx.execute(
        "DELETE FROM houses WHERE id NOT IN (SELECT haus_id FROM citations WHERE haus_id IS NOT NULL) \
         AND id NOT IN (SELECT haus_id FROM events WHERE haus_id IS NOT NULL) \
         AND id NOT IN (SELECT haus_id FROM buildings WHERE haus_id IS NOT NULL) \
         AND id NOT IN (SELECT haus_id FROM plan_flaechen WHERE haus_id IS NOT NULL) \
         AND id NOT IN (SELECT haus_id FROM plan_zeichnung_haeuser)",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansicht::tests::beispiel;
    use crate::{Fehler, NeuesGebaeude};

    fn nennung(rolle: &str, vor: &str, nach: &str) -> ErfassteNennung {
        ErfassteNennung {
            rolle: rolle.into(),
            vorname: vor.into(),
            nachname: nach.into(),
            ..Default::default()
        }
    }

    fn zahl(b: &crate::ansicht::tests::Beispiel, sql: &str) -> i64 {
        b.projekt.conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn neue_fundstelle_mit_nennungen() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b1.0,
            angabe: " S. 12 ".into(),
            haus: "103".into(),
            originaltext: "Hans Kraus Häcker\nEva".into(),
            bemerkung: String::new(),
            nennungen: vec![
                ErfassteNennung {
                    beruf: "Häcker".into(),
                    jahr: Some(1801),
                    ..nennung("Besitzer", " Hans ", "Kraus")
                },
                nennung("Besitzer", "", ""),
                nennung(" ", "Eva", "Kraus"),
            ],
            gebaeude: Vec::new(),
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.angabe, "S. 12");
        assert_eq!(f.haus.as_deref(), Some("103"));
        assert!(!f.status_pruefen);
        assert_eq!(f.original, ["Hans Kraus Häcker", "Eva"]);
        assert_eq!(f.nennungen.len(), 2, "leere Zeile fällt weg");
        assert_eq!(f.nennungen[0].name(), "Hans Kraus");
        assert_eq!(f.nennungen[0].rolle, "Besitzer");
        assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Häcker"));
        assert_eq!(f.nennungen[0].jahr, Some(1801));
        assert_eq!(f.nennungen[1].rolle, "Genannt");
        assert!(
            b.projekt
                .haeuser_kurz()
                .unwrap()
                .iter()
                .any(|h| h.nr == "103")
        );
    }

    #[test]
    fn ohne_haus_und_ohne_nennungen() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 1".into(),
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.haus, None);
        assert!(f.nennungen.is_empty());
        assert!(f.original.is_empty());
    }

    #[test]
    fn person_im_selben_haus_wird_wiederverwendet() {
        let mut b = beispiel();
        let alt = b.projekt.haus_ansicht("102").unwrap().unwrap().quellen[0].fundstellen[0]
            .nennungen[0]
            .clone();
        assert_eq!(alt.name(), "Georg Weber");
        let e = Erfassung {
            quelle: b.b1.0,
            angabe: "S. 40".into(),
            haus: "102".into(),
            nennungen: vec![nennung("Besitzer", "Georg", "Weber")],
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.nennungen[0].person_id, alt.person_id);
    }

    #[test]
    fn pflichtangaben_und_nichts_halb_geschrieben() {
        let mut b = beispiel();
        let vorher = zahl(&b, "SELECT count(*) FROM citations");
        let ohne_stelle = Erfassung {
            quelle: b.b1.0,
            angabe: "  ".into(),
            ..Default::default()
        };
        assert!(matches!(
            b.projekt.fundstelle_speichern(None, &ohne_stelle),
            Err(Fehler::Ungueltig(_))
        ));
        let ohne_nachname = Erfassung {
            quelle: b.b1.0,
            angabe: "S. 2".into(),
            haus: "104".into(),
            nennungen: vec![
                nennung("Besitzer", "Hans", "Kraus"),
                nennung("Besitzer", "Eva", " "),
            ],
            ..Default::default()
        };
        match b.projekt.fundstelle_speichern(None, &ohne_nachname) {
            Err(Fehler::Ungueltig(t)) => assert!(t.contains("Zeile 2"), "{t}"),
            r => panic!("{r:?}"),
        }
        let falsches_haus = Erfassung {
            quelle: b.b1.0,
            angabe: "S. 2".into(),
            haus: "Kirche".into(),
            ..Default::default()
        };
        assert!(
            b.projekt
                .fundstelle_speichern(None, &falsches_haus)
                .is_err()
        );
        let keine_quelle = Erfassung {
            quelle: 999,
            angabe: "S. 2".into(),
            ..Default::default()
        };
        assert!(matches!(
            b.projekt.fundstelle_speichern(None, &keine_quelle),
            Err(Fehler::Ungueltig(_))
        ));
        assert_eq!(zahl(&b, "SELECT count(*) FROM citations"), vorher);
        assert_eq!(
            zahl(&b, "SELECT count(*) FROM houses WHERE hausnummer = '104'"),
            0
        );
    }

    #[test]
    fn bearbeiten_erhaelt_datum_gebaeude_zeilen_und_status() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        let georg = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].ereignis_id;
        b.projekt
            .conn
            .execute(
                "UPDATE events SET datum_text = '3. Jenner 1820' WHERE id = ?1",
                [georg],
            )
            .unwrap();
        b.projekt
            .transaktion(|s| {
                s.gebaeude_anlegen(&NeuesGebaeude {
                    fundstelle: crate::FundstelleId(id),
                    haus: None,
                    bezeichnung: "1 Haus".into(),
                    wert_fl: Some(400),
                    wert_text: None,
                    datum_text: None,
                    datum: None,
                })
            })
            .unwrap();

        let mut e = b.projekt.erfassung_von(id).unwrap().unwrap();
        assert_eq!(e.originaltext.lines().count(), 4);
        assert_eq!(e.nennungen.len(), 2);
        assert_eq!(e.nennungen[0].ereignis, Some(georg));
        e.nennungen[0].beruf = "Schiffer".into();
        e.nennungen.remove(1);
        e.nennungen.push(nennung("Besitzer", "Anna", "Hofmann"));
        assert_eq!(b.projekt.fundstelle_speichern(Some(id), &e).unwrap(), id);

        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert!(f.status_pruefen, "Prüfstatus bleibt");
        assert_eq!(f.zeilen, Some((1122, 1136)));
        assert_eq!(f.gebaeude.len(), 1);
        assert_eq!(f.nennungen.len(), 2);
        assert_eq!(f.nennungen[0].ereignis_id, georg);
        assert_eq!(f.nennungen[0].datum_text.as_deref(), Some("3. Jenner 1820"));
        assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Schiffer"));
        assert_eq!(
            f.nennungen[0].name_original.as_deref(),
            Some("Georg Hofmann")
        );
        assert_eq!(f.nennungen[1].name(), "Anna Hofmann");
        assert_eq!(
            zahl(
                &b,
                "SELECT count(*) FROM persons WHERE nachname = 'Günther'"
            ),
            0
        );
    }

    #[test]
    fn name_aendern_betrifft_nur_diese_nennung() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 40".into(),
            haus: "102".into(),
            nennungen: vec![nennung("Besitzer", "Georg", "Weber")],
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let mut e = b.projekt.erfassung_von(id).unwrap().unwrap();
        e.nennungen[0].nachname = "Weeber".into();
        b.projekt.fundstelle_speichern(Some(id), &e).unwrap();
        let neu = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].clone();
        assert_eq!(neu.name(), "Georg Weeber");
        assert_eq!(neu.name_original.as_deref(), Some("Georg Weeber"));
        let alt = &b.projekt.haus_ansicht("102").unwrap().unwrap().quellen[0].fundstellen[0];
        assert_eq!(alt.nennungen[0].name(), "Georg Weber");
        assert_ne!(alt.nennungen[0].person_id, neu.person_id);
    }

    #[test]
    fn hauswechsel_ordnet_person_neu_zu() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 40".into(),
            haus: "102".into(),
            nennungen: vec![nennung("Besitzer", "Georg", "Weber")],
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let in_102 = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].person_id;
        let mut e = b.projekt.erfassung_von(id).unwrap().unwrap();
        e.haus = "103".into();
        b.projekt.fundstelle_speichern(Some(id), &e).unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.haus.as_deref(), Some("103"));
        assert_ne!(
            f.nennungen[0].person_id, in_102,
            "Personen nur im selben Haus zusammenführen"
        );
    }

    #[test]
    fn loeschen_raeumt_personen_und_leere_haeuser_auf() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b1.0,
            angabe: "S. 12".into(),
            haus: "103".into(),
            nennungen: vec![nennung("Besitzer", "Hans", "Kraus")],
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        b.projekt.fundstelle_loeschen(id).unwrap();
        assert!(b.projekt.fundstelle(id).unwrap().is_none());
        assert!(
            !b.projekt
                .haeuser_kurz()
                .unwrap()
                .iter()
                .any(|h| h.nr == "103")
        );
        assert_eq!(
            zahl(&b, "SELECT count(*) FROM houses WHERE hausnummer = '103'"),
            0
        );
        assert_eq!(
            zahl(&b, "SELECT count(*) FROM persons WHERE nachname = 'Kraus'"),
            0
        );

        let pruef = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt.fundstelle_loeschen(pruef).unwrap();
        assert!(
            b.projekt.haus_ansicht("102").unwrap().is_some(),
            "102 hat noch B VII 1"
        );
        assert!(
            b.projekt.fundstelle_loeschen(pruef).is_err(),
            "gibt es nicht mehr"
        );
    }
}
