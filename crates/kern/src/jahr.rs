//! Ein Jahr im ganzen Dorf: wem welches Haus gehörte und was es wert war, soweit die Quellen es
//! hergeben. Jede Angabe sagt, wie sicher sie dieses Jahr meint.

use crate::folge::stufen;
use crate::gebaeude::{Schaetzung, wertgeschichte};
use crate::{Besitzer, HausAnsicht, Projekt, Result};

/// Warum jemand in diesem Jahr Besitzer war.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImJahr {
    /// Nur der Zeitraum der Quelle umfasst das Jahr; er kann auch vorher oder nachher gelebt haben.
    Zeitraum,
    /// Erschlossen: vorher eingetreten, der Nächste kam erst danach.
    BisZumNaechsten,
    /// Das Jahr liegt zwischen Eintritt und Austritt oder zwischen zwei Nennungen.
    Dazwischen,
    /// In diesem Jahr genannt, eingetreten oder ausgetreten.
    Genannt,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BesitzerImJahr {
    pub besitzer: Besitzer,
    pub wie: ImJahr,
}

/// Die letzte Schätzung eines Gebäudes bis zu diesem Jahr.
#[derive(Debug, Clone, PartialEq)]
pub struct WertImJahr {
    pub gebaeude: String,
    pub quelle: String,
    pub schaetzung: Schaetzung,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HausImJahr {
    pub nr: String,
    pub besitzer: Vec<BesitzerImJahr>,
    pub werte: Vec<WertImJahr>,
}

fn umfasst(z: Option<(i32, i32)>, jahr: i32) -> bool {
    z.is_some_and(|(von, bis)| (von..=bis).contains(&jahr))
}

/// Wie gut ein Eintrag das Jahr trifft; `danach`: frühestes Jahr der nächsten Stufe.
fn einordnen(b: &Besitzer, jahr: i32, danach: Option<i32>) -> Option<ImJahr> {
    let genannt = b
        .belege
        .iter()
        .any(|x| x.jahr == Some(jahr) && (x.pruefstand.zaehlt() || !b.gesichert));
    let anfang = [b.ab, b.genannt.map(|g| g.0)].into_iter().flatten().min();
    let ende = [b.bis, b.genannt.map(|g| g.1)].into_iter().flatten().max();
    let begonnen = anfang.is_some_and(|a| a < jahr);
    if genannt {
        Some(ImJahr::Genannt)
    } else if begonnen && ende.is_some_and(|e| jahr < e) {
        Some(ImJahr::Dazwischen)
    } else if begonnen && b.bis.is_none() && danach.is_some_and(|d| jahr < d) {
        Some(ImJahr::BisZumNaechsten)
    } else {
        // Steht ein Jahr bei ihm, das dagegen spricht, hilft der Zeitraum der Quelle nicht
        let dagegen = b.ab.is_some_and(|a| a > jahr) || b.bis.is_some_and(|b| b < jahr);
        (!dagegen && umfasst(b.zeitraum_quellen, jahr)).then_some(ImJahr::Zeitraum)
    }
}

fn besitzer(h: &HausAnsicht, jahr: i32) -> Vec<BesitzerImJahr> {
    let folge = h.besitzerfolge();
    let stufen = stufen(&folge);
    let erstes = |s: &[Besitzer]| {
        s.iter()
            .filter_map(|b| b.ab.or(b.genannt.map(|g| g.0)))
            .min()
    };
    let mut aus = Vec::new();
    for (i, s) in stufen.iter().enumerate() {
        let danach = stufen.get(i + 1).and_then(|n| erstes(n));
        // Gemeinsame Besitzer stehen und fallen zusammen
        let wie = s.iter().filter_map(|b| einordnen(b, jahr, danach)).max();
        if let Some(wie) = wie {
            aus.extend(s.iter().map(|b| BesitzerImJahr {
                besitzer: b.clone(),
                wie,
            }));
        }
    }
    // Ist jemand belegt, sagen bloße Zeiträume nichts mehr
    if aus.iter().any(|b| b.wie > ImJahr::Zeitraum) {
        aus.retain(|b| b.wie > ImJahr::Zeitraum);
    }
    aus
}

fn werte(h: &HausAnsicht, jahr: i32) -> Vec<WertImJahr> {
    let w = wertgeschichte(h);
    w.zeilen
        .iter()
        .filter_map(|z| {
            let alle = || {
                w.quellen
                    .iter()
                    .zip(&z.werte)
                    .flat_map(|(q, l)| l.iter().map(move |s| (q, s)))
            };
            let (q, s) = alle()
                .filter(|(_, s)| s.jahr.is_some_and(|j| j <= jahr))
                .max_by_key(|(_, s)| (s.pruefstand.zaehlt(), s.jahr))
                .or_else(|| {
                    alle().rfind(|(q, s)| s.jahr.is_none() && umfasst(q.von.zip(q.bis), jahr))
                })?;
            Some(WertImJahr {
                gebaeude: z.gebaeude.clone(),
                quelle: q.name.clone(),
                schaetzung: s.clone(),
            })
        })
        .collect()
}

impl Projekt {
    /// Alle Häuser einer Zählung, zu denen es für dieses Jahr etwas gibt.
    pub fn jahr_uebersicht(&self, zaehlung: i64, jahr: i32) -> Result<Vec<HausImJahr>> {
        let mut aus = Vec::new();
        for k in self.haeuser_kurz_in(zaehlung)? {
            let Some(h) = self.haus_ansicht_in(zaehlung, &k.nr)? else {
                continue;
            };
            let (besitzer, werte) = (besitzer(&h, jahr), werte(&h, jahr));
            if !besitzer.is_empty() || !werte.is_empty() {
                aus.push(HausImJahr {
                    nr: k.nr,
                    besitzer,
                    werte,
                });
            }
        }
        Ok(aus)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ErfassteNennung, ErfasstesGebaeude, Erfassung};

    #[test]
    fn besitzer_und_werte_eines_jahres() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
        let z = p.zaehlungen().unwrap()[0].id;
        let quelle = p
            .transaktion(|s| {
                s.quelle_anlegen(&crate::NeueQuelle {
                    titel: "Kataster".into(),
                    von: Some(1800),
                    bis: Some(1850),
                    ..Default::default()
                })
            })
            .unwrap()
            .0;
        let n = |rolle: &str, vorname: &str, jahr| ErfassteNennung {
            rolle: rolle.into(),
            vorname: vorname.into(),
            nachname: "Rein".into(),
            jahr,
            ..Default::default()
        };
        let g = |wert: &str, datum: &str| ErfasstesGebaeude {
            art: "Wohnhaus".into(),
            wert: wert.into(),
            datum: datum.into(),
            ..Default::default()
        };
        let mut neu = |haus: &str, nennungen, gebaeude| {
            p.fundstelle_speichern(
                None,
                &Erfassung {
                    quelle,
                    angabe: format!("Nr. {haus}"),
                    haus: haus.into(),
                    originaltext: "x".into(),
                    nennungen,
                    gebaeude,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        neu(
            "1",
            vec![
                n("Eintritt", "Adam", Some(1810)),
                n("Eintritt", "Bernd", Some(1830)),
            ],
            vec![g("100 fl.", "1817")],
        );
        neu("2", vec![n("Besitzer", "Carl", None)], vec![]);

        let wer = |p: &Projekt, jahr| -> Vec<(String, String, ImJahr)> {
            p.jahr_uebersicht(z, jahr)
                .unwrap()
                .iter()
                .flat_map(|h| {
                    h.besitzer
                        .iter()
                        .map(|b| (h.nr.clone(), b.besitzer.name.clone(), b.wie))
                })
                .collect()
        };
        let e = |nr: &str, name: &str, wie| (nr.to_owned(), name.to_owned(), wie);
        assert_eq!(
            wer(&p, 1820),
            [
                e("1", "Adam Rein", ImJahr::BisZumNaechsten),
                e("2", "Carl Rein", ImJahr::Zeitraum)
            ]
        );
        assert_eq!(
            wer(&p, 1830)[0],
            e("1", "Bernd Rein", ImJahr::Genannt),
            "in diesem Jahr eingetreten"
        );
        assert!(wer(&p, 1900).is_empty());
        let wert = |jahr| {
            p.jahr_uebersicht(z, jahr).unwrap()[0]
                .werte
                .first()
                .and_then(|w| w.schaetzung.wert)
        };
        assert_eq!(wert(1816), None, "noch nicht geschätzt");
        assert_eq!(wert(1840), Some(100));
    }
}
