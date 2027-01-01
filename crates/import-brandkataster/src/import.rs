//! Die gedeuteten Bücher in eine Projektdatei schreiben.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use kern::datum::{JAHRE, iso_aus, jahr_aus};
use kern::{
    FundstelleId, HausId, NeueFundstelle, NeuePerson, NeuesEreignis, NeuesGebaeude, Projekt,
    Schreiber, Zaehler,
};
use regex::Regex;

use crate::ImportFehler;
use crate::bloecke::{self, Anhangseintrag, Block};
use crate::deutung::{self, Deutung};
use crate::layout::Buch;
use crate::namen::{self, Name};
use crate::ods;

static VIERSTELLIG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{4})\b").unwrap());

struct Gelesen {
    buch: Buch,
    bloecke: Vec<(Block, Deutung)>,
    anhang: Vec<Anhangseintrag>,
}

/// Gelesene und gedeutete Abschriften, bereit zum Schreiben.
pub struct Gelesenes(Vec<Gelesen>);

impl Gelesenes {
    /// Gibt die neuen Quellen zurück.
    pub fn schreiben(&self, s: &Schreiber) -> kern::Result<Vec<i64>> {
        self.0.iter().map(|g| schreiben(s, g)).collect()
    }
}

/// Importiert die Abschriften in eine leere Projektdatei. Alles oder nichts.
pub fn importieren(projekt: &mut Projekt, dateien: &[PathBuf]) -> Result<Zaehler, ImportFehler> {
    let gelesen = vorbereiten(projekt, dateien)?;
    projekt.transaktion(|s| gelesen.schreiben(s))?;
    Ok(projekt.zaehler()?)
}

/// Liest und deutet die Abschriften, ohne etwas zu schreiben.
pub fn vorbereiten(projekt: &Projekt, dateien: &[PathBuf]) -> Result<Gelesenes, ImportFehler> {
    let buecher = buecher_zuordnen(dateien)?;
    if !projekt.ist_leer()? {
        return Err(ImportFehler::Allgemein(
            tr!("Die Projektdatei enthält schon Daten. Der Import läuft nur in eine neue, leere Projektdatei.", "The project file already contains data. The import only runs into a new, empty project file.")
                .into(),
        ));
    }
    let regeln = projekt.zuordnungsregeln()?;
    let mut gelesen = Vec::new();
    for (buch, pfad) in &buecher {
        let zeilen = ods::lesen(pfad)?;
        let (bl, anhang) = bloecke::zerlegen(*buch, &zeilen);
        let bloecke = bl
            .into_iter()
            .map(|b| {
                let d = deutung::deuten_mit(&b, &regeln);
                (b, d)
            })
            .collect();
        gelesen.push(Gelesen {
            buch: *buch,
            bloecke,
            anhang,
        });
    }
    genitiv_pruefen(&mut gelesen, &projekt.nachnamen()?);
    Ok(Gelesenes(gelesen))
}

/// Prüfgrund „Genitiv-s?“, wo ein Nachname auf -s ein Genitiv sein kann: Besitzbezug beim
/// Namen („Claus Reins Töchter“) oder den Namen ohne -s gibt es in einem Buch oder im Projekt.
fn genitiv_pruefen(gelesen: &mut [Gelesen], im_projekt: &std::collections::HashSet<String>) {
    let mut bekannt = im_projekt.clone();
    for g in gelesen.iter() {
        for (_, d) in &g.bloecke {
            for n in &d.nennungen {
                bekannt.insert(n.name.nachname.to_lowercase());
            }
        }
    }
    for g in gelesen.iter_mut() {
        for (_, d) in &mut g.bloecke {
            let mut neu = Vec::new();
            for n in d.nennungen.iter().filter(|n| n.typ == "Besitzer") {
                let bezug = kern::zusatz::hat_besitzbezug(&n.name.original)
                    || [&n.name.zusatz, &n.name.stand]
                        .into_iter()
                        .flatten()
                        .any(|z| kern::zusatz::hat_besitzbezug(z));
                if let Some(stamm) = kern::zusatz::genitiv_s(&n.name.nachname, bezug, |x| {
                    bekannt.contains(&x.to_lowercase())
                }) {
                    neu.push(kern::zusatz::genitiv_grund(
                        &n.name.nachname,
                        &stamm,
                        &n.name.original,
                    ));
                }
            }
            for grund in neu {
                if !d.pruefgruende.contains(&grund) {
                    d.pruefgruende.push(grund);
                }
            }
        }
    }
}

/// Ordnet jede Datei ihrem Buch zu, bevor irgendetwas gelesen wird.
fn buecher_zuordnen(dateien: &[PathBuf]) -> Result<BTreeMap<Buch, PathBuf>, ImportFehler> {
    let mut buecher: BTreeMap<Buch, PathBuf> = BTreeMap::new();
    for pfad in dateien {
        let name = pfad
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let buch = Buch::aus_dateiname(&name).ok_or_else(|| {
            ImportFehler::datei(
                pfad,
                tr!(
                    "unbekannte Datei: Der Name muss „BVII 1“ bis „BVII 5“ enthalten.",
                    "unknown file: the name must contain “BVII 1” to “BVII 5”."
                ),
            )
        })?;
        if let Some(vorher) = buecher.get(&buch) {
            return Err(ImportFehler::Allgemein(trf!(
                "Zwei Dateien für {}: {} und {}",
                "Two files for {}: {} and {}",
                buch.signatur(),
                dateiname(vorher),
                name
            )));
        }
        buecher.insert(buch, pfad.clone());
    }
    if buecher.is_empty() {
        return Err(ImportFehler::Allgemein(
            tr!("Keine Datei angegeben.", "No file given.").into(),
        ));
    }
    Ok(buecher)
}

fn dateiname(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn schreiben(s: &Schreiber, g: &Gelesen) -> kern::Result<i64> {
    let quelle = s.quelle_anlegen(&g.buch.quelle())?;
    for (block, d) in &g.bloecke {
        let haus = s.haus(&block.hausnummer)?;
        let mut pruefgruende = block.pruefgruende.clone();
        pruefgruende.extend(d.pruefgruende.iter().cloned());
        pruefgruende.extend(unplausible_jahre(d));
        let fundstelle = s.fundstelle_anlegen(&NeueFundstelle {
            quelle,
            haus: Some(haus),
            angabe: block.angabe.clone(),
            originaltext: Some(d.originaltext.clone()),
            zeilen: Some((block.zeilen[0].nr, block.zeilen[block.zeilen.len() - 1].nr)),
            pruefgruende,
            lage: d.lage.clone(),
            bemerkung: d.bemerkung.clone(),
        })?;
        for n in &d.nennungen {
            ereignis(
                s,
                haus,
                fundstelle,
                &n.name,
                &n.typ,
                Some(n.reihenfolge),
                n.datum_text.as_deref(),
                n.iso.as_deref(),
                n.notizen.clone(),
                n.folge,
            )?;
        }
        for gb in &d.gebaeude {
            s.gebaeude_anlegen(&NeuesGebaeude {
                fundstelle,
                haus: Some(haus),
                bezeichnung: gb.bezeichnung.clone(),
                wert_fl: gb.wert_fl,
                wert_text: gb.wert_text.clone(),
                datum_text: gb.datum_text.clone(),
                datum: gb
                    .datum_text
                    .as_deref()
                    .and_then(|t| iso_aus(t, gb.iso.as_deref())),
            })?;
        }
    }
    for a in &g.anhang {
        anhang_schreiben(s, quelle, a)?;
    }
    Ok(quelle.0)
}

#[allow(clippy::too_many_arguments)]
fn ereignis(
    s: &Schreiber,
    haus: HausId,
    fundstelle: FundstelleId,
    name: &Name,
    typ: &str,
    reihenfolge: Option<u32>,
    datum_text: Option<&str>,
    iso: Option<&str>,
    notizen: Option<String>,
    folge: Option<kern::Folge>,
) -> kern::Result<()> {
    let person = s.person_im_haus(
        haus,
        &NeuePerson {
            vorname: name.vorname.clone(),
            nachname: name.nachname.clone(),
            zusatz: name.zusatz.clone(),
            stand: name.stand.clone(),
            beruf: name.beruf.clone(),
        },
    )?;
    let jahr = match datum_text {
        Some(t) => jahr_aus(t, iso),
        None => name.jahr,
    };
    s.ereignis_anlegen(
        &NeuesEreignis {
            person,
            haus: Some(haus),
            typ: typ.to_string(),
            jahr,
            datum_text: datum_text.map(str::to_string),
            datum: datum_text.and_then(|t| iso_aus(t, iso)),
            reihenfolge,
            name_original: Some(name.original.clone()),
            beruf: name.beruf.clone(),
            zusatz: name.zusatz.clone(),
            notizen,
            folge,
        },
        fundstelle,
    )?;
    Ok(())
}

fn anhang_schreiben(s: &Schreiber, quelle: kern::QuelleId, a: &Anhangseintrag) -> kern::Result<()> {
    let typ = if a.art.contains("Urkunden") {
        "Urkunde"
    } else {
        "Attest"
    };
    let namen: Vec<Name> = a
        .namen
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(namen::deuten)
        .collect();
    let mut pruefgruende: Vec<String> = namen
        .iter()
        .flat_map(|n| {
            n.pruefgruende
                .iter()
                .map(move |g| format!("{g} („{}“)", n.original))
        })
        .collect();
    if a.hausnummern.is_empty() {
        pruefgruende.push("Anhang ohne Hausnummer".into());
    }
    let originaltext = a
        .zeile
        .zellen
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join("\t");
    let haeuser: Vec<Option<&str>> = if a.hausnummern.is_empty() {
        vec![None]
    } else {
        a.hausnummern.iter().map(|h| Some(h.as_str())).collect()
    };
    for nr in haeuser {
        let haus = nr.map(|n| s.haus(n)).transpose()?;
        let fundstelle = s.fundstelle_anlegen(&NeueFundstelle {
            quelle,
            haus,
            angabe: format!("{} Nr. {}", a.art, a.laufnr),
            originaltext: Some(originaltext.clone()),
            zeilen: Some((a.zeile.nr, a.zeile.nr)),
            pruefgruende: pruefgruende.clone(),
            lage: None,
            bemerkung: None,
        })?;
        if let Some(haus) = haus {
            for (i, n) in namen.iter().enumerate() {
                ereignis(
                    s,
                    haus,
                    fundstelle,
                    n,
                    typ,
                    Some(i as u32 + 1),
                    Some(&a.datum_text),
                    a.iso.as_deref(),
                    None,
                    None,
                )?;
            }
        }
    }
    Ok(())
}

/// Vierstellige Zahlen in Datumsangaben, die außerhalb des plausiblen Bereichs liegen.
fn unplausible_jahre(d: &Deutung) -> Vec<String> {
    let texte = d
        .nennungen
        .iter()
        .filter_map(|n| n.datum_text.as_deref())
        .chain(d.gebaeude.iter().filter_map(|g| g.datum_text.as_deref()));
    let mut gruende = Vec::new();
    for t in texte {
        let unplausibel = VIERSTELLIG
            .captures_iter(t)
            .filter_map(|c| c[1].parse::<i32>().ok())
            .any(|j| !JAHRE.contains(&j));
        let grund = format!("Jahr unplausibel: {t}");
        if unplausibel && !gruende.contains(&grund) {
            gruende.push(grund);
        }
    }
    gruende
}
