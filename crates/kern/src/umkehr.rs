//! Aufzeichnen, was ein Schritt an der Projektdatei ändert, und genau das später zurücknehmen,
//! auch wenn danach anderswo weitergearbeitet wurde.
//!
//! Aufgezeichnet wird mit vorübergehenden Triggern, Zeile für Zeile vorher und nachher. Beim
//! Zurücknehmen muss jede Stelle noch so sein, wie der Schritt sie hinterlassen hat; sonst
//! bleibt alles, wie es ist.

use std::collections::{BTreeMap, HashMap};

use rusqlite::types::Value as Wert;
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Fehler, Result, Schreiber};

/// Buchführung, die nicht zum Inhalt des Schritts gehört.
const AUSGENOMMEN: [&str; 4] = [
    "projekt_angaben",
    "durchgaenge",
    "vorschlaege",
    "ki_aenderungen",
];

type Zeile = Map<String, Value>;

/// Eine geänderte Zeile; ohne `alt` kam sie dazu, ohne `neu` fiel sie weg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Eintrag {
    tabelle: String,
    alt: Option<Zeile>,
    neu: Option<Zeile>,
}

struct Tabelle {
    spalten: Vec<String>,
    schluessel: Vec<String>,
}

fn in_anfuehrung(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Tabellen des Projekts mit Spalten, ohne die Bilder darin: Ein geladener Plan lässt sich
/// wieder entfernen, ein gelöschter käme ohne sein Bild nicht zurück (keine KI löscht Pläne).
fn tabellen(conn: &Connection) -> Result<BTreeMap<String, Tabelle>> {
    let namen: Vec<String> = conn
        .prepare(
            "SELECT name FROM main.sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut aus = BTreeMap::new();
    for name in namen {
        if AUSGENOMMEN.contains(&name.as_str()) {
            continue;
        }
        let spalten: Vec<(String, String, i64)> = conn
            .prepare("SELECT name, type, pk FROM pragma_table_info(?1)")?
            .query_map([&name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        aus.insert(
            name,
            Tabelle {
                schluessel: spalten
                    .iter()
                    .filter(|s| s.2 > 0)
                    .map(|s| s.0.clone())
                    .collect(),
                spalten: spalten
                    .into_iter()
                    .filter(|s| s.1 != "BLOB")
                    .map(|s| s.0)
                    .collect(),
            },
        );
    }
    Ok(aus)
}

fn schluessel_von(t: &Tabelle, z: &Zeile) -> String {
    let teile: Vec<&Value> = t
        .schluessel
        .iter()
        .map(|s| z.get(s).unwrap_or(&Value::Null))
        .collect();
    serde_json::to_string(&teile).unwrap_or_default()
}

fn unlesbar(e: impl std::fmt::Display) -> Fehler {
    Fehler::Ungueltig(trf!(
        "Aufzeichnung nicht lesbar: {e}",
        "Record cannot be read: {e}"
    ))
}

/// Führt `f` aus und gibt dazu, was sich dabei geändert hat.
pub(crate) fn aufzeichnen<T>(
    s: &Schreiber,
    f: impl FnOnce(&Schreiber) -> Result<T>,
) -> Result<(T, Vec<Eintrag>)> {
    let alle = tabellen(&s.tx)?;
    let mut an = String::from(
        "CREATE TEMP TABLE umkehr_log (nr INTEGER PRIMARY KEY, tabelle TEXT, alt TEXT, neu TEXT);",
    );
    let mut aus = String::new();
    for (name, t) in &alle {
        let zeile = |wo: &str| {
            let felder: Vec<String> = t
                .spalten
                .iter()
                .map(|s| format!("'{}', {wo}.{}", s.replace('\'', "''"), in_anfuehrung(s)))
                .collect();
            format!("json_object({})", felder.join(", "))
        };
        for (wann, alt, neu) in [
            ("INSERT", "NULL".to_string(), zeile("NEW")),
            ("UPDATE", zeile("OLD"), zeile("NEW")),
            ("DELETE", zeile("OLD"), "NULL".to_string()),
        ] {
            let trigger = in_anfuehrung(&format!("umkehr_{wann}_{name}"));
            an.push_str(&format!(
                "CREATE TEMP TRIGGER {trigger} AFTER {wann} ON main.{} BEGIN \
                 INSERT INTO umkehr_log (tabelle, alt, neu) VALUES ('{}', {alt}, {neu}); END;",
                in_anfuehrung(name),
                name.replace('\'', "''")
            ));
            aus.push_str(&format!("DROP TRIGGER temp.{trigger};"));
        }
    }
    aus.push_str("DROP TABLE temp.umkehr_log;");
    // Nach einem Fehler rollt die Transaktion auch Trigger und Aufzeichnung zurück
    s.tx.execute_batch(&an)?;
    let ergebnis = f(s)?;
    let roh: Vec<(String, Option<String>, Option<String>)> =
        s.tx.prepare("SELECT tabelle, alt, neu FROM temp.umkehr_log ORDER BY nr")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
    s.tx.execute_batch(&aus)?;

    let lesen = |t: Option<String>| -> Result<Option<Zeile>> {
        t.map(|t| serde_json::from_str(&t).map_err(unlesbar))
            .transpose()
    };
    // je Zeile nur Anfang und Ende
    let mut netto: BTreeMap<(String, String), (Option<Zeile>, Option<Zeile>)> = BTreeMap::new();
    for (tabelle, alt, neu) in roh {
        let Some(t) = alle.get(&tabelle) else {
            continue;
        };
        if let Some(alt) = lesen(alt)? {
            netto
                .entry((tabelle.clone(), schluessel_von(t, &alt)))
                .or_insert((Some(alt), None))
                .1 = None;
        }
        if let Some(neu) = lesen(neu)? {
            let schluessel = schluessel_von(t, &neu);
            netto.entry((tabelle, schluessel)).or_insert((None, None)).1 = Some(neu);
        }
    }
    let liste = netto
        .into_iter()
        .filter(|(_, (alt, neu))| alt != neu)
        .map(|((tabelle, _), (alt, neu))| Eintrag { tabelle, alt, neu })
        .collect();
    Ok((ergebnis, liste))
}

fn wert(v: &Value) -> Wert {
    match v {
        Value::Null => Wert::Null,
        Value::Bool(b) => Wert::Integer(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .map(Wert::Integer)
            .or(n.as_f64().map(Wert::Real))
            .unwrap_or(Wert::Null),
        Value::String(t) => Wert::Text(t.clone()),
        v => Wert::Text(v.to_string()),
    }
}

fn inzwischen_geaendert() -> Fehler {
    Fehler::Ungueltig(
        tr!(
            "Daran wurde inzwischen weitergearbeitet. Bitte erst die spätere Änderung zurücknehmen.",
            "This has been worked on since. Please undo the later change first."
        )
        .into(),
    )
}

/// Bedingung über den Schlüssel und ihre Werte.
fn wo(t: &Tabelle, z: &Zeile) -> (String, Vec<Wert>) {
    let teile: Vec<String> = t
        .schluessel
        .iter()
        .map(|s| format!("{} IS ?", in_anfuehrung(s)))
        .collect();
    let werte = t
        .schluessel
        .iter()
        .map(|s| wert(z.get(s).unwrap_or(&Value::Null)))
        .collect();
    (teile.join(" AND "), werte)
}

/// Die Zeile, wie sie heute dasteht.
fn heute(conn: &Connection, name: &str, t: &Tabelle, z: &Zeile) -> Result<Option<Zeile>> {
    let felder: Vec<String> = t
        .spalten
        .iter()
        .map(|s| format!("'{}', {}", s.replace('\'', "''"), in_anfuehrung(s)))
        .collect();
    let (wo, werte) = wo(t, z);
    let text: Option<String> = conn
        .query_row(
            &format!(
                "SELECT json_object({}) FROM {} WHERE {wo}",
                felder.join(", "),
                in_anfuehrung(name)
            ),
            params_from_iter(werte),
            |r| r.get(0),
        )
        .optional()?;
    text.map(|t| serde_json::from_str(&t).map_err(unlesbar))
        .transpose()
}

/// Stehen alle Spalten aus `soll`, die es noch gibt, heute so da?
fn passt(heute: &Zeile, soll: &Zeile) -> bool {
    soll.iter()
        .all(|(s, v)| heute.get(s).is_none_or(|h| h == v))
}

/// Nimmt die Änderungen zurück. Fremdschlüssel müssen ausgeschaltet sein, sonst nähme das
/// Entfernen einer Zeile Späteres mit; geprüft werden sie am Ende. Personen und Häuser, die der
/// Schritt angelegt hat, bleiben stehen: Das Aufräumen danach nimmt sie weg, wenn nichts mehr auf
/// sie verweist.
pub(crate) fn zuruecknehmen(s: &Schreiber, liste: &[Eintrag]) -> Result<()> {
    let conn: &Connection = &s.tx;
    let alle = tabellen(conn)?;
    let tabelle = |e: &Eintrag| alle.get(&e.tabelle).ok_or_else(inzwischen_geaendert);

    // Nummern, die seit dem Löschen neu vergeben sind: Das Zurückgeholte bekommt eine andere.
    let mut andere: HashMap<(String, i64), i64> = HashMap::new();
    let mut schon_da: Vec<usize> = Vec::new();
    for (i, e) in liste.iter().enumerate() {
        let (Some(alt), None) = (&e.alt, &e.neu) else {
            continue;
        };
        let t = tabelle(e)?;
        if e.tabelle == "houses" {
            // inzwischen wieder angelegt: dasselbe Haus
            let id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM houses WHERE zaehlung_id IS ?1 AND hausnummer IS ?2",
                    [
                        wert(alt.get("zaehlung_id").unwrap_or(&Value::Null)),
                        wert(alt.get("hausnummer").unwrap_or(&Value::Null)),
                    ],
                    |r| r.get(0),
                )
                .optional()?;
            if let (Some(id), Some(war)) = (id, alt.get("id").and_then(Value::as_i64)) {
                andere.insert((e.tabelle.clone(), war), id);
                schon_da.push(i);
                continue;
            }
        }
        let ([schluessel], Some(war)) = (
            t.schluessel.as_slice(),
            alt.get("id").and_then(Value::as_i64),
        ) else {
            continue;
        };
        if schluessel != "id" || heute(conn, &e.tabelle, t, alt)?.is_none() {
            continue;
        }
        // über allen, die es gibt, die gleich zurückkommen oder eben vergeben sind
        let hoechste: i64 = conn.query_row(
            &format!(
                "SELECT coalesce(max(id), 0) FROM {}",
                in_anfuehrung(&e.tabelle)
            ),
            [],
            |r| r.get(0),
        )?;
        let vergeben = andere
            .iter()
            .filter(|((n, _), _)| *n == e.tabelle)
            .map(|(_, neu)| *neu);
        let eigene = liste
            .iter()
            .filter(|x| x.tabelle == e.tabelle)
            .filter_map(|x| x.alt.as_ref()?.get("id")?.as_i64());
        let neu = vergeben.chain(eigene).fold(hoechste, i64::max) + 1;
        andere.insert((e.tabelle.clone(), war), neu);
    }
    // Welche Spalte welcher Tabelle auf welche Tabelle zeigt
    let mut verweise: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for name in alle.keys() {
        let v = conn
            .prepare("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")?
            .query_map([name], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        verweise.insert(name.clone(), v);
    }
    let mit_neuen_nummern = |e: &Eintrag, z: &Zeile| -> Zeile {
        let mut z = z.clone();
        let mut setzen = |spalte: &str, ziel: &str| {
            if let Some(n) = z.get(spalte).and_then(Value::as_i64)
                && let Some(neu) = andere.get(&(ziel.to_string(), n))
            {
                z.insert(spalte.into(), (*neu).into());
            }
        };
        if e.neu.is_none() {
            setzen("id", &e.tabelle);
        }
        for (spalte, ziel) in &verweise[&e.tabelle] {
            setzen(spalte, ziel);
        }
        z
    };

    // Erst weg, was dazukam, dann zurück, was geändert wurde, dann wieder her, was wegfiel
    for e in liste {
        let (None, Some(neu)) = (&e.alt, &e.neu) else {
            continue;
        };
        if ["persons", "houses"].contains(&e.tabelle.as_str()) {
            continue;
        }
        let t = tabelle(e)?;
        match heute(conn, &e.tabelle, t, neu)? {
            None => {}
            Some(h) if passt(&h, neu) => {
                let (wo, werte) = wo(t, neu);
                conn.execute(
                    &format!("DELETE FROM {} WHERE {wo}", in_anfuehrung(&e.tabelle)),
                    params_from_iter(werte),
                )?;
            }
            Some(_) => return Err(inzwischen_geaendert()),
        }
    }
    for e in liste {
        let (Some(alt), Some(neu)) = (&e.alt, &e.neu) else {
            continue;
        };
        let t = tabelle(e)?;
        let Some(h) = heute(conn, &e.tabelle, t, neu)? else {
            // Eine inzwischen gelöschte Nennung ist kein Hindernis, der Gegenstand selbst schon
            if ["citations", "sources", "persons", "haus_zuordnungen"].contains(&e.tabelle.as_str())
            {
                return Err(inzwischen_geaendert());
            }
            continue;
        };
        let geaendert = |z: &Zeile| -> Zeile {
            z.iter()
                .filter(|(s, _)| alt.get(*s) != neu.get(*s) && t.spalten.contains(s))
                .map(|(s, v)| (s.clone(), v.clone()))
                .collect()
        };
        if !passt(&h, &geaendert(neu)) {
            return Err(inzwischen_geaendert());
        }
        let zurueck = geaendert(&mit_neuen_nummern(e, alt));
        if zurueck.is_empty() {
            continue;
        }
        let setzen: Vec<String> = zurueck
            .keys()
            .map(|s| format!("{} = ?", in_anfuehrung(s)))
            .collect();
        let (wo, schluessel) = wo(t, neu);
        conn.execute(
            &format!(
                "UPDATE {} SET {} WHERE {wo}",
                in_anfuehrung(&e.tabelle),
                setzen.join(", ")
            ),
            params_from_iter(zurueck.values().map(wert).chain(schluessel)),
        )?;
    }
    for (i, e) in liste.iter().enumerate() {
        let (Some(alt), None) = (&e.alt, &e.neu) else {
            continue;
        };
        if schon_da.contains(&i) {
            continue;
        }
        let t = tabelle(e)?;
        let mut z = mit_neuen_nummern(e, alt);
        z.retain(|s, _| t.spalten.contains(s));
        // eine Verknüpfung, die es inzwischen wieder gibt
        if heute(conn, &e.tabelle, t, &z)?.is_some() {
            continue;
        }
        let spalten: Vec<String> = z.keys().map(|s| in_anfuehrung(s)).collect();
        conn.execute(
            &format!(
                "INSERT INTO {} ({}) VALUES ({})",
                in_anfuehrung(&e.tabelle),
                spalten.join(", "),
                vec!["?"; spalten.len()].join(", ")
            ),
            params_from_iter(z.values().map(wert)),
        )
        .map_err(|f| match f.sqlite_error_code() {
            Some(rusqlite::ErrorCode::ConstraintViolation) => inzwischen_geaendert(),
            _ => f.into(),
        })?;
    }
    let lose: i64 = conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
        r.get(0)
    })?;
    if lose > 0 {
        return Err(inzwischen_geaendert());
    }
    Ok(())
}
