//! Hausnummern: einheitliche Schreibweise und Sortierschlüssel.

use std::sync::LazyLock;

use regex::Regex;

static MUSTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?P<nr>\d+)\s*(?:(?P<bruch>1/2|½|1/3|⅓|2/3|⅔|1/4|¼|3/4|¾)|(?P<b>[a-z]))?(?P<weitere>(?:\s*(?:/|u\.)\s*\d+)*)(?P<offen>\s*/)?$",
    )
    .unwrap()
});
static WEITERE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());

/// Bruchteil einer Hausnummer: Zeichen und Wert.
fn bruch(text: &str) -> (&'static str, f64) {
    match text {
        "1/2" | "½" => ("½", 0.5),
        "1/3" | "⅓" => ("⅓", 0.33),
        "2/3" | "⅔" => ("⅔", 0.67),
        "1/4" | "¼" => ("¼", 0.25),
        _ => ("¾", 0.75),
    }
}

/// Einheitliche Schreibweise einer Hausnummer: „101“, „101 ½“, „207 ⅓“, „330 ¼“, „109 a“,
/// „43/44“, „88/89/90“; „4 u. 5“ wird „4/5“. Ein Schrägstrich ohne zweite Nummer („147/“)
/// fällt weg. Gibt `None` zurück, wenn der Text keine Hausnummer ist (etwa „330 1/9“).
pub fn normalisieren(text: &str) -> Option<String> {
    let teile = MUSTER.captures(text.trim())?;
    let mut nr = teile["nr"].to_string();
    if let Some(b) = teile.name("bruch") {
        nr.push(' ');
        nr.push_str(bruch(b.as_str()).0);
    } else if let Some(b) = teile.name("b") {
        nr.push(' ');
        nr.push_str(b.as_str());
    }
    // Weitere Nummern nur für Nachbarhäuser (aufsteigend, höchstens 5 weiter);
    // Kurzformen wie „186/7“ werden ausgeschrieben. Sonst ist es keine Hausnummer
    // (etwa eine Plan- oder Besitznummer wie „1/246“).
    let erste: u32 = teile["nr"].parse().ok()?;
    let mut vorige = erste;
    for weitere in WEITERE.find_iter(teile.name("weitere").map_or("", |m| m.as_str())) {
        let roh = weitere.as_str();
        let vorher = vorige.to_string();
        let voll: u32 = if roh.len() < vorher.len() {
            format!("{}{roh}", &vorher[..vorher.len() - roh.len()])
                .parse()
                .ok()?
        } else {
            roh.parse().ok()?
        };
        if voll <= vorige || voll - erste > 5 {
            return None;
        }
        nr.push('/');
        nr.push_str(&voll.to_string());
        vorige = voll;
    }
    Some(nr)
}

/// Wahr bei Nummern wie „147/“, deren zweiter Teil fehlt.
pub fn ist_unvollstaendig(text: &str) -> bool {
    MUSTER.captures(text.trim()).is_some_and(|t| {
        t.name("offen").is_some() && t.name("weitere").is_none_or(|w| w.as_str().is_empty())
    })
}

/// Sortierschlüssel einer normalisierten Hausnummer: „101 ½“ = 101,5, „109 b“ = 109,02,
/// „43/44“ = 43. Unbekannte Schreibweisen sortieren ans Ende.
pub fn sortierung(nummer: &str) -> f64 {
    let Some(teile) = MUSTER.captures(nummer.trim()) else {
        return f64::MAX;
    };
    let zahl: f64 = teile["nr"].parse().unwrap_or(f64::MAX);
    if let Some(b) = teile.name("bruch") {
        zahl + bruch(b.as_str()).1
    } else if let Some(b) = teile.name("b") {
        zahl + f64::from(b.as_str().as_bytes()[0] - b'a' + 1) / 100.0
    } else {
        zahl
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisieren_schreibweisen() {
        assert_eq!(normalisieren("101").as_deref(), Some("101"));
        assert_eq!(normalisieren(" 179 ½ ").as_deref(), Some("179 ½"));
        assert_eq!(normalisieren("382 1/2").as_deref(), Some("382 ½"));
        assert_eq!(normalisieren("101 1/2").as_deref(), Some("101 ½"));
        assert_eq!(normalisieren("109 a").as_deref(), Some("109 a"));
        assert_eq!(normalisieren("109a").as_deref(), Some("109 a"));
        assert_eq!(normalisieren("x"), None);
        assert_eq!(normalisieren(""), None);
        assert_eq!(normalisieren("Zur Beglaubigung"), None);
        assert_eq!(normalisieren("1. Philipp Herlein"), None);
    }

    #[test]
    fn normalisieren_doppel_und_drittel() {
        assert_eq!(normalisieren("43/44").as_deref(), Some("43/44"));
        assert_eq!(normalisieren("88/90").as_deref(), Some("88/90"));
        assert_eq!(normalisieren("147/").as_deref(), Some("147"));
        assert_eq!(normalisieren("207 1/3").as_deref(), Some("207 ⅓"));
        assert_eq!(normalisieren("Su.: 73609 Fl."), None);
    }

    #[test]
    fn weitere_brueche_und_mehrfachnummern() {
        assert_eq!(normalisieren("330 ¼").as_deref(), Some("330 ¼"));
        assert_eq!(normalisieren("371 1/4").as_deref(), Some("371 ¼"));
        assert_eq!(normalisieren("12 3/4").as_deref(), Some("12 ¾"));
        assert_eq!(normalisieren("12 2/3").as_deref(), Some("12 ⅔"));
        assert_eq!(normalisieren("330 ½ ").as_deref(), Some("330 ½"));
        assert_eq!(normalisieren("4 u. 5").as_deref(), Some("4/5"));
        assert_eq!(normalisieren("88/89/90").as_deref(), Some("88/89/90"));
        // kein Hausnummern-Bruch: bleibt unerkannt
        assert_eq!(normalisieren("330 1/9"), None);
        assert_eq!(normalisieren("151 206"), None);
        assert!((sortierung("330 ¼") - 330.25).abs() < 1e-9);
        assert!((sortierung("12 ¾") - 12.75).abs() < 1e-9);
        assert_eq!(sortierung("88/89/90"), 88.0);
    }

    #[test]
    fn mehrfachnummern_nur_fuer_nachbarn() {
        assert_eq!(
            normalisieren("186/7").as_deref(),
            Some("186/187"),
            "Kurzform"
        );
        assert_eq!(normalisieren("113/4").as_deref(), Some("113/114"));
        assert_eq!(normalisieren("250/251").as_deref(), Some("250/251"));
        assert_eq!(normalisieren("88/90").as_deref(), Some("88/90"));
        // keine Nachbarn: Plan- oder Besitznummer, keine Hausnummer
        assert_eq!(normalisieren("1/246"), None);
        assert_eq!(normalisieren("209/316"), None);
        assert_eq!(normalisieren("167/5"), None);
        assert_eq!(normalisieren("1/28/1/594"), None);
    }

    #[test]
    fn unvollstaendig_erkannt() {
        assert!(ist_unvollstaendig("147/"));
        assert!(!ist_unvollstaendig("43/44"));
        assert!(!ist_unvollstaendig("101"));
    }

    #[test]
    fn sortierung_werte() {
        assert_eq!(sortierung("101"), 101.0);
        assert_eq!(sortierung("101 ½"), 101.5);
        assert_eq!(sortierung("109 a"), 109.01);
        assert_eq!(sortierung("109 b"), 109.02);
        assert_eq!(sortierung("43/44"), 43.0);
        assert!((sortierung("207 ⅓") - 207.33).abs() < 1e-9);
    }
}
