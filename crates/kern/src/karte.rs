//! Karten: Pläne eines Ortes mit Flächen für Häuser, Gebäude, Wasser und Straßen.
//!
//! Ein Plan gehört zu einer Zählung; seine Hausnummern gelten dort. Beim Import einer SVG
//! werden die Beschriftungen gelesen, Hausnummern über [`crate::hausnummer::normalisieren`]
//! erkannt und der Fläche zugeordnet, in der sie stehen (Punkt in Fläche, mit allen
//! Transformationen). Danach zeigt ein Abgleich, welche Nummern passen, welche nur im Plan
//! und welche nur im Projekt vorkommen.

pub mod form;
pub mod geometrie;
mod svg;
pub mod zeichnen;

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::hausnummer::{normalisieren, sortierung};
use crate::{Fehler, Projekt, Result};
use svg::{Form, Fuellung, Text};

/// Was eine Fläche im Plan darstellt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlaechenArt {
    Haus,
    /// Besonderes Gebäude mit Namen (Kirche, Rathaus, Schule …)
    Gebaeude,
    Wasser,
    Strasse,
    /// Von Hand gesetztes Haus ohne eigene Fläche im Plan
    Punkt,
    Sonstiges,
}

impl FlaechenArt {
    pub fn als_text(self) -> &'static str {
        match self {
            FlaechenArt::Haus => "haus",
            FlaechenArt::Gebaeude => "gebaeude",
            FlaechenArt::Wasser => "wasser",
            FlaechenArt::Strasse => "strasse",
            FlaechenArt::Punkt => "punkt",
            FlaechenArt::Sonstiges => "sonstiges",
        }
    }

    pub fn aus_text(text: &str) -> FlaechenArt {
        match text {
            "haus" => FlaechenArt::Haus,
            "gebaeude" => FlaechenArt::Gebaeude,
            "wasser" => FlaechenArt::Wasser,
            "strasse" => FlaechenArt::Strasse,
            "punkt" => FlaechenArt::Punkt,
            _ => FlaechenArt::Sonstiges,
        }
    }

    /// Grundriss (Wasser, Straßen): gezeichnet, aber ohne Haus.
    pub fn ist_grundriss(self) -> bool {
        matches!(self, FlaechenArt::Wasser | FlaechenArt::Strasse)
    }
}

/// Angaben zu einem neuen Plan.
#[derive(Debug, Clone, Default)]
pub struct NeuerPlan {
    pub name: String,
    /// Zählung, in der die Hausnummern des Plans gelten.
    pub zaehlung_id: i64,
    /// Stichjahr des Plans, etwa 1833.
    pub jahr: Option<i32>,
    /// Gültigkeit von–bis (für den späteren Zeitregler).
    pub von: Option<i32>,
    pub bis: Option<i32>,
    /// Quelle oder Herkunft.
    pub herkunft: Option<String>,
}

/// Ergebnis eines Imports bzw. Abgleichs von Plan und Projekt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanImport {
    pub plan_id: i64,
    /// Flächen im Plan (eine je Hausnummer, teilen sich zwei Nummern eine Form)
    pub flaechen: usize,
    /// Verschiedene Hausnummern im Plan
    pub nummern: usize,
    /// Davon mit einem Haus im Projekt verknüpft
    pub zugeordnet: usize,
    /// Nummern im Plan ohne Haus in der Zählung, nach Nummer
    pub nur_im_plan: Vec<String>,
    /// Häuser der Zählung ohne Fläche im Plan, nach Nummer
    pub nur_im_projekt: Vec<String>,
    /// Beschriftungen mit Ziffern, die keine Hausnummer sind oder in keiner Fläche stehen
    /// (nur direkt nach dem Import bekannt)
    pub unklar: Vec<String>,
}

/// Ein Plan in der Liste.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanInfo {
    pub id: i64,
    pub name: String,
    pub zaehlung_id: i64,
    pub zaehlung: String,
    pub jahr: Option<i32>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub herkunft: Option<String>,
    pub flaechen: u32,
    pub zugeordnet: u32,
}

/// Eine Fläche zum Zeichnen, mit Haus und dessen Zustand.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanFlaeche {
    pub id: i64,
    pub art: FlaechenArt,
    /// SVG-Pfad in Plankoordinaten
    pub pfad: String,
    /// Der Pfad als Vielecke (Kurven angenähert)
    pub ringe: Vec<Vec<[f64; 2]>>,
    /// [min x, min y, max x, max y]
    pub umriss: [f64; 4],
    pub kennung: Option<String>,
    /// Beschriftung aus dem Plan (Hausnummer oder Name)
    pub beschriftung: Option<String>,
    /// Name eines besonderen Gebäudes (Kirche, Rathaus …)
    pub name: Option<String>,
    /// Mitte der Beschriftung
    pub anker: Option<[f64; 2]>,
    pub haus_id: Option<i64>,
    /// Nummer des verknüpften Hauses
    pub nr: Option<String>,
    pub fundstellen: u32,
    pub pruefen: bool,
    /// Erster und letzter Besitzer (wie in der Häuser-Übersicht)
    pub erste: Option<String>,
    pub letzte: Option<String>,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub reihenfolge: i64,
    /// Form aus dem geladenen Plan, wenn sie hier geändert wurde
    pub pfad_plan: Option<String>,
    /// In der App gezeichnet, nicht aus dem geladenen Plan
    pub gezeichnet: bool,
}

impl PlanFlaeche {
    pub fn enthaelt(&self, x: f64, y: f64) -> bool {
        let [a, b, c, d] = self.umriss;
        x >= a && x <= c && y >= b && y <= d && geometrie::enthaelt(&self.ringe, x, y)
    }

    /// Von Hand auf die Karte gesetzt: ein Punkt oder ein Haus, dessen Nummer so nicht im
    /// Plan steht.
    pub fn von_hand(&self) -> bool {
        self.art == FlaechenArt::Punkt
            || self.gezeichnet
            || self
                .nr
                .as_ref()
                .is_some_and(|nr| self.beschriftung.as_ref() != Some(nr))
    }

    /// Wo die Nummer steht: an der Beschriftung, sonst in der Mitte des Umrisses.
    pub fn mitte(&self) -> [f64; 2] {
        self.anker.unwrap_or([
            (self.umriss[0] + self.umriss[2]) / 2.0,
            (self.umriss[1] + self.umriss[3]) / 2.0,
        ])
    }
}

/// Beschriftung außerhalb der Flächen (Straßen, Titel).
#[derive(Debug, Clone, PartialEq)]
pub struct PlanBeschriftung {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub groesse: f64,
    pub winkel: f64,
}

/// Ein Plan mit allem, was die Kartenansicht braucht.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanAnsicht {
    pub plan: PlanInfo,
    /// Sichtbarer Ausschnitt: x, y, Breite, Höhe
    pub rahmen: [f64; 4],
    /// Unter den Flächen liegt ein Bild ([`Projekt::plan_bild`]), das den Rahmen füllt.
    pub bild: bool,
    /// in Zeichenfolge
    pub flaechen: Vec<PlanFlaeche>,
    pub beschriftungen: Vec<PlanBeschriftung>,
    /// In der App gezeichnete Grundstücke und Straßen
    pub zeichnungen: Vec<zeichnen::Zeichnung>,
}

impl PlanAnsicht {
    /// Die oberste Fläche an diesem Punkt, die ein Haus sein kann (kein Wasser, keine Straße).
    /// Teilen sich mehrere Nummern eine Form, gilt die mit der nächsten Beschriftung.
    pub fn flaeche_bei(&self, x: f64, y: f64) -> Option<&PlanFlaeche> {
        let oben = self
            .flaechen
            .iter()
            .rev()
            .find(|f| !f.art.ist_grundriss() && f.enthaelt(x, y))?;
        let abstand = |f: &PlanFlaeche| {
            let [ax, ay] = f.mitte();
            (ax - x).powi(2) + (ay - y).powi(2)
        };
        self.flaechen
            .iter()
            .filter(|f| f.pfad == oben.pfad && f.kennung == oben.kennung)
            .min_by(|a, b| abstand(a).total_cmp(&abstand(b)))
    }

    pub fn flaeche(&self, id: i64) -> Option<&PlanFlaeche> {
        self.flaechen.iter().find(|f| f.id == id)
    }

    /// Radius eines von Hand gesetzten Punkts: passend zu den Häusern des Plans, ohne Häuser
    /// (etwa auf einem Scan) nach der Größe des Plans.
    fn punktradius(&self) -> f64 {
        let mut kanten: Vec<f64> = self
            .flaechen
            .iter()
            .filter(|f| f.art == FlaechenArt::Haus)
            .map(|f| (f.umriss[2] - f.umriss[0]).min(f.umriss[3] - f.umriss[1]))
            .collect();
        kanten.sort_by(f64::total_cmp);
        match kanten.get(kanten.len() / 2) {
            Some(k) => k * PUNKT_ZU_HAUS,
            None => self.rahmen[2].min(self.rahmen[3]) * PUNKT_ZU_PLAN,
        }
    }

    /// Stelle für eine weitere Nummer in dieser Fläche: beim Klick, aber nicht über einer
    /// Nummer, die dort schon steht.
    fn freie_stelle(&self, f: &PlanFlaeche, x: f64, mut y: f64) -> [f64; 2] {
        let zeile = if f.art == FlaechenArt::Punkt {
            (f.umriss[3] - f.umriss[1]) * 1.1
        } else {
            NUMMERN_ABSTAND
        };
        let mut belegt: Vec<[f64; 2]> = self
            .flaechen
            .iter()
            .filter(|g| g.pfad == f.pfad && g.kennung == f.kennung)
            .map(PlanFlaeche::mitte)
            .collect();
        belegt.sort_by(|a, b| a[1].total_cmp(&b[1]));
        for [bx, by] in belegt {
            if (bx - x).abs() < zeile * 2.5 && (by - y).abs() < zeile {
                y = by + zeile;
            }
        }
        [x, y]
    }
}

/// Radius eines Punkts im Verhältnis zur kleineren Kante eines üblichen Hauses.
const PUNKT_ZU_HAUS: f64 = 0.3;
/// … und zur kürzeren Seite eines Plans ohne Hausflächen.
const PUNKT_ZU_PLAN: f64 = 0.008;
/// Zeilenabstand mehrerer Nummern in einer Fläche; die Nummern sind 11 Planeinheiten hoch.
const NUMMERN_ABSTAND: f64 = 13.0;

/// Eine Fläche, wie sie gespeichert wird.
struct NeueFlaeche<'a> {
    form: &'a Form,
    reihenfolge: usize,
    art: FlaechenArt,
    beschriftung: Option<String>,
    name: Option<String>,
    anker: Option<[f64; 2]>,
    /// normalisierte Hausnummer
    nummer: Option<String>,
}

/// Ergebnis der Zuordnung von Beschriftungen zu Formen.
struct Zuordnung<'a> {
    flaechen: Vec<NeueFlaeche<'a>>,
    frei: Vec<&'a Text>,
    unklar: Vec<String>,
}

/// Art aus den Namen der Ebenen und Gruppen.
fn art_aus_hinweis(hinweis: &str) -> Option<FlaechenArt> {
    let hat = |woerter: &[&str]| woerter.iter().any(|w| hinweis.contains(w));
    if hat(&[
        "straße", "strasse", "gasse", "weg", "platz", "street", "road",
    ]) {
        Some(FlaechenArt::Strasse)
    } else if hat(&[
        "wasser",
        "gewässer",
        "gewaesser",
        "bach",
        "fluss",
        "fluß",
        "teich",
        "weiher",
        "water",
        "river",
    ]) {
        Some(FlaechenArt::Wasser)
    } else if hat(&["gebäude", "gebaeude", "kirche", "building"]) {
        Some(FlaechenArt::Gebaeude)
    } else if hat(&["haus", "häuser", "haeuser", "house"]) {
        Some(FlaechenArt::Haus)
    } else {
        None
    }
}

/// Ordnet jede Beschriftung der obersten Form zu, in der ihre Mitte liegt, und bestimmt die
/// Art jeder Form.
fn zuordnen(plan: &svg::SvgPlan) -> Zuordnung<'_> {
    let mut nummern: Vec<Vec<(String, &Text)>> = vec![Vec::new(); plan.formen.len()];
    let mut namen: Vec<Vec<&Text>> = vec![Vec::new(); plan.formen.len()];
    // Beschriftungen mit Ziffern, die keine Hausnummer sind (etwa „108 a-b“)
    let mut rohe: Vec<Vec<&Text>> = vec![Vec::new(); plan.formen.len()];
    let mut frei = Vec::new();
    let mut unklar = Vec::new();
    for t in &plan.texte {
        let form = plan.formen.iter().rposition(|f| f.enthaelt(t.x, t.y));
        let ziffern = t.text.chars().any(|c| c.is_ascii_digit());
        match (normalisieren(&t.text), form) {
            (Some(nr), Some(i)) => {
                if !nummern[i].iter().any(|(n, _)| *n == nr) {
                    nummern[i].push((nr, t));
                }
            }
            (Some(nr), None) => {
                unklar.push(trf!("{nr} (in keiner Fläche)", "{nr} (not in any area)"));
                frei.push(t);
            }
            (None, Some(i)) => {
                if ziffern {
                    unklar.push(t.text.clone());
                    rohe[i].push(t);
                } else if t.text.chars().count() >= 2 {
                    // einzelne Buchstaben sind meist Zusätze zu einer Nachbarnummer
                    namen[i].push(t);
                }
            }
            // Titel, Straßen und Hinweise am Rand („Riedmühle: Hs.-Nr. 1 u. 2“)
            (None, None) => frei.push(t),
        }
    }
    // die Füllung der meisten nummerierten Formen gilt als Hausfarbe
    let mut farben: HashMap<Fuellung, usize> = HashMap::new();
    for (i, f) in plan.formen.iter().enumerate() {
        if !nummern[i].is_empty() {
            *farben.entry(f.fuellung).or_default() += 1;
        }
    }
    let hausfarbe = farben.into_iter().max_by_key(|e| e.1).map(|e| e.0);

    let mut flaechen = Vec::new();
    for (i, form) in plan.formen.iter().enumerate() {
        let name = namen[i].first().copied();
        if !nummern[i].is_empty() {
            // auch Kirche oder Rathaus können eine Hausnummer haben
            let art = if name.is_some() {
                FlaechenArt::Gebaeude
            } else {
                FlaechenArt::Haus
            };
            for (nr, t) in &nummern[i] {
                flaechen.push(NeueFlaeche {
                    form,
                    reihenfolge: i,
                    art,
                    beschriftung: Some(nr.clone()),
                    name: name.map(|t| t.text.clone()),
                    anker: Some([t.x, t.y]),
                    nummer: Some(nr.clone()),
                });
            }
            continue;
        }
        let art = match art_aus_hinweis(&form.hinweis) {
            Some(FlaechenArt::Haus) if name.is_some() => FlaechenArt::Gebaeude,
            Some(a) => a,
            None if form.fuellung.ist_wasserfarbe() => FlaechenArt::Wasser,
            None if name.is_some() => FlaechenArt::Gebaeude,
            None if Some(form.fuellung) == hausfarbe => FlaechenArt::Haus,
            None => FlaechenArt::Sonstiges,
        };
        let beschriftung = name.or(rohe[i].first().copied());
        flaechen.push(NeueFlaeche {
            form,
            reihenfolge: i,
            art,
            beschriftung: beschriftung.map(|t| t.text.clone()),
            name: name.map(|t| t.text.clone()),
            anker: beschriftung.map(|t| [t.x, t.y]),
            nummer: None,
        });
    }
    Zuordnung {
        flaechen,
        frei,
        unklar,
    }
}

/// Größte Bilddatei, die als Plan ins Projekt kommt.
pub const BILD_MAX_BYTES: usize = 30 * 1024 * 1024;
/// Größte Bildfläche in Pixeln; entpackt braucht jedes Pixel vier Bytes Speicher.
const BILD_MAX_PIXEL: u64 = 80_000_000;

/// Ob die Datei der Endung nach ein Bild ist (PNG oder JPG), sonst gilt sie als SVG.
pub fn ist_bild(pfad: &std::path::Path) -> bool {
    pfad.extension().is_some_and(|e| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|b| e.eq_ignore_ascii_case(b))
    })
}

/// Format (für die Spalte `format`) und Größe in Pixeln, so gedreht, wie das Bild gezeigt wird.
fn bild_lesen(bild: &[u8]) -> Result<(&'static str, u32, u32)> {
    use image::ImageDecoder;
    use image::metadata::Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
    if bild.len() > BILD_MAX_BYTES {
        return Err(Fehler::Ungueltig(
            tr!(
                "Das Bild ist größer als 30 MB. Bitte vorher verkleinern.",
                "The image is larger than 30 MB. Please reduce it first."
            )
            .into(),
        ));
    }
    let unlesbar = |_| {
        Fehler::Ungueltig(
            tr!(
                "Das ist kein lesbares Bild. Möglich sind PNG und JPG.",
                "This is not a readable image. PNG and JPG are possible."
            )
            .into(),
        )
    };
    let bildformat = image::guess_format(bild).map_err(unlesbar)?;
    let format = match bildformat {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpeg",
        _ => {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Dieses Bildformat kennt die App nicht. Möglich sind PNG und JPG.",
                    "The app does not know this image format. PNG and JPG are possible."
                )
                .into(),
            ));
        }
    };
    let mut decoder = image::ImageReader::with_format(std::io::Cursor::new(bild), bildformat)
        .into_decoder()
        .map_err(unlesbar)?;
    let (b, h) = decoder.dimensions();
    if u64::from(b) * u64::from(h) > BILD_MAX_PIXEL {
        return Err(Fehler::Ungueltig(trf!(
            "Das Bild hat {b} × {h} Pixel, möglich sind höchstens 80 Millionen. Bitte vorher verkleinern.",
            "The image has {b} × {h} pixels, at most 80 million are possible. Please reduce it first."
        )));
    }
    Ok(match decoder.orientation().map_err(unlesbar)? {
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH => (format, h, b),
        _ => (format, b, h),
    })
}

/// Legt die Zeile des Plans an und prüft Name und Zählung.
fn plan_anlegen(
    s: &crate::schreiben::Schreiber,
    plan: &NeuerPlan,
    format: &str,
    grundlage: &[u8],
    [rx, ry, rb, rh]: [f64; 4],
) -> Result<i64> {
    let name = plan.name.trim();
    if name.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Bitte dem Plan einen Namen geben.",
                "Please give the plan a name."
            )
            .into(),
        ));
    }
    let herkunft = plan
        .herkunft
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty());
    let da: Option<i64> =
        s.tx.query_row(
            "SELECT id FROM zaehlungen WHERE id = ?1",
            [plan.zaehlung_id],
            |r| r.get(0),
        )
        .optional()?;
    if da.is_none() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Die gewählte Zählung gibt es nicht.",
                "The chosen numbering does not exist."
            )
            .into(),
        ));
    }
    s.tx.execute(
        "INSERT INTO plaene (name, zaehlung_id, jahr, von, bis, herkunft, format, grundlage, \
                 rahmen_x, rahmen_y, rahmen_b, rahmen_h) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            name,
            plan.zaehlung_id,
            plan.jahr,
            plan.von,
            plan.bis,
            herkunft,
            format,
            grundlage,
            rx,
            ry,
            rb,
            rh
        ],
    )?;
    Ok(s.tx.last_insert_rowid())
}

/// Ein gescanntes Bild als Plan, noch ohne Flächen.
pub fn plan_bild_in(s: &crate::Schreiber, plan: &NeuerPlan, bild: &[u8]) -> Result<i64> {
    let (format, b, h) = bild_lesen(bild)?;
    let rahmen = [0.0, 0.0, f64::from(b), f64::from(h)];
    plan_anlegen(s, plan, format, bild, rahmen)
}

/// Ein Plan als SVG; dazu die Beschriftungen, die keine Hausnummer sind.
pub fn plan_svg_in(
    s: &crate::Schreiber,
    plan: &NeuerPlan,
    svg_text: &str,
) -> Result<(i64, Vec<String>)> {
    let gelesen = svg::lesen(svg_text)?;
    if gelesen.formen.is_empty() {
        return Err(Fehler::Ungueltig(
                tr!("In der SVG gibt es keine gefüllten Flächen, also nichts, dem eine Hausnummer gehören könnte.", "There are no filled areas in the SVG, so nothing a house number could belong to.").into(),
            ));
    }
    let z = zuordnen(&gelesen);
    let plan_id = plan_anlegen(s, plan, "svg", svg_text.as_bytes(), gelesen.rahmen)?;
    let mut haus =
        s.tx.prepare("SELECT id FROM houses WHERE zaehlung_id = ?1 AND hausnummer = ?2")?;
    let mut einfuegen = s.tx.prepare(
        "INSERT INTO plan_flaechen (plan_id, art, pfad, kennung, beschriftung, name, \
                 text_x, text_y, haus_id, reihenfolge) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
    )?;
    for f in &z.flaechen {
        let haus_id: Option<i64> = match &f.nummer {
            Some(nr) => haus
                .query_row(params![plan.zaehlung_id, nr], |r| r.get(0))
                .optional()?,
            None => None,
        };
        einfuegen.execute(params![
            plan_id,
            f.art.als_text(),
            geometrie::pfad_text(&f.form.stuecke),
            f.form.kennung,
            f.beschriftung,
            f.name,
            f.anker.map(|a| a[0]),
            f.anker.map(|a| a[1]),
            haus_id,
            f.reihenfolge as i64,
        ])?;
    }
    let mut text = s.tx.prepare(
        "INSERT INTO plan_beschriftungen (plan_id, text, x, y, groesse, winkel) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for t in &z.frei {
        text.execute(params![plan_id, t.text, t.x, t.y, t.groesse, t.winkel])?;
    }
    Ok((plan_id, z.unklar))
}

/// Hausnummer in Normalform und das Haus dazu in dieser Zählung.
fn haus_der_nummer(conn: &Connection, zaehlung: i64, nummer: &str) -> Result<(String, i64)> {
    let nr = normalisieren(nummer).ok_or_else(|| {
        Fehler::Ungueltig(trf!(
            "„{}“ ist keine Hausnummer.",
            "“{}” is not a house number.",
            nummer.trim()
        ))
    })?;
    let haus: Option<i64> = conn
        .query_row(
            "SELECT id FROM houses WHERE zaehlung_id = ?1 AND hausnummer = ?2",
            params![zaehlung, nr],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(haus) = haus {
        return Ok((nr, haus));
    }
    let name: String = conn.query_row(
        "SELECT name FROM zaehlungen WHERE id = ?1",
        [zaehlung],
        |r| r.get(0),
    )?;
    Err(Fehler::Ungueltig(trf!(
        "Ein Haus Nr. {nr} gibt es in „{name}“ nicht.",
        "There is no house no. {nr} in “{name}”."
    )))
}

impl Projekt {
    /// Importiert ein gescanntes Bild (PNG oder JPG) als Plan. Es hat noch keine Flächen; die
    /// Häuser kommen mit [`Projekt::haus_setzen`] darauf.
    pub fn plan_importieren_bild(&mut self, plan: &NeuerPlan, bild: &[u8]) -> Result<PlanImport> {
        let id = self.transaktion(|s| plan_bild_in(s, plan, bild))?;
        self.plan_abgleich(id)
    }

    /// Das Bild unter einem Plan, wie importiert; `None` bei einem gezeichneten Plan (SVG).
    pub fn plan_bild(&self, plan: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row(
                "SELECT grundlage FROM plaene WHERE id = ?1 AND format <> 'svg'",
                [plan],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Importiert einen Plan als SVG: Flächen, Beschriftungen und die Zuordnung der
    /// Hausnummern zu den Häusern der Zählung des Plans. Gibt den Abgleich zurück.
    pub fn plan_importieren_svg(&mut self, plan: &NeuerPlan, svg_text: &str) -> Result<PlanImport> {
        let (plan_id, unklar) = self.transaktion(|s| plan_svg_in(s, plan, svg_text))?;
        let mut abgleich = self.plan_abgleich(plan_id)?;
        abgleich.unklar = unklar;
        Ok(abgleich)
    }

    /// Abgleich eines gespeicherten Plans mit den Häusern seiner Zählung.
    pub fn plan_abgleich(&self, plan_id: i64) -> Result<PlanImport> {
        let zaehlung: i64 = self
            .conn
            .query_row(
                "SELECT zaehlung_id FROM plaene WHERE id = ?1",
                [plan_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                Fehler::Ungueltig(trf!(
                    "Einen Plan {plan_id} gibt es nicht.",
                    "There is no plan {plan_id}."
                ))
            })?;
        let mut stmt = self.conn.prepare(
            "SELECT f.beschriftung, h.hausnummer FROM plan_flaechen f \
             LEFT JOIN houses h ON h.id = f.haus_id WHERE f.plan_id = ?1",
        )?;
        let zeilen: Vec<(Option<String>, Option<String>)> = stmt
            .query_map([plan_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let zugeordnet: HashSet<String> = zeilen.iter().filter_map(|z| z.1.clone()).collect();
        let mut nur_im_plan: Vec<String> = zeilen
            .iter()
            .filter(|z| z.1.is_none())
            .filter_map(|z| z.0.as_deref().and_then(normalisieren))
            .filter(|nr| !zugeordnet.contains(nr))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        nur_im_plan.sort_by(|a, b| sortierung(a).total_cmp(&sortierung(b)).then(a.cmp(b)));
        let mut stmt = self.conn.prepare(
            "SELECT hausnummer FROM houses WHERE zaehlung_id = ?1 ORDER BY sortierung, hausnummer",
        )?;
        let nur_im_projekt: Vec<String> = stmt
            .query_map([zaehlung], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|nr| !zugeordnet.contains(nr))
            .collect();
        Ok(PlanImport {
            plan_id,
            flaechen: zeilen.len(),
            nummern: zugeordnet.len() + nur_im_plan.len(),
            zugeordnet: zugeordnet.len(),
            nur_im_plan,
            nur_im_projekt,
            unklar: Vec::new(),
        })
    }

    /// Alle Pläne, nach Jahr.
    pub fn plaene(&self) -> Result<Vec<PlanInfo>> {
        self.plaene_wo(None)
    }

    fn plaene_wo(&self, id: Option<i64>) -> Result<Vec<PlanInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.zaehlung_id, z.name, p.jahr, p.von, p.bis, p.herkunft, \
             (SELECT count(*) FROM plan_flaechen f WHERE f.plan_id = p.id), \
             (SELECT count(*) FROM plan_flaechen f WHERE f.plan_id = p.id AND f.haus_id IS NOT NULL) \
             FROM plaene p JOIN zaehlungen z ON z.id = p.zaehlung_id \
             WHERE ?1 IS NULL OR p.id = ?1 ORDER BY coalesce(p.jahr, p.von, 0), p.id",
        )?;
        let liste = stmt
            .query_map([id], |r| {
                Ok(PlanInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    zaehlung_id: r.get(2)?,
                    zaehlung: r.get(3)?,
                    jahr: r.get(4)?,
                    von: r.get(5)?,
                    bis: r.get(6)?,
                    herkunft: r.get(7)?,
                    flaechen: r.get(8)?,
                    zugeordnet: r.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Ein Plan mit Flächen, Häusern und Beschriftungen; `None`, wenn es ihn nicht gibt.
    pub fn plan_ansicht(&self, plan_id: i64) -> Result<Option<PlanAnsicht>> {
        let Some(plan) = self.plaene_wo(Some(plan_id))?.into_iter().next() else {
            return Ok(None);
        };
        let (rahmen, bild): ([f64; 4], bool) = self.conn.query_row(
            "SELECT rahmen_x, rahmen_y, rahmen_b, rahmen_h, format <> 'svg' \
             FROM plaene WHERE id = ?1",
            [plan_id],
            |r| Ok(([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?], r.get(4)?)),
        )?;
        let haeuser: HashMap<String, crate::HausKurz> = self
            .haeuser_kurz_in(plan.zaehlung_id)?
            .into_iter()
            .map(|h| (h.nr.clone(), h))
            .collect();
        let mut stmt = self.conn.prepare(
            "SELECT f.id, f.art, f.pfad, f.kennung, f.beschriftung, f.text_x, f.text_y, \
             f.haus_id, h.hausnummer, f.von, f.bis, f.reihenfolge, f.name, f.pfad_plan, f.gezeichnet \
             FROM plan_flaechen f LEFT JOIN houses h ON h.id = f.haus_id \
             WHERE f.plan_id = ?1 ORDER BY f.reihenfolge, f.id",
        )?;
        let flaechen = stmt
            .query_map([plan_id], |r| {
                let pfad: String = r.get(2)?;
                let x: Option<f64> = r.get(5)?;
                let y: Option<f64> = r.get(6)?;
                let nr: Option<String> = r.get(8)?;
                let kurz = nr.as_ref().and_then(|n| haeuser.get(n));
                let ringe = geometrie::ringe(&geometrie::pfad_lesen(&pfad, geometrie::Affin::EINS));
                Ok(PlanFlaeche {
                    id: r.get(0)?,
                    art: FlaechenArt::aus_text(&r.get::<_, String>(1)?),
                    umriss: geometrie::umriss(&ringe),
                    ringe,
                    pfad,
                    kennung: r.get(3)?,
                    beschriftung: r.get(4)?,
                    name: r.get(12)?,
                    anker: x.zip(y).map(|(x, y)| [x, y]),
                    haus_id: r.get(7)?,
                    fundstellen: kurz.map_or(0, |h| h.fundstellen),
                    pruefen: kurz.is_some_and(|h| h.pruefen),
                    erste: kurz.and_then(|h| h.erste.clone()),
                    letzte: kurz.and_then(|h| h.letzte.clone()),
                    nr,
                    von: r.get(9)?,
                    bis: r.get(10)?,
                    reihenfolge: r.get(11)?,
                    pfad_plan: r.get(13)?,
                    gezeichnet: r.get(14)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT text, x, y, groesse, winkel FROM plan_beschriftungen WHERE plan_id = ?1 ORDER BY id",
        )?;
        let beschriftungen = stmt
            .query_map([plan_id], |r| {
                Ok(PlanBeschriftung {
                    text: r.get(0)?,
                    x: r.get(1)?,
                    y: r.get(2)?,
                    groesse: r.get(3)?,
                    winkel: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(PlanAnsicht {
            plan,
            rahmen,
            bild,
            flaechen,
            beschriftungen,
            zeichnungen: zeichnen::zeichnungen(&self.conn, plan_id)?,
        }))
    }

    /// Verknüpft eine Fläche von Hand mit einem Haus (`None` löst die Verknüpfung). Das Haus
    /// muss zur Zählung des Plans gehören.
    pub fn flaeche_zuordnen(&mut self, flaeche: i64, haus: Option<i64>) -> Result<()> {
        let zaehlung = self.zaehlung_der_flaeche(flaeche)?;
        if let Some(h) = haus {
            let z: Option<i64> = self
                .conn
                .query_row("SELECT zaehlung_id FROM houses WHERE id = ?1", [h], |r| {
                    r.get(0)
                })
                .optional()?;
            match z {
                None => {
                    return Err(Fehler::Ungueltig(
                        tr!("Dieses Haus gibt es nicht.", "This house does not exist.").into(),
                    ));
                }
                Some(z) if z != zaehlung => {
                    return Err(Fehler::Ungueltig(
                        tr!(
                            "Das Haus gehört zu einer anderen Zählung als der Plan.",
                            "The house belongs to a different numbering than the plan."
                        )
                        .into(),
                    ));
                }
                Some(_) => {}
            }
        }
        self.conn.execute(
            "UPDATE plan_flaechen SET haus_id = ?1 WHERE id = ?2",
            params![haus, flaeche],
        )?;
        Ok(())
    }

    /// Verknüpft eine Fläche mit dem Haus dieser Nummer in der Zählung des Plans.
    pub fn flaeche_zuordnen_nummer(&mut self, flaeche: i64, nummer: &str) -> Result<i64> {
        let zaehlung = self.zaehlung_der_flaeche(flaeche)?;
        let (_, haus) = haus_der_nummer(&self.conn, zaehlung, nummer)?;
        self.flaeche_zuordnen(flaeche, Some(haus))?;
        Ok(haus)
    }

    /// Setzt ein Haus an eine Stelle des Plans, die der Mensch gewählt hat. Auf einem Haus oder
    /// Gebäude kommt die Nummer zu dessen Fläche dazu (eine freie Fläche wird verknüpft), sonst
    /// entsteht ein Punkt. Gibt die Kennung der Fläche zurück.
    pub fn haus_setzen(&mut self, plan: i64, nummer: &str, x: f64, y: f64) -> Result<i64> {
        let a = self.plan_ansicht(plan)?.ok_or_else(|| {
            Fehler::Ungueltig(
                tr!(
                    "Diesen Plan gibt es nicht mehr.",
                    "This plan no longer exists."
                )
                .into(),
            )
        })?;
        let (nr, haus) = haus_der_nummer(&self.conn, a.plan.zaehlung_id, nummer)?;
        let [rx, ry, rb, rh] = a.rahmen;
        if !((rx..=rx + rb).contains(&x) && (ry..=ry + rh).contains(&y)) {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Die Stelle liegt neben dem Plan. Bitte in den Plan klicken.",
                    "That spot is outside the plan. Please click inside the plan."
                )
                .into(),
            ));
        }
        let ziel = a.flaeche_bei(x, y).filter(|f| {
            matches!(
                f.art,
                FlaechenArt::Haus | FlaechenArt::Gebaeude | FlaechenArt::Punkt
            )
        });
        let Some(f) = ziel else {
            let r = a.punktradius();
            let pfad =
                geometrie::pfad_text(&geometrie::ellipse(x, y, r, r, geometrie::Affin::EINS));
            let oben = a.flaechen.iter().map(|f| f.reihenfolge).max().unwrap_or(0) + 1;
            self.conn.execute(
                "INSERT INTO plan_flaechen (plan_id, art, pfad, text_x, text_y, haus_id, reihenfolge) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![plan, FlaechenArt::Punkt.als_text(), pfad, x, y, haus, oben],
            )?;
            return Ok(self.conn.last_insert_rowid());
        };
        if a.flaechen
            .iter()
            .any(|g| g.pfad == f.pfad && g.kennung == f.kennung && g.haus_id == Some(haus))
        {
            return Err(Fehler::Ungueltig(trf!(
                "Haus {nr} steht schon auf dieser Fläche.",
                "House {nr} is already on this area."
            )));
        }
        if f.haus_id.is_none() {
            self.flaeche_zuordnen(f.id, Some(haus))?;
            return Ok(f.id);
        }
        let [tx, ty] = a.freie_stelle(f, x, y);
        self.conn.execute(
            "INSERT INTO plan_flaechen (plan_id, art, pfad, kennung, name, text_x, text_y, \
             haus_id, reihenfolge, pfad_plan, gezeichnet) \
             SELECT plan_id, art, pfad, kennung, name, ?2, ?3, ?4, reihenfolge, pfad_plan, gezeichnet \
             FROM plan_flaechen WHERE id = ?1",
            params![f.id, tx, ty, haus],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Nimmt ein von Hand gesetztes Haus wieder von der Karte. Flächen aus dem Plan bleiben,
    /// nur ihre Verknüpfung wird gelöst.
    pub fn von_karte_nehmen(&mut self, flaeche: i64) -> Result<()> {
        let plan: i64 = self
            .conn
            .query_row(
                "SELECT plan_id FROM plan_flaechen WHERE id = ?1",
                [flaeche],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                Fehler::Ungueltig(
                    tr!("Diese Fläche gibt es nicht.", "This area does not exist.").into(),
                )
            })?;
        let a = self.plan_ansicht(plan)?;
        let Some(f) = a.as_ref().and_then(|a| a.flaeche(flaeche)) else {
            return Err(Fehler::Ungueltig(
                tr!("Diese Fläche gibt es nicht.", "This area does not exist.").into(),
            ));
        };
        if !f.von_hand() {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Diese Nummer kommt aus dem Plan und wurde nicht von Hand gesetzt.",
                    "This number comes from the plan and was not placed by hand."
                )
                .into(),
            ));
        }
        // eine dazugesetzte Nummer hat keine eigene Beschriftung im Plan, aber Geschwister
        let geschwister = a
            .iter()
            .flat_map(|a| &a.flaechen)
            .any(|g| g.id < f.id && g.pfad == f.pfad && g.kennung == f.kennung);
        if f.art == FlaechenArt::Punkt || f.gezeichnet || (f.beschriftung.is_none() && geschwister)
        {
            self.conn
                .execute("DELETE FROM plan_flaechen WHERE id = ?1", [flaeche])?;
            Ok(())
        } else {
            self.flaeche_zuordnen(flaeche, None)
        }
    }

    fn zaehlung_der_flaeche(&self, flaeche: i64) -> Result<i64> {
        self.conn
            .query_row(
                "SELECT p.zaehlung_id FROM plan_flaechen f JOIN plaene p ON p.id = f.plan_id \
                 WHERE f.id = ?1",
                [flaeche],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                Fehler::Ungueltig(
                    tr!("Diese Fläche gibt es nicht.", "This area does not exist.").into(),
                )
            })
    }

    /// Flächen eines Hauses in allen Plänen: (Plan, Fläche).
    pub fn flaechen_des_hauses(&self, haus: i64) -> Result<Vec<(i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT plan_id, id FROM plan_flaechen WHERE haus_id = ?1 ORDER BY plan_id, id",
        )?;
        let liste = stmt
            .query_map([haus], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }
}
