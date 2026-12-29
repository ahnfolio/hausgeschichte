//! Ähnlich geschriebene Personen im selben Haus: zusammenführen oder als verschieden markieren.
//!
//! Der Import führt nur gleich geschriebene Namen zusammen. „Michel“ und „Michael Goldstein“
//! oder „Hofmann“ und „Hoffmann“ bleiben getrennt, bis ein Mensch entscheidet. Die Schreibweise
//! der Quelle bleibt beim Zusammenführen in jeder Nennung erhalten (`name_original`).

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::params;

use crate::kennung::{Uebergang, kennung_weitergeben};
use crate::ueber_haeuser::Zeitraum;
use crate::umfeld::{Umfeld, umfelder};
use crate::zaehlungen::{schluessel, vereinfachen};
use crate::zusatz::{Generation, alt_und_jung, generationen};
use crate::{Fehler, Projekt, Result, Schreiber};

/// Eine Nennung einer Person, kurz.
#[derive(Debug, Clone, PartialEq)]
pub struct NennungKurz {
    pub ereignis_id: i64,
    pub fundstelle_id: i64,
    pub quelle_id: i64,
    pub quelle: String,
    pub angabe: String,
    pub jahr: Option<i32>,
    /// Zeitraum der Quelle, für Nennungen ohne Jahr.
    pub quelle_zeitraum: Option<(i32, i32)>,
    pub rolle: String,
    pub name_original: Option<String>,
    pub zusatz: Option<String>,
    pub beruf: Option<String>,
    /// Die Hausnummer hat das Lesepult erschlossen, oft gerade aus dem Namen: Dass die Person im
    /// selben Haus steht, belegt dann nichts.
    pub haus_vermutet: bool,
    /// Der Name wurde mit Hilfe dieser Projektdatei gelesen: kein eigener Beleg.
    pub namenshilfe: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersonKurz {
    pub id: i64,
    pub name: String,
    /// Jahre aus den Nennungen, sonst der Zeitraum der Quellen (`nur_quellen`).
    pub zeitraum: Option<Zeitraum>,
    /// „alt“ oder „jung“, wenn ein Zusatz es sagt.
    pub generation: Option<Generation>,
    pub nennungen: Vec<NennungKurz>,
    /// Beruf und Familie, aus allen Häusern.
    pub umfeld: Umfeld,
}

/// Was die Gruppe vorschlägt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GruppenArt {
    /// Gleich oder fast gleich geschrieben: dieselbe Person?
    Aehnlich,
    /// Gleicher Name, aber „alt“ und „jung“: zwei Personen, Vater → Sohn? (alt = Vater)
    VaterSohn { vater: i64, sohn: i64 },
}

/// Personen eines Hauses mit gleicher oder fast gleicher Schreibung.
#[derive(Debug, Clone, PartialEq)]
pub struct NamensGruppe {
    pub haus_id: i64,
    pub zaehlung: String,
    pub nr: String,
    pub art: GruppenArt,
    pub personen: Vec<PersonKurz>,
}

impl NamensGruppe {
    /// Was die Personen außer dem Namen verbindet, jede Aussage einmal.
    pub fn gemeinsam(&self) -> Vec<String> {
        let mut aus: Vec<String> = Vec::new();
        for (i, a) in self.personen.iter().enumerate() {
            for b in &self.personen[i + 1..] {
                for g in a.umfeld.gemeinsam(&b.umfeld) {
                    if !aus.contains(&g) {
                        aus.push(g);
                    }
                }
            }
        }
        aus
    }
}

/// Personen eines Hauses: Nummer, Zählung, (Person, (Vorname, Nachname)).
type HausPersonen = (String, String, Vec<(i64, (String, String))>);

pub(crate) fn abstand_hoechstens_eins(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let mut vorige: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut zeile = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            zeile.push(
                (vorige[j + 1] + 1)
                    .min(zeile[j] + 1)
                    .min(vorige[j] + usize::from(ca != cb)),
            );
        }
        vorige = zeile;
    }
    vorige[b.len()] <= 1
}

/// Ein Name, für den Vergleich mit `aehnlich()` vorbereitet: Vorname (erstes Wort) mit und
/// ohne Vornamen-Angleichung, Nachname, alle vereinfacht. Ohne Vornamen `None`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vergleichsname {
    pub vor: String,
    vor_roh: String,
    pub nach: String,
}

impl Vergleichsname {
    pub fn neu(vorname: &str, nachname: &str) -> Option<Vergleichsname> {
        let erstes = vorname.split_whitespace().next()?;
        if nachname.trim().is_empty() {
            return None;
        }
        Some(Vergleichsname {
            vor: schluessel(erstes),
            vor_roh: vereinfachen(erstes),
            nach: schluessel(nachname),
        })
    }

    /// Gleiche Person nach Schreibung? Siehe `aehnlich()`.
    pub fn aehnlich(&self, b: &Vergleichsname) -> bool {
        let fast = |x: &str, y: &str| x.chars().count() >= 5 && abstand_hoechstens_eins(x, y);
        // höchstens ein Teil unscharf: Vorname gleich und Nachname fast gleich, oder umgekehrt
        if self.vor == b.vor {
            return self.nach == b.nach || fast(&self.nach, &b.nach);
        }
        self.nach == b.nach && (fast(&self.vor, &b.vor) || fast(&self.vor_roh, &b.vor_roh))
    }
}

/// Gleiche Person nach Schreibung? Vorname (erstes Wort) und Nachname in vereinfachter
/// Schreibung gleich; einer von beiden darf bei mindestens 5 Buchstaben um ein Zeichen
/// abweichen (Tippfehler wie „Micheö“). Ohne Vor- oder Nachnamen (Gemeinde, Kind) nie.
pub(crate) fn aehnlich(a: &(String, String), b: &(String, String)) -> bool {
    match (
        Vergleichsname::neu(&a.0, &a.1),
        Vergleichsname::neu(&b.0, &b.1),
    ) {
        (Some(x), Some(y)) => x.aehnlich(&y),
        _ => false,
    }
}

/// Führt `o` in `behalten` über (ohne Prüfung auf Vater und Sohn); `o` verschwindet.
pub(crate) fn zusammenfuehren_in(s: &Schreiber, behalten: i64, o: i64) -> Result<()> {
    // Nennungen behalten ihr Haus: die Person steht danach in allen Häusern
    s.tx.execute(
        "UPDATE events SET person_id = ?1 WHERE person_id = ?2",
        params![behalten, o],
    )?;
    // Angaben der wegfallenden Person füllen Lücken der behaltenen
    s.tx.execute(
                "UPDATE persons SET \
                 vater_id = coalesce(vater_id, (SELECT vater_id FROM persons WHERE id = ?2)), \
                 mutter_id = coalesce(mutter_id, (SELECT mutter_id FROM persons WHERE id = ?2)), \
                 beruf = coalesce(beruf, (SELECT beruf FROM persons WHERE id = ?2)), \
                 geburtsjahr = coalesce(geburtsjahr, (SELECT geburtsjahr FROM persons WHERE id = ?2)), \
                 sterbejahr = coalesce(sterbejahr, (SELECT sterbejahr FROM persons WHERE id = ?2)), \
                 geschlecht = coalesce(geschlecht, (SELECT geschlecht FROM persons WHERE id = ?2)) \
                 WHERE id = ?1",
                params![behalten, o],
            )?;
    // „verschieden von X“ gilt auch für die behaltene Person
    s.tx.execute(
        "INSERT OR IGNORE INTO personen_verschieden (a, b) \
                 SELECT min(?1, x), max(?1, x) FROM \
                 (SELECT CASE WHEN a = ?2 THEN b ELSE a END AS x FROM personen_verschieden \
                  WHERE a = ?2 OR b = ?2) WHERE x != ?1",
        params![behalten, o],
    )?;
    s.tx.execute(
        "UPDATE persons SET vater_id = ?1 WHERE vater_id = ?2",
        params![behalten, o],
    )?;
    s.tx.execute(
        "UPDATE persons SET mutter_id = ?1 WHERE mutter_id = ?2",
        params![behalten, o],
    )?;
    kennung_weitergeben(s, o, behalten, Uebergang::Zusammen)?;
    s.tx.execute("DELETE FROM persons WHERE id = ?1", [o])?;
    Ok(())
}

/// Markiert diese Personen paarweise als verschieden.
pub(crate) fn als_verschieden_in(s: &Schreiber, personen: &[i64]) -> Result<()> {
    if personen.len() < 2 {
        return Err(Fehler::Ungueltig(
            tr!(
                "Es braucht mindestens zwei Personen.",
                "At least two persons are needed."
            )
            .into(),
        ));
    }
    for (i, a) in personen.iter().enumerate() {
        for b in &personen[i + 1..] {
            s.tx.execute(
                "INSERT OR IGNORE INTO personen_verschieden (a, b) VALUES (?1, ?2)",
                params![a.min(b), a.max(b)],
            )?;
        }
    }
    Ok(())
}

/// Führt Personen zu `behalten` zusammen, außer Vater und Sohn.
pub(crate) fn personen_zusammenfuehren_in(
    s: &Schreiber,
    behalten: i64,
    andere: &[i64],
) -> Result<()> {
    if andere.is_empty() || andere.contains(&behalten) {
        return Err(Fehler::Ungueltig(
            tr!(
                "Zum Zusammenführen braucht es eine Person und mindestens eine andere.",
                "Merging needs one person and at least one other."
            )
            .into(),
        ));
    }
    // Vater und Sohn sind zwei Personen; erst die Verknüpfung lösen
    let liste = serde_json::to_string(andere).unwrap_or_else(|_| "[]".into());
    let verknuepft: i64 = s.tx.query_row(
        "SELECT count(*) FROM persons WHERE \
         (id = ?1 AND vater_id IN (SELECT value FROM json_each(?2))) \
         OR (vater_id = ?1 AND id IN (SELECT value FROM json_each(?2)))",
        params![behalten, liste],
        |r| r.get(0),
    )?;
    if verknuepft > 0 {
        return Err(Fehler::Ungueltig(
            tr!(
                "Vater und Sohn lassen sich nicht zusammenführen.",
                "Father and son cannot be merged."
            )
            .into(),
        ));
    }
    for o in andere {
        zusammenfuehren_in(s, behalten, *o)?;
    }
    Ok(())
}

impl Projekt {
    /// Gruppen ähnlich geschriebener Personen je Haus, ohne als verschieden markierte und als
    /// Vater und Sohn verknüpfte Paare. Steht beim einen „alt“, beim anderen „jung“, sind es
    /// zwei Personen: Das Paar kommt als eigene Gruppe „Vater → Sohn?“ (der Alte ist Vater).
    pub fn aehnliche_namen(&self) -> Result<Vec<NamensGruppe>> {
        let gens = generationen(&self.conn)?;
        let umfeld = umfelder(&self.conn)?;
        let vaeter: HashMap<i64, i64> = self
            .conn
            .prepare("SELECT id, vater_id FROM persons WHERE vater_id IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let verknuepft = |a: i64, b: i64| vaeter.get(&a) == Some(&b) || vaeter.get(&b) == Some(&a);
        let verschieden: HashSet<(i64, i64)> = self
            .conn
            .prepare("SELECT a, b FROM personen_verschieden")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT h.id, h.hausnummer, z.name, p.id, p.vorname, p.nachname \
             FROM events e JOIN persons p ON p.id = e.person_id JOIN houses h ON h.id = e.haus_id \
             JOIN zaehlungen z ON z.id = h.zaehlung_id \
             ORDER BY coalesce(z.von, 0), z.id, h.sortierung, h.hausnummer, p.id",
        )?;
        // Haus → (Nummer, Zählung, Personen)
        let mut haeuser: BTreeMap<(usize, i64), HausPersonen> = BTreeMap::new();
        let mut reihenfolge: Vec<i64> = Vec::new();
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let haus: i64 = z.get(0)?;
            let pos = match reihenfolge.iter().position(|h| *h == haus) {
                Some(p) => p,
                None => {
                    reihenfolge.push(haus);
                    reihenfolge.len() - 1
                }
            };
            let eintrag = haeuser
                .entry((pos, haus))
                .or_insert_with(|| (String::new(), String::new(), Vec::new()));
            eintrag.0 = z.get(1)?;
            eintrag.1 = z.get(2)?;
            eintrag.2.push((z.get(3)?, (z.get(4)?, z.get(5)?)));
        }
        drop(zeilen);
        drop(stmt);
        let mut gruppen = Vec::new();
        for ((_, haus), (nr, zaehlung, personen)) in haeuser {
            // Gruppen bilden (Vereinigung über ähnliche Paare)
            let n = personen.len();
            let mut wurzel: Vec<usize> = (0..n).collect();
            fn finde(w: &mut [usize], i: usize) -> usize {
                let mut i = i;
                while w[i] != i {
                    w[i] = w[w[i]];
                    i = w[i];
                }
                i
            }
            let mut vater_sohn: Vec<(i64, i64)> = Vec::new();
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (personen[i].0, personen[j].0);
                    if verschieden.contains(&(a.min(b), a.max(b))) || verknuepft(a, b) {
                        continue;
                    }
                    if !aehnlich(&personen[i].1, &personen[j].1) {
                        continue;
                    }
                    let (ga, gb) = (gens.get(&a).copied(), gens.get(&b).copied());
                    if alt_und_jung(ga, gb) {
                        vater_sohn.push(if ga == Some(Generation::Alt) {
                            (a, b)
                        } else {
                            (b, a)
                        });
                    } else {
                        let (ri, rj) = (finde(&mut wurzel, i), finde(&mut wurzel, j));
                        wurzel[rj] = ri;
                    }
                }
            }
            let mut nach_wurzel: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for i in 0..n {
                let r = finde(&mut wurzel, i);
                nach_wurzel.entry(r).or_default().push(i);
            }
            let kurz = |id: i64| -> Result<PersonKurz> {
                let (vor, nach) = personen
                    .iter()
                    .find(|p| p.0 == id)
                    .map(|p| p.1.clone())
                    .unwrap_or_default();
                let nennungen = self.nennungen_im_haus(id, haus)?;
                let zeitraum = nennungen
                    .iter()
                    .map(|n| match (n.jahr, n.quelle_zeitraum) {
                        (Some(j), _) => Some(Zeitraum {
                            von: j,
                            bis: j,
                            nur_quellen: false,
                        }),
                        (None, Some((v, b))) => Some(Zeitraum {
                            von: v,
                            bis: b,
                            nur_quellen: true,
                        }),
                        _ => None,
                    })
                    .fold(None, Zeitraum::vereinen);
                Ok(PersonKurz {
                    id,
                    name: format!("{vor} {nach}").trim().to_string(),
                    zeitraum,
                    generation: gens.get(&id).copied(),
                    nennungen,
                    umfeld: umfeld.get(&id).cloned().unwrap_or_default(),
                })
            };
            for glieder in nach_wurzel.into_values().filter(|g| g.len() > 1) {
                let mut liste = Vec::new();
                for i in glieder {
                    liste.push(kurz(personen[i].0)?);
                }
                gruppen.push(NamensGruppe {
                    haus_id: haus,
                    zaehlung: zaehlung.clone(),
                    nr: nr.clone(),
                    art: GruppenArt::Aehnlich,
                    personen: liste,
                });
            }
            for (vater, sohn) in vater_sohn {
                gruppen.push(NamensGruppe {
                    haus_id: haus,
                    zaehlung: zaehlung.clone(),
                    nr: nr.clone(),
                    art: GruppenArt::VaterSohn { vater, sohn },
                    personen: vec![kurz(vater)?, kurz(sohn)?],
                });
            }
        }
        Ok(gruppen)
    }

    fn nennungen_im_haus(&self, person: i64, haus: i64) -> Result<Vec<NennungKurz>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT coalesce(s.signatur, s.titel), c.angabe, e.jahr, e.typ, e.name_original, \
             e.id, c.id, s.id, s.von, s.bis, e.zusatz, e.beruf, coalesce(l.haus_vermutet, 0), \
             coalesce(n.namenshilfe, 0) \
             FROM events e JOIN event_citations ec ON ec.event_id = e.id \
             JOIN citations c ON c.id = ec.citation_id JOIN sources s ON s.id = c.source_id \
             LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
             LEFT JOIN lesepult_nennungen n ON n.event_id = e.id \
             WHERE e.person_id = ?1 AND e.haus_id = ?2 ORDER BY s.von, s.id, c.zeilen_von, e.id",
        )?;
        let liste = stmt
            .query_map(params![person, haus], |r| {
                let (von, bis): (Option<i32>, Option<i32>) = (r.get(8)?, r.get(9)?);
                Ok(NennungKurz {
                    ereignis_id: r.get(5)?,
                    fundstelle_id: r.get(6)?,
                    quelle_id: r.get(7)?,
                    quelle: r.get(0)?,
                    angabe: r.get(1)?,
                    jahr: r.get(2)?,
                    quelle_zeitraum: von.or(bis).zip(bis.or(von)),
                    rolle: r.get(3)?,
                    name_original: r.get(4)?,
                    zusatz: r.get(10)?,
                    beruf: r.get(11)?,
                    haus_vermutet: r.get(12)?,
                    namenshilfe: r.get(13)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Führt Personen zu `behalten` zusammen; die anderen verschwinden, ihre Nennungen bleiben.
    pub fn personen_zusammenfuehren(&mut self, behalten: i64, andere: &[i64]) -> Result<()> {
        self.transaktion(|s| personen_zusammenfuehren_in(s, behalten, andere))
    }

    /// Markiert die Personen paarweise als verschieden; sie erscheinen nicht mehr als Gruppe.
    pub fn als_verschieden(&mut self, personen: &[i64]) -> Result<()> {
        self.transaktion(|s| als_verschieden_in(s, personen))
    }
}

#[cfg(test)]
mod tests {
    use crate::ansicht::tests::beispiel;
    use crate::*;

    /// Haus 102 bekommt zusätzlich „Michel Hofmann“ und „Georg Hoffmann“ (B VII 1).
    fn mit_aehnlichen() -> crate::ansicht::tests::Beispiel {
        let mut b = beispiel();
        for (vor, nach) in [("Michel", "Hofmann"), ("Georg", "Hoffmann")] {
            b.projekt
                .fundstelle_speichern(
                    None,
                    &Erfassung {
                        quelle: b.b1.0,
                        angabe: format!("S. {vor}"),
                        haus: "102".into(),
                        nennungen: vec![ErfassteNennung {
                            rolle: "Besitzer".into(),
                            vorname: vor.into(),
                            nachname: nach.into(),
                            jahr: Some(1800),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        b
    }

    #[test]
    fn gruppen_im_selben_haus() {
        let b = mit_aehnlichen();
        let g = b.projekt.aehnliche_namen().unwrap();
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0].nr, "102");
        let namen: Vec<&str> = g[0].personen.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            namen,
            ["Georg Hofmann", "Georg Hoffmann"],
            "Michel ist ein anderer Vorname"
        );
        assert_eq!(g[0].personen[0].nennungen.len(), 1);
        assert_eq!(g[0].personen[1].nennungen[0].jahr, Some(1800));
        assert!(g[0].personen[1].nennungen[0].quelle.contains("B VII 1"));
    }

    #[test]
    fn zusammenfuehren_behaelt_die_schreibweise_der_quelle() {
        let mut b = mit_aehnlichen();
        let g = b.projekt.aehnliche_namen().unwrap();
        let ids: Vec<i64> = g[0].personen.iter().map(|p| p.id).collect();
        b.projekt
            .personen_zusammenfuehren(ids[0], &ids[1..])
            .unwrap();
        assert!(b.projekt.aehnliche_namen().unwrap().is_empty());
        let h = b.projekt.haus_ansicht("102").unwrap().unwrap();
        let hofmann: Vec<&NennungDetail> = h
            .quellen
            .iter()
            .flat_map(|q| &q.fundstellen)
            .flat_map(|f| &f.nennungen)
            .filter(|n| n.person_id == ids[0])
            .collect();
        assert_eq!(hofmann.len(), 2);
        assert!(
            hofmann
                .iter()
                .any(|n| n.name_original.as_deref() == Some("Georg Hoffmann"))
        );
    }

    #[test]
    fn zeitraum_je_person() {
        let b = mit_aehnlichen();
        let g = b.projekt.aehnliche_namen().unwrap();
        let p = &g[0].personen;
        assert_eq!(
            p[1].zeitraum,
            Some(crate::Zeitraum {
                von: 1800,
                bis: 1800,
                nur_quellen: false
            }),
            "Jahr aus der Quelle"
        );
        assert!(
            p[0].zeitraum.unwrap().nur_quellen,
            "sonst der Quellenzeitraum"
        );
        let n = &p[1].nennungen[0];
        assert!(n.fundstelle_id > 0 && n.quelle_id > 0 && n.ereignis_id > 0);
    }

    /// „Georg Kilian alt“ und „Georg Kilian jung“: nie dieselbe Person, sondern Vater → Sohn?
    #[test]
    fn alt_und_jung_als_vater_sohn() {
        let mut b = beispiel();
        for zusatz in ["alt", "jung"] {
            b.projekt
                .fundstelle_speichern(
                    None,
                    &Erfassung {
                        quelle: b.b1.0,
                        angabe: format!("S. {zusatz}"),
                        haus: "101".into(),
                        nennungen: vec![ErfassteNennung {
                            rolle: "Besitzer".into(),
                            vorname: "Georg".into(),
                            nachname: "Kilian".into(),
                            zusatz: zusatz.into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let g = b.projekt.aehnliche_namen().unwrap();
        let kilian: Vec<&NamensGruppe> = g
            .iter()
            .filter(|x| x.personen.iter().any(|p| p.name == "Georg Kilian"))
            .collect();
        assert_eq!(kilian.len(), 1, "{g:?}");
        let GruppenArt::VaterSohn { vater, sohn } = kilian[0].art else {
            panic!("Vater → Sohn erwartet: {:?}", kilian[0].art);
        };
        assert_eq!(kilian[0].personen[0].id, vater);
        assert_eq!(
            kilian[0].personen[0].generation,
            Some(crate::zusatz::Generation::Alt)
        );
        b.projekt.als_vater_sohn(vater, sohn).unwrap();
        assert!(
            b.projekt
                .aehnliche_namen()
                .unwrap()
                .iter()
                .all(|x| x.personen.iter().all(|p| p.name != "Georg Kilian")),
            "verknüpft: kein Vorschlag mehr"
        );
    }

    #[test]
    fn tippfehler_im_vornamen() {
        let a = ("Michel".to_string(), "Goldstein".to_string());
        assert!(super::aehnlich(&a, &("Micheö".into(), "Goldstein".into())));
        assert!(
            super::aehnlich(&a, &("Michael".into(), "Goldstein".into())),
            "Michel = Michael"
        );
        // beide unscharf: nein
        assert!(!super::aehnlich(&a, &("Micheö".into(), "Goldstain".into())));
        // kurze Vornamen nicht unscharf
        assert!(!super::aehnlich(
            &("Anna".into(), "Graus".into()),
            &("Anne".into(), "Graus".into())
        ));
    }

    #[test]
    fn als_verschieden_markieren() {
        let mut b = mit_aehnlichen();
        let g = b.projekt.aehnliche_namen().unwrap();
        let ids: Vec<i64> = g[0].personen.iter().map(|p| p.id).collect();
        b.projekt.als_verschieden(&ids).unwrap();
        assert!(b.projekt.aehnliche_namen().unwrap().is_empty());
        assert!(
            b.projekt.als_verschieden(&ids[..1]).is_err(),
            "mindestens zwei"
        );
    }
}
