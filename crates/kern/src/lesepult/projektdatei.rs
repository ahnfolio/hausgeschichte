//! Eine Quelle von hier als Projektdatei für das Lesepult (`.lesepult`, Aufbau 1), ohne Fotos:
//! der Wortlaut als Zeilen, je Fundstelle ein Eintrag der Art „Brandkataster“ und die Kennungen,
//! an denen jede Angabe wiederzufinden ist, wenn sie zurückkommt.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::abgleich::{Felder, datum_lesbar};
use super::ausleihe::{gebaeude_hier, nennung_hier};
use crate::datum::{iso_aus, jahr_aus};
use crate::schreiben::Schreiber;
use crate::{Folge, Result};

/// So viele Fundstellen stehen auf einer Seite im Lesepult.
const JE_SEITE: usize = 40;

/// Schlüssel der Art und der Liste, wie in der Vorlage „Brandkataster“ des Lesepults.
const ART: &str = "Brandkataster";
const LISTE: &str = "l-gebaeude";
const BESITZER: &str = "Besitzer";

/// Im `stand`: Das Datum steht am Eintrag, nicht an der Person oder am Gebäude selbst.
pub(super) const DATUM_AM_EINTRAG: &str = "datum_am_eintrag";

/// Eine Person oder ein Gebäude.
pub(super) struct Teil {
    pub kennung: String,
    /// Ereignis oder Gebäude hier.
    pub id: i64,
    pub felder: Felder,
}

impl Teil {
    /// `id` in der Seitendatei.
    fn dort(&self, art: char) -> String {
        format!("{art}-{}", &self.kennung[..8])
    }
}

pub(super) struct Stelle {
    pub kennung: String,
    angabe: String,
    haus: Option<String>,
    /// Das häufigste Datum der Personen und Gebäude.
    datum: Option<String>,
    zeilen: Vec<String>,
    pub personen: Vec<Teil>,
    pub gebaeude: Vec<Teil>,
}

pub(super) fn neue_kennung(s: &Schreiber) -> Result<String> {
    Ok(s.tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

/// Das Datum einer Nennung, wie es in der Quelle steht. Ist hier inzwischen ein anderes Jahr
/// eingetragen, gilt das.
pub(super) fn datum_der_nennung(
    jahr: Option<i32>,
    text: Option<String>,
    iso: Option<String>,
) -> Option<String> {
    match text.or_else(|| iso.clone()) {
        Some(t) if jahr.is_none() || jahr == jahr_aus(&t, iso.as_deref()) => Some(t),
        _ => jahr.map(|j| j.to_string()),
    }
}

/// „1. März 1808“ → „1808-03-01“, wenn dabei nichts verloren geht. „1. Merz 1808“ bleibt.
pub(super) fn datum_einheitlich(t: String) -> String {
    match iso_aus(&t, None) {
        Some(iso) if datum_lesbar(&iso) == t => iso,
        _ => t,
    }
}

/// `JJJJ[-MM[-TT]]`: Nur so versteht das Lesepult das Datum eines Eintrags.
fn ist_datum(t: &str) -> bool {
    static DATUM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\d{4}(-\d\d(-\d\d)?)?$").unwrap());
    DATUM.is_match(t)
}

/// Die Fundstellen einer Quelle; ohne Unbestätigtes einer KI und ohne das, was selbst aus dem
/// Lesepult kommt.
pub(super) fn stellen(s: &Schreiber, quelle: i64) -> Result<Vec<Stelle>> {
    type Kopf = (i64, String, Option<String>, Option<String>);
    let koepfe: Vec<Kopf> =
        s.tx.prepare(
            "SELECT c.id, c.angabe, h.hausnummer, c.originaltext FROM citations c \
             LEFT JOIN houses h ON h.id = c.haus_id WHERE c.source_id = ?1 \
             AND (c.durchgang_id IS NULL OR c.status = 'ok') \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen) ORDER BY c.zeilen_von, c.id",
        )?
        .query_map([quelle], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut personen = s.tx.prepare(
        "SELECT ec.event_id FROM event_citations ec JOIN events e ON e.id = ec.event_id \
         WHERE ec.citation_id = ?1 ORDER BY e.reihenfolge, e.id",
    )?;
    let mut gebaeude =
        s.tx.prepare("SELECT id FROM buildings WHERE citation_id = ?1 ORDER BY id")?;
    let mut aus = Vec::new();
    for (id, angabe, haus, text) in koepfe {
        let teile = |ids: Vec<i64>, lesen: &dyn Fn(i64) -> Result<Felder>| -> Result<Vec<Teil>> {
            ids.into_iter()
                .map(|id| {
                    Ok(Teil {
                        kennung: neue_kennung(s)?,
                        id,
                        felder: lesen(id)?,
                    })
                })
                .collect()
        };
        let ids = |stmt: &mut rusqlite::Statement| -> Result<Vec<i64>> {
            Ok(stmt
                .query_map([id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?)
        };
        let leer = Felder::new();
        let mut st = Stelle {
            kennung: neue_kennung(s)?,
            angabe,
            haus,
            datum: None,
            zeilen: zeilen_aus(text.as_deref().unwrap_or_default()),
            personen: teile(ids(&mut personen)?, &|id| nennung_hier(&s.tx, id, &leer))?,
            gebaeude: teile(ids(&mut gebaeude)?, &|id| gebaeude_hier(&s.tx, id, &leer))?,
        };
        if st.personen.is_empty() && st.gebaeude.is_empty() && st.zeilen.is_empty() {
            continue;
        }
        if st.zeilen.is_empty() {
            // ohne Wortlaut wenigstens, worum es geht
            st.zeilen = (st.personen.iter().map(in_worten))
                .chain(st.gebaeude.iter().map(in_worten))
                .filter(|z| !z.is_empty())
                .collect();
        }
        st.datum_an_den_eintrag();
        aus.push(st);
    }
    Ok(aus)
}

fn zeilen_aus(text: &str) -> Vec<String> {
    text.lines()
        .map(|z| z.trim_end().to_string())
        .filter(|z| !z.is_empty())
        .collect()
}

/// „Georg Weber, Fischer“ oder „Scheune, 50 fl.“
fn in_worten(t: &Teil) -> String {
    let f = |feld: &str| t.felder.get(feld).map(String::as_str);
    let name: Vec<&str> = [f("vorname"), f("nachname")]
        .into_iter()
        .flatten()
        .collect();
    let name = (!name.is_empty()).then(|| name.join(" "));
    let teile: Vec<&str> = [name.as_deref(), f("gebaeude"), f("beruf"), f("wert")]
        .into_iter()
        .flatten()
        .collect();
    teile.join(", ")
}

impl Stelle {
    /// Was die meisten gemeinsam haben, steht am Eintrag; alle anderen behalten ihr eigenes.
    fn datum_an_den_eintrag(&mut self) {
        let mut zahl: Vec<(String, usize)> = Vec::new();
        for d in (self.personen.iter().chain(&self.gebaeude))
            .filter_map(|t| t.felder.get("datum"))
            .filter(|d| ist_datum(d))
        {
            match zahl.iter_mut().find(|z| z.0 == *d) {
                Some(z) => z.1 += 1,
                None => zahl.push((d.clone(), 1)),
            }
        }
        // bei Gleichstand das früheste
        zahl.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.datum = zahl.into_iter().next().map(|z| z.0);
        for t in self.personen.iter_mut().chain(&mut self.gebaeude) {
            if self.datum.is_some() && t.felder.get("datum") == self.datum.as_ref() {
                t.felder.insert(DATUM_AM_EINTRAG.into(), "ja".into());
            }
        }
    }

    fn eintrag(&self) -> String {
        format!("e-{}", &self.kennung[..8])
    }
}

/// Steht in der Zeile ein Zeichen, das im Lesepult „wie darüber“ heißt? Hier ist es schon
/// aufgelöst; mit dem Eintrag verknüpft, fragte das Lesepult bei jedem Namen noch einmal danach.
fn wiederholt(zeile: &str) -> bool {
    static WORT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)〃|\b(?:dto|ditto|dito|detto|ders)\b").unwrap());
    static ZEICHEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^[-–—]?(?:[〃"„“”‟″«»]|,,|''|‚‚|‘‘|’’|´´|``)+[-–—]?[.,]?$"#).unwrap()
    });
    WORT.is_match(zeile) || zeile.split_whitespace().any(|w| ZEICHEN.is_match(w))
}

/// Ein Ordnername, der auf allen Rechnern geht.
fn ordnername(titel: &str) -> String {
    let t: String = titel
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(60)
        .collect();
    let t = t
        .trim_matches(|c: char| c == '.' || c == '~' || c == '_' || c.is_whitespace())
        .to_string();
    if t.is_empty() { "Quelle".into() } else { t }
}

/// Die Eintragsart: die Vorlage „Brandkataster“ des Lesepults, dazu ein eigenes Datum an Person und
/// Gebäude und alle Rollen der Quelle. Ein Feld für die Hausnummer fehlt mit Absicht: Das Haus
/// bleibt hier, und was jemand dort einträgt, käme nicht zurück.
fn arten(name: &str, stellen: &[Stelle]) -> Value {
    let mut rollen = vec![BESITZER];
    for r in (stellen.iter().flat_map(|s| &s.personen)).filter_map(|p| p.felder.get("rolle")) {
        if !rollen.contains(&r.as_str()) {
            rollen.push(r);
        }
    }
    let rollen: Vec<Value> = rollen
        .into_iter()
        .map(|r| {
            let mut o = json!({ "schluessel": r, "name": r, "wohnt": "offen" });
            if r == BESITZER {
                o["bedeutet"] = json!("besitzer");
            }
            o
        })
        .collect();
    let feld = |schluessel, name, form, wo, bedeutet| {
        json!({ "schluessel": schluessel, "name": name, "form": form, "wo": wo,
                "bedeutet": bedeutet })
    };
    json!({ "schema": 1, "arten": [{
        "schluessel": ART, "name": name, "aufbereiten": "immer", "rollen": rollen,
        "felder": [
            feld("datum", "Jahr", "datum", "eintrag", "datum"),
            feld("beruf", "Beruf", "text", "person", "beruf"),
            feld("stand", "Zusatz", "text", "person", "zusatz"),
            feld("f-datum", "Abweichendes Datum", "datum", "person", "datum"),
            feld("f-gebaeude", "Gebäude", "text", LISTE, "gebaeude"),
            feld("f-anschlag", "Anschlag", "betrag", LISTE, "wert"),
            feld("f-gebaeude-datum", "Abweichendes Datum", "datum", LISTE, "datum"),
        ],
        "listen": [{ "schluessel": LISTE, "name": "Gebäude" }],
    }]})
}

/// Eigene Angaben (`werte`) aus den Feldern hier.
fn werte(t: &Teil, felder: &[(&str, &str)]) -> Map<String, Value> {
    felder
        .iter()
        .filter(|(feld, _)| *feld != "datum" || !t.felder.contains_key(DATUM_AM_EINTRAG))
        .filter_map(|(feld, dort)| Some(((*dort).to_string(), json!(t.felder.get(*feld)?))))
        .collect()
}

fn person(p: &Teil) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(p.dort('p')));
    for (feld, dort) in [
        ("rolle", "rolle"),
        ("vorname", "vorname"),
        ("nachname", "name"),
        ("beruf", "beruf"),
        ("zusatz", "stand"),
    ] {
        if let Some(w) = p.felder.get(feld) {
            o.insert(dort.into(), json!(w));
        }
    }
    let folge = p.felder.get("folge").and_then(|f| Folge::aus_text(f));
    match folge {
        Some(Folge::Gemeinsam) => o.insert("folge".into(), json!("gemeinsam")),
        Some(Folge::Nachfolger) => o.insert("folge".into(), json!("danach")),
        None => None,
    };
    let w = werte(p, &[("datum", "f-datum")]);
    if !w.is_empty() {
        o.insert("werte".into(), Value::Object(w));
    }
    Value::Object(o)
}

/// Alle Dateien der Projektdatei mit Namen und Inhalt. `art`: wie die Eintragsart heißen soll.
pub(super) fn dateien(
    herkunft: &str,
    titel: &str,
    art: Option<&str>,
    stellen: &[Stelle],
) -> Vec<(String, Value)> {
    let ordner = ordnername(titel);
    let art = art.map(str::trim).filter(|a| !a.is_empty()).unwrap_or(ART);
    let mut aus = vec![
        (
            "Abschrift/projekt.json".to_string(),
            json!({ "titel": titel, "muster": "frei", "zusaetze": ["eintraege", "hausgeschichte"] }),
        ),
        (
            "Abschrift/_eintraege/arten.json".to_string(),
            arten(art, stellen),
        ),
    ];
    let mut kennungen = Map::new();
    let seiten = stellen.chunks(JE_SEITE);
    let zahl = seiten.len();
    for (i, teil) in seiten.enumerate() {
        let rel = format!("{ordner}/Teil {:03}.json", i + 1);
        let (mut zeilen, mut eintraege) = (Vec::new(), Vec::new());
        let mut bekannt = Map::new();
        for (nr, s) in teil.iter().enumerate() {
            let mut eigene = Vec::new();
            for text in &s.zeilen {
                let n = zeilen.len() + 1;
                zeilen.push(json!({ "n": n, "text": text }));
                if !wiederholt(text) {
                    eigene.push(n);
                }
            }
            let bemerkung = match &s.haus {
                Some(h) => format!("{} · Haus {h}", s.angabe),
                None => s.angabe.clone(),
            };
            let personen: Vec<Value> = s.personen.iter().map(person).collect();
            let gebaeude: Vec<Value> = s
                .gebaeude
                .iter()
                .map(|g| {
                    let w = werte(
                        g,
                        &[
                            ("gebaeude", "f-gebaeude"),
                            ("wert", "f-anschlag"),
                            ("datum", "f-gebaeude-datum"),
                        ],
                    );
                    json!({ "id": g.dort('l'), "werte": w })
                })
                .collect();
            let mut e = json!({
                "id": s.eintrag(), "nr": nr + 1, "art": ART, "zeilen": eigene,
                "datum": s.datum, "personen": personen, "bemerkung": bemerkung,
            });
            if !gebaeude.is_empty() {
                e["listen"] = json!({ LISTE: gebaeude });
            }
            eintraege.push(e);
            let nennungen: Vec<Value> = s
                .personen
                .iter()
                .map(|p| {
                    let teil = |f: &str| p.felder.get(f).map_or("", String::as_str);
                    let name = format!("{} {}", teil("vorname"), teil("nachname"));
                    json!({ "kennung": p.kennung, "id": p.dort('p'), "rolle": teil("rolle"),
                            "geschrieben": name.trim() })
                })
                .collect();
            let listenzeilen: Map<String, Value> = (s.gebaeude.iter())
                .map(|g| (g.dort('l'), json!(g.kennung)))
                .collect();
            bekannt.insert(
                s.eintrag(),
                json!({ "kennung": s.kennung, "nennungen": nennungen,
                        "listenzeilen": listenzeilen }),
            );
        }
        // Wo hier kein Datum steht, soll das Lesepult auch nicht danach fragen.
        let antworten: Vec<Value> = teil
            .iter()
            .filter(|s| s.datum.is_none())
            .map(|s| {
                json!({ "eintrag": s.eintrag(), "feld": "datum", "wert": "",
                        "art": "abgelehnt", "geschrieben": "" })
            })
            .collect();
        aus.push((
            format!("Abschrift/{rel}"),
            json!({ "schema": 1, "seite_kopf": format!("{titel}, Teil {} von {zahl}", i + 1),
                    "zeilen": zeilen, "eintraege": eintraege, "geprueft": false }),
        ));
        aus.push((
            format!("Abschrift/_aufbereitung/seiten/{rel}"),
            json!({ "antworten": antworten }),
        ));
        kennungen.insert(rel, Value::Object(bekannt));
    }
    aus.push((
        "Abschrift/_aufbereitung/kennungen.json".into(),
        json!({ "herkunft": herkunft, "seiten": kennungen }),
    ));
    // zuletzt das Verzeichnis, wie es das Lesepult selbst schreibt
    aus.push((
        "lesepult.json".into(),
        json!({ "format": 1, "titel": titel, "ordner": ordner, "seiten": zahl,
                "fotos": 0, "fotos_fehlen": 0 }),
    ));
    aus
}

/// Schreibt neben dem Ziel und benennt um: Es gibt die Datei ganz oder gar nicht.
pub(super) fn packen(ziel: &Path, dateien: &[(String, Value)]) -> std::io::Result<()> {
    let name = ziel.file_name().unwrap_or_default().to_string_lossy();
    let neben = ziel.with_file_name(format!("~{name}.tmp"));
    let schreiben = || -> std::io::Result<()> {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&neben)?));
        let art = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, inhalt) in dateien {
            zip.start_file(name.as_str(), art)?;
            zip.write_all(serde_json::to_string_pretty(inhalt)?.as_bytes())?;
        }
        let datei = zip.finish()?.into_inner().map_err(|e| e.into_error())?;
        datei.sync_all()?;
        drop(datei);
        std::fs::rename(&neben, ziel)
    };
    schreiben().inspect_err(|_| {
        let _ = std::fs::remove_file(&neben);
    })
}
