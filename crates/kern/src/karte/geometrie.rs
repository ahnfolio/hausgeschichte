//! Geometrie der Pläne: Transformationen, Pfade in Plankoordinaten, Punkt in Fläche.

use std::fmt::Write;

/// Affine Abbildung wie in SVG: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affin {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affin {
    pub const EINS: Affin = Affin {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn verschiebung(dx: f64, dy: f64) -> Affin {
        Affin {
            e: dx,
            f: dy,
            ..Affin::EINS
        }
    }

    /// Liest ein SVG-`transform` (translate, scale, rotate, skewX/Y, matrix, auch mehrere).
    pub fn aus_text(text: &str) -> Option<Affin> {
        let t: svgtypes::Transform = text.parse().ok()?;
        Some(Affin {
            a: t.a,
            b: t.b,
            c: t.c,
            d: t.d,
            e: t.e,
            f: t.f,
        })
    }

    /// Erst `innen`, dann `self` (so verketten sich Gruppen von außen nach innen).
    pub fn mal(self, innen: Affin) -> Affin {
        Affin {
            a: self.a * innen.a + self.c * innen.b,
            b: self.b * innen.a + self.d * innen.b,
            c: self.a * innen.c + self.c * innen.d,
            d: self.b * innen.c + self.d * innen.d,
            e: self.a * innen.e + self.c * innen.f + self.e,
            f: self.b * innen.e + self.d * innen.f + self.f,
        }
    }

    pub fn punkt(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// Mittlerer Maßstab (für Schriftgrößen).
    pub fn massstab(self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// Drehung in Grad (im Uhrzeigersinn, weil y nach unten zeigt).
    pub fn winkel(self) -> f64 {
        self.b.atan2(self.a).to_degrees()
    }
}

/// Ein Stück eines Pfads in absoluten Koordinaten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stueck {
    Nach(f64, f64),
    Linie(f64, f64),
    Kurve(f64, f64, f64, f64, f64, f64),
    Quad(f64, f64, f64, f64),
    Schliessen,
}

/// Liest SVG-Pfaddaten und bildet sie mit `m` ab. Bei einem Fehler gilt wie in SVG alles bis
/// dahin.
pub fn pfad_lesen(d: &str, m: Affin) -> Vec<Stueck> {
    use svgtypes::SimplePathSegment as S;
    let mut aus = Vec::new();
    for stueck in svgtypes::SimplifyingPathParser::from(d) {
        let Ok(stueck) = stueck else { break };
        aus.push(match stueck {
            S::MoveTo { x, y } => {
                let (x, y) = m.punkt(x, y);
                Stueck::Nach(x, y)
            }
            S::LineTo { x, y } => {
                let (x, y) = m.punkt(x, y);
                Stueck::Linie(x, y)
            }
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let (x1, y1) = m.punkt(x1, y1);
                let (x2, y2) = m.punkt(x2, y2);
                let (x, y) = m.punkt(x, y);
                Stueck::Kurve(x1, y1, x2, y2, x, y)
            }
            S::Quadratic { x1, y1, x, y } => {
                let (x1, y1) = m.punkt(x1, y1);
                let (x, y) = m.punkt(x, y);
                Stueck::Quad(x1, y1, x, y)
            }
            S::ClosePath => Stueck::Schliessen,
        });
    }
    aus
}

/// Vieleck als Pfad (geschlossen).
pub fn vieleck(punkte: &[(f64, f64)], m: Affin) -> Vec<Stueck> {
    let mut aus = Vec::new();
    for (i, &(x, y)) in punkte.iter().enumerate() {
        let (x, y) = m.punkt(x, y);
        aus.push(if i == 0 {
            Stueck::Nach(x, y)
        } else {
            Stueck::Linie(x, y)
        });
    }
    if !aus.is_empty() {
        aus.push(Stueck::Schliessen);
    }
    aus
}

/// Ellipse aus vier Bézierkurven.
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, m: Affin) -> Vec<Stueck> {
    const K: f64 = 0.552_284_75;
    let p = |x: f64, y: f64| m.punkt(cx + x, cy + y);
    let mut aus = Vec::new();
    let (x, y) = p(rx, 0.0);
    aus.push(Stueck::Nach(x, y));
    let viertel = [
        ((rx, K * ry), (K * rx, ry), (0.0, ry)),
        ((-K * rx, ry), (-rx, K * ry), (-rx, 0.0)),
        ((-rx, -K * ry), (-K * rx, -ry), (0.0, -ry)),
        ((K * rx, -ry), (rx, -K * ry), (rx, 0.0)),
    ];
    for (a, b, c) in viertel {
        let (x1, y1) = p(a.0, a.1);
        let (x2, y2) = p(b.0, b.1);
        let (x, y) = p(c.0, c.1);
        aus.push(Stueck::Kurve(x1, y1, x2, y2, x, y));
    }
    aus.push(Stueck::Schliessen);
    aus
}

fn zahl(aus: &mut String, z: f64) {
    // zwei Nachkommastellen reichen für Pläne in Pixeln oder Metern
    let z = (z * 100.0).round() / 100.0;
    let z = if z == 0.0 { 0.0 } else { z };
    let _ = write!(aus, "{z}");
}

/// Pfad als SVG-Pfaddaten in absoluten Koordinaten.
pub fn pfad_text(stuecke: &[Stueck]) -> String {
    let mut aus = String::new();
    let punkte = |aus: &mut String, buchstabe: char, werte: &[f64]| {
        if !aus.is_empty() {
            aus.push(' ');
        }
        aus.push(buchstabe);
        for &w in werte {
            aus.push(' ');
            zahl(aus, w);
        }
    };
    for s in stuecke {
        match *s {
            Stueck::Nach(x, y) => punkte(&mut aus, 'M', &[x, y]),
            Stueck::Linie(x, y) => punkte(&mut aus, 'L', &[x, y]),
            Stueck::Kurve(x1, y1, x2, y2, x, y) => {
                punkte(&mut aus, 'C', &[x1, y1, x2, y2, x, y]);
            }
            Stueck::Quad(x1, y1, x, y) => punkte(&mut aus, 'Q', &[x1, y1, x, y]),
            Stueck::Schliessen => punkte(&mut aus, 'Z', &[]),
        }
    }
    aus
}

/// So viele Teilstrecken ersetzen eine Kurve beim Punkt-in-Fläche-Test und beim Zeichnen.
const KURVENSCHRITTE: usize = 8;

/// Zerlegt den Pfad in geschlossene Ringe (Vielecke); Kurven werden angenähert.
pub fn ringe(stuecke: &[Stueck]) -> Vec<Vec<[f64; 2]>> {
    let mut aus: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut ring: Vec<[f64; 2]> = Vec::new();
    let mut start = [0.0, 0.0];
    let mut jetzt = [0.0, 0.0];
    let mut fertig = |ring: &mut Vec<[f64; 2]>| {
        if ring.len() >= 3 {
            aus.push(std::mem::take(ring));
        } else {
            ring.clear();
        }
    };
    for s in stuecke {
        match *s {
            Stueck::Nach(x, y) => {
                fertig(&mut ring);
                start = [x, y];
                jetzt = start;
                ring.push(jetzt);
            }
            Stueck::Linie(x, y) => {
                jetzt = [x, y];
                ring.push(jetzt);
            }
            Stueck::Kurve(x1, y1, x2, y2, x, y) => {
                let [x0, y0] = jetzt;
                for i in 1..=KURVENSCHRITTE {
                    let t = i as f64 / KURVENSCHRITTE as f64;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    ring.push([
                        a * x0 + b * x1 + c * x2 + d * x,
                        a * y0 + b * y1 + c * y2 + d * y,
                    ]);
                }
                jetzt = [x, y];
            }
            Stueck::Quad(x1, y1, x, y) => {
                let [x0, y0] = jetzt;
                for i in 1..=KURVENSCHRITTE {
                    let t = i as f64 / KURVENSCHRITTE as f64;
                    let u = 1.0 - t;
                    let (a, b, c) = (u * u, 2.0 * u * t, t * t);
                    ring.push([a * x0 + b * x1 + c * x, a * y0 + b * y1 + c * y]);
                }
                jetzt = [x, y];
            }
            Stueck::Schliessen => {
                fertig(&mut ring);
                jetzt = start;
            }
        }
    }
    fertig(&mut ring);
    aus
}

/// Umgebendes Rechteck: [min x, min y, max x, max y].
pub fn umriss(ringe: &[Vec<[f64; 2]>]) -> [f64; 4] {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in ringe.iter().flatten() {
        r[0] = r[0].min(p[0]);
        r[1] = r[1].min(p[1]);
        r[2] = r[2].max(p[0]);
        r[3] = r[3].max(p[1]);
    }
    r
}

/// Liegt der Punkt in der Fläche? Gerade-ungerade-Regel, Löcher zählen also nicht.
pub fn enthaelt(ringe: &[Vec<[f64; 2]>], x: f64, y: f64) -> bool {
    let mut drin = false;
    for ring in ringe {
        let n = ring.len();
        for i in 0..n {
            let [x1, y1] = ring[i];
            let [x2, y2] = ring[(i + 1) % n];
            if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
                drin = !drin;
            }
        }
    }
    drin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nahe(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn transformationen_verketten() {
        let m = Affin::aus_text("translate(10,20) rotate(90)").unwrap();
        assert!(
            nahe(m.punkt(1.0, 0.0), (10.0, 21.0)),
            "{:?}",
            m.punkt(1.0, 0.0)
        );
        let aussen = Affin::aus_text("translate(100,0)").unwrap();
        let innen = Affin::aus_text("scale(2)").unwrap();
        assert!(nahe(aussen.mal(innen).punkt(1.0, 1.0), (102.0, 2.0)));
        let m = Affin::aus_text("matrix(1,0,0,1,10,50)").unwrap();
        assert!(nahe(m.punkt(0.0, 0.0), (10.0, 50.0)));
        assert!((Affin::aus_text("rotate(20)").unwrap().winkel() - 20.0).abs() < 1e-9);
        assert!((Affin::aus_text("scale(3)").unwrap().massstab() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn pfad_relativ_und_mit_transform() {
        let m = Affin::aus_text("translate(100,0)").unwrap();
        let p = pfad_lesen("m 0,0 40,0 0,40 -40,0 z", m);
        assert_eq!(pfad_text(&p), "M 100 0 L 140 0 L 140 40 L 100 40 Z");
        let r = ringe(&p);
        assert!(enthaelt(&r, 120.0, 20.0));
        assert!(!enthaelt(&r, 20.0, 20.0));
        assert_eq!(umriss(&r), [100.0, 0.0, 140.0, 40.0]);
    }

    #[test]
    fn loch_zaehlt_nicht() {
        let p = pfad_lesen("M0 0 H10 V10 H0 Z M3 3 H7 V7 H3 Z", Affin::EINS);
        let r = ringe(&p);
        assert_eq!(r.len(), 2);
        assert!(enthaelt(&r, 1.0, 1.0));
        assert!(!enthaelt(&r, 5.0, 5.0));
    }

    #[test]
    fn kurven_und_ellipse() {
        let p = pfad_lesen("M 0 0 C 0 10 10 10 10 0 Z", Affin::EINS);
        let r = ringe(&p);
        assert!(enthaelt(&r, 5.0, 5.0));
        assert!(!enthaelt(&r, 5.0, 9.0), "die Kurve reicht nur bis 7,5");
        let e = ringe(&ellipse(50.0, 50.0, 10.0, 5.0, Affin::EINS));
        assert!(enthaelt(&e, 58.0, 50.0));
        assert!(!enthaelt(&e, 50.0, 56.0));
    }
}
