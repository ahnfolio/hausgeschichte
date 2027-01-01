//! Was eine KI an Namen und an der Ordnung der Quellen ändert: wer es vorher entschieden hat,
//! der heutige Stand und wie die App es beschreibt.

use rusqlite::{Connection, OptionalExtension, params};

use super::{Zeile, person_id, person_text};
use crate::Result;

/// Steht unter diesen Personen ein „verschieden“, das nicht von einer KI kommt? Was ein Mensch
/// bestätigt hat, gilt als seines.
pub(super) fn verschieden_von_menschen(conn: &Connection, personen: &[i64]) -> Result<bool> {
    let liste = serde_json::to_string(personen).unwrap_or_default();
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM personen_verschieden v \
         WHERE v.a IN (SELECT value FROM json_each(?1)) \
         AND v.b IN (SELECT value FROM json_each(?1)) AND NOT EXISTS ( \
           SELECT 1 FROM ki_aenderungen k, json_each(k.umkehr) u WHERE k.status = 'offen' \
           AND json_extract(k.inhalt, '$.art') = 'verschieden' \
           AND json_extract(u.value, '$.tabelle') = 'personen_verschieden' \
           AND json_extract(u.value, '$.alt') IS NULL \
           AND json_extract(u.value, '$.neu.a') = v.a \
           AND json_extract(u.value, '$.neu.b') = v.b))",
        [liste],
        |r| r.get(0),
    )?)
}

/// Hat ein Mensch die Quelle schon einer Vorlage zugeordnet?
pub(super) fn abschrift_von_menschen(conn: &Connection, quelle: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sources s WHERE s.id = ?1 AND s.abschrift_von IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM ki_aenderungen k WHERE k.status = 'offen' \
           AND json_extract(k.inhalt, '$.art') = 'abschrift' \
           AND json_extract(k.inhalt, '$.quelle') = s.id \
           AND json_extract(k.inhalt, '$.original') = s.abschrift_von))",
        [quelle],
        |r| r.get(0),
    )?)
}

pub(super) fn stand_person(conn: &Connection, kennung: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT vorname || char(10) || nachname FROM persons WHERE kennung = ?1",
            [kennung],
            |r| r.get(0),
        )
        .optional()?)
}

/// Die Schreibungen, die es außer der neuen noch gibt, mit der Zahl der Personen.
fn formen_da(conn: &Connection, formen: &[String], neu: &str) -> Result<Vec<(String, i64)>> {
    let liste = serde_json::to_string(formen).unwrap_or_default();
    Ok(conn
        .prepare(
            "SELECT nachname, count(*) FROM persons \
             WHERE nachname IN (SELECT value FROM json_each(?1)) AND nachname != ?2 \
             GROUP BY nachname ORDER BY nachname",
        )?
        .query_map(params![liste, neu.trim()], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Ohne die Zahl: Eine weitere Person gleichen Namens macht den Vorschlag nicht hinfällig.
pub(super) fn stand_formen(
    conn: &Connection,
    formen: &[String],
    neu: &str,
) -> Result<Option<String>> {
    let da: Vec<String> = formen_da(conn, formen, neu)?
        .into_iter()
        .map(|f| f.0)
        .collect();
    Ok(Some(da.join("\n")).filter(|t| !t.is_empty()))
}

/// Nur die Zeilen, in denen sich etwas ändert.
fn anders(zeilen: Vec<(&str, String, String)>) -> Vec<Zeile> {
    zeilen
        .into_iter()
        .map(|(f, a, b)| (f.to_owned(), a.trim().to_owned(), b.trim().to_owned()))
        .filter(|(_, a, b)| a != b)
        .collect()
}

pub(super) fn umbenennen_beschreiben(
    conn: &Connection,
    kennung: &str,
    vorname: &str,
    nachname: &str,
) -> Result<(String, Vec<Zeile>)> {
    let Some(id) = person_id(conn, kennung)? else {
        let weg = tr!(
            "Person umbenennen: gibt es nicht mehr",
            "Rename person: no longer exists"
        );
        return Ok((weg.into(), Vec::new()));
    };
    let (vor, nach): (String, String) = conn.query_row(
        "SELECT vorname, nachname FROM persons WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok((
        trf!(
            "Person umbenennen: {}",
            "Rename person: {}",
            person_text(conn, id)?
        ),
        anders(vec![
            (tr!("Vorname", "First name"), vor, vorname.into()),
            (tr!("Nachname", "Last name"), nach, nachname.into()),
        ]),
    ))
}

pub(super) fn familienname_beschreiben(
    conn: &Connection,
    formen: &[String],
    neu: &str,
) -> Result<(String, Vec<Zeile>)> {
    let zeilen = formen_da(conn, formen, neu)?
        .into_iter()
        .map(|(form, n)| {
            let zahl = match n {
                1 => trf!("{form} (1 Person)", "{form} (1 person)"),
                _ => trf!("{form} ({n} Personen)", "{form} ({n} persons)"),
            };
            (
                tr!("Nachname", "Last name").to_owned(),
                zahl,
                neu.trim().to_owned(),
            )
        })
        .collect();
    Ok((
        trf!(
            "Familiennamen gleich schreiben: {}",
            "Spell last name the same way: {}",
            neu.trim()
        ),
        zeilen,
    ))
}

fn quelle_text(conn: &Connection, id: Option<i64>) -> Result<String> {
    let Some(id) = id else {
        return Ok(String::new());
    };
    Ok(conn
        .query_row("SELECT titel FROM sources WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or_else(|| tr!("gelöschte Quelle", "deleted source").into()))
}

pub(super) fn abschrift_beschreiben(
    conn: &Connection,
    quelle: i64,
    original: Option<i64>,
) -> Result<(String, Vec<Zeile>)> {
    let bisher: Option<i64> = conn
        .query_row(
            "SELECT abschrift_von FROM sources WHERE id = ?1",
            [quelle],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let mut zeilen = anders(vec![(
        tr!("Abschrift von", "Copy of"),
        quelle_text(conn, bisher)?,
        quelle_text(conn, original)?,
    )]);
    if original.is_some() {
        zeilen.push((
            tr!("Personen", "Persons").into(),
            String::new(),
            tr!(
                "Gleiche Namen im selben Haus werden zusammengeführt",
                "Same names in the same house are merged"
            )
            .into(),
        ));
    }
    Ok((
        trf!(
            "Abschrift: {}",
            "Copy: {}",
            quelle_text(conn, Some(quelle))?
        ),
        zeilen,
    ))
}

pub(super) fn zaehlung_beschreiben(
    conn: &Connection,
    quelle: i64,
    zaehlung: i64,
) -> Result<(String, Vec<Zeile>)> {
    let name = |sql: &str, id: i64| -> Result<String> {
        Ok(conn
            .query_row(sql, [id], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| tr!("gelöschte Zählung", "deleted numbering").into()))
    };
    let bisher = name(
        "SELECT z.name FROM zaehlungen z JOIN sources s ON s.zaehlung_id = z.id WHERE s.id = ?1",
        quelle,
    )?;
    let neu = name("SELECT name FROM zaehlungen WHERE id = ?1", zaehlung)?;
    Ok((
        trf!(
            "Andere Zählung: {}",
            "Different numbering: {}",
            quelle_text(conn, Some(quelle))?
        ),
        anders(vec![(tr!("Zählung", "Numbering"), bisher, neu)]),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{geaendert, inhalt};
    use crate::ansicht::tests::beispiel;
    use crate::ueber_haeuser::tests::{fall, person_ids};
    use crate::{KiErgebnis, Projekt, VorschlagInhalt};

    fn kennung(p: &Projekt, id: i64) -> String {
        p.kennung_der_person(id).unwrap().unwrap()
    }

    fn quelle(p: &Projekt, signatur: &str) -> i64 {
        p.quellen_info()
            .unwrap()
            .into_iter()
            .find(|q| q.signatur.as_deref() == Some(signatur))
            .unwrap()
            .id
    }

    fn vorgeschlagen(e: KiErgebnis) -> bool {
        matches!(e, KiErgebnis::Vorgeschlagen(_))
    }

    #[test]
    fn namen_gelten_gleich_und_gehen_spurlos_zurueck() {
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "Namen").unwrap();
        let goldstein = person_ids(p, "Goldstein")[0];
        p.conn
            .execute("UPDATE events SET name_original = NULL", [])
            .unwrap();
        let alle = [
            VorschlagInhalt::PersonUmbenennen {
                person: kennung(p, goldstein),
                vorname: "Goldstein".into(),
                nachname: "Michel".into(),
            },
            VorschlagInhalt::Familienname {
                formen: vec!["Graus".into(), "Kraus".into()],
                neu: " Kraus ".into(),
            },
        ];
        let vorher = inhalt(p);
        for v in &alle {
            let id = geaendert(p.ki_aendern(d, v, "steht da").unwrap());
            let original: i64 = p
                .conn
                .query_row(
                    "SELECT count(*) FROM events WHERE name_original IN ('Michel Goldstein', 'Hans Graus')",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(original, 1, "die Schreibung der Quelle bleibt");
            p.ki_aenderung_verwerfen(d, id).unwrap();
            assert_eq!(inhalt(p), vorher, "{v:?}");
        }
        geaendert(p.ki_aendern(d, &alle[1], "gleich").unwrap());
        let a = &p.ki_aenderungen().unwrap()[0];
        assert_eq!(a.titel, "Familiennamen gleich schreiben: Kraus");
        assert_eq!(a.zeilen.len(), 1);
        assert_eq!(a.zeilen[0].1, "Graus (3 Personen)");
        assert_eq!(person_ids(p, "Kraus").len(), 5, "niemand zusammengeführt");
        // noch einmal gibt es nichts mehr zu tun; leer geht nie
        assert!(p.ki_aendern(d, &alle[1], "gleich").is_err());
        let leer = VorschlagInhalt::Familienname {
            formen: vec!["Kraus".into()],
            neu: " ".into(),
        };
        assert!(p.ki_aendern(d, &leer, "x").is_err());
    }

    #[test]
    fn verschieden_hebt_die_ki_nur_bei_sich_selbst_auf() {
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "x").unwrap();
        let namen = |p: &Projekt, n: &str| -> Vec<String> {
            person_ids(p, n).iter().map(|i| kennung(p, *i)).collect()
        };
        // hat ein Mensch markiert
        let kraus = VorschlagInhalt::VerschiedenAufheben {
            personen: namen(p, "Kraus"),
        };
        assert!(vorgeschlagen(p.ki_aendern(d, &kraus, "doch").unwrap()));
        // hat die KI selbst markiert, in einem früheren Durchgang
        let weber = namen(p, "Weber");
        let auf = VorschlagInhalt::VerschiedenAufheben {
            personen: weber.clone(),
        };
        assert!(p.ki_aendern(d, &auf, "x").is_err(), "nichts aufzuheben");
        let v = VorschlagInhalt::Verschieden { personen: weber };
        geaendert(p.ki_aendern(d, &v, "zu weit").unwrap());
        let e = p.durchgang_beginnen("KI", "y").unwrap();
        geaendert(p.ki_aendern(e, &auf, "doch möglich").unwrap());
        // bestätigt ein Mensch die Markierung, ist sie seine
        let haas = namen(p, "Haas");
        let v = VorschlagInhalt::Verschieden {
            personen: haas.clone(),
        };
        let id = geaendert(p.ki_aendern(e, &v, "zwei").unwrap());
        p.ki_aenderung_geprueft(id).unwrap();
        let auf = VorschlagInhalt::VerschiedenAufheben { personen: haas };
        assert!(vorgeschlagen(p.ki_aendern(e, &auf, "doch").unwrap()));
    }

    #[test]
    fn abschrift_und_zaehlung() {
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "Quellen").unwrap();
        let (b4, b5) = (quelle(p, "B VII 4"), quelle(p, "B VII 5"));
        let vorher = inhalt(p);
        let v = VorschlagInhalt::Abschrift {
            quelle: b5,
            original: Some(b4),
        };
        let id = geaendert(p.ki_aendern(d, &v, "Titelblatt").unwrap());
        let a = &p.ki_aenderungen().unwrap()[0];
        assert!(a.titel.starts_with("Abschrift: "), "{}", a.titel);
        assert_eq!(a.zeilen.len(), 2);
        let auf = VorschlagInhalt::Abschrift {
            quelle: b5,
            original: None,
        };
        let zurueck = geaendert(p.ki_aendern(d, &auf, "doch nicht").unwrap());
        p.ki_aenderung_verwerfen(d, zurueck).unwrap();
        p.ki_aenderung_verwerfen(d, id).unwrap();
        assert_eq!(inhalt(p), vorher);
        p.abschrift_setzen(b5, Some(b4)).unwrap();
        assert!(vorgeschlagen(p.ki_aendern(d, &auf, "doch nicht").unwrap()));

        // eine Quelle, die ein Mensch eingetragen hat
        let z = p.zaehlungen().unwrap()[0].id;
        let v = VorschlagInhalt::QuelleZaehlung {
            quelle: b4,
            zaehlung: z,
        };
        assert!(vorgeschlagen(p.ki_aendern(d, &v, "alte Nummern").unwrap()));
        let l = p.vorschlaege().unwrap();
        let l = l.iter().find(|v| v.titel.starts_with("Andere Zählung"));
        assert_eq!(l.unwrap().zeilen[0].0, "Zählung");
        let id = l.unwrap().id;
        p.vorschlag_annehmen(id).unwrap();
        let q = p.quellen_info().unwrap();
        assert_eq!(q.iter().find(|q| q.id == b4).unwrap().zaehlung_id, z);
    }

    #[test]
    fn die_ki_verwirft_ihren_durchgang_ohne_etwas_zu_sperren() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let vorher = inhalt(p);
        let v = VorschlagInhalt::Familienname {
            formen: vec!["Weber".into()],
            neu: "Weeber".into(),
        };
        for _ in 0..2 {
            let d = p.durchgang_beginnen("KI", "Namen").unwrap();
            geaendert(p.ki_aendern(d, &v, "steht da").unwrap());
            let z = p.durchgang_verwerfen(d).unwrap();
            assert_eq!((z.aenderungen, z.aenderungen_geblieben), (1, 0));
            assert_eq!(inhalt(p), vorher);
            assert!(p.durchgang_verwerfen(d).is_err(), "nur einmal");
        }
    }
}
