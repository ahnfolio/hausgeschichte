//! Spalten zuordnen und aus den Zeilen Einträge bilden: je Eintrag eine Fundstelle mit Personen.
//!
//! Nichts wird geraten: Was sich nicht eindeutig lesen lässt (Hausnummer, Jahr, Zeile ohne
//! Namen), bleibt im Originaltext und wird als Prüfgrund vermerkt.

use kern::datum::{iso_aus, jahr_aus};
use kern::hausnummer::normalisieren;
use kern::{Bedeutung, Folge, Zuordnungsregeln};

use crate::lesen::{Tabelle, TabellenZeile};

/// Was in einer Spalte steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spalte {
    Ohne,
    Hausnummer,
    Stelle,
    /// Ganzer Name, Vorname zuerst („Johann Adam Kraus“).
    Name,
    /// Ganzer Name, Nachname zuerst („Adelmann Georg“), wie in alphabetischen Registern.
    NachnameVorname,
    Vorname,
    Nachname,
    Beruf,
    Zusatz,
    Rolle,
    Jahr,
    Datum,
    Bemerkung,
    /// Gebäudeart („Wohnhaus“, „Scheuer“); Folgezeilen mit einem Gebäude gehören zum Eintrag.
    Gebaeude,
    /// Versicherungswert („400“, „100 fl.“).
    Wert,
    /// Neuschätzung desselben Gebäudes.
    WertNeu,
}

impl Spalte {
    pub const ALLE: [Spalte; 16] = [
        Spalte::Ohne,
        Spalte::Hausnummer,
        Spalte::Stelle,
        Spalte::Name,
        Spalte::NachnameVorname,
        Spalte::Vorname,
        Spalte::Nachname,
        Spalte::Beruf,
        Spalte::Zusatz,
        Spalte::Rolle,
        Spalte::Jahr,
        Spalte::Datum,
        Spalte::Bemerkung,
        Spalte::Gebaeude,
        Spalte::Wert,
        Spalte::WertNeu,
    ];

    /// Bezeichnung in der Auswahl über der Spalte.
    pub fn name(self) -> &'static str {
        match self {
            Spalte::Ohne => tr!("nicht übernehmen", "do not import"),
            Spalte::Hausnummer => tr!("Hausnummer", "House number"),
            Spalte::Stelle => tr!("Stelle (Seite, Nr.)", "Place (page, no.)"),
            Spalte::Name => tr!("Vorname Nachname", "First name Last name"),
            Spalte::NachnameVorname => tr!("Nachname Vorname", "Last name First name"),
            Spalte::Vorname => tr!("Vorname", "First name"),
            Spalte::Nachname => tr!("Nachname", "Last name"),
            Spalte::Beruf => tr!("Beruf", "Occupation"),
            Spalte::Zusatz => tr!("Zusatz (W., alt …)", "Addition (W., alt …)"),
            Spalte::Rolle => tr!("Rolle", "Role"),
            Spalte::Jahr => tr!("Jahr", "Year"),
            Spalte::Datum => tr!("Datum", "Date"),
            Spalte::Bemerkung => tr!("Bemerkung", "Remark"),
            Spalte::Gebaeude => tr!("Gebäude (Art)", "Building (kind)"),
            Spalte::Wert => tr!("Wert", "Value"),
            Spalte::WertNeu => tr!("Wert neu", "New value"),
        }
    }

    /// Erkennt die Spalte an ihrer Überschrift.
    pub fn aus_ueberschrift(text: &str) -> Spalte {
        let w: String = text
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        match w.as_str() {
            "hs" | "hsnr" | "haus" | "hausnr" | "hausnummer" | "nr" | "nummer" => {
                Spalte::Hausnummer
            }
            "seite" | "s" | "fol" | "folio" | "blatt" | "stelle" | "fundstelle" => Spalte::Stelle,
            "name" | "namen" | "besitzer" | "eigentümer" | "person" => Spalte::Name,
            "vorname" | "vornamen" | "taufname" => Spalte::Vorname,
            "nachname" | "familienname" | "zuname" => Spalte::Nachname,
            "beruf" | "gewerbe" => Spalte::Beruf,
            "zusatz" | "stand" => Spalte::Zusatz,
            "rolle" | "ereignis" | "art" => Spalte::Rolle,
            "jahr" => Spalte::Jahr,
            "datum" => Spalte::Datum,
            "bemerkung" | "bemerkungen" | "anmerkung" | "anmerkungen" | "notiz" | "notizen" => {
                Spalte::Bemerkung
            }
            "gebäude"
            | "gebäudeart"
            | "gebäudearten"
            | "gebäudebezeichnung"
            | "gebäulichkeit"
            | "gebäulichkeiten"
            | "baulichkeit"
            | "baulichkeiten"
            | "objekt" => Spalte::Gebaeude,
            "wert"
            | "werte"
            | "anschlag"
            | "schätzung"
            | "schätzwert"
            | "versicherungswert"
            | "versicherungssumme"
            | "brandversicherung"
            | "brandversicherungswert"
            | "brandkassenwert"
            | "wertfl"
            | "fl"
            | "gulden"
            | "betrag" => Spalte::Wert,
            "wertneu" | "neuerwert" | "neuschätzung" | "neueschätzung" | "neuwert" | "neu" => {
                Spalte::WertNeu
            }
            _ => Spalte::Ohne,
        }
    }
}

impl std::fmt::Display for Spalte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Wo ein neuer Eintrag beginnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beginn {
    JedeZeile,
    /// Bei jeder Zeile mit Hausnummer; Zeilen darunter gehören dazu.
    Hausnummer,
}

/// Wie die Tabelle gelesen wird.
#[derive(Debug, Clone, PartialEq)]
pub struct Zuordnung {
    /// Bedeutung je Spalte (A, B, C …).
    pub spalten: Vec<Spalte>,
    /// So viele Zeilen am Anfang (Titel, Überschriften) werden nicht übernommen.
    pub kopf: usize,
    pub beginn: Beginn,
    /// Rolle, wenn keine Spalte sie nennt oder die Zelle leer ist.
    pub standard_rolle: String,
}

/// Rolle ohne Angabe in der Tabelle.
pub const STANDARD_ROLLE: &str = "Genannt";

/// Häufige Vornamen (vereinfachte Schreibung) zum Erkennen der Reihenfolge im Namen.
const VORNAMEN: &[&str] = &[
    "adam",
    "agnes",
    "andreas",
    "anna",
    "anton",
    "apollonia",
    "augustin",
    "balthasar",
    "barbara",
    "bartholomäus",
    "caspar",
    "christian",
    "christoph",
    "dorothea",
    "eva",
    "elisabeth",
    "eleonora",
    "ernst",
    "franz",
    "friedrich",
    "georg",
    "gertraud",
    "heinrich",
    "helena",
    "jakob",
    "jacob",
    "johann",
    "johanna",
    "johannes",
    "joseph",
    "josef",
    "jörg",
    "karl",
    "carl",
    "kaspar",
    "katharina",
    "catharina",
    "kilian",
    "killian",
    "konrad",
    "leonhard",
    "lorenz",
    "ludwig",
    "magdalena",
    "margaretha",
    "margarethe",
    "maria",
    "martin",
    "matthäus",
    "melchior",
    "michael",
    "michel",
    "nikolaus",
    "nicolaus",
    "niclaus",
    "otto",
    "paul",
    "peter",
    "petter",
    "philipp",
    "philip",
    "sebastian",
    "simon",
    "stephan",
    "theresia",
    "therese",
    "ursula",
    "valentin",
    "veronika",
    "wendelin",
    "wilhelm",
    "wolfgang",
];

fn vorname_bekannt(wort: &str) -> bool {
    VORNAMEN.contains(&wort.trim_end_matches('.').to_lowercase().as_str())
}

/// Wörter am Ende eines Namens, die einen Zusatz bilden (Witwe, alt, jung …).
const ZUSAETZE: &[&str] = &[
    "we.", "wt.", "wwe.", "wwe", "witwe", "wittib", "wtb.", "jung", "alt", "jun.", "sen.", "led.",
    "ledig",
];

/// Zellen, die nur „hier steht nichts“ bedeuten.
fn platzhalter(t: &str) -> bool {
    matches!(t, "x" | "X" | "/" | "-" | "–" | "—")
}

/// „o. Hs.-Nr.“, „o.-Hs.-Nr.“, „o. HsNr.“, „ohne Hausnummer“: ausdrücklich ohne Haus.
fn ohne_hausnummer(t: &str) -> bool {
    let w: String = t
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    matches!(
        w.as_str(),
        "ohsnr" | "ohnehsnr" | "ohnehausnummer" | "ohnenr" | "ohausnr" | "ohne"
    )
}

/// Ist das eine Überschrift? Erkennt die Spalte oder `None`.
fn ueberschrift(text: &str) -> Option<Spalte> {
    Some(Spalte::aus_ueberschrift(text)).filter(|s| *s != Spalte::Ohne)
}

/// Vorschlag: Die erste Zeile (unter den ersten 15), in der Überschriften erkannt werden, ist
/// die Kopfzeile; Titel darüber und Fortsetzungszeilen darunter („Besitznr.:“) gehören zum Kopf.
/// Ob Namen mit dem Vor- oder dem Nachnamen beginnen, entscheiden häufige Vornamen.
pub fn vorschlag(t: &Tabelle) -> Zuordnung {
    let n = t.spalten();
    let mut zuordnung = Zuordnung {
        spalten: vec![Spalte::Ohne; n],
        kopf: 0,
        beginn: Beginn::JedeZeile,
        standard_rolle: STANDARD_ROLLE.into(),
    };
    let kopfzeile = t.zeilen.iter().take(15).position(|z| {
        let gefuellt = (0..n).filter(|&i| !z.text(i).is_empty()).count();
        let erkannt = (0..n)
            .filter(|&i| ueberschrift(z.text(i)).is_some())
            .count();
        erkannt >= 1 && erkannt >= gefuellt.min(2)
    });
    let Some(k) = kopfzeile else {
        return zuordnung;
    };
    zuordnung.spalten = (0..n)
        .map(|i| ueberschrift(t.zeilen[k].text(i)).unwrap_or(Spalte::Ohne))
        .collect();
    let mut kopf = k + 1;
    while let Some(z) = t.zeilen.get(kopf) {
        let fortsetzung = (0..n)
            .map(|i| z.text(i))
            .filter(|x| !x.is_empty())
            .all(|x| x.ends_with(':') || x.ends_with('/') || ueberschrift(x).is_some());
        if !fortsetzung {
            break;
        }
        kopf += 1;
    }
    zuordnung.kopf = kopf;
    if let Some(i) = zuordnung.spalten.iter().position(|s| *s == Spalte::Name) {
        let (mut vorn, mut hinten) = (0, 0);
        for z in t.zeilen.iter().skip(kopf).take(300) {
            let woerter: Vec<&str> = z
                .text(i)
                .split_whitespace()
                .filter(|w| !ZUSAETZE.contains(&w.to_lowercase().as_str()))
                .collect();
            if woerter.len() < 2 || z.text(i).contains(',') {
                continue;
            }
            vorn += usize::from(vorname_bekannt(woerter[0]));
            hinten += usize::from(vorname_bekannt(woerter[woerter.len() - 1]));
        }
        if hinten > vorn {
            zuordnung.spalten[i] = Spalte::NachnameVorname;
        }
    }
    zuordnung
}

/// Buchstabe der Spalte wie im Tabellenprogramm (A … Z, AA …).
pub fn buchstabe(i: usize) -> String {
    let mut n = i + 1;
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push((b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    s.iter().rev().collect()
}

/// Eine Person, wie sie in einer Zeile steht.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Nennung {
    pub vorname: String,
    pub nachname: String,
    pub name_original: String,
    pub rolle: String,
    pub beruf: Option<String>,
    pub zusatz: Option<String>,
    pub jahr: Option<i32>,
    pub datum_text: Option<String>,
    pub datum: Option<String>,
    /// Gemeinsam mit der vorigen Nennung („und“) oder ihr Nachfolger („nun“).
    pub folge: Option<Folge>,
}

/// Eine künftige Fundstelle.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Eintrag {
    /// Erste und letzte Zeile in der Tabelle.
    pub zeilen: (u32, u32),
    /// Hausnummer in Normalform, `None` ohne oder bei unlesbarer Nummer.
    pub haus: Option<String>,
    pub stelle: String,
    pub original: String,
    pub bemerkung: Option<String>,
    pub nennungen: Vec<Nennung>,
    /// Gebäude mit ihren Werten (Wortlaut; gelesen wird beim Speichern).
    pub gebaeude: Vec<kern::ErfasstesGebaeude>,
    pub pruefgruende: Vec<String>,
}

/// Hausnummer mit einer weiteren Nummer dahinter, die kein Hausnummern-Bruch ist
/// („330 1/9“: Haus 330, weitere Nummer 1/9, etwa eine Besitz- oder Plannummer).
fn haus_und_weitere(text: &str) -> Option<(String, String)> {
    let (haus, rest) = text.trim().rsplit_once(char::is_whitespace)?;
    let weitere = rest.trim();
    if !weitere.contains('/') || !weitere.chars().all(|c| c.is_ascii_digit() || c == '/') {
        return None;
    }
    Some((normalisieren(haus)?, weitere.to_string()))
}

/// Hausnummer aus dem Zelltext. Eine Dezimalzahl mit einem halben, drittel oder viertel Teil
/// stammt aus einer Tabellenzelle mit Bruch-Format („13 1/2“ wird in Excel zu 13,5).
fn hausnummer(text: &str) -> Option<String> {
    if let Some(nr) = normalisieren(text) {
        return Some(nr);
    }
    let zahl: f64 = text.trim().replace(',', ".").parse().ok()?;
    if zahl < 0.0 || zahl.fract() == 0.0 {
        return None;
    }
    let ganz = zahl.trunc() as u64;
    let teil = zahl.fract();
    let brueche = [(1, 2), (1, 3), (2, 3), (1, 4), (3, 4)];
    let (z, n) = brueche
        .into_iter()
        .find(|(z, n)| (teil - f64::from(*z) / f64::from(*n)).abs() < 1e-6)?;
    normalisieren(&format!("{ganz} {z}/{n}"))
}

/// Teilt einen Namen in Vorname, Nachname und Zusatz. „Nachname, Vorname“ gilt immer;
/// sonst entscheidet `nachname_zuerst`. Zusätze am Ende („We.“, „jung“) kommen in den Zusatz.
fn name_teilen(text: &str, nachname_zuerst: bool) -> (String, String, Option<String>) {
    let mut woerter: Vec<&str> = text.split_whitespace().collect();
    let mut zusatz = Vec::new();
    while woerter.len() > 1
        && woerter
            .last()
            .is_some_and(|w| ZUSAETZE.contains(&w.to_lowercase().as_str()))
    {
        zusatz.insert(0, woerter.pop().unwrap_or_default());
    }
    let zusatz = (!zusatz.is_empty()).then(|| zusatz.join(" "));
    let rest = woerter.join(" ");
    if let Some((nach, vor)) = rest.split_once(',') {
        return (vor.trim().to_string(), nach.trim().to_string(), zusatz);
    }
    let (vor, nach) = if nachname_zuerst {
        match woerter.split_first() {
            Some((nach, vor)) => (vor.join(" "), nach.to_string()),
            None => (String::new(), String::new()),
        }
    } else {
        match woerter.split_last() {
            Some((nach, vor)) => (vor.join(" "), nach.to_string()),
            None => (String::new(), String::new()),
        }
    };
    (vor, nach, zusatz)
}

/// Text der Spalte mit dieser Bedeutung, leer, wenn keine Spalte sie hat.
fn zelle<'a>(z: &Zuordnung, zeile: &'a TabellenZeile, s: Spalte) -> &'a str {
    z.spalten
        .iter()
        .position(|x| *x == s)
        .map_or("", |i| zeile.text(i))
        .pipe_leer()
}

/// Platzhalter wie „x“ oder „/“ gelten als leer.
trait Leer<'a> {
    fn pipe_leer(self) -> &'a str;
}

impl<'a> Leer<'a> for &'a str {
    fn pipe_leer(self) -> &'a str {
        if platzhalter(self) { "" } else { self }
    }
}

fn leer_zu_none(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn hat_gebaeude(z: &Zuordnung, zeile: &TabellenZeile) -> bool {
    [Spalte::Gebaeude, Spalte::Wert, Spalte::WertNeu]
        .iter()
        .any(|s| !zelle(z, zeile, *s).is_empty())
}

/// Zeile ohne Hausnummer und ohne Namen, aber mit Gebäude oder Wert: gehört zum vorigen
/// Eintrag (wie im Brandkataster).
fn gebaeude_folgezeile(z: &Zuordnung, zeile: &TabellenZeile) -> bool {
    hat_gebaeude(z, zeile)
        && zelle(z, zeile, Spalte::Hausnummer).is_empty()
        && [
            Spalte::Name,
            Spalte::NachnameVorname,
            Spalte::Vorname,
            Spalte::Nachname,
        ]
        .iter()
        .all(|s| zelle(z, zeile, *s).is_empty())
}

/// Beginnt mit dieser Zeile (unter dem Kopf) ein neuer Eintrag?
pub fn neuer_eintrag(z: &Zuordnung, zeile: &TabellenZeile) -> bool {
    match z.beginn {
        Beginn::JedeZeile => !gebaeude_folgezeile(z, zeile),
        Beginn::Hausnummer => !zelle(z, zeile, Spalte::Hausnummer).is_empty(),
    }
}

/// Liest Gebäude, Wert und Neuschätzung einer Zeile in den Eintrag. Ein Wert ohne
/// Gebäudeart ist eine Neuschätzung des vorigen Gebäudes; das Datum der Zeile gehört zur
/// letzten Schätzung. Unlesbare Werte bleiben im Wortlaut und werden zum Prüfgrund.
fn gebaeude_lesen(z: &Zuordnung, zeile: &TabellenZeile, e: &mut Eintrag) {
    let art = zelle(z, zeile, Spalte::Gebaeude).trim();
    let wert = zelle(z, zeile, Spalte::Wert).trim();
    let neu = zelle(z, zeile, Spalte::WertNeu).trim();
    if art.is_empty() && wert.is_empty() && neu.is_empty() {
        return;
    }
    let spalte = |s: Spalte| z.spalten.iter().position(|x| *x == s);
    let (datum, iso) = match zelle(z, zeile, Spalte::Datum).trim() {
        "" => (
            zelle(z, zeile, Spalte::Jahr).trim().to_string(),
            spalte(Spalte::Jahr).and_then(|i| zeile.iso(i)),
        ),
        d => (
            d.to_string(),
            spalte(Spalte::Datum).and_then(|i| zeile.iso(i)),
        ),
    };
    for w in [wert, neu] {
        if !w.is_empty() && kern::gebaeude::wert_lesen(w).is_none() {
            e.pruefgruende.push(format!("Wert unklar: {w}"));
        }
    }
    let g = kern::ErfasstesGebaeude {
        art: art.to_string(),
        wert: wert.to_string(),
        wert_neu: neu.to_string(),
        datum,
        datum_iso: iso.map(str::to_string),
        ..Default::default()
    };
    if !art.is_empty() {
        e.gebaeude.push(g);
        return;
    }
    let neuer_wert = if neu.is_empty() { wert } else { neu };
    match e.gebaeude.last_mut() {
        Some(vorig) if vorig.wert_neu.is_empty() && (neu.is_empty() || wert.is_empty()) => {
            vorig.wert_neu = neuer_wert.to_string();
            if !g.datum.is_empty() {
                vorig.datum = g.datum;
                vorig.datum_iso = g.datum_iso;
            }
        }
        Some(vorig) => {
            let art = vorig.art.clone();
            e.gebaeude.push(kern::ErfasstesGebaeude { art, ..g });
        }
        None => e.pruefgruende.push(format!(
            "Wert ohne Gebäude: {}",
            [wert, neu].join(" ").trim()
        )),
    }
}

/// Prüft die Zuordnung und bildet die Einträge nach den Vorgaben der Zuordnungsregeln.
pub fn eintraege(t: &Tabelle, z: &Zuordnung) -> Result<Vec<Eintrag>, String> {
    eintraege_mit(t, z, &Zuordnungsregeln::vorgaben())
}

/// Prüft die Zuordnung und bildet die Einträge. Namenszellen, auf die eine Zuordnungsregel
/// passt („und“, „nun“, „abg. 1805“), sind keine Personen, sondern wirken nach der Regel.
pub fn eintraege_mit(
    t: &Tabelle,
    z: &Zuordnung,
    regeln: &Zuordnungsregeln,
) -> Result<Vec<Eintrag>, String> {
    let spalte = |s: Spalte| z.spalten.iter().position(|x| *x == s);
    for s in Spalte::ALLE.into_iter().filter(|s| *s != Spalte::Ohne) {
        let wo: Vec<String> = z
            .spalten
            .iter()
            .enumerate()
            .filter(|(_, x)| **x == s)
            .map(|(i, _)| buchstabe(i))
            .collect();
        if wo.len() > 1 {
            return Err(trf!(
                "„{}“ ist mehreren Spalten zugeordnet ({}). Bitte nur einer.",
                "“{}” is assigned to several columns ({}). Please only one.",
                s.name(),
                wo.join(tr!(" und ", " and "))
            ));
        }
    }
    if spalte(Spalte::Name).is_none()
        && spalte(Spalte::NachnameVorname).is_none()
        && spalte(Spalte::Nachname).is_none()
    {
        return Err(
            tr!("Bitte eine Spalte als „Vorname Nachname“, „Nachname Vorname“ oder „Nachname“ zuordnen, sonst gibt es keine Personen.", "Please assign a column as “First name Last name”, “Last name First name” or “Last name”, otherwise there are no persons.")
                .into(),
        );
    }
    if spalte(Spalte::Name).is_some() && spalte(Spalte::NachnameVorname).is_some() {
        return Err(tr!(
            "Bitte nur eine Spalte mit dem ganzen Namen zuordnen.",
            "Please assign only one column with the full name."
        )
        .into());
    }
    let ganzer_name = [Spalte::Name, Spalte::NachnameVorname]
        .into_iter()
        .find(|s| spalte(*s).is_some());
    // Buchstaben-Zeilen („A“, „B“ …) in alphabetischen Registern sind Zwischenüberschriften
    let buchstabe_zeile = |zeile: &TabellenZeile| {
        ganzer_name.is_some_and(|s| {
            let t = zelle(z, zeile, s);
            t.chars().count() == 1 && t.chars().all(char::is_alphabetic)
        })
    };
    // Zeilen ohne Inhalt in zugeordneten Spalten (etwa eine Summenzeile) sind kein Eintrag
    let hat_inhalt = |zeile: &TabellenZeile| {
        z.spalten
            .iter()
            .enumerate()
            .filter(|(_, s)| **s != Spalte::Ohne)
            .any(|(i, _)| !zeile.text(i).pipe_leer().is_empty())
    };
    let hat_gebaeude = |zeile: &TabellenZeile| hat_gebaeude(z, zeile);
    let gebaeude_folgezeile = |zeile: &TabellenZeile| gebaeude_folgezeile(z, zeile);
    if z.beginn == Beginn::Hausnummer && spalte(Spalte::Hausnummer).is_none() {
        return Err(tr!(
            "Einträge sollen bei einer Hausnummer beginnen, aber keine Spalte ist „Hausnummer“.",
            "Entries are to begin at a house number, but no column is “House number”."
        )
        .into());
    }

    // Zeilen zu Einträgen bündeln
    let zeilen = &t.zeilen[z.kopf.min(t.zeilen.len())..];
    let mut gruppen: Vec<Vec<&TabellenZeile>> = Vec::new();
    for zeile in zeilen {
        if buchstabe_zeile(zeile) || !hat_inhalt(zeile) {
            continue;
        }
        let neu = neuer_eintrag(z, zeile);
        match gruppen.last_mut() {
            Some(g) if !neu => g.push(zeile),
            _ => gruppen.push(vec![zeile]),
        }
    }

    let mut ergebnis = Vec::new();
    for (gi, gruppe) in gruppen.iter().enumerate() {
        let erste = gruppe[0];
        let von = erste.nr;
        let bis = gruppe.last().map_or(von, |z| z.nr);
        let mut e = Eintrag {
            zeilen: (von, bis),
            ..Default::default()
        };
        let roh_haus = zelle(z, erste, Spalte::Hausnummer);
        let mut weitere_nummer = None;
        if !roh_haus.is_empty() && !ohne_hausnummer(roh_haus) {
            e.haus = hausnummer(roh_haus);
            if e.haus.is_none()
                && let Some((haus, weitere)) = haus_und_weitere(roh_haus)
            {
                e.haus = Some(haus);
                weitere_nummer = Some(format!("weitere Nummer: {weitere}"));
            }
            // nur Ziffern und Schrägstriche, aber keine Hausnummer („1/246“): Plan- oder
            // Besitznummer, sicher gelesen, ohne Haus
            if e.haus.is_none()
                && weitere_nummer.is_none()
                && roh_haus.contains('/')
                && roh_haus
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '/' || c.is_whitespace())
            {
                weitere_nummer = Some(format!("weitere Nummer: {}", roh_haus.trim()));
            }
            if e.haus.is_none() && weitere_nummer.is_none() {
                e.pruefgruende
                    .push(format!("Hausnummer „{roh_haus}“ nicht erkannt"));
            }
        } else if z.beginn == Beginn::Hausnummer && gi == 0 {
            e.pruefgruende.push("vor der ersten Hausnummer".into());
        }
        e.stelle = gruppe
            .iter()
            .map(|zeile| zelle(z, zeile, Spalte::Stelle))
            .find(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if von == bis {
                    format!("Zeile {von}")
                } else {
                    format!("Zeilen {von}–{bis}")
                }
            });
        e.original = gruppe
            .iter()
            .map(|zeile| zeile.zellen.join("\t").trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let bemerkungen: Vec<&str> = gruppe
            .iter()
            .map(|zeile| zelle(z, zeile, Spalte::Bemerkung))
            .filter(|b| !b.is_empty())
            .collect();
        let mut bemerkungen: Vec<String> = bemerkungen.into_iter().map(str::to_string).collect();
        if let Some(w) = weitere_nummer {
            bemerkungen.insert(0, w);
        }

        // Folge für die nächste Nennung aus einer Zeile „und“ / „nun“ oder einem „und“ am Ende
        let mut naechste: Option<Folge> = None;
        for zeile in gruppe {
            gebaeude_lesen(z, zeile, &mut e);
            let nur_gebaeude = gebaeude_folgezeile(zeile);
            let namenszelle = match ganzer_name {
                Some(s) => zelle(z, zeile, s),
                None if zelle(z, zeile, Spalte::Vorname).is_empty() => {
                    zelle(z, zeile, Spalte::Nachname)
                }
                None => "",
            };
            if let Some(t) = regeln.zeile(namenszelle) {
                match t.regel.bedeutung {
                    Bedeutung::Nachfolger | Bedeutung::Gemeinsam => {
                        naechste = t.regel.bedeutung.folge();
                    }
                    Bedeutung::NachfolgerNachGebaeude => {}
                    Bedeutung::Dieselbe | Bedeutung::Bemerkung => {
                        bemerkungen.push(namenszelle.to_string());
                    }
                    Bedeutung::Abgang => bemerkungen.push(match t.jahr {
                        Some(j) => format!("abgegangen {j}"),
                        None => namenszelle.to_string(),
                    }),
                    Bedeutung::Erben => match e.nennungen.last_mut() {
                        Some(n) => {
                            n.zusatz = Some(match n.zusatz.take() {
                                Some(alt) => format!("{alt}, {namenszelle}"),
                                None => namenszelle.to_string(),
                            });
                        }
                        None => bemerkungen.push(namenszelle.to_string()),
                    },
                }
                continue;
            }
            let mut folge = naechste.take();
            let (vorname, nachname, name_original, name_zusatz) = match ganzer_name {
                Some(s) if !zelle(z, zeile, s).is_empty() => {
                    let roh = zelle(z, zeile, s);
                    let mut name = roh;
                    if let Some((b, rest)) = regeln.vorn(name) {
                        folge = b.folge();
                        name = rest;
                    }
                    if let Some((Bedeutung::Gemeinsam, rest)) = regeln.hinten(name) {
                        naechste = Some(Folge::Gemeinsam);
                        name = rest;
                    }
                    let (v, n, zu) = name_teilen(name, s == Spalte::NachnameVorname);
                    (v, n, roh.to_string(), zu)
                }
                _ => {
                    let v = zelle(z, zeile, Spalte::Vorname).to_string();
                    let n = zelle(z, zeile, Spalte::Nachname).to_string();
                    let o = format!("{v} {n}").trim().to_string();
                    (v, n, o, None)
                }
            };
            let personenteile = [
                Spalte::Beruf,
                Spalte::Zusatz,
                Spalte::Rolle,
                Spalte::Jahr,
                Spalte::Datum,
            ];
            if nachname.is_empty() {
                if nur_gebaeude || hat_gebaeude(zeile) {
                    continue;
                }
                let rest: Vec<&str> = personenteile
                    .iter()
                    .chain([Spalte::Vorname].iter())
                    .map(|s| zelle(z, zeile, *s))
                    .filter(|t| !t.is_empty())
                    .collect();
                if !rest.is_empty() {
                    e.pruefgruende.push(format!(
                        "Zeile {} ohne Namen: „{}“",
                        zeile.nr,
                        rest.join(" ")
                    ));
                }
                continue;
            }
            let mut n = Nennung {
                vorname,
                nachname,
                name_original,
                rolle: leer_zu_none(zelle(z, zeile, Spalte::Rolle))
                    .or_else(|| leer_zu_none(&z.standard_rolle))
                    .unwrap_or_else(|| STANDARD_ROLLE.into()),
                beruf: leer_zu_none(zelle(z, zeile, Spalte::Beruf)),
                zusatz: match (name_zusatz, leer_zu_none(zelle(z, zeile, Spalte::Zusatz))) {
                    (Some(a), Some(b)) => Some(format!("{a} {b}")),
                    (a, b) => a.or(b),
                },
                folge,
                ..Default::default()
            };
            let jahr_text = zelle(z, zeile, Spalte::Jahr);
            if !jahr_text.is_empty() {
                let iso = spalte(Spalte::Jahr).and_then(|i| zeile.iso(i));
                n.jahr = jahr_aus(jahr_text, iso);
                if n.jahr.is_none() {
                    e.pruefgruende.push(format!(
                        "Zeile {}: Jahr „{jahr_text}“ nicht erkannt",
                        zeile.nr
                    ));
                }
            }
            let datum_text = zelle(z, zeile, Spalte::Datum);
            if !datum_text.is_empty() {
                let iso = spalte(Spalte::Datum).and_then(|i| zeile.iso(i));
                n.datum_text = Some(datum_text.to_string());
                n.datum = iso_aus(datum_text, iso);
                let jahr = jahr_aus(datum_text, iso);
                if n.jahr.is_none() && jahr_text.is_empty() {
                    n.jahr = jahr;
                }
                if jahr.is_none() {
                    e.pruefgruende.push(format!(
                        "Zeile {}: Datum „{datum_text}“ ohne eindeutiges Jahr",
                        zeile.nr
                    ));
                }
            }
            e.nennungen.push(n);
        }
        e.bemerkung = leer_zu_none(&bemerkungen.join("; "));
        ergebnis.push(e);
    }
    Ok(ergebnis)
}
