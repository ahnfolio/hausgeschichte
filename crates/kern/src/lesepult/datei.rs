//! Die Datei selbst: finden, lesen, Prüfsumme.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

const FORMAT: &str = "lesepult-aufbereitung/1";
const ENDUNG: &str = ".aufbereitung.json";

/// Warum sich eine Übergabedatei nicht lesen ließ.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum Lesefehler {
    /// Abgeschnitten oder Prüfsumme falsch: Eine Datei aus der Cloud kann kurz unvollständig
    /// sein, später noch einmal versuchen.
    #[error("{}", trf!("Die Übergabedatei {0} ist unvollständig oder beschädigt.", "The handover file {0} is incomplete or damaged.", .0))]
    Unvollstaendig(String),
    #[error("{}", trf!("Die Übergabedatei {0} hat ein Format, das dieses Programm nicht kennt ({1}). Bitte \
         Hausgeschichte aktualisieren.", "The handover file {0} has a format that this program does not know ({1}). Please update Hausgeschichte.", .0, .1))]
    Format(String, String),
    #[error("{}", trf!("Die Übergabedatei {0} lässt sich nicht lesen: {1}", "The handover file {0} cannot be read: {1}", .0, .1))]
    Datei(String, String),
}

/// Eine gelesene Datei mit geprüfter Prüfsumme.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Uebergabe {
    pub nummer: i64,
    pub erzeugt: String,
    pub pruefsumme: String,
    pub(super) inhalt: Inhalt,
}

impl Uebergabe {
    /// Kennung des Lesepult-Projekts.
    pub fn herkunft(&self) -> &str {
        &self.inhalt.herkunft
    }

    pub fn titel(&self) -> &str {
        &self.inhalt.titel
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Inhalt {
    pub herkunft: String,
    pub ziel: Option<String>,
    pub titel: String,
    pub umfang: Option<Vec<String>>,
    pub nicht_gelesen: Vec<NichtGelesen>,
    pub zaehlungen: Vec<DateiZaehlung>,
    pub baende: Vec<Band>,
    pub eintraege: Vec<Eintrag>,
    pub ehepaare: Vec<(String, String)>,
    pub menschen: Vec<Mensch>,
    pub verschieden: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct NichtGelesen {
    pub band: String,
    pub seite: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct DateiZaehlung {
    pub name: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Band {
    pub band: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Eintrag {
    pub kennung: String,
    pub band: String,
    pub seite: String,
    pub zeilen: Vec<i64>,
    pub art: String,
    pub datum: Option<String>,
    pub haus: Option<Haus>,
    pub pruefen: Vec<Pruefen>,
    pub ungeklaert: Vec<String>,
    pub personen: Vec<Nennung>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Haus {
    pub nummer: String,
    pub vermutet: bool,
    pub grund: Option<String>,
    pub zaehlung: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Pruefen {
    pub feld: String,
    pub grund: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Nennung {
    pub kennung: String,
    pub rolle: String,
    pub rolle_art: String,
    pub vorname: Option<String>,
    pub name: Option<String>,
    pub geschrieben: Option<String>,
    pub beruf: Option<String>,
    pub stand: Option<String>,
    pub herkunftsort: Option<String>,
    pub wohnt: String,
    pub vater: Option<String>,
    pub mutter: Option<String>,
    pub erschlossen: Vec<String>,
    pub namenshilfe: bool,
    pub pruefen: Vec<Pruefen>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Mensch {
    pub nennungen: Vec<String>,
    pub bestaetigt: bool,
    #[serde(default)]
    pub nur_regeln: Vec<String>,
    pub person: Option<Verweis>,
    pub nicht: Vec<Verweis>,
}

/// Eine Person dieser Projektdatei, wie sie beim Zuordnen hieß.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Verweis {
    pub kennung: String,
    pub name: String,
}

/// JSON in der einen Schreibweise, über die beide Programme die Prüfsumme bilden: Schlüssel nach
/// Codepoint sortiert, ohne Leerraum. `serde_json` maskiert genau wie das Format es verlangt.
fn einheitlich(v: &Value, aus: &mut String) {
    match v {
        Value::Array(l) => {
            aus.push('[');
            for (i, v) in l.iter().enumerate() {
                if i > 0 {
                    aus.push(',');
                }
                einheitlich(v, aus);
            }
            aus.push(']');
        }
        Value::Object(o) => {
            let mut felder: Vec<_> = o.iter().collect();
            felder.sort_unstable_by_key(|f| f.0);
            aus.push('{');
            for (i, (k, v)) in felder.into_iter().enumerate() {
                if i > 0 {
                    aus.push(',');
                }
                let _ = write!(aus, "{}:", Value::from(k.as_str()));
                einheitlich(v, aus);
            }
            aus.push('}');
        }
        v => {
            let _ = write!(aus, "{v}");
        }
    }
}

/// SHA-256 über `inhalt`, klein und hexadezimal.
pub fn pruefsumme(inhalt: &Value) -> String {
    let mut t = String::new();
    einheitlich(inhalt, &mut t);
    Sha256::digest(t.as_bytes())
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Liest und prüft eine Übergabedatei. Blockiert; nie im Oberflächen-Thread.
pub fn lesen(pfad: &Path) -> Result<Uebergabe, Lesefehler> {
    let name = pfad
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let text = std::fs::read(pfad).map_err(|e| Lesefehler::Datei(name.clone(), e.to_string()))?;
    lesen_aus(&text, name)
}

pub(super) fn lesen_aus(text: &[u8], name: String) -> Result<Uebergabe, Lesefehler> {
    let Ok(roh) = serde_json::from_slice::<Value>(text) else {
        return Err(Lesefehler::Unvollstaendig(name));
    };
    // erst das Format: In einem neueren kann auch die Prüfsumme anders sein
    match roh["format"].as_str() {
        Some(FORMAT) => {}
        f => {
            let f = f.unwrap_or(tr!("ohne Angabe", "not given")).to_string();
            return Err(Lesefehler::Format(name, f));
        }
    }
    if roh["pruefsumme"].as_str() != Some(pruefsumme(&roh["inhalt"]).as_str()) {
        return Err(Lesefehler::Unvollstaendig(name));
    }
    serde_json::from_value(roh).map_err(|e| Lesefehler::Datei(name, e.to_string()))
}

/// Gehört die Datei nach ihrem Namen zu dieser Projektdatei? Nur
/// `<Projektdatei ohne Endung>.<8 Zeichen>.aufbereitung.json`, nie eine halb geschriebene (`~`).
pub fn gehoert_zu(datei: &str, projektdatei: &Path) -> bool {
    let Some(stamm) = projektdatei.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    datei
        .strip_prefix(stamm)
        .and_then(|r| r.strip_prefix('.'))
        .and_then(|r| r.strip_suffix(ENDUNG))
        .is_some_and(|k| {
            k.len() == 8
                && k.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        && !datei.starts_with('~')
}

/// Die Übergabedateien neben einer Projektdatei, nach Namen sortiert.
pub fn uebergabedateien(projektdatei: &Path) -> Vec<PathBuf> {
    let ordner = match projektdatei.parent() {
        Some(o) if !o.as_os_str().is_empty() => o,
        _ => Path::new("."),
    };
    let Ok(liste) = std::fs::read_dir(ordner) else {
        return Vec::new();
    };
    let mut aus: Vec<PathBuf> = liste
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| gehoert_zu(n, projektdatei))
        })
        .map(|e| e.path())
        .collect();
    aus.sort();
    aus
}
