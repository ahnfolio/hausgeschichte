//! Personen über Häuser hinweg: gleich oder ähnlich geschriebene Personen in verschiedenen
//! Häusern, mit einer Einschätzung als Hinweis, und die Ansicht einer Person mit allen Nennungen.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};

use crate::abfragen::QUELLEN_REIHENFOLGE;
use crate::personen::Vergleichsname;
use crate::umfeld::{Umfeld, umfelder};
use crate::zaehlungen::{ZuordnungsStatus, schluessel};
use crate::zusatz::{Generation, alt_und_jung, generationen};
use crate::{Fehler, Projekt, Result};

/// Ein Haus als Nummer in einer Zählung.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HausKennung {
    pub haus_id: i64,
    pub zaehlung_id: i64,
    pub zaehlung: String,
    pub nr: String,
}

/// Zeitraum einer Person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zeitraum {
    pub von: i32,
    pub bis: i32,
    /// Mindestens eine Nennung ohne Jahr: deren Quellenzeitraum steckt mit drin.
    pub nur_quellen: bool,
}

/// Eine Person einer Kandidatengruppe.
#[derive(Debug, Clone, PartialEq)]
pub struct KandidatPerson {
    pub id: i64,
    pub name: String,
    pub haeuser: Vec<HausKennung>,
    pub rollen: Vec<String>,
    /// Signaturen (sonst Titel) der Quellen, in Quellenreihenfolge.
    pub quellen: Vec<String>,
    pub zeitraum: Option<Zeitraum>,
    pub umfeld: Umfeld,
}

/// Hinweis zu einem Paar; keine Entscheidung.
#[derive(Debug, Clone, PartialEq)]
pub enum Einschaetzung {
    GleichesHaus {
        status: ZuordnungsStatus,
        frueher: HausKennung,
        spaeter: HausKennung,
    },
    BuergerBesitzer {
        buerger: HausKennung,
        besitzer: HausKennung,
    },
    Umzug,
    Generation {
        abstand: i32,
    },
    GleicheQuelle {
        quelle: String,
    },
    /// Gleicher Name, aber der eine „alt“, der andere „jung“: zwei Personen, Vater → Sohn?
    AltJung {
        /// Die Person mit „alt“ (der Vater).
        alt: i64,
    },
    /// Ehepartner, Kind, Eltern oder Beruf stimmen überein.
    Gemeinsam {
        was: Vec<String>,
        /// Nicht nur der Beruf: Bauern gab es viele.
        familie: bool,
    },
}

/// Ähnlich geschriebenes Paar einer Gruppe mit seinen Einschätzungen.
#[derive(Debug, Clone, PartialEq)]
pub struct Hinweis {
    pub a: i64,
    pub b: i64,
    pub einschaetzungen: Vec<Einschaetzung>,
}

/// Personen in verschiedenen Häusern mit gleich oder ähnlich geschriebenem Namen.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonenKandidat {
    pub personen: Vec<KandidatPerson>,
    pub hinweise: Vec<Hinweis>,
    /// Zahl aller Personen des Projekts mit diesem (vereinfachten) Namen.
    pub haeufigkeit: usize,
}

/// Verweis auf eine andere Person.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonVerweis {
    pub id: i64,
    pub name: String,
}

/// Eine Nennung in der Personenansicht.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonNennung {
    pub ereignis_id: i64,
    pub fundstelle_id: i64,
    pub quelle_id: i64,
    /// Signatur der Quelle, sonst ihr Titel.
    pub quelle: String,
    pub angabe: String,
    pub rolle: String,
    pub jahr: Option<i32>,
    /// Zeitraum der Quelle, für Nennungen ohne Jahr.
    pub quelle_zeitraum: Option<(i32, i32)>,
    pub name_original: Option<String>,
    pub beruf: Option<String>,
    /// Von einer KI eingetragen und noch von keinem Menschen bestätigt.
    pub ki_offen: bool,
    pub ehepartner: Option<String>,
    /// Hausnummer vom Lesepult erschlossen, nicht im Eintrag.
    pub haus_vermutet: bool,
    /// Name mit Hilfe dieser Projektdatei gelesen: kein eigener Beleg.
    pub namenshilfe: bool,
    /// Nur Regeln im Lesepult haben sie dieser Person zugeordnet.
    pub nach_regel: bool,
}

/// Die Nennungen einer Person in einem Haus (oder ohne Haus).
#[derive(Debug, Clone, PartialEq)]
pub struct NennungenImHaus {
    pub haus: Option<HausKennung>,
    pub nennungen: Vec<PersonNennung>,
}

/// Eine Person mit allen Nennungen, nach Haus gruppiert, in zeitlicher Reihenfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonAnsicht {
    pub id: i64,
    pub name: String,
    pub berufe: Vec<String>,
    pub vater: Option<PersonVerweis>,
    pub mutter: Option<PersonVerweis>,
    pub ehepartner: Vec<PersonVerweis>,
    pub kinder: Vec<PersonVerweis>,
    pub haeuser: Vec<NennungenImHaus>,
}

/// Abstand in Jahren, ab dem zwei Nennungen eher Vater und Sohn als dieselbe Person sind:
/// Höfe gingen meist bei der Heirat des Sohnes über, also gut eine Generation (25–30 Jahre)
/// nach dem Vater. Darunter kann es noch dieselbe Person sein.
pub(crate) const GENERATION: i32 = 25;

/// Größte Lücke, bei der zwei Zeiträume noch „aneinander anschließen“: Die Quellen sind
/// Momentaufnahmen mit Lücken (B VII 1–3 enden 1817, B VII 4 endet 1871, die Bürgerbücher
/// beginnen 1875); wer in der Lücke umzieht, erscheint mit bis zu etwa zehn Jahren Abstand.
const ANSCHLUSS: i32 = 10;

const BUERGER: &str = "Bürger";
const BESITZER: &str = "Besitzer";

impl HausKennung {
    /// „Nr. 180 (Zählung 1817)“.
    pub fn bezeichnung(&self) -> String {
        trf!("Nr. {} ({})", "No. {} ({})", self.nr, self.zaehlung)
    }
}

impl Zeitraum {
    /// „1800“, „1817–1871“, mit „Quellen“ gekennzeichnet, wenn Jahre fehlen.
    pub fn als_text(&self) -> String {
        let jahre = if self.von == self.bis {
            self.von.to_string()
        } else {
            format!("{}–{}", self.von, self.bis)
        };
        if self.nur_quellen {
            trf!("Quellen {jahre}", "Sources {jahre}")
        } else {
            jahre
        }
    }

    pub(crate) fn vereinen(a: Option<Zeitraum>, b: Option<Zeitraum>) -> Option<Zeitraum> {
        match (a, b) {
            (Some(x), Some(y)) => Some(Zeitraum {
                von: x.von.min(y.von),
                bis: x.bis.max(y.bis),
                nur_quellen: x.nur_quellen || y.nur_quellen,
            }),
            _ => a.or(b),
        }
    }
}

impl Einschaetzung {
    /// Kurzer Hinweis für Menschen.
    pub fn als_text(&self) -> String {
        match self {
            Einschaetzung::GleichesHaus {
                status,
                frueher,
                spaeter,
            } => {
                let wie = match status {
                    ZuordnungsStatus::Sicher => tr!("sicher zugeordnet", "assigned with certainty"),
                    _ => tr!("Zuordnung vorgeschlagen", "assignment suggested"),
                };
                trf!(
                    "gleiches Haus, andere Zählung: {} = {} ({wie})",
                    "same house, other numbering: {} = {} ({wie})",
                    frueher.bezeichnung(),
                    spaeter.bezeichnung()
                )
            }
            Einschaetzung::BuergerBesitzer { buerger, besitzer } => trf!(
                "Bürgerbuch ↔ Brandkataster: Bürger in Nr. {}, Besitzer in Nr. {}",
                "Citizens’ register ↔ fire insurance register: citizen in no. {}, owner in no. {}",
                buerger.nr,
                besitzer.nr
            ),
            Einschaetzung::Umzug => tr!("Umzug?", "Moved?").into(),
            Einschaetzung::Generation { abstand } => {
                trf!(
                    "Generation? ({abstand} Jahre dazwischen)",
                    "Generation? ({abstand} years between)"
                )
            }
            Einschaetzung::GleicheQuelle { quelle } => {
                trf!(
                    "zwei Häuser in derselben Quelle ({quelle})",
                    "two houses in the same source ({quelle})"
                )
            }
            Einschaetzung::AltJung { .. } => tr!(
                "„alt“ und „jung“: zwei Personen, Vater → Sohn?",
                "“alt” (elder) and “jung” (younger): two persons, father → son?"
            )
            .into(),
            Einschaetzung::Gemeinsam { was, .. } => was.join(", "),
        }
    }

    /// Kurzname der Art, für Zählungen und Filter.
    pub fn art(&self) -> &'static str {
        match self {
            Einschaetzung::GleichesHaus { .. } => tr!(
                "gleiches Haus, andere Zählung",
                "same house, other numbering"
            ),
            Einschaetzung::BuergerBesitzer { .. } => tr!(
                "Bürgerbuch ↔ Brandkataster",
                "Citizens’ register ↔ fire insurance register"
            ),
            Einschaetzung::Umzug => tr!("Umzug?", "Moved?"),
            Einschaetzung::Generation { .. } => tr!("Generation?", "Generation?"),
            Einschaetzung::GleicheQuelle { .. } => tr!("derselben Quelle", "of the same source"),
            Einschaetzung::AltJung { .. } => tr!("alt → jung", "elder → younger"),
            Einschaetzung::Gemeinsam { .. } => {
                tr!("Beruf oder Familie gleich", "Same occupation or family")
            }
        }
    }

    /// Rang: je kleiner, desto eher dieselbe Person.
    fn rang(&self) -> u8 {
        match self {
            Einschaetzung::GleichesHaus {
                status: ZuordnungsStatus::Sicher,
                ..
            } => 0,
            Einschaetzung::GleichesHaus { .. } => 1,
            Einschaetzung::BuergerBesitzer { .. }
            | Einschaetzung::Gemeinsam { familie: true, .. } => 2,
            Einschaetzung::Umzug | Einschaetzung::Gemeinsam { .. } => 3,
            Einschaetzung::Generation { .. } | Einschaetzung::AltJung { .. } => 4,
            Einschaetzung::GleicheQuelle { .. } => 5,
        }
    }
}

impl Hinweis {
    fn generation(&self) -> Option<&Einschaetzung> {
        self.einschaetzungen
            .iter()
            .find(|e| matches!(e, Einschaetzung::AltJung { .. }))
            .or_else(|| {
                self.einschaetzungen
                    .iter()
                    .find(|e| matches!(e, Einschaetzung::Generation { .. }))
            })
    }

    /// Die Person mit „alt“, wenn das Paar „alt“ und „jung“ ist: dann nie dieselbe Person.
    pub fn alt_jung(&self) -> Option<i64> {
        self.einschaetzungen.iter().find_map(|e| match e {
            Einschaetzung::AltJung { alt } => Some(*alt),
            _ => None,
        })
    }

    /// Wie wahrscheinlich dasselbe Paar dieselbe Person ist, kleiner = eher:
    /// 0 gleiches Haus (sicher), 1 gleiches Haus (Vorschlag), 2 gleiches Haus mit mehr als
    /// einer Generation dazwischen (eher Vater und Sohn im selben Haus), 3 Bürgerbuch ↔
    /// Brandkataster oder gleiche Familie, 4 Umzug? oder gleicher Beruf, 5 Generation? (auch Bürgerbuch ↔ Brandkataster mit großem
    /// Abstand), 6 dieselbe Quelle, 7 ohne Hinweis.
    pub fn staerke(&self) -> u8 {
        let beste = self
            .einschaetzungen
            .iter()
            .filter(|e| {
                !matches!(
                    e,
                    Einschaetzung::Generation { .. } | Einschaetzung::AltJung { .. }
                )
            })
            .map(Einschaetzung::rang)
            .min();
        match (beste, self.generation().is_some()) {
            (Some(0), false) => 0,
            (Some(1), false) => 1,
            (Some(0 | 1), true) => 2,
            (_, true) => 5,
            (Some(2), false) => 3,
            (Some(3), false) => 4,
            (Some(_), false) => 6,
            (None, false) => 7,
        }
    }

    /// Die Einschätzung, nach der sich die Stärke richtet.
    pub fn leitend(&self) -> Option<&Einschaetzung> {
        match self.staerke() {
            2 => self.einschaetzungen.first(),
            5 => self.generation(),
            _ => self.einschaetzungen.iter().min_by_key(|e| e.rang()),
        }
    }
}

/// Ab so vielen Personen gleichen Namens im Projekt sagt die Namensgleichheit allein wenig;
/// in Zellingen tragen die häufigsten Namen (Georg Günter, Georg Graus …) 30–40 Personen.
pub const HAEUFIG: usize = 6;

impl PersonenKandidat {
    /// Die leitende Einschätzung des stärksten Paares der Gruppe.
    pub fn einschaetzung(&self) -> Option<&Einschaetzung> {
        self.hinweise.first().and_then(Hinweis::leitend)
    }

    /// Stärke des stärksten Paares (siehe `Hinweis::staerke`).
    pub fn staerke(&self) -> u8 {
        self.hinweise.first().map_or(7, Hinweis::staerke)
    }

    /// Häufiger Name: Kandidaten ohne Haus-Zuordnung sind dann meist verschiedene Personen.
    pub fn haeufig(&self) -> bool {
        self.haeufigkeit >= HAEUFIG
    }
}

/// Eine Person mit Haus beim Suchen der Kandidaten.
struct Roh {
    id: i64,
    name: (String, String),
    vater: Option<i64>,
    haeuser: Vec<HausKennung>,
    /// Rolle mit dem Haus der Nennung.
    rollen: Vec<(String, HausKennung)>,
    /// Nummer, Kurzname, aus dem Lesepult.
    quellen: Vec<(i64, String, bool)>,
    zeitraum: Option<Zeitraum>,
    umfeld: Umfeld,
    /// Häuser, die mindestens eine Quelle nennt; die übrigen hat das Lesepult erschlossen, oft
    /// gerade aus dem Namen.
    belegt: HashSet<i64>,
    /// Nur aus dem Lesepult bekannt.
    nur_lesepult: bool,
}

impl Roh {
    fn hat_haus(&self, haus: i64) -> bool {
        self.haeuser.iter().any(|h| h.haus_id == haus)
    }

    fn haus_mit_rolle(&self, rolle: &str) -> Option<&HausKennung> {
        self.rollen.iter().find(|r| r.0 == rolle).map(|r| &r.1)
    }

    /// Haus als Bürger, wenn die Person nirgends Besitzer ist.
    fn nur_buerger(&self) -> Option<&HausKennung> {
        match self.haus_mit_rolle(BESITZER) {
            Some(_) => None,
            None => self.haus_mit_rolle(BUERGER),
        }
    }

    fn kandidat(&self) -> KandidatPerson {
        let mut rollen: Vec<String> = Vec::new();
        for (r, _) in &self.rollen {
            if !rollen.contains(r) {
                rollen.push(r.clone());
            }
        }
        KandidatPerson {
            id: self.id,
            name: format!("{} {}", self.name.0, self.name.1)
                .trim()
                .to_string(),
            haeuser: self.haeuser.clone(),
            rollen,
            quellen: self.quellen.iter().map(|q| q.1.clone()).collect(),
            zeitraum: self.zeitraum,
            umfeld: self.umfeld.clone(),
        }
    }
}

/// Eine Gruppe beim Aufbau: Personen (Index) und ihre ähnlichen Paare.
type Komponente = (Vec<usize>, Vec<Hinweis>);

fn wurzel(w: &mut [usize], i: usize) -> usize {
    let mut i = i;
    while w[i] != i {
        w[i] = w[w[i]];
        i = w[i];
    }
    i
}

/// Vereinfachter Vor- und Nachname, wie ihn `aehnlich()` vergleicht.
fn namens_schluessel(vorname: &str, nachname: &str) -> (String, String) {
    Vergleichsname::neu(vorname, nachname)
        .map(|v| (v.vor, v.nach))
        .unwrap_or_else(|| (String::new(), schluessel(nachname)))
}

fn einschaetzen(
    a: &Roh,
    b: &Roh,
    zuordnungen: &HashMap<(i64, i64), ZuordnungsStatus>,
    gens: &HashMap<i64, Generation>,
) -> Vec<Einschaetzung> {
    let mut aus = Vec::new();
    let (ga, gb) = (gens.get(&a.id).copied(), gens.get(&b.id).copied());
    if alt_und_jung(ga, gb) {
        aus.push(Einschaetzung::AltJung {
            alt: if ga == Some(Generation::Alt) {
                a.id
            } else {
                b.id
            },
        });
    }
    // dasselbe Haus über eine Zuordnung zwischen zwei Zählungen
    let mut gleich: Option<Einschaetzung> = None;
    let belegt = |p: &Roh| -> Vec<HausKennung> {
        let da = p.haeuser.iter().filter(|h| p.belegt.contains(&h.haus_id));
        da.cloned().collect()
    };
    let (haeuser_a, haeuser_b) = (belegt(a), belegt(b));
    for ha in &haeuser_a {
        for hb in &haeuser_b {
            let (frueher, spaeter, status) =
                if let Some(s) = zuordnungen.get(&(ha.haus_id, hb.haus_id)) {
                    (ha, hb, *s)
                } else if let Some(s) = zuordnungen.get(&(hb.haus_id, ha.haus_id)) {
                    (hb, ha, *s)
                } else {
                    continue;
                };
            let neu = Einschaetzung::GleichesHaus {
                status,
                frueher: frueher.clone(),
                spaeter: spaeter.clone(),
            };
            if gleich.as_ref().is_none_or(|g| neu.rang() < g.rang()) {
                gleich = Some(neu);
            }
        }
    }
    let gleiches_haus = gleich.is_some();
    aus.extend(gleich);
    // Nur wer allein aus dem Bürgerbuch bekannt ist: Ist der Bürger auch Besitzer, sind
    // Bürgerbuch und Brandkataster in seinem Haus schon verbunden.
    let buerger_besitzer = a
        .nur_buerger()
        .zip(b.haus_mit_rolle(BESITZER))
        .or_else(|| b.nur_buerger().zip(a.haus_mit_rolle(BESITZER)));
    if let Some((buerger, besitzer)) = buerger_besitzer {
        aus.push(Einschaetzung::BuergerBesitzer {
            buerger: buerger.clone(),
            besitzer: besitzer.clone(),
        });
    }
    let was = a.umfeld.gemeinsam(&b.umfeld);
    if !was.is_empty() {
        let familie = !a.umfeld.familie_gemeinsam(&b.umfeld).is_empty();
        aus.push(Einschaetzung::Gemeinsam { was, familie });
    }
    let gemeinsam = a
        .quellen
        .iter()
        // im selben Kirchenbuch kann eine Person Jahre später in einem anderen Haus stehen
        .find(|q| !q.2 && b.quellen.iter().any(|r| r.0 == q.0));
    if let (Some(x), Some(y)) = (a.zeitraum, b.zeitraum) {
        // > 0: Lücke zwischen den Zeiträumen; ≤ 0: sie überlappen
        let abstand = x.von.max(y.von) - x.bis.min(y.bis);
        if abstand > GENERATION {
            aus.push(Einschaetzung::Generation { abstand });
        } else if abstand <= ANSCHLUSS && !gleiches_haus && gemeinsam.is_none() {
            aus.push(Einschaetzung::Umzug);
        }
    }
    if let Some(q) = gemeinsam {
        aus.push(Einschaetzung::GleicheQuelle {
            quelle: q.1.clone(),
        });
    }
    aus
}

impl Projekt {
    /// Gruppen gleich oder ähnlich geschriebener Personen (Regel von `aehnlich()`) in
    /// verschiedenen Häusern, auch verschiedener Zählungen. Ohne Paare, die als verschieden
    /// markiert oder als Vater und Sohn verknüpft sind. Strenger als `aehnlich()`: Ein
    /// unscharfer Nachname zählt nur bei demselben Haus in anderer Zählung, und bei häufigen
    /// Namen (`HAEUFIG`) nur Paare mit Haus-Zuordnung oder Bürgerbuch ↔ Brandkataster.
    /// Zuerst dasselbe Haus in anderer Zählung, dann seltene Namen vor häufigen.
    pub fn personen_ueber_haeuser(&self) -> Result<Vec<PersonenKandidat>> {
        let gens = generationen(&self.conn)?;
        let verschieden: HashSet<(i64, i64)> = self
            .conn
            .prepare("SELECT a, b FROM personen_verschieden")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut zuordnungen: HashMap<(i64, i64), ZuordnungsStatus> = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT haus_id, ziel_id, status FROM haus_zuordnungen WHERE status != 'abgelehnt'",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let status = if z.get::<_, String>(2)? == "sicher" {
                ZuordnungsStatus::Sicher
            } else {
                ZuordnungsStatus::Vorschlag
            };
            zuordnungen.insert((z.get(0)?, z.get(1)?), status);
        }
        drop(zeilen);
        drop(stmt);

        // Häufigkeit jedes Namens über alle Personen, und ohne die, die nur das Lesepult kennt:
        // Paare aus anderen Quellen sollen durch das Einlesen nicht verschwinden
        let mut haeufigkeit: HashMap<(String, String), (usize, usize)> = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT vorname, nachname, id IN (SELECT person_id FROM events \
             WHERE id IN (SELECT id FROM lesepult_ereignisse)) \
             AND id NOT IN (SELECT person_id FROM events WHERE person_id IS NOT NULL \
             AND id NOT IN (SELECT id FROM lesepult_ereignisse)) FROM persons",
        )?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let k = namens_schluessel(&z.get::<_, String>(0)?, &z.get::<_, String>(1)?);
            let h = haeufigkeit.entry(k).or_default();
            h.0 += 1;
            h.1 += usize::from(!z.get::<_, bool>(2)?);
        }
        drop(zeilen);
        drop(stmt);

        // Personen mit Haus und ihre Nennungen, in Quellenreihenfolge
        let mut umfeld = umfelder(&self.conn)?;
        let mut personen: Vec<Roh> = Vec::new();
        let mut index: HashMap<i64, usize> = HashMap::new();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT p.id, p.vorname, p.nachname, p.vater_id, h.id, h.zaehlung_id, z.name, \
             h.hausnummer, e.typ, e.jahr, coalesce(s.abschrift_von, s.id), \
             coalesce(s.signatur, s.titel), s.von, s.bis, l.kennung IS NOT NULL, \
             coalesce(l.haus_vermutet, 0) \
             FROM events e JOIN persons p ON p.id = e.person_id \
             JOIN houses h ON h.id = e.haus_id JOIN zaehlungen z ON z.id = h.zaehlung_id \
             JOIN event_citations ec ON ec.event_id = e.id JOIN citations c ON c.id = ec.citation_id \
             JOIN sources s ON s.id = c.source_id \
             LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
             ORDER BY {QUELLEN_REIHENFOLGE}, h.sortierung, c.zeilen_von, e.id"
        ))?;
        let mut zeilen = stmt.query([])?;
        while let Some(z) = zeilen.next()? {
            let id: i64 = z.get(0)?;
            let i = match index.get(&id) {
                Some(i) => *i,
                None => {
                    personen.push(Roh {
                        id,
                        name: (z.get(1)?, z.get(2)?),
                        vater: z.get(3)?,
                        haeuser: Vec::new(),
                        rollen: Vec::new(),
                        quellen: Vec::new(),
                        zeitraum: None,
                        umfeld: umfeld.remove(&id).unwrap_or_default(),
                        belegt: HashSet::new(),
                        nur_lesepult: true,
                    });
                    index.insert(id, personen.len() - 1);
                    personen.len() - 1
                }
            };
            let p = &mut personen[i];
            let haus = HausKennung {
                haus_id: z.get(4)?,
                zaehlung_id: z.get(5)?,
                zaehlung: z.get(6)?,
                nr: z.get(7)?,
            };
            p.nur_lesepult &= z.get::<_, bool>(14)?;
            if !z.get::<_, bool>(15)? {
                p.belegt.insert(haus.haus_id);
            }
            if !p.hat_haus(haus.haus_id) {
                p.haeuser.push(haus.clone());
            }
            let rolle: String = z.get(8)?;
            if !p.rollen.iter().any(|r| r.0 == rolle && r.1 == haus) {
                p.rollen.push((rolle, haus));
            }
            let quelle: (i64, String, bool) = (z.get(10)?, z.get(11)?, z.get(14)?);
            if !p.quellen.contains(&quelle) {
                p.quellen.push(quelle);
            }
            let jahr: Option<i32> = z.get(9)?;
            let (von, bis): (Option<i32>, Option<i32>) = (z.get(12)?, z.get(13)?);
            let zeit = match (jahr, von.or(bis), bis.or(von)) {
                (Some(j), _, _) => Some(Zeitraum {
                    von: j,
                    bis: j,
                    nur_quellen: false,
                }),
                (None, Some(v), Some(b)) => Some(Zeitraum {
                    von: v,
                    bis: b,
                    nur_quellen: true,
                }),
                _ => None,
            };
            p.zeitraum = Zeitraum::vereinen(p.zeitraum, zeit);
        }
        drop(zeilen);
        drop(stmt);

        // `aehnlich()` verlangt gleichen Vor- oder Nachnamen. Mit verschiedenem Nachnamen trägt nur
        // dasselbe Haus in anderer Zählung ein Paar (siehe unten); nur wer in einem zugeordneten Haus
        // steht, kommt deshalb in den Eimer der Vornamen. Ein großes Kirchenbuch hat Tausende mit
        // demselben Vornamen, jeden mit jedem zu vergleichen dauerte dort über eine halbe Minute.
        let zugeordnet: HashSet<i64> = zuordnungen.keys().flat_map(|&(a, b)| [a, b]).collect();
        let namen: Vec<Option<Vergleichsname>> = personen
            .iter()
            .map(|p| Vergleichsname::neu(&p.name.0, &p.name.1))
            .collect();
        let mut eimer: HashMap<(u8, &str), Vec<usize>> = HashMap::new();
        for (i, n) in namen.iter().enumerate() {
            // ohne Vornamen (Gemeinde, Kirche) nie
            let Some(n) = n else { continue };
            let haeuser = &personen[i].haeuser;
            if haeuser.iter().any(|h| zugeordnet.contains(&h.haus_id)) {
                eimer.entry((0, n.vor.as_str())).or_default().push(i);
            }
            eimer.entry((1, n.nach.as_str())).or_default().push(i);
        }
        let anzahl: Vec<(usize, usize)> = personen
            .iter()
            .map(|p| {
                let k = namens_schluessel(&p.name.0, &p.name.1);
                haeufigkeit.get(&k).copied().unwrap_or((1, 1))
            })
            .collect();
        let frueh = |p: &Roh| (p.zeitraum.map_or(i32::MAX, |z| z.von), p.id);
        // ähnliche Paare (früher, später) mit ihrer Einschätzung
        let mut kanten: Vec<(usize, usize, Vec<Einschaetzung>)> = Vec::new();
        for ((art, _), glieder) in &eimer {
            for (x, &i) in glieder.iter().enumerate() {
                for &j in &glieder[x + 1..] {
                    let (i, j) = (i.min(j), i.max(j));
                    let (a, b) = (&personen[i], &personen[j]);
                    let (Some(na), Some(nb)) = (&namen[i], &namen[j]) else {
                        continue;
                    };
                    // gleicher Nachname: kommt im Eimer der Nachnamen dran
                    if *art == 0 && na.nach == nb.nach {
                        continue;
                    }
                    // gemeinsames Haus: Fall für `aehnliche_namen`
                    if a.haeuser.iter().any(|h| b.hat_haus(h.haus_id))
                        || verschieden.contains(&(a.id.min(b.id), a.id.max(b.id)))
                        || a.vater == Some(b.id)
                        || b.vater == Some(a.id)
                        || !na.aehnlich(nb)
                    {
                        continue;
                    }
                    let (i, j) = if frueh(a) <= frueh(b) { (i, j) } else { (j, i) };
                    let e = einschaetzen(&personen[i], &personen[j], &zuordnungen, &gens);
                    let haus = e
                        .iter()
                        .any(|e| matches!(e, Einschaetzung::GleichesHaus { .. }));
                    let buerger = e
                        .iter()
                        .any(|e| matches!(e, Einschaetzung::BuergerBesitzer { .. }));
                    // Ein Zeichen Unterschied im Nachnamen (Graus/Kraus) ist über Häuser hinweg
                    // meist eine andere Familie; nur dasselbe Haus in anderer Zählung trägt es.
                    if na.nach != nb.nach && !haus {
                        continue;
                    }
                    // Bei häufigen Namen sagt die Schreibung allein nichts: nur Paare, die
                    // ein Haus, das Bürgerbuch oder die Familie verbindet.
                    let zahl = |k: usize| {
                        if personen[i].nur_lesepult || personen[j].nur_lesepult {
                            anzahl[k].0
                        } else {
                            anzahl[k].1
                        }
                    };
                    let gemeinsam = e
                        .iter()
                        .any(|e| matches!(e, Einschaetzung::Gemeinsam { familie: true, .. }));
                    if zahl(i).max(zahl(j)) >= HAEUFIG && !haus && !buerger && !gemeinsam {
                        continue;
                    }
                    kanten.push((i, j, e));
                }
            }
        }

        let mut w: Vec<usize> = (0..personen.len()).collect();
        for &(i, j, _) in &kanten {
            let (ri, rj) = (wurzel(&mut w, i), wurzel(&mut w, j));
            w[rj] = ri;
        }
        let mut gruppen: HashMap<usize, Komponente> = HashMap::new();
        for (i, j, e) in kanten {
            let r = wurzel(&mut w, i);
            let g = gruppen.entry(r).or_default();
            for k in [i, j] {
                if !g.0.contains(&k) {
                    g.0.push(k);
                }
            }
            g.1.push(Hinweis {
                a: personen[i].id,
                b: personen[j].id,
                einschaetzungen: e,
            });
        }
        let mut liste: Vec<PersonenKandidat> = gruppen
            .into_values()
            .map(|(mut glieder, mut hinweise)| {
                glieder.sort_by_key(|&i| frueh(&personen[i]));
                hinweise.sort_by_key(Hinweis::staerke);
                PersonenKandidat {
                    haeufigkeit: glieder.iter().map(|&i| anzahl[i].0).max().unwrap_or(1),
                    personen: glieder.iter().map(|&i| personen[i].kandidat()).collect(),
                    hinweise,
                }
            })
            .collect();
        // zuerst dasselbe Haus in anderer Zählung, dann seltene Namen vor häufigen
        liste.sort_by_cached_key(|g| {
            let staerke = g.staerke();
            (
                staerke.min(3),
                g.haeufigkeit,
                staerke,
                g.personen[0].name.clone(),
                g.personen[0].id,
            )
        });
        Ok(liste)
    }

    /// Verknüpft Vater und Sohn (`persons.vater_id`); das Paar erscheint nicht mehr als Kandidat.
    pub fn als_vater_sohn(&mut self, vater: i64, sohn: i64) -> Result<()> {
        if vater == sohn {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Eine Person kann nicht ihr eigener Vater sein.",
                    "A person cannot be their own father."
                )
                .into(),
            ));
        }
        self.transaktion(|s| {
            let vater_von = |id: i64| -> Result<Option<Option<i64>>> {
                Ok(s.tx
                    .query_row("SELECT vater_id FROM persons WHERE id = ?1", [id], |r| {
                        r.get(0)
                    })
                    .optional()?)
            };
            let (Some(_), Some(bisher)) = (vater_von(vater)?, vater_von(sohn)?) else {
                return Err(Fehler::Ungueltig(
                    tr!("Diese Person gibt es nicht.", "This person does not exist.").into(),
                ));
            };
            if let Some(b) = bisher
                && b != vater
            {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Diese Person hat schon einen anderen Vater.",
                        "This person already has a different father."
                    )
                    .into(),
                ));
            }
            // kein Kreis: der Sohn darf kein Vorfahre des Vaters sein
            let mut weiter = Some(vater);
            let mut schritte = 0;
            while let Some(v) = weiter {
                if v == sohn || schritte > 1000 {
                    return Err(Fehler::Ungueltig(
                        tr!(
                            "Der Sohn ist schon Vorfahre dieses Vaters.",
                            "The son is already an ancestor of this father."
                        )
                        .into(),
                    ));
                }
                weiter = vater_von(v)?.flatten();
                schritte += 1;
            }
            s.tx.execute(
                "UPDATE persons SET vater_id = ?1 WHERE id = ?2",
                params![vater, sohn],
            )?;
            Ok(())
        })
    }

    /// Löst die Verknüpfung einer Person mit ihrem Vater.
    pub fn vater_loesen(&mut self, sohn: i64) -> Result<()> {
        self.conn
            .execute("UPDATE persons SET vater_id = NULL WHERE id = ?1", [sohn])?;
        Ok(())
    }

    /// Eine Person mit Berufen, Vater und Söhnen und allen Nennungen, nach Haus gruppiert
    /// und zeitlich geordnet (Jahr der Nennung, sonst Beginn der Quelle).
    pub fn person_ansicht(&self, id: i64) -> Result<Option<PersonAnsicht>> {
        type Kopf = (String, Option<String>, Option<i64>, Option<i64>);
        let kopf: Option<Kopf> = self
            .conn
            .query_row(
                "SELECT trim(vorname || ' ' || nachname), beruf, vater_id, mutter_id \
                 FROM persons WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((name, beruf, vater_id, mutter_id)) = kopf else {
            return Ok(None);
        };
        let verweis = |sql: &str, wert: i64| -> Result<Vec<PersonVerweis>> {
            let mut stmt = self.conn.prepare(sql)?;
            let liste = stmt
                .query_map([wert], |r| {
                    Ok(PersonVerweis {
                        id: r.get(0)?,
                        name: r.get(1)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            Ok(liste)
        };
        let elternteil = |id: Option<i64>| -> Result<Option<PersonVerweis>> {
            let Some(id) = id else { return Ok(None) };
            let sql = "SELECT id, trim(vorname || ' ' || nachname) FROM persons WHERE id = ?1";
            Ok(verweis(sql, id)?.into_iter().next())
        };
        let vater = elternteil(vater_id)?;
        let mutter = elternteil(mutter_id)?;
        let kinder = verweis(
            "SELECT id, trim(vorname || ' ' || nachname) FROM persons \
             WHERE vater_id = ?1 OR mutter_id = ?1 ORDER BY id",
            id,
        )?;
        let ehepartner = verweis(
            "SELECT DISTINCT p.id, trim(p.vorname || ' ' || p.nachname) FROM ehepaare h \
             JOIN events x ON x.id IN (h.a, h.b) JOIN events y ON y.id IN (h.a, h.b) AND y.id != x.id \
             JOIN persons p ON p.id = y.person_id WHERE x.person_id = ?1 ORDER BY p.id",
            id,
        )?;
        let mut berufe: Vec<String> = beruf.into_iter().collect();
        let mut haeuser: Vec<NennungenImHaus> = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT e.id, c.id, s.id, coalesce(s.signatur, s.titel), c.angabe, e.typ, e.jahr, \
             s.von, s.bis, e.name_original, e.beruf, h.id, h.zaehlung_id, z.name, h.hausnummer, \
             c.durchgang_id IS NOT NULL AND c.status = 'pruefen', \
             (SELECT trim(p.vorname || ' ' || p.nachname) FROM ehepaare h \
              JOIN events y ON y.id IN (h.a, h.b) AND y.id != e.id \
              JOIN persons p ON p.id = y.person_id WHERE e.id IN (h.a, h.b) LIMIT 1), \
             coalesce(l.haus_vermutet, 0), coalesce(n.namenshilfe, 0), coalesce(n.nach_regel, 0) \
             FROM events e JOIN event_citations ec ON ec.event_id = e.id \
             JOIN citations c ON c.id = ec.citation_id JOIN sources s ON s.id = c.source_id \
             LEFT JOIN houses h ON h.id = e.haus_id LEFT JOIN zaehlungen z ON z.id = h.zaehlung_id \
             LEFT JOIN lesepult_eintraege l ON l.citation_id = c.id \
             LEFT JOIN lesepult_nennungen n ON n.event_id = e.id \
             WHERE e.person_id = ?1 \
             ORDER BY coalesce(e.jahr, s.von, s.bis), s.von, s.signatur, s.id, c.zeilen_von, e.id",
        )?;
        let mut zeilen = stmt.query([id])?;
        while let Some(z) = zeilen.next()? {
            let haus = match z.get::<_, Option<i64>>(11)? {
                Some(haus_id) => Some(HausKennung {
                    haus_id,
                    zaehlung_id: z.get(12)?,
                    zaehlung: z.get(13)?,
                    nr: z.get(14)?,
                }),
                None => None,
            };
            let (von, bis): (Option<i32>, Option<i32>) = (z.get(7)?, z.get(8)?);
            let n = PersonNennung {
                ereignis_id: z.get(0)?,
                fundstelle_id: z.get(1)?,
                quelle_id: z.get(2)?,
                quelle: z.get(3)?,
                angabe: z.get(4)?,
                rolle: z.get(5)?,
                jahr: z.get(6)?,
                quelle_zeitraum: von.or(bis).zip(bis.or(von)),
                name_original: z.get(9)?,
                beruf: z.get(10)?,
                ki_offen: z.get(15)?,
                ehepartner: z.get(16)?,
                haus_vermutet: z.get(17)?,
                namenshilfe: z.get(18)?,
                nach_regel: z.get(19)?,
            };
            if let Some(b) = &n.beruf
                && !berufe.contains(b)
            {
                berufe.push(b.clone());
            }
            match haeuser.iter_mut().find(|h| h.haus == haus) {
                Some(h) => h.nennungen.push(n),
                None => haeuser.push(NennungenImHaus {
                    haus,
                    nennungen: vec![n],
                }),
            }
        }
        Ok(Some(PersonAnsicht {
            id,
            name,
            berufe,
            vater,
            mutter,
            ehepartner,
            kinder,
            haeuser,
        }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::*;

    pub(crate) struct Fall {
        pub _dir: tempfile::TempDir,
        pub projekt: Projekt,
    }

    /// Zellingen im Kleinen: Zählung 1796 (B VII 1), Zählung 1817 (B VII 4, B VII 5, B III 10).
    pub(crate) fn fall() -> Fall {
        let dir = tempfile::tempdir().unwrap();
        let mut projekt = Projekt::neu(&dir.path().join("p.hausgeschichte")).unwrap();
        let z96 = projekt
            .zaehlung_anlegen("Zählung 1796", Some(1796), Some(1817))
            .unwrap();
        let z17 = projekt
            .zaehlung_anlegen("Zählung 1817", Some(1817), None)
            .unwrap();
        projekt
            .transaktion(|s| {
                let quelle = |sig: &str, titel: &str, von, bis, z| -> Result<QuelleId> {
                    let q = s.quelle_anlegen(&NeueQuelle {
                        titel: titel.into(),
                        signatur: Some(sig.into()),
                        von: Some(von),
                        bis: Some(bis),
                        ..Default::default()
                    })?;
                    s.quelle_in_zaehlung(q, z)?;
                    Ok(q)
                };
                let b1 = quelle("B VII 1", "Brandkataster B VII 1", 1796, 1805, z96)?;
                let b4 = quelle("B VII 4", "Brandkataster B VII 4", 1817, 1871, z17)?;
                let b5 = quelle("B VII 5", "Brandkataster B VII 5", 1821, 1840, z17)?;
                let bb = quelle("B III 10", "Bürgerbuch B III 10", 1875, 1885, z17)?;
                let nennung = |q, z, nr: &str, vor: &str, nach: &str, rolle: &str, jahr| {
                    nennen(s, q, z, nr, vor, nach, rolle, jahr)
                };
                // gleiches Haus in zwei Zählungen (Zuordnung 179 ½ → 180 als Vorschlag)
                nennung(b1, z96, "179 1/2", "Kilian", "Rüth", "Besitzer", Some(1800))?;
                nennung(b4, z17, "180", "Killian", "Rüth", "Besitzer", None)?;
                // Bürgerbuch ↔ Brandkataster
                nennung(b4, z17, "101", "Adam", "Rein", "Besitzer", None)?;
                nennung(bb, z17, "55", "Adam", "Rein", "Bürger", None)?;
                // Bürger, aber auch Besitzer: Bürgerbuch und Brandkataster sind schon verbunden
                nennung(b4, z17, "136", "Valentin", "Schech", "Besitzer", None)?;
                nennung(b5, z17, "156", "Valentin", "Schech", "Besitzer", Some(1830))?;
                nennung(bb, z17, "156", "Valentin", "Schech", "Bürger", None)?;
                // mehr als eine Generation dazwischen
                nennung(b1, z96, "102", "Georg", "Weber", "Besitzer", Some(1798))?;
                nennung(b5, z17, "230", "Georg", "Weber", "Eintritt", Some(1835))?;
                // Umzug innerhalb der Zählung 1817
                nennung(b4, z17, "101 1/2", "Michel", "Goldstein", "Besitzer", None)?;
                nennung(
                    b5,
                    z17,
                    "120",
                    "Michael",
                    "Goldstein",
                    "Besitzer",
                    Some(1825),
                )?;
                // häufiger Name, dieselbe Quelle
                nennung(b4, z17, "10", "Hans", "Graus", "Besitzer", None)?;
                nennung(b4, z17, "11", "Johann", "Graus", "Besitzer", None)?;
                nennung(b4, z17, "12", "Johann", "Graus", "Besitzer", None)?;
                // als verschieden markiert
                nennung(b4, z17, "1", "Peter", "Kraus", "Besitzer", None)?;
                nennung(b4, z17, "2", "Peter", "Kraus", "Besitzer", None)?;
                // Vater und Sohn
                nennung(b1, z96, "3", "Lorenz", "Haas", "Besitzer", Some(1800))?;
                nennung(b5, z17, "4", "Lorenz", "Haas", "Besitzer", Some(1830))?;
                // ohne Vornamen nie
                nennung(b1, z96, "5", "", "Gemeinde", "Besitzer", None)?;
                nennung(b4, z17, "6", "", "Gemeinde", "Besitzer", None)?;
                Ok(())
            })
            .unwrap();
        let alt = projekt.haus_id(z96, "179 1/2").unwrap().unwrap();
        let neu = projekt.haus_id(z17, "180").unwrap().unwrap();
        projekt
            .zuordnung_setzen(alt, neu, ZuordnungsStatus::Vorschlag, None)
            .unwrap();
        let kraus = person_ids(&projekt, "Kraus");
        projekt.als_verschieden(&kraus).unwrap();
        Fall { _dir: dir, projekt }
    }

    /// Eine Nennung mit eigener Fundstelle und neuer Person im Haus.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn nennen(
        s: &Schreiber,
        q: QuelleId,
        z: i64,
        nr: &str,
        vor: &str,
        nach: &str,
        rolle: &str,
        jahr: Option<i32>,
    ) -> Result<()> {
        let h = s.haus_in(z, nr)?;
        let f = s.fundstelle_anlegen(&NeueFundstelle {
            quelle: q,
            haus: Some(h),
            angabe: format!("Nr. {nr}"),
            originaltext: None,
            zeilen: None,
            pruefgruende: vec![],
            lage: None,
            bemerkung: None,
        })?;
        let p = s.person_im_haus(
            h,
            &NeuePerson {
                vorname: vor.into(),
                nachname: nach.into(),
                ..Default::default()
            },
        )?;
        s.ereignis_anlegen(
            &NeuesEreignis {
                person: p,
                haus: Some(h),
                typ: rolle.into(),
                jahr,
                datum_text: None,
                datum: None,
                reihenfolge: Some(1),
                name_original: Some(format!("{vor} {nach}")),
                beruf: None,
                zusatz: None,
                notizen: None,
                folge: None,
            },
            f,
        )?;
        Ok(())
    }

    /// Weitere Nennung im Fall, in der Zählung der Quelle mit dieser Signatur.
    pub(crate) fn nachtragen(
        p: &mut Projekt,
        sig: &str,
        nr: &str,
        vor: &str,
        nach: &str,
        rolle: &str,
        jahr: Option<i32>,
    ) {
        let (q, z): (i64, i64) = p
            .conn
            .query_row(
                "SELECT id, zaehlung_id FROM sources WHERE signatur = ?1",
                [sig],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        p.transaktion(|s| nennen(s, QuelleId(q), z, nr, vor, nach, rolle, jahr))
            .unwrap();
    }

    pub(crate) fn person_ids(p: &Projekt, nachname: &str) -> Vec<i64> {
        p.conn
            .prepare("SELECT id FROM persons WHERE nachname = ?1 ORDER BY id")
            .unwrap()
            .query_map([nachname], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn gruppe<'a>(k: &'a [PersonenKandidat], nachname: &str) -> Option<&'a PersonenKandidat> {
        k.iter()
            .find(|g| g.personen.iter().any(|p| p.name.ends_with(nachname)))
    }

    fn arten(g: &PersonenKandidat) -> Vec<&Einschaetzung> {
        g.hinweise.iter().flat_map(|h| &h.einschaetzungen).collect()
    }

    /// „Martin Bauer alt“ und „Martin Bauer jung“ in zwei Häusern: nie dieselbe Person.
    #[test]
    fn alt_und_jung_ueber_haeuser() {
        let mut f = fall();
        nachtragen(
            &mut f.projekt,
            "B VII 4",
            "50",
            "Martin",
            "Bauer",
            "Besitzer",
            None,
        );
        nachtragen(
            &mut f.projekt,
            "B VII 5",
            "60",
            "Martin",
            "Bauer",
            "Besitzer",
            Some(1830),
        );
        let ids = person_ids(&f.projekt, "Bauer");
        for (id, z) in ids.iter().zip(["jung", "der Alt"]) {
            f.projekt
                .conn
                .execute(
                    "UPDATE events SET zusatz = ?1 WHERE person_id = ?2",
                    rusqlite::params![z, id],
                )
                .unwrap();
        }
        let k = f.projekt.personen_ueber_haeuser().unwrap();
        let g = gruppe(&k, "Bauer").unwrap();
        assert_eq!(g.hinweise[0].alt_jung(), Some(ids[1]), "der Alte ist Vater");
        assert_eq!(g.hinweise[0].staerke(), 5);
        assert!(matches!(
            g.hinweise[0].leitend(),
            Some(Einschaetzung::AltJung { .. })
        ));
    }

    #[test]
    fn kandidaten_mit_einschaetzung() {
        let f = fall();
        let k = f.projekt.personen_ueber_haeuser().unwrap();
        assert!(gruppe(&k, "Kraus").is_none(), "als verschieden markiert");
        assert!(gruppe(&k, "Gemeinde").is_none(), "ohne Vornamen");

        let ruth = gruppe(&k, "Rüth").unwrap();
        assert_eq!(ruth.personen.len(), 2);
        assert!(matches!(
            arten(ruth)[..],
            [Einschaetzung::GleichesHaus {
                status: ZuordnungsStatus::Vorschlag,
                ..
            }]
        ));
        assert_eq!(ruth.personen[0].haeuser[0].nr, "179 ½");
        assert_eq!(ruth.personen[0].haeuser[0].zaehlung, "Zählung 1796");
        assert_eq!(ruth.personen[0].quellen, ["B VII 1"]);
        assert_eq!(
            ruth.personen[0].zeitraum,
            Some(Zeitraum {
                von: 1800,
                bis: 1800,
                nur_quellen: false
            })
        );

        let rein = gruppe(&k, "Rein").unwrap();
        let e = arten(rein);
        assert!(
            e.iter().any(
                |e| matches!(e, Einschaetzung::BuergerBesitzer { buerger, besitzer }
                if buerger.nr == "55" && besitzer.nr == "101")
            ),
            "{e:?}"
        );
        assert!(e.contains(&&Einschaetzung::Umzug), "1871 → 1875: {e:?}");
        let buerger = rein
            .personen
            .iter()
            .find(|p| p.haeuser[0].nr == "55")
            .unwrap();
        assert_eq!(buerger.rollen, ["Bürger"]);
        assert_eq!(
            buerger.zeitraum,
            Some(Zeitraum {
                von: 1875,
                bis: 1885,
                nur_quellen: true
            })
        );

        let weber = gruppe(&k, "Weber").unwrap();
        assert_eq!(arten(weber), [&Einschaetzung::Generation { abstand: 37 }]);
        let goldstein = gruppe(&k, "Goldstein").unwrap();
        assert_eq!(
            arten(goldstein),
            [&Einschaetzung::Umzug],
            "Michel = Michael"
        );

        let graus = gruppe(&k, "Graus").unwrap();
        assert_eq!(graus.personen.len(), 3, "Hans = Johann");
        assert_eq!(graus.haeufigkeit, 3);
        assert!(!graus.haeufig());
        assert_eq!(graus.hinweise.len(), 3);
        assert!(arten(graus).iter().all(|e| matches!(
            e,
            Einschaetzung::GleicheQuelle { quelle } if quelle == "B VII 4"
        )));

        // zuerst gleiches Haus, dann seltene Namen; Graus (3×) zuletzt
        assert!(k[0].personen[0].name.ends_with("Rüth"), "{k:?}");
        assert!(k.last().unwrap().personen[0].name.ends_with("Graus"));
        let schech = gruppe(&k, "Schech").unwrap();
        assert_eq!(arten(schech), [&Einschaetzung::Umzug]);
        assert_eq!(
            k.len(),
            7,
            "Rüth, Rein, Schech, Weber, Goldstein, Haas, Graus"
        );
    }

    fn paar_da(g: &PersonenKandidat, a: i64, b: i64) -> bool {
        g.hinweise
            .iter()
            .any(|h| (h.a, h.b) == (a, b) || (h.a, h.b) == (b, a))
    }

    #[test]
    fn unscharfer_nachname_nur_mit_haus_zuordnung() {
        let mut f = fall();
        let p = &mut f.projekt;
        // 179 ½ (1796) → 180 (1817) ist zugeordnet
        nachtragen(
            p,
            "B VII 1",
            "179 1/2",
            "Martin",
            "Zeller",
            "Besitzer",
            Some(1801),
        );
        nachtragen(p, "B VII 4", "180", "Martin", "Zeiler", "Besitzer", None);
        nachtragen(
            p,
            "B VII 5",
            "77",
            "Martin",
            "Zeiler",
            "Besitzer",
            Some(1830),
        );
        // Graus/Kraus ohne Zuordnung: verschiedene Familien
        nachtragen(
            p,
            "B VII 5",
            "50",
            "Johann",
            "Kraus",
            "Besitzer",
            Some(1830),
        );
        let k = p.personen_ueber_haeuser().unwrap();

        let graus = gruppe(&k, "Graus").unwrap();
        assert_eq!(graus.personen.len(), 3, "ohne Johann Kraus: {graus:?}");
        assert!(
            gruppe(&k, "Kraus")
                .is_none_or(|g| g.personen.iter().all(|p| p.name.ends_with("Kraus")))
        );

        let zeller = person_ids(p, "Zeller");
        let zeiler = person_ids(p, "Zeiler");
        let g = gruppe(&k, "Zeller").unwrap();
        assert_eq!(g.personen.len(), 3);
        assert!(paar_da(g, zeller[0], zeiler[0]), "gleiches Haus: {g:?}");
        assert!(paar_da(g, zeiler[0], zeiler[1]), "gleicher Name, Umzug?");
        assert!(!paar_da(g, zeller[0], zeiler[1]), "unscharf ohne Zuordnung");
        assert_eq!(g.hinweise.len(), 2);
    }

    #[test]
    fn haeufiger_name_nur_mit_haus_zuordnung_oder_buergerbuch() {
        let mut f = fall();
        let p = &mut f.projekt;
        for (sig, nr, rolle, jahr) in [
            ("B VII 1", "179 1/2", "Besitzer", Some(1800)),
            ("B VII 4", "180", "Besitzer", None),
            ("B VII 5", "70", "Besitzer", Some(1830)),
            ("B VII 5", "71", "Besitzer", Some(1832)),
            ("B VII 4", "72", "Besitzer", None),
        ] {
            nachtragen(p, sig, nr, "Georg", "Günter", rolle, jahr);
        }
        let k = p.personen_ueber_haeuser().unwrap();
        let g = gruppe(&k, "Günter").unwrap();
        assert!(!g.haeufig(), "5 Personen");
        assert_eq!(g.personen.len(), 5, "selten: alle Paare");

        nachtragen(p, "B III 10", "60", "Georg", "Günter", "Bürger", None);
        let k = p.personen_ueber_haeuser().unwrap();
        let g = gruppe(&k, "Günter").unwrap();
        assert!(g.haeufig());
        let ids = person_ids(p, "Günter");
        assert!(paar_da(g, ids[0], ids[1]), "gleiches Haus: {g:?}");
        assert!(paar_da(g, ids[2], ids[5]), "Bürgerbuch ↔ Brandkataster");
        assert!(!paar_da(g, ids[2], ids[3]), "dieselbe Quelle");
        assert!(!paar_da(g, ids[1], ids[2]), "Umzug?");
        assert!(
            g.hinweise
                .iter()
                .all(|h| h.einschaetzungen.iter().any(|e| matches!(
                    e,
                    Einschaetzung::GleichesHaus { .. } | Einschaetzung::BuergerBesitzer { .. }
                )))
        );
    }

    #[test]
    fn sichere_zuordnung_vor_vorschlag() {
        let mut f = fall();
        let ids = f.projekt.zaehlungen().unwrap();
        let (z96, z17) = (ids[1].id, ids[2].id);
        // Weber: gleiches Haus, aber 37 Jahre dazwischen – eher Vater und Sohn
        let alt = f.projekt.haus_id(z96, "102").unwrap().unwrap();
        let neu = f.projekt.haus_id(z17, "230").unwrap().unwrap();
        f.projekt
            .zuordnung_setzen(alt, neu, ZuordnungsStatus::Sicher, None)
            .unwrap();
        let k = f.projekt.personen_ueber_haeuser().unwrap();
        assert!(
            k[0].personen[0].name.ends_with("Rüth"),
            "ohne Abstand zuerst"
        );
        assert_eq!(k[0].staerke(), 1);
        assert!(k[1].personen[0].name.ends_with("Weber"));
        assert_eq!(k[1].staerke(), 2);
        assert!(matches!(
            k[1].einschaetzung(),
            Some(Einschaetzung::GleichesHaus {
                status: ZuordnungsStatus::Sicher,
                ..
            })
        ));
        assert!(arten(&k[1]).contains(&&Einschaetzung::Generation { abstand: 37 }));
        // Rüth sicher: Stärke 0
        let alt = f.projekt.haus_id(z96, "179 1/2").unwrap().unwrap();
        let neu = f.projekt.haus_id(z17, "180").unwrap().unwrap();
        f.projekt
            .zuordnung_setzen(alt, neu, ZuordnungsStatus::Sicher, None)
            .unwrap();
        assert_eq!(f.projekt.personen_ueber_haeuser().unwrap()[0].staerke(), 0);
        // abgelehnt zählt nicht
        let alt = f.projekt.haus_id(z96, "102").unwrap().unwrap();
        let neu = f.projekt.haus_id(z17, "230").unwrap().unwrap();
        f.projekt
            .zuordnung_setzen(alt, neu, ZuordnungsStatus::Abgelehnt, None)
            .unwrap();
        let k = f.projekt.personen_ueber_haeuser().unwrap();
        assert_eq!(
            arten(gruppe(&k, "Weber").unwrap()),
            [&Einschaetzung::Generation { abstand: 37 }]
        );
    }

    #[test]
    fn grosser_abstand_schwaecht_buergerbuch_ab() {
        let h = Hinweis {
            a: 1,
            b: 2,
            einschaetzungen: vec![
                Einschaetzung::BuergerBesitzer {
                    buerger: haus("55"),
                    besitzer: haus("101"),
                },
                Einschaetzung::Generation { abstand: 70 },
            ],
        };
        assert_eq!(h.staerke(), 5);
        assert_eq!(
            h.leitend(),
            Some(&Einschaetzung::Generation { abstand: 70 })
        );
        let ohne = Hinweis {
            einschaetzungen: vec![],
            ..h.clone()
        };
        assert_eq!((ohne.staerke(), ohne.leitend()), (7, None));
    }

    fn haus(nr: &str) -> HausKennung {
        HausKennung {
            haus_id: 1,
            zaehlung_id: 1,
            zaehlung: "Z".into(),
            nr: nr.into(),
        }
    }

    #[test]
    fn vater_und_sohn_verschwinden_aus_den_kandidaten() {
        let mut f = fall();
        let haas = person_ids(&f.projekt, "Haas");
        assert!(gruppe(&f.projekt.personen_ueber_haeuser().unwrap(), "Haas").is_some());
        f.projekt.als_vater_sohn(haas[0], haas[1]).unwrap();
        assert!(gruppe(&f.projekt.personen_ueber_haeuser().unwrap(), "Haas").is_none());
        let vater: Option<i64> = f
            .projekt
            .conn
            .query_row(
                "SELECT vater_id FROM persons WHERE id = ?1",
                [haas[1]],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(vater, Some(haas[0]));
        assert!(f.projekt.als_vater_sohn(haas[1], haas[0]).is_err(), "Kreis");
        assert!(f.projekt.als_vater_sohn(haas[0], haas[0]).is_err());
        let weber = person_ids(&f.projekt, "Weber");
        assert!(
            f.projekt.als_vater_sohn(weber[0], haas[1]).is_err(),
            "hat schon einen Vater"
        );
        assert!(f.projekt.als_vater_sohn(haas[0], 9999).is_err());
        f.projekt.als_vater_sohn(haas[0], haas[1]).unwrap();
    }

    #[test]
    fn verschieden_entfernt_die_gruppe() {
        let mut f = fall();
        let weber = person_ids(&f.projekt, "Weber");
        f.projekt.als_verschieden(&weber).unwrap();
        assert!(gruppe(&f.projekt.personen_ueber_haeuser().unwrap(), "Weber").is_none());
    }

    #[test]
    fn zusammenfuehren_ueber_haeuser() {
        let mut f = fall();
        let gold = person_ids(&f.projekt, "Goldstein");
        let weber = person_ids(&f.projekt, "Weber");
        // ein ähnlicher Name im Haus 120 und ein Verschieden-Paar an der wegfallenden Person
        let z17 = f.projekt.zaehlungen().unwrap()[2].id;
        let bb = f.projekt.quellen_info().unwrap();
        let bb = bb
            .iter()
            .find(|q| q.signatur.as_deref() == Some("B VII 5"))
            .unwrap();
        f.projekt
            .fundstelle_speichern(
                None,
                &Erfassung {
                    quelle: bb.id,
                    angabe: "S. 9".into(),
                    haus: "120".into(),
                    nennungen: vec![ErfassteNennung {
                        rolle: "Besitzer".into(),
                        vorname: "Michael".into(),
                        nachname: "Goldstain".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        f.projekt.als_verschieden(&[gold[1], weber[0]]).unwrap();
        f.projekt.als_vater_sohn(weber[1], gold[1]).unwrap();

        f.projekt
            .personen_zusammenfuehren(gold[0], &gold[1..])
            .unwrap();
        assert!(gruppe(&f.projekt.personen_ueber_haeuser().unwrap(), "Goldstein").is_none());

        // die Person steht in beiden Häusern, die Nennungen behalten ihr Haus
        let a = f.projekt.person_ansicht(gold[0]).unwrap().unwrap();
        let nr: Vec<&str> = a
            .haeuser
            .iter()
            .map(|h| h.haus.as_ref().unwrap().nr.as_str())
            .collect();
        assert_eq!(nr, ["101 ½", "120"]);
        assert_eq!(
            a.vater.as_ref().map(|v| v.id),
            Some(weber[1]),
            "Vater übernommen"
        );
        for (nr, zaehlung) in [("101 1/2", z17), ("120", z17)] {
            let h = f.projekt.haus_ansicht_in(zaehlung, nr).unwrap().unwrap();
            assert!(
                h.quellen
                    .iter()
                    .flat_map(|q| &q.fundstellen)
                    .flat_map(|f| &f.nennungen)
                    .any(|n| n.person_id == gold[0]),
                "Haus {nr}"
            );
        }
        // ähnliche Namen im Haus 120: nur die Nennungen aus diesem Haus
        let g = f.projekt.aehnliche_namen().unwrap();
        let g = g
            .iter()
            .find(|g| g.nr == "120")
            .expect("Goldstein/Goldstain in 120");
        let p = g.personen.iter().find(|p| p.id == gold[0]).unwrap();
        assert_eq!(p.nennungen.len(), 1);
        assert_eq!(p.nennungen[0].quelle, "B VII 5");
        // das Verschieden-Paar geht auf die behaltene Person über
        let n: i64 = f
            .projekt
            .conn
            .query_row(
                "SELECT count(*) FROM personen_verschieden WHERE a = ?1 AND b = ?2",
                [gold[0].min(weber[0]), gold[0].max(weber[0])],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn vater_und_sohn_nicht_zusammenfuehren() {
        let mut f = fall();
        let haas = person_ids(&f.projekt, "Haas");
        f.projekt.als_vater_sohn(haas[0], haas[1]).unwrap();
        assert!(
            f.projekt
                .personen_zusammenfuehren(haas[0], &haas[1..])
                .is_err()
        );
        assert!(
            f.projekt
                .personen_zusammenfuehren(haas[1], &haas[..1])
                .is_err()
        );
        assert_eq!(person_ids(&f.projekt, "Haas").len(), 2, "nichts geändert");
    }

    #[test]
    fn personenansicht() {
        let mut f = fall();
        let haas = person_ids(&f.projekt, "Haas");
        f.projekt.als_vater_sohn(haas[0], haas[1]).unwrap();
        let v = f.projekt.person_ansicht(haas[0]).unwrap().unwrap();
        assert_eq!(v.name, "Lorenz Haas");
        assert_eq!(v.vater, None);
        assert_eq!(
            v.kinder,
            [PersonVerweis {
                id: haas[1],
                name: "Lorenz Haas".into()
            }]
        );
        assert_eq!(v.haeuser.len(), 1);
        let h = v.haeuser[0].haus.as_ref().unwrap();
        assert_eq!((h.zaehlung.as_str(), h.nr.as_str()), ("Zählung 1796", "3"));
        let n = &v.haeuser[0].nennungen[0];
        assert_eq!(
            (
                n.quelle.as_str(),
                n.angabe.as_str(),
                n.rolle.as_str(),
                n.jahr
            ),
            ("B VII 1", "Nr. 3", "Besitzer", Some(1800))
        );
        assert_eq!(n.quelle_zeitraum, Some((1796, 1805)));
        let s = f.projekt.person_ansicht(haas[1]).unwrap().unwrap();
        assert_eq!(s.vater.map(|v| v.id), Some(haas[0]));

        // zusammengeführt: Häuser in zeitlicher Reihenfolge, Berufe gesammelt
        let weber = person_ids(&f.projekt, "Weber");
        f.projekt
            .personen_zusammenfuehren(weber[1], &weber[..1])
            .unwrap();
        let w = f.projekt.person_ansicht(weber[1]).unwrap().unwrap();
        let nr: Vec<&str> = w
            .haeuser
            .iter()
            .map(|h| h.haus.as_ref().unwrap().nr.as_str())
            .collect();
        assert_eq!(nr, ["102", "230"], "1798 vor 1835");
        assert!(f.projekt.person_ansicht(9999).unwrap().is_none());
    }
}
