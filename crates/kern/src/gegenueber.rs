//! Personen nebeneinander: je Merkmal (Name, Haus, Beruf …), was zu den anderen passt und was
//! nicht. Dazu die schon entschiedenen Fälle. Ein Hinweis, keine Entscheidung.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::personen::aehnlich;
use crate::ueber_haeuser::{GENERATION, HausKennung, KandidatPerson, PersonVerweis, Zeitraum};
use crate::umfeld::umfelder;
use crate::zaehlungen::{ZuordnungsStatus, schluessel};
use crate::zusatz::{Generation, alt_und_jung, generationen};
use crate::{Projekt, Result};

/// Eine Zeile des Vergleichs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merkmal {
    Name,
    Haus,
    Beruf,
    Ehe,
    Genannt,
    Familie,
}

impl Merkmal {
    pub const ALLE: [Merkmal; 6] = [
        Merkmal::Name,
        Merkmal::Haus,
        Merkmal::Beruf,
        Merkmal::Ehe,
        Merkmal::Genannt,
        Merkmal::Familie,
    ];

    pub fn titel(self) -> &'static str {
        match self {
            Merkmal::Name => tr!("Name", "Name"),
            Merkmal::Haus => tr!("Haus", "House"),
            Merkmal::Beruf => tr!("Beruf", "Occupation"),
            Merkmal::Ehe => tr!("Ehe mit", "Marriage to"),
            Merkmal::Genannt => tr!("Genannt", "Mentioned"),
            Merkmal::Familie => tr!("Familie", "Family"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zeichen {
    Passt,
    PasstNicht,
    /// Eine Seite sagt dazu nichts.
    Ohne,
}

/// Eine Angabe einer Person im Vergleich.
#[derive(Debug, Clone, PartialEq)]
pub struct Zelle {
    /// Leer, wenn nichts bekannt ist.
    pub werte: Vec<String>,
    pub zeichen: Zeichen,
    /// Warum es (nicht) passt; oft leer.
    pub grund: String,
}

/// Warum zwei Personen nicht als dieselbe bestätigt werden können.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hindernis {
    Verschieden,
    VaterSohn,
    AltJung,
}

struct Spalte {
    /// (Vorname, Nachname)
    name: (String, String),
    generation: Option<Generation>,
    /// Häuser, die eine Quelle nennt; was das Lesepult erschlossen hat, belegt nichts.
    belegt: HashSet<i64>,
    vater: Option<i64>,
}

/// Mehrere Personen nebeneinander.
pub struct Gegenueber {
    pub personen: Vec<KandidatPerson>,
    spalten: Vec<Spalte>,
    zuordnungen: HashMap<(i64, i64), ZuordnungsStatus>,
    verschieden: HashSet<(i64, i64)>,
}

/// Als verschieden entschiedene Personen, meist gleichen Namens.
#[derive(Debug, Clone, PartialEq)]
pub struct Verschiedene {
    pub personen: Vec<PersonVerweis>,
}

fn paar(a: i64, b: i64) -> (i64, i64) {
    (a.min(b), a.max(b))
}

/// Jahre zwischen zwei Zeiträumen, 0 bei Überschneidung.
fn luecke(a: Zeitraum, b: Zeitraum) -> i32 {
    (a.von.max(b.von) - a.bis.min(b.bis)).max(0)
}

impl Gegenueber {
    fn haus_passt(&self, i: usize, j: usize) -> Option<(bool, &'static str)> {
        let haeuser = |k: usize| -> Vec<&HausKennung> {
            let da = self.personen[k].haeuser.iter();
            da.filter(|h| self.spalten[k].belegt.contains(&h.haus_id))
                .collect()
        };
        let (a, b) = (haeuser(i), haeuser(j));
        let mut wohl = false;
        let mut andere = false;
        for x in &a {
            for y in &b {
                if x.haus_id == y.haus_id {
                    return Some((true, ""));
                }
                match self.zuordnungen.get(&paar(x.haus_id, y.haus_id)) {
                    Some(ZuordnungsStatus::Sicher) => {
                        return Some((
                            true,
                            tr!(
                                "gleiches Haus, andere Zählung",
                                "same house, other numbering"
                            ),
                        ));
                    }
                    Some(_) => wohl = true,
                    None => andere |= x.zaehlung_id == y.zaehlung_id,
                }
            }
        }
        if wohl {
            return Some((
                true,
                tr!(
                    "wohl gleiches Haus, andere Zählung",
                    "probably the same house, other numbering"
                ),
            ));
        }
        andere.then_some((false, tr!("anderes Haus", "different house")))
    }

    fn name_passt(&self, i: usize, j: usize) -> Option<(bool, &'static str)> {
        let (a, b) = (&self.spalten[i], &self.spalten[j]);
        Some(if alt_und_jung(a.generation, b.generation) {
            (
                false,
                tr!(
                    "„alt“ und „jung“ sind zwei Personen",
                    "“alt” (elder) and “jung” (younger) are two persons"
                ),
            )
        } else if a.name == b.name {
            (true, "")
        } else if aehnlich(&a.name, &b.name)
            || (schluessel(&a.name.0), schluessel(&a.name.1))
                == (schluessel(&b.name.0), schluessel(&b.name.1))
        {
            (false, tr!("andere Schreibweise", "different spelling"))
        } else {
            (false, tr!("anderer Name", "different name"))
        })
    }

    /// Passt das Merkmal zwischen zwei Personen, und warum? `None`: nichts bekannt.
    fn passt(&self, m: Merkmal, i: usize, j: usize) -> Option<(bool, String)> {
        let (a, b) = (&self.personen[i], &self.personen[j]);
        let mit = |p: bool, nein: &str| (p, if p { String::new() } else { nein.to_string() });
        match m {
            Merkmal::Name => self.name_passt(i, j).map(|(p, g)| (p, g.to_string())),
            Merkmal::Haus => self.haus_passt(i, j).map(|(p, g)| (p, g.to_string())),
            Merkmal::Beruf => a
                .umfeld
                .beruf_passt(&b.umfeld)
                .map(|p| mit(p, tr!("anderer Beruf", "different occupation"))),
            Merkmal::Ehe => a
                .umfeld
                .ehe_passt(&b.umfeld)
                .map(|p| mit(p, tr!("andere Ehe", "different marriage"))),
            Merkmal::Familie => a
                .umfeld
                .familie_passt(&b.umfeld)
                .map(|p| mit(p, tr!("andere Eltern", "different parents"))),
            Merkmal::Genannt => {
                let jahre = luecke(a.zeitraum?, b.zeitraum?);
                let grund = match jahre {
                    0 => String::new(),
                    1 => tr!("1 Jahr dazwischen", "1 year between").into(),
                    n => trf!("{n} Jahre dazwischen", "{n} years between"),
                };
                Some((jahre <= GENERATION, grund))
            }
        }
    }

    fn werte(&self, m: Merkmal, i: usize) -> Vec<String> {
        let p = &self.personen[i];
        let u = &p.umfeld;
        match m {
            Merkmal::Name => vec![match self.spalten[i].generation {
                Some(Generation::Alt) => trf!("{} (alt)", "{} (alt, elder)", p.name),
                Some(Generation::Jung) => trf!("{} (jung)", "{} (jung, younger)", p.name),
                None => p.name.clone(),
            }],
            Merkmal::Haus => p
                .haeuser
                .iter()
                .map(|h| {
                    if self.spalten[i].belegt.contains(&h.haus_id) {
                        h.bezeichnung()
                    } else {
                        trf!("{} (vermutet)", "{} (presumed)", h.bezeichnung())
                    }
                })
                .collect(),
            Merkmal::Beruf => u.berufe.clone(),
            Merkmal::Ehe => u.ehepartner(),
            Merkmal::Genannt => p.zeitraum.map(|z| z.als_text()).into_iter().collect(),
            Merkmal::Familie => {
                let vater = u.vater().map(|v| trf!("Vater {v}", "Father {v}"));
                let mutter = u.mutter().map(|v| trf!("Mutter {v}", "Mother {v}"));
                let kinder = u.kinder();
                let kinder = match kinder.as_slice() {
                    [] => None,
                    [k] => Some(trf!("Kind {k}", "Child {k}")),
                    k => Some(trf!("Kinder {}", "Children {}", k.join(", "))),
                };
                [vater, mutter, kinder].into_iter().flatten().collect()
            }
        }
    }

    /// Die Angabe der Person `i`, verglichen mit den Personen `mit` (Stellen in `personen`).
    /// Bei mehreren zählt die Mehrheit, Gleichstand passt.
    pub fn zelle(&self, m: Merkmal, i: usize, mit: &[usize]) -> Zelle {
        let urteile: Vec<(bool, String)> = mit
            .iter()
            .filter(|j| **j != i)
            .filter_map(|j| self.passt(m, i, *j))
            .collect();
        let ja = urteile.iter().filter(|u| u.0).count();
        let zeichen = match (ja, urteile.len() - ja) {
            (0, 0) => Zeichen::Ohne,
            (ja, nein) if nein > ja => Zeichen::PasstNicht,
            _ => Zeichen::Passt,
        };
        let grund = urteile
            .into_iter()
            .find(|u| u.0 == (zeichen == Zeichen::Passt) && !u.1.is_empty())
            .map(|u| u.1)
            .unwrap_or_default();
        Zelle {
            werte: self.werte(m, i),
            zeichen,
            grund,
        }
    }

    /// Trägt die Person den Zusatz „alt“?
    pub fn alt(&self, id: i64) -> bool {
        self.generation(id) == Some(Generation::Alt)
    }

    /// Ist der eine „alt“, der andere „jung“?
    pub fn alt_jung(&self, a: i64, b: i64) -> bool {
        alt_und_jung(self.generation(a), self.generation(b))
    }

    fn generation(&self, id: i64) -> Option<Generation> {
        let i = self.personen.iter().position(|p| p.id == id)?;
        self.spalten[i].generation
    }

    /// Paare unter diesen Personen, die nicht dieselbe Person sein können.
    pub fn hindernisse(&self, ids: &[i64]) -> Vec<(Hindernis, i64, i64)> {
        let wer: Vec<usize> = (0..self.personen.len())
            .filter(|i| ids.contains(&self.personen[*i].id))
            .collect();
        let mut aus = Vec::new();
        for (n, &i) in wer.iter().enumerate() {
            for &j in &wer[n + 1..] {
                let (a, b) = (self.personen[i].id, self.personen[j].id);
                let (x, y) = (&self.spalten[i], &self.spalten[j]);
                let was = if x.vater == Some(b) || y.vater == Some(a) {
                    Hindernis::VaterSohn
                } else if alt_und_jung(x.generation, y.generation) {
                    Hindernis::AltJung
                } else if self.verschieden.contains(&paar(a, b)) {
                    Hindernis::Verschieden
                } else {
                    continue;
                };
                aus.push((was, a, b));
            }
        }
        aus
    }

    /// Ist unter diesen Personen ein Paar als verschieden markiert?
    pub fn hat_verschiedene(&self, ids: &[i64]) -> bool {
        self.verschieden
            .iter()
            .any(|(a, b)| ids.contains(a) && ids.contains(b))
    }
}

fn verschiedene_paare(conn: &Connection) -> Result<HashSet<(i64, i64)>> {
    Ok(conn
        .prepare("SELECT a, b FROM personen_verschieden")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Siehe [`Projekt::verschieden_aufheben`].
pub(crate) fn verschieden_aufheben_in(s: &crate::Schreiber, personen: &[i64]) -> Result<()> {
    for (i, a) in personen.iter().enumerate() {
        for b in &personen[i + 1..] {
            let (a, b) = paar(*a, *b);
            s.tx.execute(
                "DELETE FROM personen_verschieden WHERE a = ?1 AND b = ?2",
                params![a, b],
            )?;
        }
    }
    Ok(())
}

impl Projekt {
    /// Stellt diese Personen nebeneinander, in der gegebenen Reihenfolge. Wen es nicht (mehr)
    /// gibt, der fehlt.
    pub fn gegenueber(&self, ids: &[i64]) -> Result<Gegenueber> {
        let gens = generationen(&self.conn)?;
        let mut umfeld = umfelder(&self.conn)?;
        let mut zuordnungen = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT haus_id, ziel_id, status FROM haus_zuordnungen WHERE status != 'abgelehnt'",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let status = match z.get::<_, String>(2)?.as_str() {
                "sicher" => ZuordnungsStatus::Sicher,
                _ => ZuordnungsStatus::Vorschlag,
            };
            zuordnungen.insert(paar(z.get(0)?, z.get(1)?), status);
        }
        let mut aus = Gegenueber {
            personen: Vec::new(),
            spalten: Vec::new(),
            zuordnungen,
            verschieden: verschiedene_paare(&self.conn)?,
        };
        for &id in ids {
            let kopf: Option<(String, String, Option<i64>)> = self
                .conn
                .query_row(
                    "SELECT vorname, nachname, vater_id FROM persons WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((vor, nach, vater)) = kopf else {
                continue;
            };
            let mut k = KandidatPerson {
                id,
                name: format!("{vor} {nach}").trim().to_string(),
                haeuser: Vec::new(),
                rollen: Vec::new(),
                quellen: Vec::new(),
                zeitraum: None,
                umfeld: umfeld.remove(&id).unwrap_or_default(),
            };
            let mut belegt = HashSet::new();
            let mut stmt = self.conn.prepare_cached(
                "SELECT h.id, h.zaehlung_id, z.name, h.hausnummer, e.typ, e.jahr, \
                 coalesce(s.signatur, s.titel), s.von, s.bis, coalesce(l.haus_vermutet, 0) \
                 FROM events e LEFT JOIN houses h ON h.id = e.haus_id \
                 LEFT JOIN zaehlungen z ON z.id = h.zaehlung_id \
                 JOIN event_citations ec ON ec.event_id = e.id \
                 JOIN citations c ON c.id = ec.citation_id JOIN sources s ON s.id = c.source_id \
                 LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
                 WHERE e.person_id = ?1 ORDER BY s.von, s.id, c.zeilen_von, e.id",
            )?;
            let mut zeilen = stmt.query([id])?;
            while let Some(z) = zeilen.next()? {
                if let Some(haus_id) = z.get::<_, Option<i64>>(0)? {
                    let haus = HausKennung {
                        haus_id,
                        zaehlung_id: z.get(1)?,
                        zaehlung: z.get(2)?,
                        nr: z.get(3)?,
                    };
                    if !z.get::<_, bool>(9)? {
                        belegt.insert(haus_id);
                    }
                    if !k.haeuser.contains(&haus) {
                        k.haeuser.push(haus);
                    }
                }
                let (rolle, quelle): (String, String) = (z.get(4)?, z.get(6)?);
                if !k.rollen.contains(&rolle) {
                    k.rollen.push(rolle);
                }
                if !k.quellen.contains(&quelle) {
                    k.quellen.push(quelle);
                }
                let (von, bis): (Option<i32>, Option<i32>) = (z.get(7)?, z.get(8)?);
                let zeit = match (z.get::<_, Option<i32>>(5)?, von.or(bis), bis.or(von)) {
                    (Some(j), _, _) => Some(Zeitraum {
                        von: j,
                        bis: j,
                        nur_quellen: false,
                    }),
                    (None, Some(von), Some(bis)) => Some(Zeitraum {
                        von,
                        bis,
                        nur_quellen: true,
                    }),
                    _ => None,
                };
                k.zeitraum = Zeitraum::vereinen(k.zeitraum, zeit);
            }
            aus.personen.push(k);
            aus.spalten.push(Spalte {
                name: (vor, nach),
                generation: gens.get(&id).copied(),
                belegt,
                vater,
            });
        }
        Ok(aus)
    }

    /// Personen, in denen eine andere aufgegangen ist und die in mehreren Häusern stehen, oder deren Nennungen im Lesepult jemand
    /// von Hand zusammengefasst hat, nach Familienname. Innerhalb eines Hauses führt auch das
    /// Programm zusammen (gleiche Schreibung, Abschriften); das hat niemand entschieden.
    pub fn personen_zusammengefuehrte(&self) -> Result<Vec<PersonVerweis>> {
        Ok(self
            .conn
            .prepare(
                "SELECT id, trim(vorname || ' ' || nachname) FROM persons WHERE id IN (\
                 SELECT e.person_id FROM events e JOIN personen_verlauf v \
                 ON v.person_id = e.person_id AND v.art = 'zusammen' \
                 GROUP BY e.person_id HAVING count(DISTINCT e.haus_id) > 1 \
                 UNION SELECT e.person_id FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
                 WHERE n.nach_regel = 0 GROUP BY e.person_id HAVING count(DISTINCT n.eintrag) > 1) \
                 ORDER BY lower(nachname), lower(vorname), id",
            )?
            .query_map([], |r| {
                Ok(PersonVerweis {
                    id: r.get(0)?,
                    name: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Als verschieden markierte Personen und verknüpfte Väter und Söhne mit ähnlichem Namen,
    /// zu Gruppen verbunden, nach Familienname.
    pub fn personen_verschiedene(&self) -> Result<Vec<Verschiedene>> {
        type Zeile = (String, String, Option<i64>);
        let personen: HashMap<i64, Zeile> = self
            .conn
            .prepare("SELECT id, vorname, nachname, vater_id FROM persons")?
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
            .collect::<rusqlite::Result<_>>()?;
        let mut paare = verschiedene_paare(&self.conn)?;
        for (id, (vor, nach, vater)) in &personen {
            let Some((v, (vv, vn, _))) = vater.and_then(|v| Some((v, personen.get(&v)?))) else {
                continue;
            };
            if aehnlich(&(vor.clone(), nach.clone()), &(vv.clone(), vn.clone())) {
                paare.insert(paar(*id, v));
            }
        }
        // Gruppen über gemeinsame Personen
        let mut wurzel: HashMap<i64, i64> = HashMap::new();
        fn finde(w: &HashMap<i64, i64>, mut i: i64) -> i64 {
            while let Some(&o) = w.get(&i).filter(|o| **o != i) {
                i = o;
            }
            i
        }
        let mut sortiert: Vec<_> = paare.into_iter().collect();
        sortiert.sort_unstable();
        for (a, b) in sortiert {
            let (ra, rb) = (finde(&wurzel, a), finde(&wurzel, b));
            wurzel.entry(a).or_insert(ra);
            wurzel.entry(b).or_insert(rb);
            wurzel.insert(ra.max(rb), ra.min(rb));
        }
        let mut gruppen: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        for id in wurzel.keys() {
            gruppen.entry(finde(&wurzel, *id)).or_default().push(*id);
        }
        let mut aus: Vec<((String, String, i64), Verschiedene)> = gruppen
            .into_values()
            .map(|mut ids| {
                ids.sort_unstable();
                let verweis = |id: &i64| {
                    let (vor, nach, _) = &personen[id];
                    PersonVerweis {
                        id: *id,
                        name: format!("{vor} {nach}").trim().to_string(),
                    }
                };
                let (vor, nach, _) = &personen[&ids[0]];
                (
                    (nach.to_lowercase(), vor.to_lowercase(), ids[0]),
                    Verschiedene {
                        personen: ids.iter().map(verweis).collect(),
                    },
                )
            })
            .collect();
        aus.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(aus.into_iter().map(|a| a.1).collect())
    }

    /// Nimmt „verschieden“ zwischen diesen Personen zurück; sie werden wieder verglichen.
    pub fn verschieden_aufheben(&mut self, personen: &[i64]) -> Result<()> {
        self.transaktion(|s| verschieden_aufheben_in(s, personen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ueber_haeuser::tests::{Fall, fall, nachtragen, person_ids};

    fn zeichen(p: &Projekt, ids: &[i64], m: Merkmal) -> (Zeichen, String) {
        let g = p.gegenueber(ids).unwrap();
        let alle: Vec<usize> = (0..ids.len()).collect();
        let z = g.zelle(m, 0, &alle);
        (z.zeichen, z.grund)
    }

    fn ausfuehren(p: &Projekt, sql: &str) {
        p.conn.execute_batch(sql).unwrap();
    }

    #[test]
    fn name_und_haus() {
        let f = fall();
        // Haus 179 ½ und 180 sind als Vorschlag verbunden
        let rueth = person_ids(&f.projekt, "Rüth");
        assert_eq!(
            zeichen(&f.projekt, &rueth, Merkmal::Name),
            (Zeichen::PasstNicht, "andere Schreibweise".into())
        );
        let (z, grund) = zeichen(&f.projekt, &rueth, Merkmal::Haus);
        assert_eq!(z, Zeichen::Passt);
        assert_eq!(grund, "wohl gleiches Haus, andere Zählung");
        // dieselbe Zählung, andere Nummer
        let rein = person_ids(&f.projekt, "Rein");
        assert_eq!(
            zeichen(&f.projekt, &rein, Merkmal::Haus),
            (Zeichen::PasstNicht, "anderes Haus".into())
        );
        assert_eq!(zeichen(&f.projekt, &rein, Merkmal::Name).0, Zeichen::Passt);
        // verschiedene Zählungen ohne Zuordnung: nichts bekannt
        let weber = person_ids(&f.projekt, "Weber");
        assert_eq!(zeichen(&f.projekt, &weber, Merkmal::Haus).0, Zeichen::Ohne);
    }

    #[test]
    fn jahre_ueber_eine_generation_passen_nicht() {
        let f = fall();
        let weber = person_ids(&f.projekt, "Weber");
        assert_eq!(
            zeichen(&f.projekt, &weber, Merkmal::Genannt),
            (Zeichen::PasstNicht, "37 Jahre dazwischen".into())
        );
        let g = person_ids(&f.projekt, "Goldstein");
        assert_eq!(
            zeichen(&f.projekt, &g, Merkmal::Genannt),
            (Zeichen::Passt, String::new())
        );
    }

    #[test]
    fn beruf_ehe_und_familie() {
        let f = fall();
        let p = &f.projekt;
        let w = person_ids(p, "Weber");
        for m in [Merkmal::Beruf, Merkmal::Ehe, Merkmal::Familie] {
            assert_eq!(zeichen(p, &w, m).0, Zeichen::Ohne, "{m:?}");
        }
        let beruf = |id: i64, b: &str| {
            ausfuehren(
                p,
                &format!("UPDATE persons SET beruf = '{b}' WHERE id = {id}"),
            );
        };
        beruf(w[0], "Müller");
        assert_eq!(zeichen(p, &w, Merkmal::Beruf).0, Zeichen::Ohne);
        beruf(w[1], "Bäcker");
        assert_eq!(
            zeichen(p, &w, Merkmal::Beruf),
            (Zeichen::PasstNicht, "anderer Beruf".into())
        );
        beruf(w[1], "Müller");
        assert_eq!(zeichen(p, &w, Merkmal::Beruf).0, Zeichen::Passt);
        // Väter: gleich geschrieben, dann ein anderer, dann einer ohne Vornamen
        let vater = |id: i64, v: i64| {
            ausfuehren(
                p,
                &format!("UPDATE persons SET vater_id = {v} WHERE id = {id}"),
            );
        };
        let kraus = person_ids(p, "Kraus");
        vater(w[0], kraus[0]);
        vater(w[1], kraus[1]);
        assert_eq!(zeichen(p, &w, Merkmal::Familie).0, Zeichen::Passt);
        vater(w[1], person_ids(p, "Rein")[0]);
        assert_eq!(
            zeichen(p, &w, Merkmal::Familie),
            (Zeichen::PasstNicht, "andere Eltern".into())
        );
        vater(w[1], person_ids(p, "Gemeinde")[0]);
        assert_eq!(zeichen(p, &w, Merkmal::Familie).0, Zeichen::Ohne);
        // verschiedene Kinder widersprechen nicht
        assert_eq!(zeichen(p, &kraus, Merkmal::Familie).0, Zeichen::Ohne);
    }

    #[test]
    fn vermutetes_haus_belegt_nichts() {
        let f = fall();
        let p = &f.projekt;
        let rein = person_ids(p, "Rein");
        ausfuehren(
            p,
            &format!(
                "INSERT INTO lesepult_projekte (herkunft, titel, nummer, pruefsumme, eingelesen) \
                 VALUES ('h', 't', 1, 'x', '2026'); \
                 INSERT INTO lesepult_eintraege (kennung, herkunft, citation_id, band, seite, \
                 platz, haus_vermutet, stand) SELECT 'k', 'h', ec.citation_id, 'b', 's', 1, 1, '{{}}' \
                 FROM event_citations ec JOIN events e ON e.id = ec.event_id WHERE e.person_id = {}",
                rein[0]
            ),
        );
        assert_eq!(zeichen(p, &rein, Merkmal::Haus).0, Zeichen::Ohne);
        let g = p.gegenueber(&rein).unwrap();
        assert!(g.zelle(Merkmal::Haus, 0, &[1]).werte[0].ends_with("(vermutet)"));
    }

    /// Drei Peter Kraus: die ersten zwei sind als verschieden markiert.
    fn drei() -> (Fall, Vec<i64>) {
        let mut f = fall();
        let jahr = Some(1830);
        nachtragen(
            &mut f.projekt,
            "B VII 5",
            "3",
            "Peter",
            "Krauß",
            "Besitzer",
            jahr,
        );
        let mut ids = person_ids(&f.projekt, "Kraus");
        ids.extend(person_ids(&f.projekt, "Krauß"));
        assert_eq!(ids.len(), 3);
        (f, ids)
    }

    #[test]
    fn bei_mehreren_zaehlt_die_mehrheit() {
        let (f, ids) = drei();
        let g = f.projekt.gegenueber(&ids).unwrap();
        // zu zweit gleich, der dritte schreibt sich anders: Gleichstand passt
        assert_eq!(
            g.zelle(Merkmal::Name, 0, &[0, 1, 2]).zeichen,
            Zeichen::Passt
        );
        let c = g.zelle(Merkmal::Name, 2, &[0, 1, 2]);
        assert_eq!(c.zeichen, Zeichen::PasstNicht);
        assert_eq!(c.werte, ["Peter Krauß"]);
        // verglichen wird nur mit den genannten
        assert_eq!(
            g.zelle(Merkmal::Name, 0, &[0, 2]).zeichen,
            Zeichen::PasstNicht
        );
        assert_eq!(g.zelle(Merkmal::Name, 0, &[0]).zeichen, Zeichen::Ohne);
    }

    #[test]
    fn hindernisse() {
        let (mut f, ids) = drei();
        let g = f.projekt.gegenueber(&ids).unwrap();
        assert_eq!(
            g.hindernisse(&ids),
            [(Hindernis::Verschieden, ids[0], ids[1])]
        );
        assert!(g.hindernisse(&[ids[0], ids[2]]).is_empty());
        assert!(g.hat_verschiedene(&ids) && !g.hat_verschiedene(&ids[1..]));
        let w = person_ids(&f.projekt, "Weber");
        f.projekt.als_vater_sohn(w[0], w[1]).unwrap();
        let g = f.projekt.gegenueber(&w).unwrap();
        assert_eq!(g.hindernisse(&w), [(Hindernis::VaterSohn, w[0], w[1])]);
        let r = person_ids(&f.projekt, "Rein");
        for (id, z) in r.iter().zip(["alt", "jung"]) {
            ausfuehren(
                &f.projekt,
                &format!("UPDATE events SET zusatz = '{z}' WHERE person_id = {id}"),
            );
        }
        let g = f.projekt.gegenueber(&r).unwrap();
        assert_eq!(g.hindernisse(&r), [(Hindernis::AltJung, r[0], r[1])]);
    }

    fn ids(v: &Verschiedene) -> Vec<i64> {
        v.personen.iter().map(|p| p.id).collect()
    }

    #[test]
    fn verschiedene_als_liste_und_zurueck() {
        let (mut f, k) = drei();
        let v = f.projekt.personen_verschiedene().unwrap();
        assert_eq!(v.iter().map(ids).collect::<Vec<_>>(), [k[..2].to_vec()]);
        // der dritte gehört über einen der beiden dazu
        f.projekt.als_verschieden(&k[1..]).unwrap();
        // Vater und Sohn gleichen Namens stehen auch da, mit anderem Namen nicht
        let w = person_ids(&f.projekt, "Weber");
        f.projekt.als_vater_sohn(w[0], w[1]).unwrap();
        f.projekt
            .als_vater_sohn(person_ids(&f.projekt, "Rein")[0], k[0])
            .unwrap();
        let v = f.projekt.personen_verschiedene().unwrap();
        assert_eq!(v.iter().map(ids).collect::<Vec<_>>(), [k.clone(), w]);

        f.projekt.verschieden_aufheben(&k).unwrap();
        let v = f.projekt.personen_verschiedene().unwrap();
        assert_eq!(v.len(), 1, "nur noch Vater und Sohn");
        let offen = f.projekt.personen_ueber_haeuser().unwrap();
        assert!(
            offen
                .iter()
                .any(|g| g.personen.iter().any(|p| p.id == k[0]))
        );
    }

    #[test]
    fn drei_zusammengefuehrte_sind_erledigt() {
        let (mut f, k) = drei();
        assert!(f.projekt.personen_zusammengefuehrte().unwrap().is_empty());
        // im selben Haus zusammengeführt: steht nicht da
        for vor in ["Michel", "Michael"] {
            nachtragen(
                &mut f.projekt,
                "B VII 4",
                "77",
                vor,
                "Einhaus",
                "Besitzer",
                None,
            );
        }
        let e = person_ids(&f.projekt, "Einhaus");
        f.projekt.personen_zusammenfuehren(e[0], &e[1..]).unwrap();
        // geht auch über „verschieden“ hinweg: „Doch dieselbe Person“
        f.projekt.personen_zusammenfuehren(k[0], &k[1..]).unwrap();
        let z = f.projekt.personen_zusammengefuehrte().unwrap();
        assert_eq!(z.len(), 1);
        assert_eq!((z[0].id, z[0].name.as_str()), (k[0], "Peter Kraus"));
        assert!(f.projekt.personen_verschiedene().unwrap().is_empty());
        let a = f.projekt.person_ansicht(k[0]).unwrap().unwrap();
        assert_eq!(a.haeuser.len(), 3);
        // wen es nicht mehr gibt, der fehlt
        assert_eq!(f.projekt.gegenueber(&k).unwrap().personen.len(), 1);
    }
}
