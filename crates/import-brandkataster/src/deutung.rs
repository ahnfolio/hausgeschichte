//! Einen Block deuten: Personen, Gebäude, Lage, Bemerkung und Prüfgründe.
//!
//! Die Regeln sind bewusst vorsichtig: Was nicht eindeutig zu deuten ist, bekommt
//! einen Prüfgrund und bleibt im Originaltext sichtbar.

use std::sync::LazyLock;

use kern::{Bedeutung, Folge, Zuordnungsregeln};
use regex::Regex;

use crate::bloecke::Block;
use crate::layout::{Layout, Spaltenrolle};
use crate::namen::{self, Name, Zusatz};
use crate::ods::Zeile;
use crate::wortlisten::GEBAEUDE;

/// Eine Nennung einer Person an dieser Fundstelle.
#[derive(Debug, Clone, PartialEq)]
pub struct Nennung {
    pub name: Name,
    /// „Besitzer“, „Eintritt“ oder „Austritt“.
    pub typ: String,
    pub reihenfolge: u32,
    pub datum_text: Option<String>,
    /// Gespeicherter Wert der Datumszelle, falls das Datum aus einer stammt.
    pub iso: Option<String>,
    pub notizen: Option<String>,
    /// Wie die Nennung zur vorigen steht („und“: gemeinsam, „nun“: Nachfolger), nach den
    /// Zuordnungsregeln.
    pub folge: Option<Folge>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GebaeudeZeile {
    pub bezeichnung: String,
    pub wert_fl: Option<i64>,
    pub wert_text: Option<String>,
    pub datum_text: Option<String>,
    pub iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Deutung {
    /// Alle Zeilen des Blocks, Zellen mit Tab, Zeilen mit Zeilenumbruch.
    pub originaltext: String,
    pub nennungen: Vec<Nennung>,
    pub gebaeude: Vec<GebaeudeZeile>,
    pub lage: Option<String>,
    pub bemerkung: Option<String>,
    pub pruefgruende: Vec<String>,
}

static DATUM_ZEILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:(?:den|Den|d\.)\s+)?\d{1,2}\.\s*\p{L}+\.?\s+\d{4}$|^(?:Jan|Febr?|März|Apr|Mai|Jun|Jul|Aug|Sept?|Okt?|Nov|Dez)\p{L}*\.?\s+\d{4}$|^\d{1,2}\.\d{1,2}\.\d{2,4}$",
    )
    .unwrap()
});
static AUFZAEHLUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-g]\.\s+").unwrap());
static NUR_ZIFFERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").unwrap());
static ALT_NEU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+ \d+$").unwrap());
static ZWEI_ZAHLEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+\D+\d+").unwrap());

const VERBINDER_AM_ENDE: [&str; 5] = [" mit", " und", " samt", " an", " in"];
const VERBINDER_AM_ANFANG: [&str; 3] = ["mit ", "und ", "samt "];
const LAGE_ANFANG: [&str; 15] = [
    "in der ",
    "an der ",
    "der ",
    "die ",
    "ausserhalb",
    "im ",
    "obern ",
    "oberen ",
    "mitern ",
    "mittlern ",
    "untern ",
    "unteren ",
    "hintern ",
    "neben ",
    "dem ",
];
const LAGE_ENDE: [&str; 7] = [
    "genannt", "gasse", "Gasse", "Dorf", "Dorfe", "straße", "Straße",
];

fn ist_lage(text: &str) -> bool {
    LAGE_ANFANG.iter().any(|a| text.starts_with(a)) || LAGE_ENDE.iter().any(|e| text.ends_with(e))
}

/// Was zuletzt gedeutet wurde (für Fortsetzungszeilen).
#[derive(Clone, Copy, PartialEq)]
enum Zuletzt {
    Nichts,
    Person,
    Gebaeude,
}

struct Deuter<'r> {
    /// Hausnummer des Eintrags; eine andere Nummer in einer Gebäudezeile ist eine Nebennummer.
    hausnummer: String,
    regeln: &'r Zuordnungsregeln,
    /// Laufende Zeile des Blocks und der Zelltext, aus dem gerade ein Name gelesen wird.
    zeile_nr: usize,
    roh: String,
    /// Je Besitzer-Nennung (Index) die Zeile und der Zelltext, wie gelesen.
    herkunft: Vec<(usize, usize, String)>,
    layout: Layout,
    d: Deutung,
    reihenfolge: u32,
    voriger_mit_und: bool,
    zuletzt: Zuletzt,
    lage: Vec<String>,
    bemerkung: Vec<String>,
}

/// Deutet einen Block nach den Vorgaben der Zuordnungsregeln.
pub fn deuten(block: &Block) -> Deutung {
    deuten_mit(block, &Zuordnungsregeln::vorgaben())
}

/// Deutet einen Block nach den Zuordnungsregeln des Projekts.
pub fn deuten_mit(block: &Block, regeln: &Zuordnungsregeln) -> Deutung {
    let originaltext = block
        .zeilen
        .iter()
        .map(|z| {
            z.zellen
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut deuter = Deuter {
        hausnummer: block.hausnummer.clone(),
        regeln,
        zeile_nr: 0,
        roh: String::new(),
        herkunft: Vec::new(),
        layout: block.buch.layout(),
        d: Deutung {
            originaltext,
            ..Default::default()
        },
        reihenfolge: 0,
        voriger_mit_und: false,
        zuletzt: Zuletzt::Nichts,
        lage: Vec::new(),
        bemerkung: Vec::new(),
    };
    for (i, z) in block.zeilen.iter().enumerate() {
        deuter.zeile_nr = i;
        deuter.zeile(z);
    }
    deuter.folgen();
    let mut d = deuter.d;
    d.lage = (!deuter.lage.is_empty()).then(|| deuter.lage.join("; "));
    d.bemerkung = (!deuter.bemerkung.is_empty()).then(|| deuter.bemerkung.join("; "));
    d
}

impl Deuter<'_> {
    /// Folge der Besitzer-Nennungen aus den Zeilen des Blocks (siehe
    /// `Zuordnungsregeln::folge_bestimmen`).
    fn folgen(&mut self) {
        let zeilen: Vec<&str> = self.d.originaltext.split('\n').collect();
        let besitzer: Vec<(usize, &str)> = self
            .herkunft
            .iter()
            .map(|(_, z, roh)| (*z, roh.as_str()))
            .collect();
        let gebaeude: Vec<&str> = self
            .d
            .gebaeude
            .iter()
            .map(|g| g.bezeichnung.as_str())
            .collect();
        let folgen = self.regeln.folge_bestimmen(&zeilen, &besitzer, &gebaeude);
        for ((i, _, _), f) in self.herkunft.iter().zip(folgen) {
            self.d.nennungen[*i].folge = f;
        }
    }

    /// Eine Zeile, auf die eine Zuordnungsregel passt. `false`, wenn keine passt.
    fn regel(&mut self, text: &str) -> bool {
        let Some(t) = self.regeln.zeile(text) else {
            return false;
        };
        match t.regel.bedeutung {
            // die Folge ergibt sich am Ende aus den Zeilen; „und“ hält die Stufe
            Bedeutung::Nachfolger | Bedeutung::NachfolgerNachGebaeude => {}
            Bedeutung::Gemeinsam => self.voriger_mit_und = true,
            Bedeutung::Dieselbe | Bedeutung::Bemerkung => self.bemerkung.push(text.to_string()),
            Bedeutung::Abgang => self.bemerkung.push(match t.jahr {
                Some(j) => format!("abgegangen {j}"),
                None => text.to_string(),
            }),
            Bedeutung::Erben => match self.vorige_besitzer() {
                Some(_) => self.zusatz_an_vorige(Zusatz::Amt(text.to_string()), text),
                None => self.bemerkung.push(text.to_string()),
            },
        }
        true
    }

    fn zeile(&mut self, z: &Zeile) {
        let vorher = self.d.nennungen.len();
        match self.layout.name {
            Some(spalte) => {
                self.roh = z.text(spalte).trim().to_string();
                self.namensspalte(z.text(spalte).trim(), z.iso(spalte));
                self.gebaeudespalte(z, false);
            }
            // B VII 4: Namen und Gebäude in derselben Spalte
            None => self.gemischte_spalte(z),
        }
        let person = (self.d.nennungen.len() > vorher).then(|| self.d.nennungen.len() - 1);
        self.nebenspalten(z, person);
    }

    fn pruefgrund(&mut self, grund: impl Into<String>) {
        let grund = grund.into();
        if !self.d.pruefgruende.contains(&grund) {
            self.d.pruefgruende.push(grund);
        }
    }

    // ---------- Personen ----------

    fn namensspalte(&mut self, text: &str, iso: Option<&str>) {
        if text.is_empty() || text == "x" || text == "Eingetragen den" || text == "Eingetragen" {
            return;
        }
        if self.regel(text) {
            return;
        }
        if let Some((b, rest)) = self.regeln.vorn(text) {
            if b == Bedeutung::Gemeinsam {
                self.voriger_mit_und = true;
            }
            self.namensspalte(rest, iso);
        } else if DATUM_ZEILE.is_match(text) {
            self.datum_an_vorige(text, iso);
        } else if let Some((Bedeutung::Gemeinsam, rest)) = self.regeln.hinten(text)
            && namen::ist_name(rest)
        {
            let mut name = namen::deuten(rest);
            name.original = text.to_string();
            name.mit_und = true;
            self.person(name);
        } else if let Some(zusatz) = namen::nur_zusatz(text) {
            self.zusatz_an_vorige(zusatz, text);
        } else if let Some(vorname) = text.strip_prefix("Wittib ") {
            self.wittib(vorname.trim(), text);
        } else if namen::ist_name(text) {
            self.person(namen::deuten(text));
        } else {
            self.pruefgrund(format!("Zeile nicht zugeordnet: {text}"));
        }
    }

    fn person(&mut self, name: Name) {
        if !self.voriger_mit_und || self.reihenfolge == 0 {
            self.reihenfolge += 1;
        }
        self.voriger_mit_und = name.mit_und;
        for grund in name.pruefgruende.clone() {
            self.pruefgrund(format!("{grund} („{}“)", name.original));
        }
        self.herkunft
            .push((self.d.nennungen.len(), self.zeile_nr, self.roh.clone()));
        self.d.nennungen.push(Nennung {
            typ: "Besitzer".into(),
            reihenfolge: self.reihenfolge,
            datum_text: name.datum_text.clone(),
            iso: None,
            notizen: None,
            folge: None,
            name,
        });
        self.zuletzt = Zuletzt::Person;
    }

    fn vorige_besitzer(&mut self) -> Option<&mut Nennung> {
        self.d
            .nennungen
            .iter_mut()
            .rev()
            .find(|n| n.typ == "Besitzer")
    }

    fn datum_an_vorige(&mut self, text: &str, iso: Option<&str>) {
        match self.vorige_besitzer() {
            Some(n) if n.datum_text.is_none() => {
                n.datum_text = Some(text.to_string());
                n.iso = iso.map(str::to_string);
            }
            Some(_) => self.pruefgrund(format!("zweites Datum zur Person: {text}")),
            // sicher gelesen, nur ohne Namen: als Vermerk behalten
            None => self.bemerkung.push(format!("Datum ohne Namen: {text}")),
        }
    }

    fn zusatz_an_vorige(&mut self, zusatz: Zusatz, text: &str) {
        let Some(n) = self.vorige_besitzer() else {
            self.pruefgrund(format!("Zusatz ohne Person: {text}"));
            return;
        };
        fn anhaengen(feld: &mut Option<String>, wert: String) {
            *feld = Some(match feld.take() {
                Some(alt) => format!("{alt}, {wert}"),
                None => wert,
            });
        }
        match zusatz {
            Zusatz::Beruf(b) if n.name.beruf.is_none() => n.name.beruf = Some(b),
            Zusatz::Beruf(b) | Zusatz::Amt(b) => anhaengen(&mut n.name.zusatz, b),
            Zusatz::Stand(s) => {
                n.name.stand.get_or_insert(s.clone());
                anhaengen(&mut n.name.zusatz, s);
            }
        }
        n.name.original = format!("{} {text}", n.name.original);
    }

    /// „Wittib Kunegunde“ unter „Georg Weber“: die Witwe, Nachname vom Vorgänger.
    fn wittib(&mut self, vorname: &str, text: &str) {
        let Some(nachname) = self.vorige_besitzer().map(|n| n.name.nachname.clone()) else {
            self.person(namen::deuten(text));
            return;
        };
        self.person(Name {
            vorname: vorname.to_string(),
            nachname,
            zusatz: Some("Witwe".into()),
            stand: Some("Witwe".into()),
            original: text.to_string(),
            ..Default::default()
        });
        self.pruefgrund(format!(
            "Witwe ohne Nachnamen, Nachname vom Vorgänger übernommen („{text}“)"
        ));
    }

    // ---------- Gebäude ----------

    /// B VII 4: Personen, Zusätze und Gebäude in einer Spalte.
    fn gemischte_spalte(&mut self, z: &Zeile) {
        let text = z.text(self.layout.gebaeude).trim();
        self.roh = text.to_string();
        let hat_wert = !z.text(self.layout.wert).trim().is_empty();
        if !hat_wert
            && !text.is_empty()
            && !self.ist_fortsetzung(text)
            && !self.ist_gebaeudezeile(text)
        {
            if ist_lage(text) {
                self.lage.push(text.to_string());
            } else {
                self.namensspalte(text, None);
            }
            return;
        }
        self.gebaeudespalte(z, true);
    }

    fn ist_fortsetzung(&self, text: &str) -> bool {
        if self.zuletzt != Zuletzt::Gebaeude || AUFZAEHLUNG.is_match(text) {
            return false;
        }
        let voriges = self
            .d
            .gebaeude
            .last()
            .map_or("", |g| g.bezeichnung.as_str());
        VERBINDER_AM_ANFANG.iter().any(|v| text.starts_with(v))
            || VERBINDER_AM_ENDE.iter().any(|v| voriges.ends_with(v))
    }

    fn ist_gebaeudezeile(&self, text: &str) -> bool {
        let ohne = AUFZAEHLUNG.replace(text, "");
        AUFZAEHLUNG.is_match(text)
            || ohne
                .split_whitespace()
                .next()
                .is_some_and(|w| GEBAEUDE.contains(&w))
    }

    fn gebaeudespalte(&mut self, z: &Zeile, gemischt: bool) {
        let text = z.text(self.layout.gebaeude).trim();
        let wert = z.text(self.layout.wert).trim();
        if text.is_empty() && wert.is_empty() {
            return;
        }
        let (datum_text, iso) = self.gebaeudedatum(z);
        let nebennummer = kern::hausnummer::normalisieren(z.text(self.layout.nr).trim())
            .filter(|n| *n != self.hausnummer);
        let mit_nummer = |b: String| match &nebennummer {
            Some(n) => format!("{b} (Nr. {n})"),
            None => b,
        };
        if !wert.is_empty() {
            // ohne Bezeichnung: neue Schätzung des vorigen Gebäudes
            let bezeichnung = if text.is_empty() {
                match self.d.gebaeude.last() {
                    Some(g) => g.bezeichnung.clone(),
                    None => {
                        self.pruefgrund(format!("Wert ohne Gebäude: {wert}"));
                        return;
                    }
                }
            } else {
                mit_nummer(AUFZAEHLUNG.replace(text, "").to_string())
            };
            // „100 80“: alte und neue Schätzung desselben Gebäudes
            if let Some((alt, neu)) = ALT_NEU
                .is_match(wert)
                .then(|| wert.split_once(' '))
                .flatten()
            {
                for (w, d, i) in [(alt, None, None), (neu, datum_text, iso)] {
                    self.d.gebaeude.push(GebaeudeZeile {
                        bezeichnung: bezeichnung.clone(),
                        wert_fl: w.trim().parse().ok(),
                        wert_text: Some(w.trim().to_string()),
                        datum_text: d,
                        iso: i,
                    });
                }
                self.zuletzt = Zuletzt::Gebaeude;
                return;
            }
            let (wert_fl, wert_text) = self.wert(wert);
            self.d.gebaeude.push(GebaeudeZeile {
                bezeichnung,
                wert_fl,
                wert_text,
                datum_text,
                iso,
            });
            self.zuletzt = Zuletzt::Gebaeude;
        } else if self.ist_fortsetzung(text) {
            if let Some(g) = self.d.gebaeude.last_mut() {
                g.bezeichnung = format!("{} {text}", g.bezeichnung);
            }
        } else if self.ist_gebaeudezeile(text) {
            self.d.gebaeude.push(GebaeudeZeile {
                bezeichnung: mit_nummer(AUFZAEHLUNG.replace(text, "").to_string()),
                wert_fl: None,
                wert_text: None,
                datum_text,
                iso,
            });
            self.zuletzt = Zuletzt::Gebaeude;
        } else if ist_lage(text) {
            self.lage.push(text.to_string());
        } else if gemischt {
            self.namensspalte(text, None);
        } else if !self.regel(text) {
            self.pruefgrund(format!("Zeile nicht zugeordnet: {text}"));
        }
    }

    fn wert(&mut self, wert: &str) -> (Option<i64>, Option<String>) {
        let text = Some(wert.to_string());
        if NUR_ZIFFERN.is_match(wert) {
            return (wert.parse().ok(), text);
        }
        if wert.starts_with("ges.") {
            self.pruefgrund("Gesamtwert");
        } else if wert.contains('/') || ZWEI_ZAHLEN.is_match(wert) {
            self.pruefgrund("zwei Werte in einer Zelle");
        } else {
            self.pruefgrund(format!("Wert unklar: {wert}"));
        }
        (None, text)
    }

    /// Datum der Gebäudezeile (B VII 4): „„“ = wie oben, Rechnungsjahr angehängt.
    fn gebaeudedatum(&mut self, z: &Zeile) -> (Option<String>, Option<String>) {
        let Some(spalte) = self.layout.datum else {
            return (None, None);
        };
        let text = z.text(spalte).trim();
        let (mut datum, iso) = match text {
            "" => (None, None),
            "„" | "\"" | "“" => match self.d.gebaeude.last() {
                Some(g) => (
                    g.datum_text.as_deref().map(ohne_rechnungsjahr),
                    g.iso.clone(),
                ),
                None => {
                    self.pruefgrund("„wie oben“ ohne Bezug");
                    (None, None)
                }
            },
            _ => (Some(text.to_string()), z.iso(spalte).map(str::to_string)),
        };
        let rechnungsjahr = self
            .layout
            .spalte(Spaltenrolle::Rechnungsjahr)
            .map(|i| z.text(i).trim())
            .unwrap_or("");
        if !rechnungsjahr.is_empty() {
            datum = Some(match datum {
                Some(d) => format!("{d} ({rechnungsjahr})"),
                None => format!("({rechnungsjahr})"),
            });
        }
        (datum, iso)
    }

    // ---------- Nebenspalten ----------

    fn nebenspalten(&mut self, z: &Zeile, person: Option<usize>) {
        if let Some(i) = self.layout.spalte(Spaltenrolle::Einschreibung) {
            let text = z.text(i).trim();
            if !text.is_empty() {
                match person {
                    Some(p) => {
                        self.d.nennungen[p].datum_text = Some(text.to_string());
                        self.d.nennungen[p].iso = z.iso(i).map(str::to_string);
                    }
                    None => self.datum_an_vorige(text, z.iso(i)),
                }
            }
        }
        for rolle in [Spaltenrolle::Eintritt, Spaltenrolle::Austritt] {
            let Some(i) = self.layout.spalte(rolle) else {
                continue;
            };
            let text = z.text(i).trim();
            if text.is_empty() {
                continue;
            }
            if text == "übertragen" {
                if let Some(p) = person {
                    self.d.nennungen[p].notizen = Some("übertragen".into());
                }
                continue;
            }
            match person {
                Some(p) => {
                    let mut n = self.d.nennungen[p].clone();
                    n.typ = if rolle == Spaltenrolle::Eintritt {
                        "Eintritt"
                    } else {
                        "Austritt"
                    }
                    .into();
                    n.datum_text = Some(text.to_string());
                    n.iso = z.iso(i).map(str::to_string);
                    n.notizen = None;
                    self.d.nennungen.push(n);
                }
                None => self.bemerkung.push(format!(
                    "{} ohne Namen: {text}",
                    if rolle == Spaltenrolle::Eintritt {
                        "Eintritt"
                    } else {
                        "Austritt"
                    }
                )),
            }
        }
        if let Some(i) = self.layout.spalte(Spaltenrolle::Bemerkung) {
            let text = z.text(i).trim();
            if !text.is_empty() {
                self.bemerkung.push(text.to_string());
            }
        }
    }
}

fn ohne_rechnungsjahr(datum: &str) -> String {
    datum.split(" (pro ").next().unwrap_or(datum).to_string()
}
