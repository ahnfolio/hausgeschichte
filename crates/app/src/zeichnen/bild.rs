//! Zeichnen und Anfassen auf der Karte: Straßen, Grundstücke, Griffe und der Entwurf.

use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Size, mouse};
use kern::karte::form::{self, Punkt};
use kern::karte::geometrie;
use kern::{PlanAnsicht, ZeichnungArt};

use super::{Ding, Griff, Nachricht, Werkzeug, Zustand, ecken};
use crate::app::Message;
use crate::karte::Abbildung;
use crate::stil;

/// Abstand zum Einrasten und Anfassen, in Bildpunkten.
const FANG: f32 = 10.0;
/// Kürzere Kanten bekommen keinen Griff in der Mitte.
const KANTE_MIN: f32 = 28.0;
/// Kleinere Teile bekommen gar keine Griffe.
const TEIL_MIN: f32 = 20.0;
/// Die Griffe für die Breite stehen mindestens so weit neben der Mittellinie.
const BREITE_MIN: f32 = 15.0;

pub const STRASSE: Color = stil::rgb(0xEAE4D3);
pub const STRASSE_RAND: Color = stil::rgb(0xCFC6AE);

fn linie(a: &Abbildung, punkte: &[Punkt], zu: bool) -> Path {
    Path::new(|b| {
        for (i, p) in punkte.iter().enumerate() {
            let q = a.zu_schirm(*p);
            if i == 0 {
                b.move_to(q);
            } else {
                b.line_to(q);
            }
        }
        if zu {
            b.close();
        }
    })
}

fn strich(farbe: Color, breite: f32) -> Stroke<'static> {
    Stroke::default()
        .with_color(farbe)
        .with_width(breite)
        .with_line_join(canvas::LineJoin::Round)
}

fn gestrichelt(farbe: Color, breite: f32) -> Stroke<'static> {
    Stroke {
        line_dash: LineDash {
            segments: &[4.0, 3.0],
            offset: 0,
        },
        ..strich(farbe, breite)
    }
}

/// Gezeichnete Straßen und Grundstücke, unter den Häusern.
pub fn zeichnungen(frame: &mut Frame, a: &Abbildung, plan: &PlanAnsicht, z: &Zustand) {
    for art in [ZeichnungArt::Strasse, ZeichnungArt::Grundstueck] {
        for x in plan
            .zeichnungen
            .iter()
            .filter(|x| x.art == art && z.zeigt_zeichnung(x))
        {
            let weg = linie(a, &x.umriss(), true);
            match art {
                ZeichnungArt::Strasse => {
                    frame.stroke(&weg, strich(STRASSE_RAND, 1.5));
                    frame.fill(&weg, STRASSE);
                }
                ZeichnungArt::Grundstueck => {
                    frame.fill(
                        &weg,
                        Color {
                            a: 0.07,
                            ..stil::GRUEN
                        },
                    );
                    frame.stroke(&weg, strich(stil::GRUEN, 1.3));
                }
            }
        }
    }
}

/// Name, Mitte, Winkel und Breite für die Schrift auf einer Straße: in der Mitte des längsten
/// Stücks, das auf dem Schirm zu sehen ist.
pub fn strassennamen(
    a: &Abbildung,
    plan: &PlanAnsicht,
    z: &Zustand,
) -> Vec<(String, Punkt, f64, f64)> {
    const TEILE: usize = 24;
    let zu_sehen = |p: Punkt| {
        let q = a.zu_schirm(p);
        (0.0..=a.groesse.width).contains(&q.x) && (0.0..=a.groesse.height).contains(&q.y)
    };
    plan.zeichnungen
        .iter()
        .filter(|x| x.art == ZeichnungArt::Strasse && z.zeigt_zeichnung(x))
        .filter_map(|x| {
            let name = x.name.clone()?;
            let (_, i, t) = (1..x.punkte.len())
                .filter_map(|i| {
                    let (p, q) = (x.punkte[i - 1], x.punkte[i]);
                    let sichtbar: Vec<f64> = (0..=TEILE)
                        .map(|t| t as f64 / TEILE as f64)
                        .filter(|t| zu_sehen([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]))
                        .collect();
                    let (von, bis) = (*sichtbar.first()?, *sichtbar.last()?);
                    Some(((bis - von) * form::abstand(p, q), i, (von + bis) / 2.0))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))?;
            let (p, q) = (x.punkte[i - 1], x.punkte[i]);
            let mut winkel = (q[1] - p[1]).atan2(q[0] - p[0]);
            // Schrift nie auf dem Kopf
            if winkel.abs() > std::f64::consts::FRAC_PI_2 {
                winkel -= std::f64::consts::PI.copysign(winkel);
            }
            Some((
                name,
                [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t],
                winkel,
                x.breiten[i - 1] + (x.breiten[i] - x.breiten[i - 1]) * t,
            ))
        })
        .collect()
}

/// Alle Griffe des Gewählten auf dem Schirm, zuoberst liegende zuerst.
pub fn griffe(a: &Abbildung, plan: &PlanAnsicht, z: &Zustand) -> Vec<(Griff, Point)> {
    let Some(d) = z.wahl.filter(|_| z.werkzeug == Werkzeug::Aendern) else {
        return Vec::new();
    };
    let ringe = ecken(plan, d);
    let strasse = match d {
        Ding::Zeichnung(id) => plan
            .zeichnung(id)
            .filter(|x| x.art == ZeichnungArt::Strasse),
        Ding::Flaeche(_) => None,
    };
    let [x0, y0, x1, y1] = geometrie::umriss(&ringe);
    if ((x1 - x0).max(y1 - y0) * a.massstab) < f64::from(TEIL_MIN) {
        return Vec::new();
    }
    let (mut vorn, mut hinten) = (Vec::new(), Vec::new());
    for (r, ring) in ringe.iter().enumerate() {
        let n = ring.len();
        for i in 0..n {
            let p = a.zu_schirm(ring[i]);
            vorn.push((Griff::Ecke(r, i), p));
            if strasse.is_some() && i + 1 == n {
                continue;
            }
            let q = a.zu_schirm(ring[(i + 1) % n]);
            if p.distance(q) >= KANTE_MIN {
                let mitte = Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
                hinten.push((Griff::Kante(r, i), mitte));
            }
        }
    }
    if let Some(s) = strasse {
        for (i, p) in s.punkte.iter().enumerate() {
            let q = form::quer(&s.punkte, i);
            let l = q[0].hypot(q[1]).max(1e-9);
            let halb = (s.breiten[i] / 2.0 * l * a.massstab).max(f64::from(BREITE_MIN));
            let m = a.zu_schirm(*p);
            for seite in [1.0, -1.0] {
                let weit = halb * seite / l;
                vorn.push((
                    Griff::Breite(i, seite),
                    Point::new(m.x + (q[0] * weit) as f32, m.y + (q[1] * weit) as f32),
                ));
            }
        }
    }
    vorn.extend(hinten);
    vorn
}

/// Der Griff unter der Maus; in der Fläche des Gewählten das Ganze.
fn griff_bei(a: &Abbildung, plan: &PlanAnsicht, z: &Zustand, p: Point) -> Option<Griff> {
    let mut nah: Vec<(Griff, f32)> = griffe(a, plan, z)
        .into_iter()
        .map(|(g, q)| (g, p.distance(q)))
        .filter(|g| g.1 <= FANG)
        .collect();
    // stabil: bei gleichem Abstand bleibt die Ecke vorn
    nah.sort_by(|a, b| a.1.total_cmp(&b.1));
    nah.first().map(|g| g.0).or_else(|| {
        (z.werkzeug == Werkzeug::Aendern
            && z.wahl.is_some()
            && z.treffer(plan, a.zu_plan(p)) == z.wahl)
            .then_some(Griff::Ganz)
    })
}

/// Auswahl, Griffe und Entwurf, über den Häusern.
pub fn oben(frame: &mut Frame, a: &Abbildung, plan: &PlanAnsicht, z: &Zustand) {
    auswahl(frame, a, plan, z);
    entwurf(frame, a, z);
}

fn auswahl(frame: &mut Frame, a: &Abbildung, plan: &PlanAnsicht, z: &Zustand) {
    let Some(d) = z.wahl else { return };
    let ringe = match d {
        Ding::Flaeche(id) => {
            let Some(f) = plan.flaeche(id) else { return };
            if let Some(alt) = &f.pfad_plan {
                let alt = geometrie::ringe(&geometrie::pfad_lesen(alt, geometrie::Affin::EINS));
                for r in &alt {
                    frame.stroke(&linie(a, r, true), gestrichelt(stil::TEXT2, 1.2));
                }
            }
            f.ringe.clone()
        }
        Ding::Zeichnung(id) => match plan.zeichnung(id) {
            Some(x) => vec![x.umriss()],
            None => return,
        },
    };
    for r in &ringe {
        let weg = linie(a, r, true);
        frame.fill(
            &weg,
            Color {
                a: 0.13,
                ..stil::BLAU
            },
        );
        frame.stroke(&weg, strich(stil::BLAU, 2.0));
    }
    if let Ding::Zeichnung(id) = d
        && let Some(x) = plan.zeichnung(id)
        && x.art == ZeichnungArt::Strasse
    {
        frame.stroke(&linie(a, &x.punkte, false), strich(stil::BLAU, 1.3));
    }
    for (g, p) in griffe(a, plan, z).into_iter().rev() {
        let gewaehlt = matches!(g, Griff::Ecke(r, i) if z.ecke == Some((r, i)));
        let (form, breite) = match g {
            Griff::Ecke(..) => (Path::circle(p, 5.5), 2.2),
            Griff::Kante(..) => (Path::circle(p, 3.5), 1.4),
            _ => (
                Path::rounded_rectangle(
                    Point::new(p.x - 4.5, p.y - 4.5),
                    Size::new(9.0, 9.0),
                    2.0.into(),
                ),
                2.0,
            ),
        };
        frame.fill(&form, if gewaehlt { stil::BLAU } else { stil::FLAECHE });
        frame.stroke(&form, strich(stil::BLAU, breite));
    }
}

fn entwurf(frame: &mut Frame, a: &Abbildung, z: &Zustand) {
    if z.werkzeug == Werkzeug::Aendern {
        return;
    }
    let zeiger = z.zeiger.filter(|_| !z.fertig);
    let punkte: Vec<Punkt> = z.entwurf.iter().copied().chain(zeiger).collect();
    let strasse = z.werkzeug == Werkzeug::Strasse;
    if strasse {
        let breiten: Vec<f64> = z
            .breiten
            .iter()
            .copied()
            .chain(zeiger.map(|_| z.breite))
            .collect();
        if punkte.len() > 1 {
            let weg = linie(a, &form::strassenumriss(&punkte, &breiten), true);
            frame.fill(&weg, Color { a: 0.8, ..STRASSE });
            frame.stroke(&weg, strich(stil::BLAU, 1.5));
        } else if let (Some(p), Some(b)) = (punkte.first(), breiten.first()) {
            // Vor dem ersten Klick zeigt ein Kreis die Breite
            let r = (b / 2.0 * a.massstab) as f32;
            frame.stroke(
                &Path::circle(a.zu_schirm(*p), r.max(2.0)),
                strich(stil::BLAU, 1.2),
            );
        }
        frame.stroke(&linie(a, &punkte, false), strich(stil::BLAU, 1.3));
    } else if punkte.len() > 1 {
        let zu = linie(a, &punkte, true);
        frame.fill(
            &zu,
            Color {
                a: if z.schliesst() { 0.24 } else { 0.13 },
                ..stil::BLAU
            },
        );
        if z.fertig || z.schliesst() {
            frame.stroke(&zu, strich(stil::BLAU, 2.2));
        } else {
            frame.stroke(&zu, gestrichelt(stil::BLAU, 1.2));
            frame.stroke(&linie(a, &z.entwurf, false), strich(stil::BLAU, 2.2));
        }
    }
    for (i, p) in z.entwurf.iter().enumerate() {
        // Der erste Punkt schließt die Form, bei der Straße der letzte
        let schliesst = !z.fertig
            && if strasse {
                i > 0 && i + 1 == z.entwurf.len()
            } else {
                i == 0 && z.entwurf.len() > 2
            };
        let haelt = schliesst && z.schliesst();
        let (radius, farbe) = match (haelt, schliesst) {
            (true, _) => (9.0, stil::BLAU),
            (_, true) => (7.0, stil::HELLBLAU),
            _ => (4.5, stil::FLAECHE),
        };
        let kreis = Path::circle(a.zu_schirm(*p), radius);
        frame.fill(&kreis, farbe);
        frame.stroke(&kreis, strich(stil::BLAU, 2.0));
    }
    if let Some(p) = zeiger {
        frame.fill(&Path::circle(a.zu_schirm(p), 3.0), stil::BLAU);
    }
}

/// Was gerade angefasst ist: Griff und Stelle, an der die Taste gedrückt wurde.
#[derive(Default)]
pub struct Halten {
    griff: Option<(Griff, Point)>,
    bewegt: bool,
}

impl Halten {
    pub fn haelt(&self) -> bool {
        self.griff.is_some()
    }
}

type Aktion = canvas::Action<Message>;

fn sende(n: Nachricht) -> Option<Aktion> {
    Some(canvas::Action::publish(n.into()).and_capture())
}

/// Ein Ereignis beim Bearbeiten. `None`: Die Karte selbst ist dran (Zoomen, Verschieben).
/// `gedrueckt`: Die Taste ist unten, ohne dass ein Griff gehalten wird.
pub fn ereignis(
    halten: &mut Halten,
    m: &mouse::Event,
    (a, plan, z): (&Abbildung, &PlanAnsicht, &Zustand),
    bounds: Rectangle,
    cursor: mouse::Cursor,
    gedrueckt: Option<bool>,
) -> Option<Option<Aktion>> {
    let radius = f64::from(FANG) / a.massstab;
    let innen = cursor.position_in(bounds);
    match m {
        mouse::Event::ButtonPressed(mouse::Button::Left) => {
            let p = innen?;
            let g = griff_bei(a, plan, z, p)?;
            *halten = Halten {
                griff: Some((g, p)),
                bewegt: false,
            };
            Some(Some(Aktion::capture()))
        }
        mouse::Event::ButtonReleased(mouse::Button::Left) => {
            if let Some((g, p)) = halten.griff.take() {
                return Some(if halten.bewegt {
                    sende(Nachricht::Losgelassen)
                } else {
                    sende(Nachricht::Klick {
                        stelle: a.zu_plan(p),
                        radius,
                        griff: Some(g),
                    })
                });
            }
            // nach dem Verschieben der Karte ist es kein Klick
            if gedrueckt != Some(false) {
                return None;
            }
            let p = innen?;
            Some(sende(Nachricht::Klick {
                stelle: a.zu_plan(p),
                radius,
                griff: None,
            }))
        }
        mouse::Event::CursorMoved { .. } => {
            if let Some((griff, von)) = halten.griff {
                // auch außerhalb der Karte weiterziehen, der Kern hält den Rand ein
                let Some(p) = cursor.position() else {
                    return Some(None);
                };
                let p = Point::new(p.x - bounds.x, p.y - bounds.y);
                if !halten.bewegt && p.distance(von) < 3.0 {
                    return Some(None);
                }
                halten.bewegt = true;
                return Some(sende(Nachricht::Ziehen {
                    griff,
                    von: a.zu_plan(von),
                    nach: a.zu_plan(p),
                    radius,
                }));
            }
            if gedrueckt.is_some() {
                return None;
            }
            if z.werkzeug == Werkzeug::Aendern || z.fertig {
                return Some(None);
            }
            let stelle = innen.map(|p| a.zu_plan(p));
            if stelle.is_none() && z.zeiger.is_none() {
                return Some(None);
            }
            Some(Some(canvas::Action::publish(
                Nachricht::Zeiger { stelle, radius }.into(),
            )))
        }
        mouse::Event::CursorLeft => Some(z.zeiger.is_some().then(|| {
            canvas::Action::publish(
                Nachricht::Zeiger {
                    stelle: None,
                    radius,
                }
                .into(),
            )
        })),
        _ => None,
    }
}

pub fn mauszeiger(
    halten: &Halten,
    (a, plan, z): (&Abbildung, &PlanAnsicht, &Zustand),
    p: Point,
) -> mouse::Interaction {
    if halten.haelt() {
        return mouse::Interaction::Grabbing;
    }
    if z.werkzeug != Werkzeug::Aendern {
        return mouse::Interaction::Crosshair;
    }
    match griff_bei(a, plan, z, p) {
        Some(Griff::Ganz) => mouse::Interaction::Move,
        Some(_) => mouse::Interaction::Pointer,
        None if z.treffer(plan, a.zu_plan(p)).is_some() => mouse::Interaction::Pointer,
        None => mouse::Interaction::Grab,
    }
}
