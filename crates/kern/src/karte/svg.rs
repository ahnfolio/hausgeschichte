//! SVG lesen: gefüllte Formen und Beschriftungen in Plankoordinaten.
//!
//! Gelesen wird nur, was für einen Plan nötig ist: Gruppen mit Transformationen, Pfade,
//! Rechtecke, Vielecke, Kreise und Ellipsen mit Füllung sowie Texte. Was eine Zeichnung nur
//! schmückt (Verläufe, Filter, Masken), bleibt draußen; ausgeblendete Ebenen auch.

use super::geometrie::{self, Affin, Stueck};
use crate::{Fehler, Result};

const INKSCAPE: &str = "http://www.inkscape.org/namespaces/inkscape";

/// Füllung einer Form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Fuellung {
    Farbe(u8, u8, u8),
    /// Verlauf, Muster oder eine unbekannte Angabe
    Andere,
}

impl Fuellung {
    /// Blau bis Türkis, wie Wasser in Plänen meist gemalt wird.
    pub(crate) fn ist_wasserfarbe(self) -> bool {
        let Fuellung::Farbe(r, g, b) = self else {
            return false;
        };
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        let hoch = r.max(g).max(b);
        let tief = r.min(g).min(b);
        if hoch < 60.0 || hoch - tief < 0.15 * hoch {
            return false;
        }
        let d = hoch - tief;
        let farbton = if hoch == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if hoch == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (165.0..=255.0).contains(&farbton)
    }
}

/// Eine gefüllte Form.
#[derive(Debug, Clone)]
pub(crate) struct Form {
    pub kennung: Option<String>,
    pub stuecke: Vec<Stueck>,
    pub ringe: Vec<Vec<[f64; 2]>>,
    pub umriss: [f64; 4],
    pub fuellung: Fuellung,
    /// Bezeichnungen der Ebenen und Gruppen darüber (klein geschrieben), etwa „gewässer“
    pub hinweis: String,
}

impl Form {
    pub(crate) fn enthaelt(&self, x: f64, y: f64) -> bool {
        let [a, b, c, d] = self.umriss;
        x >= a && x <= c && y >= b && y <= d && geometrie::enthaelt(&self.ringe, x, y)
    }
}

/// Eine Beschriftung; `x`, `y` ist die geschätzte Mitte des Textes in Plankoordinaten.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Text {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub groesse: f64,
    pub winkel: f64,
}

/// Inhalt einer SVG-Datei, soweit er für einen Plan zählt.
#[derive(Debug, Clone)]
pub(crate) struct SvgPlan {
    /// Sichtbarer Ausschnitt: x, y, Breite, Höhe
    pub rahmen: [f64; 4],
    /// in Zeichenfolge: spätere liegen oben
    pub formen: Vec<Form>,
    pub texte: Vec<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Anker {
    Anfang,
    Mitte,
    Ende,
}

/// Was Kinder von ihren Gruppen erben.
#[derive(Debug, Clone)]
struct Erbe {
    m: Affin,
    /// `None` = nicht angegeben (dann füllt SVG schwarz), `Some(None)` = `fill:none`
    fuellung: Option<Option<Fuellung>>,
    schrift: f64,
    anker: Anker,
    hinweis: String,
}

/// Elemente, die nichts Sichtbares zum Plan beitragen.
const UEBERGEHEN: &[&str] = &[
    "defs",
    "clipPath",
    "mask",
    "symbol",
    "marker",
    "pattern",
    "metadata",
    "title",
    "desc",
    "style",
    "script",
    "namedview",
    "linearGradient",
    "radialGradient",
    "filter",
    "foreignObject",
];

/// Eine Eigenschaft aus `style` oder, falls dort nicht, aus dem gleichnamigen Attribut.
fn eigenschaft<'a>(k: roxmltree::Node<'a, 'a>, name: &str) -> Option<&'a str> {
    if let Some(stil) = k.attribute("style") {
        for teil in stil.split(';') {
            if let Some((n, w)) = teil.split_once(':')
                && n.trim() == name
            {
                return Some(w.trim());
            }
        }
    }
    k.attribute(name).map(str::trim)
}

/// Zahl am Anfang eines Werts wie „15px“ oder „12.5“.
fn zahl(wert: &str) -> Option<f64> {
    let ende = wert
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(wert.len());
    wert[..ende].parse().ok()
}

/// Erste Zahl einer Liste wie „10 20 30“ (Text-Positionen).
fn erste_zahl(wert: &str) -> Option<f64> {
    wert.split([' ', ','])
        .find(|s| !s.is_empty())
        .and_then(zahl)
}

fn attr_zahl(k: roxmltree::Node, name: &str) -> f64 {
    k.attribute(name).and_then(zahl).unwrap_or(0.0)
}

fn fuellung_lesen(wert: &str) -> Option<Fuellung> {
    if wert == "none" || wert == "transparent" {
        return None;
    }
    match wert.parse::<svgtypes::Color>() {
        Ok(c) if c.alpha == 0 => None,
        Ok(c) => Some(Fuellung::Farbe(c.red, c.green, c.blue)),
        Err(_) => Some(Fuellung::Andere),
    }
}

/// Liest eine SVG-Datei.
pub(crate) fn lesen(svg: &str) -> Result<SvgPlan> {
    let optionen = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(svg, optionen).map_err(|e| {
        Fehler::Ungueltig(trf!(
            "Die Datei ist keine lesbare SVG: {e}",
            "The file is not a readable SVG: {e}"
        ))
    })?;
    let wurzel = doc.root_element();
    if wurzel.tag_name().name() != "svg" {
        return Err(Fehler::Ungueltig(
            tr!(
                "Die Datei ist keine SVG (kein <svg> am Anfang).",
                "The file is not an SVG (no <svg> at the start)."
            )
            .into(),
        ));
    }
    let mut plan = SvgPlan {
        rahmen: [0.0; 4],
        formen: Vec::new(),
        texte: Vec::new(),
    };
    let erbe = Erbe {
        m: Affin::EINS,
        fuellung: None,
        schrift: 16.0,
        anker: Anker::Anfang,
        hinweis: String::new(),
    };
    for kind in wurzel.children().filter(|k| k.is_element()) {
        gehen(kind, &erbe, &mut plan);
    }
    plan.rahmen = rahmen(wurzel).unwrap_or_else(|| {
        let [a, b, c, d] =
            plan.formen
                .iter()
                .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, f| {
                    [
                        r[0].min(f.umriss[0]),
                        r[1].min(f.umriss[1]),
                        r[2].max(f.umriss[2]),
                        r[3].max(f.umriss[3]),
                    ]
                });
        if a <= c {
            [a, b, c - a, d - b]
        } else {
            [0.0, 0.0, 100.0, 100.0]
        }
    });
    Ok(plan)
}

/// Ausschnitt aus `viewBox`, sonst aus Breite und Höhe.
fn rahmen(wurzel: roxmltree::Node) -> Option<[f64; 4]> {
    if let Some(v) = wurzel.attribute("viewBox") {
        let z: Vec<f64> = v
            .split([' ', ','])
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [x, y, b, h] = z[..]
            && b > 0.0
            && h > 0.0
        {
            return Some([x, y, b, h]);
        }
    }
    let b = wurzel.attribute("width").and_then(zahl)?;
    let h = wurzel.attribute("height").and_then(zahl)?;
    (b > 0.0 && h > 0.0).then_some([0.0, 0.0, b, h])
}

fn gehen(k: roxmltree::Node, eltern: &Erbe, plan: &mut SvgPlan) {
    let tag = k.tag_name().name();
    if UEBERGEHEN.contains(&tag) {
        return;
    }
    if eigenschaft(k, "display") == Some("none")
        || matches!(eigenschaft(k, "visibility"), Some("hidden" | "collapse"))
    {
        return;
    }
    let mut erbe = eltern.clone();
    if let Some(t) = k.attribute("transform").and_then(Affin::aus_text) {
        erbe.m = erbe.m.mal(t);
    }
    if let Some(f) = eigenschaft(k, "fill") {
        erbe.fuellung = Some(fuellung_lesen(f));
    }
    if eigenschaft(k, "fill-opacity").and_then(zahl) == Some(0.0)
        || eigenschaft(k, "opacity").and_then(zahl) == Some(0.0)
    {
        erbe.fuellung = Some(None);
    }
    if let Some(s) = eigenschaft(k, "font-size").and_then(zahl) {
        erbe.schrift = s;
    }
    match eigenschaft(k, "text-anchor") {
        Some("middle") => erbe.anker = Anker::Mitte,
        Some("end") => erbe.anker = Anker::Ende,
        Some("start") => erbe.anker = Anker::Anfang,
        _ => {}
    }
    for name in [
        k.attribute((INKSCAPE, "label")),
        k.attribute("class"),
        k.attribute("data-art"),
    ]
    .into_iter()
    .flatten()
    {
        erbe.hinweis.push(' ');
        erbe.hinweis.push_str(&name.to_lowercase());
    }
    let stuecke = match tag {
        "g" | "svg" | "a" | "switch" => {
            for kind in k.children().filter(|k| k.is_element()) {
                gehen(kind, &erbe, plan);
            }
            return;
        }
        "text" => {
            text_lesen(k, &erbe, plan);
            return;
        }
        "path" => geometrie::pfad_lesen(k.attribute("d").unwrap_or(""), erbe.m),
        "rect" => {
            let (x, y) = (attr_zahl(k, "x"), attr_zahl(k, "y"));
            let (b, h) = (attr_zahl(k, "width"), attr_zahl(k, "height"));
            if b <= 0.0 || h <= 0.0 {
                return;
            }
            geometrie::vieleck(&[(x, y), (x + b, y), (x + b, y + h), (x, y + h)], erbe.m)
        }
        "polygon" | "polyline" => {
            let z: Vec<f64> = k
                .attribute("points")
                .unwrap_or("")
                .split([' ', ',', '\n', '\t'])
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect();
            let punkte: Vec<(f64, f64)> =
                z.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
            geometrie::vieleck(&punkte, erbe.m)
        }
        "circle" => {
            let r = attr_zahl(k, "r");
            geometrie::ellipse(attr_zahl(k, "cx"), attr_zahl(k, "cy"), r, r, erbe.m)
        }
        "ellipse" => geometrie::ellipse(
            attr_zahl(k, "cx"),
            attr_zahl(k, "cy"),
            attr_zahl(k, "rx"),
            attr_zahl(k, "ry"),
            erbe.m,
        ),
        _ => return,
    };
    // ohne Angabe füllt SVG schwarz
    let Some(fuellung) = erbe.fuellung.unwrap_or(Some(Fuellung::Farbe(0, 0, 0))) else {
        return;
    };
    let ringe = geometrie::ringe(&stuecke);
    if ringe.is_empty() {
        return;
    }
    plan.formen.push(Form {
        kennung: k.attribute("id").map(String::from),
        umriss: geometrie::umriss(&ringe),
        stuecke,
        ringe,
        fuellung,
        hinweis: erbe.hinweis,
    });
}

/// Inhalt eines Textelements: Zeilen (tspan) mit Leerzeichen verbunden.
fn inhalt(k: roxmltree::Node) -> String {
    let mut teile: Vec<String> = Vec::new();
    for kind in k.children() {
        if kind.is_text() {
            teile.push(kind.text().unwrap_or("").to_string());
        } else if kind.is_element() && kind.tag_name().name() == "tspan" {
            let t: String = kind
                .descendants()
                .filter(|d| d.is_text())
                .filter_map(|d| d.text())
                .collect();
            teile.push(t);
        }
    }
    teile
        .join(" ")
        .replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn text_lesen(k: roxmltree::Node, erbe: &Erbe, plan: &mut SvgPlan) {
    let text = inhalt(k);
    if text.is_empty() {
        return;
    }
    // Lage und Schrift der ersten Zeile, falls sie eigene hat
    let erste = k
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "tspan");
    let wert = |name: &str| -> Option<f64> {
        erste
            .and_then(|t| t.attribute(name))
            .or_else(|| k.attribute(name))
            .and_then(erste_zahl)
    };
    let x = wert("x").unwrap_or(0.0);
    let y = wert("y").unwrap_or(0.0);
    let groesse = erste
        .and_then(|t| eigenschaft(t, "font-size"))
        .and_then(zahl)
        .unwrap_or(erbe.schrift);
    let anker = match erste.and_then(|t| eigenschaft(t, "text-anchor")) {
        Some("middle") => Anker::Mitte,
        Some("end") => Anker::Ende,
        Some("start") => Anker::Anfang,
        _ => erbe.anker,
    };
    // Breite geschätzt: Ziffern und Buchstaben sind etwa halb so breit wie hoch
    let breite = text.chars().count() as f64 * groesse * 0.55;
    let mitte_x = match anker {
        Anker::Anfang => x + breite / 2.0,
        Anker::Mitte => x,
        Anker::Ende => x - breite / 2.0,
    };
    let mitte_y = y - groesse * 0.35;
    let (px, py) = erbe.m.punkt(mitte_x, mitte_y);
    plan.texte.push(Text {
        text,
        x: px,
        y: py,
        groesse: groesse * erbe.m.massstab(),
        winkel: erbe.m.winkel(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasserfarben() {
        assert!(Fuellung::Farbe(0x78, 0xb3, 0xb3).ist_wasserfarbe());
        assert!(Fuellung::Farbe(0x40, 0x80, 0xff).ist_wasserfarbe());
        assert!(!Fuellung::Farbe(0xff, 0x55, 0x55).ist_wasserfarbe());
        assert!(!Fuellung::Farbe(0xff, 0xaa, 0xaa).ist_wasserfarbe());
        assert!(!Fuellung::Farbe(0x80, 0x80, 0x80).ist_wasserfarbe(), "grau");
        assert!(!Fuellung::Andere.ist_wasserfarbe());
    }

    #[test]
    fn ebenen_texte_und_ausgeblendetes() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="300mm" height="200mm">
          <defs><path id="vorlage" d="M0 0 H5 V5 Z" fill="red"/></defs>
          <g inkscape:label="Gewässer" style="fill:#3355ff">
            <path id="bach" d="M0 0 H50 V10 H0 Z"/>
          </g>
          <g style="display:none"><rect width="10" height="10" fill="red"/></g>
          <circle cx="100" cy="100" r="10" fill="red"/>
          <text x="100" y="100" text-anchor="middle" font-size="10" transform="scale(2)">Zwei<tspan> Zeilen</tspan></text>
        </svg>"##;
        let p = lesen(svg).unwrap();
        assert_eq!(p.rahmen, [0.0, 0.0, 300.0, 200.0]);
        assert_eq!(
            p.formen.len(),
            2,
            "Vorlage in defs und Ausgeblendetes zählen nicht"
        );
        assert_eq!(p.formen[0].kennung.as_deref(), Some("bach"));
        assert!(p.formen[0].hinweis.contains("gewässer"));
        assert_eq!(p.formen[0].fuellung, Fuellung::Farbe(0x33, 0x55, 0xff));
        assert!(p.formen[1].enthaelt(105.0, 100.0));
        let t = &p.texte[0];
        assert_eq!(t.text, "Zwei Zeilen");
        assert!(
            (t.x - 200.0).abs() < 1e-9 && (t.y - (200.0 - 7.0)).abs() < 1e-9,
            "{t:?}"
        );
        assert!((t.groesse - 20.0).abs() < 1e-9);
    }

    #[test]
    fn keine_svg() {
        assert!(lesen("<html/>").is_err());
        assert!(lesen("kein xml").is_err());
    }
}
