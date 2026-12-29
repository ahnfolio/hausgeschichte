//! Gebäude einer Fundstelle: Art, Versicherungswert, Neuschätzung, und die Wertgeschichte
//! eines Hauses über die Quellen.
//!
//! Eine Zeile in `buildings` ist eine Schätzung eines Gebäudes. Eine Neuschätzung („100 80“
//! im Brandkataster) steht als zweite Zeile mit derselben Bezeichnung direkt dahinter; das
//! Datum gehört zur neuen Schätzung. Eine Bemerkung wie die Nebennummer steht in Klammern
//! hinter der Art: „Scheuer (Nr. 306)“.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::params;

use crate::ansicht::HausAnsicht;
use crate::datum::iso_aus;
use crate::schreiben::{FundstelleId, HausId, NeuesGebaeude, Schreiber};
use crate::{Fehler, Projekt, Result};

static TAUSENDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,3}([. ']\d{3})+$").unwrap());
static DEZIMAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)[,.]\d{1,2}$").unwrap());
static BRUCH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+)(?:\s+\d+/\d+|\s*[½¼¾⅓⅔⅛])$").unwrap());
static KREUZER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d+|\d{1,3}(?:[. ']\d{3})+)\s*(?:fl\.?|f\.)\s*\d+\s*(?:kr\.?|xr\.?)$").unwrap()
});
static WAEHRUNG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:fl\.?|f\.|gulden)\s*|\s*(?:fl\.?|f\.|gulden|rthl\.?)$").unwrap()
});
static ANZAHL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:1|ein|eine)\s+").unwrap());

/// Liest einen Versicherungswert in Gulden: „400“, „100 fl.“, „1.200“, „37 1/2“ (ganze Gulden),
/// „12 fl. 30 kr.“. Alles andere („ges. 1600“, „100/80“, „20 erhält 70“) ist unklar: `None`.
pub fn wert_lesen(text: &str) -> Option<i64> {
    let t = text.trim();
    if let Some(c) = KREUZER.captures(t) {
        return c[1].replace(['.', ' ', '\''], "").parse().ok();
    }
    let t = WAEHRUNG.replace_all(t, "");
    let t = t.trim();
    if t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse().ok();
    }
    if TAUSENDER.is_match(t) {
        return t
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok();
    }
    if let Some(c) = DEZIMAL.captures(t).or_else(|| BRUCH.captures(t)) {
        return c[1].parse().ok();
    }
    None
}

/// Bezeichnung aus Art und Bemerkung: „Scheuer“ + „Nr. 306“ → „Scheuer (Nr. 306)“.
pub fn bezeichnung(art: &str, bemerkung: &str) -> String {
    let (art, bemerkung) = (art.trim(), bemerkung.trim());
    if bemerkung.is_empty() {
        art.to_string()
    } else {
        format!("{art} ({bemerkung})")
    }
}

/// Teilt eine Bezeichnung in Art und Bemerkung (die Klammer am Ende).
pub fn art_und_bemerkung(bezeichnung: &str) -> (String, String) {
    let b = bezeichnung.trim();
    if let Some(innen) = b.strip_suffix(')')
        && let Some(i) = innen.rfind(" (")
        && i > 0
    {
        return (innen[..i].trim().to_string(), innen[i + 2..].to_string());
    }
    (b.to_string(), String::new())
}

/// Art ohne Anzahl am Anfang („1 Haus“, „Ein Haus“ → „Haus“); Brüche („½ Scheuer“) bleiben.
pub fn art_ohne_anzahl(art: &str) -> String {
    ANZAHL.replace(art.trim(), "").to_string()
}

/// Schlüssel, unter dem gleiche Gebäude über die Quellen zusammenstehen: ohne Anzahl, klein,
/// Schreibvarianten vereinheitlicht („Scheuern“ = „Scheuer“, „Hauß“ = „Haus“).
fn art_schluessel(bezeichnung: &str) -> String {
    art_ohne_anzahl(bezeichnung)
        .to_lowercase()
        .split_whitespace()
        .map(|w| match w {
            "scheuern" => "scheuer",
            "hauß" => "haus",
            w => w,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ein Gebäude in der Fundstellen-Maske oder aus dem Tabellen-Import.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ErfasstesGebaeude {
    /// Bestehende Zeile beim Bearbeiten (die erste Schätzung).
    pub id: Option<i64>,
    /// Bestehende Zeile der Neuschätzung beim Bearbeiten.
    pub id_neu: Option<i64>,
    /// Gebäudeart, etwa „Wohnhaus“, „Scheuer“, „Stallung“. Pflicht.
    pub art: String,
    /// Wert, wie er in der Quelle steht („400“, „100 fl.“).
    pub wert: String,
    /// Neuschätzung, falls die Quelle einen zweiten Wert nennt.
    pub wert_neu: String,
    /// Datum oder Jahr der Schätzung; mit Neuschätzung gilt es für diese.
    pub datum: String,
    /// ISO-Datum aus einer Datumszelle; gilt nur, solange `datum` dazu passt.
    pub datum_iso: Option<String>,
    /// Etwa die Nebennummer „Nr. 306“; steht in Klammern hinter der Art.
    pub bemerkung: String,
}

impl ErfasstesGebaeude {
    pub fn ist_leer(&self) -> bool {
        [
            &self.art,
            &self.wert,
            &self.wert_neu,
            &self.datum,
            &self.bemerkung,
        ]
        .iter()
        .all(|t| t.trim().is_empty())
    }
}

/// Eine Schätzung in der Wertgeschichte, wie sie in der Quelle steht.
#[derive(Debug, Clone, PartialEq)]
pub struct Schaetzung {
    /// Wert in Gulden, `None` bei unlesbarem oder fehlendem Wert.
    pub wert: Option<i64>,
    /// Wortlaut des Werts in der Quelle.
    pub text: Option<String>,
    pub jahr: Option<i32>,
    /// Was unsicher ist, geht nicht in die Summe ein.
    pub pruefstand: crate::Pruefstand,
    /// Aus dem Lesepult, und dort ist an der Fundstelle noch etwas offen.
    pub lesepult_offen: bool,
}

/// Eine Quelle (Spalte) der Wertgeschichte.
#[derive(Debug, Clone, PartialEq)]
pub struct WertQuelle {
    pub quelle_id: i64,
    /// Signatur, sonst Titel.
    pub name: String,
    /// Jahr der Schätzung; `None`, wenn die Quelle kein Datum nennt.
    pub jahr: Option<i32>,
    /// Zeitraum der Quelle.
    pub von: Option<i32>,
    pub bis: Option<i32>,
    /// Die Quelle ist eine Abschrift einer anderen.
    pub abschrift: bool,
    /// Summe der ersten Schätzungen und, wenn es Neuschätzungen gibt, der letzten.
    pub summe: Vec<i64>,
    /// Alle Gebäude dieser Quelle haben einen lesbaren Wert, der zählt.
    pub vollstaendig: bool,
    /// Ein Wert ist noch unsicher und fehlt deshalb in der Summe.
    pub unsicher: bool,
}

/// Ein Gebäude (Zeile) der Wertgeschichte mit seinen Schätzungen je Quelle.
#[derive(Debug, Clone, PartialEq)]
pub struct WertZeile {
    /// Art, wie sie zuerst genannt ist (ohne Anzahl).
    pub gebaeude: String,
    /// Je Quelle (gleiche Reihenfolge wie `Wertgeschichte::quellen`) die Schätzungen.
    pub werte: Vec<Vec<Schaetzung>>,
}

/// Versicherungswerte der Gebäude eines Hauses über die Quellen; nur, was dort steht.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wertgeschichte {
    pub quellen: Vec<WertQuelle>,
    pub zeilen: Vec<WertZeile>,
}

impl Wertgeschichte {
    pub fn ist_leer(&self) -> bool {
        self.zeilen.is_empty()
    }
}

/// Die Wertgeschichte eines Hauses aus den Gebäuden seiner Fundstellen. Gleiche Arten stehen
/// über die Quellen in einer Zeile; aufeinanderfolgende Zeilen derselben Bezeichnung in einer
/// Fundstelle sind Schätzungen desselben Gebäudes (alt → neu). Nennt eine Quelle Schätzungen
/// aus verschiedenen Jahren (etwa 1817 und 1864), bekommt jedes Jahr eine eigene Spalte;
/// Gebäude ohne Datum gehören zum frühesten Jahr ihrer Fundstelle, ohne jedes Datum in eine
/// Spalte ohne Jahr.
pub fn wertgeschichte(h: &HausAnsicht) -> Wertgeschichte {
    struct Gruppe<'a> {
        bezeichnung: &'a str,
        schaetzungen: Vec<Schaetzung>,
        /// Spalte: Jahr der ersten Schätzung, ohne Datum das früheste der Fundstelle.
        jahr: Option<i32>,
    }
    let mut w = Wertgeschichte::default();
    // Schlüssel der Zeilen: Art und wievielte ihrer Art in der Spalte
    let mut schluessel: Vec<(String, usize)> = Vec::new();
    let mut quellen: Vec<(&crate::ansicht::QuelleInfo, Vec<Gruppe>)> = Vec::new();
    for q in &h.quellen {
        let i = match quellen.iter().position(|(x, _)| x.id == q.quelle.id) {
            Some(i) => i,
            None => {
                quellen.push((&q.quelle, Vec::new()));
                quellen.len() - 1
            }
        };
        for f in &q.fundstellen {
            let anfang = quellen[i].1.len();
            let mut vorige: Option<(&str, Option<&str>)> = None;
            let da = f.gebaeude.iter();
            for g in da.filter(|g| f.zaehlt() || g.zeile.is_none()) {
                let dieses = (g.bezeichnung.as_str(), g.zeile.as_deref());
                let s = Schaetzung {
                    wert: g.wert_fl,
                    text: g.wert_text.clone(),
                    jahr: g.jahr,
                    pruefstand: f.pruefstand,
                    lesepult_offen: g.zeile.is_some() && f.lesepult_offen(),
                };
                let gruppen = &mut quellen[i].1;
                // Neuschätzung: gleiche Bezeichnung direkt dahinter, im Lesepult dieselbe Zeile
                match gruppen.last_mut() {
                    Some(gr) if vorige == Some(dieses) => gr.schaetzungen.push(s),
                    _ => gruppen.push(Gruppe {
                        bezeichnung: &g.bezeichnung,
                        jahr: s.jahr,
                        schaetzungen: vec![s],
                    }),
                }
                vorige = Some(dieses);
            }
            let gruppen = &mut quellen[i].1[anfang..];
            let frueheste = gruppen.iter().filter_map(|g| g.jahr).min();
            for g in gruppen.iter_mut().filter(|g| g.jahr.is_none()) {
                g.jahr = frueheste;
            }
        }
    }
    for (quelle, gruppen) in quellen {
        if gruppen.is_empty() {
            continue;
        }
        // Spalten in der Reihenfolge der Quelle
        let mut spalten: Vec<Option<i32>> = Vec::new();
        for g in &gruppen {
            if !spalten.contains(&g.jahr) {
                spalten.push(g.jahr);
            }
        }
        let erste = w.quellen.len();
        for jahr in &spalten {
            w.quellen.push(WertQuelle {
                quelle_id: quelle.id,
                name: quelle
                    .signatur
                    .clone()
                    .unwrap_or_else(|| quelle.titel.clone()),
                jahr: *jahr,
                von: quelle.von,
                bis: quelle.bis,
                abschrift: quelle.abschrift_von.is_some(),
                summe: Vec::new(),
                vollstaendig: true,
                unsicher: false,
            });
            for z in &mut w.zeilen {
                z.werte.push(Vec::new());
            }
        }
        let mut gezaehlt: Vec<(usize, String, usize)> = Vec::new();
        for g in gruppen {
            let spalte = erste + spalten.iter().position(|s| *s == g.jahr).unwrap_or(0);
            let art = art_schluessel(g.bezeichnung);
            let n = match gezaehlt
                .iter_mut()
                .find(|(s, a, _)| *s == spalte && *a == art)
            {
                Some((_, _, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    gezaehlt.push((spalte, art.clone(), 1));
                    1
                }
            };
            let key = (art, n);
            let zeile = match schluessel.iter().position(|k| *k == key) {
                Some(i) => i,
                None => {
                    let name = art_ohne_anzahl(g.bezeichnung);
                    schluessel.push(key);
                    w.zeilen.push(WertZeile {
                        gebaeude: if n > 1 {
                            format!("{name} ({n}.)")
                        } else {
                            name
                        },
                        werte: vec![Vec::new(); w.quellen.len()],
                    });
                    w.zeilen.len() - 1
                }
            };
            w.zeilen[zeile].werte[spalte].extend(g.schaetzungen);
        }
    }
    for (i, q) in w.quellen.iter_mut().enumerate() {
        let zellen: Vec<&Vec<Schaetzung>> = w
            .zeilen
            .iter()
            .map(|z| &z.werte[i])
            .filter(|c| !c.is_empty())
            .collect();
        let summe = |wahl: fn(&Vec<Schaetzung>) -> Option<&Schaetzung>| -> i64 {
            zellen
                .iter()
                .filter_map(|c| wahl(c).filter(|s| s.pruefstand.zaehlt())?.wert)
                .sum()
        };
        q.summe.push(summe(|c| c.first()));
        if zellen.iter().any(|c| c.len() > 1) {
            q.summe.push(summe(|c| c.last()));
        }
        q.unsicher = zellen
            .iter()
            .any(|c| c.iter().any(|s| !s.pruefstand.zaehlt()));
        q.vollstaendig = !q.unsicher && zellen.iter().all(|c| c.iter().all(|s| s.wert.is_some()));
    }
    w
}

impl Projekt {
    /// Die Gebäudearten im Projekt (ohne Anzahl und Bemerkung), die häufigsten zuerst.
    pub fn gebaeudearten(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT bezeichnung, count(*) FROM buildings GROUP BY bezeichnung")?;
        let mut arten: Vec<(String, i64)> = Vec::new();
        for r in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (bez, n) = r?;
            let art = art_ohne_anzahl(&art_und_bemerkung(&bez).0);
            if art.is_empty() {
                continue;
            }
            match arten.iter_mut().find(|(a, _)| *a == art) {
                Some((_, m)) => *m += n,
                None => arten.push((art, n)),
            }
        }
        arten.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(arten.into_iter().map(|(a, _)| a).collect())
    }

    /// Die Gebäude einer Fundstelle für die Maske; eine Neuschätzung wird zur ersten gezogen.
    pub(crate) fn erfasste_gebaeude(&self, fundstelle: i64) -> Result<Vec<ErfasstesGebaeude>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, bezeichnung, wert_fl, wert_text, datum_text, datum FROM buildings \
             WHERE citation_id = ?1 ORDER BY id",
        )?;
        type Zeile = (
            i64,
            String,
            Option<i64>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let zeilen: Vec<Zeile> = stmt
            .query_map([fundstelle], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let wert = |fl: Option<i64>, text: &Option<String>| match text {
            Some(t) => t.clone(),
            None => fl.map(|w| w.to_string()).unwrap_or_default(),
        };
        let mut liste: Vec<ErfasstesGebaeude> = Vec::new();
        let mut i = 0;
        while i < zeilen.len() {
            let (id, bez, fl, text, datum_text, datum) = &zeilen[i];
            let (art, bemerkung) = art_und_bemerkung(bez);
            let mut g = ErfasstesGebaeude {
                id: Some(*id),
                art,
                bemerkung,
                wert: wert(*fl, text),
                datum: datum_text.clone().unwrap_or_default(),
                datum_iso: datum.clone(),
                ..Default::default()
            };
            // erste Schätzung ohne Datum, dahinter dieselbe Bezeichnung: Neuschätzung
            if datum_text.is_none()
                && let Some((id2, bez2, fl2, text2, dt2, d2)) = zeilen.get(i + 1)
                && bez2 == bez
            {
                g.id_neu = Some(*id2);
                g.wert_neu = wert(*fl2, text2);
                g.datum = dt2.clone().unwrap_or_default();
                g.datum_iso = d2.clone();
                i += 1;
            }
            liste.push(g);
            i += 1;
        }
        Ok(liste)
    }
}

/// Schreibt die Gebäude einer Fundstelle: bestehende Zeilen (über `id`) werden geändert,
/// neue angelegt, nicht mehr genannte gelöscht. Ein unveränderter Wortlaut behält den
/// gelesenen Wert, ein unverändertes Datum sein ISO-Datum.
pub(crate) fn gebaeude_schreiben(
    s: &Schreiber,
    fid: FundstelleId,
    haus: Option<HausId>,
    gebaeude: &[ErfasstesGebaeude],
) -> Result<u64> {
    for (i, g) in gebaeude.iter().enumerate() {
        if !g.ist_leer() && g.art.trim().is_empty() {
            return Err(Fehler::Ungueltig(trf!(
                "In Gebäudezeile {} fehlt die Art, etwa „Wohnhaus“ oder „Scheuer“.",
                "The kind is missing in building line {}, for example “Wohnhaus” (dwelling) or “Scheuer” (barn).",
                i + 1
            )));
        }
    }
    let bisher: Vec<i64> = {
        let mut stmt =
            s.tx.prepare("SELECT id FROM buildings WHERE citation_id = ?1")?;
        stmt.query_map([fid.0], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut behalten = HashSet::new();
    for g in gebaeude.iter().filter(|g| !g.ist_leer()) {
        let bez = bezeichnung(&g.art, &g.bemerkung);
        let datum = text(&g.datum);
        let iso = datum
            .as_deref()
            .and_then(|d| iso_aus(d, g.datum_iso.as_deref()));
        let mit_neu = text(&g.wert_neu).is_some();
        let mut schaetzungen = vec![(
            g.id.filter(|id| bisher.contains(id)),
            &g.wert,
            if mit_neu { None } else { datum.clone() },
            if mit_neu { None } else { iso.clone() },
        )];
        if mit_neu {
            schaetzungen.push((
                g.id_neu.filter(|id| bisher.contains(id)),
                &g.wert_neu,
                datum.clone(),
                iso.clone(),
            ));
        }
        for (id, wert, datum_text, datum_iso) in schaetzungen {
            let wert_text = text(wert);
            let wert_fl = wert_text.as_deref().and_then(wert_lesen);
            match id {
                Some(id) => {
                    s.tx.execute(
                        "UPDATE buildings SET haus_id = ?1, bezeichnung = ?2, \
                         wert_fl = CASE WHEN wert_text IS ?4 THEN wert_fl ELSE ?3 END, \
                         wert_text = ?4, \
                         datum = CASE WHEN datum_text IS ?6 THEN datum ELSE ?5 END, \
                         datum_text = ?6 WHERE id = ?7",
                        params![
                            haus.map(|h| h.0),
                            bez,
                            wert_fl,
                            wert_text,
                            datum_iso,
                            datum_text,
                            id
                        ],
                    )?;
                    behalten.insert(id);
                }
                None => {
                    let id = s.gebaeude_anlegen(&NeuesGebaeude {
                        fundstelle: fid,
                        haus,
                        bezeichnung: bez.clone(),
                        wert_fl,
                        wert_text,
                        datum_text,
                        datum: datum_iso,
                    })?;
                    behalten.insert(id);
                }
            }
        }
    }
    for id in bisher.iter().filter(|id| !behalten.contains(id)) {
        s.tx.execute("DELETE FROM buildings WHERE id = ?1", [id])?;
    }
    Ok(behalten.len() as u64)
}

impl Schreiber<'_> {
    /// Schreibt die Gebäude einer Fundstelle (siehe [`gebaeude_schreiben`]); gibt die Zahl der
    /// Gebäudezeilen zurück, eine Neuschätzung zählt eigens.
    pub fn gebaeude_erfassen(
        &self,
        fid: FundstelleId,
        haus: Option<HausId>,
        gebaeude: &[ErfasstesGebaeude],
    ) -> Result<u64> {
        gebaeude_schreiben(self, fid, haus, gebaeude)
    }
}

fn text(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansicht::tests::beispiel;
    use crate::{Erfassung, Fehler, FundstelleId, NeuesGebaeude};

    #[test]
    fn werte_lesen() {
        for (t, w) in [
            ("400", Some(400)),
            (" 100 fl. ", Some(100)),
            ("100 fl", Some(100)),
            ("fl. 250", Some(250)),
            ("1.200", Some(1200)),
            ("1 200", Some(1200)),
            ("1.200 fl.", Some(1200)),
            ("37 1/2", Some(37)),
            ("37½", Some(37)),
            ("100,30", Some(100)),
            ("12 fl. 30 kr.", Some(12)),
            ("1.400 fl. 30 kr.", Some(1400)),
            ("ges. 1600", None),
            ("600/1400", None),
            ("20 erhält 70", None),
            ("100 80", None),
            ("½", None),
            ("", None),
        ] {
            assert_eq!(wert_lesen(t), w, "{t}");
        }
    }

    #[test]
    fn bezeichnung_hin_und_zurueck() {
        assert_eq!(bezeichnung("Scheuer", " Nr. 306 "), "Scheuer (Nr. 306)");
        assert_eq!(bezeichnung(" Wohnhaus ", ""), "Wohnhaus");
        assert_eq!(
            art_und_bemerkung("Scheuer (Nr. 306)"),
            ("Scheuer".into(), "Nr. 306".into())
        );
        assert_eq!(
            art_und_bemerkung("1 Haus"),
            ("1 Haus".into(), String::new())
        );
        assert_eq!(
            art_und_bemerkung("(Nr. 3)"),
            ("(Nr. 3)".into(), String::new())
        );
        assert_eq!(art_ohne_anzahl("Ein Haus"), "Haus");
        assert_eq!(art_ohne_anzahl("1 große Stallung"), "große Stallung");
        assert_eq!(art_ohne_anzahl("½ Scheuern"), "½ Scheuern");
        assert_eq!(art_schluessel("1 Scheuern"), art_schluessel("Scheuer"));
    }

    fn gebaeude(art: &str, wert: &str) -> ErfasstesGebaeude {
        ErfasstesGebaeude {
            art: art.into(),
            wert: wert.into(),
            ..Default::default()
        }
    }

    /// Bezeichnung, Wert, Wortlaut, Datum, ISO-Datum einer Gebäudezeile.
    type Zeile = (
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    fn zeilen(b: &crate::ansicht::tests::Beispiel, fid: i64) -> Vec<Zeile> {
        let mut stmt = b
            .projekt
            .conn
            .prepare(
                "SELECT bezeichnung, wert_fl, wert_text, datum_text, datum FROM buildings \
                 WHERE citation_id = ?1 ORDER BY id",
            )
            .unwrap();
        stmt.query_map([fid], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    #[test]
    fn gebaeude_erfassen_mit_neuschaetzung_und_bemerkung() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 9".into(),
            haus: "103".into(),
            gebaeude: vec![
                gebaeude("Wohnhaus", "100 fl."),
                ErfasstesGebaeude {
                    wert_neu: "80".into(),
                    datum: "3. März 1840".into(),
                    bemerkung: "Nr. 306".into(),
                    ..gebaeude("Scheuer", "100")
                },
                ErfasstesGebaeude::default(),
                gebaeude("Stallung", "ges. 300"),
            ],
            ..Default::default()
        };
        let id = b.projekt.fundstelle_speichern(None, &e).unwrap();
        assert_eq!(
            zeilen(&b, id),
            [
                (
                    "Wohnhaus".into(),
                    Some(100),
                    Some("100 fl.".into()),
                    None,
                    None
                ),
                (
                    "Scheuer (Nr. 306)".into(),
                    Some(100),
                    Some("100".into()),
                    None,
                    None
                ),
                (
                    "Scheuer (Nr. 306)".into(),
                    Some(80),
                    Some("80".into()),
                    Some("3. März 1840".into()),
                    Some("1840-03-03".into())
                ),
                ("Stallung".into(), None, Some("ges. 300".into()), None, None),
            ]
        );
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.gebaeude.len(), 4);
        assert_eq!(f.gebaeude[2].jahr, Some(1840));

        // zurück in die Maske: Neuschätzung wieder in einer Zeile
        let e2 = b.projekt.erfassung_von(id).unwrap().unwrap();
        assert_eq!(e2.gebaeude.len(), 3);
        let s = &e2.gebaeude[1];
        assert_eq!(
            (s.art.as_str(), s.wert.as_str(), s.wert_neu.as_str()),
            ("Scheuer", "100", "80")
        );
        assert_eq!(s.datum, "3. März 1840");
        assert_eq!(s.bemerkung, "Nr. 306");
        assert!(s.id.is_some() && s.id_neu.is_some());
        // unverändert speichern ändert nichts
        let vorher = zeilen(&b, id);
        b.projekt.fundstelle_speichern(Some(id), &e2).unwrap();
        assert_eq!(zeilen(&b, id), vorher);
    }

    #[test]
    fn gebaeude_aendern_und_loeschen() {
        let mut b = beispiel();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt
            .transaktion(|s| {
                for (bez, w, d, iso) in [
                    ("Gasthaus", 550, Some("22. Sept. 1831"), Some("1831-09-22")),
                    ("Scheuer", 250, None, None),
                ] {
                    s.gebaeude_anlegen(&NeuesGebaeude {
                        fundstelle: FundstelleId(id),
                        haus: None,
                        bezeichnung: bez.into(),
                        wert_fl: Some(w),
                        wert_text: Some(w.to_string()),
                        datum_text: d.map(String::from),
                        datum: iso.map(String::from),
                    })?;
                }
                Ok(())
            })
            .unwrap();
        let mut e = b.projekt.erfassung_von(id).unwrap().unwrap();
        assert_eq!(e.gebaeude.len(), 2);
        let gasthaus = e.gebaeude[0].id;
        e.gebaeude[0].wert = "600".into();
        e.gebaeude.remove(1);
        e.gebaeude.push(gebaeude("Nebenbau", "150"));
        b.projekt.fundstelle_speichern(Some(id), &e).unwrap();
        let z = zeilen(&b, id);
        assert_eq!(z.len(), 2);
        assert_eq!(z[0].0, "Gasthaus");
        assert_eq!(z[0].1, Some(600));
        assert_eq!(z[0].4.as_deref(), Some("1831-09-22"), "ISO-Datum bleibt");
        assert_eq!(z[1].0, "Nebenbau");
        let e = b.projekt.erfassung_von(id).unwrap().unwrap();
        assert_eq!(e.gebaeude[0].id, gasthaus, "dieselbe Zeile");

        let mut e = e;
        e.gebaeude[1].art = " ".into();
        match b.projekt.fundstelle_speichern(Some(id), &e) {
            Err(Fehler::Ungueltig(t)) => assert!(t.contains("Gebäudezeile 2"), "{t}"),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn gebaeudearten_haeufigste_zuerst() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 9".into(),
            haus: "103".into(),
            gebaeude: vec![
                gebaeude("1 Scheuer", "1"),
                gebaeude("Scheuer", "2"),
                ErfasstesGebaeude {
                    bemerkung: "Nr. 7".into(),
                    ..gebaeude("Wohnhaus", "3")
                },
            ],
            ..Default::default()
        };
        b.projekt.fundstelle_speichern(None, &e).unwrap();
        assert_eq!(b.projekt.gebaeudearten().unwrap(), ["Scheuer", "Wohnhaus"]);
    }

    #[test]
    fn wertgeschichte_je_art_und_quelle() {
        let mut b = beispiel();
        let speichern = |b: &mut crate::ansicht::tests::Beispiel,
                         q: i64,
                         angabe: &str,
                         g: Vec<ErfasstesGebaeude>| {
            b.projekt
                .fundstelle_speichern(
                    None,
                    &Erfassung {
                        quelle: q,
                        angabe: angabe.into(),
                        haus: "102".into(),
                        gebaeude: g,
                        ..Default::default()
                    },
                )
                .unwrap();
        };
        let (b1, b4) = (b.b1.0, b.b4.0);
        speichern(
            &mut b,
            b1,
            "S. 1",
            vec![gebaeude("1 Haus", "400"), gebaeude("1 Scheuern", "150")],
        );
        speichern(
            &mut b,
            b4,
            "S. 2",
            vec![
                ErfasstesGebaeude {
                    datum: "1831".into(),
                    ..gebaeude("Haus", "550")
                },
                ErfasstesGebaeude {
                    wert_neu: "250".into(),
                    ..gebaeude("Scheuer", "200")
                },
                gebaeude("Stallung", "ges. 300"),
            ],
        );
        let h = b.projekt.haus_ansicht("102").unwrap().unwrap();
        let w = wertgeschichte(&h);
        let namen: Vec<&str> = w.quellen.iter().map(|q| q.name.as_str()).collect();
        assert_eq!(namen, ["B VII 1", "B VII 4"], "nur Quellen mit Gebäuden");
        assert_eq!(w.quellen[0].jahr, None, "ohne Datum");
        assert_eq!(
            (w.quellen[0].von, w.quellen[0].bis),
            (Some(1796), Some(1805))
        );
        assert_eq!(w.quellen[1].jahr, Some(1831), "Jahr der Schätzung");
        assert_eq!(w.quellen[0].summe, [550]);
        assert!(w.quellen[0].vollstaendig);
        assert_eq!(w.quellen[1].summe, [750, 800]);
        assert!(!w.quellen[1].vollstaendig, "Stallung ohne lesbaren Wert");
        let arten: Vec<&str> = w.zeilen.iter().map(|z| z.gebaeude.as_str()).collect();
        assert_eq!(arten, ["Haus", "Scheuern", "Stallung"]);
        let werte = |z: usize, q: usize| -> Vec<Option<i64>> {
            w.zeilen[z].werte[q].iter().map(|s| s.wert).collect()
        };
        assert_eq!(werte(0, 0), [Some(400)]);
        assert_eq!(werte(0, 1), [Some(550)]);
        assert_eq!(w.zeilen[0].werte[1][0].jahr, Some(1831));
        assert_eq!(werte(1, 1), [Some(200), Some(250)], "alt → neu");
        assert!(werte(2, 0).is_empty());
        assert_eq!(w.zeilen[2].werte[1][0].text.as_deref(), Some("ges. 300"));
    }

    #[test]
    fn export_mit_neuschaetzung_und_datum() {
        let mut b = beispiel();
        let e = Erfassung {
            quelle: b.b4.0,
            angabe: "S. 9".into(),
            haus: "102".into(),
            gebaeude: vec![ErfasstesGebaeude {
                wert_neu: "80".into(),
                datum: "3. März 1840".into(),
                ..gebaeude("Scheuer", "100")
            }],
            ..Default::default()
        };
        b.projekt.fundstelle_speichern(None, &e).unwrap();
        let export = b.projekt.exportieren("2026-11-24T10:00:00Z").unwrap();
        let json: serde_json::Value = serde_json::from_str(&crate::als_json(&export)).unwrap();
        let f = json["haeuser"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["nr"] == "102")
            .unwrap()["fundstellen"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["angabe"] == "S. 9")
            .unwrap()
            .clone();
        assert_eq!(
            f["gebaeude"],
            serde_json::json!([
                {"bezeichnung":"Scheuer","wert_fl":100,"wert_text":"100","datum_text":null,"jahr":null},
                {"bezeichnung":"Scheuer","wert_fl":80,"wert_text":"80","datum_text":"3. März 1840","jahr":1840}
            ])
        );
    }

    #[test]
    fn zwei_schaetzungen_in_einer_quelle_sind_zwei_spalten() {
        let mut b = beispiel();
        let datiert = |art: &str, wert: &str, datum: &str| ErfasstesGebaeude {
            datum: datum.into(),
            ..gebaeude(art, wert)
        };
        b.projekt
            .fundstelle_speichern(
                None,
                &Erfassung {
                    quelle: b.b4.0,
                    angabe: "S. 3".into(),
                    haus: "102".into(),
                    gebaeude: vec![
                        datiert("Wohnhaus", "400", "1. Oktober 1817"),
                        datiert("Scheuer", "100", "1. Oktober 1817"),
                        ErfasstesGebaeude {
                            wert_neu: "80".into(),
                            datum: "1840".into(),
                            ..gebaeude("Stallung", "50")
                        },
                        datiert("Wohnhaus", "1960", "18. November 1864"),
                        datiert("Scheuer mit Stall", "2150", "18. November 1864"),
                    ],
                    ..Default::default()
                },
            )
            .unwrap();
        // eigene Fundstelle ohne Datum: eigene Spalte, nicht zur ersten Schätzung gemischt
        b.projekt
            .fundstelle_speichern(
                None,
                &Erfassung {
                    quelle: b.b4.0,
                    angabe: "S. 4".into(),
                    haus: "102".into(),
                    gebaeude: vec![gebaeude("Wohnhaus", "2300")],
                    ..Default::default()
                },
            )
            .unwrap();
        let h = b.projekt.haus_ansicht("102").unwrap().unwrap();
        let w = wertgeschichte(&h);
        let spalten: Vec<(&str, Option<i32>, &[i64])> = w
            .quellen
            .iter()
            .map(|q| (q.name.as_str(), q.jahr, q.summe.as_slice()))
            .collect();
        assert_eq!(
            spalten,
            [
                ("B VII 4", Some(1817), &[550, 580][..]),
                ("B VII 4", Some(1864), &[4110][..]),
                ("B VII 4", None, &[2300][..])
            ]
        );
        let arten: Vec<&str> = w.zeilen.iter().map(|z| z.gebaeude.as_str()).collect();
        assert_eq!(
            arten,
            ["Wohnhaus", "Scheuer", "Stallung", "Scheuer mit Stall"]
        );
        assert_eq!(
            w.zeilen[0].werte[1][0].wert,
            Some(1960),
            "neue Schätzung, gleiche Zeile"
        );
    }

    #[test]
    fn wertgeschichte_ohne_gebaeude_leer() {
        let b = beispiel();
        let h = b.projekt.haus_ansicht("101").unwrap().unwrap();
        assert!(wertgeschichte(&h).ist_leer());
    }
}
