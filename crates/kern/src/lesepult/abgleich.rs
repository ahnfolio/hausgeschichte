//! Übernehmen einer Übergabedatei: was neu ist, was sich geändert hat, was gefragt wird.
//!
//! Personen übernimmt das Einlesen einmal, wenn eine Nennung neu ist; danach gilt, was hier
//! steht (`docs/superpowers/specs/2026-12-27-personen-in-der-hausgeschichte-design.md`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{OptionalExtension, params};
use serde_json::json;

use super::datei::{Eintrag, Inhalt, Mensch, Nennung, Pruefen, Uebergabe, Verweis, pruefsumme};
use super::fragen::{self, FrageArt};
use super::zeilen::{self, BekannteZeile, FELDER_ZEILE};
use crate::durchgang::lesbar_ab_setzen;
use crate::erfassen::aufraeumen;
use crate::folge::{BESITZER, BESITZROLLEN, besitzrollen_sql};
use crate::hausnummer::normalisieren;
use crate::kennung::{KennungPerson, personen_zu_kennung};
use crate::pruefarten::TRENNER;
use crate::schreiben::schluessel;
use crate::{
    Fehler, Folge, FundstelleId, HausId, NeueFundstelle, NeuePerson, NeueQuelle, NeuesEreignis,
    PersonId, Projekt, QuelleId, Result, Schreiber,
};

/// Was Zählungen und Bände der Datei hier sind; `None` heißt neu anlegen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zuordnung {
    pub zaehlungen: BTreeMap<String, Option<i64>>,
    pub baende: BTreeMap<String, Option<i64>>,
    /// Spätere Änderungen von selbst übernehmen.
    pub automatisch: bool,
}

/// Was eine Übernahme bewirkt hat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bericht {
    pub neu: usize,
    pub geaendert: usize,
    /// Offene Fragen aus diesem Lesepult-Projekt nach der Übernahme.
    pub fragen: usize,
}

/// Inhalt eines Eintrags oder einer Nennung, Feld für Feld. Leeres fehlt.
pub(super) type Felder = BTreeMap<String, String>;

/// Felder, die es auch hier gibt und die jemand hier geändert haben kann.
pub(super) const FELDER_EINTRAG: [&str; 4] = ["quelle", "angabe", "haus", "vermerk"];
pub(super) const FELDER_NENNUNG: [&str; 6] =
    ["rolle", "datum", "beruf", "geschrieben", "zusatz", "folge"];

/// Im `stand` eines hier gelöschten Eintrags: der Inhalt, zu dem „gelöscht lassen“ galt.
pub(super) const GELOESCHT: &str = "geloescht";

pub(super) fn dazu(f: &mut Felder, feld: &str, wert: Option<&str>) {
    if let Some(w) = wert.map(str::trim).filter(|w| !w.is_empty()) {
        f.insert(feld.into(), w.into());
    }
}

pub(super) fn als_text(f: &Felder) -> String {
    serde_json::to_string(f).unwrap_or_else(|_| "{}".into())
}

pub(super) fn aus_text(t: &str) -> Felder {
    serde_json::from_str(t).unwrap_or_default()
}

pub(super) fn jahr(datum: Option<&str>) -> Option<i32> {
    datum?.get(..4)?.parse().ok()
}

/// Steht Tag, Monat und Jahr fest („1808-03-01“)?
pub(super) fn ist_tag(datum: &str) -> bool {
    datum.len() == 10
        && datum.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

/// „1808-03-01“ → „1. März 1808“, „1811-06“ → „Juni 1811“.
pub(super) fn datum_lesbar(datum: &str) -> String {
    const MONATE: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    let mut teile = datum.split('-');
    let jahr = teile.next().unwrap_or_default();
    let monat = teile
        .next()
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONATE.get(m.wrapping_sub(1)));
    let tag = teile.next().and_then(|t| t.parse::<u32>().ok());
    match (monat, tag) {
        (Some(m), Some(t)) => format!("{t}. {m} {jahr}"),
        (Some(m), None) => format!("{m} {jahr}"),
        _ => datum.to_string(),
    }
}

/// Wie [`datum_lesbar`], aber in der Sprache der Oberfläche; nur zum Anzeigen: „1 March 1808“.
pub fn datum_anzeige(datum: &str) -> String {
    const MONATE: [(&str, &str); 7] = [
        ("Januar", "January"),
        ("Februar", "February"),
        ("März", "March"),
        ("Mai", "May"),
        ("Juni", "June"),
        ("Juli", "July"),
        ("Oktober", "October"),
    ];
    let deutsch = datum_lesbar(datum);
    if !sprache::englisch() {
        return deutsch;
    }
    let mut t = deutsch
        .replacen("Dezember", "December", 1)
        .replacen(". ", " ", 1);
    for (de, en) in MONATE {
        t = t.replacen(de, en, 1);
    }
    t
}

/// „SAM_9001, Z. 4–5“.
fn angabe(e: &Eintrag) -> String {
    match (e.zeilen.iter().min(), e.zeilen.iter().max()) {
        (Some(a), Some(b)) if a < b => format!("{}, Z. {a}–{b}", e.seite),
        (Some(a), _) => format!("{}, Z. {a}", e.seite),
        _ => e.seite.clone(),
    }
}

pub(super) fn rolle(art: &str, n: &Nennung) -> String {
    let dort = rolle_dort(n);
    match n.rolle_art.as_str() {
        "hauptperson" | "braeutigam" | "braut" => match art {
            "Taufe" => "Taufe",
            "Tod" => "Tod",
            "Trauung" => "Heirat",
            "Konfirmation" => "Konfirmation",
            "Jahrtag" => "Jahrtag",
            _ => "Genannt",
        },
        "vater" => "Vater",
        "mutter" => "Mutter",
        "ehepartner" => "Ehepartner",
        "pate" => "Pate",
        "zeuge" => "Zeuge",
        // „Bürger“, „Eintritt“ … belegen das Haus ebenso und heißen hier genauso
        "besitzer" if BESITZROLLEN.contains(&dort) => dort,
        "besitzer" => BESITZER,
        // Diese Namen bedeuten hier Besitz; im Lesepult hat die Rolle die Bedeutung nicht
        _ if BESITZROLLEN.contains(&dort) => "Genannt",
        _ if dort.is_empty() => "Genannt",
        _ => dort,
    }
    .to_string()
}

/// Wie die Rolle im Lesepult heißt.
pub(super) fn rolle_dort(n: &Nennung) -> &str {
    n.rolle_name.as_deref().unwrap_or(&n.rolle).trim()
}

fn felder_nennung(i: &Inhalt, e: &Eintrag, n: &Nennung) -> Felder {
    let mut f = Felder::new();
    let eigenes = zeilen::datum(i, &e.art, "person", &n.werte);
    dazu(&mut f, "rolle", Some(&rolle(&e.art, n)));
    dazu(&mut f, "datum", eigenes.or(e.datum.as_deref()));
    dazu(&mut f, "beruf", n.beruf.as_deref());
    dazu(&mut f, "geschrieben", n.geschrieben.as_deref());
    dazu(&mut f, "vorname", n.vorname.as_deref());
    dazu(&mut f, "nachname", n.name.as_deref());
    if n.ist_besitzer() {
        // „Witwe“, „Erben“: hier der Zusatz in der Besitzerfolge
        dazu(&mut f, "zusatz", n.stand.as_deref());
        let folge = n.folge.as_deref().and_then(|x| match x {
            "gemeinsam" => Some(Folge::Gemeinsam),
            "danach" => Some(Folge::Nachfolger),
            _ => None,
        });
        dazu(&mut f, "folge", folge.map(Folge::als_text));
    } else {
        dazu(&mut f, "stand", n.stand.as_deref());
    }
    dazu(&mut f, "herkunftsort", n.herkunftsort.as_deref());
    dazu(&mut f, "rolle_dort", Some(rolle_dort(n)));
    dazu(&mut f, "erschlossen", Some(&n.erschlossen.join(", ")));
    dazu(&mut f, "vater", n.vater.as_deref());
    dazu(&mut f, "mutter", n.mutter.as_deref());
    dazu(
        &mut f,
        "werte",
        zeilen::eigene_angaben(i, &e.art, "person", &n.werte).as_deref(),
    );
    if n.pruefen
        .iter()
        .any(|p| ["vorname", "name"].contains(&p.feld.as_str()))
    {
        f.insert("name_offen".into(), "ja".into());
    }
    f
}

/// Prüfgründe des Eintrags und seiner Nennungen. Offene Vergleiche von Personen gehören nicht
/// dazu: Wer dieselbe Person ist, wird hier entschieden.
fn pruefgruende(i: &Inhalt, e: &Eintrag) -> Vec<String> {
    let feld = |f: &str| match f {
        "vorname" => "Vorname".to_string(),
        "name" => "Name".into(),
        "beruf" => "Beruf".into(),
        "stand" => "Stand".into(),
        "herkunftsort" => "Herkunft".into(),
        "wohnt" => "Wohnt hier?".into(),
        "datum" => "Datum".into(),
        "hausnummer" => "Hausnummer".into(),
        "zaehlung" => "Zählung".into(),
        f => zeilen::feld_name(i, &e.art, f).unwrap_or(f).to_string(),
    };
    let sauber = |t: String| t.replace(TRENNER, ", ");
    let mut aus: Vec<String> = Vec::new();
    let grund = |p: &Pruefen, wer: Option<&str>| {
        let wer = wer.map_or(String::new(), |w| format!(" („{w}“)"));
        sauber(format!("Lesepult: {}{wer}: {}", feld(&p.feld), p.grund))
    };
    aus.extend(e.pruefen.iter().map(|p| grund(p, None)));
    for n in &e.personen {
        let wer = n.geschrieben.as_deref().unwrap_or(rolle_dort(n));
        aus.extend(
            n.pruefen
                .iter()
                .filter(|p| p.feld != "person")
                .map(|p| grund(p, Some(wer))),
        );
    }
    for z in &e.listen {
        let wer = z.werte.iter().find_map(|w| w.wert.as_deref());
        aus.extend(z.pruefen.iter().map(|p| grund(p, wer)));
    }
    aus
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fall {
    /// Im Lesepult nicht geändert, oder hier schon genauso.
    Bleibt,
    Uebernehmen,
    /// An beiden Stellen verschieden geändert.
    Fragen,
}

/// Der Dreiwegevergleich für ein Feld.
pub(super) fn vergleichen(
    alt: Option<&String>,
    hier: Option<&String>,
    neu: Option<&String>,
) -> Fall {
    if neu == alt || neu == hier {
        Fall::Bleibt
    } else if hier == alt {
        Fall::Uebernehmen
    } else {
        Fall::Fragen
    }
}

/// Eine bekannte Nennung.
pub(super) struct BekannteNennung {
    pub kennung: String,
    pub ereignis: Option<i64>,
    pub entfallen: bool,
    pub stand: Felder,
    pub platz: i64,
}

/// Ein bekannter Eintrag.
pub(super) struct BekannterEintrag {
    pub kennung: String,
    pub fundstelle: Option<i64>,
    pub band: String,
    pub seite: String,
    pub entfallen: bool,
    pub stand: Felder,
    pub nennungen: Vec<BekannteNennung>,
    pub zeilen: Vec<BekannteZeile>,
}

pub(super) fn bekannte(s: &rusqlite::Connection, herkunft: &str) -> Result<Vec<BekannterEintrag>> {
    let mut nennungen: HashMap<String, Vec<BekannteNennung>> = HashMap::new();
    let mut stmt = s.prepare(
        "SELECT n.eintrag, n.kennung, n.event_id, n.entfallen, n.stand, n.platz FROM lesepult_nennungen n \
         JOIN lesepult_eintraege e ON e.kennung = n.eintrag WHERE e.herkunft = ?1 ORDER BY n.rowid",
    )?;
    let mut zeilen = stmt.query([herkunft])?;
    while let Some(z) = zeilen.next()? {
        nennungen
            .entry(z.get(0)?)
            .or_default()
            .push(BekannteNennung {
                kennung: z.get(1)?,
                ereignis: z.get(2)?,
                entfallen: z.get(3)?,
                stand: aus_text(&z.get::<_, String>(4)?),
                platz: z.get(5)?,
            });
    }
    let mut stmt = s.prepare(
        "SELECT kennung, citation_id, band, seite, entfallen, stand FROM lesepult_eintraege \
         WHERE herkunft = ?1 ORDER BY platz, rowid",
    )?;
    let mut liste: Vec<BekannterEintrag> = stmt
        .query_map([herkunft], |z| {
            Ok(BekannterEintrag {
                kennung: z.get(0)?,
                fundstelle: z.get(1)?,
                band: z.get(2)?,
                seite: z.get(3)?,
                entfallen: z.get(4)?,
                stand: aus_text(&z.get::<_, String>(5)?),
                nennungen: Vec::new(),
                zeilen: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut zeilen = zeilen::bekannte(s, herkunft)?;
    for e in &mut liste {
        e.zeilen = zeilen.remove(&e.kennung).unwrap_or_default();
        e.nennungen = nennungen.remove(&e.kennung).unwrap_or_default();
    }
    Ok(liste)
}

/// Was heute an der Fundstelle steht.
pub(super) fn eintrag_hier(s: &rusqlite::Connection, fundstelle: i64) -> Result<Felder> {
    let mut f = Felder::new();
    s.query_row(
        "SELECT c.source_id, c.angabe, h.zaehlung_id, h.hausnummer, c.bemerkung \
         FROM citations c LEFT JOIN houses h ON h.id = c.haus_id WHERE c.id = ?1",
        [fundstelle],
        |z| {
            f.insert("quelle".into(), z.get::<_, i64>(0)?.to_string());
            dazu(&mut f, "angabe", Some(&z.get::<_, String>(1)?));
            if let (Some(zaehlung), Some(nr)) =
                (z.get::<_, Option<i64>>(2)?, z.get::<_, Option<String>>(3)?)
            {
                f.insert("haus".into(), format!("{zaehlung}/{nr}"));
            }
            dazu(&mut f, "vermerk", z.get::<_, Option<String>>(4)?.as_deref());
            Ok(())
        },
    )?;
    Ok(f)
}

/// Was heute an der Nennung steht. Vom Datum lässt sich hier nur das Jahr ändern: Passt es noch
/// zum übernommenen Datum, gilt dieses.
pub(super) fn nennung_hier(
    s: &rusqlite::Connection,
    ereignis: i64,
    alt: &Felder,
) -> Result<Felder> {
    let mut f = Felder::new();
    s.query_row(
        "SELECT typ, jahr, beruf, name_original, zusatz, folge FROM events WHERE id = ?1",
        [ereignis],
        |z| {
            dazu(&mut f, "rolle", Some(&z.get::<_, String>(0)?));
            let j: Option<i32> = z.get(1)?;
            let bisher = alt.get("datum").map(String::as_str);
            match j {
                _ if j == jahr(bisher) => dazu(&mut f, "datum", bisher),
                Some(j) => dazu(&mut f, "datum", Some(&j.to_string())),
                None => {}
            }
            dazu(&mut f, "beruf", z.get::<_, Option<String>>(2)?.as_deref());
            dazu(
                &mut f,
                "geschrieben",
                z.get::<_, Option<String>>(3)?.as_deref(),
            );
            dazu(&mut f, "zusatz", z.get::<_, Option<String>>(4)?.as_deref());
            dazu(&mut f, "folge", z.get::<_, Option<String>>(5)?.as_deref());
            Ok(())
        },
    )?;
    Ok(f)
}

/// Haus aus „Zählung/Nummer“; legt es bei Bedarf an.
fn haus_aus(s: &Schreiber, wert: Option<&str>) -> Result<Option<HausId>> {
    let Some((z, nr)) = wert.and_then(|w| w.split_once('/')) else {
        return Ok(None);
    };
    let z = z
        .parse()
        .map_err(|_| Fehler::Ungueltig(tr!("Unbekannte Zählung.", "Unknown numbering.").into()))?;
    s.haus_in(z, nr).map(Some)
}

pub(super) fn eintrag_feld_schreiben(
    s: &Schreiber,
    fundstelle: i64,
    feld: &str,
    wert: Option<&str>,
) -> Result<()> {
    match feld {
        "quelle" => {
            let quelle: i64 = wert.and_then(|w| w.parse().ok()).unwrap_or_default();
            s.tx.execute(
                "UPDATE citations SET source_id = ?1 WHERE id = ?2",
                [quelle, fundstelle],
            )?;
        }
        "angabe" => {
            s.tx.execute(
                "UPDATE citations SET angabe = ?1 WHERE id = ?2",
                params![wert.unwrap_or_default(), fundstelle],
            )?;
        }
        "vermerk" => {
            s.tx.execute(
                "UPDATE citations SET bemerkung = ?1 WHERE id = ?2",
                params![wert, fundstelle],
            )?;
        }
        "haus" => {
            let haus = haus_aus(s, wert)?;
            s.tx.execute(
                "UPDATE citations SET haus_id = ?1 WHERE id = ?2",
                params![haus.map(|h| h.0), fundstelle],
            )?;
            haeuser_der_nennungen(s, fundstelle)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn nennung_feld_schreiben(
    s: &Schreiber,
    ereignis: i64,
    feld: &str,
    wert: Option<&str>,
) -> Result<()> {
    match feld {
        "rolle" => {
            s.tx.execute(
                "UPDATE events SET typ = ?1 WHERE id = ?2",
                params![wert.unwrap_or("Genannt"), ereignis],
            )?;
        }
        "beruf" => {
            s.tx.execute(
                "UPDATE events SET beruf = ?1 WHERE id = ?2",
                params![wert, ereignis],
            )?;
        }
        "zusatz" => {
            s.tx.execute(
                "UPDATE events SET zusatz = ?1 WHERE id = ?2",
                params![wert, ereignis],
            )?;
        }
        "folge" => {
            s.tx.execute(
                "UPDATE events SET folge = ?1 WHERE id = ?2",
                params![wert, ereignis],
            )?;
        }
        "geschrieben" => {
            s.tx.execute(
                "UPDATE events SET name_original = ?1 WHERE id = ?2",
                params![wert, ereignis],
            )?;
        }
        "datum" => {
            s.tx.execute(
                "UPDATE events SET jahr = ?1, datum = ?2, datum_text = ?3 WHERE id = ?4",
                params![
                    jahr(wert),
                    wert.filter(|w| ist_tag(w)),
                    wert.map(datum_lesbar),
                    ereignis
                ],
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// Bei Fundstellen aus dem Lesepult steht nur im Haus, wer dort wohnt oder das Haus als
/// Besitzer, Bürger … belegt; ein Pate nicht. Von Hand ergänzte Nennungen und Gebäude folgen der Fundstelle.
pub(crate) fn haeuser_der_nennungen(s: &Schreiber, fundstelle: i64) -> Result<()> {
    s.tx.execute(
        &format!(
            "UPDATE events SET haus_id = CASE WHEN EXISTS (SELECT 1 FROM lesepult_nennungen n \
           WHERE n.event_id = events.id AND n.wohnt != 'ja' AND events.typ NOT IN {}) THEN NULL \
           ELSE (SELECT haus_id FROM citations WHERE id = ?1) END \
         WHERE id IN (SELECT event_id FROM event_citations WHERE citation_id = ?1)",
            besitzrollen_sql()
        ),
        [fundstelle],
    )?;
    s.tx.execute(
        "UPDATE buildings SET haus_id = (SELECT haus_id FROM citations WHERE id = ?1) \
         WHERE citation_id = ?1",
        [fundstelle],
    )?;
    Ok(())
}

/// Der Name, den eine Person aus ihren Nennungen bekommt: der erste, der nicht mehr offen ist.
pub(super) fn name_aus<'a>(staende: impl Iterator<Item = &'a Felder> + Clone) -> (String, String) {
    let voll = |f: &&Felder| f.contains_key("nachname") || f.contains_key("vorname");
    let f = staende
        .clone()
        .filter(voll)
        .find(|f| !f.contains_key("name_offen"))
        .or_else(|| staende.clone().find(voll));
    let teil = |t: &str| f.and_then(|f| f.get(t)).cloned().unwrap_or_default();
    (teil("vorname"), teil("nachname"))
}

/// Heißt die Person noch so wie beim Zuordnen im Lesepult?
fn name_passt(p: &KennungPerson, name: &str) -> bool {
    let ganz = format!("{} {}", p.vorname, p.nachname);
    if schluessel(&ganz) == schluessel(name) {
        return true;
    }
    let worte: Vec<&str> = name.split_whitespace().collect();
    (0..worte.len()).any(|i| p.name_passt(&worte[..i].join(" "), &worte[i..].join(" ")))
}

struct Lauf<'a, 't> {
    s: &'a Schreiber<'t>,
    herkunft: &'a str,
    inhalt: &'a Inhalt,
    zaehlungen: HashMap<String, i64>,
    baende: HashMap<String, i64>,
    /// Nennung → ihre Gruppe in `inhalt.menschen`.
    mensch_von: HashMap<&'a str, &'a Mensch>,
    /// Nennung → Ereignis, soweit es hier eines gibt.
    ereignisse: HashMap<String, i64>,
    /// Nennungen, die es hier schon vor diesem Lauf gab.
    vorher: HashSet<String>,
    /// Personen, die dieser Lauf für eine Gruppe angelegt oder gefunden hat; `true`: für die nur
    /// nach Regel Dazugestellten.
    gruppen: HashMap<(String, bool), i64>,
    bericht: Bericht,
}

impl Projekt {
    /// Übernimmt eine Übergabedatei in einem Schritt. `zuordnung` braucht es beim ersten Mal;
    /// später ergänzt sie, was noch nicht zugeordnet ist. Schlägt etwas fehl, bleibt die
    /// Projektdatei unverändert.
    pub fn lesepult_uebernehmen(
        &mut self,
        u: &Uebergabe,
        zuordnung: Option<&Zuordnung>,
    ) -> Result<Bericht> {
        if super::ausleihe::ist_ausleihe(u.herkunft()) {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Diese Quelle gehört schon hierher. Zurück kommt, was im Lesepult geändert \
                     wurde; eingelesen wird sie nicht: Sonst stünde alles doppelt da.",
                    "This source already belongs here. What was changed in Lesepult comes back, \
                     but it is not read in: otherwise everything would appear twice."
                )
                .into(),
            ));
        }
        self.transaktion(|s| uebernehmen_in(s, u, zuordnung))
    }
}

pub(super) fn uebernehmen_in(
    s: &Schreiber,
    u: &Uebergabe,
    zuordnung: Option<&Zuordnung>,
) -> Result<Bericht> {
    let i = &u.inhalt;
    let bekannt: bool = s.tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM lesepult_projekte WHERE herkunft = ?1)",
        [&i.herkunft],
        |r| r.get(0),
    )?;
    if !bekannt && zuordnung.is_none() {
        return Err(Fehler::Ungueltig(
            tr!("Dieses Lesepult-Projekt wurde hier noch nie eingelesen. Bitte erst die Vorschau \
             ansehen.", "This Lesepult project has never been read in here. Please look at the preview first.")
                .into(),
        ));
    }
    s.tx.execute(
        "INSERT INTO lesepult_projekte (herkunft, titel, nummer, pruefsumme, eingelesen, automatisch) \
         VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M', 'now', 'localtime'), ?5) \
         ON CONFLICT (herkunft) DO UPDATE SET titel = excluded.titel, nummer = excluded.nummer, \
         pruefsumme = excluded.pruefsumme, eingelesen = excluded.eingelesen",
        params![
            i.herkunft,
            i.titel,
            u.nummer,
            u.pruefsumme,
            zuordnung.is_none_or(|z| z.automatisch)
        ],
    )?;
    fragen::neu_zu_bestimmende_loeschen(s, &i.herkunft)?;
    let alte = bekannte(&s.tx, &i.herkunft)?;
    let mut lauf = Lauf {
        s,
        herkunft: &i.herkunft,
        inhalt: i,
        zaehlungen: HashMap::new(),
        baende: HashMap::new(),
        mensch_von: i
            .menschen
            .iter()
            .flat_map(|m| m.nennungen.iter().map(move |n| (n.as_str(), m)))
            .collect(),
        ereignisse: alte
            .iter()
            .flat_map(|e| &e.nennungen)
            .filter_map(|n| Some((n.kennung.clone(), n.ereignis?)))
            .collect(),
        vorher: HashSet::new(),
        gruppen: HashMap::new(),
        bericht: Bericht::default(),
    };
    lauf.vorher = lauf.ereignisse.keys().cloned().collect();
    lauf.zaehlungen_zuordnen(zuordnung)?;
    lauf.baende_zuordnen(zuordnung, &alte)?;
    let namen_vorher = lauf.namen()?;
    let nach_kennung: HashMap<&str, &BekannterEintrag> =
        alte.iter().map(|e| (e.kennung.as_str(), e)).collect();
    let mut neue_nennungen: HashSet<&str> = HashSet::new();
    for (platz, e) in i.eintraege.iter().enumerate() {
        // Zählung oder Band noch ungeklärt: bleibt, wie es ist, bis die Frage beantwortet ist
        let Some(felder) = lauf.felder_eintrag(e) else {
            continue;
        };
        match nach_kennung.get(e.kennung.as_str()) {
            None => {
                lauf.eintragen(e, platz, &felder)?;
                neue_nennungen.extend(e.personen.iter().map(|n| n.kennung.as_str()));
            }
            Some(alt) => {
                neue_nennungen.extend(lauf.abgleichen(e, platz, &felder, alt)?);
            }
        }
    }
    lauf.entfallene(&alte)?;
    lauf.eltern(&neue_nennungen)?;
    lauf.ehepaare()?;
    lauf.verschiedene(&neue_nennungen)?;
    lauf.namen_nachfuehren(&namen_vorher)?;
    aufraeumen(s)?;
    lesbar_ab_setzen(s)?;
    lauf.bericht.fragen = s.tx.query_row(
        "SELECT count(*) FROM lesepult_fragen WHERE herkunft = ?1 AND status = 'offen'",
        [&i.herkunft],
        |r| r.get::<_, i64>(0),
    )? as usize;
    Ok(lauf.bericht)
}

impl<'a> Lauf<'a, '_> {
    fn frage(&self, art: FrageArt, gegenstand: &str, inhalt: serde_json::Value) -> Result<()> {
        fragen::stellen(self.s, self.herkunft, art, gegenstand, &inhalt)
    }

    fn zaehlungen_zuordnen(&mut self, wahl: Option<&Zuordnung>) -> Result<()> {
        let s = self.s;
        self.zaehlungen =
            s.tx.prepare("SELECT name, zaehlung_id FROM lesepult_zaehlungen WHERE herkunft = ?1")?
                .query_map([self.herkunft], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
        let genannt: BTreeSet<&str> = self
            .inhalt
            .eintraege
            .iter()
            .filter_map(|e| e.haus.as_ref()?.zaehlung.as_deref())
            .collect();
        for name in genannt {
            if self.zaehlungen.contains_key(name) {
                continue;
            }
            let (id, angelegt) = match wahl.and_then(|w| w.zaehlungen.get(name)) {
                Some(Some(id)) => (*id, false),
                Some(None) => {
                    let da: Option<i64> =
                        s.tx.query_row("SELECT id FROM zaehlungen WHERE name = ?1", [name], |r| {
                            r.get(0)
                        })
                        .optional()?;
                    match da {
                        Some(id) => (id, false),
                        None => {
                            let z = self.inhalt.zaehlungen.iter().find(|z| z.name == name);
                            s.tx.execute(
                                "INSERT INTO zaehlungen (name, von, bis) VALUES (?1, ?2, ?3)",
                                params![name, z.and_then(|z| z.von), z.and_then(|z| z.bis)],
                            )?;
                            (s.tx.last_insert_rowid(), true)
                        }
                    }
                }
                None => {
                    self.frage(FrageArt::Zaehlung, name, json!({ "name": name }))?;
                    continue;
                }
            };
            s.tx.execute(
                "INSERT INTO lesepult_zaehlungen (herkunft, name, zaehlung_id, angelegt) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![self.herkunft, name, id, angelegt],
            )?;
            self.zaehlungen.insert(name.into(), id);
        }
        Ok(())
    }

    /// Ein unbekannter Band, dessen bekannte Einträge alle zu einer Quelle gehören, während ihr
    /// alter Name nicht mehr vorkommt, wurde umbenannt. Ohne bekannte Einträge ist er neu.
    fn baende_zuordnen(
        &mut self,
        wahl: Option<&Zuordnung>,
        alte: &[BekannterEintrag],
    ) -> Result<()> {
        let s = self.s;
        self.baende =
            s.tx.prepare("SELECT band, source_id FROM lesepult_baende WHERE herkunft = ?1")?
                .query_map([self.herkunft], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
        let da: HashSet<&str> = self.inhalt.baende.iter().map(|b| b.band.as_str()).collect();
        let alter_band: HashMap<&str, &str> = alte
            .iter()
            .map(|e| (e.kennung.as_str(), e.band.as_str()))
            .collect();
        for b in &self.inhalt.baende {
            if let Some(quelle) = self.baende.get(&b.band) {
                // Zeitraum nachführen, solange ihn hier niemand geändert hat
                s.tx.execute(
                    "UPDATE sources SET von = ?1, bis = ?2 WHERE id = ?3 AND EXISTS \
                     (SELECT 1 FROM lesepult_baende l WHERE l.herkunft = ?4 AND l.band = ?5 \
                      AND l.angelegt = 1 AND l.von IS sources.von AND l.bis IS sources.bis)",
                    params![b.von, b.bis, quelle, self.herkunft, b.band],
                )?;
                s.tx.execute(
                    "UPDATE lesepult_baende SET von = ?1, bis = ?2 WHERE herkunft = ?3 AND band = ?4",
                    params![b.von, b.bis, self.herkunft, b.band],
                )?;
                continue;
            }
            let frueher: BTreeSet<&str> = self
                .inhalt
                .eintraege
                .iter()
                .filter(|e| e.band == b.band)
                .filter_map(|e| alter_band.get(e.kennung.as_str()).copied())
                .collect();
            let quellen: BTreeSet<i64> = frueher
                .iter()
                .filter_map(|f| self.baende.get(*f).copied())
                .collect();
            let gewaehlt = wahl.and_then(|w| w.baende.get(&b.band)).copied();
            let (quelle, angelegt) = match gewaehlt {
                Some(Some(q)) => (q, false),
                Some(None) => (self.quelle_anlegen(&b.band, b.von, b.bis)?, true),
                None if frueher.is_empty() => (self.quelle_anlegen(&b.band, b.von, b.bis)?, true),
                None if quellen.len() == 1
                    && self.inhalt.umfang.is_none()
                    && frueher.iter().all(|f| !da.contains(f)) =>
                {
                    let q = *quellen.first().expect("eben gezählt");
                    let angelegt = s.tx.query_row(
                        "SELECT coalesce(max(angelegt), 0) FROM lesepult_baende \
                         WHERE herkunft = ?1 AND source_id = ?2",
                        params![self.herkunft, q],
                        |r| r.get(0),
                    )?;
                    (q, angelegt)
                }
                None => {
                    let namen: Vec<&str> = frueher.into_iter().collect();
                    self.frage(
                        FrageArt::Band,
                        &b.band,
                        json!({ "band": b.band, "frueher": namen }),
                    )?;
                    continue;
                }
            };
            s.tx.execute(
                "INSERT INTO lesepult_baende (herkunft, band, source_id, angelegt, von, bis) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![self.herkunft, b.band, quelle, angelegt, b.von, b.bis],
            )?;
            self.baende.insert(b.band.clone(), quelle);
        }
        Ok(())
    }

    fn quelle_anlegen(&self, band: &str, von: Option<i32>, bis: Option<i32>) -> Result<i64> {
        let titel = if band.is_empty() {
            self.inhalt.titel.clone()
        } else {
            format!("{}, Band {band}", self.inhalt.titel)
        };
        let q = self.s.quelle_anlegen(&NeueQuelle {
            titel,
            von,
            bis,
            ..Default::default()
        })?;
        // Zählung, zu der die meisten ihrer Häuser gehören
        let mut zahl: BTreeMap<i64, usize> = BTreeMap::new();
        for e in self.inhalt.eintraege.iter().filter(|e| e.band == band) {
            let z = e.haus.as_ref().and_then(|h| h.zaehlung.as_deref());
            if let Some(z) = z.and_then(|z| self.zaehlungen.get(z)) {
                *zahl.entry(*z).or_default() += 1;
            }
        }
        if let Some((z, _)) = zahl.into_iter().max_by_key(|(z, n)| (*n, -*z)) {
            self.s.quelle_in_zaehlung(QuelleId(q.0), z)?;
        }
        Ok(q.0)
    }

    /// `None`, solange Band oder Zählung ungeklärt sind.
    fn felder_eintrag(&self, e: &Eintrag) -> Option<Felder> {
        let mut f = Felder::new();
        f.insert("quelle".into(), self.baende.get(&e.band)?.to_string());
        dazu(&mut f, "angabe", Some(&angabe(e)));
        dazu(&mut f, "art", Some(zeilen::art_name(self.inhalt, &e.art)));
        let angaben = zeilen::eigene_angaben_des_eintrags(self.inhalt, e);
        dazu(&mut f, "werte", angaben.as_deref());
        if let Some(h) = &e.haus {
            let zaehlung = match &h.zaehlung {
                Some(z) => Some(*self.zaehlungen.get(z)?),
                None => None,
            };
            match (zaehlung, normalisieren(&h.nummer)) {
                (Some(z), Some(nr)) => {
                    f.insert("haus".into(), format!("{z}/{nr}"));
                }
                (None, _) => {
                    let text = format!("Haus {}, Zählung offen", h.nummer.trim());
                    f.insert("vermerk".into(), text);
                }
                (_, None) => {
                    f.insert("vermerk".into(), format!("Haus {}", h.nummer.trim()));
                }
            }
        }
        Some(f)
    }

    /// Hat ein Mensch genau diesen von einer KI gelesenen Eintrag hier schon geprüft?
    fn hier_geprueft(&self, e: &Eintrag) -> Result<bool> {
        if e.ki.is_none() {
            return Ok(false);
        }
        let summe: Option<String> = self
            .s
            .tx
            .query_row(
                "SELECT geprueft_hier FROM lesepult_eintraege WHERE kennung = ?1",
                [&e.kennung],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(summe.is_some_and(|s| s == e.summe()))
    }

    /// Prüfstatus, vermutetes Haus und Platz: Das klärt das Lesepult, hier folgt es. Nur was eine
    /// KI gelesen und ein Mensch hier geprüft hat, bleibt geprüft, bis sich der Inhalt ändert.
    fn kopf_schreiben(&self, e: &Eintrag, platz: usize, fundstelle: i64) -> Result<bool> {
        let gruende = pruefgruende(self.inhalt, e);
        let grund = (!gruende.is_empty()).then(|| gruende.join(TRENNER));
        let status = if gruende.is_empty() || self.hier_geprueft(e)? {
            "ok"
        } else {
            "pruefen"
        };
        // `zeilen_von` ordnet die Fundstellen einer Quelle; ohne `zeilen_bis` zeigt es niemand an
        let n = self.s.tx.execute(
            "UPDATE citations SET status = ?1, pruefgrund = ?2 WHERE id = ?3 \
             AND (status IS NOT ?1 OR pruefgrund IS NOT ?2)",
            params![status, grund, fundstelle],
        )?;
        self.s.tx.execute(
            "UPDATE citations SET zeilen_von = ?1, zeilen_bis = NULL WHERE id = ?2",
            params![platz as i64 + 1, fundstelle],
        )?;
        Ok(n > 0)
    }

    fn eintrag_merken(
        &self,
        e: &Eintrag,
        platz: usize,
        fundstelle: Option<i64>,
        stand: &Felder,
    ) -> Result<()> {
        let haus = e.haus.as_ref();
        let ki_offen = match &e.ki {
            None => None,
            Some(k) => Some(!k.geprueft && !self.hier_geprueft(e)?),
        };
        self.s.tx.execute(
            "INSERT INTO lesepult_eintraege (kennung, herkunft, citation_id, band, seite, platz, \
             haus_vermutet, haus_grund, stand, zaehlt, ki_offen, ki_programm, inhalt_summe) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
             ON CONFLICT (kennung) DO UPDATE SET band = excluded.band, seite = excluded.seite, \
             platz = excluded.platz, haus_vermutet = excluded.haus_vermutet, \
             haus_grund = excluded.haus_grund, entfallen = 0, stand = excluded.stand, \
             zaehlt = excluded.zaehlt, ki_offen = excluded.ki_offen, \
             ki_programm = excluded.ki_programm, inhalt_summe = excluded.inhalt_summe",
            params![
                e.kennung,
                self.herkunft,
                fundstelle,
                e.band,
                e.seite,
                platz as i64,
                haus.is_some_and(|h| h.vermutet),
                haus.and_then(|h| h.grund.as_deref()),
                als_text(stand),
                zeilen::zaehlt(self.inhalt, e),
                ki_offen,
                e.ki.as_ref().and_then(|k| k.programm.as_deref()),
                e.summe(),
            ],
        )?;
        Ok(())
    }

    fn eintragen(&mut self, e: &'a Eintrag, platz: usize, f: &Felder) -> Result<()> {
        let fremd: bool = self.s.tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM lesepult_eintraege WHERE kennung = ?1)",
            [&e.kennung],
            |r| r.get(0),
        )?;
        if fremd {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Einträge dieser Datei gehören hier schon zu einem anderen Lesepult-Projekt.",
                    "Entries of this file already belong to another Lesepult project here."
                )
                .into(),
            ));
        }
        let quelle = self.baende[&e.band];
        let haus = haus_aus(self.s, f.get("haus").map(String::as_str))?;
        let fid = self.s.fundstelle_anlegen(&NeueFundstelle {
            quelle: QuelleId(quelle),
            haus,
            angabe: f.get("angabe").cloned().unwrap_or_default(),
            originaltext: None,
            zeilen: None,
            pruefgruende: Vec::new(),
            lage: None,
            bemerkung: f.get("vermerk").cloned(),
        })?;
        self.eintrag_merken(e, platz, Some(fid.0), f)?;
        self.kopf_schreiben(e, platz, fid.0)?;
        for (i, n) in e.personen.iter().enumerate() {
            self.nennung_eintragen(e, n, i, fid.0)?;
        }
        for z in zeilen::aus_eintrag(self.inhalt, e) {
            zeilen::eintragen(self.s, &e.kennung, fid.0, &z)?;
        }
        haeuser_der_nennungen(self.s, fid.0)?;
        self.bericht.neu += 1;
        Ok(())
    }

    fn nur_nach_regel(&self, n: &str) -> bool {
        self.mensch_von
            .get(n)
            .is_some_and(|m| !m.bestaetigt || m.nur_regeln.iter().any(|r| r == n))
    }

    fn nennung_eintragen(
        &mut self,
        e: &'a Eintrag,
        n: &'a Nennung,
        platz: usize,
        fundstelle: i64,
    ) -> Result<()> {
        let f = felder_nennung(self.inhalt, e, n);
        let person = self.person_fuer(e, n)?;
        let datum = f.get("datum").map(String::as_str);
        let eid = self.s.ereignis_anlegen(
            &NeuesEreignis {
                person: PersonId(person),
                haus: None,
                typ: f.get("rolle").cloned().unwrap_or_default(),
                jahr: jahr(datum),
                datum_text: datum.map(datum_lesbar),
                datum: datum.filter(|d| ist_tag(d)).map(str::to_string),
                reihenfolge: Some(platz as u32 + 1),
                name_original: f.get("geschrieben").cloned(),
                beruf: f.get("beruf").cloned(),
                zusatz: f.get("zusatz").cloned(),
                notizen: None,
                folge: f.get("folge").and_then(|x| Folge::aus_text(x)),
            },
            FundstelleId(fundstelle),
        )?;
        self.s.tx.execute(
            "INSERT INTO lesepult_nennungen (kennung, eintrag, event_id, wohnt, namenshilfe, \
             nach_regel, stand, platz) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                n.kennung,
                e.kennung,
                eid.0,
                n.wohnt,
                n.namenshilfe,
                self.nur_nach_regel(&n.kennung),
                als_text(&f),
                platz as i64
            ],
        )?;
        self.ereignisse.insert(n.kennung.clone(), eid.0);
        Ok(())
    }

    fn person_des_ereignisses(&self, ereignis: i64) -> Result<i64> {
        Ok(self
            .s
            .tx
            .prepare_cached("SELECT person_id FROM events WHERE id = ?1")?
            .query_row([ereignis], |r| r.get(0))?)
    }

    /// Hat die Person Nennungen, die nicht aus diesem Lesepult-Projekt stammen?
    fn aus_anderer_quelle(&self, person: i64) -> Result<bool> {
        Ok(self
            .s
            .tx
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM events e WHERE e.person_id = ?1 AND NOT EXISTS \
                 (SELECT 1 FROM event_citations ec JOIN lesepult_eintraege l \
                  ON l.citation_id = ec.citation_id WHERE ec.event_id = e.id AND l.herkunft = ?2))",
            )?
            .query_row(params![person, self.herkunft], |r| r.get(0))?)
    }

    /// Die Person einer neuen Nennung. Verbunden wird nur, was im Lesepult ein Mensch
    /// zugeordnet hat; was nur Regeln zusammengestellt haben, kommt nie zu einer Person mit
    /// Nennungen aus anderer Quelle.
    fn person_fuer(&mut self, e: &Eintrag, n: &Nennung) -> Result<i64> {
        let Some(&m) = self.mensch_von.get(n.kennung.as_str()) else {
            return self.person_neu(std::iter::once(&felder_nennung(self.inhalt, e, n)));
        };
        let regel = self.nur_nach_regel(&n.kennung);
        let gruppe = m.nennungen.first().cloned().unwrap_or_default();
        if let Some(p) = self.gruppen.get(&(gruppe.clone(), regel)) {
            return Ok(*p);
        }
        // Personen, unter denen die Gruppe hier schon steht
        let mut da: BTreeSet<i64> = BTreeSet::new();
        for k in &m.nennungen {
            if let Some(e) = self.ereignisse.get(k) {
                da.insert(self.person_des_ereignisses(*e)?);
            }
        }
        let mut person = None;
        if let Some(v) = &m.person
            && !m.nennungen.iter().any(|k| self.vorher.contains(k))
            // wer nur nach Regel dabei ist, folgt der Zuordnung nicht
            && (!regel || !m.bestaetigt)
        {
            person = self.zugeordnete(v, &gruppe, regel)?;
        }
        if person.is_none() && da.len() == 1 {
            let p = *da.first().expect("eben gezählt");
            if !regel || !self.aus_anderer_quelle(p)? {
                person = Some(p);
            }
        }
        let person = match person {
            Some(p) => p,
            None => {
                let staende = self.staende_der_gruppe(m, regel && !da.is_empty());
                let p = self.person_neu(staende.iter())?;
                for v in &m.nicht {
                    if let [x] = personen_zu_kennung(&self.s.tx, &v.kennung)?.as_slice() {
                        self.verschieden(p, x.id)?;
                    }
                }
                p
            }
        };
        self.gruppen.insert((gruppe, regel), person);
        Ok(person)
    }

    /// Felder der Nennungen einer Gruppe in der Reihenfolge der Datei.
    fn staende_der_gruppe(&self, m: &Mensch, nur_regel: bool) -> Vec<Felder> {
        self.inhalt
            .eintraege
            .iter()
            .flat_map(|e| e.personen.iter().map(move |n| (e, n)))
            .filter(|(_, n)| m.nennungen.contains(&n.kennung))
            .filter(|(_, n)| !nur_regel || self.nur_nach_regel(&n.kennung))
            .map(|(e, n)| felder_nennung(self.inhalt, e, n))
            .collect()
    }

    /// Die Person hier, der die Gruppe im Lesepult zugeordnet ist. Nicht eindeutig oder
    /// inzwischen anders benannt: fragen.
    fn zugeordnete(&self, v: &Verweis, gruppe: &str, regel: bool) -> Result<Option<i64>> {
        let ziele = personen_zu_kennung(&self.s.tx, &v.kennung)?;
        if let [p] = ziele.as_slice()
            && !regel
            && name_passt(p, &v.name)
        {
            return Ok(Some(p.id));
        }
        let ids: Vec<i64> = ziele.iter().map(|p| p.id).collect();
        self.frage(
            FrageArt::Person,
            gruppe,
            json!({ "nennung": gruppe, "name": v.name, "kandidaten": ids }),
        )?;
        Ok(None)
    }

    fn person_neu<'f>(&self, staende: impl Iterator<Item = &'f Felder> + Clone) -> Result<i64> {
        let (vorname, nachname) = name_aus(staende);
        let p = self.s.person_anlegen(&NeuePerson {
            vorname,
            nachname,
            ..Default::default()
        })?;
        Ok(p.0)
    }

    fn verschieden(&self, x: i64, y: i64) -> Result<()> {
        if x != y {
            self.s.tx.execute(
                "INSERT OR IGNORE INTO personen_verschieden (a, b) VALUES (?1, ?2)",
                [x.min(y), x.max(y)],
            )?;
        }
        Ok(())
    }

    /// Vergleicht einen bekannten Eintrag und gibt neu eingetragene Nennungen zurück.
    fn abgleichen(
        &mut self,
        e: &'a Eintrag,
        platz: usize,
        neu: &Felder,
        alt: &BekannterEintrag,
    ) -> Result<Vec<&'a str>> {
        let Some(fid) = alt.fundstelle else {
            // hier gelöscht: bleibt gelöscht; nur eine Änderung im Lesepult ist eine Frage wert
            let nennungen: Vec<Felder> = e
                .personen
                .iter()
                .map(|n| felder_nennung(self.inhalt, e, n))
                .collect();
            let zeilen: Vec<Felder> = zeilen::aus_eintrag(self.inhalt, e)
                .into_iter()
                .map(|z| z.felder)
                .collect();
            let abdruck = pruefsumme(&json!([neu, nennungen, zeilen]));
            let schon_beantwortet = alt.stand.get(GELOESCHT) == Some(&abdruck);
            if !schon_beantwortet && self.eintrag_anders(e, neu, alt) {
                self.frage(
                    FrageArt::EintragGeloescht,
                    &e.kennung,
                    json!({ "angabe": neu.get("angabe"), "art": e.art, "abdruck": abdruck }),
                )?;
            }
            return Ok(Vec::new());
        };
        let hier = eintrag_hier(&self.s.tx, fid)?;
        let mut stand = neu.clone();
        let mut geaendert = false;
        for feld in FELDER_EINTRAG {
            let (a, h, n) = (alt.stand.get(feld), hier.get(feld), neu.get(feld));
            match vergleichen(a, h, n) {
                Fall::Bleibt => {}
                Fall::Uebernehmen => {
                    eintrag_feld_schreiben(self.s, fid, feld, n.map(String::as_str))?;
                    geaendert = true;
                }
                // nur der Fundort zum Anzeigen: Wer ihn hier benannt hat („Nr. 12“), behält ihn
                Fall::Fragen if feld == "angabe" => {}
                Fall::Fragen => {
                    self.feld_fragen("eintrag", &e.kennung, feld, a, h, n)?;
                    stand.remove(feld);
                    if let Some(a) = a {
                        stand.insert(feld.into(), a.clone());
                    }
                }
            }
        }
        geaendert |= alt.stand.get("werte") != neu.get("werte");
        self.eintrag_merken(e, platz, Some(fid), &stand)?;
        geaendert |= self.kopf_schreiben(e, platz, fid)?;
        let mut neue = Vec::new();
        for (i, n) in e.personen.iter().enumerate() {
            match alt.nennungen.iter().find(|a| a.kennung == n.kennung) {
                None => {
                    self.nennung_eintragen(e, n, i, fid)?;
                    neue.push(n.kennung.as_str());
                    geaendert = true;
                }
                Some(a) => geaendert |= self.nennung_abgleichen(e, n, a)?,
            }
        }
        geaendert |= self.umordnen(e, alt)?;
        geaendert |= self.zeilen_abgleichen(e, fid, alt)?;
        haeuser_der_nennungen(self.s, fid)?;
        for a in &alt.nennungen {
            let fehlt = !e.personen.iter().any(|n| n.kennung == a.kennung)
                && !e.ungeklaert.contains(&a.kennung);
            if fehlt {
                match a.ereignis {
                    None => {
                        self.s.tx.execute(
                            "DELETE FROM lesepult_nennungen WHERE kennung = ?1",
                            [&a.kennung],
                        )?;
                    }
                    Some(_) if !a.entfallen => self.frage(
                        FrageArt::NennungEntfallen,
                        &a.kennung,
                        json!({ "nennung": a.kennung, "geschrieben": a.stand.get("geschrieben") }),
                    )?,
                    Some(_) => {}
                }
            }
        }
        self.bericht.geaendert += usize::from(geaendert);
        Ok(neue)
    }

    fn eintrag_anders(&self, e: &Eintrag, neu: &Felder, alt: &BekannterEintrag) -> bool {
        let mut bisher = alt.stand.clone();
        bisher.remove(GELOESCHT);
        let zeilen = zeilen::aus_eintrag(self.inhalt, e);
        *neu != bisher
            || zeilen.len() != alt.zeilen.len()
            || zeilen.iter().any(|z| {
                alt.zeilen
                    .iter()
                    .find(|a| a.kennung == z.kennung)
                    .is_none_or(|a| a.stand != z.felder)
            })
            || e.personen.len() != alt.nennungen.len()
            || e.personen.iter().any(|n| {
                alt.nennungen
                    .iter()
                    .find(|a| a.kennung == n.kennung)
                    .is_none_or(|a| a.stand != felder_nennung(self.inhalt, e, n))
            })
    }

    fn feld_fragen(
        &self,
        an: &str,
        kennung: &str,
        feld: &str,
        bisher: Option<&String>,
        hier: Option<&String>,
        lesepult: Option<&String>,
    ) -> Result<()> {
        self.frage(
            FrageArt::Feld,
            &format!("{kennung}/{feld}"),
            json!({
                "an": an, "kennung": kennung, "feld": feld,
                "bisher": bisher, "hier": hier, "lesepult": lesepult,
            }),
        )
    }

    fn nennung_abgleichen(
        &mut self,
        e: &Eintrag,
        n: &Nennung,
        alt: &BekannteNennung,
    ) -> Result<bool> {
        let neu = felder_nennung(self.inhalt, e, n);
        let Some(eid) = alt.ereignis else {
            if neu != alt.stand {
                self.frage(
                    FrageArt::NennungGeloescht,
                    &n.kennung,
                    json!({
                        "nennung": n.kennung, "geschrieben": n.geschrieben,
                        "rolle": rolle_dort(n),
                        "neu": als_text(&neu),
                    }),
                )?;
            }
            return Ok(false);
        };
        let hier = nennung_hier(&self.s.tx, eid, &alt.stand)?;
        let mut stand = neu.clone();
        let mut geaendert = false;
        for feld in FELDER_NENNUNG {
            let (a, h, w) = (alt.stand.get(feld), hier.get(feld), neu.get(feld));
            match vergleichen(a, h, w) {
                Fall::Bleibt => {}
                Fall::Uebernehmen => {
                    nennung_feld_schreiben(self.s, eid, feld, w.map(String::as_str))?;
                    geaendert = true;
                }
                Fall::Fragen => {
                    self.feld_fragen("nennung", &n.kennung, feld, a, h, w)?;
                    stand.remove(feld);
                    if let Some(a) = a {
                        stand.insert(feld.into(), a.clone());
                    }
                }
            }
        }
        geaendert |= self.s.tx.execute(
            "UPDATE lesepult_nennungen SET wohnt = ?1, namenshilfe = ?2, entfallen = 0, stand = ?3 \
             WHERE kennung = ?4 AND (wohnt != ?1 OR namenshilfe != ?2 OR entfallen != 0 OR stand != ?3)",
            params![n.wohnt, n.namenshilfe, als_text(&stand), n.kennung],
        )? > 0;
        Ok(geaendert)
    }

    /// Eine neue Reihenfolge der Personen im Lesepult gilt auch hier, solange sie hier niemand
    /// geändert hat: „gemeinsam“ und „danach“ beziehen sich auf die Person davor.
    fn umordnen(&self, e: &Eintrag, alt: &BekannterEintrag) -> Result<bool> {
        let mut bisher: Vec<&BekannteNennung> = alt.nennungen.iter().collect();
        bisher.sort_by_key(|n| n.platz);
        let mut plaetze = Vec::new();
        for id in bisher.iter().filter_map(|n| n.ereignis) {
            let platz: Option<i64> =
                self.s
                    .tx
                    .query_row("SELECT reihenfolge FROM events WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })?;
            plaetze.push((platz, id));
        }
        let hier_gleich = plaetze.is_sorted();
        let mut geaendert = false;
        for (i, n) in e.personen.iter().enumerate() {
            self.s.tx.execute(
                "UPDATE lesepult_nennungen SET platz = ?1 WHERE kennung = ?2",
                params![i as i64, n.kennung],
            )?;
            if hier_gleich && let Some(id) = self.ereignisse.get(&n.kennung) {
                geaendert |= self.s.tx.execute(
                    "UPDATE events SET reihenfolge = ?1 WHERE id = ?2 AND reihenfolge IS NOT ?1",
                    params![i as i64 + 1, id],
                )? > 0;
            }
        }
        Ok(geaendert)
    }

    fn zeilen_abgleichen(&self, e: &Eintrag, fid: i64, alt: &BekannterEintrag) -> Result<bool> {
        let da = zeilen::aus_eintrag(self.inhalt, e);
        let mut geaendert = false;
        for z in &da {
            let Some(a) = alt.zeilen.iter().find(|a| a.kennung == z.kennung) else {
                if !z.ist_leer() {
                    zeilen::eintragen(self.s, &e.kennung, fid, z)?;
                    geaendert = true;
                }
                continue;
            };
            let Some(id) = a.gebaeude else {
                if z.felder != a.stand {
                    self.frage(
                        FrageArt::GebaeudeGeloescht,
                        &z.kennung,
                        json!({
                            "gebaeude": z.felder.get("gebaeude"), "wert": z.felder.get("wert"),
                            "neu": als_text(&z.felder),
                        }),
                    )?;
                }
                continue;
            };
            let hier = zeilen::hier(&self.s.tx, id, &a.stand)?;
            let mut stand = z.felder.clone();
            for feld in FELDER_ZEILE {
                let (b, h, w) = (a.stand.get(feld), hier.get(feld), z.felder.get(feld));
                match vergleichen(b, h, w) {
                    Fall::Bleibt => {}
                    Fall::Uebernehmen => {
                        zeilen::feld_schreiben(self.s, id, feld, w.map(String::as_str))?;
                        geaendert = true;
                    }
                    Fall::Fragen => {
                        self.feld_fragen("gebaeude", &z.kennung, feld, b, h, w)?;
                        stand.remove(feld);
                        if let Some(b) = b {
                            stand.insert(feld.into(), b.clone());
                        }
                    }
                }
            }
            self.s.tx.execute(
                "UPDATE lesepult_zeilen SET entfallen = 0, stand = ?1 WHERE kennung = ?2",
                params![als_text(&stand), z.kennung],
            )?;
        }
        for a in &alt.zeilen {
            if da.iter().any(|z| z.kennung == a.kennung) {
                continue;
            }
            if a.gebaeude.is_none() {
                self.s.tx.execute(
                    "DELETE FROM lesepult_zeilen WHERE kennung = ?1",
                    [&a.kennung],
                )?;
            } else if !a.entfallen {
                self.frage(
                    FrageArt::GebaeudeEntfallen,
                    &a.kennung,
                    json!({ "gebaeude": a.stand.get("gebaeude"), "wert": a.stand.get("wert") }),
                )?;
            }
        }
        Ok(geaendert)
    }

    /// Bekannte Einträge, die in der Datei fehlen, obwohl ihre Seite gelesen wurde.
    fn entfallene(&self, alte: &[BekannterEintrag]) -> Result<()> {
        let da: HashSet<&str> = self
            .inhalt
            .eintraege
            .iter()
            .map(|e| e.kennung.as_str())
            .collect();
        for e in alte.iter().filter(|e| !da.contains(e.kennung.as_str())) {
            let im_umfang = self
                .inhalt
                .umfang
                .as_ref()
                .is_none_or(|u| u.contains(&e.band));
            let gelesen = !self
                .inhalt
                .nicht_gelesen
                .iter()
                .any(|n| n.band == e.band && n.seite.as_ref().is_none_or(|s| *s == e.seite));
            if !im_umfang || !gelesen || e.entfallen {
                continue;
            }
            if e.fundstelle.is_none() {
                self.s.tx.execute(
                    "DELETE FROM lesepult_eintraege WHERE kennung = ?1",
                    [&e.kennung],
                )?;
                continue;
            }
            self.frage(
                FrageArt::EintragEntfallen,
                &e.kennung,
                json!({ "angabe": e.stand.get("angabe"), "art": e.stand.get("art") }),
            )?;
        }
        Ok(())
    }

    /// Trägt Vater und Mutter neuer Nennungen an der Person ein, wenn dort noch nichts steht.
    fn eltern(&self, neue: &HashSet<&str>) -> Result<()> {
        for n in self.inhalt.eintraege.iter().flat_map(|e| &e.personen) {
            let Some(kind) = self.ereignisse.get(&n.kennung) else {
                continue;
            };
            for (elternteil, spalte) in [(&n.vater, "vater"), (&n.mutter, "mutter")] {
                let Some(teil) = elternteil else { continue };
                let Some(ereignis) = self.ereignisse.get(teil) else {
                    continue;
                };
                if !neue.contains(n.kennung.as_str()) && !neue.contains(teil.as_str()) {
                    continue;
                }
                let (kind, teil) = (
                    self.person_des_ereignisses(*kind)?,
                    self.person_des_ereignisses(*ereignis)?,
                );
                let gesetzt = self.s.tx.execute(
                    &format!(
                        "UPDATE persons SET {spalte}_id = ?1 WHERE id = ?2 AND {spalte}_id IS NULL \
                         AND ?1 != ?2 AND NOT EXISTS (SELECT 1 FROM persons x WHERE x.id = ?1 \
                         AND (x.vater_id = ?2 OR x.mutter_id = ?2))"
                    ),
                    [teil, kind],
                )?;
                if gesetzt > 0 {
                    self.s.tx.execute(
                        &format!(
                            "UPDATE lesepult_nennungen SET {spalte}_gesetzt = 1 WHERE kennung = ?1"
                        ),
                        [&n.kennung],
                    )?;
                }
            }
        }
        Ok(())
    }

    fn ehepaare(&self) -> Result<()> {
        for e in &self.inhalt.eintraege {
            for n in &e.personen {
                if let Some(x) = self.ereignisse.get(&n.kennung) {
                    self.s
                        .tx
                        .execute("DELETE FROM ehepaare WHERE a = ?1 OR b = ?1", [x])?;
                }
            }
        }
        for (x, y) in &self.inhalt.ehepaare {
            if let (Some(&x), Some(&y)) = (self.ereignisse.get(x), self.ereignisse.get(y))
                && x != y
            {
                self.s.tx.execute(
                    "INSERT OR IGNORE INTO ehepaare (a, b) VALUES (?1, ?2)",
                    [x.min(y), x.max(y)],
                )?;
            }
        }
        Ok(())
    }

    fn verschiedene(&self, neue: &HashSet<&str>) -> Result<()> {
        for (x, y) in &self.inhalt.verschieden {
            if !neue.contains(x.as_str()) && !neue.contains(y.as_str()) {
                continue;
            }
            if let (Some(x), Some(y)) = (self.ereignisse.get(x), self.ereignisse.get(y)) {
                let (x, y) = (
                    self.person_des_ereignisses(*x)?,
                    self.person_des_ereignisses(*y)?,
                );
                self.verschieden(x, y)?;
            }
        }
        Ok(())
    }

    /// Personen, die nur aus diesem Lesepult-Projekt bekannt sind, mit dem Namen, den ihre
    /// Nennungen ergeben.
    fn namen(&self) -> Result<BTreeMap<i64, (String, String)>> {
        let mut stmt = self.s.tx.prepare(
            "SELECT e.person_id, n.stand FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
             JOIN lesepult_eintraege l ON l.kennung = n.eintrag WHERE l.herkunft = ?1 \
             ORDER BY l.platz, e.reihenfolge, e.id",
        )?;
        let mut staende: BTreeMap<i64, Vec<Felder>> = BTreeMap::new();
        let mut zeilen = stmt.query([self.herkunft])?;
        while let Some(z) = zeilen.next()? {
            staende
                .entry(z.get(0)?)
                .or_default()
                .push(aus_text(&z.get::<_, String>(1)?));
        }
        let mut aus = BTreeMap::new();
        for (p, f) in staende {
            if !self.aus_anderer_quelle(p)? {
                aus.insert(p, name_aus(f.iter()));
            }
        }
        Ok(aus)
    }

    /// Ein im Lesepult berichtigter Name kommt nach, solange ihn hier niemand geändert hat. Wer
    /// hier schon anders heißt, behält den Namen: Unter welchem Namen eine Person steht,
    /// entscheidet die Hausgeschichte.
    fn namen_nachfuehren(&self, vorher: &BTreeMap<i64, (String, String)>) -> Result<()> {
        for (p, (vor, nach)) in self.namen()? {
            let Some((alt_vor, alt_nach)) = vorher.get(&p) else {
                continue;
            };
            self.s.tx.execute(
                "UPDATE persons SET vorname = ?1, nachname = ?2 \
                 WHERE id = ?3 AND vorname = ?4 AND nachname = ?5",
                params![vor, nach, p, alt_vor, alt_nach],
            )?;
        }
        Ok(())
    }
}
