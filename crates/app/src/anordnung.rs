//! Bereiche frei anordnen: am Griff mit den sechs Punkten ziehen, neben oder unter einen anderen
//! Bereich, oder aus dem Fenster heraus in ein eigenes. Vorbild ist das Lesepult.
//!
//! * Jede [`Sicht`] (Karte, Karte bearbeiten, Quellen, Prüfen, Haus) hat höchstens drei
//!   [`Bereich`]e und ihre eigene Anordnung. [`teile`] sagt, was gerade zu sehen ist.
//! * [`aufriss`] rechnet daraus die Rechtecke; Ansicht, Schieber und Ziele benutzen dieselbe
//!   Rechnung. Angezeigt wird beim Ziehen genau der Platz, an dem der Bereich landet.
//! * Eigene Fenster gibt es, solange ihre Sicht offen ist (`fenster_abgleichen`). Der
//!   Datenstand ist derselbe, also folgen alle Fenster einander von selbst.

mod ablauf;
mod stand;
mod widget;

use std::cell::RefCell;
use std::collections::BTreeMap;

use iced::widget::{
    Column, button, center, column, container, mouse_area, opaque, row, space, stack, text,
};
use iced::{Alignment, Element, Length, Point, Rectangle, Size, Vector, window};

pub use ablauf::{FensterArt, Nachricht, fenster_einstellungen};
pub use stand::{Anordnung, Anordnungen, Bereich, Fensterlage, Seite, Sicht};

use crate::app::{App, Message, ProjektTab, Workspace};
use crate::stil;

/// Rand rundum und Fuge zwischen zwei Bereichen.
pub const RAND: f32 = 12.0;
/// Höhe der Zeile mit Griff und Name über jedem Bereich.
pub const KOPF: f32 = 28.0;
/// Weniger hoch und breit wird ein Bereich am Schieber nicht.
const HOEHE_MIN: f32 = 90.0;
const BREITE_MIN: f32 = 180.0;
/// So viel bleibt der Mitte neben den anderen.
const MITTE_MIN: f32 = 280.0;
/// So liegt ein eigenes Fenster unter dem Zeiger, wenn es losgelassen wird.
const GRIFF_IM_FENSTER: Vector = Vector::new(40.0, 14.0);
/// Kleinstes eigenes Fenster.
const FENSTER_MIN: Size = Size::new(320.0, 240.0);
/// Sechs Punkte: hier anfassen und ziehen.
const GRIFF: &str =
    r#"<path stroke-width="3.4" d="M9 6h.01M9 12h.01M9 18h.01M15 6h.01M15 12h.01M15 18h.01"/>"#;

pub const EINER_BLEIBT: sprache::Wort = sprache::Wort::neu(
    "Ein Bereich bleibt immer im Hauptfenster.",
    "One area always stays in the main window.",
);
/// Eintrag im Menü „Ansicht“ und im Menü am Namen.
pub const STANDARD: sprache::Wort = sprache::Wort::neu("Standardanordnung", "Default layout");

/// Wie breit ein Bereich ohne Zutun ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Breite {
    /// Bekommt den Platz, den die anderen lassen; höchstens einer je Sicht.
    Rest,
    /// Anteil an der Breite des Fensters, mindestens und höchstens so viele Punkte.
    Anteil(f32, f32, f32),
}

/// Die Liste links in Quellen und Prüfen.
pub const LISTE: Breite = Breite::Anteil(0.28, 220.0, 300.0);

/// Ein Bereich, wie er gerade zu sehen ist.
pub struct Teil<'a> {
    pub mass: Mass,
    pub inhalt: Element<'a, Message>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mass {
    pub bereich: Bereich,
    /// Unter diesem Namen merkt sich die Anordnung die Breite. Die Legende der Karte und ein
    /// Haus stehen an derselben Stelle, sind aber verschieden breit.
    pub schluessel: &'static str,
    pub breite: Breite,
    /// Steht neben dem Griff.
    pub name: &'static str,
}

impl<'a> Teil<'a> {
    pub fn neu(
        bereich: Bereich,
        schluessel: &'static str,
        name: &'static str,
        breite: Breite,
        inhalt: impl Into<Element<'a, Message>>,
    ) -> Teil<'a> {
        Teil {
            mass: Mass {
                bereich,
                schluessel,
                breite,
                name,
            },
            inhalt: inhalt.into(),
        }
    }

    pub fn mitte(name: &'static str, inhalt: impl Into<Element<'a, Message>>) -> Teil<'a> {
        Teil::neu(Bereich::Mitte, "mitte", name, Breite::Rest, inhalt)
    }

    /// Die Auswahlliste unter „Prüfen“.
    pub fn liste(inhalt: impl Into<Element<'a, Message>>) -> Teil<'a> {
        let name = tr!("Auswahl", "Selection");
        Teil::neu(Bereich::Liste, "liste", name, LISTE, inhalt)
    }
}

/// Was der Schieber zwischen zwei Bereichen verändert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Schieber {
    /// Zwischen den Spalten `i` und `i + 1`.
    Spalten(usize),
    /// Zwischen zwei Bereichen untereinander.
    Hoehe(Bereich, Bereich),
}

/// Die Rechtecke einer Anordnung in einer Fläche.
#[derive(Debug, Clone, Default)]
struct Aufriss {
    bereiche: Vec<(Bereich, Rectangle)>,
    schieber: Vec<(Schieber, Rectangle)>,
    /// Lage der Spalten: links und Breite.
    spalten: Vec<(f32, f32)>,
    /// Die Spalte, die den übrigen Platz bekommt.
    rest: Option<usize>,
}

impl Aufriss {
    fn rechteck(&self, b: Bereich) -> Option<Rectangle> {
        self.bereiche.iter().find(|(x, _)| *x == b).map(|(_, r)| *r)
    }
}

/// Die Spalten von `a`, soweit gerade etwas darin zu sehen ist.
fn sichtbare(a: &Anordnung, masse: &[Mass]) -> Vec<Vec<Mass>> {
    let mass = |b: &Bereich| masse.iter().find(|m| m.bereich == *b).copied();
    (a.spalten.iter())
        .map(|s| s.iter().filter_map(mass).collect())
        .filter(|s: &Vec<Mass>| !s.is_empty())
        .collect()
}

/// Teilt `platz` auf die `spalten` auf.
fn aufriss(spalten: &[Vec<Mass>], a: &Anordnung, platz: Size) -> Aufriss {
    let n = spalten.len();
    let rest = (spalten.iter()).position(|s| s.iter().any(|m| m.breite == Breite::Rest));
    let nutzbar = (platz.width - 2.0 * RAND - RAND * n.saturating_sub(1) as f32).max(0.0);
    // Mehrere untereinander richten sich nach dem oberen.
    let wunsch = |s: &Vec<Mass>| {
        let m = &s[0];
        let gemerkt = a.breiten.get(m.schluessel).copied();
        gemerkt.unwrap_or(match m.breite {
            Breite::Anteil(anteil, von, bis) => (platz.width * anteil).clamp(von, bis),
            Breite::Rest => 1.0,
        })
    };
    let mut breiten: Vec<f32> = spalten.iter().map(wunsch).collect();
    if let Some(r) = rest {
        breiten[r] = 0.0;
        let summe: f32 = breiten.iter().sum();
        let hoechstens = (nutzbar - MITTE_MIN).max(nutzbar * 0.5);
        if summe > hoechstens {
            breiten.iter_mut().for_each(|b| *b *= hoechstens / summe);
        }
        breiten[r] = nutzbar - breiten.iter().sum::<f32>();
    } else {
        let summe: f32 = breiten.iter().sum();
        breiten.iter_mut().for_each(|b| *b *= nutzbar / summe);
    }
    let mut aus = Aufriss {
        rest,
        ..Aufriss::default()
    };
    // Über der Kopfzeile braucht es keinen eigenen Rand.
    let oben = RAND / 3.0;
    let hoehe = (platz.height - oben - RAND).max(0.0);
    let mut x = RAND;
    for (i, (s, breite)) in spalten.iter().zip(breiten).enumerate() {
        let gewicht = |m: &Mass| a.hoehen.get(&m.bereich).copied().unwrap_or(1.0);
        let summe: f32 = s.iter().map(gewicht).sum();
        let frei = (hoehe - RAND * s.len().saturating_sub(1) as f32).max(0.0);
        let mut y = oben;
        for (k, m) in s.iter().enumerate() {
            let h = frei * gewicht(m) / summe;
            let r = Rectangle::new(Point::new(x, y), Size::new(breite, h));
            aus.bereiche.push((m.bereich, r));
            y += h;
            if let Some(darunter) = s.get(k + 1) {
                let fuge = Rectangle::new(Point::new(x, y), Size::new(breite, RAND));
                let was = Schieber::Hoehe(m.bereich, darunter.bereich);
                aus.schieber.push((was, fuge));
            }
            y += RAND;
        }
        aus.spalten.push((x, breite));
        x += breite;
        if i + 1 < n {
            let fuge = Rectangle::new(Point::new(x, oben), Size::new(RAND, hoehe));
            aus.schieber.push((Schieber::Spalten(i), fuge));
        }
        x += RAND;
    }
    aus
}

/// Die Anordnung, wenn die Fuge `s` jetzt bei `bei` beginnt (waagerecht bzw. senkrecht).
fn geschoben(
    a: &Aufriss,
    spalten: &[Vec<Mass>],
    alt: &Anordnung,
    s: Schieber,
    bei: f32,
) -> Anordnung {
    let mut neu = alt.clone();
    match s {
        Schieber::Hoehe(oben, unten) => {
            let (Some(o), Some(u)) = (a.rechteck(oben), a.rechteck(unten)) else {
                return neu;
            };
            let beide = o.height + u.height;
            if beide < 2.0 * HOEHE_MIN {
                return neu;
            }
            let hoehe = (bei - o.y).clamp(HOEHE_MIN, beide - HOEHE_MIN);
            let gewicht = |b| alt.hoehen.get(&b).copied().unwrap_or(1.0);
            let summe = gewicht(oben) + gewicht(unten);
            neu.hoehen.insert(oben, summe * hoehe / beide);
            neu.hoehen.insert(unten, summe * (1.0 - hoehe / beide));
        }
        Schieber::Spalten(i) => {
            let mut breiten: Vec<f32> = a.spalten.iter().map(|s| s.1).collect();
            let zusammen = breiten[i] + breiten[i + 1];
            let links = bei - a.spalten[i].0;
            // Die Spalte neben der Fuge, die nicht den Rest bekommt; dessen Breite gibt nach.
            let (spalte, wunsch, frei) = match a.rest {
                Some(r) if i < r => (i, links, breiten[r]),
                Some(r) => (i + 1, zusammen - links, breiten[r]),
                None => (i, links, breiten[i + 1]),
            };
            let mindestens = if a.rest.is_some() {
                MITTE_MIN
            } else {
                BREITE_MIN
            };
            let hoechstens = breiten[spalte] + frei - mindestens;
            if hoechstens < BREITE_MIN {
                return neu;
            }
            let breite = wunsch.clamp(BREITE_MIN, hoechstens);
            if a.rest.is_none() {
                breiten[i + 1] = zusammen - breite;
            }
            breiten[spalte] = breite;
            for (k, s) in spalten.iter().enumerate() {
                if a.rest != Some(k) {
                    for m in s {
                        neu.breiten.insert(m.schluessel.to_string(), breiten[k]);
                    }
                }
            }
        }
    }
    neu
}

/// Wo `b` landet, wenn es bei `p` losgelassen wird: Nachbar und Seite.
fn ziel_bei(bereiche: &[(Bereich, Rectangle)], b: Bereich, p: Point) -> Option<(Bereich, Seite)> {
    let (an, r) = bereiche.iter().find(|(x, r)| *x != b && r.contains(p))?;
    let seite = if p.y > r.y + r.height * 0.62 {
        Seite::Unten
    } else if p.x < r.center_x() {
        Seite::Links
    } else {
        Seite::Rechts
    };
    Some((*an, seite))
}

// ---------- Ansicht ----------

impl ProjektTab {
    pub fn sicht(&self) -> Sicht {
        match self.workspace {
            Workspace::Karte if self.zeichnen.offen => Sicht::KarteBearbeiten,
            Workspace::Karte => Sicht::Karte,
            Workspace::Quellen => Sicht::Quellen,
            Workspace::Pruefen => Sicht::Pruefen,
            Workspace::Haeuser => Sicht::Haus,
        }
    }
}

/// Zeile über einem Bereich: sechs Punkte und der Name. Greifen lässt sich die ganze Zeile, das
/// übernimmt das Widget; ein Klick öffnet das Menü.
fn kopf<'a>(name: &'a str) -> Element<'a, Message> {
    container(
        row![
            crate::ui::symbol(GRIFF, 16.0, stil::GEDAEMPFT),
            text(name).size(13).font(stil::SANS_HALBFETT)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .width(Length::Fill)
    .height(KOPF)
    .align_y(Alignment::Center)
    .into()
}

/// Kleines Menü unter dem Namen eines Bereichs.
fn menue<'a>(b: Bereich, draussen: bool) -> Element<'a, Message> {
    let eintrag = |t: &'static str, n| {
        gestalt::menue::eintrag(t, None, "", Some(Message::Anordnung(n)), None, false)
    };
    let erster = if draussen {
        eintrag(
            tr!("Zurück ins Hauptfenster", "Back to the main window"),
            Nachricht::Heim(b),
        )
    } else {
        eintrag(
            tr!("Eigenes Fenster", "Separate window"),
            Nachricht::Loesen {
                bereich: b,
                punkt: None,
                groesse: None,
            },
        )
    };
    let l = Column::new()
        .push(erster)
        .push(eintrag(STANDARD.t(), Nachricht::Standard));
    opaque(container(l).padding(5).width(230).style(stil::menue))
}

/// Verteilt `teile` auf die Kinder des Widgets: immer alle drei Bereiche in derselben
/// Reihenfolge, damit jeder beim Umstellen seinen Zustand behält; was fehlt, ist leer.
fn kinder<'a>(
    mut teile: Vec<Teil<'a>>,
    menue: Element<'a, Message>,
) -> (Vec<Element<'a, Message>>, Vec<Mass>) {
    let masse: Vec<Mass> = teile.iter().map(|t| t.mass).collect();
    let mut kinder: Vec<Element<'a, Message>> = Vec::with_capacity(7);
    for b in Bereich::ALLE {
        let teil = teile.iter().position(|t| t.mass.bereich == b);
        kinder.push(teil.map_or_else(
            || space().into(),
            |i| {
                container(teile.swap_remove(i).inhalt)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(stil::weiss)
                    .clip(true)
                    .into()
            },
        ));
    }
    for b in Bereich::ALLE {
        let m = masse.iter().find(|m| m.bereich == b);
        kinder.push(m.map_or_else(|| space().into(), |m| kopf(m.name)));
    }
    kinder.push(menue);
    (kinder, masse)
}

/// Die Bereiche der Sicht `sicht` im Hauptfenster.
pub fn ansicht<'a>(app: &'a App, sicht: Sicht, mut teile: Vec<Teil<'a>>) -> Element<'a, Message> {
    let a = app.anordnung(sicht);
    teile.retain(|t| a.im_hauptfenster(t.mass.bereich));
    let leer = teile.is_empty();
    let da = |b: Bereich| teile.iter().any(|t| t.mass.bereich == b);
    let offen = app.lage.menue.filter(|b| da(*b));
    let (kinder, masse) = kinder(
        teile,
        offen.map_or_else(|| space().into(), |b| menue(b, false)),
    );
    let inhalt = widget::Flaeche::neu(kinder, a, masse)
        .menue(offen)
        .fremd(app.lage.zug)
        .merken(&app.lage.flaeche);
    if !leer {
        return inhalt.into();
    }
    stack![
        center(
            column![
                text(tr!(
                    "Dieser Bereich steht in einem eigenen Fenster.",
                    "This area is in its own window."
                ))
                .font(stil::SANS)
                .size(14)
                .style(stil::text2),
                button(crate::ui::t(tr!("Zurückholen", "Bring back")))
                    .padding([7, 16])
                    .style(stil::knopf)
                    .on_press(Message::Anordnung(Nachricht::Heim(Bereich::Mitte))),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
        ),
        inhalt,
    ]
    .into()
}

/// Ein offenes eigenes Fenster.
#[derive(Debug, Clone, Copy)]
struct Eigenes {
    sicht: Sicht,
    bereich: Bereich,
    skalierung: f32,
    ort: Option<Point>,
}

/// Wo im Hauptfenster was steht, wie zuletzt gezeichnet (setzt das Widget).
#[derive(Debug, Default)]
struct Gezeichnet {
    fenster: Size,
    /// Rechtecke im Fenster gerechnet.
    bereiche: Vec<(Bereich, Rectangle)>,
}

/// Die Fenster der App und was gerade gezogen wird.
#[derive(Debug, Default)]
pub struct Lage {
    haupt: Option<window::Id>,
    haupt_ort: Option<Point>,
    /// Skalierung des Hauptfensters; 0, solange unbekannt.
    haupt_skalierung: f32,
    eigene: BTreeMap<window::Id, Eigenes>,
    /// Ein Bereich aus einem eigenen Fenster über dem Hauptfenster, dort gerechnet.
    zug: Option<(Bereich, Point)>,
    menue: Option<Bereich>,
    flaeche: RefCell<Gezeichnet>,
    /// Lage oder Größe eines Fensters ist anders als gespeichert.
    ungemerkt: bool,
}

impl Lage {
    pub fn menue(&self) -> Option<Bereich> {
        self.menue
    }

    /// Schließen des Menüs mit Esc; `true`, wenn eins offen war.
    pub fn menue_zu(&mut self) -> bool {
        self.menue.take().is_some()
    }

    fn fenster_von(&self, b: Bereich) -> Option<(window::Id, Eigenes)> {
        let e = self.eigene.iter().find(|(_, e)| e.bereich == b);
        e.map(|(id, e)| (*id, *e))
    }
}

impl App {
    /// Inhalt eines eigenen Fensters.
    pub fn fenster_ansicht(&self, b: Bereich) -> Element<'_, Message> {
        let nichts = || -> Element<'_, Message> {
            container(center(
                text(tr!(
                    "Hier ist gerade nichts zu zeigen.",
                    "There is nothing to show here right now."
                ))
                .font(stil::SANS)
                .size(14)
                .style(stil::text2),
            ))
            .style(stil::grund)
            .into()
        };
        let Some(p) = self.projekt().filter(|_| !self.datei_offen) else {
            return nichts();
        };
        let mut teile = crate::shell::teile(p).unwrap_or_default();
        teile.retain(|t| t.mass.bereich == b);
        if teile.is_empty() {
            return nichts();
        }
        let offen = self.lage.menue.filter(|x| *x == b);
        let (kinder, masse) = kinder(
            teile,
            offen.map_or_else(|| space().into(), |b| menue(b, true)),
        );
        let inhalt = widget::Flaeche::neu(kinder, self.anordnung(p.sicht()), masse)
            .menue(offen)
            .allein(b);
        let mut ebenen = vec![container(inhalt).style(stil::grund).into()];
        // Ein Dialog im Hauptfenster geht vor.
        if self.dialog.is_some() || self.aktualisierung.dialog {
            ebenen.push(opaque(
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Anordnung(Nachricht::HauptVor)),
            ));
        }
        stack(ebenen).into()
    }
}

#[cfg(test)]
mod tests {
    use super::Bereich::{Daneben, Liste, Mitte};
    use super::*;

    const PLATZ: Size = Size::new(1440.0, 800.0);

    fn mass(b: Bereich) -> Mass {
        let (schluessel, breite) = match b {
            Liste => ("liste", LISTE),
            Mitte => ("mitte", Breite::Rest),
            Daneben => ("daneben", Breite::Anteil(0.4, 320.0, 420.0)),
        };
        Mass {
            bereich: b,
            schluessel,
            breite,
            name: "",
        }
    }

    fn anordnung(spalten: &[&[Bereich]]) -> Anordnung {
        Anordnung {
            spalten: spalten.iter().map(|s| s.to_vec()).collect(),
            ..Anordnung::default()
        }
    }

    /// Aufriss der Anordnung `a`, wenn alles zu sehen ist.
    fn alles(a: &Anordnung) -> (Vec<Vec<Mass>>, Aufriss) {
        let s = sichtbare(a, &Bereich::ALLE.map(mass));
        let r = aufriss(&s, a, PLATZ);
        (s, r)
    }

    fn breite(a: &Anordnung, b: Bereich) -> f32 {
        alles(a).1.rechteck(b).unwrap().width
    }

    #[test]
    fn schieber_aendern_was_neben_ihnen_steht() {
        let a = Anordnung::default();
        let (s, r) = alles(&a);
        assert_eq!(breite(&a, Liste), 300.0);
        assert_eq!(breite(&a, Daneben), 420.0);
        assert_eq!(breite(&a, Mitte), 1440.0 - 48.0 - 720.0);
        let b = geschoben(&r, &s, &a, Schieber::Spalten(0), 12.0 + 260.0);
        assert_eq!((breite(&b, Liste), breite(&b, Daneben)), (260.0, 420.0));
        let b = geschoben(&r, &s, &a, Schieber::Spalten(1), 1440.0 - 24.0 - 500.0);
        assert_eq!((breite(&b, Liste), breite(&b, Daneben)), (300.0, 500.0));
        // Die Mitte behält ihren Platz, und nichts wird zu schmal.
        let b = geschoben(&r, &s, &a, Schieber::Spalten(1), 0.0);
        assert!((breite(&b, Mitte) - MITTE_MIN).abs() < 0.1);
        let b = geschoben(&r, &s, &a, Schieber::Spalten(0), 0.0);
        assert_eq!(breite(&b, Liste), BREITE_MIN);
    }

    #[test]
    fn schieber_zwischen_zweien_ohne_die_mitte() {
        // Karte rechts außen: zwischen den beiden anderen ändert sich nur die linke.
        let a = anordnung(&[&[Liste], &[Daneben], &[Mitte]]);
        let (s, r) = alles(&a);
        let b = geschoben(&r, &s, &a, Schieber::Spalten(0), 12.0 + 350.0);
        assert_eq!((breite(&b, Liste), breite(&b, Daneben)), (350.0, 420.0));
        // Die Karte im eigenen Fenster: Beide teilen sich den Platz.
        let a = anordnung(&[&[Liste], &[Daneben]]);
        let (s, r) = alles(&a);
        assert_eq!(breite(&a, Liste) + breite(&a, Daneben), 1440.0 - 36.0);
        let b = geschoben(&r, &s, &a, Schieber::Spalten(0), 12.0 + 700.0);
        assert!((breite(&b, Liste) - 700.0).abs() < 0.1);
    }

    #[test]
    fn untereinander() {
        let a = anordnung(&[&[Liste, Daneben], &[Mitte]]);
        let (s, r) = alles(&a);
        let l = r.rechteck(Liste).unwrap();
        assert_eq!(l.height, r.rechteck(Daneben).unwrap().height);
        let b = geschoben(&r, &s, &a, Schieber::Hoehe(Liste, Daneben), l.y + 200.0);
        let hoehe = alles(&b).1.rechteck(Liste).unwrap().height;
        assert!((hoehe - 200.0).abs() < 0.1, "{hoehe}");
        // Winzig: nichts wird negativ.
        let r = aufriss(&s, &a, Size::new(5.0, 5.0));
        assert!((r.bereiche.iter()).all(|(_, r)| r.width >= 0.0 && r.height >= 0.0));
    }

    #[test]
    fn ziele() {
        let (_, r) = alles(&Anordnung::default());
        let bei = |x, y| ziel_bei(&r.bereiche, Daneben, Point::new(x, y));
        assert_eq!(bei(50.0, 100.0), Some((Liste, Seite::Links)));
        assert_eq!(bei(280.0, 100.0), Some((Liste, Seite::Rechts)));
        assert_eq!(bei(50.0, 700.0), Some((Liste, Seite::Unten)));
        assert_eq!(bei(1300.0, 100.0), None, "über sich selbst");
    }
}
