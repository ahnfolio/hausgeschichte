//! Dauerhafte Kennungen: Wer sich eine Person merkt (etwa das Lesepult), findet sie auch nach
//! Zusammenführen, Teilen und Berichtigen wieder. Tabellen und Abfrage für andere Programme
//! stehen in `docs/personen-kennung.md`.

use rusqlite::{OptionalExtension, params};

use crate::personen::aehnlich;
use crate::zaehlungen::schluessel;
use crate::{Fehler, Projekt, Result, Schreiber};

/// Eine Person, zu der eine Kennung führt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KennungPerson {
    pub id: i64,
    pub vorname: String,
    pub nachname: String,
}

impl KennungPerson {
    /// Heißt die Person noch (gleich oder ähnlich) so? Wenn nicht, vor dem Zuordnen fragen.
    pub fn name_passt(&self, vorname: &str, nachname: &str) -> bool {
        let a = (self.vorname.clone(), self.nachname.clone());
        let b = (vorname.to_string(), nachname.to_string());
        // ohne Vornamen (Gemeinde, Kirche) ist `aehnlich` nie wahr, der gleiche Name genügt
        (schluessel(&a.0) == schluessel(&b.0) && schluessel(&a.1) == schluessel(&b.1))
            || aehnlich(&a, &b)
    }
}

/// Wohin eine Kennung führt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonZuKennung {
    Eine(KennungPerson),
    /// Die Person wurde inzwischen geteilt: fragen, nicht raten.
    Mehrere(Vec<KennungPerson>),
    Keine,
}

/// Was mit der Person geschieht, deren Kennung weitergegeben wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Uebergang {
    /// Sie geht in der anderen auf und verschwindet.
    Zusammen,
    /// Sie bleibt; nur ein Teil ihrer Nennungen geht an die andere.
    Abgeteilt,
}

/// Kennung und Verlauf von `von` führen danach auch zu `an`. Vor dem Löschen von `von` aufrufen.
pub(crate) fn kennung_weitergeben(s: &Schreiber, von: i64, an: i64, art: Uebergang) -> Result<()> {
    let art = match art {
        Uebergang::Zusammen => "zusammen",
        Uebergang::Abgeteilt => "abgeteilt",
    };
    // Auch frühere Kennungen: Ihre Nennungen können in jedem der beiden Teile stecken
    s.tx.execute(
        "INSERT INTO personen_verlauf (kennung, person_id, art) \
         SELECT kennung, ?2, CASE ?3 WHEN 'abgeteilt' THEN ?3 ELSE art END \
         FROM personen_verlauf WHERE person_id = ?1 \
         UNION ALL SELECT kennung, ?2, ?3 FROM persons WHERE id = ?1 \
         ON CONFLICT (kennung, person_id) DO UPDATE SET art = excluded.art \
         WHERE excluded.art = 'zusammen'",
        params![von, an, art],
    )?;
    // Die eigene Kennung führt schon über `persons` zu ihr
    s.tx.execute(
        "DELETE FROM personen_verlauf WHERE person_id = ?1 \
         AND kennung = (SELECT kennung FROM persons WHERE id = ?1)",
        [an],
    )?;
    Ok(())
}

/// Alle Personen, zu denen eine Kennung heute führt.
pub(crate) fn personen_zu_kennung(
    conn: &rusqlite::Connection,
    kennung: &str,
) -> Result<Vec<KennungPerson>> {
    Ok(conn
        .prepare_cached(
            "SELECT id, vorname, nachname FROM persons WHERE kennung = ?1 \
             OR id IN (SELECT person_id FROM personen_verlauf WHERE kennung = ?1) ORDER BY id",
        )?
        .query_map([kennung], |r| {
            Ok(KennungPerson {
                id: r.get(0)?,
                vorname: r.get(1)?,
                nachname: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

impl Projekt {
    /// Kennung der Projektdatei; Kopien derselben Datei tragen dieselbe.
    pub fn projekt_kennung(&self) -> Result<String> {
        self.kennungen_dauerhaft()?;
        Ok(self
            .conn
            .query_row("SELECT kennung FROM projekt_angaben", [], |r| r.get(0))?)
    }

    /// Dauerhafte Kennung einer Person.
    pub fn kennung_der_person(&self, id: i64) -> Result<Option<String>> {
        self.kennungen_dauerhaft()?;
        Ok(self
            .conn
            .query_row("SELECT kennung FROM persons WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Schlägt eine gemerkte Kennung nach. Auch bei genau einer Person fragen, wenn ihr Name
    /// nicht mehr passt ([`KennungPerson::name_passt`]) oder die Kennung der Projektdatei
    /// ([`Projekt::projekt_kennung`]) eine andere ist.
    pub fn person_zu_kennung(&self, kennung: &str) -> Result<PersonZuKennung> {
        self.kennungen_dauerhaft()?;
        let mut personen = personen_zu_kennung(&self.conn, kennung)?;
        Ok(match personen.len() {
            0 => PersonZuKennung::Keine,
            1 => PersonZuKennung::Eine(personen.remove(0)),
            _ => PersonZuKennung::Mehrere(personen),
        })
    }

    /// Eine nur im Speicher umgestellte Kopie würfelt ihre Kennungen bei jedem Öffnen neu.
    fn kennungen_dauerhaft(&self) -> Result<()> {
        if self.kennungen_fluechtig {
            return Err(Fehler::Ungueltig(
                tr!("Diese Projektdatei hat noch keine dauerhaften Kennungen. Bitte sie einmal in \
                 Hausgeschichte öffnen.", "This project file does not have permanent identifiers yet. Please open it once in Hausgeschichte.")
                    .into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansicht::tests::{Beispiel, beispiel};
    use crate::ueber_haeuser::tests::{nennen, person_ids};
    use crate::{Erfassung, QuelleId};

    fn kennung(p: &Projekt, id: i64) -> String {
        p.kennung_der_person(id).unwrap().unwrap()
    }

    /// Personen, zu denen die Kennung führt.
    fn ziele(p: &Projekt, k: &str) -> Vec<i64> {
        match p.person_zu_kennung(k).unwrap() {
            PersonZuKennung::Keine => vec![],
            PersonZuKennung::Eine(x) => vec![x.id],
            PersonZuKennung::Mehrere(x) => {
                assert!(x.len() > 1);
                x.iter().map(|x| x.id).collect()
            }
        }
    }

    fn id(p: &Projekt, nachname: &str) -> i64 {
        let ids = person_ids(p, nachname);
        assert_eq!(ids.len(), 1, "{nachname}");
        ids[0]
    }

    fn nennung(b: &mut Beispiel, q: QuelleId, nr: &str, vor: &str, nach: &str) {
        b.projekt
            .transaktion(|s| {
                let z = s.quelle_zaehlung(q)?;
                nennen(s, q, z, nr, vor, nach, "Besitzer", None)
            })
            .unwrap();
    }

    /// Fundstelle, an der die Person genannt ist (die erste).
    fn fundstelle(p: &Projekt, person: i64) -> (i64, Erfassung) {
        let f: i64 = p
            .conn
            .query_row(
                "SELECT min(ec.citation_id) FROM event_citations ec \
                 JOIN events e ON e.id = ec.event_id WHERE e.person_id = ?1",
                [person],
                |r| r.get(0),
            )
            .unwrap();
        (f, p.erfassung_von(f).unwrap().unwrap())
    }

    /// Georg Weber steht in Nr. 102 in B VII 1 und B VII 4; B VII 4 kommt in eine eigene Zählung.
    fn geteilt() -> (Beispiel, String, Vec<i64>) {
        let mut b = beispiel();
        let b4 = b.b4;
        nennung(&mut b, b4, "102", "Georg", "Weber");
        let k = kennung(&b.projekt, id(&b.projekt, "Weber"));
        let neu = b.projekt.zaehlung_anlegen("1817", None, None).unwrap();
        b.projekt.quelle_verschieben(b4.0, neu).unwrap();
        let teile = person_ids(&b.projekt, "Weber");
        assert_eq!(teile.len(), 2);
        (b, k, teile)
    }

    #[test]
    fn neue_personen_bekommen_eigene_kennungen() {
        let b = beispiel();
        let alle: Vec<String> = ["Weber", "Rein", "Goldstein", "Hofmann", "Günther"]
            .iter()
            .map(|n| kennung(&b.projekt, id(&b.projekt, n)))
            .collect();
        for k in &alle {
            assert_eq!(k.len(), 32);
            assert_eq!(alle.iter().filter(|x| *x == k).count(), 1);
        }
        let rein = id(&b.projekt, "Rein");
        assert_eq!(
            b.projekt.person_zu_kennung(&alle[1]).unwrap(),
            PersonZuKennung::Eine(KennungPerson {
                id: rein,
                vorname: "Adam".into(),
                nachname: "Rein".into()
            })
        );
        assert_eq!(b.projekt.projekt_kennung().unwrap().len(), 32);
        assert_eq!(b.projekt.kennung_der_person(9999).unwrap(), None);
        assert!(ziele(&b.projekt, "gibt es nicht").is_empty());
    }

    #[test]
    fn name_passt_bei_gleicher_und_aehnlicher_schreibung() {
        let p = |v: &str, n: &str| KennungPerson {
            id: 1,
            vorname: v.into(),
            nachname: n.into(),
        };
        assert!(p("Georg", "Hofmann").name_passt("Georg", "Hoffmann"));
        assert!(p("", "Gemeinde").name_passt("", "Gemeinde"));
        assert!(!p("Georg", "Hofmann").name_passt("Adam", "Rein"));
        assert!(!p("", "Gemeinde").name_passt("", "Kirche"));
    }

    #[test]
    fn wieder_vergebene_nummer_ist_nicht_dieselbe_person() {
        let mut b = beispiel();
        let b1 = b.b1;
        nennung(&mut b, b1, "300", "Eva", "Letzte");
        let alt = id(&b.projekt, "Letzte");
        let k = kennung(&b.projekt, alt);
        let (f, _) = fundstelle(&b.projekt, alt);
        b.projekt.fundstelle_loeschen(f).unwrap();
        assert!(ziele(&b.projekt, &k).is_empty());
        nennung(&mut b, b1, "300", "Hans", "Fremd");
        assert_eq!(id(&b.projekt, "Fremd"), alt, "Nummer wieder vergeben");
        assert!(ziele(&b.projekt, &k).is_empty());
        assert_ne!(kennung(&b.projekt, alt), k);
    }

    #[test]
    fn zusammenfuehren_in_folge_fuehrt_zur_letzten() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let (x, y, z) = (id(p, "Weber"), id(p, "Rein"), id(p, "Goldstein"));
        let k = [kennung(p, x), kennung(p, y), kennung(p, z)];
        p.personen_zusammenfuehren(y, &[x]).unwrap();
        assert_eq!(ziele(p, &k[0]), [y]);
        p.personen_zusammenfuehren(z, &[y]).unwrap();
        for k in &k {
            assert_eq!(ziele(p, k), [z]);
        }
        assert_eq!(kennung(p, z), k[2], "die behaltene behält ihre Kennung");
    }

    #[test]
    fn abschrift_nimmt_die_kennung_mit() {
        let mut b = beispiel();
        let (b1, b4) = (b.b1, b.b4);
        nennung(&mut b, b1, "192", "Michel", "Seubert");
        nennung(&mut b, b4, "192", "Michael", "Seubert");
        let ids = person_ids(&b.projekt, "Seubert");
        let k = [kennung(&b.projekt, ids[0]), kennung(&b.projekt, ids[1])];
        assert_eq!(b.projekt.abschrift_setzen(b4.0, Some(b1.0)).unwrap(), 1);
        let rest = id(&b.projekt, "Seubert");
        assert_eq!(ziele(&b.projekt, &k[0]), [rest]);
        assert_eq!(ziele(&b.projekt, &k[1]), [rest]);
    }

    #[test]
    fn teilen_und_wieder_zusammenfuehren() {
        for umgekehrt in [false, true] {
            let (mut b, k, teile) = geteilt();
            let p = &mut b.projekt;
            assert_eq!(ziele(p, &k), teile);
            let k_teil = kennung(p, teile[1]);
            assert_eq!(ziele(p, &k_teil), [teile[1]], "der Teil ist eindeutig");
            let (behalten, weg) = if umgekehrt {
                (teile[1], teile[0])
            } else {
                (teile[0], teile[1])
            };
            p.personen_zusammenfuehren(behalten, &[weg]).unwrap();
            assert_eq!(ziele(p, &k), [behalten]);
            assert_eq!(ziele(p, &k_teil), [behalten]);
            let selbst: i64 = p
                .conn
                .query_row(
                    "SELECT count(*) FROM personen_verlauf v JOIN persons p \
                     ON p.id = v.person_id AND p.kennung = v.kennung",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(selbst, 0, "kein Eintrag auf sich selbst");
        }
    }

    #[test]
    fn frueher_zusammengefuehrte_fuehren_nach_dem_teilen_zu_beiden() {
        let mut b = beispiel();
        let b4 = b.b4;
        nennung(&mut b, b4, "102", "Jörg", "Webber");
        let (weber, alt) = (id(&b.projekt, "Weber"), id(&b.projekt, "Webber"));
        let k = kennung(&b.projekt, alt);
        b.projekt.personen_zusammenfuehren(weber, &[alt]).unwrap();
        let neu = b.projekt.zaehlung_anlegen("1817", None, None).unwrap();
        b.projekt.quelle_verschieben(b4.0, neu).unwrap();
        let teile = person_ids(&b.projekt, "Weber");
        assert_eq!(teile.len(), 2);
        assert_eq!(ziele(&b.projekt, &k), teile);
    }

    #[test]
    fn teilen_mit_vorhandenem_zwilling() {
        let mut b = beispiel();
        let b4 = b.b4;
        nennung(&mut b, b4, "102", "Georg", "Weber");
        let neu = b.projekt.zaehlung_anlegen("1817", None, None).unwrap();
        b.projekt
            .transaktion(|s| {
                let q = s.quelle_anlegen(&crate::NeueQuelle {
                    titel: "B VII 5".into(),
                    ..Default::default()
                })?;
                s.quelle_in_zaehlung(q, neu)?;
                nennen(s, q, neu, "102", "Georg", "Weber", "Besitzer", None)
            })
            .unwrap();
        let ids = person_ids(&b.projekt, "Weber");
        assert_eq!(ids.len(), 2);
        let k = [kennung(&b.projekt, ids[0]), kennung(&b.projekt, ids[1])];
        b.projekt.quelle_verschieben(b4.0, neu).unwrap();
        assert_eq!(person_ids(&b.projekt, "Weber"), ids);
        assert_eq!(ziele(&b.projekt, &k[0]), ids);
        assert_eq!(ziele(&b.projekt, &k[1]), [ids[1]]);
    }

    #[test]
    fn reparieren_teilt_die_kennung() {
        let (mut b, k, teile) = geteilt();
        let p = &mut b.projekt;
        p.personen_zusammenfuehren(teile[0], &teile[1..]).unwrap();
        assert_eq!(ziele(p, &k), [teile[0]]);
        assert_eq!(p.reparieren().unwrap().personen_getrennt, 1);
        let teile = person_ids(p, "Weber");
        assert_eq!(teile.len(), 2);
        assert_eq!(ziele(p, &k), teile);
    }

    #[test]
    fn einzige_nennung_berichtigt_fuehrt_zur_berichtigten_person() {
        // Schreibfehler im Namen
        let mut b = beispiel();
        let p = &mut b.projekt;
        let k = kennung(p, id(p, "Goldstein"));
        let (f, mut e) = fundstelle(p, id(p, "Goldstein"));
        e.nennungen[0].nachname = "Goldmann".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        assert_eq!(ziele(p, &k), [id(p, "Goldmann")]);
        // Hausnummer
        e = p.erfassung_von(f).unwrap().unwrap();
        e.haus = "77".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        assert_eq!(ziele(p, &k), [id(p, "Goldmann")]);
        // Nennung geht an eine andere, schon vorhandene Person: der Name passt nicht mehr
        let hofmann = kennung(p, id(p, "Hofmann"));
        let (f, mut e) = fundstelle(p, id(p, "Hofmann"));
        e.nennungen[0].vorname = "Wilhelm".into();
        e.nennungen[0].nachname = "Günther".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        match p.person_zu_kennung(&hofmann).unwrap() {
            PersonZuKennung::Eine(x) => {
                assert_eq!(x.id, id(p, "Günther"));
                assert!(!x.name_passt("Georg", "Hofmann"));
            }
            x => panic!("{x:?}"),
        }
    }

    #[test]
    fn person_mit_weiterer_nennung_behaelt_ihre_kennung() {
        let mut b = beispiel();
        let b1 = b.b1;
        nennung(&mut b, b1, "102", "Georg", "Weber");
        let p = &mut b.projekt;
        let weber = id(p, "Weber");
        let k = kennung(p, weber);
        let (f, mut e) = fundstelle(p, weber);
        e.nennungen[0].nachname = "Kunz".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        assert_eq!(ziele(p, &k), [weber]);
        assert_ne!(kennung(p, id(p, "Kunz")), k);
    }

    #[test]
    fn vater_ohne_eigene_nennung_ist_nicht_eindeutig() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let (vater, sohn) = (id(p, "Weber"), id(p, "Hofmann"));
        p.als_vater_sohn(vater, sohn).unwrap();
        let k = kennung(p, vater);
        let (f, mut e) = fundstelle(p, vater);
        e.nennungen[0].nachname = "Kunz".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        assert_eq!(id(p, "Weber"), vater, "bleibt als Vater stehen");
        assert_eq!(ziele(p, &k), [vater, id(p, "Kunz")]);
    }

    #[test]
    fn rueckgaengig_bringt_beide_kennungen_zurueck() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let (x, y) = (id(p, "Weber"), id(p, "Rein"));
        let k = [kennung(p, x), kennung(p, y)];
        let vorher = p.stand_sichern().unwrap();
        p.personen_zusammenfuehren(y, &[x]).unwrap();
        let nachher = p.stand_sichern().unwrap();
        p.stand_herstellen(&vorher).unwrap();
        assert_eq!((ziele(p, &k[0]), ziele(p, &k[1])), (vec![x], vec![y]));
        p.stand_herstellen(&nachher).unwrap();
        assert_eq!((ziele(p, &k[0]), ziele(p, &k[1])), (vec![y], vec![y]));
    }
}
