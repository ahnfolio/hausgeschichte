//! Prüfen › Personen: gleich oder ähnlich geschriebene Personen in verschiedenen Häusern,
//! Paar für Paar. Entscheidungen: dieselbe Person, Vater → Sohn, verschiedene Personen.
//! Jede läuft als ein Schritt im Verlauf; Strg+Z nimmt sie zurück.

use iced::widget::{button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kern::{Einschaetzung, HausKennung, Hinweis, KandidatPerson, PersonAnsicht, ZuordnungsStatus};

use crate::app::{App, Message, ProjektTab, PruefArt, Workspace};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// Ein ähnlich geschriebenes Paar aus einer Gruppe von `personen_ueber_haeuser()`.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonenPaar {
    /// Die frühere Person (nach Zeitraum).
    pub a: KandidatPerson,
    /// Die spätere Person.
    pub b: KandidatPerson,
    pub hinweis: Hinweis,
    /// Zahl der Personen dieses Namens im Projekt.
    pub haeufigkeit: usize,
}

impl PersonenPaar {
    fn hat(&self, person: i64) -> bool {
        self.a.id == person || self.b.id == person
    }

    fn haeufig(&self) -> bool {
        self.haeufigkeit >= kern::ueber_haeuser::HAEUFIG
    }
}

/// So viele Paare zeigt die Liste links mindestens; dahinter nur eine Zeile mit der Zahl.
const LISTE_MAX: usize = 200;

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
            PaarFilter::Alle => "Alle",
            PaarFilter::GleichesHaus => "Gleiches Haus",
            PaarFilter::BuergerBesitzer => "Bürgerbuch ↔ Brandkataster",
            PaarFilter::Umzug => "Umzug?",
            PaarFilter::Generation => "Generation?",
            PaarFilter::GleicheQuelle => "Dieselbe Quelle",
            PaarFilter::AltJung => "Alt → Jung",
            PaarFilter::Gemeinsam => "Beruf oder Familie gleich",
        }
    }

    /// Gehört das Paar dazu? Ein Paar mit mehreren Einschätzungen steht unter jeder.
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
    /// Rechnet die Paare neu (auf Zellingen etwa 0,25 s) und lädt das gewählte Paar.
    pub fn personen_laden(&mut self) -> kern::Result<()> {
        let mut paare = Vec::new();
        for g in self.projekt.personen_ueber_haeuser()? {
            for h in &g.hinweise {
                let person = |id: i64| g.personen.iter().find(|p| p.id == id).cloned();
                if let (Some(a), Some(b)) = (person(h.a), person(h.b)) {
                    paare.push(PersonenPaar {
                        a,
                        b,
                        hinweis: h.clone(),
                        haeufigkeit: g.haeufigkeit,
                    });
                }
            }
        }
        // zuerst die stärksten Hinweise, darin seltene Namen vor häufigen
        paare.sort_by_cached_key(|x| {
            (
                x.hinweis.staerke(),
                x.haeufigkeit,
                x.a.name.clone(),
                x.a.id,
                x.b.id,
            )
        });
        self.personen_paare = paare;
        self.personen_geladen = true;
        self.personen_aktuell_laden()
    }

    /// Paare nach Fokus und dem Schalter „Häufige Namen ausblenden“, ohne Einschätzungsfilter.
    fn personen_basis(&self) -> impl Iterator<Item = &PersonenPaar> {
        self.personen_paare.iter().filter(|x| {
            self.personen_fokus.is_none_or(|id| x.hat(id))
                && !(self.personen_ohne_haeufige && x.haeufig())
        })
    }

    /// Die Arbeitsliste, wie sie links steht.
    pub fn personen_sichtbar(&self) -> Vec<&PersonenPaar> {
        let f = self.personen_filter;
        self.personen_basis()
            .filter(|x| f.passt(&x.hinweis))
            .collect()
    }

    /// Anzahl der Paare unter einem Filter (mit Fokus und Schalter).
    pub fn personen_anzahl(&self, f: PaarFilter) -> usize {
        self.personen_basis()
            .filter(|x| f.passt(&x.hinweis))
            .count()
    }

    /// Paare, an denen diese Person beteiligt ist (ohne Filter).
    pub fn personen_paare_von(&self, person: i64) -> usize {
        self.personen_paare.iter().filter(|x| x.hat(person)).count()
    }

    /// Hält die Position in der Liste und lädt die Nennungen beider Personen des Paares.
    pub fn personen_aktuell_laden(&mut self) -> kern::Result<()> {
        let (pos, ids) = {
            let v = self.personen_sichtbar();
            let pos = self.personen_pos.min(v.len().saturating_sub(1));
            (pos, v.get(pos).map(|x| (x.a.id, x.b.id)))
        };
        self.personen_pos = pos;
        let bisher: Vec<i64> = self.personen_ansichten.iter().map(|a| a.id).collect();
        let neu: Vec<i64> = ids.map(|(a, b)| vec![a, b]).unwrap_or_default();
        if bisher != neu {
            // ein neues Paar: die Richtung Vater → Sohn wieder nach Zeitraum
            self.personen_umgedreht = false;
        }
        let mut ansichten = Vec::new();
        for id in neu {
            ansichten.extend(self.projekt.person_ansicht(id)?);
        }
        self.personen_ansichten = ansichten;
        Ok(())
    }

    /// Herkunft-Leiste: die Person der gewählten Nennung mit allen Häusern, und wie viele
    /// Paare über Häuser sie hat.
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
        self.herkunft_aehnliche = self.personen_paare_von(id);
        Ok(())
    }
}

/// „Adam Blaß, Nr. 183 (Zählung 1796)“.
fn kurz(k: &KandidatPerson) -> String {
    match k.haeuser.first() {
        Some(h) if k.haeuser.len() > 1 => format!("{}, {} u. a.", k.name, h.bezeichnung()),
        Some(h) => format!("{}, {}", k.name, h.bezeichnung()),
        None => k.name.clone(),
    }
}

fn haus_kurz(k: &KandidatPerson) -> String {
    k.haeuser
        .first()
        .map(HausKennung::bezeichnung)
        .unwrap_or_else(|| "ohne Haus".into())
}

/// Hinweis für Menschen, z. B. „Generation? 71 Jahre Abstand“.
pub fn hinweis_text(e: &Einschaetzung, paar: &PersonenPaar) -> String {
    match e {
        Einschaetzung::GleichesHaus {
            status,
            frueher,
            spaeter,
        } => format!(
            "Gleiches Haus, andere Zählung ({}): {} → {}",
            if *status == ZuordnungsStatus::Sicher {
                "sicher"
            } else {
                "Vorschlag"
            },
            frueher.bezeichnung(),
            spaeter.bezeichnung()
        ),
        Einschaetzung::BuergerBesitzer { buerger, besitzer } => format!(
            "Bürgerbuch ↔ Brandkataster: Bürger in {}, Besitzer in {}",
            buerger.bezeichnung(),
            besitzer.bezeichnung()
        ),
        Einschaetzung::Umzug => {
            let zeit = |k: &KandidatPerson| {
                k.zeitraum
                    .map(|z| format!(", {}", z.als_text()))
                    .unwrap_or_default()
            };
            format!(
                "Umzug? {}{} → {}{}",
                haus_kurz(&paar.a),
                zeit(&paar.a),
                haus_kurz(&paar.b),
                zeit(&paar.b)
            )
        }
        Einschaetzung::Generation { abstand } => format!("Generation? {abstand} Jahre Abstand"),
        Einschaetzung::GleicheQuelle { quelle } => {
            format!("Zwei Häuser in derselben Quelle ({quelle}): eher zwei Personen")
        }
        Einschaetzung::AltJung { alt } => {
            let (a, j) = if *alt == paar.a.id {
                (&paar.a, &paar.b)
            } else {
                (&paar.b, &paar.a)
            };
            format!(
                "„alt“ und „jung“: zwei Personen. Vater → Sohn? {} (alt) → {} (jung)",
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
        Einschaetzung::GleichesHaus { status, .. } => format!(
            "Gleiches Haus, andere Zählung ({})",
            if *status == ZuordnungsStatus::Sicher {
                "sicher"
            } else {
                "Vorschlag"
            }
        ),
        Einschaetzung::BuergerBesitzer { .. } => {
            "Bürgerbuch ↔ Brandkataster: Bürger und Besitzer".into()
        }
        Einschaetzung::Umzug => "Umzug? Zeiträume schließen aneinander an".into(),
        Einschaetzung::Generation { abstand } => format!("Generation? {abstand} Jahre Abstand"),
        Einschaetzung::GleicheQuelle { quelle } => format!("Dieselbe Quelle ({quelle})"),
        Einschaetzung::AltJung { .. } => "„alt“ und „jung“: Vater → Sohn?".into(),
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
        v.push("Ähnlich geschrieben, sonst kein Hinweis".into());
    }
    v
}

fn nennungen_zahl(a: &PersonAnsicht) -> usize {
    a.haeuser.iter().map(|h| h.nennungen.len()).sum()
}

/// Wer beim Zusammenführen bleibt: die Person mit mehr Nennungen, bei Gleichstand die frühere.
fn behalten(p: &ProjektTab, paar: &PersonenPaar) -> (i64, i64) {
    let zahl = |id: i64| {
        p.personen_ansichten
            .iter()
            .find(|a| a.id == id)
            .map_or(0, nennungen_zahl)
    };
    if zahl(paar.b.id) > zahl(paar.a.id) {
        (paar.b.id, paar.a.id)
    } else {
        (paar.a.id, paar.b.id)
    }
}

/// (Vater, Sohn) des Paares in der gewählten Richtung: nach Zeitraum, bei „alt“ und „jung“
/// ist der Alte der Vater.
fn richtung<'a>(
    p: &ProjektTab,
    paar: &'a PersonenPaar,
) -> (&'a KandidatPerson, &'a KandidatPerson) {
    let (v, s) = match paar.hinweis.alt_jung() {
        Some(alt) if alt == paar.b.id => (&paar.b, &paar.a),
        _ => (&paar.a, &paar.b),
    };
    if p.personen_umgedreht { (s, v) } else { (v, s) }
}

pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let paar = p
        .personen_sichtbar()
        .get(p.personen_pos)
        .map(|x| (*x).clone());
    let mut meldung: Option<(String, bool)> = None;
    let mut neu = false;
    match m {
        Message::PersonenGehe(i) => p.personen_pos = i,
        Message::PersonenWeiter => {
            if p.personen_pos + 1 < p.personen_sichtbar().len() {
                p.personen_pos += 1;
            }
        }
        Message::PersonenFilter(f) => {
            p.personen_filter = f;
            p.personen_pos = 0;
        }
        Message::PersonenHaeufigAusblenden(an) => {
            p.personen_ohne_haeufige = an;
            p.personen_pos = 0;
        }
        Message::PersonenUmdrehen => {
            p.personen_umgedreht = !p.personen_umgedreht;
            return;
        }
        Message::PersonenFokus(person) => {
            p.workspace = Workspace::Pruefen;
            p.pruef_art = PruefArt::Personen;
            p.erfassung = None;
            p.personen_fokus = person;
            p.personen_filter = PaarFilter::Alle;
            p.personen_pos = 0;
            if !p.personen_geladen
                && let Err(e) = p.personen_laden()
            {
                meldung = Some((e.to_string(), true));
            }
        }
        Message::PersonenDieselbe
            if paar
                .as_ref()
                .is_some_and(|x| x.hinweis.alt_jung().is_some()) =>
        {
            meldung = Some((
                "„alt“ und „jung“ sind zwei Personen. Bitte Vater → Sohn oder Verschiedene Personen wählen."
                    .into(),
                true,
            ));
        }
        Message::PersonenDieselbe => {
            if let Some(x) = &paar {
                let (bleibt, weg) = behalten(p, x);
                meldung = Some(
                    match p.aendern("Personen zusammenführen", |pr| {
                        pr.personen_zusammenfuehren(bleibt, &[weg])
                    }) {
                        Ok(()) => {
                            if p.personen_fokus == Some(weg) {
                                p.personen_fokus = Some(bleibt);
                            }
                            (
                                format!(
                                    "Dieselbe Person: {} und {} zusammengeführt. Strg+Z nimmt es zurück.",
                                    kurz(&x.a),
                                    kurz(&x.b)
                                ),
                                false,
                            )
                        }
                        Err(e) => (e, true),
                    },
                );
                neu = true;
            }
        }
        Message::PersonenVaterSohn => {
            if let Some(x) = &paar {
                let (vater, sohn) = richtung(p, x);
                let (vater, sohn) = (vater.clone(), sohn.clone());
                meldung = Some(
                    match p.aendern("Vater und Sohn verknüpfen", |pr| {
                        pr.als_vater_sohn(vater.id, sohn.id)
                    }) {
                        Ok(()) => (
                            format!(
                                "Vater und Sohn verknüpft: {} ist Vater von {}. Strg+Z nimmt es zurück.",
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
        }
        Message::PersonenVerschieden => {
            if let Some(x) = &paar {
                let ids = [x.a.id, x.b.id];
                meldung = Some(
                    match p.aendern("Als verschieden markieren", |pr| pr.als_verschieden(&ids)) {
                        Ok(()) => (
                            format!(
                                "Als verschiedene Personen markiert: {} und {}. Strg+Z nimmt es zurück.",
                                kurz(&x.a),
                                kurz(&x.b)
                            ),
                            false,
                        ),
                        Err(e) => (e, true),
                    },
                );
                neu = true;
            }
        }
        _ => return,
    }
    // nach einer Entscheidung alles neu, sonst nur das gewählte Paar
    let geladen = if neu {
        p.neu_laden()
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

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    let mut filter = row![].spacing(4);
    for f in PaarFilter::ALLE {
        filter = filter.push(filter_knopf(p, f));
    }
    let mut oben = column![
        filter.wrap().vertical_spacing(6),
        button(text("Häufige Namen ausblenden").size(13).font(stil::SANS))
            .padding([4, 8])
            .style(stil::filter(p.personen_ohne_haeufige))
            .on_press(Message::PersonenHaeufigAusblenden(
                !p.personen_ohne_haeufige
            )),
    ]
    .spacing(8);
    if let Some(id) = p.personen_fokus {
        let name = p
            .personen_paare
            .iter()
            .find_map(|x| [&x.a, &x.b].into_iter().find(|k| k.id == id))
            .map_or_else(|| "einer Person".to_string(), |k| k.name.clone());
        oben = oben.push(
            row![
                klein(format!("Nur Paare mit {name}")).width(Length::Fill),
                button(text("Alle Personen zeigen").size(12).font(stil::SANS))
                    .padding([3, 8])
                    .style(stil::knopf)
                    .on_press(Message::PersonenFokus(None)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    let mut l = column![];
    // Tausende Zeilen machen jedes `view` langsam: nur den Anfang bis etwas hinter dem Paar
    let sichtbar = p.personen_sichtbar();
    let bis = sichtbar.len().min(LISTE_MAX.max(p.personen_pos + 50));
    let rest = sichtbar.len() - bis;
    for (i, x) in sichtbar.into_iter().take(bis).enumerate() {
        let namen = if x.a.name == x.b.name {
            x.a.name.clone()
        } else {
            format!("{} · {}", x.a.name, x.b.name)
        };
        let leitend = x
            .hinweis
            .leitend()
            .map_or_else(|| "ohne Hinweis".to_string(), hinweis_kurz);
        let mut eintrag = column![
            halbfett(namen, 14),
            text(format!("{} → {}", haus_kurz(&x.a), haus_kurz(&x.b)))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
            klein(leitend),
        ]
        .spacing(2);
        if x.haeufig() {
            eintrag = eintrag.push(
                text(format!("häufiger Name ({}×)", x.haeufigkeit))
                    .size(12)
                    .font(stil::SANS)
                    .style(stil::bernstein),
            );
        }
        l = l
            .push(
                button(eintrag)
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(stil::zeile(i == p.personen_pos))
                    .on_press(Message::PersonenGehe(i)),
            )
            .push(ui::linie());
    }
    if rest > 0 {
        l = l.push(
            container(klein(format!(
                "… und {rest} weitere Paare. Ein Filter oder „Häufige Namen ausblenden“ verkürzt die Liste."
            )))
            .padding([10, 14]),
        );
    }
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        container(oben).padding(12),
        ui::linie(),
        scrollable(l).height(Length::Fill)
    ])
    .width(300)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

/// Beschriftete Zeile einer Personenkarte.
fn angabe<'a>(was: &'a str, wert: Element<'a, Message>) -> Element<'a, Message> {
    row![klein(was).width(72), container(wert).width(Length::Fill)]
        .spacing(8)
        .align_y(Alignment::Start)
        .into()
}

fn wert<'a>(s: String) -> Element<'a, Message> {
    text(s).size(13).font(stil::SANS).into()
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
        (None, Some((v, b))) if v == b => Some(klein(format!("Quelle {v}")).into()),
        (None, Some((v, b))) => Some(klein(format!("Quelle {v}–{b}")).into()),
        _ => None,
    }
}

/// Personenkarte: Name, Berufe, Zeitraum, Familie; darunter die Nennungen nach
/// Haus mit Zugriff auf das Original.
fn karte<'a>(
    p: &'a ProjektTab,
    titel: String,
    k: &'a KandidatPerson,
    ansicht: Option<&'a PersonAnsicht>,
) -> Element<'a, Message> {
    let zahl = ansicht.map_or(0, nennungen_zahl);
    let mut kopf = column![
        klein(titel),
        row![
            halbfett(k.name.as_str(), 18).width(Length::Fill),
            klein(format!(
                "{zahl} Nennung{}",
                if zahl == 1 { "" } else { "en" }
            ))
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(2);
    if let Some(a) = ansicht.filter(|a| !a.berufe.is_empty()) {
        kopf = kopf.push(
            text(a.berufe.join(", "))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
        );
    }
    let zeitraum: Element<'a, Message> = match k.zeitraum {
        // nur der Zeitraum der Quellen bekannt: gedämpft
        Some(z) if z.nur_quellen => klein(z.als_text()).size(13).into(),
        Some(z) => text(z.als_text()).size(13).font(stil::SANS_MITTEL).into(),
        None => klein("ohne Jahr").size(13).into(),
    };
    let mut angaben = column![angabe("Zeitraum", zeitraum)].spacing(4);
    if let Some(a) = ansicht {
        for (titel, namen) in crate::haeuser::angehoerige(a) {
            angaben = angaben.push(angabe(titel, wert(namen.join(", "))));
        }
    }

    let mut nennungen = column![].spacing(12);
    for h in ansicht.map(|a| a.haeuser.as_slice()).unwrap_or_default() {
        let mut gruppe = column![halbfett(
            h.haus
                .as_ref()
                .map_or_else(|| "ohne Haus".to_string(), HausKennung::bezeichnung),
            13
        )]
        .spacing(6);
        for n in &h.nennungen {
            let mut zeile = row![
                text(format!("{}, {} · {}", n.quelle, n.angabe, n.rolle))
                    .size(13)
                    .font(stil::SANS)
                    .width(Length::Fill)
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if let Some(j) = jahr_text(n) {
                zeile = zeile.push(j);
            }
            if n.ki_offen {
                zeile = zeile.push(crate::ki::marke(true));
            }
            let mut c = column![zeile].spacing(3);
            if let Some(o) = &n.name_original {
                let mut s = format!("geschrieben: {o}");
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

    container(column![kopf, angaben, ui::linie(), nennungen].spacing(10))
        .padding([14, 16])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

fn knopf<'a>(beschriftung: &'a str, m: Message) -> button::Button<'a, Message> {
    button(t(beschriftung))
        .padding([7, 14])
        .style(stil::knopf)
        .on_press(m)
}

fn mitte<'a>(p: &'a ProjektTab, paar: &'a PersonenPaar, n: usize) -> Element<'a, Message> {
    let mut band = column![].spacing(3);
    for (i, h) in hinweise(paar).into_iter().enumerate() {
        band = band.push(if i == 0 {
            text(h).size(14).font(stil::SANS_HALBFETT)
        } else {
            text(h).size(13).font(stil::SANS).style(stil::text2)
        });
    }
    let (vater, sohn) = richtung(p, paar);
    let (bleibt, _) = behalten(p, paar);
    let bleibt = if bleibt == paar.a.id {
        &paar.a
    } else {
        &paar.b
    };
    let alt_jung = paar.hinweis.alt_jung().is_some();
    let mut knoepfe = row![].spacing(8).align_y(Alignment::Center);
    if !alt_jung {
        knoepfe = knoepfe.push(
            button(t("Dieselbe Person"))
                .padding([7, 14])
                .style(stil::knopf_primaer)
                .on_press(Message::PersonenDieselbe),
        );
    }
    let knoepfe = knoepfe
        .push(
            row![
                button(t("Vater → Sohn"))
                    .padding([7, 14])
                    .style(if alt_jung {
                        stil::knopf_primaer
                    } else {
                        stil::knopf
                    })
                    .on_press(Message::PersonenVaterSohn),
                button(text("umdrehen").size(12).font(stil::SANS))
                    .padding([4, 8])
                    .style(stil::flach)
                    .on_press(Message::PersonenUmdrehen),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .push(knopf("Verschiedene Personen", Message::PersonenVerschieden))
        .push(
            button(t("Überspringen"))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press_maybe((p.personen_pos + 1 < n).then_some(Message::PersonenWeiter)),
        )
        .wrap()
        .vertical_spacing(8);
    let erklaerung = column![
        klein(if alt_jung {
            "„alt“ und „jung“ unterscheiden zwei Personen gleichen Namens; der Alte ist meist der Vater.".to_string()
        } else {
            format!(
                "Dieselbe Person: behalten wird {} (mehr Nennungen); jede Nennung behält ihr Haus und ihre Schreibweise.",
                kurz(bleibt)
            )
        }),
        klein(format!(
            "Vater → Sohn: {} ist Vater von {}.",
            kurz(vater),
            kurz(sohn)
        )),
    ]
    .spacing(2);
    let kopf = column![
        column![
            klein(format!("Paar {} von {}", p.personen_pos + 1, n)),
            halbfett(
                if alt_jung {
                    "Vater → Sohn?"
                } else {
                    "Dieselbe Person?"
                },
                22
            ),
        ]
        .spacing(2),
        container(band)
            .padding([10, 14])
            .width(Length::Fill)
            .style(stil::hinweis_band),
        knoepfe,
        erklaerung,
    ]
    .spacing(12)
    .padding([20, 24])
    .max_width(1100);

    let ansicht = |id: i64| p.personen_ansichten.iter().find(|a| a.id == id);
    let vater_id = vater.id;
    let titel = move |k: &KandidatPerson, wann: &str| {
        let rolle = if k.id == vater_id { "Vater?" } else { "Sohn?" };
        let zusatz = match paar.hinweis.alt_jung() {
            Some(alt) if alt == k.id => " · alt",
            Some(_) => " · jung",
            None => "",
        };
        format!("{wann}{zusatz} · {rolle}")
    };
    let karten = responsive(move |groesse| {
        let a = karte(p, titel(&paar.a, "Früher"), &paar.a, ansicht(paar.a.id));
        let b = karte(p, titel(&paar.b, "Später"), &paar.b, ansicht(paar.b.id));
        if groesse.width >= 720.0 {
            row![a, b].spacing(14).into()
        } else {
            column![a, b].spacing(14).into()
        }
    })
    .height(Length::Shrink);
    column![
        kopf,
        ui::linie(),
        scrollable(container(karten).padding([16, 24]).max_width(1100)).height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let sichtbar = p.personen_sichtbar();
    let Some(paar) = sichtbar.get(p.personen_pos) else {
        return row![
            liste(p),
            ui::trenner(10000.0),
            container(
                column![
                    halbfett("Keine Paare", 22),
                    t(if p.personen_paare.is_empty() {
                        "Keine ähnlich geschriebenen Personen in verschiedenen Häusern."
                    } else {
                        "In dieser Auswahl ist alles entschieden. Ein anderer Filter zeigt weitere Paare."
                    })
                ]
                .spacing(6)
            )
            .padding(40),
        ]
        .into();
    };
    row![
        liste(p),
        ui::trenner(10000.0),
        mitte(p, paar, sichtbar.len())
    ]
    .into()
}
