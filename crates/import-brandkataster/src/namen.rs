//! Namenszeilen deuten: Vorname, Nachname, Zusätze (Beruf, Amt, Stand).

use std::sync::LazyLock;

use regex::Regex;

use crate::wortlisten::{AEMTER, BERUFE, GEBAEUDE, INSTITUTIONEN, STAENDE, VORNAMEN};

/// Ein gedeuteter Name. `original` ist die Zeile unverändert (getrimmt).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Name {
    pub vorname: String,
    pub nachname: String,
    pub zusatz: Option<String>,
    pub stand: Option<String>,
    pub beruf: Option<String>,
    pub jahr: Option<i32>,
    /// Datum am Zeilenende („Georg Bauermes 11.6.1835“), wie geschrieben.
    pub datum_text: Option<String>,
    pub original: String,
    pub pruefgruende: Vec<String>,
    /// Die Zeile endete auf „und“: die nächste Person ist gemeinsam genannt.
    pub mit_und: bool,
}

/// Eine Zeile, die nur aus einem Zusatz besteht („Müller“, „des Gerichts“).
#[derive(Debug, Clone, PartialEq)]
pub enum Zusatz {
    Beruf(String),
    Amt(String),
    Stand(String),
}

static AUFZAEHLUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-g]\.\s+").unwrap());
static UND_AM_ENDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+und$").unwrap());
static DATUM_AM_ENDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+(\d{1,2}\.\d{1,2}\.\d{4}|\d{1,2}\.\s*\p{L}+\.?\s+\d{4}|\d{4})$").unwrap()
});
static SOHN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\p{Lu}\p{L}*\.? Sohn|\p{Lu}\p{L}*\.? S\.)$").unwrap());
static ZIFFER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d").unwrap());

fn ist_vorname(w: &str) -> bool {
    VORNAMEN.contains(&w)
}

/// Zusatz für einen Text aus einem oder zwei Wörtern.
fn zusatz_fuer(text: &str) -> Option<Zusatz> {
    if BERUFE.contains(&text) {
        return Some(Zusatz::Beruf(text.to_string()));
    }
    if AEMTER.contains(&text) {
        return Some(Zusatz::Amt(text.to_string()));
    }
    if let Some((_, einheitlich)) = STAENDE.iter().find(|(w, _)| *w == text) {
        return Some(Zusatz::Stand(einheitlich.to_string()));
    }
    if SOHN.is_match(text) {
        return Some(Zusatz::Stand(text.to_string()));
    }
    None
}

/// Die ganze Zeile ist nur ein Beruf, Amt oder Stand.
pub fn nur_zusatz(zeile: &str) -> Option<Zusatz> {
    zusatz_fuer(zeile.trim())
}

fn ist_institution(text: &str, erstes: &str) -> bool {
    INSTITUTIONEN.contains(&text) || INSTITUTIONEN.contains(&erstes)
}

/// Sieht die Zeile wie ein Personenname (oder eine Institution) aus?
pub fn ist_name(zeile: &str) -> bool {
    let t = AUFZAEHLUNG.replace(zeile.trim(), "");
    let t = UND_AM_ENDE.replace(&t, "");
    let t = DATUM_AM_ENDE.replace(&t, "");
    let woerter: Vec<&str> = t.split_whitespace().collect();
    let Some(erstes) = woerter.first() else {
        return false;
    };
    if ist_institution(&t, erstes) {
        return true;
    }
    // „Häcker ledig“, „Müller allein“: Beruf mit Zusatz, kein Name
    let beruf_mit_zusatz = BERUFE.contains(erstes)
        && woerter[1..].iter().any(|w| {
            w.chars().next().is_some_and(char::is_lowercase) || STAENDE.iter().any(|(s, _)| s == w)
        });
    woerter.len() >= 2
        && !beruf_mit_zusatz
        && !woerter[1..].iter().any(|w| GEBAEUDE.contains(w))
        && erstes.chars().next().is_some_and(char::is_uppercase)
        && !GEBAEUDE.contains(erstes)
        && !ZIFFER.is_match(&t)
}

/// Genitiv-s weg, außer nach Vokal oder s („Webers“ → „Weber“, „Endres“ bleibt).
fn ohne_genitiv(wort: &str) -> String {
    let zeichen: Vec<char> = wort.chars().collect();
    match zeichen.as_slice() {
        [.., vor, 's'] if !"aeiouäöüsAEIOU".contains(*vor) => {
            zeichen[..zeichen.len() - 1].iter().collect()
        }
        _ => wort.to_string(),
    }
}

pub fn deuten(zeile: &str) -> Name {
    let original = zeile.trim().to_string();
    let mut name = Name {
        original: original.clone(),
        ..Default::default()
    };

    // 1. Aufzählung, „und“, Datum oder Jahr am Ende
    let mut t = AUFZAEHLUNG.replace(&original, "").to_string();
    if UND_AM_ENDE.is_match(&t) {
        name.mit_und = true;
        t = UND_AM_ENDE.replace(&t, "").to_string();
    }
    if let Some(c) = DATUM_AM_ENDE.captures(&t) {
        let datum = c[1].to_string();
        name.jahr = kern::datum::jahr_aus(&datum, None);
        name.datum_text = Some(datum);
        t = DATUM_AM_ENDE.replace(&t, "").to_string();
    }
    let mut woerter: Vec<String> = t.split_whitespace().map(str::to_string).collect();
    let Some(erstes) = woerter.first().cloned() else {
        name.nachname = original;
        name.pruefgruende.push("Name ohne Vornamen".into());
        return name;
    };

    // 2. Institution
    if ist_institution(&woerter.join(" "), &erstes) {
        name.nachname = woerter.join(" ");
        name.zusatz = Some("Institution".into());
        return name;
    }

    // 3. Zusätze von rechts, solange zwei Wörter bleiben
    let mut zusaetze: Vec<String> = Vec::new();
    let mut witwe = false;
    loop {
        let n = woerter.len();
        let zwei = (n >= 4).then(|| woerter[n - 2..].join(" "));
        let (laenge, zusatz) = match zwei.as_deref().and_then(zusatz_fuer) {
            Some(z) => (2, z),
            None => match (n >= 3).then(|| zusatz_fuer(&woerter[n - 1])).flatten() {
                Some(z) => (1, z),
                None => break,
            },
        };
        // Bleiben nur Vornamen übrig, ist das Wort der Nachname („Johann Georg Weber“).
        if matches!(zusatz, Zusatz::Beruf(_))
            && woerter[..n - laenge].iter().all(|w| ist_vorname(w))
        {
            break;
        }
        woerter.truncate(n - laenge);
        match zusatz {
            Zusatz::Beruf(b) if name.beruf.is_none() => name.beruf = Some(b),
            Zusatz::Beruf(b) | Zusatz::Amt(b) => zusaetze.push(b),
            Zusatz::Stand(s) => {
                witwe |= s == "Witwe";
                if s != "Witwe" {
                    zusaetze.push(s.clone());
                }
                name.stand.get_or_insert(s);
            }
        }
    }
    zusaetze.reverse();

    // 4. Witwe: „Vorname Nachname(s) W.“
    if witwe {
        let nachname = ohne_genitiv(woerter.last().map_or("", String::as_str));
        let vorname = woerter[..woerter.len().saturating_sub(1)].join(" ");
        name.nachname = nachname;
        let mut z = if vorname.is_empty() {
            "Witwe".to_string()
        } else {
            format!("Witwe des {vorname}")
        };
        for weiteres in &zusaetze {
            z.push_str(", ");
            z.push_str(weiteres);
        }
        name.zusatz = Some(z);
        return name;
    }

    // 5. Vorname(n) und Nachname, Rest als unbekannter Zusatz
    let rest: Vec<String> = match woerter.len() {
        1 => {
            name.nachname = woerter[0].clone();
            name.pruefgruende.push("Name ohne Vornamen".into());
            vec![]
        }
        n if n >= 3 && ist_vorname(&woerter[1]) => {
            name.vorname = woerter[..2].join(" ");
            name.nachname = woerter[2].clone();
            woerter[3..].to_vec()
        }
        _ => {
            name.vorname = woerter[0].clone();
            name.nachname = woerter[1].clone();
            woerter[2..].to_vec()
        }
    };
    if !rest.is_empty() {
        let unbekannt = rest.join(" ");
        name.pruefgruende
            .push(format!("unbekannter Zusatz: {unbekannt}"));
        zusaetze.insert(0, unbekannt);
    }
    if !zusaetze.is_empty() {
        name.zusatz = Some(zusaetze.join(", "));
    }

    // 6. Vertauscht?
    if !name.vorname.is_empty() && ist_vorname(&name.nachname) && !ist_vorname(&erstes) {
        name.pruefgruende
            .push("Vor- und Nachname vertauscht?".into());
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    type Fall<'a> = (
        &'a str,
        &'a str,
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
        Option<&'a str>,
        Option<i32>,
        bool,
    );

    #[test]
    fn tabelle() {
        let faelle: &[Fall] = &[
            (
                "Georg Kilian alt",
                "Georg",
                "Kilian",
                Some("alt"),
                Some("alt"),
                None,
                None,
                false,
            ),
            (
                "Joseph Friedrich jg.",
                "Joseph",
                "Friedrich",
                Some("jung"),
                Some("jung"),
                None,
                None,
                false,
            ),
            (
                "Georg Günter Beder",
                "Georg",
                "Günter",
                None,
                None,
                Some("Beder"),
                None,
                false,
            ),
            (
                "Jörg Seubert Schultheis",
                "Jörg",
                "Seubert",
                Some("Schultheis"),
                None,
                None,
                None,
                false,
            ),
            (
                "Georg Weber",
                "Georg",
                "Weber",
                None,
                None,
                None,
                None,
                false,
            ),
            (
                "Niclaus Webers W.",
                "",
                "Weber",
                Some("Witwe des Niclaus"),
                Some("Witwe"),
                None,
                None,
                false,
            ),
            (
                "Kilian Heßdörffer W.",
                "",
                "Heßdörffer",
                Some("Witwe des Kilian"),
                Some("Witwe"),
                None,
                None,
                false,
            ),
            (
                "Balzer Endres W.",
                "",
                "Endres",
                Some("Witwe des Balzer"),
                Some("Witwe"),
                None,
                None,
                false,
            ),
            (
                "Michel Kilians W.",
                "",
                "Kilian",
                Some("Witwe des Michel"),
                Some("Witwe"),
                None,
                None,
                false,
            ),
            (
                "Johann Georg Reusch",
                "Johann Georg",
                "Reusch",
                None,
                None,
                None,
                None,
                false,
            ),
            (
                "Michel Bauer Fritzen",
                "Michel",
                "Bauer",
                Some("Fritzen"),
                None,
                None,
                None,
                true,
            ),
            (
                "Günzler Andreas Müller",
                "Günzler",
                "Andreas",
                None,
                None,
                Some("Müller"),
                None,
                true,
            ),
            (
                "a. Adam Rein Beck und",
                "Adam",
                "Rein",
                None,
                None,
                Some("Beck"),
                None,
                false,
            ),
            (
                "Friedrich Günzler 1834",
                "Friedrich",
                "Günzler",
                None,
                None,
                None,
                Some(1834),
                false,
            ),
            (
                "Anton Blaß Karls Sohn",
                "Anton",
                "Blaß",
                Some("Karls Sohn"),
                Some("Karls Sohn"),
                None,
                None,
                false,
            ),
            (
                "Georg Weber ledig",
                "Georg",
                "Weber",
                Some("ledig"),
                Some("ledig"),
                None,
                None,
                false,
            ),
            (
                "Killian Graus Ki.",
                "Killian",
                "Graus",
                Some("Ki."),
                None,
                None,
                None,
                true,
            ),
            (
                "Gemeinde",
                "",
                "Gemeinde",
                Some("Institution"),
                None,
                None,
                None,
                false,
            ),
            (
                "Niclaus Günter des Gerichts",
                "Niclaus",
                "Günter",
                Some("des Gerichts"),
                None,
                None,
                None,
                false,
            ),
            (
                "Michael Seubert Jung",
                "Michael",
                "Seubert",
                Some("jung"),
                Some("jung"),
                None,
                None,
                false,
            ),
            (
                "Johann Blaß Kasp. S.",
                "Johann",
                "Blaß",
                Some("Kasp. S."),
                Some("Kasp. S."),
                None,
                None,
                false,
            ),
            (
                "Joseph Endres Schreiner",
                "Joseph",
                "Endres",
                None,
                None,
                Some("Schreiner"),
                None,
                false,
            ),
            (
                "Georg Bauermes 11.6.1835",
                "Georg",
                "Bauermes",
                None,
                None,
                None,
                Some(1835),
                false,
            ),
            (
                "Gemeinde Zellingen",
                "",
                "Gemeinde Zellingen",
                Some("Institution"),
                None,
                None,
                None,
                false,
            ),
            ("Petter", "", "Petter", None, None, None, None, true),
            (
                "Johann Georg Weber",
                "Johann Georg",
                "Weber",
                None,
                None,
                None,
                None,
                false,
            ),
            (
                "Georg Michel Bauer",
                "Georg Michel",
                "Bauer",
                None,
                None,
                None,
                None,
                false,
            ),
            (
                "Johann Endres Schuster",
                "Johann",
                "Endres",
                None,
                None,
                Some("Schuster"),
                None,
                false,
            ),
            (
                "Kaspar Mays Witt.",
                "",
                "May",
                Some("Witwe des Kaspar"),
                Some("Witwe"),
                None,
                None,
                false,
            ),
            (
                "Joseph Günter Jakob Sohn",
                "Joseph",
                "Günter",
                Some("Jakob Sohn"),
                Some("Jakob Sohn"),
                None,
                None,
                false,
            ),
            (
                "Philipp Bauermes Kinder",
                "Philipp",
                "Bauermes",
                Some("Kinder"),
                Some("Kinder"),
                None,
                None,
                false,
            ),
            (
                "Lorenz Schech 12. Juli 1831",
                "Lorenz",
                "Schech",
                None,
                None,
                None,
                Some(1831),
                false,
            ),
        ];
        for &(ein, vor, nach, zusatz, stand, beruf, jahr, pruefen) in faelle {
            let n = deuten(ein);
            assert_eq!(
                (
                    n.vorname.as_str(),
                    n.nachname.as_str(),
                    n.zusatz.as_deref(),
                    n.stand.as_deref(),
                    n.beruf.as_deref(),
                    n.jahr
                ),
                (vor, nach, zusatz, stand, beruf, jahr),
                "Eingabe „{ein}“"
            );
            assert_eq!(
                !n.pruefgruende.is_empty(),
                pruefen,
                "Prüfgründe für „{ein}“: {:?}",
                n.pruefgruende
            );
            assert_eq!(n.original, ein.trim());
        }
    }

    #[test]
    fn und_am_ende_gemerkt() {
        assert!(deuten("a. Adam Rein Beck und").mit_und);
        assert!(!deuten("b. Michel Goldstein Nagelschmied").mit_und);
    }

    #[test]
    fn pruefgruende_benannt() {
        assert_eq!(
            deuten("Michel Bauer Fritzen").pruefgruende,
            vec!["unbekannter Zusatz: Fritzen"]
        );
        assert_eq!(
            deuten("Günzler Andreas Müller").pruefgruende,
            vec!["Vor- und Nachname vertauscht?"]
        );
        assert_eq!(deuten("Petter").pruefgruende, vec!["Name ohne Vornamen"]);
    }

    #[test]
    fn nur_zusatz_zeilen() {
        assert_eq!(nur_zusatz("Müller"), Some(Zusatz::Beruf("Müller".into())));
        assert_eq!(
            nur_zusatz("des Gerichts"),
            Some(Zusatz::Amt("des Gerichts".into()))
        );
        assert_eq!(nur_zusatz("ledig"), Some(Zusatz::Stand("ledig".into())));
        assert_eq!(nur_zusatz("Georg Weber"), None);
        assert_eq!(nur_zusatz("Bauer"), Some(Zusatz::Beruf("Bauer".into())));
        assert_eq!(
            nur_zusatz("Feldgeschworener"),
            Some(Zusatz::Amt("Feldgeschworener".into()))
        );
    }

    #[test]
    fn namen_erkennen() {
        assert!(ist_name("Adam Rein"));
        assert!(ist_name("Friedrich Günzler 1834"));
        assert!(ist_name("Gemeinde"));
        assert!(ist_name("a. Adam Rein Beck und"));
        assert!(!ist_name("Wohnhaus"));
        assert!(!ist_name("Heu und Holzbau"));
        assert!(!ist_name("die Riethmühle genannt"));
        assert!(!ist_name("1 Haus"));
        assert!(!ist_name("Blaumühle"));
        assert!(!ist_name("Häcker ledig"));
        assert!(!ist_name("Müller allein"));
        assert!(!ist_name("Bauten Kalterhaus"));
        assert!(!ist_name("Häcker Witb."));
        assert!(!ist_name("Marktfähr halb"));
        assert!(ist_name("Georg Müller"));
    }
}
