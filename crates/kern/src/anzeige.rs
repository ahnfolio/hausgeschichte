//! Gespeicherte deutsche Wörter in der Sprache der Oberfläche zeigen.
//!
//! Rollen und Prüfgründe stehen deutsch in der Projektdatei, und das Programm erkennt sie am
//! Wortlaut. Übersetzt werden sie deshalb erst hier, beim Anzeigen. Was nicht bekannt ist
//! (eigene Rollen, Texte der Quelle), bleibt, wie es ist.

use sprache::Wort;

const ROLLEN: [Wort; 19] = [
    Wort::neu("Besitzer", "Owner"),
    Wort::neu("Eintritt", "Entry"),
    Wort::neu("Austritt", "Departure"),
    Wort::neu("Bewohner", "Resident"),
    Wort::neu("Taufe", "Baptism"),
    Wort::neu("Heirat", "Marriage"),
    Wort::neu("Tod", "Death"),
    Wort::neu("Genannt", "Named"),
    Wort::neu("Bürger", "Citizen"),
    Wort::neu("Trauung", "Marriage"),
    Wort::neu("Konfirmation", "Confirmation"),
    Wort::neu("Jahrtag", "Anniversary mass"),
    Wort::neu("Vater", "Father"),
    Wort::neu("Mutter", "Mother"),
    Wort::neu("Ehepartner", "Spouse"),
    Wort::neu("Pate", "Godparent"),
    Wort::neu("Zeuge", "Witness"),
    Wort::neu("Urkunde", "Deed"),
    Wort::neu("Attest", "Certificate"),
];

/// Die Rolle einer Nennung, zum Lesen (nicht für Eingabefelder).
pub fn rolle(r: &str) -> &str {
    ROLLEN.iter().find(|w| w.de == r).map_or(r, |w| w.t())
}

/// „Besitzer (owner), Eintritt (entry) …“ auf Englisch: Eingetragen wird das deutsche Wort.
pub fn rolle_erklaert(r: &str) -> String {
    if sprache::englisch() && rolle(r) != r {
        format!("{r} ({})", rolle(r).to_lowercase())
    } else {
        r.to_string()
    }
}

/// Arten der Prüfgründe, wie sie der Import und der Kern schreiben: ganzer Text oder der Teil
/// vor „: “. Längere stehen vor kürzeren mit demselben Anfang.
const GRUENDE: [Wort; 28] = [
    Wort::neu("Gesamtwert", "total value"),
    Wort::neu("Zeile nicht zugeordnet", "Line not assigned"),
    Wort::neu(
        "Vor- und Nachname vertauscht?",
        "First and last name swapped?",
    ),
    Wort::neu("Genitiv-s?", "Genitive -s?"),
    Wort::neu("von KI eingetragen", "entered by AI"),
    Wort::neu("von KI erledigt", "settled by AI"),
    Wort::neu("unsicher gelesen", "uncertain reading"),
    Wort::neu("Person nicht eindeutig", "person ambiguous"),
    Wort::neu(
        "Hausnummer bisher nicht bekannt",
        "house number not known so far",
    ),
    Wort::neu("Hausnummer unvollständig", "house number incomplete"),
    Wort::neu("Hausnummer außer der Reihe", "house number out of sequence"),
    Wort::neu("Hausnummer nicht erkannt", "house number not recognized"),
    Wort::neu("zweites Datum zur Person", "second date for the person"),
    Wort::neu("Datum ohne Namen", "date without a name"),
    Wort::neu("Datum ohne eindeutiges Jahr", "date without a clear year"),
    Wort::neu("Zusatz ohne Person", "addition without a person"),
    Wort::neu(
        "Witwe ohne Nachnamen, Nachname vom Vorgänger übernommen",
        "widow without a last name, last name taken from the predecessor",
    ),
    Wort::neu("Wert ohne Gebäude", "value without a building"),
    Wort::neu("zwei Werte in einer Zelle", "two values in one cell"),
    Wort::neu("Wert unklar", "value unclear"),
    Wort::neu(
        "„wie oben“ ohne Bezug",
        "„wie oben“ (as above) without a reference",
    ),
    Wort::neu("Anhang ohne Hausnummer", "appendix without a house number"),
    Wort::neu("Jahr unplausibel", "year implausible"),
    Wort::neu("Jahr nicht erkannt", "year not recognized"),
    Wort::neu("Name ohne Vornamen", "name without a first name"),
    Wort::neu("unbekannter Zusatz", "unknown addition"),
    Wort::neu("weitere Nummer", "additional number"),
    Wort::neu("vor der ersten Hausnummer", "before the first house number"),
];

/// Ein oder mehrere Prüfgründe, wie sie an der Fundstelle stehen (mehrere mit „; “).
pub fn pruefgrund(text: &str) -> String {
    if !sprache::englisch() {
        return text.to_string();
    }
    text.split("; ")
        .map(ein_grund)
        .collect::<Vec<_>>()
        .join("; ")
        .replace('“', "”")
        .replace('„', "“")
}

/// Begründung einer vorgeschlagenen Hauszuordnung („Belege: Graus, Weber“).
pub fn begruendung(text: &str) -> String {
    match text.strip_prefix("Belege: ") {
        Some(namen) => trf!("Belege: {namen}", "Evidence: {namen}"),
        None => text.to_string(),
    }
}

/// Ganze Zahl mit Trenner für die Tausender: „1.050“, englisch “1,050”.
pub fn tausender(n: u64) -> String {
    let s = n.to_string();
    let mut aus = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            aus.push_str(tr!(".", ","));
        }
        aus.push(c);
    }
    aus
}

/// Mit deutschen Anführungszeichen; `pruefgrund` tauscht sie am Ende alle.
fn ein_grund(t: &str) -> String {
    // „Zeile 12: Jahr „1x“ nicht erkannt“, „Zeile 3 ohne Namen: „Schmied““
    if let Some(rest) = t.strip_prefix("Zeile ") {
        let ziffern = rest.chars().take_while(char::is_ascii_digit).count();
        let (nr, nach) = rest.split_at(ziffern);
        if ziffern > 0 {
            if let Some(g) = nach.strip_prefix(": ") {
                return format!("Line {nr}: {}", ein_grund(g));
            }
            if let Some(g) = nach.strip_prefix(" ohne Namen") {
                return format!("Line {nr} without a name{g}");
            }
        }
    }
    if let Some(g) = t.strip_prefix("Zeile ohne Namen") {
        return format!("Line without a name{g}");
    }
    if let Some(g) = t
        .strip_prefix("Haus ")
        .and_then(|r| r.strip_suffix(", Zählung offen"))
    {
        return format!("House {g}, numbering open");
    }
    // Das Wort der Quelle steht mitten im Satz.
    for (vor, nach, en_vor, en_nach) in [
        (
            "Hausnummer „",
            "“ nicht erkannt",
            "house number „",
            "“ not recognized",
        ),
        ("Jahr „", "“ nicht erkannt", "year „", "“ not recognized"),
        (
            "Datum „",
            "“ ohne eindeutiges Jahr",
            "date „",
            "“ without a clear year",
        ),
    ] {
        if let Some(wort) = t.strip_prefix(vor).and_then(|r| r.strip_suffix(nach)) {
            return format!("{en_vor}{wort}{en_nach}");
        }
    }
    for g in GRUENDE {
        if let Some(rest) = t.strip_prefix(g.de)
            && (rest.is_empty() || rest.starts_with(':') || rest.starts_with(" („"))
        {
            return format!("{}{rest}", g.en);
        }
    }
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gruende_auf_englisch() {
        for (de, en) in [
            ("Zeile nicht zugeordnet: und", "Line not assigned: und"),
            (
                "Zeile 12: Jahr „1x“ nicht erkannt",
                "Line 12: year „1x“ not recognized",
            ),
            (
                "Zeile 3 ohne Namen: „Schmied“",
                "Line 3 without a name: „Schmied“",
            ),
            ("Haus 12, Zählung offen", "House 12, numbering open"),
            (
                "unbekannter Zusatz: Ki. („Killian Graus Ki.“)",
                "unknown addition: Ki. („Killian Graus Ki.“)",
            ),
            ("Lesepult: Name: unklar", "Lesepult: Name: unklar"),
            ("etwas Eigenes", "etwas Eigenes"),
        ] {
            assert_eq!(ein_grund(de), en);
        }
        assert_eq!(pruefgrund("von KI eingetragen"), "von KI eingetragen");
    }
}
