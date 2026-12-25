//! Zerlegung einer Abschrift in Blöcke (ein Haus, ein Eintrag) und Anhangseinträge.

use std::collections::HashMap;
use std::sync::LazyLock;

use kern::hausnummer::{ist_unvollstaendig, normalisieren, sortierung};
use regex::Regex;

use crate::layout::{Buch, Spaltenrolle};
use crate::ods::Zeile;

/// Ein Eintrag zu einem Haus: von der Zeile mit der Hausnummer bis vor die nächste.
#[derive(Debug, Clone)]
pub struct Block {
    pub buch: Buch,
    /// Normalisierte Hausnummer.
    pub hausnummer: String,
    /// Fundstelle, wie sie zitiert wird („Nr. 101, fortl. Nr. 48 (Eintrag 1)“).
    pub angabe: String,
    pub zeilen: Vec<Zeile>,
    pub pruefgruende: Vec<String>,
}

/// Ein Eintrag aus „Beigelegte Urkunden“ bzw. „Beigelegte Atteste“.
#[derive(Debug, Clone)]
pub struct Anhangseintrag {
    pub buch: Buch,
    pub art: String,
    pub laufnr: u32,
    pub namen: String,
    pub hausnummern: Vec<String>,
    pub datum_text: String,
    pub iso: Option<String>,
    pub zeile: Zeile,
}

/// Gebäude-Aufzählung ab b.: In B VII 5 gehört die Zeile zum laufenden Eintrag, auch wenn sie
/// eine eigene Nummer trägt (Nebengebäude mit eigener Nummer, nur ab Haus 186; siehe Untersuchung).
static FOLGEBUCHSTABE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[b-g]\.\s").unwrap());
/// Laufende Nummer in der Angabe aus B VII 4 („Nr. 90 ½, fortl. Nr. 304“).
static FORTL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"fortl\. Nr\. (\d+)").unwrap());
/// Bis zu dieser laufenden Nummer wurden die Häuser 1817 der Reihe nach eingetragen;
/// höhere Nummern sind spätere Beitritte am Buchende (siehe Untersuchung vom 17.11.2026).
const FORTL_ANLAGE_1817: u32 = 200;
static ANHANG_ZEILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)\.\s*(.+)$").unwrap());
static ANHANG_NUMMERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+u\.\s+|,").unwrap());

const ANHANG_ARTEN: [&str; 2] = ["Beigelegte Urkunden", "Beigelegte Atteste"];

enum Phase {
    Kopf,
    Haupt,
    Ende,
    Anhang(&'static str),
}

/// Zerlegt die Zeilen eines Buchs in Blöcke und Anhangseinträge.
pub fn zerlegen(buch: Buch, zeilen: &[Zeile]) -> (Vec<Block>, Vec<Anhangseintrag>) {
    let layout = buch.layout();
    let folio_spalte = layout.spalte(Spaltenrolle::Folio);
    let fortl_spalte = layout.spalte(Spaltenrolle::FortlNr);

    // (Block, Stammangabe ohne Eintragszähler)
    let mut roh: Vec<(Block, String)> = Vec::new();
    let mut anhang = Vec::new();
    let mut phase = Phase::Kopf;
    let mut folio: Option<String> = None;

    for z in zeilen {
        let spalte0 = z.text(0).trim();
        if let Some(art) = ANHANG_ARTEN.iter().find(|a| spalte0.starts_with(**a)) {
            phase = Phase::Anhang(art);
            continue;
        }
        match phase {
            Phase::Anhang(art) => {
                if let Some(e) = anhangseintrag(buch, art, z) {
                    anhang.push(e);
                }
                continue;
            }
            Phase::Ende => continue,
            Phase::Kopf | Phase::Haupt => {}
        }

        if let Some(f) = folio_spalte
            .map(|i| z.text(i).trim())
            .filter(|t| !t.is_empty())
        {
            folio = Some(f.to_string());
        }
        let nummer_roh = z.text(layout.nr).trim();
        let nebenzeile = buch == Buch::B5
            && matches!(phase, Phase::Haupt)
            && FOLGEBUCHSTABE.is_match(z.text(layout.gebaeude).trim());
        if let (true, Some(b)) = (nebenzeile, roh.last_mut()) {
            b.0.zeilen.push(z.clone());
            continue;
        }
        if let Some(nr) = normalisieren(nummer_roh) {
            let mut pruefgruende = Vec::new();
            if ist_unvollstaendig(nummer_roh) {
                pruefgruende.push(format!("Hausnummer unvollständig: „{nummer_roh}“"));
            }
            let stamm = match (buch, fortl_spalte.map(|i| z.text(i).trim()), &folio) {
                (Buch::B4, Some(fortl), _) if !fortl.is_empty() => {
                    format!("Nr. {nr}, fortl. Nr. {fortl}")
                }
                (Buch::B5, _, Some(f)) => format!("Fol. {f}, Nr. {nr}"),
                _ => format!("Nr. {nr}"),
            };
            let block = Block {
                buch,
                hausnummer: nr,
                angabe: stamm.clone(),
                zeilen: vec![z.clone()],
                pruefgruende,
            };
            roh.push((block, stamm));
            phase = Phase::Haupt;
            continue;
        }
        if let Phase::Haupt = phase {
            // In B VII 5 steht in Spalte 0 das Folio; sonst beendet Text in Spalte 0 den Hauptteil.
            if !spalte0.is_empty() && folio_spalte != Some(0) {
                phase = Phase::Ende;
                continue;
            }
            if let Some((b, _)) = roh.last_mut() {
                b.zeilen.push(z.clone());
            }
        }
    }

    // Gleiche Angaben durchzählen, Reihenfolge prüfen.
    let mut anzahl: HashMap<String, usize> = HashMap::new();
    for (_, stamm) in &roh {
        *anzahl.entry(stamm.clone()).or_default() += 1;
    }
    let mut zaehler: HashMap<String, usize> = HashMap::new();
    let mut vorige = f64::MIN;
    let bloecke = roh
        .into_iter()
        .map(|(mut b, stamm)| {
            if anzahl[&stamm] > 1 {
                let k = zaehler.entry(stamm.clone()).or_default();
                *k += 1;
                b.angabe = format!("{stamm} (Eintrag {k})");
            }
            let sort = sortierung(&b.hausnummer);
            let nachtrag = FORTL
                .captures(&b.angabe)
                .and_then(|c| c[1].parse::<u32>().ok())
                .is_some_and(|f| f > FORTL_ANLAGE_1817);
            if sort < vorige && !nachtrag {
                b.pruefgruende.push("Hausnummer außer der Reihe".into());
            }
            if !nachtrag {
                vorige = sort;
            }
            b
        })
        .collect();
    (bloecke, anhang)
}

fn anhangseintrag(buch: Buch, art: &str, z: &Zeile) -> Option<Anhangseintrag> {
    let teile = ANHANG_ZEILE.captures(z.text(0).trim())?;
    let nummern = z.text(3).trim().trim_start_matches("Hausnr.").trim();
    Some(Anhangseintrag {
        buch,
        art: art.to_string(),
        laufnr: teile[1].parse().ok()?,
        namen: teile[2].trim().to_string(),
        hausnummern: ANHANG_NUMMERN
            .split(nummern)
            .filter_map(normalisieren)
            .collect(),
        datum_text: z.text(4).trim().to_string(),
        iso: z.iso(4).map(str::to_string),
        zeile: z.clone(),
    })
}
