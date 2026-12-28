//! Eine Quelle von hier ohne Foto ans Lesepult ausleihen, damit dort Abkürzungen geklärt werden,
//! und die geklärten Namen und Berufe zurücknehmen.
//!
//! Entwurf: `docs/superpowers/specs/2026-12-27-abschriften-ins-lesepult-design.md`. Zurück kommt
//! nur, was an einer mitgegebenen Kennung hängt; neu angelegt wird nie etwas. Häuser, Daten,
//! Rollen, Gebäude und Zusammenführungen bleiben, wie sie hier sind.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::datei::{Nennung, Uebergabe};
use super::projekte::Lage;
use crate::schreiben::Schreiber;
use crate::{Fehler, Projekt, Result};

/// Damit endet die Kennung jeder Ausleihe. Daran ist eine Rückgabe auch dann zu erkennen, wenn
/// die Projektdatei von der Ausleihe nichts (mehr) weiß; eingelesen stünde sonst alles doppelt da.
const ZEICHEN: &str = "1e14e0e0";
/// So viele Fundstellen stehen auf einer Seite im Lesepult.
const JE_SEITE: usize = 40;

/// Was ausgeliehen wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ausgeliehen {
    pub titel: String,
    pub fundstellen: usize,
    pub nennungen: usize,
}

/// „Gg.“ → „Georg“, bei so vielen Personen (Beruf: Nennungen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aenderung {
    pub feld: &'static str,
    pub alt: String,
    pub neu: String,
    pub anzahl: usize,
}

/// Was eine Rückgabe ändert (oder ändern würde).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rueckgabe {
    pub titel: String,
    /// Häufigste zuerst.
    pub aenderungen: Vec<Aenderung>,
    /// Bleibt, wie es hier ist, weil es hier inzwischen geändert wurde oder das Lesepult dieselbe
    /// Person verschieden nennt. Je eine Zeile zum Anzeigen.
    pub behalten: Vec<String>,
    /// Angaben, die im Lesepult noch offen sind.
    pub offen: usize,
    /// Einträge und Nennungen, die es hier nicht gibt. Sie werden nicht angelegt.
    pub unbekannt: usize,
}

pub(super) fn ist_ausleihe(herkunft: &str) -> bool {
    herkunft.ends_with(ZEICHEN)
}

struct Person {
    kennung: String,
    ereignis: i64,
    rolle: String,
    vorname: String,
    nachname: String,
    beruf: String,
}

struct Stelle {
    kennung: String,
    /// `id` in der Seitendatei.
    id: String,
    angabe: String,
    haus: Option<String>,
    /// Frühestes Jahr der Nennungen, nur damit das Lesepult nicht danach fragt.
    jahr: Option<i32>,
    zeilen: Vec<String>,
    personen: Vec<Person>,
}

fn neue_kennung(s: &Schreiber) -> Result<String> {
    Ok(s.tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

/// Die Fundstellen einer Quelle mit Personen; ohne Unbestätigtes einer KI und ohne das, was
/// selbst aus dem Lesepult kommt.
fn stellen(s: &Schreiber, quelle: i64) -> Result<Vec<Stelle>> {
    type Kopf = (i64, String, Option<String>, Option<String>, Option<i32>);
    let koepfe: Vec<Kopf> =
        s.tx.prepare(
            "SELECT c.id, c.angabe, h.hausnummer, c.originaltext, \
             (SELECT min(e.jahr) FROM events e JOIN event_citations ec ON ec.event_id = e.id \
              WHERE ec.citation_id = c.id) FROM citations c \
             LEFT JOIN houses h ON h.id = c.haus_id WHERE c.source_id = ?1 \
             AND (c.durchgang_id IS NULL OR c.status = 'ok') \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen) ORDER BY c.zeilen_von, c.id",
        )?
        .query_map([quelle], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut lesen = s.tx.prepare(
        "SELECT e.id, e.typ, p.vorname, p.nachname, coalesce(e.beruf, '') FROM events e \
         JOIN event_citations ec ON ec.event_id = e.id JOIN persons p ON p.id = e.person_id \
         WHERE ec.citation_id = ?1 ORDER BY e.reihenfolge, e.id",
    )?;
    let mut aus = Vec::new();
    for (id, angabe, haus, text, jahr) in koepfe {
        let mut personen: Vec<Person> = lesen
            .query_map([id], |r| {
                Ok(Person {
                    kennung: String::new(),
                    ereignis: r.get(0)?,
                    rolle: r.get(1)?,
                    vorname: r.get(2)?,
                    nachname: r.get(3)?,
                    beruf: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        if personen.is_empty() {
            continue;
        }
        for p in &mut personen {
            p.kennung = neue_kennung(s)?;
        }
        let mut zeilen: Vec<String> = text
            .as_deref()
            .unwrap_or_default()
            .lines()
            .map(|z| z.trim_end().to_string())
            .filter(|z| !z.is_empty())
            .collect();
        if zeilen.is_empty() {
            // ohne Wortlaut wenigstens die Namen
            zeilen = personen.iter().map(name_und_beruf).collect();
        }
        let kennung = neue_kennung(s)?;
        aus.push(Stelle {
            id: format!("e-{}", &kennung[..8]),
            kennung,
            angabe,
            haus,
            jahr,
            zeilen,
            personen,
        });
    }
    Ok(aus)
}

fn name_und_beruf(p: &Person) -> String {
    let name = ganz(&p.vorname, &p.nachname);
    if p.beruf.is_empty() {
        name
    } else {
        format!("{name}, {}", p.beruf)
    }
}

fn ganz(vorname: &str, nachname: &str) -> String {
    format!("{vorname} {nachname}").trim().to_string()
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

/// Alle Dateien der Projektdatei des Lesepults (`.lesepult`, Aufbau 1) mit Namen und Inhalt.
fn dateien(herkunft: &str, titel: &str, stellen: &[Stelle]) -> Vec<(String, Value)> {
    let ordner = ordnername(titel);
    let ganzer = format!("{titel} (ausgeliehen)");
    let mut aus = vec![(
        "Abschrift/projekt.json".to_string(),
        json!({ "titel": ganzer, "muster": "frei", "zusaetze": ["eintraege", "hausgeschichte"] }),
    )];
    let mut kennungen = Map::new();
    let seiten = stellen.chunks(JE_SEITE);
    let zahl = seiten.len();
    for (i, teil) in seiten.enumerate() {
        let rel = format!("{ordner}/Teil {:03}.json", i + 1);
        let (mut zeilen, mut eintraege) = (Vec::new(), Vec::new());
        let mut bekannt = Map::new();
        for (nr, s) in teil.iter().enumerate() {
            let erste = zeilen.len() + 1;
            for text in &s.zeilen {
                zeilen.push(json!({ "n": zeilen.len() + 1, "text": text }));
            }
            let bemerkung = match &s.haus {
                Some(h) => format!("{} · Haus {h}", s.angabe),
                None => s.angabe.clone(),
            };
            let personen: Vec<Value> = s
                .personen
                .iter()
                .map(|p| {
                    let mut o = Map::new();
                    o.insert("rolle".into(), json!(p.rolle));
                    for (feld, wert) in [
                        ("vorname", &p.vorname),
                        ("name", &p.nachname),
                        ("beruf", &p.beruf),
                    ] {
                        if !wert.is_empty() {
                            o.insert(feld.into(), json!(wert));
                        }
                    }
                    Value::Object(o)
                })
                .collect();
            // ohne Hausnummer: Das Haus steht hier fest, das Lesepult soll nicht danach fragen
            eintraege.push(json!({
                "id": s.id, "nr": nr + 1, "art": "Notiz",
                "zeilen": (erste..=zeilen.len()).collect::<Vec<_>>(),
                "datum": s.jahr.map(|j| format!("{j:04}")), "hausnummer": null, "personen": personen,
                "bemerkung": bemerkung,
            }));
            let nennungen: Vec<Value> = s
                .personen
                .iter()
                .map(|p| {
                    json!({ "kennung": p.kennung, "rolle": p.rolle,
                            "geschrieben": ganz(&p.vorname, &p.nachname) })
                })
                .collect();
            bekannt.insert(
                s.id.clone(),
                json!({ "kennung": s.kennung, "nennungen": nennungen }),
            );
        }
        // Notizen ohne Hausnummer bereitet das Lesepult nur auf, wenn es jemand gesagt hat.
        // Wo hier kein Jahr steht, soll es auch nicht danach fragen.
        let antwort = |s: &Stelle, feld: &str, wert: &str, art: &str| json!({ "eintrag": s.id, "feld": feld, "wert": wert, "art": art, "geschrieben": "" });
        let mut antworten = Vec::new();
        for s in teil {
            antworten.push(antwort(s, "aufnahme", "ja", "bestaetigt"));
            if s.jahr.is_none() {
                antworten.push(antwort(s, "datum", "", "abgelehnt"));
            }
        }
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
        json!({ "format": 1, "titel": ganzer, "ordner": ordner, "seiten": zahl,
                "fotos": 0, "fotos_fehlen": 0 }),
    ));
    aus
}

/// Schreibt neben dem Ziel und benennt um: Es gibt die Datei ganz oder gar nicht.
fn packen(ziel: &Path, dateien: &[(String, Value)]) -> std::io::Result<()> {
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

/// Kennung, Stand hier und geklärter Wert eines Namensteils.
type Geklaert<'a> = (&'a str, &'a Hier, String);

/// Eine zurückgegebene Nennung, wie sie hier steht.
struct Hier {
    ereignis: i64,
    person: i64,
    /// Ausgegeben oder zuletzt zurückgenommen, dann heute hier: Vorname, Nachname, Beruf.
    basis: [String; 3],
    jetzt: [String; 3],
}

const FELDER: [(&str, &str); 3] = [
    ("vorname", "Vorname"),
    ("name", "Familienname"),
    ("beruf", "Beruf"),
];

fn feld_anzeige(feld: &'static str) -> &'static str {
    match feld {
        "Vorname" => tr!("Vorname", "First name"),
        "Familienname" => tr!("Familienname", "Family name"),
        "Beruf" => tr!("Beruf", "Occupation"),
        _ => feld,
    }
}

impl Aenderung {
    /// Name des Felds in der Sprache der Oberfläche.
    pub fn feld_anzeige(&self) -> &'static str {
        feld_anzeige(self.feld)
    }
}

/// Was das Lesepult zum Feld `i` sagt; `None`, solange es dort offen oder nur erschlossen ist.
fn geklaert(n: &Nennung, i: usize) -> Option<String> {
    let feld = FELDER[i].0;
    if n.pruefen.iter().any(|p| p.feld == feld) || n.erschlossen.iter().any(|e| e == feld) {
        return None;
    }
    let wert = [&n.vorname, &n.name, &n.beruf][i].as_deref()?.trim();
    (!wert.is_empty()).then(|| wert.to_string())
}

fn hier(s: &Schreiber, herkunft: &str) -> Result<HashMap<String, Option<Hier>>> {
    let liste =
        s.tx.prepare(
            "SELECT n.kennung, n.vorname, n.nachname, n.beruf, e.id, p.id, p.vorname, \
             p.nachname, coalesce(e.beruf, '') FROM ausleihe_nennungen n \
             LEFT JOIN events e ON e.id = n.event_id LEFT JOIN persons p ON p.id = e.person_id \
             WHERE n.herkunft = ?1",
        )?
        .query_map([herkunft], |r| {
            let ereignis: Option<i64> = r.get(4)?;
            // hier inzwischen gelöscht: bleibt gelöscht
            let da = match ereignis {
                None => None,
                Some(ereignis) => Some(Hier {
                    ereignis,
                    person: r.get(5)?,
                    basis: [r.get(1)?, r.get(2)?, r.get(3)?],
                    jetzt: [r.get(6)?, r.get(7)?, r.get(8)?],
                }),
            };
            Ok((r.get(0)?, da))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(liste)
}

/// Vergleicht je Feld drei Stände und schreibt, was nur im Lesepult geklärt wurde.
fn zuruecknehmen_in(s: &Schreiber, u: &Uebergabe) -> Result<Rueckgabe> {
    let herkunft = u.herkunft();
    let titel: Option<String> =
        s.tx.query_row(
            "SELECT titel FROM ausleihen WHERE herkunft = ?1",
            [herkunft],
            |r| r.get(0),
        )
        .optional()?;
    let Some(titel) = titel else {
        return Err(Fehler::Ungueltig(
            tr!(
                "Diese Ausleihe ist in dieser Projektdatei nicht bekannt.",
                "This loan is not known in this project file."
            )
            .into(),
        ));
    };
    let bekannt = hier(s, herkunft)?;
    let mut aus = Rueckgabe {
        titel,
        ..Default::default()
    };
    // Namen gehören der Person und kommen von allen ihren Nennungen: (Person, Feld) → Werte
    let mut namen: BTreeMap<(i64, usize), Vec<Geklaert>> = BTreeMap::new();
    let mut zahl: BTreeMap<(usize, String, String), usize> = BTreeMap::new();
    let merken = |kennung: &str, i: usize, wert: &str| -> Result<()> {
        let spalte = ["vorname", "nachname", "beruf"][i];
        s.tx.execute(
            &format!("UPDATE ausleihe_nennungen SET {spalte} = ?1 WHERE kennung = ?2"),
            params![wert, kennung],
        )?;
        Ok(())
    };
    for n in u.inhalt.eintraege.iter().flat_map(|e| &e.personen) {
        let h = match bekannt.get(&n.kennung) {
            None => {
                aus.unbekannt += 1;
                continue;
            }
            Some(None) => continue,
            Some(Some(h)) => h,
        };
        for i in 0..3 {
            let Some(neu) = geklaert(n, i) else {
                aus.offen += usize::from(n.pruefen.iter().any(|p| p.feld == FELDER[i].0));
                continue;
            };
            if neu == h.basis[i] {
                continue;
            }
            if i < 2 {
                namen
                    .entry((h.person, i))
                    .or_default()
                    .push((&n.kennung, h, neu));
                continue;
            }
            if h.jetzt[i] == h.basis[i] {
                s.tx.execute(
                    "UPDATE events SET beruf = ?1 WHERE id = ?2",
                    params![neu, h.ereignis],
                )?;
                // der Beruf an der Person, wenn er von dieser Nennung stammt
                s.tx.execute(
                    "UPDATE persons SET beruf = ?1 WHERE id = ?2 AND beruf = ?3",
                    params![neu, h.person, h.basis[i]],
                )?;
                *zahl
                    .entry((i, h.basis[i].clone(), neu.clone()))
                    .or_default() += 1;
            } else if h.jetzt[i] != neu {
                aus.behalten.push(trf!(
                    "Beruf von {}: hier „{}“, im Lesepult „{neu}“",
                    "Occupation of {}: here “{}”, in Lesepult “{neu}”",
                    ganz(&h.jetzt[0], &h.jetzt[1]),
                    h.jetzt[i]
                ));
            }
            merken(&n.kennung, i, &neu)?;
        }
    }
    for ((person, i), werte) in namen {
        let h = werte[0].1;
        let (jetzt, name) = (&h.jetzt[i], ganz(&h.jetzt[0], &h.jetzt[1]));
        let neu = &werte[0].2;
        let feld = feld_anzeige(FELDER[i].1);
        if werte.iter().any(|w| w.2 != *neu) {
            let mut alle: Vec<&str> = werte.iter().map(|w| w.2.as_str()).collect();
            alle.sort_unstable();
            alle.dedup();
            aus.behalten.push(trf!(
                "{feld} von {name}: im Lesepult verschieden ({})",
                "{feld} of {name}: differs in Lesepult ({})",
                alle.join(", ")
            ));
        } else if werte.iter().any(|w| w.1.basis[i] == *jetzt) {
            // was in der Quelle steht, bleibt an jeder Nennung
            s.tx.execute(
                "UPDATE events SET name_original = (SELECT trim(vorname || ' ' || nachname) \
                 FROM persons WHERE id = person_id) WHERE name_original IS NULL AND person_id = ?1",
                [person],
            )?;
            let spalte = ["vorname", "nachname"][i];
            s.tx.execute(
                &format!("UPDATE persons SET {spalte} = ?1 WHERE id = ?2"),
                params![neu, person],
            )?;
            *zahl.entry((i, jetzt.clone(), neu.clone())).or_default() += 1;
        } else if jetzt != neu {
            aus.behalten.push(trf!(
                "{feld} von {name}: hier „{jetzt}“, im Lesepult „{neu}“",
                "{feld} of {name}: here “{jetzt}”, in Lesepult “{neu}”"
            ));
        }
        for (kennung, _, wert) in &werte {
            merken(kennung, i, wert)?;
        }
    }
    aus.aenderungen = zahl
        .into_iter()
        .map(|((i, alt, neu), anzahl)| Aenderung {
            feld: FELDER[i].1,
            alt,
            neu,
            anzahl,
        })
        .collect();
    aus.aenderungen.sort_by_key(|a| std::cmp::Reverse(a.anzahl));
    s.tx.execute(
        "UPDATE ausleihen SET pruefsumme = ?1 WHERE herkunft = ?2",
        params![u.pruefsumme, herkunft],
    )?;
    Ok(aus)
}

impl Projekt {
    /// Schreibt eine Quelle als Projektdatei für das Lesepult (`.lesepult`), ohne Fotos, und merkt
    /// sich, welche Kennung zu welcher Nennung gehört. Jedes Ausleihen steht für sich.
    pub fn quelle_ausleihen(&mut self, quelle: i64, ziel: &Path) -> Result<Ausgeliehen> {
        self.transaktion(|s| {
            let titel: String =
                s.tx.query_row("SELECT titel FROM sources WHERE id = ?1", [quelle], |r| {
                    r.get(0)
                })
                .optional()?
                .ok_or_else(|| {
                    Fehler::Ungueltig(
                        tr!(
                            "Diese Quelle gibt es nicht mehr.",
                            "This source no longer exists."
                        )
                        .into(),
                    )
                })?;
            let stellen = stellen(s, quelle)?;
            if stellen.is_empty() {
                return Err(Fehler::Ungueltig(trf!(
                    "In „{titel}“ steht nichts, was im Lesepult zu klären wäre: keine Fundstelle \
                     mit Personen von hier.",
                    "“{titel}” holds nothing to resolve in Lesepult: no source entry with people \
                     from here."
                )));
            }
            let herkunft = format!("{}{ZEICHEN}", &neue_kennung(s)?[..24]);
            s.tx.execute(
                "INSERT INTO ausleihen (herkunft, source_id, titel, ausgegeben) \
                 VALUES (?1, ?2, ?3, strftime('%Y-%m-%dT%H:%M', 'now', 'localtime'))",
                params![herkunft, quelle, titel],
            )?;
            let mut merken = s.tx.prepare(
                "INSERT INTO ausleihe_nennungen \
                 (kennung, herkunft, event_id, vorname, nachname, beruf) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let mut nennungen = 0;
            for p in stellen.iter().flat_map(|x| &x.personen) {
                merken.execute(params![
                    p.kennung, herkunft, p.ereignis, p.vorname, p.nachname, p.beruf
                ])?;
                nennungen += 1;
            }
            packen(ziel, &dateien(&herkunft, &titel, &stellen)).map_err(|e| {
                Fehler::Ungueltig(trf!(
                    "{} lässt sich nicht schreiben: {e}",
                    "{} cannot be written: {e}",
                    ziel.display()
                ))
            })?;
            Ok(Ausgeliehen {
                titel,
                fundstellen: stellen.len(),
                nennungen,
            })
        })
    }

    pub(super) fn ausleihe_lage(&self, u: &Uebergabe) -> Result<Lage> {
        let da: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT pruefsumme FROM ausleihen WHERE herkunft = ?1",
                [u.herkunft()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match da {
            None => Lage::FremdeAusleihe,
            Some(Some(summe)) if summe == u.pruefsumme => Lage::Unveraendert,
            Some(_) => Lage::Rueckgabe,
        })
    }

    /// Was die Rückgabe ändern würde; geschrieben wird nichts.
    pub fn ausleihe_vorschau(&mut self, u: &Uebergabe) -> Result<Rueckgabe> {
        let s = Schreiber {
            tx: self.conn.transaction()?,
        };
        // ohne `commit` nimmt SQLite alles zurück
        zuruecknehmen_in(&s, u)
    }

    /// Übernimmt geklärte Namen und Berufe in einem Schritt.
    pub fn ausleihe_zuruecknehmen(&mut self, u: &Uebergabe) -> Result<Rueckgabe> {
        self.transaktion(|s| zuruecknehmen_in(s, u))
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::ansicht::tests::{Beispiel, beispiel};
    use crate::lesepult::datei::lesen_aus;
    use crate::lesepult::pruefsumme;

    /// Alle Dateien der geschriebenen Projektdatei.
    fn auspacken(pfad: &Path) -> BTreeMap<String, Value> {
        let mut z = zip::ZipArchive::new(File::open(pfad).unwrap()).unwrap();
        (0..z.len())
            .map(|i| {
                let mut f = z.by_index(i).unwrap();
                let mut t = String::new();
                f.read_to_string(&mut t).unwrap();
                let name = f.name().unwrap().into_owned();
                (name, serde_json::from_str(&t).unwrap())
            })
            .collect()
    }

    /// Quelle 1 ausgeliehen, und was das Lesepult daraus unverändert zurückgäbe.
    fn ausgeliehen(b: &mut Beispiel) -> (BTreeMap<String, Value>, Value) {
        ausgeliehen_von(b, 0)
    }

    fn ausgeliehen_von(b: &mut Beispiel, nr: usize) -> (BTreeMap<String, Value>, Value) {
        let ziel = b._dir.path().join("x.lesepult");
        let quelle = b.projekt.quellen_info().unwrap()[nr].id;
        let a = b.projekt.quelle_ausleihen(quelle, &ziel).unwrap();
        assert!(a.nennungen > 0);
        let d = auspacken(&ziel);
        let k = &d["Abschrift/_aufbereitung/kennungen.json"];
        let mut eintraege = Vec::new();
        for (rel, bekannt) in k["seiten"].as_object().unwrap() {
            let seite = &d[&format!("Abschrift/{rel}")];
            for e in seite["eintraege"].as_array().unwrap() {
                let b = &bekannt[e["id"].as_str().unwrap()];
                let personen: Vec<Value> = e["personen"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(b["nennungen"].as_array().unwrap())
                    .map(|(p, n)| {
                        json!({
                            "kennung": n["kennung"], "rolle": p["rolle"], "rolle_art": "sonst",
                            "vorname": p["vorname"], "name": p["name"],
                            "geschrieben": n["geschrieben"], "beruf": p["beruf"], "stand": null,
                            "herkunftsort": null, "wohnt": "ja", "vater": null, "mutter": null,
                            "erschlossen": [], "namenshilfe": false, "pruefen": [],
                        })
                    })
                    .collect();
                eintraege.push(json!({
                    "kennung": b["kennung"], "band": "x", "seite": "1", "zeilen": [1],
                    "art": "Notiz", "datum": null, "haus": null, "pruefen": [],
                    "ungeklaert": [], "personen": personen,
                }));
            }
        }
        let i = json!({
            "herkunft": k["herkunft"], "ziel": null, "titel": "x", "umfang": null,
            "nicht_gelesen": [], "zaehlungen": [], "baende": [], "eintraege": eintraege,
            "ehepaare": [], "menschen": [], "verschieden": [],
        });
        (d, i)
    }

    fn uebergabe(i: &Value) -> Uebergabe {
        let t = json!({ "format": "lesepult-aufbereitung/1", "nummer": 1,
            "erzeugt": "2027-01-10T14:05:00", "pruefsumme": pruefsumme(i), "inhalt": i });
        lesen_aus(t.to_string().as_bytes(), "x".into()).unwrap()
    }

    /// Alles außer dem, was sich eine Ausleihe merkt.
    fn stand(p: &Projekt) -> String {
        let mut e = p.exportieren("x").unwrap();
        e.erzeugt = String::new();
        crate::als_json(&e)
    }

    fn vorname(p: &Projekt, ereignis_von: &str) -> (String, Option<String>) {
        p.conn
            .query_row(
                "SELECT p.vorname, e.name_original FROM ausleihe_nennungen n \
                 JOIN events e ON e.id = n.event_id JOIN persons p ON p.id = e.person_id \
                 WHERE n.kennung = ?1",
                [ereignis_von],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    fn erste(i: &Value) -> String {
        let n = &i["eintraege"][0]["personen"][0]["kennung"];
        n.as_str().unwrap().to_string()
    }

    #[test]
    fn projektdatei_ohne_fotos_mit_kennungen() {
        let mut b = beispiel();
        let (d, i) = ausgeliehen(&mut b);
        let v = &d["lesepult.json"];
        assert_eq!(
            (v["format"].as_u64(), v["fotos"].as_u64()),
            (Some(1), Some(0))
        );
        let (rel, seite) = d
            .iter()
            .find(|(n, _)| n.ends_with("Teil 001.json") && !n.contains("_aufbereitung"))
            .unwrap();
        assert!(seite.get("bild").is_none());
        let e = &seite["eintraege"][0];
        assert_eq!(e["hausnummer"], Value::Null, "das Haus steht hier fest");
        assert!(e["bemerkung"].as_str().unwrap().contains("Haus "));
        let antworten = rel.replace("Abschrift/", "Abschrift/_aufbereitung/seiten/");
        assert_eq!(d[&antworten]["antworten"][0]["feld"], "aufnahme");
        assert!(ist_ausleihe(i["herkunft"].as_str().unwrap()));
    }

    #[test]
    fn unveraendert_zurueck_aendert_nichts() {
        let mut b = beispiel();
        let vorher = stand(&b.projekt);
        let (_, i) = ausgeliehen(&mut b);
        let u = uebergabe(&i);
        let p = &mut b.projekt;
        assert_eq!(p.lesepult_lage(&u).unwrap(), Lage::Rueckgabe);
        let r = p.ausleihe_zuruecknehmen(&u).unwrap();
        assert!(r.aenderungen.is_empty() && r.behalten.is_empty() && r.unbekannt == 0);
        assert_eq!(stand(p), vorher);
        assert_eq!(p.lesepult_lage(&u).unwrap(), Lage::Unveraendert);
    }

    #[test]
    fn geklaerter_name_kommt_zurueck_und_die_schreibung_bleibt() {
        let mut b = beispiel();
        let (_, mut i) = ausgeliehen(&mut b);
        let n = erste(&i);
        let alt = vorname(&b.projekt, &n).0;
        b.projekt
            .conn
            .execute("UPDATE events SET name_original = NULL", [])
            .unwrap();
        i["eintraege"][0]["personen"][0]["vorname"] = json!("Neuname");
        let u = uebergabe(&i);
        let p = &mut b.projekt;
        let zahl = |p: &Projekt| -> i64 {
            p.conn
                .query_row(
                    "SELECT (SELECT count(*) FROM persons) + (SELECT count(*) FROM events) \
                     + (SELECT count(*) FROM citations)",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let vorher = zahl(p);
        let v = p.ausleihe_vorschau(&u).unwrap();
        assert_eq!(vorname(p, &n).0, alt, "die Vorschau schreibt nichts");
        assert_eq!(p.lesepult_lage(&u).unwrap(), Lage::Rueckgabe);
        let r = p.ausleihe_zuruecknehmen(&u).unwrap();
        assert_eq!(r, v);
        assert_eq!(
            r.aenderungen,
            [Aenderung {
                feld: "Vorname",
                alt: alt.clone(),
                neu: "Neuname".into(),
                anzahl: 1
            }]
        );
        let (neu, original) = vorname(p, &n);
        assert_eq!(neu, "Neuname");
        assert!(original.unwrap().starts_with(&alt));
        assert_eq!(zahl(p), vorher, "nichts doppelt");
        // dieselbe Angabe noch einmal, in einer neuen Datei
        i["titel"] = json!("y");
        let r = p.ausleihe_zuruecknehmen(&uebergabe(&i)).unwrap();
        assert!(r.aenderungen.is_empty() && r.behalten.is_empty());
    }

    #[test]
    fn hier_geaendertes_bleibt() {
        let mut b = beispiel();
        let (_, mut i) = ausgeliehen(&mut b);
        let n = erste(&i);
        let p = &mut b.projekt;
        p.conn
            .execute("UPDATE persons SET vorname = 'Hierher'", [])
            .unwrap();
        i["eintraege"][0]["personen"][0]["vorname"] = json!("Dorthin");
        let r = p.ausleihe_zuruecknehmen(&uebergabe(&i)).unwrap();
        assert!(r.aenderungen.is_empty());
        assert_eq!(r.behalten.len(), 1);
        assert_eq!(vorname(p, &n).0, "Hierher");
        // einmal genannt genügt
        i["titel"] = json!("y");
        let r = p.ausleihe_zuruecknehmen(&uebergabe(&i)).unwrap();
        assert!(r.behalten.is_empty());
    }

    #[test]
    fn offenes_und_unbekanntes_aendert_nichts() {
        let mut b = beispiel();
        let vorher = stand(&b.projekt);
        let (_, mut i) = ausgeliehen(&mut b);
        let person = &mut i["eintraege"][0]["personen"][0];
        person["vorname"] = json!("Vielleicht");
        person["pruefen"] = json!([{ "feld": "vorname", "grund": "mehrdeutig" }]);
        let mut fremd = person.clone();
        fremd["kennung"] = json!("0".repeat(32));
        i["eintraege"][0]["personen"]
            .as_array_mut()
            .unwrap()
            .push(fremd);
        let r = b.projekt.ausleihe_zuruecknehmen(&uebergabe(&i)).unwrap();
        assert_eq!((r.offen, r.unbekannt, r.aenderungen.len()), (1, 1, 0));
        assert_eq!(stand(&b.projekt), vorher);
    }

    #[test]
    fn verschieden_geklaerte_person_bleibt() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        // eine Person mit zwei Nennungen in dieser Quelle
        let quelle = p.quellen_info().unwrap()[1].id;
        let paar: Vec<i64> = p
            .conn
            .prepare(
                "SELECT e.id FROM events e JOIN event_citations ec ON ec.event_id = e.id \
                 JOIN citations c ON c.id = ec.citation_id WHERE c.source_id = ?1 \
                 ORDER BY c.zeilen_von, e.reihenfolge LIMIT 2",
            )
            .unwrap()
            .query_map([quelle], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(paar.len(), 2, "Beispiel ohne zwei Nennungen");
        p.conn
            .execute(
                "UPDATE events SET person_id = (SELECT person_id FROM events WHERE id = ?1) \
                 WHERE id = ?2",
                params![paar[0], paar[1]],
            )
            .unwrap();
        let (_, mut i) = ausgeliehen_von(&mut b, 1);
        let mut n = 0;
        for e in i["eintraege"].as_array_mut().unwrap() {
            for x in e["personen"].as_array_mut().unwrap() {
                x["vorname"] = json!(["Eins", "Zwei"][n % 2]);
                n += 1;
            }
        }
        let vorher = stand(&b.projekt);
        let r = b.projekt.ausleihe_zuruecknehmen(&uebergabe(&i)).unwrap();
        assert_eq!(r.behalten.len(), 1, "{r:?}");
        assert!(r.behalten[0].contains("Eins, Zwei"));
        if r.aenderungen.is_empty() {
            assert_eq!(stand(&b.projekt), vorher);
        }
    }

    #[test]
    fn eine_ausleihe_wird_nie_eingelesen() {
        let mut b = beispiel();
        let (_, i) = ausgeliehen(&mut b);
        let u = uebergabe(&i);
        assert!(b.projekt.lesepult_uebernehmen(&u, None).is_err());
        let anderes = beispiel();
        assert_eq!(
            anderes.projekt.lesepult_lage(&u).unwrap(),
            Lage::FremdeAusleihe
        );
    }

    #[test]
    fn gescheitertes_schreiben_merkt_sich_nichts() {
        let mut b = beispiel();
        let quelle = b.projekt.quellen_info().unwrap()[0].id;
        let ziel = b._dir.path().join("gibt/es/nicht.lesepult");
        assert!(b.projekt.quelle_ausleihen(quelle, &ziel).is_err());
        let n: i64 = b
            .projekt
            .conn
            .query_row("SELECT count(*) FROM ausleihen", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
