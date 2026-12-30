//! Eigene Eintragsarten (ab Format 2): Gebäude mit Werten und Angaben, die nur dort stehen.

use std::collections::HashMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::abgleich::{Felder, als_text, aus_text, datum_lesbar, dazu, ist_tag};
use super::datei::{ArtFeld, Eintrag, Inhalt, Listenzeile, Wert};
use crate::gebaeude::wert_lesen;
use crate::{FundstelleId, NeuesGebaeude, Result, Schreiber};

/// Felder eines Gebäudes, die es auch hier gibt und die jemand hier geändert haben kann.
pub(super) const FELDER_ZEILE: [&str; 3] = ["gebaeude", "wert", "datum"];

/// Bezeichnung, solange der Name des Gebäudes im Lesepult nicht (mehr) gelesen ist.
const OHNE_NAMEN: &str = "Gebäude";

/// Eine Angabe, die nur das Lesepult kennt: „Dachdeckung“, „Ziegel“.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EigeneAngabe {
    pub name: String,
    pub wert: String,
}

/// Ein Gebäude eines Eintrags.
pub(super) struct Zeile {
    pub kennung: String,
    pub felder: Felder,
}

impl Zeile {
    /// Weder Name noch Wert gelesen.
    pub fn ist_leer(&self) -> bool {
        !self.felder.contains_key("gebaeude") && !self.felder.contains_key("wert")
    }
}

/// Ein bekanntes Gebäude aus dem Lesepult.
pub(super) struct BekannteZeile {
    pub kennung: String,
    pub gebaeude: Option<i64>,
    pub entfallen: bool,
    pub stand: Felder,
}

fn felder_der_art<'a>(i: &'a Inhalt, art: &str) -> &'a [ArtFeld] {
    i.arten
        .iter()
        .find(|a| a.art == art)
        .map_or(&[], |a| a.felder.as_slice())
}

/// Wie die Art im Lesepult heißt; ohne eigene Arten steht der Name schon da.
pub(super) fn art_name<'a>(i: &'a Inhalt, art: &'a str) -> &'a str {
    i.arten
        .iter()
        .find(|a| a.art == art)
        .map_or(art, |a| a.name.as_str())
}

pub(super) fn feld_name<'a>(i: &'a Inhalt, art: &str, feld: &str) -> Option<&'a str> {
    felder_der_art(i, art)
        .iter()
        .find(|f| f.feld == feld)
        .map(|f| f.name.as_str())
}

pub(super) fn text(w: &Wert) -> Option<&str> {
    w.wert.as_deref().map(str::trim).filter(|w| !w.is_empty())
}

/// Die Felder an einer Stelle (`eintrag`, `person`, Liste) mit dieser Bedeutung.
pub(super) fn mit_bedeutung<'a>(
    i: &'a Inhalt,
    art: &str,
    wo: &'a str,
    bedeutet: &'a str,
) -> impl Iterator<Item = &'a ArtFeld> {
    felder_der_art(i, art)
        .iter()
        .filter(move |f| f.wo == wo && f.bedeutet.as_deref() == Some(bedeutet))
}

/// Das eigene Datum einer Person oder eines Gebäudes: gelesen, sonst wie es dasteht.
pub(super) fn datum<'a>(
    i: &'a Inhalt,
    art: &str,
    wo: &'a str,
    werte: &'a [Wert],
) -> Option<&'a str> {
    let feld = mit_bedeutung(i, art, wo, "datum").next()?;
    let w = werte.iter().find(|w| w.feld == feld.feld)?;
    w.datum.as_deref().or_else(|| text(w))
}

/// Stehen an dieser Stelle Gebäude?
fn hat_gebaeude(i: &Inhalt, art: &str, wo: &str) -> bool {
    wo != "person" && mit_bedeutung(i, art, wo, "gebaeude").next().is_some()
}

/// Was schon in Gebäude, Wert oder Datum steht und deshalb nicht noch einmal als eigene Angabe.
fn untergebracht(i: &Inhalt, art: &str, wo: &str, feld: &str) -> bool {
    let erstes = |b| {
        mit_bedeutung(i, art, wo, b)
            .next()
            .is_some_and(|f| f.feld == feld)
    };
    if wo == "person" {
        return erstes("datum");
    }
    hat_gebaeude(i, art, wo)
        && (erstes("gebaeude")
            || erstes("datum")
            || mit_bedeutung(i, art, wo, "wert").any(|f| f.feld == feld))
}

/// Die Gebäude eines Eintrags. Mehrere Werte in einer Zeile sind Schätzungen desselben Gebäudes:
/// Die erste behält die Kennung der Zeile, jede weitere hat dahinter „/“ und ihr Feld.
pub(super) fn aus_eintrag(i: &Inhalt, e: &Eintrag) -> Vec<Zeile> {
    let mut aus = Vec::new();
    let mut dazu_zeile = |wo: &str, kennung: &str, werte: &[Wert]| {
        let wert_von = |f: &ArtFeld| werte.iter().find(|w| w.feld == f.feld).and_then(text);
        let Some(name) = mit_bedeutung(i, &e.art, wo, "gebaeude").next() else {
            return;
        };
        let wann = datum(i, &e.art, wo, werte).or(e.datum.as_deref());
        let zeile = |kennung: String, wert: Option<&str>| {
            let mut felder = Felder::new();
            dazu(&mut felder, "gebaeude", wert_von(name));
            dazu(&mut felder, "wert", wert);
            dazu(&mut felder, "datum", wann);
            Zeile { kennung, felder }
        };
        let mut wertfelder = mit_bedeutung(i, &e.art, wo, "wert");
        aus.push(zeile(kennung.into(), wertfelder.next().and_then(wert_von)));
        for f in wertfelder {
            if let Some(w) = wert_von(f) {
                aus.push(zeile(format!("{kennung}/{}", f.feld), Some(w)));
            }
        }
    };
    if hat_gebaeude(i, &e.art, "eintrag") {
        dazu_zeile("eintrag", &e.kennung, &e.werte);
    }
    for z in &e.listen {
        dazu_zeile(&z.liste, &z.kennung, &z.werte);
    }
    aus
}

/// Nennt die Eintragsart Besitzer oder Gebäude, ist sie also eine Häuserliste und kein Kirchenbuch?
fn ist_haeuserliste(i: &Inhalt, art: &str) -> bool {
    let gebaeude = felder_der_art(i, art)
        .iter()
        .any(|f| f.wo != "person" && f.bedeutet.as_deref() == Some("gebaeude"));
    gebaeude
        || i.eintraege
            .iter()
            .filter(|e| e.art == art)
            .any(|e| e.personen.iter().any(|n| n.ist_besitzer()))
}

/// Zählt der Eintrag in Besitzerfolge, Wertgeschichte und Export mit? Ein nur vermutetes Haus
/// belegt nichts. Ein Eintrag ohne Namen („x“) belegt in einer Häuserliste, dass es das Haus gab.
pub(super) fn zaehlt(i: &Inhalt, e: &Eintrag) -> bool {
    let vermutet = e.haus.as_ref().is_some_and(|h| h.vermutet);
    let besitzer = || e.personen.iter().any(|n| n.ist_besitzer());
    let nur_haus = || e.haus.is_some() && e.personen.is_empty() && ist_haeuserliste(i, &e.art);
    !vermutet && (besitzer() || aus_eintrag(i, e).iter().any(|z| !z.ist_leer()) || nur_haus())
}

fn eigene(i: &Inhalt, art: &str, wo: &str, werte: &[Wert]) -> Vec<EigeneAngabe> {
    werte
        .iter()
        .filter(|w| !untergebracht(i, art, wo, &w.feld))
        .filter_map(|w| {
            Some(EigeneAngabe {
                name: feld_name(i, art, &w.feld).unwrap_or(&w.feld).into(),
                wert: text(w)?.into(),
            })
        })
        .collect()
}

fn als_json(liste: &[EigeneAngabe]) -> Option<String> {
    (!liste.is_empty()).then(|| serde_json::to_string(liste).unwrap_or_default())
}

pub(super) fn eigene_angaben(i: &Inhalt, art: &str, wo: &str, werte: &[Wert]) -> Option<String> {
    als_json(&eigene(i, art, wo, werte))
}

/// Eigene Angaben des Eintrags und seiner Listen. Bei einem Gebäude steht es dahinter
/// („Dachdeckung, Wohnhaus“), aus anderen Listen wird je Zeile eine Angabe.
pub(super) fn eigene_angaben_des_eintrags(i: &Inhalt, e: &Eintrag) -> Option<String> {
    let mut aus = eigene(i, &e.art, "eintrag", &e.werte);
    for z in &e.listen {
        let angaben = eigene(i, &e.art, &z.liste, &z.werte);
        if hat_gebaeude(i, &e.art, &z.liste) {
            let gebaeude = mit_bedeutung(i, &e.art, &z.liste, "gebaeude")
                .next()
                .and_then(|f| z.werte.iter().find(|w| w.feld == f.feld))
                .and_then(text)
                .unwrap_or(OHNE_NAMEN);
            aus.extend(angaben.into_iter().map(|a| EigeneAngabe {
                name: format!("{}, {gebaeude}", a.name),
                ..a
            }));
        } else if let [a] = angaben.as_slice() {
            aus.push(a.clone());
        } else if !angaben.is_empty() {
            let teile: Vec<String> = angaben
                .iter()
                .map(|a| format!("{}: {}", a.name, a.wert))
                .collect();
            aus.push(EigeneAngabe {
                name: listen_name(i, &e.art, z).into(),
                wert: teile.join(", "),
            });
        }
    }
    als_json(&aus)
}

fn listen_name<'a>(i: &'a Inhalt, art: &str, z: &'a Listenzeile) -> &'a str {
    i.arten
        .iter()
        .find(|a| a.art == art)
        .and_then(|a| a.listen.iter().find(|l| l.liste == z.liste))
        .map_or(&z.liste, |l| &l.name)
}

/// Eigene Angaben, wie sie im `stand` unter `werte` stehen.
pub(crate) fn angaben_aus(text: Option<String>) -> Vec<EigeneAngabe> {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Bekannte Gebäude eines Lesepult-Projekts je Eintrag.
pub(super) fn bekannte(
    s: &Connection,
    herkunft: &str,
) -> Result<HashMap<String, Vec<BekannteZeile>>> {
    let mut aus: HashMap<String, Vec<BekannteZeile>> = HashMap::new();
    let mut stmt = s.prepare(
        "SELECT z.eintrag, z.kennung, z.building_id, z.entfallen, z.stand FROM lesepult_zeilen z \
         JOIN lesepult_eintraege e ON e.kennung = z.eintrag WHERE e.herkunft = ?1 ORDER BY z.rowid",
    )?;
    let mut zeilen = stmt.query([herkunft])?;
    while let Some(z) = zeilen.next()? {
        aus.entry(z.get(0)?).or_default().push(BekannteZeile {
            kennung: z.get(1)?,
            gebaeude: z.get(2)?,
            entfallen: z.get(3)?,
            stand: aus_text(&z.get::<_, String>(4)?),
        });
    }
    Ok(aus)
}

/// Reichstaler sind keine Gulden; sonst wird gelesen wie beim Eintragen von Hand.
fn gulden(wert: Option<&str>) -> Option<i64> {
    wert.filter(|w| !w.to_lowercase().contains("rthl"))
        .and_then(wert_lesen)
}

/// Legt das Gebäude an, wenn schon etwas davon gelesen ist. Das Haus kommt mit
/// [`super::haeuser_der_nennungen`].
pub(super) fn eintragen(s: &Schreiber, eintrag: &str, fundstelle: i64, z: &Zeile) -> Result<()> {
    if z.ist_leer() {
        return Ok(());
    }
    let f = |feld: &str| z.felder.get(feld).map(String::as_str);
    let id = s.gebaeude_anlegen(&NeuesGebaeude {
        fundstelle: FundstelleId(fundstelle),
        haus: None,
        bezeichnung: f("gebaeude").unwrap_or(OHNE_NAMEN).into(),
        wert_fl: gulden(f("wert")),
        wert_text: f("wert").map(str::to_string),
        datum_text: f("datum").map(datum_lesbar),
        datum: f("datum").filter(|d| ist_tag(d)).map(str::to_string),
    })?;
    s.tx.execute(
        "INSERT INTO lesepult_zeilen (kennung, eintrag, building_id, stand) VALUES (?1, ?2, ?3, ?4)",
        params![z.kennung, eintrag, id, als_text(&z.felder)],
    )?;
    Ok(())
}

/// Was heute am Gebäude steht.
pub(super) fn hier(s: &Connection, gebaeude: i64, alt: &Felder) -> Result<Felder> {
    let mut f = Felder::new();
    s.query_row(
        "SELECT bezeichnung, coalesce(wert_text, CAST(wert_fl AS TEXT)), datum_text \
         FROM buildings WHERE id = ?1",
        [gebaeude],
        |z| {
            let name: String = z.get(0)?;
            if name != OHNE_NAMEN || alt.contains_key("gebaeude") {
                dazu(&mut f, "gebaeude", Some(&name));
            }
            dazu(&mut f, "wert", z.get::<_, Option<String>>(1)?.as_deref());
            let datum: Option<String> = z.get(2)?;
            let bisher = alt.get("datum").map(String::as_str);
            let gleich = datum == bisher.map(datum_lesbar);
            dazu(
                &mut f,
                "datum",
                if gleich { bisher } else { datum.as_deref() },
            );
            Ok(())
        },
    )?;
    Ok(f)
}

pub(super) fn feld_schreiben(
    s: &Schreiber,
    gebaeude: i64,
    feld: &str,
    wert: Option<&str>,
) -> Result<()> {
    match feld {
        "gebaeude" => {
            s.tx.execute(
                "UPDATE buildings SET bezeichnung = ?1 WHERE id = ?2",
                params![wert.unwrap_or(OHNE_NAMEN), gebaeude],
            )?;
        }
        "wert" => {
            s.tx.execute(
                "UPDATE buildings SET wert_fl = ?1, wert_text = ?2 WHERE id = ?3",
                params![gulden(wert), wert, gebaeude],
            )?;
        }
        "datum" => {
            s.tx.execute(
                "UPDATE buildings SET datum_text = ?1, datum = ?2 WHERE id = ?3",
                params![
                    wert.map(datum_lesbar),
                    wert.filter(|w| ist_tag(w)),
                    gebaeude
                ],
            )?;
        }
        _ => {}
    }
    Ok(())
}
