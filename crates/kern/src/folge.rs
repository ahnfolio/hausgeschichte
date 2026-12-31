//! Fortlaufende Besitzerfolge eines Hauses: jede Person einmal, mit allen Nennungen als Belegen,
//! über Quellen und sicher zugeordnete Hausnummern anderer Zählungen hinweg.

use std::collections::{HashMap, HashSet};

use crate::zaehlungen::schluessel;
use crate::{Folge, HausAnsicht};

/// Rollen, die einen Übergang beschreiben; sie liefern ab/bis, aber keine Reihenfolge.
pub(crate) const BESITZER: &str = "Besitzer";
pub(crate) const BUERGER: &str = "Bürger";
pub(crate) const EINTRITT: &str = "Eintritt";
pub(crate) const AUSTRITT: &str = "Austritt";

/// Rollen, die ein Haus belegen und in Besitzerfolge und Export stehen. Aus dem Lesepult heißen nur
/// Nennungen so, die auch dort Besitz bedeuten (`lesepult::abgleich::rolle`).
pub(crate) const BESITZROLLEN: [&str; 6] =
    [BESITZER, BUERGER, EINTRITT, AUSTRITT, "Urkunde", "Attest"];

/// [`BESITZROLLEN`] als Liste für SQL.
pub(crate) fn besitzrollen_sql() -> String {
    format!("('{}')", BESITZROLLEN.join("', '"))
}

/// Unterabfrage: Ereignisse aus dem Lesepult, die nicht in Besitzerfolge und Export gehören
/// (Kirchenbücher, und wer in den übrigen Fundstellen keinen Besitz belegt). Statt der Ansicht
/// `lesepult_ereignisse_daneben` in der Projektdatei: Die kennt nur einen Teil der Rollen.
pub(crate) fn ereignisse_daneben() -> String {
    format!(
        "SELECT ec.event_id FROM event_citations ec \
         JOIN lesepult_eintraege l ON l.citation_id = ec.citation_id \
         JOIN events e ON e.id = ec.event_id WHERE l.zaehlt = 0 OR e.typ NOT IN {}",
        besitzrollen_sql()
    )
}

/// Belegt eine Nennung mit dieser Rolle das Haus in Besitzerfolge und Export?
pub fn belegt_haus(rolle: &str) -> bool {
    BESITZROLLEN.contains(&rolle)
}

fn ist_uebergang(rolle: &str) -> bool {
    rolle == EINTRITT || rolle == AUSTRITT
}

/// Eine Nennung als Beleg für einen Besitzer.
#[derive(Debug, Clone, PartialEq)]
pub struct Beleg {
    pub ereignis_id: i64,
    pub fundstelle_id: i64,
    pub quelle_id: i64,
    /// Signatur der Quelle, sonst ihr Titel.
    pub quelle: String,
    pub angabe: String,
    pub rolle: String,
    pub jahr: Option<i32>,
    /// Hausnummer einer anderen Zählung, etwa „Nr. 179 ½ (Zählung 1796)“.
    pub als: Option<String>,
    pub name_original: Option<String>,
    pub pruefstand: crate::Pruefstand,
    /// Zeitraum der Quelle.
    pub(crate) zeitraum: Option<(i32, i32)>,
    /// Aus dem Lesepult, und dort ist an der Fundstelle noch etwas offen.
    pub lesepult_offen: bool,
}

/// Ein Eintrag der fortlaufenden Besitzerfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct Besitzer {
    pub name: String,
    pub person_ids: Vec<i64>,
    pub berufe: Vec<String>,
    /// Frühestes Jahr eines Eintritts.
    pub ab: Option<i32>,
    /// Spätestes Jahr eines Austritts.
    pub bis: Option<i32>,
    /// Kleinstes und größtes Jahr der übrigen Nennungen, nur wie in der Quelle angegeben.
    pub genannt: Option<(i32, i32)>,
    /// Frühestes `von` und spätestes `bis` der Quellen mit Belegen.
    pub zeitraum_quellen: Option<(i32, i32)>,
    pub belege: Vec<Beleg>,
    /// Gleichzeitig mit dem vorigen Eintrag Besitzer („und“): dieselbe Stufe.
    pub gemeinsam: bool,
    /// Erster Eintrag einer Stufe, die ausdrücklich als Nachfolger genannt ist („nun“, neue
    /// Zeile nach einer Gebäudezeile); ein Jahr steht dafür nicht in der Quelle.
    pub nachfolger: bool,
    /// Mindestens ein Beleg zählt. Sonst stammen auch die Jahre aus Unsicherem.
    pub gesichert: bool,
}

impl Besitzer {
    /// Jahre und Zeitraum aus den Belegen, die zählen; gibt es keinen, aus allen.
    fn zeiten_bestimmen(&mut self) {
        self.gesichert = self.belege.iter().any(|b| b.pruefstand.zaehlt());
        (self.ab, self.bis, self.genannt, self.zeitraum_quellen) = (None, None, None, None);
        for b in &self.belege {
            if self.gesichert && !b.pruefstand.zaehlt() {
                continue;
            }
            match b.rolle.as_str() {
                EINTRITT => self.ab = kleiner(self.ab, b.jahr),
                AUSTRITT => self.bis = groesser(self.bis, b.jahr),
                _ => self.genannt = spanne(self.genannt, b.jahr.map(|j| (j, j))),
            }
            self.zeitraum_quellen = spanne(self.zeitraum_quellen, b.zeitraum);
        }
    }
}

/// Die Folge in Stufen: gemeinsame Besitzer bilden eine Stufe.
pub fn stufen(folge: &[Besitzer]) -> Vec<&[Besitzer]> {
    let mut aus = Vec::new();
    let mut anfang = 0;
    for i in 1..=folge.len() {
        if i == folge.len() || !folge[i].gemeinsam {
            if i > anfang {
                aus.push(&folge[anfang..i]);
            }
            anfang = i;
        }
    }
    aus
}

/// Eine Person beim Aufbau der Folge.
struct Knoten {
    besitzer: Besitzer,
    /// Vereinfachter Vor- und Nachname.
    schluessel: (String, String),
    /// Position der ersten Nennung (Gleichstand) und der ersten Nicht-Übergangs-Nennung (Name).
    erstes: usize,
    name_von: Option<usize>,
    /// Position jedes Belegs, für die Reihenfolge beim Zusammenfassen.
    positionen: Vec<usize>,
    /// In einer Fundstelle ausdrücklich als Nachfolger genannt.
    nachfolger: bool,
}

impl Knoten {
    /// Vorrang in der Folge: Eintritt-Jahr, sonst frühestes Jahr, sonst frühestes `von`.
    fn vorrang(&self) -> (i32, usize) {
        let b = &self.besitzer;
        let jahr =
            b.ab.or(b.genannt.map(|g| g.0))
                .or(b.zeitraum_quellen.map(|z| z.0))
                .unwrap_or(i32::MAX);
        (jahr, self.erstes)
    }

    fn aufnehmen(&mut self, anderer: Knoten) {
        let a = &mut self.besitzer;
        let b = anderer.besitzer;
        if anderer.name_von.is_some()
            && (self.name_von.is_none() || anderer.name_von < self.name_von)
        {
            a.name = b.name;
            self.name_von = anderer.name_von;
        }
        for id in b.person_ids {
            if !a.person_ids.contains(&id) {
                a.person_ids.push(id);
            }
        }
        for beruf in b.berufe {
            if !a.berufe.contains(&beruf) {
                a.berufe.push(beruf);
            }
        }
        let mut belege: Vec<(usize, Beleg)> = self
            .positionen
            .drain(..)
            .zip(a.belege.drain(..))
            .chain(anderer.positionen.into_iter().zip(b.belege))
            .collect();
        belege.sort_by_key(|(i, _)| *i);
        (self.positionen, a.belege) = belege.into_iter().unzip();
        a.zeiten_bestimmen();
        self.erstes = self.erstes.min(anderer.erstes);
        self.nachfolger |= anderer.nachfolger;
    }
}

fn wurzel(w: &mut [usize], i: usize) -> usize {
    let mut i = i;
    while w[i] != i {
        w[i] = w[w[i]];
        i = w[i];
    }
    i
}

fn kleiner(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        _ => a.or(b),
    }
}

fn groesser(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        _ => a.or(b),
    }
}

fn spanne(a: Option<(i32, i32)>, b: Option<(i32, i32)>) -> Option<(i32, i32)> {
    match (a, b) {
        (Some(x), Some(y)) => Some((x.0.min(y.0), x.1.max(y.1))),
        _ => a.or(b),
    }
}

impl HausAnsicht {
    /// Fortlaufende Besitzerfolge über alle Quellen dieser Ansicht.
    ///
    /// Die Reihenfolge kommt aus der Folge der Namen innerhalb einer Fundstelle
    /// („X nun Y“), sonst aus den Jahren in den Quellen; benachbarte Einträge mit
    /// gleichem vereinfachtem Namen werden zusammengefasst. Gemeinsam genannte Besitzer
    /// („X und Y“) bilden eine Stufe (siehe `stufen`); ihre Nachfolger folgen der ganzen Stufe.
    pub fn besitzerfolge(&self) -> Vec<Besitzer> {
        let mut knoten: Vec<Knoten> = Vec::new();
        let mut index: HashMap<i64, usize> = HashMap::new();
        let mut kanten: HashSet<(usize, usize)> = HashSet::new();
        // gemeinsam genannte Personen (Knoten-Paare)
        let mut gemeinsam: Vec<(usize, usize)> = Vec::new();
        let mut pos = 0usize;
        for q in &self.quellen {
            let quelle = q
                .quelle
                .signatur
                .clone()
                .unwrap_or_else(|| q.quelle.titel.clone());
            let zeitraum = match (q.quelle.von, q.quelle.bis) {
                (None, None) => None,
                (v, b) => Some((v.or(b).unwrap_or_default(), b.or(v).unwrap_or_default())),
            };
            // Wer in einem Haus wohnt oder getauft wird, muss es nicht besitzen; wer dort
            // Besitz belegt, zählt mit, ob die Quelle hier oder im Lesepult bearbeitet wird
            for f in q.fundstellen.iter().filter(|f| f.zaehlt()) {
                let genannt = f
                    .nennungen
                    .iter()
                    .filter(|n| f.lesepult.is_none() || belegt_haus(&n.rolle));
                // die vorige und die laufende Stufe dieser Fundstelle
                let mut davor: Vec<usize> = Vec::new();
                let mut stufe: Vec<usize> = Vec::new();
                for n in genannt {
                    let k = *index.entry(n.person_id).or_insert_with(|| {
                        knoten.push(Knoten {
                            besitzer: Besitzer {
                                name: n.name(),
                                person_ids: vec![n.person_id],
                                berufe: Vec::new(),
                                ab: None,
                                bis: None,
                                genannt: None,
                                zeitraum_quellen: None,
                                belege: Vec::new(),
                                gemeinsam: false,
                                nachfolger: false,
                                gesichert: false,
                            },
                            schluessel: (schluessel(&n.vorname), schluessel(&n.nachname)),
                            erstes: pos,
                            name_von: None,
                            positionen: Vec::new(),
                            nachfolger: false,
                        });
                        knoten.len() - 1
                    });
                    let kn = &mut knoten[k];
                    let b = &mut kn.besitzer;
                    if !ist_uebergang(&n.rolle) && kn.name_von.is_none() {
                        b.name = n.name();
                        kn.name_von = Some(pos);
                    }
                    if let Some(beruf) = &n.beruf
                        && !b.berufe.contains(beruf)
                    {
                        b.berufe.push(beruf.clone());
                    }
                    b.belege.push(Beleg {
                        ereignis_id: n.ereignis_id,
                        fundstelle_id: f.id,
                        quelle_id: q.quelle.id,
                        quelle: quelle.clone(),
                        angabe: f.angabe.clone(),
                        rolle: n.rolle.clone(),
                        jahr: n.jahr,
                        als: q.als.clone(),
                        name_original: n.name_original.clone(),
                        pruefstand: f.pruefstand,
                        zeitraum,
                        lesepult_offen: f.lesepult_offen(),
                    });
                    b.zeiten_bestimmen();
                    kn.positionen.push(pos);
                    pos += 1;
                    if ist_uebergang(&n.rolle) {
                        continue;
                    }
                    if stufe.contains(&k) {
                        continue;
                    }
                    match (n.folge, stufe.last()) {
                        (Some(Folge::Gemeinsam), Some(&v)) => {
                            gemeinsam.push((v, k));
                            stufe.push(k);
                        }
                        _ => {
                            if n.folge == Some(Folge::Nachfolger) && !stufe.is_empty() {
                                kn.nachfolger = true;
                            }
                            if !stufe.is_empty() {
                                davor = std::mem::take(&mut stufe);
                            }
                            stufe.push(k);
                            for &v in &davor {
                                if v != k {
                                    kanten.insert((v, k));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Stufen: gemeinsam genannte Personen gehören zusammen
        let mut w: Vec<usize> = (0..knoten.len()).collect();
        for &(a, b) in &gemeinsam {
            let (ra, rb) = (wurzel(&mut w, a), wurzel(&mut w, b));
            if ra != rb {
                w[rb.max(ra)] = ra.min(rb);
            }
        }
        let gruppe: Vec<usize> = (0..knoten.len()).map(|i| wurzel(&mut w, i)).collect();
        let mut glieder: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, g) in gruppe.iter().enumerate() {
            glieder.entry(*g).or_default().push(i);
        }
        let mut gruppen: Vec<usize> = glieder.keys().copied().collect();
        gruppen.sort_unstable();
        let vorrang = |g: usize| {
            glieder[&g]
                .iter()
                .map(|&i| knoten[i].vorrang())
                .min()
                .unwrap_or((i32::MAX, usize::MAX))
        };
        let g_kanten: HashSet<(usize, usize)> = kanten
            .iter()
            .map(|&(a, b)| (gruppe[a], gruppe[b]))
            .filter(|(a, b)| a != b)
            .collect();

        // Kahn mit Vorrang; bei Zyklen den kleinsten Vorrang unter den übrigen
        let mut eingang: HashMap<usize, usize> = gruppen.iter().map(|g| (*g, 0)).collect();
        for &(_, b) in &g_kanten {
            *eingang.entry(b).or_default() += 1;
        }
        let mut offen: HashSet<usize> = gruppen.iter().copied().collect();
        let mut reihe: Vec<usize> = Vec::with_capacity(gruppen.len());
        for _ in 0..gruppen.len() {
            let waehlen = |nur_frei: bool| {
                gruppen
                    .iter()
                    .copied()
                    .filter(|g| offen.contains(g) && (!nur_frei || eingang[g] == 0))
                    .min_by_key(|g| vorrang(*g))
            };
            let Some(g) = waehlen(true).or_else(|| waehlen(false)) else {
                break;
            };
            offen.remove(&g);
            reihe.push(g);
            for &(a, b) in &g_kanten {
                if a == g
                    && offen.contains(&b)
                    && let Some(e) = eingang.get_mut(&b)
                {
                    *e = e.saturating_sub(1);
                }
            }
        }

        let mut alle: Vec<Option<Knoten>> = knoten.into_iter().map(Some).collect();
        let mut folge: Vec<Vec<Knoten>> = Vec::new();
        for g in reihe {
            let mut ids = glieder[&g].clone();
            ids.sort_by_key(|&i| alle[i].as_ref().map_or(usize::MAX, |k| k.erstes));
            // innerhalb der Stufe gleiche Namen zusammenfassen
            let mut stufe: Vec<Knoten> = Vec::new();
            for i in ids {
                let Some(k) = alle[i].take() else { continue };
                match stufe.iter_mut().find(|x| x.schluessel == k.schluessel) {
                    Some(x) => x.aufnehmen(k),
                    None => stufe.push(k),
                }
            }
            match folge.last_mut() {
                // benachbarte Einzelne mit gleichem Namen: eine Zeile
                Some(letzte)
                    if letzte.len() == 1
                        && stufe.len() == 1
                        && letzte[0].schluessel == stufe[0].schluessel =>
                {
                    let k = stufe.remove(0);
                    letzte[0].aufnehmen(k);
                }
                _ => folge.push(stufe),
            }
        }
        let mut aus = Vec::new();
        for (s, stufe) in folge.into_iter().enumerate() {
            let nachfolger = s > 0 && stufe.iter().any(|k| k.nachfolger);
            for (i, k) in stufe.into_iter().enumerate() {
                let mut b = k.besitzer;
                b.gemeinsam = i > 0;
                b.nachfolger = i == 0 && nachfolger;
                aus.push(b);
            }
        }
        aus
    }
}

#[cfg(test)]
mod tests {
    use crate::folge;
    use crate::*;

    fn quelle(sig: &str, von: i32, bis: i32) -> NeueQuelle {
        NeueQuelle {
            titel: format!("Brandkataster {sig}"),
            typ: None,
            signatur: Some(sig.into()),
            archiv: None,
            von: Some(von),
            bis: Some(bis),
            bearbeitung: None,
        }
    }

    fn nennung(rolle: &str, vor: &str, nach: &str, jahr: Option<i32>) -> ErfassteNennung {
        ErfassteNennung {
            rolle: rolle.into(),
            vorname: vor.into(),
            nachname: nach.into(),
            jahr,
            ..Default::default()
        }
    }

    fn fund(p: &mut Projekt, q: QuelleId, haus: &str, n: Vec<ErfassteNennung>) {
        p.fundstelle_speichern(
            None,
            &Erfassung {
                quelle: q.0,
                angabe: format!("Nr. {haus}"),
                haus: haus.into(),
                nennungen: n,
                ..Default::default()
            },
        )
        .unwrap();
    }

    fn projekt() -> (tempfile::TempDir, Projekt, [QuelleId; 3]) {
        let d = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&d.path().join("f.hausgeschichte")).unwrap();
        let q = p
            .transaktion(|s| {
                Ok([
                    s.quelle_anlegen(&quelle("B VII 1", 1796, 1817))?,
                    s.quelle_anlegen(&quelle("B VII 4", 1817, 1871))?,
                    s.quelle_anlegen(&quelle("B VII 5", 1821, 1840))?,
                ])
            })
            .unwrap();
        (d, p, q)
    }

    fn namen(f: &[Besitzer]) -> Vec<&str> {
        f.iter().map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn folge_ueber_alle_quellen() {
        let (_d, mut p, [b1, b4, b5]) = projekt();
        fund(
            &mut p,
            b4,
            "10",
            vec![
                nennung("Besitzer", "Georg", "Kilian", None),
                nennung("Besitzer", "Peter", "Bauer", None),
                nennung("Besitzer", "Anna", "Bauer", None),
            ],
        );
        fund(
            &mut p,
            b1,
            "10",
            vec![
                nennung("Besitzer", "Hans", "Graus", None),
                nennung("Besitzer", "Jörg", "Kilian", None),
            ],
        );
        fund(
            &mut p,
            b5,
            "10",
            vec![
                nennung("Besitzer", "Peter", "Bauer", None),
                nennung("Eintritt", "Peter", "Bauer", Some(1828)),
                nennung("Austritt", "Georg", "Kilian", Some(1828)),
            ],
        );
        let h = p.haus_ansicht("10").unwrap().unwrap();
        let f = h.besitzerfolge();
        assert_eq!(
            namen(&f),
            ["Hans Graus", "Jörg Kilian", "Peter Bauer", "Anna Bauer"]
        );
        let kilian = &f[1];
        assert_eq!(
            kilian.belege.len(),
            3,
            "B VII 1, B VII 4, Austritt in B VII 5"
        );
        assert_eq!(kilian.bis, Some(1828));
        assert_eq!(kilian.ab, None);
        let bauer = &f[2];
        assert_eq!(bauer.ab, Some(1828));
        let quellen: Vec<&str> = bauer.belege.iter().map(|b| b.quelle.as_str()).collect();
        assert_eq!(quellen, ["B VII 4", "B VII 5", "B VII 5"]);
        assert_eq!(f[0].zeitraum_quellen, Some((1796, 1817)));
        assert_eq!(
            f[3].genannt, None,
            "kein Jahr in der Quelle, keine Schätzung"
        );
    }

    #[test]
    fn ueber_die_zaehlungen_hinweg() {
        let (_d, mut p, [b1, b4, _]) = projekt();
        // nacheinander anlegen: quelle_verschieben räumt Zählungen ohne Quelle und Haus weg
        let alt = p
            .zaehlung_anlegen("Zählung 1796", Some(1796), Some(1817))
            .unwrap();
        p.quelle_verschieben(b1.0, alt).unwrap();
        let neu = p
            .zaehlung_anlegen("Zählung 1817", Some(1817), None)
            .unwrap();
        p.quelle_verschieben(b4.0, neu).unwrap();
        fund(
            &mut p,
            b1,
            "179 ½",
            vec![
                nennung("Besitzer", "Michel", "Goldstein", None),
                nennung("Besitzer", "Johann", "Seubert", Some(1810)),
            ],
        );
        fund(
            &mut p,
            b4,
            "180",
            vec![
                nennung("Besitzer", "Johann", "Seubert", None),
                nennung("Besitzer", "Kaspar", "Seubert", None),
            ],
        );
        let a = p.haus_id(alt, "179 ½").unwrap().unwrap();
        let n = p.haus_id(neu, "180").unwrap().unwrap();
        p.zuordnung_setzen(a, n, ZuordnungsStatus::Sicher, None)
            .unwrap();
        let h = p.haus_ansicht_in(neu, "180").unwrap().unwrap();
        let f = h.besitzerfolge();
        assert_eq!(
            namen(&f),
            ["Michel Goldstein", "Johann Seubert", "Kaspar Seubert"]
        );
        let seubert = &f[1];
        assert_eq!(
            seubert.person_ids.len(),
            2,
            "gleicher Name in beiden Zählungen, eine Zeile"
        );
        assert_eq!(seubert.genannt, Some((1810, 1810)));
        assert_eq!(
            seubert.belege[0].als.as_deref(),
            Some("Nr. 179 ½ (Zählung 1796)")
        );
    }

    #[test]
    fn gleicher_name_nicht_benachbart_bleibt_getrennt() {
        let (_d, mut p, [b1, _, _]) = projekt();
        fund(
            &mut p,
            b1,
            "12",
            vec![
                nennung("Besitzer", "Hans", "Bauer", Some(1796)),
                nennung("Besitzer", "Georg", "Lang", Some(1800)),
            ],
        );
        fund(
            &mut p,
            b1,
            "12",
            vec![nennung("Besitzer", "Hans", "Bauer", Some(1812))],
        );
        let f = p.haus_ansicht("12").unwrap().unwrap().besitzerfolge();
        // dieselbe Person-ID (Import fasst gleiche Namen im Haus zusammen): eine Zeile
        assert_eq!(namen(&f), ["Hans Bauer", "Georg Lang"]);
        assert_eq!(f[0].genannt, Some((1796, 1812)));
    }

    /// Haus 108 (B VII 4): Hepp und Miltenberger, nun Reusner und Scheiner, dann Haas.
    #[test]
    fn gemeinsame_besitzer_als_eine_stufe() {
        let (_d, mut p, [_, b4, _]) = projekt();
        let mit = |rolle, vor, nach, folge| ErfassteNennung {
            folge,
            ..nennung(rolle, vor, nach, None)
        };
        fund(
            &mut p,
            b4,
            "108",
            vec![
                mit("Besitzer", "Joseph", "Hepp", None),
                mit("Besitzer", "Joseph", "Miltenberger", Some(Folge::Gemeinsam)),
                mit("Besitzer", "Adam", "Reusner", Some(Folge::Nachfolger)),
                mit("Besitzer", "Johann", "Scheiner", Some(Folge::Gemeinsam)),
                mit("Besitzer", "Anton", "Haas", None),
            ],
        );
        let f = p.haus_ansicht("108").unwrap().unwrap().besitzerfolge();
        let stufen: Vec<Vec<&str>> = folge::stufen(&f)
            .iter()
            .map(|s| s.iter().map(|b| b.name.as_str()).collect())
            .collect();
        assert_eq!(
            stufen,
            [
                vec!["Joseph Hepp", "Joseph Miltenberger"],
                vec!["Adam Reusner", "Johann Scheiner"],
                vec!["Anton Haas"],
            ]
        );
        assert!(!f[0].nachfolger && !f[0].gemeinsam);
        assert!(f[1].gemeinsam);
        assert!(f[2].nachfolger, "„nun“: ausdrücklich Nachfolger");
        assert!(
            !f[4].nachfolger,
            "ohne Verbindungswort: nur nach der Reihenfolge"
        );
    }

    /// Eine Stufe aus einer Quelle hält auch, wenn eine andere Quelle nur einen der beiden nennt.
    #[test]
    fn stufe_ueber_quellen() {
        let (_d, mut p, [b1, b4, _]) = projekt();
        let mit = |vor, nach, folge| ErfassteNennung {
            folge,
            ..nennung("Besitzer", vor, nach, None)
        };
        fund(
            &mut p,
            b1,
            "7",
            vec![mit("Georg", "Kunz", None), mit("Peter", "Rein", None)],
        );
        fund(
            &mut p,
            b4,
            "7",
            vec![
                mit("Peter", "Rein", None),
                mit("Anna", "Rein", Some(Folge::Gemeinsam)),
                mit("Kaspar", "Lang", None),
            ],
        );
        let f = p.haus_ansicht("7").unwrap().unwrap().besitzerfolge();
        let stufen: Vec<Vec<&str>> = folge::stufen(&f)
            .iter()
            .map(|s| s.iter().map(|b| b.name.as_str()).collect())
            .collect();
        assert_eq!(
            stufen,
            [
                vec!["Georg Kunz"],
                vec!["Peter Rein", "Anna Rein"],
                vec!["Kaspar Lang"]
            ]
        );
    }
}
