//! Tabellen lesen: .ods (eigener Leser, angezeigter Text), .xlsx (calamine) und .csv.
//!
//! Ergebnis ist immer dieselbe Form: Zeilen mit ihrer Nummer wie im Tabellenprogramm und den
//! Zelltexten. Leere Zeilen fallen weg, zählen aber bei der Nummer mit.

use std::path::Path;

use calamine::{Data, Reader, open_workbook_auto};

/// Eine Zeile mit Inhalt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TabellenZeile {
    /// Zeilennummer wie im Tabellenprogramm (1-basiert).
    pub nr: u32,
    /// Zelltexte ohne abschließende leere Zellen.
    pub zellen: Vec<String>,
    /// Bei Datumszellen der gespeicherte Wert als `JJJJ-MM-TT`, gleich lang wie `zellen`.
    pub iso: Vec<Option<String>>,
}

impl TabellenZeile {
    /// Text der Spalte `i` ohne Leerraum am Rand, leer, wenn es sie nicht gibt.
    pub fn text(&self, i: usize) -> &str {
        self.zellen.get(i).map_or("", |t| t.trim())
    }

    pub fn iso(&self, i: usize) -> Option<&str> {
        self.iso.get(i).and_then(|i| i.as_deref())
    }

    fn neu(nr: u32, mut zellen: Vec<(String, Option<String>)>) -> Option<TabellenZeile> {
        while zellen
            .last()
            .is_some_and(|(t, i)| t.trim().is_empty() && i.is_none())
        {
            zellen.pop();
        }
        if zellen.is_empty() {
            return None;
        }
        let (zellen, iso) = zellen.into_iter().unzip();
        Some(TabellenZeile { nr, zellen, iso })
    }
}

/// Inhalt des ersten Tabellenblatts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tabelle {
    /// Dateiname, für Meldungen und den vorgeschlagenen Titel der Quelle.
    pub name: String,
    pub zeilen: Vec<TabellenZeile>,
}

impl Tabelle {
    /// Größte Spaltenzahl einer Zeile.
    pub fn spalten(&self) -> usize {
        self.zeilen
            .iter()
            .map(|z| z.zellen.len())
            .max()
            .unwrap_or(0)
    }
}

/// Liest das erste Tabellenblatt einer .ods-, .xlsx- oder .csv-Datei.
pub fn lesen(pfad: &Path) -> Result<Tabelle, String> {
    let name = pfad
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let endung = pfad
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let zeilen = match endung.as_str() {
        "ods" => ods(pfad)?,
        "xlsx" | "xlsm" | "xls" => xlsx(pfad)?,
        "csv" | "txt" | "tsv" => csv(&std::fs::read(pfad).map_err(|e| format!("{name}: {e}"))?),
        _ => {
            return Err(trf!(
                "{name}: Diese Art von Datei kann Hausgeschichte nicht lesen. Bitte als .ods, .xlsx oder .csv speichern.",
                "{name}: Hausgeschichte cannot read this kind of file. Please save it as .ods, .xlsx or .csv."
            ));
        }
    };
    if zeilen.is_empty() {
        return Err(trf!(
            "{name}: Das erste Tabellenblatt ist leer.",
            "{name}: the first sheet is empty."
        ));
    }
    Ok(Tabelle { name, zeilen })
}

fn ods(pfad: &Path) -> Result<Vec<TabellenZeile>, String> {
    let zeilen = import_brandkataster::ods::lesen(pfad).map_err(|e| e.to_string())?;
    Ok(zeilen
        .into_iter()
        .filter_map(|z| {
            TabellenZeile::neu(
                z.nr,
                z.zellen.into_iter().map(|c| (c.text, c.iso)).collect(),
            )
        })
        .collect())
}

fn zelle(d: &Data) -> (String, Option<String>) {
    match d {
        Data::Empty => (String::new(), None),
        Data::String(s) => (s.clone(), None),
        Data::Int(i) => (i.to_string(), None),
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => ((*f as i64).to_string(), None),
        Data::Float(f) => (f.to_string(), None),
        Data::DateTime(dt) if dt.is_datetime() => {
            let (j, m, t, ..) = dt.to_ymd_hms_milli();
            (
                format!("{t}.{m}.{j}"),
                Some(format!("{j:04}-{m:02}-{t:02}")),
            )
        }
        Data::DateTimeIso(s) => (s.clone(), s.get(..10).map(str::to_string)),
        andere => (andere.to_string(), None),
    }
}

fn xlsx(pfad: &Path) -> Result<Vec<TabellenZeile>, String> {
    let name = pfad.file_name().unwrap_or_default().to_string_lossy();
    let fehler = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let mut mappe = open_workbook_auto(pfad).map_err(|e| fehler(&e))?;
    let blatt = mappe
        .worksheet_range_at(0)
        .ok_or_else(|| {
            trf!(
                "{name}: Die Datei hat kein Tabellenblatt.",
                "{name}: the file has no sheet."
            )
        })?
        .map_err(|e| fehler(&e))?;
    let start = blatt.start().map_or(0, |(z, _)| z);
    let spalte0 = blatt.start().map_or(0, |(_, s)| s) as usize;
    Ok(blatt
        .rows()
        .enumerate()
        .filter_map(|(i, zeile)| {
            // links fehlende Spalten auffüllen, damit A immer Spalte 0 ist
            let mut zellen = vec![(String::new(), None); spalte0];
            zellen.extend(zeile.iter().map(zelle));
            TabellenZeile::neu(start + i as u32 + 1, zellen)
        })
        .collect())
}

/// Windows-1252 für die Bytes 0x80–0x9F (sonst wie Latin-1).
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// UTF-8, sonst Windows-1252 (CSV aus deutschem Excel).
fn dekodieren(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9f => CP1252[(b - 0x80) as usize],
                _ => b as char,
            })
            .collect(),
    }
}

/// Trennzeichen: das häufigste von `;`, `,` und Tab in der ersten Zeile (außerhalb von Anführungszeichen).
fn trennzeichen(text: &str) -> char {
    let mut zahl = [0usize; 3];
    let mut in_zitat = false;
    for c in text.chars() {
        match c {
            '"' => in_zitat = !in_zitat,
            '\n' if !in_zitat => break,
            ';' if !in_zitat => zahl[0] += 1,
            ',' if !in_zitat => zahl[1] += 1,
            '\t' if !in_zitat => zahl[2] += 1,
            _ => {}
        }
    }
    let beste = (0..3).max_by_key(|&i| (zahl[i], i == 0)).unwrap_or(0);
    [';', ',', '\t'][beste]
}

fn csv(bytes: &[u8]) -> Vec<TabellenZeile> {
    let text = dekodieren(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let trenner = trennzeichen(&text);
    let mut zeilen = Vec::new();
    let mut datensatz: Vec<(String, Option<String>)> = Vec::new();
    let mut feld = String::new();
    let mut in_zitat = false;
    let mut nr = 1u32;
    let mut zeichen = text.chars().peekable();
    while let Some(c) = zeichen.next() {
        if in_zitat {
            match c {
                '"' if zeichen.peek() == Some(&'"') => {
                    feld.push('"');
                    zeichen.next();
                }
                '"' => in_zitat = false,
                _ => feld.push(c),
            }
        } else if c == '"' && feld.is_empty() {
            in_zitat = true;
        } else if c == trenner {
            datensatz.push((std::mem::take(&mut feld), None));
        } else if c == '\n' {
            datensatz.push((std::mem::take(&mut feld), None));
            zeilen.extend(TabellenZeile::neu(nr, std::mem::take(&mut datensatz)));
            nr += 1;
        } else {
            feld.push(c);
        }
    }
    if !feld.is_empty() || !datensatz.is_empty() {
        datensatz.push((feld, None));
        zeilen.extend(TabellenZeile::neu(nr, datensatz));
    }
    zeilen
}
