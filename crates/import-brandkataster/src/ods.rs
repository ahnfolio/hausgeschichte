//! Kleiner ODS-Leser: liest das erste Tabellenblatt mit dem *angezeigten* Zelltext.
//!
//! Fertige Bibliotheken liefern bei Datumszellen den gespeicherten Wert (1802-11-25),
//! die Abschrift zeigt aber „25.11.02“. Für den Originaltext zählt, was zu sehen ist;
//! der gespeicherte Datumswert wird zusätzlich als `iso` mitgegeben.

use std::io::Read;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::ImportFehler;

/// Mehr Spalten haben die Abschriften nicht; schützt vor riesigen Wiederholungen.
const MAX_SPALTEN: usize = 30;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Zelle {
    /// Angezeigter Text, Absätze mit `\n` verbunden.
    pub text: String,
    /// Bei Datumszellen der gespeicherte Wert als `JJJJ-MM-TT`.
    pub iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zeile {
    /// Zeilennummer wie in LibreOffice (1-basiert, leere Zeilen mitgezählt).
    pub nr: u32,
    /// Zellen ohne abschließende leere Zellen.
    pub zellen: Vec<Zelle>,
}

impl Zeile {
    /// Text der Spalte `i`, leer, wenn es die Spalte nicht gibt.
    pub fn text(&self, i: usize) -> &str {
        self.zellen.get(i).map_or("", |z| z.text.as_str())
    }

    /// Datumswert der Spalte `i`.
    pub fn iso(&self, i: usize) -> Option<&str> {
        self.zellen.get(i).and_then(|z| z.iso.as_deref())
    }
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| a.value.into_owned())
}

fn wiederholung(e: &BytesStart, name: &str) -> usize {
    attr(e, name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1)
}

/// Liest das erste Tabellenblatt; liefert nur Zeilen mit Inhalt.
pub fn lesen(pfad: &Path) -> Result<Vec<Zeile>, ImportFehler> {
    let fehler = |g: &dyn std::fmt::Display| ImportFehler::datei(pfad, g);
    let datei = std::fs::File::open(pfad).map_err(|e| fehler(&e))?;
    let mut archiv = zip::ZipArchive::new(datei).map_err(|_| {
        fehler(&tr!(
            "keine ODS-Datei (kein gültiges Archiv)",
            "not an ODS file (not a valid archive)"
        ))
    })?;
    let mut xml = String::new();
    archiv
        .by_name("content.xml")
        .map_err(|_| {
            fehler(&tr!(
                "keine ODS-Datei (content.xml fehlt)",
                "not an ODS file (content.xml is missing)"
            ))
        })?
        .read_to_string(&mut xml)
        .map_err(|e| fehler(&e))?;
    auswerten(&xml).map_err(|e| fehler(&e))
}

fn auswerten(xml: &str) -> Result<Vec<Zeile>, quick_xml::Error> {
    let mut reader = Reader::from_str(xml);
    let mut zeilen = Vec::new();
    let mut nr: u32 = 0;
    let mut tabellen = 0;
    let mut in_tabelle = false;
    // aktuelle Zeile: (Wiederholung, Zellen)
    let mut zeile: Option<(usize, Vec<Zelle>)> = None;
    // aktuelle Zelle: (Wiederholung, Zelle, Absätze bisher)
    let mut zelle: Option<(usize, Zelle, usize)> = None;
    // Zellkommentare (office:annotation) gehören nicht zum angezeigten Text.
    let mut kommentar = 0usize;

    loop {
        match reader.read_event()? {
            Event::Eof => break,
            Event::Start(e) if e.name().as_ref() == "office:annotation" => kommentar += 1,
            Event::End(e) if e.name().as_ref() == "office:annotation" => {
                kommentar = kommentar.saturating_sub(1)
            }
            _ if kommentar > 0 => {}
            Event::Start(e) => match e.name().as_ref() {
                "table:table" => {
                    tabellen += 1;
                    in_tabelle = tabellen == 1;
                }
                "table:table-row" if in_tabelle => {
                    zeile = Some((wiederholung(&e, "table:number-rows-repeated"), Vec::new()));
                }
                "table:table-cell" | "table:covered-table-cell" if zeile.is_some() => {
                    let iso = attr(&e, "office:date-value").map(|d| d.chars().take(10).collect());
                    zelle = Some((
                        wiederholung(&e, "table:number-columns-repeated"),
                        Zelle {
                            text: String::new(),
                            iso,
                        },
                        0,
                    ));
                }
                "text:p" => {
                    if let Some((_, z, absaetze)) = zelle.as_mut() {
                        if *absaetze > 0 {
                            z.text.push('\n');
                        }
                        *absaetze += 1;
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                "table:table-row" if in_tabelle => {
                    nr += wiederholung(&e, "table:number-rows-repeated") as u32;
                }
                "table:table-cell" | "table:covered-table-cell" => {
                    if let Some((_, zellen)) = zeile.as_mut() {
                        let n = wiederholung(&e, "table:number-columns-repeated");
                        let iso =
                            attr(&e, "office:date-value").map(|d| d.chars().take(10).collect());
                        for _ in 0..n.min(MAX_SPALTEN.saturating_sub(zellen.len())) {
                            zellen.push(Zelle {
                                text: String::new(),
                                iso: iso.clone(),
                            });
                        }
                    }
                }
                "text:s" => {
                    if let Some((_, z, _)) = zelle.as_mut() {
                        let n = wiederholung(&e, "text:c");
                        z.text.extend(std::iter::repeat_n(' ', n));
                    }
                }
                "text:tab" => {
                    if let Some((_, z, _)) = zelle.as_mut() {
                        z.text.push(' ');
                    }
                }
                "text:line-break" => {
                    if let Some((_, z, _)) = zelle.as_mut() {
                        z.text.push('\n');
                    }
                }
                _ => {}
            },
            Event::Text(t) => {
                if let Some((_, z, _)) = zelle.as_mut() {
                    z.text.push_str(&t.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if let Some((_, z, _)) = zelle.as_mut() {
                    if let Some(c) = r.resolve_char_ref()? {
                        z.text.push(c);
                    } else {
                        z.text.push(match r.as_ref() {
                            "amp" => '&',
                            "lt" => '<',
                            "gt" => '>',
                            "quot" => '"',
                            "apos" => '\'',
                            _ => '?',
                        });
                    }
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "table:table" => in_tabelle = false,
                "table:table-cell" | "table:covered-table-cell" => {
                    if let (Some((n, z, _)), Some((_, zellen))) = (zelle.take(), zeile.as_mut()) {
                        for _ in 0..n.min(MAX_SPALTEN.saturating_sub(zellen.len())) {
                            zellen.push(z.clone());
                        }
                    }
                }
                "table:table-row" => {
                    if let Some((wdh, mut zellen)) = zeile.take() {
                        while zellen
                            .last()
                            .is_some_and(|z| z.text.is_empty() && z.iso.is_none())
                        {
                            zellen.pop();
                        }
                        for _ in 0..wdh {
                            nr += 1;
                            if !zellen.is_empty() {
                                zeilen.push(Zeile {
                                    nr,
                                    zellen: zellen.clone(),
                                });
                            }
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(zeilen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kommentare_nicht_im_text() {
        let xml = r#"<office:document-content><office:body><office:spreadsheet><table:table table:name="T">
            <table:table-row><table:table-cell><office:annotation><text:p>Notiz von M.</text:p></office:annotation><text:p>Georg Weber</text:p></table:table-cell></table:table-row>
            </table:table></office:spreadsheet></office:body></office:document-content>"#;
        let zeilen = auswerten(xml).unwrap();
        assert_eq!(zeilen[0].zellen[0].text, "Georg Weber");
    }
}
