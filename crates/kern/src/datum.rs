//! Jahr und ISO-Datum aus Datumsangaben, wie sie in den Quellen stehen.

use std::sync::LazyLock;

use regex::Regex;

/// Jahre außerhalb dieses Bereichs gelten als Lesefehler.
pub const JAHRE: std::ops::RangeInclusive<i32> = 1500..=1950;

static VIERSTELLIG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{4})\b").unwrap());
static RECHNUNGSJAHR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{4}/\d{2}").unwrap());
static TAG_MONAT_JAHR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{1,2})\.\s*([A-Za-zÄÖÜäöü]+)\.?\s+(\d{4})\b").unwrap());
static ZIFFERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})\.(\d{1,2})\.(\d{4})$").unwrap());

/// Das Jahr einer Angabe, nur wenn es eindeutig ist. Ein ISO-Wert aus der Datumszelle gewinnt.
pub fn jahr_aus(text: &str, iso: Option<&str>) -> Option<i32> {
    if let Some(iso) = iso {
        return iso.get(..4)?.parse().ok().filter(|j| JAHRE.contains(j));
    }
    if RECHNUNGSJAHR.is_match(text) {
        return None;
    }
    let mut jahre = VIERSTELLIG.captures_iter(text).map(|c| c[1].parse::<i32>());
    let jahr = jahre.next()?.ok()?;
    if jahre.next().is_some() || !JAHRE.contains(&jahr) {
        return None;
    }
    Some(jahr)
}

/// Das Datum als `JJJJ-MM-TT`, nur wenn Tag, Monat und Jahr feststehen.
pub fn iso_aus(text: &str, iso: Option<&str>) -> Option<String> {
    if let Some(iso) = iso {
        return iso.get(..10).map(str::to_string);
    }
    let text = text.trim();
    let (tag, monat, jahr): (u32, u32, i32) = if let Some(c) = ZIFFERN.captures(text) {
        (c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?)
    } else {
        let c = TAG_MONAT_JAHR.captures(text)?;
        (c[1].parse().ok()?, monat_aus(&c[2])?, c[3].parse().ok()?)
    };
    if !JAHRE.contains(&jahr)
        || !(1..=12).contains(&monat)
        || tag < 1
        || tag > tage_im_monat(jahr, monat)
    {
        return None;
    }
    Some(format!("{jahr:04}-{monat:02}-{tag:02}"))
}

fn monat_aus(wort: &str) -> Option<u32> {
    let w = wort.to_lowercase();
    Some(match w.as_str() {
        "januar" | "jänner" | "jenner" | "jan" => 1,
        "februar" | "febr" | "feb" => 2,
        "märz" | "merz" => 3,
        "april" | "apr" => 4,
        "mai" => 5,
        "juni" | "junius" => 6,
        "juli" | "julius" => 7,
        "august" | "aug" => 8,
        "september" | "sept" | "sep" => 9,
        "oktober" | "october" | "okt" | "ok" => 10,
        "november" | "nov" => 11,
        "dezember" | "december" | "dez" => 12,
        _ => return None,
    })
}

fn tage_im_monat(jahr: i32, monat: u32) -> u32 {
    match monat {
        2 if (jahr % 4 == 0 && jahr % 100 != 0) || jahr % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jahr_aus_texten() {
        assert_eq!(jahr_aus("5. November 1828", None), Some(1828));
        assert_eq!(jahr_aus("den 29. Julius 1798", None), Some(1798));
        assert_eq!(jahr_aus("Ok. 1823", None), Some(1823));
        assert_eq!(jahr_aus("25.11.02", Some("1802-11-25")), Some(1802));
        assert_eq!(jahr_aus("pro 1859/60", None), None);
        assert_eq!(jahr_aus("1. Oktober 1817 – 1830", None), None);
        assert_eq!(jahr_aus("1350", None), None);
        assert_eq!(jahr_aus("20.07.1770", None), Some(1770));
    }

    #[test]
    fn iso_aus_texten() {
        assert_eq!(
            iso_aus("5. November 1828", None).as_deref(),
            Some("1828-11-05")
        );
        assert_eq!(
            iso_aus("den 29. Julius 1798", None).as_deref(),
            Some("1798-07-29")
        );
        assert_eq!(
            iso_aus("29. Juli 1798", None).as_deref(),
            Some("1798-07-29")
        );
        assert_eq!(iso_aus("Ok. 1823", None), None);
        assert_eq!(
            iso_aus("25.11.02", Some("1802-11-25")).as_deref(),
            Some("1802-11-25")
        );
        assert_eq!(iso_aus("20.07.1770", None).as_deref(), Some("1770-07-20"));
        assert_eq!(iso_aus("31. Februar 1830", None), None);
        assert_eq!(
            iso_aus("15. Jenner 1802", None).as_deref(),
            Some("1802-01-15")
        );
        assert_eq!(
            iso_aus("d. 5. Febr. 1803", None).as_deref(),
            Some("1803-02-05")
        );
        assert_eq!(
            iso_aus("erhöht am 1. Mai 1850", None).as_deref(),
            Some("1850-05-01")
        );
    }
}
