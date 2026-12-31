//! Formen auf der Karte rechnen: Ecken ziehen, Grenzen teilen, einrasten, Straßen mit
//! wechselnder Breite. Die App benutzt dieselben Funktionen für die Vorschau beim Ziehen.

use super::geometrie;

pub type Punkt = [f64; 2];

/// Was mit einer Ecke geschieht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Eckenzug {
    Verschieben {
        ecke: usize,
        nach: Punkt,
    },
    /// Neue Ecke auf der Kante, die bei `kante` beginnt.
    Einfuegen {
        kante: usize,
        punkt: Punkt,
    },
    Loeschen {
        ecke: usize,
    },
}

pub fn abstand(a: Punkt, b: Punkt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Der nächste Punkt auf der Strecke von `a` nach `b`.
pub fn auf_strecke(p: Punkt, a: Punkt, b: Punkt) -> Punkt {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    if l <= f64::EPSILON {
        return a;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0);
    [a[0] + t * dx, a[1] + t * dy]
}

fn dieselbe(a: Punkt, b: Punkt) -> bool {
    abstand(a, b) < 1e-6
}

fn kanten(ring: &[Punkt]) -> impl Iterator<Item = (Punkt, Punkt)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

fn zug_anwenden(ring: &mut Vec<Punkt>, zug: Eckenzug) -> bool {
    match zug {
        Eckenzug::Verschieben { ecke, nach } => match ring.get_mut(ecke) {
            Some(p) => *p = nach,
            None => return false,
        },
        Eckenzug::Einfuegen { kante, punkt } => {
            if kante >= ring.len() {
                return false;
            }
            ring.insert(kante + 1, punkt);
        }
        Eckenzug::Loeschen { ecke } => {
            if ecke >= ring.len() || ring.len() <= 3 {
                return false;
            }
            ring.remove(ecke);
        }
    }
    true
}

/// Ändert eine Ecke im Grundstück `id` und ebenso in allen, die sich diese Ecke oder Kante mit
/// ihm teilen. Gibt die geänderten Grundstücke zurück, `id` zuerst; leer, wenn der Zug nicht geht.
pub fn ecke_ziehen(ringe: &mut [(i64, Vec<Punkt>)], id: i64, zug: Eckenzug) -> Vec<i64> {
    let Some(eigen) = ringe.iter().position(|r| r.0 == id) else {
        return Vec::new();
    };
    let vorher = ringe[eigen].1.clone();
    if !zug_anwenden(&mut ringe[eigen].1, zug) {
        return Vec::new();
    }
    let n = vorher.len();
    let mut geaendert = vec![id];
    for (andere, ring) in ringe.iter_mut().filter(|r| r.0 != id) {
        let finden = |p: Punkt| ring.iter().position(|q| dieselbe(*q, p));
        let ebenso = match zug {
            Eckenzug::Verschieben { ecke, nach } => {
                finden(vorher[ecke]).map(|ecke| Eckenzug::Verschieben { ecke, nach })
            }
            Eckenzug::Einfuegen { kante, punkt } => {
                let (a, b) = (vorher[kante], vorher[(kante + 1) % n]);
                kanten(ring)
                    .position(|(c, d)| {
                        (dieselbe(a, c) && dieselbe(b, d)) || (dieselbe(a, d) && dieselbe(b, c))
                    })
                    .map(|kante| Eckenzug::Einfuegen { kante, punkt })
            }
            Eckenzug::Loeschen { ecke } => {
                let (a, b) = (vorher[(ecke + n - 1) % n], vorher[(ecke + 1) % n]);
                finden(vorher[ecke])
                    .filter(|i| {
                        let m = ring.len();
                        let (c, d) = (ring[(i + m - 1) % m], ring[(i + 1) % m]);
                        (dieselbe(a, c) && dieselbe(b, d)) || (dieselbe(a, d) && dieselbe(b, c))
                    })
                    .map(|ecke| Eckenzug::Loeschen { ecke })
            }
        };
        if ebenso.is_some_and(|z| zug_anwenden(ring, z)) {
            geaendert.push(*andere);
        }
    }
    geaendert
}

/// Setzt Ecken des einen Rings, die auf einer Kante des anderen liegen, auch dort ein. So teilen
/// sich Nachbarn ihre Grenze, und eine Ecke wandert später bei beiden mit. Die Form bleibt.
pub fn verzahnen(ring: &mut Vec<Punkt>, andere: &[Punkt]) -> bool {
    let mut geaendert = false;
    for &p in andere {
        if ring.iter().any(|q| dieselbe(*q, p)) {
            continue;
        }
        let kante = kanten(ring).position(|(a, b)| dieselbe(auf_strecke(p, a, b), p));
        if let Some(i) = kante {
            ring.insert(i + 1, p);
            geaendert = true;
        }
    }
    geaendert
}

/// Kreuzen sich zwei Kanten des Rings?
pub fn kreuzt_sich(ring: &[Punkt]) -> bool {
    let k: Vec<_> = kanten(ring).collect();
    let seite = |a: Punkt, b: Punkt, p: Punkt| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    for (i, &(a, b)) in k.iter().enumerate() {
        for (j, &(c, d)) in k.iter().enumerate().skip(i + 1) {
            // Nachbarn berühren sich immer in ihrer gemeinsamen Ecke
            if j == i + 1 || (i == 0 && j == k.len() - 1) {
                continue;
            }
            if seite(a, b, c) * seite(a, b, d) < 0.0 && seite(c, d, a) * seite(c, d, b) < 0.0 {
                return true;
            }
        }
    }
    false
}

/// Fläche des Rings, ohne Vorzeichen.
pub fn inhalt(ring: &[Punkt]) -> f64 {
    kanten(ring)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f64>()
        .abs()
        / 2.0
}

/// Eine Stelle in der Form, für ihre Beschriftung: die Mitte, bei verwinkelten Formen die Mitte
/// des breitesten Stücks auf halber Höhe.
pub fn innenpunkt(ringe: &[Vec<Punkt>]) -> Punkt {
    let [x0, y0, x1, y1] = geometrie::umriss(ringe);
    let mitte = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
    if geometrie::enthaelt(ringe, mitte[0], mitte[1]) {
        return mitte;
    }
    let mut beste = (0.0, mitte);
    for anteil in [0.5, 0.35, 0.65, 0.2, 0.8] {
        let y = y0 + (y1 - y0) * anteil;
        let mut xs: Vec<f64> = ringe
            .iter()
            .flat_map(|r| kanten(r))
            .filter(|(a, b)| (a[1] > y) != (b[1] > y))
            .map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
            .collect();
        xs.sort_by(f64::total_cmp);
        for paar in xs.as_chunks::<2>().0 {
            let breite = paar[1] - paar[0];
            if breite > beste.0 {
                beste = (breite, [(paar[0] + paar[1]) / 2.0, y]);
            }
        }
    }
    beste.1
}

/// Weniger Ecken bei fast gleicher Form (Douglas-Peucker), für angenäherte Kurven.
pub fn vereinfachen(ring: &[Punkt], toleranz: f64) -> Vec<Punkt> {
    fn linie(p: &[Punkt], t: f64, aus: &mut Vec<Punkt>) {
        let (Some(&a), Some(&b)) = (p.first(), p.last()) else {
            return;
        };
        let weit = p
            .iter()
            .enumerate()
            .map(|(i, q)| (i, abstand(*q, auf_strecke(*q, a, b))))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        match weit {
            Some((i, d)) if d > t && i > 0 && i < p.len() - 1 => {
                linie(&p[..=i], t, aus);
                linie(&p[i..], t, aus);
            }
            _ => aus.push(a),
        }
    }
    let mut r: Vec<Punkt> = Vec::with_capacity(ring.len());
    for &p in ring {
        if r.last().is_none_or(|q| !dieselbe(*q, p)) {
            r.push(p);
        }
    }
    if r.len() > 1 && dieselbe(r[0], r[r.len() - 1]) {
        r.pop();
    }
    if r.len() < 4 {
        return r;
    }
    // Der Ring wird an der Ecke geteilt, die der ersten am fernsten liegt
    let fern = (0..r.len())
        .max_by(|a, b| abstand(r[0], r[*a]).total_cmp(&abstand(r[0], r[*b])))
        .unwrap_or(0);
    let mut aus = Vec::new();
    linie(&r[..=fern], toleranz, &mut aus);
    let mut rest = r[fern..].to_vec();
    rest.push(r[0]);
    linie(&rest, toleranz, &mut aus);
    if aus.len() < 3 { r } else { aus }
}

/// Umriss einer Straße: links an der Mittellinie entlang hin, rechts zurück. An jedem Punkt gilt
/// seine Breite, dazwischen läuft sie gleichmäßig über.
pub fn strassenumriss(punkte: &[Punkt], breiten: &[f64]) -> Vec<Punkt> {
    let raender: Vec<[Punkt; 2]> = (0..punkte.len())
        .map(|i| {
            let q = quer(punkte, i);
            let b = breiten.get(i).copied().unwrap_or_default() / 2.0;
            let [x, y] = punkte[i];
            [[x + q[0] * b, y + q[1] * b], [x - q[0] * b, y - q[1] * b]]
        })
        .collect();
    raender
        .iter()
        .map(|r| r[0])
        .chain(raender.iter().rev().map(|r| r[1]))
        .collect()
}

/// Richtung quer zur Linie am Punkt `i`; in Kurven länger als 1, damit die Straße dort nicht
/// schmaler wird.
pub fn quer(punkte: &[Punkt], i: usize) -> Punkt {
    let normale = |a: Punkt, b: Punkt| {
        let l = abstand(a, b);
        (l > 1e-9).then(|| [-(b[1] - a[1]) / l, (b[0] - a[0]) / l])
    };
    let vor = i.checked_sub(1).and_then(|j| normale(punkte[j], punkte[i]));
    let nach = punkte.get(i + 1).and_then(|p| normale(punkte[i], *p));
    match (vor, nach) {
        (Some(a), Some(b)) => {
            let s = [a[0] + b[0], a[1] + b[1]];
            let l = s[0].hypot(s[1]);
            if l < 1e-6 {
                return a;
            }
            // l / 2 ist der Kosinus des halben Knicks; spitze Kehren sind begrenzt
            let f = (2.0 / l).min(2.0) / l;
            [s[0] * f, s[1] * f]
        }
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => [0.0, 1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quadrat(x: f64) -> Vec<Punkt> {
        vec![[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]]
    }

    #[test]
    fn geteilte_ecke_wandert_mit() {
        let mut r = vec![(1, quadrat(0.0)), (2, quadrat(10.0)), (3, quadrat(50.0))];
        let zug = Eckenzug::Verschieben {
            ecke: 1,
            nach: [12.0, -3.0],
        };
        assert_eq!(ecke_ziehen(&mut r, 1, zug), [1, 2]);
        assert_eq!(r[0].1[1], [12.0, -3.0]);
        assert_eq!(r[1].1[0], [12.0, -3.0]);
        assert_eq!(r[2].1, quadrat(50.0));
    }

    #[test]
    fn neue_ecke_auf_gemeinsamer_grenze_und_wieder_weg() {
        let mut r = vec![(1, quadrat(0.0)), (2, quadrat(10.0))];
        let ein = Eckenzug::Einfuegen {
            kante: 1,
            punkt: [11.0, 5.0],
        };
        assert_eq!(ecke_ziehen(&mut r, 1, ein), [1, 2]);
        assert_eq!((r[0].1.len(), r[1].1.len()), (5, 5));
        assert!(!kreuzt_sich(&r[1].1), "{:?}", r[1].1);
        assert_eq!(
            ecke_ziehen(&mut r, 1, Eckenzug::Loeschen { ecke: 2 }),
            [1, 2]
        );
        assert_eq!(r, [(1, quadrat(0.0)), (2, quadrat(10.0))]);
    }

    #[test]
    fn unmoegliche_zuege_aendern_nichts() {
        let mut r = vec![(1, vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])];
        let vorher = r.clone();
        for zug in [
            Eckenzug::Loeschen { ecke: 0 },
            Eckenzug::Verschieben {
                ecke: 9,
                nach: [0.0, 0.0],
            },
            Eckenzug::Einfuegen {
                kante: 3,
                punkt: [0.0, 0.0],
            },
        ] {
            assert!(ecke_ziehen(&mut r, 1, zug).is_empty());
        }
        assert!(ecke_ziehen(&mut r, 2, Eckenzug::Loeschen { ecke: 0 }).is_empty());
        assert_eq!(r, vorher);
    }

    #[test]
    fn nachbarn_verzahnen() {
        let mut lang = vec![[0.0, 0.0], [30.0, 0.0], [30.0, -5.0], [0.0, -5.0]];
        assert!(verzahnen(&mut lang, &quadrat(10.0)));
        assert_eq!(
            lang[..4],
            [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0], [30.0, 0.0]]
        );
        assert!(!verzahnen(&mut lang, &quadrat(10.0)), "schon geschehen");
    }

    #[test]
    fn kreuzung_erkannt() {
        assert!(!kreuzt_sich(&quadrat(0.0)));
        assert!(kreuzt_sich(&[
            [0.0, 0.0],
            [10.0, 10.0],
            [10.0, 0.0],
            [0.0, 10.0]
        ]));
    }

    #[test]
    fn beschriftung_liegt_in_verwinkelter_form() {
        let l = vec![vec![
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 10.0],
            [10.0, 10.0],
            [10.0, 100.0],
            [0.0, 100.0],
        ]];
        let [x, y] = innenpunkt(&l);
        assert!(geometrie::enthaelt(&l, x, y), "{x} {y}");
        assert_eq!(innenpunkt(&[quadrat(0.0)]), [5.0, 5.0]);
    }

    #[test]
    fn kurven_bekommen_weniger_ecken() {
        let kreis: Vec<Punkt> = (0..64)
            .map(|i| {
                let w = f64::from(i) * std::f64::consts::TAU / 64.0;
                [100.0 * w.cos(), 100.0 * w.sin()]
            })
            .collect();
        let v = vereinfachen(&kreis, 2.0);
        assert!((8..=24).contains(&v.len()), "{}", v.len());
        assert_eq!(vereinfachen(&quadrat(0.0), 0.5), quadrat(0.0));
    }

    #[test]
    fn strasse_mit_verschiedenen_breiten() {
        let r = strassenumriss(&[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]], &[2.0, 6.0, 4.0]);
        assert_eq!(
            r,
            [
                [0.0, 1.0],
                [10.0, 3.0],
                [20.0, 2.0],
                [20.0, -2.0],
                [10.0, -3.0],
                [0.0, -1.0]
            ]
        );
        // im rechten Winkel bleibt sie gleich breit
        let [x, y] = quer(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 1);
        assert!((x + 1.0).abs() < 1e-9 && (y - 1.0).abs() < 1e-9, "{x} {y}");
    }
}
