//! Titelzeile: Logo, Menüs, Rückgängig/Wiederholen, Tabs; rechts „Neue Fassung“,
//! „n zu prüfen“ und das Suchfeld. Aufbau und Verhalten in schmalen Fenstern wie im
//! Lesepult ([`gestalt::titelzeile`]).

use iced::alignment::Vertical;
use iced::widget::{
    Column, Id, Row, button, column, container, opaque, responsive, row, space, stack, text,
    text_input,
};
use iced::{Alignment, Element, Length, Padding};

use gestalt::mass::kuerzen;
use gestalt::titelzeile::{
    HALBFETT, HOEHE, Masse, Plan, RAND, TABS_MENUE, abstand, logo_breite, menue_knopf, menue_rand,
    plan, verlauf_breite, wort,
};
use gestalt::{hinweis, linie, pfad, stil, symbol, tab_knopf_warnung, trenner};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Menue, Message, ProjektTab, Tab, Workspace};
use crate::{hilfe, menueleiste};

/// Logo der Hausgeschichte (Haus, Strich `ROT`).
const LOGO: &[u8] = include_bytes!("../../gestalt/assets/hausgeschichte-logo.svg");

/// Der aktive Tab samt ✕.
pub const TAB_AKTIV: Id = Id::new("titel-tab-aktiv");
/// „▾“: alle Tabs (nur, wenn nicht alle Platz haben).
pub const TAB_AUSWAHL: Id = Id::new("titel-tabs");
/// „n zu prüfen“.
pub const ZU_PRUEFEN: Id = Id::new("titel-zu-pruefen");
/// „Neue Fassung“.
pub const NEUE_FASSUNG: Id = Id::new("titel-neue-fassung");
/// Das Suchfeld.
pub const SUCHFELD: Id = Id::new("titel-suche");

const NEU_WORT: sprache::Wort = sprache::Wort::neu("Neue Fassung", "New version");

fn zu_pruefen(p: &ProjektTab) -> u32 {
    u32::try_from(p.pruefen).unwrap_or(0)
}

/// Die Menüs im Fenster: Name, Nachricht, offen. Unter macOS stehen Bearbeiten, Ansicht und
/// Hilfe in der Systemleiste.
fn menues(app: &App) -> Vec<(&'static str, Message, bool)> {
    let mut aus = vec![(
        tr!("Datei", "File"),
        Message::DateiAnsicht,
        app.datei_ansicht_sichtbar(),
    )];
    if !menueleiste::aktiv() {
        for (name, m) in [
            (tr!("Bearbeiten", "Edit"), Menue::Bearbeiten),
            (tr!("Ansicht", "View"), Menue::Ansicht),
            (tr!("Hilfe", "Help"), Menue::Hilfe),
        ] {
            aus.push((name, Message::MenueUmschalten(m), app.menue == Some(m)));
        }
    }
    aus
}

fn links_breite(app: &App, eng: bool) -> f32 {
    logo_breite(eng)
        + menues(app)
            .iter()
            .map(|(n, ..)| wort(n, 15.0) + 2.0 * menue_rand(eng) + 2.0)
            .sum::<f32>()
        + verlauf_breite(eng)
}

/// Breite eines Tabs und die seines Rahmens (Ränder, ✕).
fn tab_breite(t: &Tab) -> (f32, f32) {
    let (rahmen, name) = match t {
        Tab::Start => (26.0, tr!("Start", "Start")),
        Tab::Projekt(p) => (26.0 + 24.0, p.name.as_str()),
    };
    (rahmen + wort(name, 14.0), rahmen)
}

fn marke_breite(n: u32, kurz: bool) -> f32 {
    20.0 + 16.0 + 6.0 + (wort(&marke_text(n, kurz), 14.0) * HALBFETT).ceil()
}

fn marke_text(n: u32, kurz: bool) -> String {
    if kurz {
        n.to_string()
    } else {
        trf!("{n} zu prüfen", "{n} to review")
    }
}

/// Die gemessenen Breiten für den Zustand der App.
pub fn masse(app: &App) -> Masse {
    let breiten: Vec<(f32, f32)> = app.tabs.iter().map(tab_breite).collect();
    let (tab, tab_rahmen) = app.tabs.get(app.aktiv).map(tab_breite).unwrap_or_default();
    let mut m = Masse {
        links: links_breite(app, false),
        links_eng: links_breite(app, true),
        tabs: breiten.iter().map(|b| b.0 + 2.0).sum(),
        tab,
        tab_rahmen,
        ..Masse::default()
    };
    if app.aktualisierung.angebot().is_some() {
        m.neu = 20.0 + 16.0 + 6.0 + wort(NEU_WORT.t(), 14.0);
        m.neu_kurz = 20.0 + 16.0;
    }
    if let Some(p) = app.projekt().filter(|_| !app.datei_offen) {
        m.rechts = true;
        let n = zu_pruefen(p);
        if n > 0 {
            m.marke = marke_breite(n, false);
            m.marke_kurz = marke_breite(n, true);
        }
    }
    m
}

// ---------- Ansicht ----------

fn links_ansicht(app: &App, eng: bool) -> Element<'_, Message> {
    let mut knoepfe = Row::new().spacing(2).align_y(Alignment::Center);
    for (name, m, an) in menues(app) {
        knoepfe = knoepfe.push(menue_knopf(name, an, eng, m));
    }
    let verlauf = |p: &'static str, nachricht: Option<Message>, tipp: String| {
        let farbe = if nachricht.is_some() {
            stil::TEXT2
        } else {
            stil::RAND
        };
        hinweis(
            button(symbol(p, 18.0, farbe))
                .padding([5, if eng { 3 } else { 7 }])
                .style(stil::flach)
                .on_press_maybe(nachricht),
            tipp,
        )
    };
    let projekt = app.projekt();
    let zurueck = projekt.and_then(|p| p.rueckgaengig_text());
    let vor = projekt.and_then(|p| p.wiederholen_text());
    let mut r = row![
        container(gestalt::logo(LOGO)).padding(Padding::ZERO.left(2).right(if eng {
            4.0
        } else {
            12.0
        })),
        knoepfe,
    ]
    .align_y(Alignment::Center);
    r = if eng {
        r.push(space().width(4))
    } else {
        r.push(container(trenner(22.0)).padding([0, 8]))
    };
    r.push(verlauf(
        pfad::RUECKGAENGIG,
        zurueck.map(|_| Message::Rueckgaengig),
        verlauf_tipp(
            tr!("Rückgängig", "Undo"),
            zurueck,
            hilfe::RUECKGAENGIG.0.t(),
        ),
    ))
    .push(verlauf(
        pfad::WIEDERHOLEN,
        vor.map(|_| Message::Wiederholen),
        verlauf_tipp(tr!("Wiederholen", "Redo"), vor, hilfe::WIEDERHOLEN.0.t()),
    ))
    .into()
}

/// Tooltip der Verlaufsknöpfe: „Rückgängig: Spaltenanfang (Cmd+Z)“, ohne Schritt nur
/// „Rückgängig (Cmd+Z)“.
pub fn verlauf_tipp(was: &str, schritt: Option<&str>, kuerzel: &str) -> String {
    match schritt {
        Some(s) => format!("{was}: {s} ({kuerzel})"),
        None => format!("{was} ({kuerzel})"),
    }
}

/// Ein Tab; `breite` kürzt seinen Namen (der ganze steht dann im Tooltip).
fn tab_ansicht<'a>(app: &'a App, i: usize, breite: Option<f32>) -> Element<'a, Message> {
    let aktiv = i == app.aktiv;
    let t = &app.tabs[i];
    let (name, zu) = match t {
        Tab::Start => (tr!("Start", "Start"), None),
        Tab::Projekt(p) => (p.name.as_str(), Some(Message::TabSchliessen(i))),
    };
    let (ganz, rahmen) = tab_breite(t);
    let gekuerzt = breite.is_some_and(|b| b + 0.5 < ganz);
    let gezeigt = if gekuerzt {
        kuerzen(name, 14.0, breite.unwrap_or(ganz) - rahmen)
    } else {
        name.to_owned()
    };
    let knopf = tab_knopf_warnung(gezeigt, aktiv, Message::TabWaehlen(i), zu, false);
    let knopf = if gekuerzt {
        hinweis(knopf, name)
    } else {
        knopf
    };
    if aktiv {
        container(knopf).id(TAB_AKTIV).into()
    } else {
        knopf
    }
}

fn tabs_ansicht<'a>(app: &'a App, plan: &Plan) -> Element<'a, Message> {
    let mut tabs = Row::new().spacing(2).align_y(Alignment::End);
    if plan.nur_aktiver {
        tabs = tabs.push(tab_ansicht(app, app.aktiv, Some(plan.tab)));
        if app.tabs.len() > 1 {
            tabs = tabs.push(
                container(hinweis(
                    button(symbol(pfad::UNTEN, 12.0, stil::TEXT2))
                        .padding([10, 5])
                        .style(stil::flach)
                        .on_press(Message::MenueUmschalten(Menue::Tabs)),
                    tr!("Alle offenen Projekte", "All open projects"),
                ))
                .id(TAB_AUSWAHL),
            );
        }
    } else {
        for i in 0..app.tabs.len() {
            tabs = tabs.push(tab_ansicht(app, i, None));
        }
    }
    container(tabs)
        .height(Length::Fill)
        .width(Length::Fill)
        .align_y(Vertical::Bottom)
        .clip(true)
        .into()
}

/// „n zu prüfen“: ein Klick führt in den Bereich Prüfen.
fn zu_pruefen_marke<'a>(offen: u32, kurz: bool) -> Element<'a, Message> {
    let marke = button(
        row![
            symbol(pfad::WARN, 16.0, stil::BERNSTEIN),
            text(marke_text(offen, kurz))
                .size(14)
                .font(stil::SANS_HALBFETT)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(stil::pruef_knopf)
    .on_press(Message::WorkspaceWaehlen(Workspace::Pruefen));
    container(hinweis(
        marke,
        trf!(
            "{offen} zu prüfen: Fundstellen mit unsicherer Lesung – Klick: Prüfen",
            "{offen} to review: source entries with uncertain readings – click: Review"
        ),
    ))
    .id(ZU_PRUEFEN)
    .into()
}

/// Das Suchfeld, `breite` Punkte breit.
fn suchfeld(p: &ProjektTab, breite: f32) -> Element<'_, Message> {
    let lang = tr!("Haus, Person, Fundstelle", "House, person, entry");
    // Im schmalen Feld ein kurzer Platzhalter statt eines abgeschnittenen.
    let platzhalter = if wort(lang, 14.0) + 44.0 <= breite {
        lang
    } else {
        tr!("Suchen …", "Search …")
    };
    let feld = text_input(platzhalter, &p.suche)
        .id(SUCHFELD)
        .on_input(Message::Suche)
        .on_submit(Message::SucheAbschicken)
        .padding(Padding::new(5.0).left(32).right(10))
        .size(14)
        .font(stil::SANS)
        .width(breite)
        .style(stil::feld);
    // Die Lupe liegt über dem Rand links im Feld.
    let lupe = container(symbol(pfad::LUPE, 16.0, stil::GEDAEMPFT))
        .padding(Padding::ZERO.left(9))
        .center_y(Length::Fill);
    hinweis(
        stack![feld, lupe],
        tr!(
            "Haus, Person oder Fundstelle suchen",
            "Search for a house, person or source entry"
        ),
    )
}

/// Der Knopf „Neue Fassung“ ([`crate::aktualisierung`]).
fn neue_fassung_knopf<'a>(version: &str, kurz: bool) -> Element<'a, Message> {
    let mut inhalt = row![symbol(pfad::LADEN, 16.0, stil::BLAU)]
        .spacing(6)
        .align_y(Alignment::Center);
    if !kurz {
        inhalt = inhalt.push(text(NEU_WORT.t()).size(14).wrapping(text::Wrapping::None));
    }
    let knopf = button(inhalt)
        .padding([5, 10])
        .style(stil::knopf)
        .on_press(Message::Aktualisierung(AktualisierungNachricht::Zeigen));
    container(hinweis(
        knopf,
        trf!(
            "Hausgeschichte {version} ist da",
            "Hausgeschichte {version} is available"
        ),
    ))
    .id(NEUE_FASSUNG)
    .into()
}

/// Die Titelzeile.
pub fn ansicht(app: &App) -> Element<'_, Message> {
    let leiste = responsive(move |platz| {
        let plan = plan(platz.width, &masse(app));
        let mut leiste = row![
            links_ansicht(app, plan.links_eng),
            space().width(if plan.links_eng { 6 } else { 16 }),
            tabs_ansicht(app, &plan),
        ]
        .align_y(Alignment::Center)
        .padding([0.0, RAND])
        .height(HOEHE);
        if let Some(f) = app.aktualisierung.angebot().filter(|_| plan.neu) {
            leiste = leiste
                .push(space().width(abstand(plan.links_eng)))
                .push(neue_fassung_knopf(&f.version, plan.status_kurz));
        }
        if let Some(p) = app.projekt().filter(|_| !app.datei_offen) {
            let mut r = Row::new()
                .spacing(abstand(plan.links_eng))
                .align_y(Alignment::Center);
            let offen = zu_pruefen(p);
            if offen > 0 {
                r = r.push(zu_pruefen_marke(offen, plan.marke_kurz));
            }
            leiste = leiste
                .push(space().width(abstand(plan.links_eng)))
                .push(r.push(suchfeld(p, plan.suche)));
        }
        leiste.into()
    });
    column![
        container(leiste)
            .style(stil::leiste)
            .width(Length::Fill)
            .height(HOEHE),
        linie()
    ]
    .into()
}

/// Waagerechte Lage des Menüs `menue` unter seinem Knopf bei der Fensterbreite `breite`.
pub fn menue_x(app: &App, menue: Menue, breite: f32) -> f32 {
    let eng = plan(breite, &masse(app)).links_eng;
    let mut x = RAND + logo_breite(eng);
    for (name, m, _) in menues(app) {
        if matches!(m, Message::MenueUmschalten(k) if k == menue) {
            break;
        }
        x += wort(name, 15.0) + 2.0 * menue_rand(eng) + 2.0;
    }
    x
}

/// Die Auswahl aller offenen Projekte unter dem aktiven Tab.
pub fn tabs_menue(app: &App) -> Element<'_, Message> {
    responsive(move |platz| {
        let p = plan(platz.width, &masse(app));
        let links = RAND + links_breite(app, p.links_eng);
        let liste = Column::with_children(app.tabs.iter().enumerate().map(|(i, t)| {
            let name = match t {
                Tab::Start => tr!("Start", "Start"),
                Tab::Projekt(p) => p.name.as_str(),
            };
            button(text(name).size(14))
                .padding([7, 12])
                .width(Length::Fill)
                .style(if i == app.aktiv {
                    stil::flach_aktiv
                } else {
                    stil::flach
                })
                .on_press(Message::TabWaehlen(i))
                .into()
        }))
        .spacing(2);
        let karte = container(liste)
            .style(stil::menue)
            .padding(6)
            .width(TABS_MENUE);
        container(opaque(karte))
            .padding(
                Padding::ZERO
                    .top(HOEHE)
                    .left(links.min(platz.width - TABS_MENUE - 8.0).max(0.0)),
            )
            .into()
    })
    .into()
}
