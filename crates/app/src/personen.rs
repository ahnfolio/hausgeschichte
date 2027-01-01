//! Prüfen › Personen: gleich oder ähnlich geschriebene Personen in verschiedenen Häusern,
//! nebeneinander zum Anhaken, dazu Erledigtes und als verschieden Entschiedenes. Knöpfe wirken
//! nur auf die Angehakten; jede Entscheidung ist ein Schritt im Verlauf, Strg+Z nimmt sie zurück.

use iced::widget::{Row, button, checkbox, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kern::{
    Einschaetzung, Gegenueber, HausKennung, Hindernis, Hinweis, KandidatPerson, Merkmal,
    PersonAnsicht, PersonenKandidat, Zeichen, ZuordnungsStatus,
};

use crate::anordnung::Teil;
use crate::anzeige;
use crate::app::{App, Message, ProjektTab, PruefArt, Workspace};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// Zwei Personen einer Gruppe mit ihrem Hinweis.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonenPaar {
    /// Die frühere Person (nach Zeitraum).
    pub a: KandidatPerson,
    /// Die spätere Person.
    pub b: KandidatPerson,
    pub hinweis: Hinweis,
}

/// Das Paar `h` einer Gruppe.
pub fn paar_von(g: &PersonenKandidat, h: &Hinweis) -> Option<PersonenPaar> {
    let person = |id: i64| g.personen.iter().find(|p| p.id == id).cloned();
    Some(PersonenPaar {
        a: person(h.a)?,
        b: person(h.b)?,
        hinweis: h.clone(),
    })
}

/// Teil der Liste links; einer ist aufgeklappt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Abschnitt {
    #[default]
    Offen,
    Erledigt,
    Verschieden,
}

impl Abschnitt {
    pub const ALLE: [Abschnitt; 3] = [
        Abschnitt::Offen,
        Abschnitt::Erledigt,
        Abschnitt::Verschieden,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Abschnitt::Offen => tr!("Zu vergleichen", "To compare"),
            Abschnitt::Erledigt => tr!("Erledigt", "Done"),
            Abschnitt::Verschieden => tr!(
                "Gleicher Name, verschiedene Personen",
                "Same name, different persons"
            ),
        }
    }
}

/// So viele Einträge zeigt die Liste links mindestens; dahinter nur eine Zeile mit der Zahl.
const LISTE_MAX: usize = 200;

/// Schmaler wird eine Spalte des Vergleichs nicht.
const SPALTE_MIN: f32 = 270.0;
const MERKMAL_BREITE: f32 = 76.0;

/// Filter der Arbeitsliste nach Einschätzung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaarFilter {
    #[default]
    Alle,
    GleichesHaus,
    BuergerBesitzer,
    Umzug,
    Generation,
    GleicheQuelle,
    AltJung,
    Gemeinsam,
}

impl PaarFilter {
    pub const ALLE: [PaarFilter; 8] = [
        PaarFilter::Alle,
        PaarFilter::GleichesHaus,
        PaarFilter::BuergerBesitzer,
        PaarFilter::Gemeinsam,
        PaarFilter::Umzug,
        PaarFilter::Generation,
        PaarFilter::AltJung,
        PaarFilter::GleicheQuelle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PaarFilter::Alle => tr!("Alle", "All"),
            PaarFilter::GleichesHaus => tr!("Gleiches Haus", "Same house"),
            PaarFilter::BuergerBesitzer => tr!(
                "Bürgerbuch ↔ Brandkataster",
                "Citizens’ register ↔ fire insurance register"
            ),
            PaarFilter::Umzug => tr!("Umzug?", "Moved?"),
            PaarFilter::Generation => tr!("Generation?", "Generation?"),
            PaarFilter::GleicheQuelle => tr!("Dieselbe Quelle", "Same source"),
            PaarFilter::AltJung => tr!("Alt → Jung", "Elder → younger"),
            PaarFilter::Gemeinsam => tr!("Beruf oder Familie gleich", "Same occupation or family"),
        }
    }

    /// Gehört das Paar dazu? Ein Paar mit mehreren Einschätzungen steht unter jeder, eine Gruppe
    /// unter jeder ihrer Paare.
    pub fn passt(self, h: &Hinweis) -> bool {
        let art = |e: &Einschaetzung| match self {
            PaarFilter::Alle => true,
            PaarFilter::GleichesHaus => matches!(e, Einschaetzung::GleichesHaus { .. }),
            PaarFilter::BuergerBesitzer => matches!(e, Einschaetzung::BuergerBesitzer { .. }),
            PaarFilter::Umzug => matches!(e, Einschaetzung::Umzug),
            PaarFilter::Generation => matches!(e, Einschaetzung::Generation { .. }),
            PaarFilter::GleicheQuelle => matches!(e, Einschaetzung::GleicheQuelle { .. }),
            PaarFilter::AltJung => matches!(e, Einschaetzung::AltJung { .. }),
            PaarFilter::Gemeinsam => matches!(e, Einschaetzung::Gemeinsam { .. }),
        };
        self == PaarFilter::Alle || h.einschaetzungen.iter().any(art)
    }
}

impl ProjektTab {
    /// Rechnet die Gruppen neu (auf Zellingen etwa 0,25 s) und lädt die gewählte.
    pub fn personen_laden(&mut self) -> kern::Result<()> {
        let mut gruppen = self.projekt.personen_ueber_haeuser()?;
        // zuerst die stärksten Hinweise, darin seltene Namen vor häufigen
        gruppen.sort_by_cached_key(|g| {
            let erste = g.personen.first().map(|p| (p.name.clone(), p.id));
            (g.staerke(), g.haeufigkeit, erste)
        });
        self.personen_gruppen = gruppen;
        self.personen_erledigt = self.projekt.personen_zusammengefuehrte()?;
        self.personen_verschiedene = self.projekt.personen_verschiedene()?;
        self.personen_geladen = true;
        self.personen_aktuell_laden()
    }

    /// Paare einer Gruppe nach Fokus und Filter.
    fn personen_hinweise<'a>(
        &self,
        g: &'a PersonenKandidat,
        f: PaarFilter,
    ) -> impl Iterator<Item = &'a Hinweis> {
        let fokus = self.personen_fokus;
        g.hinweise
            .iter()
            .filter(move |h| fokus.is_none_or(|id| h.a == id || h.b == id) && f.passt(h))
    }

    /// Gruppen unter einem Filter, mit Fokus und dem Schalter „Häufige Namen ausblenden“.
    fn personen_gefiltert(&self, f: PaarFilter) -> impl Iterator<Item = &PersonenKandidat> {
        self.personen_gruppen.iter().filter(move |g| {
            !(self.personen_ohne_haeufige && g.haeufig())
                && self.personen_hinweise(g, f).next().is_some()
        })
    }

    /// Die Arbeitsliste „Zu vergleichen“, wie sie links steht.
    pub fn personen_sichtbar(&self) -> Vec<&PersonenKandidat> {
        self.personen_gefiltert(self.personen_filter).collect()
    }

    /// Anzahl der Gruppen unter einem Filter (mit Fokus und Schalter).
    pub fn personen_anzahl(&self, f: PaarFilter) -> usize {
        self.personen_gefiltert(f).count()
    }

    /// Wie viele andere Personen dieser ähnlich sind (ohne Filter).
    pub fn personen_aehnliche_von(&self, person: i64) -> usize {
        self.personen_gruppen
            .iter()
            .flat_map(|g| &g.hinweise)
            .filter(|h| h.a == person || h.b == person)
            .count()
    }

    /// Zahl der Einträge eines Abschnitts.
    pub fn personen_im_abschnitt(&self, a: Abschnitt) -> usize {
        match a {
            Abschnitt::Offen => self.personen_anzahl(self.personen_filter),
            Abschnitt::Erledigt => self.personen_erledigt.len(),
            Abschnitt::Verschieden => self.personen_verschiedene.len(),
        }
    }

    /// Die Personen jedes Eintrags im aufgeklappten Abschnitt.
    fn personen_faelle(&self) -> Vec<Vec<i64>> {
        match self.personen_abschnitt {
            Abschnitt::Offen => self
                .personen_gefiltert(self.personen_filter)
                .map(|g| g.personen.iter().map(|p| p.id).collect())
                .collect(),
            Abschnitt::Erledigt => self.personen_erledigt.iter().map(|p| vec![p.id]).collect(),
            Abschnitt::Verschieden => self
                .personen_verschiedene
                .iter()
                .map(|v| v.personen.iter().map(|p| p.id).collect())
                .collect(),
        }
    }

    /// Die Personen der gezeigten Spalten.
    pub fn personen_spalten(&self) -> Vec<i64> {
        let g = self.personen_gegenueber.as_ref();
        g.map_or_else(Vec::new, |g| g.personen.iter().map(|p| p.id).collect())
    }

    /// Wer vorab angehakt ist: das Paar mit dem stärksten Hinweis, der zum Filter passt. Schon
    /// Entschiedene alle.
    fn personen_vorschlag(&self, ids: &[i64]) -> Vec<i64> {
        if self.personen_abschnitt != Abschnitt::Offen {
            return ids.to_vec();
        }
        self.personen_sichtbar()
            .get(self.personen_pos)
            .and_then(|g| self.personen_hinweise(g, self.personen_filter).next())
            .map_or_else(Vec::new, |h| vec![h.a, h.b])
    }

    /// Hält die Position in der Liste und lädt die Personen des Eintrags mit ihren Nennungen.
    /// Häkchen bleiben, solange dieselben Personen dastehen.
    pub fn personen_aktuell_laden(&mut self) -> kern::Result<()> {
        let faelle = self.personen_faelle();
        self.personen_pos = self.personen_pos.min(faelle.len().saturating_sub(1));
        let mut ids = faelle
            .into_iter()
            .nth(self.personen_pos)
            .unwrap_or_default();
        // bei häufigen Namen stehen Dutzende nebeneinander: Die vorab Angehakten zuerst
        let vorschlag = self.personen_vorschlag(&ids);
        ids.sort_by_key(|id| !vorschlag.contains(id));
        let bisher = self.personen_spalten();
        let dieselben = bisher.len() == ids.len() && ids.iter().all(|id| bisher.contains(id));
        if self.personen_gegenueber.is_none() || !dieselben {
            self.personen_haken = vorschlag;
            self.personen_name = None;
            // die Richtung Vater → Sohn wieder nach Zeitraum
            self.personen_umgedreht = false;
        }
        self.personen_gegenueber = Some(self.projekt.gegenueber(&ids)?);
        let mut ansichten = Vec::new();
        for id in ids {
            ansichten.extend(self.projekt.person_ansicht(id)?);
        }
        self.personen_ansichten = ansichten;
        Ok(())
    }

    /// Lädt mit `laden` neu und bleibt bei dem Eintrag, der eine der Personen `ids` enthält.
    pub fn personen_bleiben(
        &mut self,
        ids: &[i64],
        laden: impl FnOnce(&mut Self) -> kern::Result<()>,
    ) -> kern::Result<()> {
        let bisher = self.personen_gegenueber.is_some().then(|| {
            let haken = self.personen_haken.clone();
            (haken, self.personen_name, self.personen_umgedreht)
        });
        laden(self)?;
        let faelle = self.personen_faelle();
        let hier = |f: &Vec<i64>| f.iter().any(|id| ids.contains(id));
        if !faelle.get(self.personen_pos).is_some_and(hier)
            && let Some(i) = faelle.iter().position(hier)
        {
            self.personen_pos = i;
            self.personen_aktuell_laden()?;
        }
        // unterwegs kann ein anderer Eintrag dagestanden haben
        if let Some(b) = bisher.filter(|_| self.personen_spalten() == ids) {
            (
                self.personen_haken,
                self.personen_name,
                self.personen_umgedreht,
            ) = b;
        }
        Ok(())
    }

    /// Die angehakten Personen in der Reihenfolge der Spalten.
    pub fn personen_angehakt(&self) -> Vec<i64> {
        let mut ids = self.personen_spalten();
        ids.retain(|id| self.personen_haken.contains(id));
        ids
    }

    /// Herkunft-Leiste: die Person der gewählten Nennung mit allen Häusern, und wie viele
    /// ähnliche sie in anderen Häusern hat.
    pub fn herkunft_laden(&mut self) -> kern::Result<()> {
        let person = self
            .haus
            .as_ref()
            .zip(self.auswahl)
            .and_then(|(h, e)| crate::haeuser::person_der_auswahl(h, e))
            .map(|n| n.person_id);
        let Some(id) = person else {
            self.herkunft_person = None;
            self.herkunft_aehnliche = 0;
            return Ok(());
        };
        if !self.personen_geladen {
            self.personen_laden()?;
        }
        self.herkunft_person = self.projekt.person_ansicht(id)?;
        self.herkunft_aehnliche = self.personen_aehnliche_von(id);
        Ok(())
    }
}

/// „Adam Blaß, Nr. 183 (Zählung 1796)“.
fn kurz(k: &KandidatPerson) -> String {
    match k.haeuser.first() {
        Some(h) if k.haeuser.len() > 1 => {
            trf!("{}, {} u. a.", "{}, {} and others", k.name, h.bezeichnung())
        }
        Some(h) => format!("{}, {}", k.name, h.bezeichnung()),
        None => k.name.clone(),
    }
}

fn haus_kurz(k: &KandidatPerson) -> String {
    k.haeuser
        .first()
        .map(HausKennung::bezeichnung)
        .unwrap_or_else(|| tr!("ohne Haus", "no house").into())
}

/// Hinweis für Menschen, z. B. „Generation? 71 Jahre Abstand“.
pub fn hinweis_text(e: &Einschaetzung, paar: &PersonenPaar) -> String {
    match e {
        Einschaetzung::GleichesHaus {
            status,
            frueher,
            spaeter,
        } => trf!(
            "Gleiches Haus, andere Zählung ({}): {} → {}",
            "Same house, other numbering ({}): {} → {}",
            if *status == ZuordnungsStatus::Sicher {
                tr!("sicher", "certain")
            } else {
                tr!("Vorschlag", "Suggestion")
            },
            frueher.bezeichnung(),
            spaeter.bezeichnung()
        ),
        Einschaetzung::BuergerBesitzer { buerger, besitzer } => trf!(
            "Bürgerbuch ↔ Brandkataster: Bürger in {}, Besitzer in {}",
            "Citizens’ register ↔ fire insurance register: citizen in {}, owner in {}",
            buerger.bezeichnung(),
            besitzer.bezeichnung()
        ),
        Einschaetzung::Umzug => {
            let zeit = |k: &KandidatPerson| {
                k.zeitraum
                    .map(|z| format!(", {}", z.als_text()))
                    .unwrap_or_default()
            };
            trf!(
                "Umzug? {}{} → {}{}",
                "Moved? {}{} → {}{}",
                haus_kurz(&paar.a),
                zeit(&paar.a),
                haus_kurz(&paar.b),
                zeit(&paar.b)
            )
        }
        Einschaetzung::Generation { abstand } => trf!(
            "Generation? {abstand} Jahre Abstand",
            "Generation? {abstand} years apart"
        ),
        Einschaetzung::GleicheQuelle { quelle } => {
            trf!(
                "Zwei Häuser in derselben Quelle ({quelle}): eher zwei Personen",
                "Two houses in the same source ({quelle}): more likely two persons"
            )
        }
        Einschaetzung::AltJung { alt } => {
            let (a, j) = if *alt == paar.a.id {
                (&paar.a, &paar.b)
            } else {
                (&paar.b, &paar.a)
            };
            trf!(
                "„alt“ und „jung“: zwei Personen. Vater → Sohn? {} (alt) → {} (jung)",
                "“alt” (elder) and “jung” (younger): two persons. Father → son? {} (alt) → {} (jung)",
                kurz(a),
                kurz(j)
            )
        }
        Einschaetzung::Gemeinsam { was, .. } => gross(&was.join(", ")),
    }
}

/// Erster Buchstabe groß.
fn gross(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|x| x.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Kurzer Hinweis für die Arbeitsliste (die Häuser stehen dort schon darüber).
fn hinweis_kurz(e: &Einschaetzung) -> String {
    match e {
        Einschaetzung::GleichesHaus { status, .. } => trf!(
            "Gleiches Haus, andere Zählung ({})",
            "Same house, other numbering ({})",
            if *status == ZuordnungsStatus::Sicher {
                tr!("sicher", "certain")
            } else {
                tr!("Vorschlag", "Suggestion")
            }
        ),
        Einschaetzung::BuergerBesitzer { .. } => tr!(
            "Bürgerbuch ↔ Brandkataster: Bürger und Besitzer",
            "Citizens’ register ↔ fire insurance register: citizen and owner"
        )
        .into(),
        Einschaetzung::Umzug => tr!(
            "Umzug? Zeiträume schließen aneinander an",
            "Moved? The periods follow one another"
        )
        .into(),
        Einschaetzung::Generation { abstand } => trf!(
            "Generation? {abstand} Jahre Abstand",
            "Generation? {abstand} years apart"
        ),
        Einschaetzung::GleicheQuelle { quelle } => {
            trf!("Dieselbe Quelle ({quelle})", "Same source ({quelle})")
        }
        Einschaetzung::AltJung { .. } => tr!(
            "„alt“ und „jung“: Vater → Sohn?",
            "“alt” and “jung”: father → son?"
        )
        .into(),
        Einschaetzung::Gemeinsam { was, .. } => gross(&was.join(", ")),
    }
}

/// Die Einschätzungen eines Paares, die leitende zuerst.
fn hinweise(paar: &PersonenPaar) -> Vec<String> {
    let leitend = paar.hinweis.leitend();
    let mut v: Vec<String> = leitend.iter().map(|e| hinweis_text(e, paar)).collect();
    for e in &paar.hinweis.einschaetzungen {
        if Some(e) != leitend {
            v.push(hinweis_text(e, paar));
        }
    }
    if v.is_empty() {
        v.push(
            tr!(
                "Ähnlich geschrieben, sonst kein Hinweis",
                "Spelled similarly, no other clue"
            )
            .into(),
        );
    }
    v
}

fn nennungen_zahl(a: &PersonAnsicht) -> usize {
    a.haeuser.iter().map(|h| h.nennungen.len()).sum()
}

/// Die Schreibweisen der Angehakten, jede mit der Person, die sie trägt und die meisten
/// Nennungen hat (bei Gleichstand die frühere).
fn schreibweisen(p: &ProjektTab) -> Vec<(&str, i64)> {
    let zahl = |id: i64| {
        let a = p.personen_ansichten.iter().find(|a| a.id == id);
        a.map_or(0, nennungen_zahl)
    };
    let mut aus: Vec<(&str, i64)> = Vec::new();
    for id in p.personen_angehakt() {
        let Some(a) = p.personen_ansichten.iter().find(|a| a.id == id) else {
            continue;
        };
        match aus.iter_mut().find(|x| x.0 == a.name) {
            Some(x) if zahl(id) > zahl(x.1) => x.1 = id,
            Some(_) => {}
            None => aus.push((&a.name, id)),
        }
    }
    // stabil: bei gleich vielen die frühere zuerst
    aus.sort_by_key(|x| std::cmp::Reverse(zahl(x.1)));
    aus
}

/// Wer beim Zusammenführen bleibt: die Person mit dem gewählten Namen, sonst die mit den
/// meisten Nennungen.
fn behalten(p: &ProjektTab) -> Option<i64> {
    let namen = schreibweisen(p);
    p.personen_name
        .filter(|id| namen.iter().any(|n| n.1 == *id))
        .or(namen.first().map(|n| n.1))
}

/// (Vater, Sohn), wenn genau zwei angehakt sind: nach Zeitraum, bei „alt“ und „jung“ ist der
/// Alte der Vater.
fn richtung(p: &ProjektTab) -> Option<(&KandidatPerson, &KandidatPerson)> {
    let [a, b] = p.personen_angehakt()[..] else {
        return None;
    };
    let g = p.personen_gegenueber.as_ref()?;
    let person = |id: i64| g.personen.iter().find(|p| p.id == id);
    let (a, b) = (person(a)?, person(b)?);
    let frueh = |k: &KandidatPerson| (k.zeitraum.map_or(i32::MAX, |z| z.von), k.id);
    let (a, b) = if frueh(b) < frueh(a) { (b, a) } else { (a, b) };
    let (v, s) = if g.alt(b.id) && !g.alt(a.id) {
        (b, a)
    } else {
        (a, b)
    };
    Some(if p.personen_umgedreht { (s, v) } else { (v, s) })
}

/// Warum die Angehakten nicht dieselbe Person sein können. Unter „verschiedene Personen“ hindert
/// die frühere Entscheidung nicht: Sie wird gerade geändert.
fn hindernis(p: &ProjektTab) -> Option<String> {
    let g = p.personen_gegenueber.as_ref()?;
    let (was, a, b) = g
        .hindernisse(&p.personen_angehakt())
        .into_iter()
        .find(|h| h.0 != Hindernis::Verschieden || p.personen_abschnitt == Abschnitt::Offen)?;
    let wer = |id: i64| g.personen.iter().find(|p| p.id == id).map(kurz);
    let (a, b) = (wer(a)?, wer(b)?);
    Some(match was {
        Hindernis::VaterSohn => trf!(
            "{a} und {b} sind als Vater und Sohn verknüpft.",
            "{a} and {b} are linked as father and son."
        ),
        Hindernis::Verschieden => trf!(
            "{a} und {b} sind als verschieden markiert.",
            "{a} and {b} are marked as different."
        ),
        Hindernis::AltJung => trf!(
            "„alt“ und „jung“ sind zwei Personen: {a} und {b}.",
            "“alt” (elder) and “jung” (younger) are two persons: {a} and {b}."
        ),
    })
}

pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut meldung: Option<(String, bool)> = None;
    let mut neu = false;
    let ids = p.personen_angehakt();
    let spalten = p.personen_spalten();
    match m {
        Message::PersonenAbschnitt(a) => {
            p.personen_abschnitt = a;
            p.personen_pos = 0;
            p.personen_gegenueber = None;
        }
        Message::PersonenGehe(i) => p.personen_pos = i,
        Message::PersonenWeiter => {
            if p.personen_pos + 1 < p.personen_im_abschnitt(p.personen_abschnitt) {
                p.personen_pos += 1;
            }
        }
        Message::PersonenFilter(f) => {
            p.personen_filter = f;
            p.personen_pos = 0;
            p.personen_gegenueber = None;
        }
        Message::PersonenHaeufigAusblenden(an) => {
            p.personen_ohne_haeufige = an;
            p.personen_pos = 0;
        }
        Message::PersonenHaken { person, an } => {
            p.personen_haken.retain(|id| *id != person);
            if an {
                p.personen_haken.push(person);
            }
            p.personen_umgedreht = false;
            return;
        }
        Message::PersonenAlleHaken(an) => {
            p.personen_haken = if an { spalten } else { Vec::new() };
            p.personen_umgedreht = false;
            return;
        }
        Message::PersonenName(person) => {
            p.personen_name = Some(person);
            return;
        }
        Message::PersonenUmdrehen => {
            p.personen_umgedreht = !p.personen_umgedreht;
            return;
        }
        Message::PersonenFokus(person) => {
            p.workspace = Workspace::Pruefen;
            p.pruef_art = PruefArt::Personen;
            p.erfassung = None;
            p.personen_abschnitt = Abschnitt::Offen;
            p.personen_fokus = person;
            p.personen_filter = PaarFilter::Alle;
            p.personen_pos = 0;
            p.personen_gegenueber = None;
            if !p.personen_geladen
                && let Err(e) = p.personen_laden()
            {
                meldung = Some((e.to_string(), true));
            }
        }
        Message::PersonenDieselbe => {
            let Some(bleibt) = behalten(p).filter(|_| ids.len() > 1) else {
                return;
            };
            if let Some(grund) = hindernis(p) {
                app.melden(grund, true);
                return;
            }
            let name = name_von(p, bleibt);
            let andere: Vec<i64> = ids.iter().copied().filter(|id| *id != bleibt).collect();
            meldung = Some(
                match p.aendern(tr!("Personen zusammenführen", "Merge persons"), |pr| {
                    pr.personen_zusammenfuehren(bleibt, &andere)
                }) {
                    Ok(()) => {
                        if p.personen_fokus.is_some_and(|f| andere.contains(&f)) {
                            p.personen_fokus = Some(bleibt);
                        }
                        (
                            trf!(
                                "Dieselbe Person: {} Personen zu {name} zusammengeführt. Strg+Z nimmt es zurück.",
                                "Same person: {} persons merged into {name}. Ctrl+Z undoes it.",
                                ids.len()
                            ),
                            false,
                        )
                    }
                    Err(e) => (e, true),
                },
            );
            neu = true;
        }
        Message::PersonenVaterSohn => {
            let Some((vater, sohn)) = richtung(p).map(|(v, s)| (v.clone(), s.clone())) else {
                return;
            };
            meldung = Some(
                match p.aendern(
                    tr!("Vater und Sohn verknüpfen", "Link father and son"),
                    |pr| pr.als_vater_sohn(vater.id, sohn.id),
                ) {
                    Ok(()) => (
                        trf!(
                            "Vater und Sohn verknüpft: {} ist Vater von {}. Strg+Z nimmt es zurück.",
                            "Father and son linked: {} is the father of {}. Ctrl+Z undoes it.",
                            kurz(&vater),
                            kurz(&sohn)
                        ),
                        false,
                    ),
                    Err(e) => (e, true),
                },
            );
            neu = true;
        }
        Message::PersonenVerschieden => {
            if ids.len() < 2 {
                return;
            }
            meldung = Some(
                match p.aendern(
                    tr!("Als verschieden markieren", "Mark as different"),
                    |pr| pr.als_verschieden(&ids),
                ) {
                    Ok(()) => (
                        trf!(
                            "Als verschiedene Personen markiert: {}. Strg+Z nimmt es zurück.",
                            "Marked as different persons: {}. Ctrl+Z undoes it.",
                            kurz_alle(p, &ids)
                        ),
                        false,
                    ),
                    Err(e) => (e, true),
                },
            );
            neu = true;
        }
        Message::PersonenWiederOffen => {
            meldung = Some(
                match p.aendern(
                    tr!("„Verschieden“ aufheben", "Undo “different”"),
                    |pr| pr.verschieden_aufheben(&ids),
                ) {
                    Ok(()) => (
                        trf!(
                            "Nicht mehr als verschieden markiert: {}. Strg+Z nimmt es zurück.",
                            "No longer marked as different: {}. Ctrl+Z undoes it.",
                            kurz_alle(p, &ids)
                        ),
                        false,
                    ),
                    Err(e) => (e, true),
                },
            );
            neu = true;
        }
        _ => return,
    }
    // nach einer Entscheidung alles neu, sonst nur der gewählte Eintrag
    let geladen = if neu {
        // neue Häkchen auch dann, wenn dieselben Personen noch dastehen
        p.personen_gegenueber = None;
        p.personen_bleiben(&spalten, ProjektTab::neu_laden)
    } else {
        p.personen_aktuell_laden()
    };
    if let Err(e) = geladen {
        meldung = Some((e.to_string(), true));
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
}

fn name_von(p: &ProjektTab, id: i64) -> String {
    let a = p.personen_ansichten.iter().find(|a| a.id == id);
    a.map(|a| a.name.clone()).unwrap_or_default()
}

/// „Adam Rein, Nr. 101 (Zählung 1817) · Adam Rein, Nr. 55 (Zählung 1817)“
fn kurz_alle(p: &ProjektTab, ids: &[i64]) -> String {
    let g = p.personen_gegenueber.as_ref();
    let personen = g.map(|g| g.personen.as_slice()).unwrap_or_default();
    let da = personen.iter().filter(|p| ids.contains(&p.id));
    da.map(kurz).collect::<Vec<_>>().join(" · ")
}

fn filter_knopf<'a>(p: &ProjektTab, f: PaarFilter) -> Element<'a, Message> {
    button(
        row![
            text(f.name()).size(13).font(stil::SANS),
            text(p.personen_anzahl(f).to_string())
                .size(12)
                .font(stil::SANS_HALBFETT)
                .style(stil::gedaempft),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(stil::filter(p.personen_filter == f))
    .on_press(Message::PersonenFilter(f))
    .into()
}

/// Filter und Schalter über „Zu vergleichen“.
fn filter_kopf(p: &ProjektTab) -> Element<'_, Message> {
    let mut filter = row![].spacing(4);
    for f in PaarFilter::ALLE {
        filter = filter.push(filter_knopf(p, f));
    }
    let mut oben = column![
        filter.wrap().vertical_spacing(6),
        button(
            text(tr!("Häufige Namen ausblenden", "Hide common names"))
                .size(13)
                .font(stil::SANS)
        )
        .padding([4, 8])
        .style(stil::filter(p.personen_ohne_haeufige))
        .on_press(Message::PersonenHaeufigAusblenden(
            !p.personen_ohne_haeufige
        )),
    ]
    .spacing(8);
    if let Some(id) = p.personen_fokus {
        let name = p
            .personen_gruppen
            .iter()
            .flat_map(|g| &g.personen)
            .find(|k| k.id == id)
            .map_or_else(
                || tr!("einer Person", "one person").to_string(),
                |k| k.name.clone(),
            );
        oben = oben.push(
            row![
                klein(trf!(
                    "Nur Vergleiche mit {name}",
                    "Only comparisons with {name}"
                ))
                .width(Length::Fill),
                button(
                    text(tr!("Alle Personen zeigen", "Show all persons"))
                        .size(12)
                        .font(stil::SANS)
                )
                .padding([3, 8])
                .style(stil::knopf)
                .on_press(Message::PersonenFokus(None)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    oben.into()
}

/// Ein Eintrag der Liste links.
fn listenzeile<'a>(i: usize, aktiv: bool, inhalt: Element<'a, Message>) -> Element<'a, Message> {
    column![
        button(inhalt)
            .padding([10, 14])
            .width(Length::Fill)
            .style(stil::zeile(aktiv))
            .on_press(Message::PersonenGehe(i)),
        ui::linie()
    ]
    .into()
}

/// Verschiedene Werte, jeder einmal.
fn einmal(werte: impl Iterator<Item = String>) -> Vec<String> {
    let mut aus = Vec::new();
    for w in werte {
        if !aus.contains(&w) {
            aus.push(w);
        }
    }
    aus
}

fn text2<'a>(s: String) -> text::Text<'a> {
    text(s).size(13).font(stil::SANS).style(stil::text2)
}

fn offene_zeile(g: &PersonenKandidat) -> Element<'_, Message> {
    let namen = einmal(g.personen.iter().map(|p| p.name.clone())).join(" · ");
    let wo = if let [a, b] = &g.personen[..] {
        format!("{} → {}", haus_kurz(a), haus_kurz(b))
    } else {
        trf!("{} Personen", "{} persons", g.personen.len())
    };
    let leitend = g
        .einschaetzung()
        .map_or_else(|| tr!("ohne Hinweis", "no clue").to_string(), hinweis_kurz);
    let mut c = column![halbfett(namen, 14), text2(wo), klein(leitend)].spacing(2);
    if g.haeufig() {
        c = c.push(
            text(trf!(
                "häufiger Name ({}×)",
                "common name ({}×)",
                g.haeufigkeit
            ))
            .size(12)
            .font(stil::SANS)
            .style(stil::bernstein),
        );
    }
    c.into()
}

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    let mut c = column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
    ];
    for a in Abschnitt::ALLE {
        let offen = p.personen_abschnitt == a;
        let pfeil = if offen {
            ui::pfad::UNTEN
        } else {
            ui::pfad::WEITER
        };
        c = c
            .push(
                button(
                    row![
                        ui::symbol(pfeil, 14.0, stil::TINTE),
                        halbfett(a.name(), 13).width(Length::Fill),
                        klein(p.personen_im_abschnitt(a).to_string()),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([9, 12])
                .width(Length::Fill)
                .style(stil::flach)
                .on_press(Message::PersonenAbschnitt(a)),
            )
            .push(ui::linie());
        if !offen {
            continue;
        }
        if a == Abschnitt::Offen {
            c = c
                .push(container(filter_kopf(p)).padding(12))
                .push(ui::linie());
        }
        // Tausende Zeilen machen jedes `view` langsam: nur den Anfang bis etwas hinter der Wahl
        let zahl = p.personen_im_abschnitt(a);
        let bis = zahl.min(LISTE_MAX.max(p.personen_pos + 50));
        let zeilen: Vec<Element<'_, Message>> = match a {
            Abschnitt::Offen => (p.personen_sichtbar().into_iter().take(bis))
                .map(offene_zeile)
                .collect(),
            Abschnitt::Erledigt => (p.personen_erledigt.iter().take(bis))
                .map(|x| halbfett(x.name.as_str(), 14).into())
                .collect(),
            Abschnitt::Verschieden => (p.personen_verschiedene.iter().take(bis))
                .map(|v| {
                    let namen = einmal(v.personen.iter().map(|p| p.name.clone()));
                    let zahl = trf!("{} Personen", "{} persons", v.personen.len());
                    column![halbfett(namen.join(" · "), 14), text2(zahl)]
                        .spacing(2)
                        .into()
                })
                .collect(),
        };
        let zeilen = zeilen.into_iter().enumerate();
        let mut l = column(zeilen.map(|(i, z)| listenzeile(i, i == p.personen_pos, z)));
        let rest = zahl - bis;
        if rest > 0 {
            l = l.push(
                container(klein(if a == Abschnitt::Offen {
                    trf!("… und {rest} weitere. Ein Filter oder „Häufige Namen ausblenden“ verkürzt die Liste.", "… and {rest} more. A filter or “Hide common names” shortens the list.")
                } else {
                    trf!("… und {rest} weitere.", "… and {rest} more.")
                }))
                .padding([10, 14]),
            );
        }
        c = c.push(crate::zurueck::merken("personen-liste", scrollable(l)).height(Length::Fill));
    }
    container(c).width(Length::Fill).height(Length::Fill).into()
}

/// Jahr einer Nennung, sonst der Zeitraum der Quelle (gedämpft).
fn jahr_text<'a>(n: &kern::PersonNennung) -> Option<Element<'a, Message>> {
    match (n.jahr, n.quelle_zeitraum) {
        (Some(j), _) => Some(
            text(j.to_string())
                .size(13)
                .font(stil::SANS_MITTEL)
                .style(stil::text2)
                .into(),
        ),
        (None, Some((v, b))) if v == b => Some(klein(trf!("Quelle {v}", "Source {v}")).into()),
        (None, Some((v, b))) => Some(klein(trf!("Quelle {v}–{b}", "Source {v}–{b}")).into()),
        _ => None,
    }
}

/// Alle Nennungen einer Person nach Haus, mit Zugriff auf das Original.
fn nennungen<'a>(p: &'a ProjektTab, ansicht: Option<&'a PersonAnsicht>) -> Element<'a, Message> {
    let mut nennungen = column![].spacing(12);
    for h in ansicht.map(|a| a.haeuser.as_slice()).unwrap_or_default() {
        let mut gruppe = column![halbfett(
            h.haus.as_ref().map_or_else(
                || tr!("ohne Haus", "no house").to_string(),
                HausKennung::bezeichnung
            ),
            13
        )]
        .spacing(6);
        for n in &h.nennungen {
            let mut zeile = row![
                text(format!(
                    "{}, {} · {}",
                    n.quelle,
                    n.angabe,
                    anzeige::rolle(&n.rolle)
                ))
                .size(13)
                .font(stil::SANS)
                .width(Length::Fill)
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if let Some(j) = jahr_text(n) {
                zeile = zeile.push(j);
            }
            if let Some(m) = crate::ki::marke(n.pruefstand, false) {
                zeile = zeile.push(m);
            }
            let mut c = column![zeile].spacing(3);
            if let Some(o) = &n.name_original {
                let mut s = trf!("geschrieben: {o}", "written: {o}");
                if let Some(b) = &n.beruf {
                    s.push_str(&format!(" · {b}"));
                }
                c = c.push(klein(s));
            }
            for h in crate::ui::lesepult_hinweise(n.haus_vermutet, n.namenshilfe, n.nach_regel) {
                c = c.push(klein(h));
            }
            c = c.push(crate::original::werkzeuge(
                p,
                n.fundstelle_id,
                n.quelle_id,
                n.name_original.as_deref(),
            ));
            gruppe = gruppe.push(c);
        }
        nennungen = nennungen.push(gruppe);
    }

    nennungen.into()
}

fn knopf<'a>(beschriftung: &'a str, primaer: bool, m: Option<Message>) -> Element<'a, Message> {
    button(t(beschriftung))
        .padding([7, 14])
        .style(if primaer {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press_maybe(m)
        .into()
}

/// Eine Angabe mit „passt“ oder „passt nicht“ darunter.
fn zelle<'a>(z: kern::Zelle) -> Element<'a, Message> {
    if z.werte.is_empty() {
        return klein(tr!("nicht bekannt", "not known")).into();
    }
    let mut c = column(
        z.werte
            .into_iter()
            .map(|w| text(w).size(13).font(stil::SANS).into()),
    )
    .spacing(2);
    let (pfad, farbe, wort) = match z.zeichen {
        Zeichen::Ohne => return c.into(),
        Zeichen::Passt => (ui::pfad::HAKEN, stil::GRUEN, tr!("passt", "fits")),
        Zeichen::PasstNicht => (
            ui::pfad::WARN,
            stil::BERNSTEIN,
            tr!("passt nicht", "does not fit"),
        ),
    };
    let satz = if z.grund.is_empty() {
        wort.to_string()
    } else {
        format!("{wort}: {}", z.grund)
    };
    c = c.push(
        row![
            ui::symbol(pfad, 13.0, farbe),
            text(satz)
                .size(12)
                .font(stil::SANS)
                .color(farbe)
                .width(Length::Fill)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    );
    c.into()
}

/// Die Personen als Spalten, je Merkmal eine Zeile, zuletzt die Nennungen.
fn spalten<'a>(p: &'a ProjektTab, g: &'a Gegenueber, platz: f32) -> Element<'a, Message> {
    let n = g.personen.len().max(1) as f32;
    let breite = ((platz - MERKMAL_BREITE - 2.0) / n).max(SPALTE_MIN);
    let ganz = MERKMAL_BREITE + breite * n;
    let reihe = |was: &'a str, zellen: Vec<Element<'a, Message>>| -> Row<'a, Message> {
        let mut r = row![
            container(klein(was))
                .padding([10, 12])
                .width(MERKMAL_BREITE)
        ];
        for z in zellen {
            r = r.push(container(z).padding([10, 12]).width(breite));
        }
        r
    };
    let angehakt = p.personen_angehakt();
    let koepfe = g.personen.iter().map(|k| {
        let person = k.id;
        let ansicht = p.personen_ansichten.iter().find(|a| a.id == person);
        let zahl = ansicht.map_or(0, nennungen_zahl);
        let nennungen = trf!(
            "{zahl} Nennung{}",
            "{zahl} mention{}",
            if zahl == 1 { "" } else { tr!("en", "s") }
        );
        let titel: Element<'a, Message> = if p.personen_abschnitt == Abschnitt::Erledigt {
            halbfett(k.name.as_str(), 16).into()
        } else {
            checkbox(angehakt.contains(&person))
                .label(k.name.as_str())
                .size(18)
                .text_size(15)
                .spacing(8)
                .font(stil::SANS_HALBFETT)
                .style(stil::kaestchen)
                .on_toggle(move |an| Message::PersonenHaken { person, an })
                .into()
        };
        column![titel, klein(nennungen)].spacing(3).into()
    });
    let mut c = column![container(reihe("", koepfe.collect())).style(stil::grund_hell)];
    // verglichen wird mit den anderen Angehakten; ist es sonst niemand, mit allen
    let stellen: Vec<usize> = (0..g.personen.len())
        .filter(|i| angehakt.contains(&g.personen[*i].id))
        .collect();
    let alle: Vec<usize> = (0..g.personen.len()).collect();
    for m in Merkmal::ALLE {
        let zellen = alle.iter().map(|&i| {
            let mit = if stellen.iter().any(|j| *j != i) {
                &stellen
            } else {
                &alle
            };
            zelle(g.zelle(m, i, mit))
        });
        c = c
            .push(container(ui::linie()).width(ganz))
            .push(reihe(m.titel(), zellen.collect()));
    }
    let zellen = g.personen.iter().map(|k| {
        let ansicht = p.personen_ansichten.iter().find(|a| a.id == k.id);
        nennungen(p, ansicht)
    });
    c = c
        .push(container(ui::linie()).width(ganz))
        .push(reihe(tr!("Quellen", "Sources"), zellen.collect()));
    container(c).padding(1).style(stil::karte).into()
}

/// Hinweise zu den zwei Angehakten.
fn hinweis_band(p: &ProjektTab) -> Option<Element<'_, Message>> {
    let [a, b] = p.personen_angehakt()[..] else {
        return None;
    };
    let sichtbar = p.personen_sichtbar();
    let g = sichtbar.get(p.personen_pos)?;
    let h = (g.hinweise.iter()).find(|h| (h.a, h.b) == (a, b) || (h.b, h.a) == (a, b))?;
    let paar = paar_von(g, h)?;
    let mut band = column![].spacing(3);
    for (i, h) in hinweise(&paar).into_iter().enumerate() {
        band = band.push(if i == 0 {
            text(h).size(14).font(stil::SANS_HALBFETT)
        } else {
            text2(h)
        });
    }
    Some(
        container(band)
            .padding([10, 14])
            .width(Length::Fill)
            .style(stil::hinweis_band)
            .into(),
    )
}

/// Schreiben sich die Angehakten verschieden: welcher Name gilt.
fn namenswahl(p: &ProjektTab) -> Option<Element<'_, Message>> {
    let namen = schreibweisen(p);
    if namen.len() < 2 {
        return None;
    }
    let gilt = behalten(p);
    let mut r = row![klein(tr!("Gemeinsamer Name", "Shared name"))]
        .spacing(6)
        .align_y(Alignment::Center);
    for (name, id) in namen {
        r = r.push(
            button(text(name).size(13).font(stil::SANS))
                .padding([4, 10])
                .style(stil::filter(gilt == Some(id)))
                .on_press(Message::PersonenName(id)),
        );
    }
    r = r.push(klein(tr!(
        "Was in der Quelle steht, bleibt.",
        "What the source says is kept."
    )));
    Some(r.wrap().vertical_spacing(6).into())
}

/// Frage, Hinweise und Knöpfe über den Spalten.
fn kopf<'a>(p: &'a ProjektTab, g: &'a Gegenueber) -> Element<'a, Message> {
    let zahl = p.personen_im_abschnitt(p.personen_abschnitt);
    let angehakt = p.personen_angehakt();
    let grund = hindernis(p);
    let alt_jung = richtung(p).is_some_and(|(a, b)| g.alt_jung(a.id, b.id));
    let frage = match p.personen_abschnitt {
        Abschnitt::Offen if g.personen.len() > 2 => {
            tr!("Wer ist dieselbe Person?", "Who is the same person?")
        }
        Abschnitt::Offen if alt_jung => tr!("Vater → Sohn?", "Father → son?"),
        Abschnitt::Offen => tr!("Dieselbe Person?", "The same person?"),
        Abschnitt::Erledigt => tr!("Zusammengeführt", "Merged"),
        Abschnitt::Verschieden => tr!("Verschiedene Personen", "Different persons"),
    };
    let mut titel = row![halbfett(frage, 22)]
        .spacing(12)
        .align_y(Alignment::Center);
    if g.personen.len() > 2 {
        for (name, an) in [
            (tr!("Alle anhaken", "Tick all"), true),
            (tr!("Keine anhaken", "Tick none"), false),
        ] {
            titel = titel.push(
                button(text(name).size(12).font(stil::SANS))
                    .padding([4, 8])
                    .style(stil::flach)
                    .on_press(Message::PersonenAlleHaken(an)),
            );
        }
    }
    let mut c = column![
        column![
            klein(trf!("{} von {zahl}", "{} of {zahl}", p.personen_pos + 1)),
            titel
        ]
        .spacing(2)
    ]
    .spacing(12);
    let mehrere = angehakt.len() > 1;
    let dieselbe = (mehrere && grund.is_none()).then_some(Message::PersonenDieselbe);
    match p.personen_abschnitt {
        Abschnitt::Erledigt => {
            c = c.push(klein(tr!(
                "Diese Nennungen gelten als eine Person. Gehört eine nicht dazu, öffne ihre Fundstelle und berichtige dort die Person.",
                "These mentions count as one person. If one does not belong, open its source entry and correct the person there."
            )));
        }
        Abschnitt::Offen => {
            c = c.push(hinweis_band(p)).push(namenswahl(p));
            let mut k = row![
                knopf(
                    tr!(
                        "Angehakte sind dieselbe Person",
                        "Ticked are the same person"
                    ),
                    !alt_jung,
                    dieselbe
                ),
                knopf(
                    tr!(
                        "Angehakte sind verschiedene Personen",
                        "Ticked are different persons"
                    ),
                    false,
                    mehrere.then_some(Message::PersonenVerschieden)
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            let paar = richtung(p);
            if paar.is_some() {
                k = k.push(knopf(
                    tr!("Vater → Sohn", "Father → son"),
                    alt_jung,
                    Some(Message::PersonenVaterSohn),
                ));
                k = k.push(
                    button(text(tr!("umdrehen", "reverse")).size(12).font(stil::SANS))
                        .padding([4, 8])
                        .style(stil::flach)
                        .on_press(Message::PersonenUmdrehen),
                );
            }
            k = k.push(knopf(
                tr!("Überspringen", "Skip"),
                false,
                (p.personen_pos + 1 < zahl).then_some(Message::PersonenWeiter),
            ));
            c = c.push(k.wrap().vertical_spacing(8));
            let mut saetze = column![].spacing(2);
            if let Some(grund) = grund {
                saetze = saetze.push(text(grund).size(13).font(stil::SANS).style(stil::bernstein));
            }
            if g.personen.len() > 2 {
                saetze = saetze.push(klein(tr!(
                    "Die Knöpfe gelten nur für die Angehakten. Wer kein Häkchen hat, bleibt offen.",
                    "The buttons only apply to ticked persons. Anyone not ticked stays undecided."
                )));
            }
            if let Some((vater, sohn)) = paar {
                saetze = saetze.push(klein(trf!(
                    "Vater → Sohn: {} ist Vater von {}.",
                    "Father → son: {} is the father of {}.",
                    kurz(vater),
                    kurz(sohn)
                )));
            }
            c = c.push(saetze);
        }
        Abschnitt::Verschieden => {
            c = c.push(namenswahl(p)).push(
                row![
                    knopf(
                        tr!("Doch dieselbe Person", "Same person after all"),
                        false,
                        dieselbe
                    ),
                    knopf(
                        tr!("Wieder offen", "Undecided again"),
                        false,
                        g.hat_verschiedene(&angehakt)
                            .then_some(Message::PersonenWiederOffen)
                    ),
                ]
                .spacing(8),
            );
            if let Some(grund) = grund {
                c = c.push(klein(grund));
            }
        }
    }
    c.padding([18, 24]).into()
}

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let g = p.personen_gegenueber.as_ref();
    let Some(g) = g.filter(|g| !g.personen.is_empty()) else {
        let satz = match p.personen_abschnitt {
            Abschnitt::Offen if p.personen_gruppen.is_empty() => tr!(
                "Keine ähnlich geschriebenen Personen in verschiedenen Häusern.",
                "No similarly spelled persons in different houses."
            ),
            Abschnitt::Offen => tr!(
                "In dieser Auswahl ist alles entschieden. Ein anderer Filter zeigt weitere.",
                "Everything in this selection has been decided. Another filter shows more."
            ),
            Abschnitt::Erledigt => tr!(
                "Noch niemand ist zusammengeführt.",
                "Nobody has been merged yet."
            ),
            Abschnitt::Verschieden => tr!(
                "Noch niemand ist als verschieden markiert.",
                "Nobody has been marked as different yet."
            ),
        };
        return vec![
            Teil::liste(liste(p)),
            Teil::mitte(
                tr!("Vergleich", "Comparison"),
                container(
                    column![
                        halbfett(tr!("Niemand zu zeigen", "Nobody to show"), 22),
                        t(satz)
                    ]
                    .spacing(6),
                )
                .padding(40),
            ),
        ];
    };
    let tabelle = responsive(move |platz| {
        let tabelle = scrollable(container(spalten(p, g, platz.width - 48.0)).padding([16, 24]));
        crate::zurueck::merken("personen", tabelle)
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::default(),
                horizontal: scrollable::Scrollbar::default(),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    });
    vec![
        Teil::liste(liste(p)),
        Teil::mitte(
            tr!("Vergleich", "Comparison"),
            column![kopf(p, g), ui::linie(), tabelle]
                .width(Length::Fill)
                .height(Length::Fill),
        ),
    ]
}
