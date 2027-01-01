//! Wo eine KI gerade arbeitet. Die KI-Anbindung ist ein eigener Prozess; sie meldet jede Stelle
//! über eine kleine Datei neben der Liste der zuletzt geöffneten Projekte. Die App liest sie im
//! Takt, zeigt die Stelle an und springt auf Wunsch dorthin. In der Projektdatei steht davon nichts.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use iced::widget::{Space, button, container, row, text};
use iced::{Alignment, Element, Task};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::app::{App, Message, ProjektTab, Tab, Workspace};
use crate::datei::gleiche_datei;
use crate::ui::{self, t};
use crate::{freigabe, stil};

/// So lange (Sekunden) gilt eine Meldung: Zwischen zwei Aufrufen denkt die KI auch einmal nach.
const SICHTBAR: u64 = 45;
/// Eine ältere Bitte, etwas zu zeigen, gilt nicht mehr.
const ZEIGEN: u64 = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stelle {
    Haus {
        nummer: String,
        /// Name der Zählung; ohne sie die der App
        zaehlung: Option<String>,
    },
    Person(i64),
    Fundstelle(i64),
    Quelle(i64),
    Karte(i64),
    Zeichnung(i64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Taetigkeit {
    pub programm: String,
    pub projekt: PathBuf,
    pub schreibt: bool,
    pub stelle: Option<Stelle>,
    /// Millisekunden seit 1970
    pub zeit: u64,
}

/// Eine Tätigkeit im geöffneten Projekt, fertig zum Anzeigen.
#[derive(Debug, Clone, PartialEq)]
pub struct Gezeigt {
    pub taetigkeit: Taetigkeit,
    /// „Bürgerbuch, S. 12“; leer, wenn keine Stelle genannt ist oder es sie nicht mehr gibt
    pub ort: String,
    /// Zählung und Nummer des Hauses, um das es geht
    pub haus: Option<(i64, String)>,
}

impl Gezeigt {
    pub fn ist_haus(&self, zaehlung: i64, nr: &str) -> bool {
        self.haus
            .as_ref()
            .is_some_and(|(z, n)| *z == zaehlung && n == nr)
    }

    pub fn ist_fundstelle(&self, id: i64) -> bool {
        self.taetigkeit.stelle == Some(Stelle::Fundstelle(id))
    }

    fn text(&self) -> String {
        match kurz(&self.ort, 44) {
            o if o.is_empty() => tr!("KI arbeitet", "AI is working").into(),
            o => trf!("KI arbeitet: {o}", "AI is working: {o}"),
        }
    }
}

fn kurz(t: &str, hoechstens: usize) -> String {
    if t.chars().count() <= hoechstens {
        return t.to_owned();
    }
    let mut k: String = t.chars().take(hoechstens - 1).collect();
    k.push('…');
    k
}

fn jetzt() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Sekunden seit der Meldung.
fn alter(t: &Taetigkeit) -> u64 {
    jetzt().saturating_sub(t.zeit) / 1000
}

fn datei(zuletzt: &Path, zeigen: bool) -> PathBuf {
    zuletzt.with_file_name(if zeigen {
        "ki-zeigen.json"
    } else {
        "ki-taetigkeit.json"
    })
}

fn lesen<T: DeserializeOwned>(datei: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(datei).ok()?).ok()
}

/// Ersetzt die Datei in einem Schritt: Die App liest nie eine halbe.
fn schreiben(datei: &Path, t: &Taetigkeit) -> std::io::Result<()> {
    let neu = datei.with_extension(format!("{}.neu", std::process::id()));
    std::fs::write(&neu, serde_json::to_string(t)?)?;
    std::fs::rename(&neu, datei).inspect_err(|_| {
        let _ = std::fs::remove_file(&neu);
    })
}

/// Meldet, wo die KI ist. Scheitert es, arbeitet sie trotzdem weiter.
pub(crate) fn melden(
    zuletzt: Option<&Path>,
    programm: &str,
    projekt: &Path,
    schreibt: bool,
    stelle: Option<Stelle>,
) {
    if let Some(z) = zuletzt {
        let t = Taetigkeit {
            programm: programm.into(),
            projekt: projekt.into(),
            schreibt,
            stelle,
            zeit: jetzt(),
        };
        let _ = schreiben(&datei(z, false), &t);
    }
}

/// Bittet die App, diese Stelle zu zeigen.
pub(crate) fn zeigen_lassen(
    zuletzt: Option<&Path>,
    programm: &str,
    projekt: &Path,
    stelle: Stelle,
) -> Result<(), String> {
    let z = zuletzt.ok_or(tr!(
        "Die App ist hier nicht erreichbar.",
        "The app cannot be reached here."
    ))?;
    let t = Taetigkeit {
        programm: programm.into(),
        projekt: projekt.into(),
        schreibt: false,
        stelle: Some(stelle),
        zeit: jetzt(),
    };
    schreiben(&datei(z, true), &t).map_err(|e| e.to_string())
}

/// Die Stelle, um die es in den Angaben zu einem Werkzeug oder in seiner Antwort geht.
pub(crate) fn stelle_in(v: &Value) -> Option<Stelle> {
    let zahl = |n: &str| v[n].as_i64();
    let erste = || v["personen"].as_array()?.first()?.as_i64();
    let eingetragen = || v["fundstellen"].as_array()?.last()?["fundstelle"].as_i64();
    if let Some(id) = zahl("fundstelle").or_else(eingetragen) {
        return Some(Stelle::Fundstelle(id));
    }
    if let Some(id) = zahl("zeichnung") {
        return Some(Stelle::Zeichnung(id));
    }
    if let Some(id) = zahl("quelle") {
        return Some(Stelle::Quelle(id));
    }
    if let Some(id) = zahl("person").or(zahl("sohn")).or_else(erste) {
        return Some(Stelle::Person(id));
    }
    if let Some(id) = zahl("karte") {
        return Some(Stelle::Karte(id));
    }
    let nummer = match &v["nummer"] {
        Value::Number(n) => n.to_string(),
        n => n.as_str()?.trim().to_owned(),
    };
    Some(Stelle::Haus {
        nummer,
        zaehlung: v["zaehlung"].as_str().map(|z| z.trim().to_owned()),
    })
}

/// Zählung und Nummer eines Hauses.
fn haus_von(p: &ProjektTab, nummer: &str, zaehlung: Option<&str>) -> Option<(i64, String)> {
    let nr = kern::hausnummer::normalisieren(nummer)?;
    let h = match zaehlung {
        Some(name) => {
            let z = p.zaehlungen.iter().find(|z| z.name == name)?.id;
            p.projekt.haus_ansicht_in(z, &nr)
        }
        None => p.projekt.haus_ansicht(&nr),
    };
    h.ok().flatten().map(|h| (h.zaehlung_id, h.nr))
}

/// Haus und Nennung, unter denen eine Person zu sehen ist.
fn haus_der_person(p: &ProjektTab, id: i64) -> Option<(i64, String, i64)> {
    let x = p.projekt.person_ansicht(id).ok().flatten()?;
    x.haeuser.iter().find_map(|h| {
        let k = h.haus.as_ref()?;
        Some((
            k.zaehlung_id,
            k.nr.clone(),
            h.nennungen.first()?.ereignis_id,
        ))
    })
}

fn plan_mit_zeichnung(p: &ProjektTab, id: i64) -> Option<(i64, kern::Zeichnung)> {
    p.plaene.iter().find_map(|plan| {
        let a = p.projekt.plan_ansicht(plan.id).ok().flatten()?;
        Some((plan.id, a.zeichnung(id)?.clone()))
    })
}

/// Lesbarer Ort und das Haus dazu; `None`, wenn es die Stelle nicht (mehr) gibt.
fn ort(p: &ProjektTab, s: &Stelle) -> Option<(String, Option<(i64, String)>)> {
    let haus = |nr: &str| trf!("Haus {nr}", "House {nr}");
    Some(match s {
        Stelle::Haus { nummer, zaehlung } => {
            let (z, nr) = haus_von(p, nummer, zaehlung.as_deref())?;
            (haus(&nr), Some((z, nr)))
        }
        Stelle::Person(id) => {
            let name = p.projekt.person_ansicht(*id).ok().flatten()?.name;
            (name, haus_der_person(p, *id).map(|(z, nr, _)| (z, nr)))
        }
        Stelle::Fundstelle(id) => {
            let f = p.projekt.fundstelle(*id).ok().flatten()?;
            let q = p.quellen.iter().find(|q| q.id == f.quelle_id);
            let name = q.map_or(f.quelle_titel.as_str(), |q| {
                q.signatur.as_deref().unwrap_or(&q.titel)
            });
            let ort = trf!("{name}, {}", "{name}, {}", f.angabe);
            // die Zählung einer Quelle ist die ihrer Häuser
            let z = q.map(|q| q.zaehlung_id);
            (ort, z.zip(f.haus))
        }
        Stelle::Quelle(id) => {
            let q = p.quellen.iter().find(|q| q.id == *id)?;
            (q.signatur.clone().unwrap_or_else(|| q.titel.clone()), None)
        }
        Stelle::Karte(id) => {
            let plan = p.plaene.iter().find(|x| x.id == *id)?;
            (trf!("Karte {}", "Map {}", plan.name), None)
        }
        Stelle::Zeichnung(id) => {
            let (_, z) = plan_mit_zeichnung(p, *id)?;
            let art = match z.art {
                kern::ZeichnungArt::Grundstueck => tr!("Grundstück", "Plot"),
                kern::ZeichnungArt::Strasse => tr!("Straße", "Street"),
            };
            (
                format!("{art} {}", z.name.unwrap_or_default())
                    .trim()
                    .to_owned(),
                None,
            )
        }
    })
}

/// Liest nach, wo die KI ist und was sie zeigen möchte.
pub(crate) fn nachsehen(app: &mut App) -> Task<Message> {
    let Some(zuletzt) = app.zuletzt_datei.clone() else {
        return Task::none();
    };
    let t = lesen::<Taetigkeit>(&datei(&zuletzt, false)).filter(|t| alter(t) <= SICHTBAR);
    for tab in &mut app.tabs {
        let Tab::Projekt(p) = tab else { continue };
        let Some(t) = t.as_ref().filter(|t| gleiche_datei(&t.projekt, &p.pfad)) else {
            p.ki_taetigkeit = None;
            continue;
        };
        if p.ki_taetigkeit.as_ref().is_some_and(|g| g.taetigkeit == *t) {
            continue;
        }
        let stelle = t.stelle.as_ref().and_then(|s| ort(p, s));
        let (ort, haus) = stelle.unwrap_or_default();
        p.ki_taetigkeit = Some(Gezeigt {
            taetigkeit: t.clone(),
            ort,
            haus,
        });
        p.ki_frei = freigabe::erlaubt(Some(&zuletzt), &p.pfad);
    }
    zeigen_nachsehen(app, &zuletzt)
}

fn zeigen_nachsehen(app: &mut App, zuletzt: &Path) -> Task<Message> {
    let Some(t) = lesen::<Taetigkeit>(&datei(zuletzt, true)) else {
        return Task::none();
    };
    if t.zeit <= app.ki_gezeigt {
        return Task::none();
    }
    app.ki_gezeigt = t.zeit;
    let frisch = alter(&t) <= ZEIGEN;
    let Some(stelle) = t.stelle.filter(|_| frisch) else {
        return Task::none();
    };
    let Some(i) = app
        .tabs
        .iter()
        .position(|x| matches!(x, Tab::Projekt(p) if gleiche_datei(&t.projekt, &p.pfad)))
    else {
        return Task::none();
    };
    let Tab::Projekt(p) = &app.tabs[i] else {
        return Task::none();
    };
    let wo = ort(p, &stelle).map(|o| o.0).unwrap_or_default();
    // nie jemandem eine Eingabe wegnehmen, auch nicht im Tab davor
    if app.dialog.is_some() || beschaeftigt(p) || app.projekt().is_some_and(beschaeftigt) {
        app.melden(
            trf!(
                "Die KI möchte dir {wo} zeigen. Schließe dafür erst die offene Eingabe.",
                "The AI would like to show you {wo}. Close the open input first."
            ),
            false,
        );
        return Task::none();
    }
    app.tab_waehlen(i);
    springen(app, &stelle)
}

/// Ist eine Eingabe offen, die ein Wechsel der Ansicht verwerfen würde?
fn beschaeftigt(p: &ProjektTab) -> bool {
    p.erfassung.is_some()
        || p.tabellen_import.is_some()
        || p.karten_import.is_some()
        || p.quelle_entwurf.is_some()
        || p.lesepult.vorschau.is_some()
        || p.zeichnen.offen
}

/// Öffnet die Stelle im aktiven Projekt.
pub(crate) fn springen(app: &mut App, s: &Stelle) -> Task<Message> {
    let weg = || {
        tr!(
            "Diese Stelle gibt es nicht mehr.",
            "This place no longer exists."
        )
    };
    let Some(p) = app.projekt() else {
        return Task::none();
    };
    let nachrichten: Vec<Message> = match s {
        Stelle::Haus { nummer, zaehlung } => haus_von(p, nummer, zaehlung.as_deref())
            .map(|(z, nr)| vec![Message::HausInZaehlung(z, nr)])
            .unwrap_or_default(),
        Stelle::Person(id) => match haus_der_person(p, *id) {
            Some((z, nr, nennung)) => vec![
                Message::HausInZaehlung(z, nr),
                Message::NennungWaehlen(nennung),
            ],
            // ohne Haus: dort, wo sie genannt ist
            None => p
                .projekt
                .person_ansicht(*id)
                .ok()
                .flatten()
                .and_then(|x| {
                    let n = x.haeuser.first()?.nennungen.first()?;
                    Some(vec![Message::QuelleOeffnen {
                        quelle: n.quelle_id,
                        fundstelle: n.fundstelle_id,
                    }])
                })
                .unwrap_or_default(),
        },
        Stelle::Fundstelle(id) => p
            .projekt
            .fundstelle(*id)
            .ok()
            .flatten()
            .map(|f| {
                vec![Message::QuelleOeffnen {
                    quelle: f.quelle_id,
                    fundstelle: f.id,
                }]
            })
            .unwrap_or_default(),
        Stelle::Quelle(id) if p.quellen.iter().any(|q| q.id == *id) => vec![
            Message::WorkspaceWaehlen(Workspace::Quellen),
            Message::QuelleWaehlen(*id),
        ],
        Stelle::Karte(id) if p.plaene.iter().any(|x| x.id == *id) => karte_oeffnen(p, *id),
        Stelle::Zeichnung(id) => match plan_mit_zeichnung(p, *id) {
            Some((plan, z)) => {
                let mut l = karte_oeffnen(p, plan);
                l.push(Message::KarteStelle(z.punkte[z.punkte.len() / 2]));
                l
            }
            None => vec![],
        },
        Stelle::Quelle(_) | Stelle::Karte(_) => vec![],
    };
    if nachrichten.is_empty() {
        app.melden(weg(), true);
        return Task::none();
    }
    Task::batch(nachrichten.into_iter().map(|m| app.update(m)))
}

fn karte_oeffnen(p: &ProjektTab, id: i64) -> Vec<Message> {
    let mut l = vec![Message::WorkspaceWaehlen(Workspace::Karte)];
    if p.plan_id != Some(id) {
        l.push(Message::PlanWaehlen(id));
    }
    l
}

pub fn update(app: &mut App, m: Message) -> Task<Message> {
    let Some(p) = app.projekt() else {
        return Task::none();
    };
    match m {
        Message::KiStelleZeigen => {
            if beschaeftigt(p) {
                app.melden(
                    tr!(
                        "Erst die offene Eingabe speichern oder abbrechen.",
                        "First save or cancel the open input."
                    ),
                    false,
                );
                return Task::none();
            }
            match p
                .ki_taetigkeit
                .as_ref()
                .and_then(|g| g.taetigkeit.stelle.clone())
            {
                Some(s) => springen(app, &s),
                None => Task::none(),
            }
        }
        Message::KiAnhalten => {
            let task = app.update(Message::KiFreigeben(false));
            if app.projekt().is_some_and(|p| !p.ki_frei) {
                app.melden(
                    tr!(
                        "Angehalten. Wieder erlauben: Prüfen › Von KI.",
                        "Stopped. Allow again: Review › From AI."
                    ),
                    false,
                );
            }
            task
        }
        _ => Task::none(),
    }
}

/// Der Hinweis rechts in der Werkzeugleiste und seine Breite.
pub(crate) fn hinweis(p: &ProjektTab, kurz: bool) -> Option<(Element<'_, Message>, f32)> {
    use gestalt::titelzeile::wort;
    let g = p.ki_taetigkeit.as_ref()?;
    let satz = if kurz { "KI".into() } else { g.text() };
    let anhalten = (p.ki_frei && g.taetigkeit.schreibt).then(|| tr!("Anhalten", "Stop"));
    let breite = wort(&satz, 13.0) + 46.0 + anhalten.map_or(0.0, |a| wort(a, 13.0) + 28.0);
    let farbe = stil::VIOLETT;
    let punkt = container(Space::new().width(8).height(8)).style(move |_| container::Style {
        background: Some(farbe.into()),
        border: stil::rand(farbe, 0.0, 4.0),
        ..Default::default()
    });
    let knopf = button(
        row![
            punkt,
            text(satz)
                .size(13)
                .font(stil::SANS)
                .style(move |_| text::Style { color: Some(farbe) })
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .style(stil::flach)
    .on_press_maybe(
        g.taetigkeit
            .stelle
            .as_ref()
            .map(|_| Message::KiStelleZeigen),
    );
    let knopf = if kurz {
        gestalt_hinweis(knopf, g.text())
    } else {
        knopf.into()
    };
    let stopp = anhalten.map(|a| {
        button(t(a))
            .padding([5, 10])
            .style(stil::knopf)
            .on_press(Message::KiAnhalten)
    });
    Some((
        row![knopf]
            .push(stopp)
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        breite,
    ))
}

fn gestalt_hinweis<'a>(e: impl Into<Element<'a, Message>>, satz: String) -> Element<'a, Message> {
    iced::widget::tooltip(
        e,
        container(ui::klein(satz))
            .padding([6, 10])
            .style(stil::tooltip),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}
