//! Karte bearbeiten: Grundstücke, Straßen und Häuser zeichnen und ändern. Links der Plan als
//! Liste, in der Mitte die Karte, rechts die Angaben; die Werkzeuge stehen in der Werkzeugleiste.
//!
//! Beim Ziehen zeigt `p.plan` schon die neue Form; gespeichert wird erst beim Loslassen.

pub mod bild;
mod leisten;

use iced::Task;
use kern::karte::form::{self, Eckenzug, Punkt};
use kern::karte::geometrie;
use kern::{
    FlaechenArt, NeueZeichnung, PlanAnsicht, PlanFlaeche, Zeichnung, ZeichnungAngaben, ZeichnungArt,
};

use crate::app::{App, Message, ProjektTab, Workspace};

pub(crate) use leisten::werkzeuge;
pub use leisten::{angaben_leiste, plan, stand_im_jahr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Werkzeug {
    #[default]
    Aendern,
    Haus,
    Grundstueck,
    Strasse,
}

/// Was sich auf der Karte ein- und ausblenden lässt; zugleich die Gruppen der Liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ebene {
    Haeuser,
    Grundstuecke,
    Strassen,
    Wasser,
    /// Der Scan unter dem Plan
    Bild,
}

impl Ebene {
    pub fn von(art: FlaechenArt) -> Ebene {
        match art {
            FlaechenArt::Wasser => Ebene::Wasser,
            FlaechenArt::Strasse => Ebene::Strassen,
            _ => Ebene::Haeuser,
        }
    }

    fn der_zeichnung(art: ZeichnungArt) -> Ebene {
        match art {
            ZeichnungArt::Grundstueck => Ebene::Grundstuecke,
            ZeichnungArt::Strasse => Ebene::Strassen,
        }
    }
}

/// Etwas auf der Karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ding {
    Flaeche(i64),
    Zeichnung(i64),
}

/// Woran gezogen wird. Die erste Zahl zählt die Ringe einer Fläche (Innenhöfe).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Griff {
    Ecke(usize, usize),
    /// Mitte der Kante, die an dieser Ecke beginnt: ergibt eine neue Ecke.
    Kante(usize, usize),
    /// Rand einer Straße am Punkt, auf dieser Seite (1 oder −1)
    Breite(usize, f64),
    Ganz,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Felder {
    /// Hausnummern, durch Komma getrennt
    pub haeuser: String,
    pub name: String,
    pub von: String,
    pub bis: String,
}

#[derive(Debug, Clone)]
pub enum Nachricht {
    /// Bearbeiten an oder aus.
    Umschalten,
    Werkzeug(Werkzeug),
    /// In der Liste angeklickt.
    Waehlen(Ding),
    Gruppe(Ebene),
    Auge(Ebene),
    Jahr(String),
    Haeuser(String),
    Name(String),
    Von(String),
    Bis(String),
    /// `radius`: So weit rastet es ein, in Planeinheiten.
    Zeiger {
        stelle: Option<Punkt>,
        radius: f64,
    },
    Klick {
        stelle: Punkt,
        radius: f64,
        griff: Option<Griff>,
    },
    Ziehen {
        griff: Griff,
        von: Punkt,
        nach: Punkt,
        radius: f64,
    },
    Losgelassen,
    /// Straßenbreite mal diesem Wert
    Breite(f64),
    UeberallSoBreit,
    /// Fertig gezeichnet (Eingabetaste oder Knopf).
    Fertig,
    Speichern,
    Verwerfen,
    EckeLoeschen,
    WieImPlan,
    Loeschen,
    HausAnsehen,
}

impl From<Nachricht> for Message {
    fn from(n: Nachricht) -> Message {
        Message::Zeichnen(n)
    }
}

/// Eine Formänderung, erst als Vorschau, dann gespeichert.
#[derive(Debug, Clone, PartialEq)]
enum Aenderung {
    Ecke(i64, Eckenzug),
    Strasse(i64, Vec<Punkt>, Vec<f64>),
    Form(i64, Vec<Vec<Punkt>>),
    Verschoben(Ding, Punkt),
}

struct Zug {
    vorher: PlanAnsicht,
    aenderung: Option<Aenderung>,
}

/// Zustand des Bearbeitens in einem Projekt.
#[derive(Default)]
pub struct Zustand {
    pub offen: bool,
    pub werkzeug: Werkzeug,
    pub wahl: Option<Ding>,
    /// Gewählte Ecke: Ring und Stelle
    pub ecke: Option<(usize, usize)>,
    /// Punkte des neuen Teils
    pub entwurf: Vec<Punkt>,
    /// Straßenbreite an jedem Punkt des Entwurfs
    pub breiten: Vec<f64>,
    /// Die Form steht, es fehlen nur noch die Angaben.
    pub fertig: bool,
    /// Wo der nächste Punkt hinkäme, eingerastet
    pub zeiger: Option<Punkt>,
    /// Breite des nächsten Straßenpunkts
    pub breite: f64,
    pub gruppen: Vec<Ebene>,
    pub verborgen: Vec<Ebene>,
    /// „Stand im Jahr“, wie eingegeben
    pub jahr: String,
    pub felder: Felder,
    /// Felder, wie sie gespeichert sind
    stand: Felder,
    zug: Option<Zug>,
    plan: Option<i64>,
}

impl Zustand {
    /// Das Jahr, dessen Stand die Karte zeigt.
    pub fn stand_im_jahr(&self) -> Option<i32> {
        let j = self.jahr.trim();
        // beim Tippen verschwände sonst schon bei „1“ alles
        (j.len() >= 3).then(|| j.parse().ok()).flatten()
    }

    pub fn zeigt(&self, e: Ebene) -> bool {
        !self.offen || !self.verborgen.contains(&e)
    }

    pub fn zeigt_flaeche(&self, f: &PlanFlaeche) -> bool {
        self.zeigt(Ebene::von(f.art))
    }

    pub fn zeigt_zeichnung(&self, z: &Zeichnung) -> bool {
        self.zeigt(Ebene::der_zeichnung(z.art)) && self.stand_im_jahr().is_none_or(|j| z.gilt(j))
    }

    fn sichtbar(&self, a: &PlanAnsicht, d: Ding) -> bool {
        match d {
            Ding::Flaeche(id) => a.flaeche(id).is_some_and(|f| self.zeigt_flaeche(f)),
            Ding::Zeichnung(id) => a.zeichnung(id).is_some_and(|z| self.zeigt_zeichnung(z)),
        }
    }

    /// Was an dieser Stelle zuoberst liegt.
    pub fn treffer(&self, a: &PlanAnsicht, [x, y]: Punkt) -> Option<Ding> {
        if self.zeigt(Ebene::Haeuser)
            && let Some(f) = a.flaeche_bei(x, y)
        {
            return Some(Ding::Flaeche(f.id));
        }
        let gezeichnet = |art| {
            a.zeichnungen
                .iter()
                .rev()
                .find(|z| z.art == art && self.zeigt_zeichnung(z) && z.enthaelt(x, y))
                .map(|z| Ding::Zeichnung(z.id))
        };
        gezeichnet(ZeichnungArt::Grundstueck)
            .or_else(|| gezeichnet(ZeichnungArt::Strasse))
            .or_else(|| {
                a.flaechen
                    .iter()
                    .rev()
                    .find(|f| f.art.ist_grundriss() && self.zeigt_flaeche(f) && f.enthaelt(x, y))
                    .map(|f| Ding::Flaeche(f.id))
            })
    }

    /// Wird gerade gezeichnet? Dann nimmt „Rückgängig“ den letzten Punkt.
    pub fn zeichnet(&self) -> bool {
        self.offen && !self.entwurf.is_empty()
    }

    /// Hält der Zeiger an der ersten Ecke? Der nächste Klick schließt den Umriss.
    pub fn schliesst(&self) -> bool {
        !self.fertig
            && self.werkzeug != Werkzeug::Strasse
            && self.entwurf.len() > 2
            && self.zeiger.is_some()
            && self.zeiger.as_ref() == self.entwurf.first()
    }

    /// Eine Straße wird gezeichnet; die Breite des nächsten Punkts lässt sich ändern.
    pub fn strasse_entsteht(&self) -> bool {
        self.offen && self.werkzeug == Werkzeug::Strasse && !self.fertig
    }

    /// Nimmt die Punkte weg. Name und Jahre einer Straße stehen vor dem Zeichnen da und bleiben.
    fn punkte_weg(&mut self) {
        if self.werkzeug != Werkzeug::Strasse {
            self.entwurf_weg();
            return;
        }
        self.entwurf.clear();
        self.breiten.clear();
        self.fertig = false;
    }

    fn entwurf_weg(&mut self) {
        self.entwurf.clear();
        self.breiten.clear();
        self.fertig = false;
        self.felder = Felder::default();
        self.stand = Felder::default();
    }

    /// Ein Schritt zurück beim Zeichnen.
    pub fn punkt_zurueck(&mut self) {
        if self.fertig {
            self.fertig = false;
            return;
        }
        self.entwurf.pop();
        self.breiten.pop();
        if self.entwurf.is_empty() {
            self.punkte_weg();
        }
    }

    /// Esc: bricht das Zeichnen ab, sonst die Auswahl. `false`, wenn nichts offen war.
    pub fn abbrechen(&mut self) -> bool {
        if !self.offen {
            return false;
        }
        if !self.entwurf.is_empty() {
            self.punkte_weg();
        } else if self.ecke.take().is_some() {
        } else if self.wahl.take().is_some() {
            self.entwurf_weg();
        } else {
            return false;
        }
        true
    }

    /// Gleicht die Auswahl mit dem neu gelesenen Plan ab.
    pub fn angleichen(&mut self, plan: Option<&PlanAnsicht>) {
        self.zug = None;
        let id = plan.map(|a| a.plan.id);
        if id != self.plan {
            self.plan = id;
            self.wahl = None;
            self.ecke = None;
            self.breite = plan.map_or(1.0, |a| a.rahmen[2].max(a.rahmen[3]) * 0.015);
            self.entwurf_weg();
        }
        let Some(a) = plan else { return };
        if !self.entwurf.is_empty() || self.strasse_entsteht() {
            return;
        }
        if self.wahl.is_some_and(|d| !self.sichtbar(a, d)) {
            self.wahl = None;
            self.ecke = None;
        }
        let neu = self.wahl.map(|d| felder_lesen(a, d)).unwrap_or_default();
        // Getipptes, das noch nicht gespeichert ist, bleibt stehen
        if self.wahl.is_none() || self.felder == self.stand {
            self.felder = neu.clone();
        }
        self.stand = neu;
        if let (Some(d), Some((r, i))) = (self.wahl, self.ecke)
            && ecken(a, d).get(r).is_none_or(|r| i >= r.len())
        {
            self.ecke = None;
        }
    }

    fn waehlen(&mut self, a: &PlanAnsicht, wahl: Option<Ding>) {
        self.wahl = wahl;
        self.ecke = None;
        self.felder = wahl.map(|d| felder_lesen(a, d)).unwrap_or_default();
        self.stand = self.felder.clone();
        if let Some(e) = wahl.and_then(|d| ebene(a, d))
            && !self.gruppen.contains(&e)
        {
            self.gruppen.push(e);
        }
    }

    pub fn felder_geaendert(&self) -> bool {
        self.felder != self.stand
    }
}

fn ebene(a: &PlanAnsicht, d: Ding) -> Option<Ebene> {
    match d {
        Ding::Flaeche(id) => a.flaeche(id).map(|f| Ebene::von(f.art)),
        Ding::Zeichnung(id) => a.zeichnung(id).map(|z| Ebene::der_zeichnung(z.art)),
    }
}

fn felder_lesen(a: &PlanAnsicht, d: Ding) -> Felder {
    let jahr = |j: Option<i32>| j.map(|j| j.to_string()).unwrap_or_default();
    match d {
        Ding::Flaeche(id) => a.flaeche(id).map(|f| Felder {
            haeuser: f.nr.clone().unwrap_or_default(),
            name: f.name.clone().unwrap_or_default(),
            ..Default::default()
        }),
        Ding::Zeichnung(id) => a.zeichnung(id).map(|z| Felder {
            haeuser: nummern(z),
            name: z.name.clone().unwrap_or_default(),
            von: jahr(z.von),
            bis: jahr(z.bis),
        }),
    }
    .unwrap_or_default()
}

fn nummern(z: &Zeichnung) -> String {
    let n: Vec<&str> = z.haeuser.iter().map(|h| h.1.as_str()).collect();
    n.join(", ")
}

/// Ecken eines Teils; bei einer Straße die Punkte der Mittellinie.
fn ecken(a: &PlanAnsicht, d: Ding) -> Vec<Vec<Punkt>> {
    match d {
        Ding::Flaeche(id) => a.flaeche(id).map(PlanFlaeche::ecken).unwrap_or_default(),
        Ding::Zeichnung(id) => a
            .zeichnung(id)
            .map(|z| vec![z.punkte.clone()])
            .unwrap_or_default(),
    }
}

fn mitte(a: &PlanAnsicht, d: Ding) -> Option<Punkt> {
    match d {
        Ding::Flaeche(id) => a.flaeche(id).map(PlanFlaeche::mitte),
        Ding::Zeichnung(id) => a.zeichnung(id).map(|z| match z.art {
            ZeichnungArt::Grundstueck => form::innenpunkt(std::slice::from_ref(&z.punkte)),
            ZeichnungArt::Strasse => z.punkte[z.punkte.len() / 2],
        }),
    }
}

fn versetzt(p: Punkt, weg: Punkt) -> Punkt {
    [p[0] + weg[0], p[1] + weg[1]]
}

fn breite_begrenzen(a: &PlanAnsicht, b: f64) -> f64 {
    let g = a.rahmen[2].max(a.rahmen[3]);
    b.clamp(g * 0.0005, g * 0.5)
}

/// Rastet an einer Ecke ein, sonst an einer Kante. Straßen rasten nur an anderen Straßen ein.
/// `ohne`: das gezogene Teil; `alt`: seine gezogene Ecke, die auch Nachbarn gehören kann.
fn einrasten(
    z: &Zustand,
    a: &PlanAnsicht,
    p: Punkt,
    radius: f64,
    strasse: bool,
    ohne: Option<Ding>,
    alt: Option<Punkt>,
) -> Punkt {
    let mut linien: Vec<(Vec<Punkt>, bool)> = Vec::new();
    for x in &a.zeichnungen {
        if ohne == Some(Ding::Zeichnung(x.id)) || !z.zeigt_zeichnung(x) {
            continue;
        }
        match (strasse, x.art) {
            (true, ZeichnungArt::Strasse) => linien.push((x.punkte.clone(), false)),
            (true, ZeichnungArt::Grundstueck) => {}
            (false, _) => linien.push((x.umriss(), true)),
        }
    }
    if !strasse {
        let eigen = match ohne {
            Some(Ding::Flaeche(id)) => a.flaeche(id).map(|f| f.pfad.as_str()),
            _ => None,
        };
        let nah = |f: &PlanFlaeche| {
            let [x0, y0, x1, y1] = f.umriss;
            p[0] >= x0 - radius && p[0] <= x1 + radius && p[1] >= y0 - radius && p[1] <= y1 + radius
        };
        for f in a.flaechen.iter().filter(|f| {
            f.art != FlaechenArt::Punkt
                && Some(f.pfad.as_str()) != eigen
                && z.zeigt_flaeche(f)
                && nah(f)
        }) {
            linien.extend(f.ringe.iter().map(|r| (r.clone(), true)));
        }
    }
    let gemeinsam = |q: Punkt| alt.is_some_and(|a| form::abstand(a, q) < 1e-6);
    let ecke = linien
        .iter()
        .flat_map(|l| &l.0)
        .filter(|q| !gemeinsam(**q))
        .map(|q| (form::abstand(p, *q), *q))
        .filter(|q| q.0 <= radius)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, q)) = ecke {
        return q;
    }
    linien
        .iter()
        .flat_map(|(l, zu)| {
            let n = l.len();
            (0..if *zu { n } else { n.saturating_sub(1) }).map(move |i| (l[i], l[(i + 1) % n]))
        })
        .filter(|(a, b)| !gemeinsam(*a) && !gemeinsam(*b))
        .map(|(a, b)| form::auf_strecke(p, a, b))
        .map(|q| (form::abstand(p, q), q))
        .filter(|q| q.0 <= radius)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(p, |q| q.1)
}

/// Was dieses Ziehen ändert.
fn aenderung(
    a: &PlanAnsicht,
    ding: Ding,
    griff: Griff,
    von: Punkt,
    nach: Punkt,
) -> Option<Aenderung> {
    let weg = [nach[0] - von[0], nach[1] - von[1]];
    if griff == Griff::Ganz {
        return Some(Aenderung::Verschoben(ding, weg));
    }
    match ding {
        Ding::Flaeche(id) => {
            let mut ringe = a.flaeche(id)?.ecken();
            match griff {
                Griff::Ecke(r, i) => *ringe.get_mut(r)?.get_mut(i)? = nach,
                Griff::Kante(r, i) => {
                    let ring = ringe.get_mut(r).filter(|r| i < r.len())?;
                    ring.insert(i + 1, nach);
                }
                _ => return None,
            }
            Some(Aenderung::Form(id, ringe))
        }
        Ding::Zeichnung(id) => {
            let z = a.zeichnung(id)?;
            let n = z.punkte.len();
            if z.art == ZeichnungArt::Grundstueck {
                return match griff {
                    Griff::Ecke(_, ecke) if ecke < n => {
                        Some(Aenderung::Ecke(id, Eckenzug::Verschieben { ecke, nach }))
                    }
                    Griff::Kante(_, kante) if kante < n => Some(Aenderung::Ecke(
                        id,
                        Eckenzug::Einfuegen { kante, punkt: nach },
                    )),
                    _ => None,
                };
            }
            let (mut punkte, mut breiten) = (z.punkte.clone(), z.breiten.clone());
            match griff {
                Griff::Ecke(_, i) => *punkte.get_mut(i)? = nach,
                Griff::Kante(_, i) if i + 1 < n => {
                    punkte.insert(i + 1, nach);
                    breiten.insert(i + 1, (breiten[i] + breiten[i + 1]) / 2.0);
                }
                Griff::Breite(i, seite) if i < n => {
                    let q = form::quer(&punkte, i);
                    let l = q[0].hypot(q[1]);
                    let quer = (weg[0] * q[0] + weg[1] * q[1]) / l * seite;
                    breiten[i] = breite_begrenzen(a, breiten[i] + 2.0 * quer / l);
                }
                _ => return None,
            }
            Some(Aenderung::Strasse(id, punkte, breiten))
        }
    }
}

/// Zeigt eine Änderung, ohne sie zu speichern.
fn vorschau(a: &mut PlanAnsicht, x: &Aenderung) {
    let geschwister = |a: &PlanAnsicht, id: i64| {
        a.flaeche(id)
            .map(|f| (f.pfad.clone(), f.kennung.clone()))
            .unwrap_or_default()
    };
    match x {
        Aenderung::Ecke(id, zug) => {
            let mut ringe = a.grundstuecke();
            form::ecke_ziehen(&mut ringe, *id, *zug);
            for (id, ring) in ringe {
                if let Some(z) = a.zeichnungen.iter_mut().find(|z| z.id == id) {
                    z.punkte = ring;
                }
            }
        }
        Aenderung::Strasse(id, punkte, breiten) => {
            if let Some(z) = a.zeichnungen.iter_mut().find(|z| z.id == *id) {
                z.punkte.clone_from(punkte);
                z.breiten.clone_from(breiten);
            }
        }
        Aenderung::Form(id, ringe) => {
            let gleich = geschwister(a, *id);
            for f in &mut a.flaechen {
                if f.pfad == gleich.0 && f.kennung == gleich.1 {
                    f.ringe.clone_from(ringe);
                    f.umriss = geometrie::umriss(ringe);
                }
            }
        }
        Aenderung::Verschoben(Ding::Zeichnung(id), weg) => {
            if let Some(z) = a.zeichnungen.iter_mut().find(|z| z.id == *id) {
                for p in &mut z.punkte {
                    *p = versetzt(*p, *weg);
                }
            }
        }
        Aenderung::Verschoben(Ding::Flaeche(id), weg) => {
            let gleich = geschwister(a, *id);
            for f in &mut a.flaechen {
                if f.pfad == gleich.0 && f.kennung == gleich.1 {
                    for p in f.ringe.iter_mut().flatten() {
                        *p = versetzt(*p, *weg);
                    }
                    f.umriss = geometrie::umriss(&f.ringe);
                    f.anker = f.anker.map(|p| versetzt(p, *weg));
                }
            }
        }
    }
}

/// Wie die Änderung in „Rückgängig“ heißt.
fn name_der_aenderung(a: &PlanAnsicht, d: Ding) -> &'static str {
    match ebene(a, d) {
        Some(Ebene::Grundstuecke) => tr!("Grundstück ändern", "Edit plot"),
        Some(Ebene::Strassen) => tr!("Straße ändern", "Edit street"),
        Some(Ebene::Wasser) => tr!("Wasser ändern", "Edit water"),
        _ => tr!("Haus auf der Karte ändern", "Edit house on the map"),
    }
}

fn laden(p: &mut ProjektTab) -> Result<(), String> {
    p.neu_laden().map_err(|e| e.to_string())
}

fn form_speichern(p: &mut ProjektTab, x: &Aenderung) -> Result<(), String> {
    let ding = match x {
        Aenderung::Ecke(id, _) | Aenderung::Strasse(id, ..) => Ding::Zeichnung(*id),
        Aenderung::Form(id, _) => Ding::Flaeche(*id),
        Aenderung::Verschoben(d, _) => *d,
    };
    let was = p.plan.as_ref().map_or("", |a| name_der_aenderung(a, ding));
    let ergebnis = p.aendern(was, |pr| match x {
        Aenderung::Ecke(id, zug) => pr.grundstueck_ecke(*id, *zug),
        Aenderung::Strasse(id, punkte, breiten) => pr.strasse_formen(*id, punkte, breiten),
        Aenderung::Form(id, ringe) => pr.flaeche_formen(*id, ringe),
        Aenderung::Verschoben(Ding::Zeichnung(id), weg) => pr.zeichnung_verschieben(*id, *weg),
        Aenderung::Verschoben(Ding::Flaeche(id), weg) => pr.flaeche_verschieben(*id, *weg),
    });
    // auch nach einem Fehler: die Vorschau muss weg
    laden(p)?;
    ergebnis?;
    // Beim Speichern können gemeinsame Ecken dazukommen, dann verschiebt sich die Zählung
    let ziel = match x {
        Aenderung::Ecke(_, Eckenzug::Verschieben { nach, .. }) => Some(*nach),
        Aenderung::Ecke(_, Eckenzug::Einfuegen { punkt, .. }) => Some(*punkt),
        _ => None,
    };
    if let (Some(ziel), Some(a)) = (ziel, &p.plan) {
        p.zeichnen.ecke = ecken(a, ding).first().and_then(|r| {
            r.iter()
                .position(|q| form::abstand(*q, ziel) < 1e-6)
                .map(|i| (0, i))
        });
    }
    Ok(())
}

fn haeuser_teilen(text: &str) -> Vec<String> {
    text.split([',', ';'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect()
}

fn angaben(f: &Felder) -> Result<ZeichnungAngaben, String> {
    Ok(ZeichnungAngaben {
        name: Some(f.name.clone()),
        haeuser: haeuser_teilen(&f.haeuser),
        von: crate::karte::jahr(&f.von)?,
        bis: crate::karte::jahr(&f.bis)?,
    })
}

/// Speichert die Felder des Gewählten, falls sie geändert sind.
fn felder_speichern(p: &mut ProjektTab) -> Result<(), String> {
    let z = &p.zeichnen;
    let (Some(d), true, true) = (z.wahl, z.entwurf.is_empty(), z.felder_geaendert()) else {
        return Ok(());
    };
    let f = z.felder.clone();
    let was = p.plan.as_ref().map_or("", |a| name_der_aenderung(a, d));
    match d {
        Ding::Zeichnung(id) => {
            let a = angaben(&f)?;
            p.aendern(was, |pr| pr.zeichnung_angaben(id, &a))?;
        }
        Ding::Flaeche(id) => p.aendern(was, |pr| {
            pr.flaeche_angaben(id, Some(&f.haeuser), Some(&f.name))
        })?,
    }
    p.zeichnen.felder = p.zeichnen.stand.clone();
    laden(p)
}

/// Speichert das neu Gezeichnete; das Werkzeug bleibt für das nächste.
fn entwurf_speichern(p: &mut ProjektTab) -> Result<(), String> {
    let Some(plan) = p.plan_id else {
        return Ok(());
    };
    let z = &p.zeichnen;
    let (punkte, breiten, f) = (z.entwurf.clone(), z.breiten.clone(), z.felder.clone());
    match z.werkzeug {
        Werkzeug::Aendern => return Ok(()),
        Werkzeug::Haus => {
            p.aendern(tr!("Haus zeichnen", "Draw house"), |pr| {
                pr.haus_zeichnen(plan, &punkte, Some(&f.haeuser))
            })?;
        }
        w => {
            let strasse = w == Werkzeug::Strasse;
            let neu = NeueZeichnung {
                art: if strasse {
                    ZeichnungArt::Strasse
                } else {
                    ZeichnungArt::Grundstueck
                },
                punkte,
                breiten,
                angaben: angaben(&f)?,
            };
            let was = if strasse {
                tr!("Straße zeichnen", "Draw street")
            } else {
                tr!("Grundstück zeichnen", "Draw plot")
            };
            p.aendern(was, |pr| pr.zeichnung_anlegen(plan, &neu))?;
        }
    }
    p.zeichnen.entwurf_weg();
    laden(p)
}

/// Eine Straße, die vor dem Zeichnen benannt wurde, ist mit dem letzten Punkt gespeichert.
fn benannte_strasse_speichern(p: &mut ProjektTab) -> Result<(), String> {
    let z = &p.zeichnen;
    if z.fertig && z.werkzeug == Werkzeug::Strasse && !z.felder.name.trim().is_empty() {
        entwurf_speichern(p)
    } else {
        Ok(())
    }
}

/// Schließt die Form und schlägt die Häuser vor, die darin stehen.
fn schliessen(z: &mut Zustand, a: &PlanAnsicht) {
    let genug = if z.werkzeug == Werkzeug::Strasse {
        2
    } else {
        3
    };
    if z.fertig || z.entwurf.len() < genug {
        return;
    }
    z.fertig = true;
    if !z.felder.haeuser.is_empty() {
        return;
    }
    z.felder.haeuser = match z.werkzeug {
        Werkzeug::Grundstueck => a.haeuser_in(&z.entwurf).join(", "),
        // Ein Umriss um einen Punkt ersetzt ihn
        Werkzeug::Haus => a
            .flaechen
            .iter()
            .filter(|f| f.art == FlaechenArt::Punkt)
            .find(|f| {
                let [x, y] = f.mitte();
                geometrie::enthaelt(std::slice::from_ref(&z.entwurf), x, y)
            })
            .and_then(|f| f.nr.clone())
            .unwrap_or_default(),
        _ => String::new(),
    };
}

/// So viel weiter als das übrige Einrasten zieht die erste Ecke an, in `radius`.
const MAGNET: f64 = 1.8;

/// Wo der nächste Punkt hinkommt. Bei einem Umriss zieht die erste Ecke an, sobald er sich
/// schließen lässt; etwas weiter weg gehen fremde Ecken und Kanten vor.
fn naechster_punkt(z: &Zustand, a: &PlanAnsicht, stelle: Punkt, radius: f64) -> Punkt {
    let strasse = z.werkzeug == Werkzeug::Strasse;
    let p = einrasten(z, a, stelle, radius, strasse, None, None);
    match z.entwurf.first() {
        Some(erste) if !strasse && z.entwurf.len() > 2 => {
            let weit = form::abstand(*erste, stelle);
            if weit <= radius || (weit <= radius * MAGNET && p == stelle) {
                *erste
            } else {
                p
            }
        }
        _ => p,
    }
}

fn punkt_setzen(z: &mut Zustand, a: &PlanAnsicht, stelle: Punkt, radius: f64) {
    if z.fertig {
        return;
    }
    let strasse = z.werkzeug == Werkzeug::Strasse;
    let p = naechster_punkt(z, a, stelle, radius);
    let letzte = (z.entwurf.last()).is_some_and(|q| form::abstand(*q, stelle) <= radius);
    let zu = if strasse {
        letzte && z.entwurf.len() > 1
    } else {
        z.entwurf.len() > 2 && (letzte || z.entwurf.first() == Some(&p))
    };
    if zu {
        schliessen(z, a);
        return;
    }
    if z.entwurf
        .last()
        .is_some_and(|q| form::abstand(*q, p) < 1e-9)
    {
        return;
    }
    z.entwurf.push(p);
    if strasse {
        z.breiten.push(z.breite);
    }
}

fn ziehen(p: &mut ProjektTab, griff: Griff, von: Punkt, nach: Punkt, radius: f64) {
    let Some(ding) = p.zeichnen.wahl else {
        return;
    };
    if p.zeichnen.zug.is_none() {
        let Some(vorher) = p.plan.clone() else { return };
        p.zeichnen.zug = Some(Zug {
            vorher,
            aenderung: None,
        });
        p.zeichnen.ecke = match griff {
            Griff::Ecke(r, i) => Some((r, i)),
            Griff::Kante(r, i) => Some((r, i + 1)),
            Griff::Breite(i, _) => Some((0, i)),
            Griff::Ganz => None,
        };
    }
    let Some(mut zug) = p.zeichnen.zug.take() else {
        return;
    };
    let a = &zug.vorher;
    let nach = match griff {
        Griff::Ecke(..) | Griff::Kante(..) => {
            let alt = match griff {
                Griff::Ecke(r, i) => ecken(a, ding).get(r).and_then(|r| r.get(i)).copied(),
                _ => None,
            };
            let strasse = matches!(ding, Ding::Zeichnung(id)
                if a.zeichnung(id).is_some_and(|z| z.art == ZeichnungArt::Strasse));
            einrasten(&p.zeichnen, a, nach, radius, strasse, Some(ding), alt)
        }
        _ => nach,
    };
    zug.aenderung = aenderung(a, ding, griff, von, nach);
    let mut neu = zug.vorher.clone();
    if let Some(x) = &zug.aenderung {
        vorschau(&mut neu, x);
    }
    p.plan = Some(neu);
    p.zeichnen.zug = Some(zug);
}

fn ecke_loeschen(p: &mut ProjektTab) -> Result<(), String> {
    let (Some(d), Some((r, i)), Some(a)) = (p.zeichnen.wahl, p.zeichnen.ecke, &p.plan) else {
        return Ok(());
    };
    let x = match d {
        Ding::Flaeche(id) => {
            let mut ringe = ecken(a, d);
            let Some(ring) = ringe.get_mut(r).filter(|r| i < r.len()) else {
                return Ok(());
            };
            if ring.len() <= 3 {
                return Err(tr!(
                    "Es braucht mindestens drei Ecken.",
                    "At least three corners are needed."
                )
                .into());
            }
            ring.remove(i);
            Aenderung::Form(id, ringe)
        }
        Ding::Zeichnung(id) => {
            let Some(z) = a.zeichnung(id) else {
                return Ok(());
            };
            if z.art == ZeichnungArt::Grundstueck {
                Aenderung::Ecke(id, Eckenzug::Loeschen { ecke: i })
            } else {
                let (mut punkte, mut breiten) = (z.punkte.clone(), z.breiten.clone());
                if i < punkte.len() {
                    punkte.remove(i);
                    breiten.remove(i);
                }
                Aenderung::Strasse(id, punkte, breiten)
            }
        }
    };
    form_speichern(p, &x)?;
    p.zeichnen.ecke = None;
    Ok(())
}

/// Ändert die Breite der gewählten Straße am gewählten Punkt, ohne Punkt überall. `faktor` ist
/// `None` für „Überall so breit“.
fn breite_aendern(p: &mut ProjektTab, faktor: Option<f64>) -> Result<(), String> {
    let z = &mut p.zeichnen;
    let Some(a) = &p.plan else { return Ok(()) };
    if z.werkzeug == Werkzeug::Strasse {
        z.breite = breite_begrenzen(a, z.breite * faktor.unwrap_or(1.0));
        return Ok(());
    }
    let Some(Ding::Zeichnung(id)) = z.wahl else {
        return Ok(());
    };
    let Some(s) = a.zeichnung(id).filter(|s| s.art == ZeichnungArt::Strasse) else {
        return Ok(());
    };
    let punkt = z.ecke.map(|e| e.1).filter(|i| *i < s.breiten.len());
    let breiten = match (faktor, punkt) {
        (Some(f), punkt) => s
            .breiten
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if punkt.is_none_or(|p| p == i) {
                    breite_begrenzen(a, b * f)
                } else {
                    *b
                }
            })
            .collect(),
        (None, Some(i)) => vec![s.breiten[i]; s.breiten.len()],
        (None, None) => return Ok(()),
    };
    let x = Aenderung::Strasse(id, s.punkte.clone(), breiten);
    form_speichern(p, &x)
}

fn loeschen(p: &mut ProjektTab) -> Result<(), String> {
    let Some(d) = p.zeichnen.wahl else {
        return Ok(());
    };
    let was = match p.plan.as_ref().and_then(|a| ebene(a, d)) {
        Some(Ebene::Grundstuecke) => tr!("Grundstück löschen", "Delete plot"),
        Some(Ebene::Strassen) => tr!("Straße löschen", "Delete street"),
        Some(Ebene::Wasser) => tr!("Wasser löschen", "Delete water"),
        _ => tr!("Haus von der Karte nehmen", "Remove house from the map"),
    };
    p.aendern(was, |pr| match d {
        Ding::Flaeche(id) => pr.flaeche_loeschen(id),
        Ding::Zeichnung(id) => pr.zeichnung_loeschen(id),
    })?;
    p.zeichnen.wahl = None;
    laden(p)
}

/// Das Haus, das zum Gewählten gehört: (Zählung, Nummer).
fn haus_der_wahl(p: &ProjektTab) -> Option<(i64, String)> {
    let a = p.plan.as_ref()?;
    let nr = match p.zeichnen.wahl? {
        Ding::Flaeche(id) => a.flaeche(id)?.nr.clone()?,
        Ding::Zeichnung(id) => a.zeichnung(id)?.haeuser.first()?.1.clone(),
    };
    Some((a.plan.zaehlung_id, nr))
}

/// Rollt die Liste zum Gewählten.
fn zur_zeile(p: &ProjektTab) -> Task<Message> {
    let Some(y) = leisten::stelle_der_wahl(p) else {
        return Task::none();
    };
    iced::widget::operation::scroll_to(
        leisten::liste_id(),
        iced::widget::operation::AbsoluteOffset {
            x: 0.0,
            y: (y - 120.0).max(0.0),
        },
    )
}

/// Verarbeitet alle Nachrichten des Bearbeitens.
pub fn update(app: &mut App, n: Nachricht) -> Task<Message> {
    let Some(p) = app.projekt_mut() else {
        return Task::none();
    };
    let mut rollen = false;
    let mut haus = None;
    let zum_namen = matches!(n, Nachricht::Werkzeug(Werkzeug::Strasse));
    let ergebnis = match n {
        Nachricht::Umschalten => felder_speichern(p).map(|()| {
            let z = &mut p.zeichnen;
            z.offen = !z.offen;
            z.wahl = None;
            z.ecke = None;
            z.werkzeug = Werkzeug::Aendern;
            z.verborgen.clear();
            z.entwurf_weg();
            p.karte_schwebe = None;
            p.karte_auswahl = None;
            p.karte_setzen = None;
            p.workspace = Workspace::Karte;
        }),
        Nachricht::Werkzeug(w) => felder_speichern(p).map(|()| {
            let z = &mut p.zeichnen;
            if z.werkzeug != w {
                z.werkzeug = w;
                z.wahl = None;
                z.ecke = None;
                z.zeiger = None;
                z.entwurf_weg();
            }
            p.karte_setzen = None;
        }),
        Nachricht::Waehlen(d) => felder_speichern(p).map(|()| {
            let Some(a) = &p.plan else { return };
            let z = &mut p.zeichnen;
            z.werkzeug = Werkzeug::Aendern;
            z.entwurf_weg();
            z.waehlen(a, Some(d));
            p.karte_setzen = None;
            if p.karten_sicht.zoom > 1.0 {
                p.karten_sicht.mitte = mitte(a, d).or(p.karten_sicht.mitte);
            }
        }),
        Nachricht::Gruppe(e) => {
            umschalten(&mut p.zeichnen.gruppen, e);
            Ok(())
        }
        Nachricht::Auge(e) => felder_speichern(p).map(|()| {
            umschalten(&mut p.zeichnen.verborgen, e);
            p.zeichnen.angleichen(p.plan.as_ref());
        }),
        Nachricht::Jahr(j) => felder_speichern(p).map(|()| {
            p.zeichnen.jahr = j;
            p.zeichnen.angleichen(p.plan.as_ref());
        }),
        Nachricht::Haeuser(t) => {
            p.zeichnen.felder.haeuser = t;
            Ok(())
        }
        Nachricht::Name(t) => {
            p.zeichnen.felder.name = t;
            Ok(())
        }
        Nachricht::Von(t) => {
            p.zeichnen.felder.von = t;
            Ok(())
        }
        Nachricht::Bis(t) => {
            p.zeichnen.felder.bis = t;
            Ok(())
        }
        Nachricht::Zeiger { stelle, radius } => {
            if let Some(a) = &p.plan {
                p.zeichnen.zeiger = stelle.map(|s| naechster_punkt(&p.zeichnen, a, s, radius));
            }
            Ok(())
        }
        Nachricht::Klick {
            stelle,
            radius,
            griff,
        } => match (p.zeichnen.werkzeug, griff) {
            (Werkzeug::Aendern, Some(Griff::Ecke(r, i))) => {
                p.zeichnen.ecke = Some((r, i));
                Ok(())
            }
            (Werkzeug::Aendern, Some(Griff::Breite(i, _))) => {
                p.zeichnen.ecke = Some((0, i));
                Ok(())
            }
            (Werkzeug::Aendern, _) => felder_speichern(p).map(|()| {
                if let Some(a) = &p.plan {
                    let wahl = p.zeichnen.treffer(a, stelle);
                    p.zeichnen.waehlen(a, wahl);
                    rollen = true;
                }
            }),
            _ => {
                if let Some(a) = &p.plan {
                    punkt_setzen(&mut p.zeichnen, a, stelle, radius);
                }
                benannte_strasse_speichern(p)
            }
        },
        Nachricht::Ziehen {
            griff,
            von,
            nach,
            radius,
        } => {
            ziehen(p, griff, von, nach, radius);
            Ok(())
        }
        Nachricht::Losgelassen => match p.zeichnen.zug.take() {
            Some(Zug {
                aenderung: Some(x), ..
            }) => form_speichern(p, &x),
            _ => Ok(()),
        },
        Nachricht::Breite(f) => breite_aendern(p, Some(f)),
        Nachricht::UeberallSoBreit => breite_aendern(p, None),
        // Taste, die auch in anderen Bereichen ankommt
        Nachricht::Fertig if p.workspace != Workspace::Karte => Ok(()),
        Nachricht::Fertig => {
            if let Some(a) = &p.plan {
                schliessen(&mut p.zeichnen, a);
            }
            benannte_strasse_speichern(p)
        }
        Nachricht::Speichern if p.zeichnen.fertig => entwurf_speichern(p),
        Nachricht::Speichern => felder_speichern(p),
        Nachricht::Verwerfen => {
            p.zeichnen.punkte_weg();
            Ok(())
        }
        Nachricht::EckeLoeschen if p.workspace != Workspace::Karte || !p.zeichnen.offen => Ok(()),
        Nachricht::EckeLoeschen => ecke_loeschen(p),
        Nachricht::WieImPlan => match p.zeichnen.wahl {
            Some(Ding::Flaeche(id)) => p
                .aendern(tr!("Wieder wie im Plan", "Back to the plan"), |pr| {
                    pr.flaeche_wie_im_plan(id)
                })
                .and_then(|()| laden(p)),
            _ => Ok(()),
        },
        Nachricht::Loeschen => loeschen(p),
        Nachricht::HausAnsehen => felder_speichern(p).map(|()| haus = haus_der_wahl(p)),
    };
    let task = if rollen {
        zur_zeile(p)
    } else if zum_namen {
        iced::widget::operation::focus(leisten::strassenname_id())
    } else {
        Task::none()
    };
    match ergebnis {
        Err(e) => app.melden(e, true),
        Ok(()) => {
            if let Some((z, nr)) = haus {
                crate::karte::haus_zeigen(app, z, &nr);
            }
        }
    }
    task
}

fn umschalten(liste: &mut Vec<Ebene>, e: Ebene) {
    match liste.iter().position(|x| *x == e) {
        Some(i) => {
            liste.remove(i);
        }
        None => liste.push(e),
    }
}
