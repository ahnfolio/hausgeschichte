//! Werkzeugleiste, Menüs und Verteilung auf die Workspaces.

use iced::widget::{Column, button, column, container, responsive, row};
use iced::{Alignment, Element, Length, Padding};

use gestalt::hinweis;
use gestalt::menue::eintrag;
use gestalt::titelzeile::{HALBFETT, HOEHE, wort};

use crate::aktualisierung::AktualisierungNachricht;
use crate::anordnung;
use crate::app::{App, Menue, Message, ProjektTab, Workspace};
use crate::ui::{self, klein, pfad, symbol, t};
use crate::{hilfe, stil};

/// Höhe der Werkzeugleiste, in jedem Bereich gleich.
const LEISTE_HOEHE: f32 = 56.0;
/// Abstand der Teile, Rand der Leiste.
const ABSTAND: f32 = 4.0;
const RAND: f32 = 10.0;

/// Teil der Werkzeugleiste.
pub(crate) enum Teil<'a> {
    /// Symbol, Name; ohne Nachricht aus.
    Knopf(&'static str, &'static str, Option<Message>),
    /// Wie `Knopf`, aber an oder aus.
    Schalter(&'static str, &'static str, bool, Option<Message>),
    Strich,
    /// Auswahlliste und ihre Breite.
    Auswahl(Element<'a, Message>, f32),
}

impl<'a> Teil<'a> {
    /// Breite mit den Wörtern.
    fn breite(&self) -> f32 {
        match self {
            Teil::Knopf(_, name, _) | Teil::Schalter(_, name, ..) => {
                wort(name, 14.0) + 16.0 + 6.0 + 20.0
            }
            Teil::Strich => 1.0,
            Teil::Auswahl(_, b) => *b,
        }
    }

    /// `kurz`: nur das Symbol, der Name als Tooltip.
    fn ansicht(self, kurz: bool) -> Element<'a, Message> {
        match self {
            Teil::Knopf(p, name, nachricht) if kurz => {
                let farbe = if nachricht.is_some() {
                    stil::TEXT2
                } else {
                    stil::RAND
                };
                hinweis(
                    button(symbol(p, 18.0, farbe))
                        .padding([7, 9])
                        .style(stil::flach)
                        .on_press_maybe(nachricht),
                    name,
                )
            }
            Teil::Knopf(p, name, nachricht) => gestalt::werkzeug(p, name, None, nachricht),
            Teil::Schalter(p, name, an, nachricht) => {
                let farbe = match (an, nachricht.is_some()) {
                    (_, false) => stil::RAND,
                    (true, _) => stil::BLAU_DUNKEL,
                    _ => stil::TEXT2,
                };
                let inhalt = row![symbol(p, if kurz { 18.0 } else { 16.0 }, farbe)]
                    .push((!kurz).then(|| t(name)))
                    .spacing(6)
                    .align_y(Alignment::Center);
                let knopf = button(inhalt)
                    .padding(if kurz { [7, 9] } else { [6, 10] })
                    .style(move |t, s| {
                        if an {
                            stil::knopf_an(true)(t, s)
                        } else {
                            stil::flach(t, s)
                        }
                    })
                    .on_press_maybe(nachricht);
                if kurz {
                    hinweis(knopf, name)
                } else {
                    knopf.into()
                }
            }
            Teil::Strich => ui::trenner(28.0),
            Teil::Auswahl(e, _) => e,
        }
    }
}

/// Breite einer Auswahlliste mit diesen Einträgen; lange Namen kürzt die Liste.
pub(crate) fn auswahl_breite<'a>(namen: impl Iterator<Item = &'a str>) -> f32 {
    namen.map(|n| wort(n, 13.0)).fold(60.0, f32::max).min(220.0) + 44.0
}

/// Werkzeugleiste eines Projekts: Bereich und seine Werkzeuge. Reicht die Breite nicht,
/// stehen die Werkzeuge ohne Wort da.
pub fn werkzeugleiste(p: &ProjektTab) -> Element<'_, Message> {
    let ws = p.workspace;
    let leiste = responsive(move |platz| {
        let umschalter = button(
            row![
                symbol(ws.pfad(), 18.0, stil::TINTE),
                ui::halbfett(ws.name(), 14),
                symbol(pfad::UNTEN, 14.0, stil::TINTE),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style(stil::knopf)
        .on_press(Message::MenueUmschalten(Menue::Workspace));
        let modus = wort(ws.name(), 14.0) * HALBFETT + 18.0 + 14.0 + 16.0 + 24.0;

        let mut teile = werkzeuge(p);
        if !teile.is_empty() {
            teile.insert(0, Teil::Strich);
        }
        let breite: f32 = teile.iter().map(|t| t.breite() + ABSTAND).sum();
        // der Hinweis auf die KI ganz, wenn er neben die Werkzeuge mit Wort passt, sonst kurz
        let frei = platz.width - 2.0 * RAND - modus - breite - 2.0 * ABSTAND;
        let ki = crate::taetigkeit::hinweis(p, false)
            .filter(|(_, b)| *b <= frei)
            .or_else(|| crate::taetigkeit::hinweis(p, true));
        let kurz = ki.as_ref().map_or(0.0, |k| k.1) > frei;
        row![umschalter]
            .extend(teile.into_iter().map(|t| t.ansicht(kurz)))
            .push(ki.is_some().then(iced::widget::space::horizontal))
            .push(ki.map(|k| k.0))
            .spacing(ABSTAND)
            .align_y(Alignment::Center)
            .height(Length::Fill)
            .padding([0.0, RAND])
            .into()
    });
    column![
        container(leiste)
            .style(stil::grund_hell)
            .width(Length::Fill)
            .height(LEISTE_HOEHE),
        ui::linie()
    ]
    .into()
}

fn werkzeuge(p: &ProjektTab) -> Vec<Teil<'_>> {
    match p.workspace {
        Workspace::Haeuser => {
            let mut teile = vec![
                Teil::Knopf(
                    pfad::RASTER,
                    tr!("Alle Häuser", "All houses"),
                    Some(Message::AlleHaeuser),
                ),
                Teil::Knopf(
                    pfad::PLUS,
                    tr!("Neue Fundstelle", "New source entry"),
                    Some(Message::FundstelleNeu),
                ),
            ];
            if let Some((a, breite)) = crate::zaehlungen::auswahl(p) {
                teile.extend([Teil::Strich, Teil::Auswahl(a, breite)]);
            }
            teile
        }
        Workspace::Quellen => vec![
            Teil::Knopf(
                pfad::QUELLE,
                tr!("Neue Quelle", "New source"),
                Some(Message::QuelleNeu),
            ),
            Teil::Knopf(
                pfad::TABELLE,
                tr!("Tabelle importieren", "Import table"),
                Some(Message::TabelleImportieren),
            ),
            Teil::Knopf(
                pfad::RASTER,
                tr!("Zählungen", "Numberings"),
                Some(Message::ZaehlungenZeigen),
            ),
            Teil::Knopf(
                pfad::STIFT,
                tr!("Angaben bearbeiten", "Edit details"),
                p.quelle_gewaehlt.map(|_| Message::QuelleBearbeiten),
            ),
            Teil::Knopf(
                pfad::PLUS,
                tr!("Neue Fundstelle", "New source entry"),
                Some(Message::FundstelleNeu),
            ),
        ],
        // die Knöpfe gelten der Fundstelle der Prüfliste, nur dort sichtbar
        Workspace::Pruefen if p.pruef_art == crate::app::PruefArt::Fundstellen => {
            let da = p.pruef_aktuell.is_some();
            vec![
                Teil::Knopf(
                    pfad::HAKEN,
                    tr!("Geprüft", "Reviewed"),
                    da.then_some(Message::AlsGeprueft),
                ),
                Teil::Knopf(
                    pfad::PFEIL,
                    tr!("Überspringen", "Skip"),
                    da.then_some(Message::PruefenWeiter),
                ),
            ]
        }
        Workspace::Pruefen => vec![],
        Workspace::Karte => crate::karte::werkzeuge(p),
    }
}

/// Meldungsleiste unter der Werkzeugleiste.
pub fn meldung(m: &crate::app::Meldung) -> Element<'_, Message> {
    container(
        row![
            t(m.text.as_str()).width(Length::Fill),
            m.download_seite.then(|| {
                button(t(tr!("Zur Download-Seite", "To the download page")))
                    .padding([3, 10])
                    .style(stil::knopf)
                    .on_press(Message::Aktualisierung(AktualisierungNachricht::Seite))
            }),
            button(symbol(pfad::KREUZ, 14.0, stil::TEXT2))
                .padding(4)
                .style(stil::flach)
                .on_press(Message::MeldungSchliessen),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([6, 16]),
    )
    .style(stil::meldung(m.fehler))
    .width(Length::Fill)
    .into()
}

/// Inhalt des aktiven Workspace.
pub fn workspace<'a>(app: &'a App, p: &'a ProjektTab) -> Element<'a, Message> {
    if let Some(teile) = teile(p) {
        return anordnung::ansicht(app, p.sicht(), teile);
    }
    if let Some(imp) = &p.tabellen_import {
        return crate::tabelle::ansicht(p, imp);
    }
    if let Some(v) = &p.lesepult.vorschau {
        return crate::lesepult::vorschau(p, v);
    }
    if let Some(imp) = &p.karten_import {
        return crate::karte::import_ansicht(p, imp);
    }
    if p.zaehlungen_offen {
        return crate::zaehlungen::ansicht(p);
    }
    if let Some(e) = &p.erfassung {
        return crate::erfassen::maske(p, e);
    }
    match p.workspace {
        Workspace::Karte => crate::karte::leer(),
        _ => crate::haeuser::uebersicht(p),
    }
}

/// Die verschiebbaren Bereiche des Workspace; `None`, wenn etwas ohne Bereiche zu sehen ist
/// (Eingabemaske, Import, alle Häuser, noch keine Karte).
pub fn teile(p: &ProjektTab) -> Option<Vec<anordnung::Teil<'_>>> {
    if p.tabellen_import.is_some()
        || p.lesepult.vorschau.is_some()
        || p.karten_import.is_some()
        || p.zaehlungen_offen
        || p.erfassung.is_some()
    {
        return None;
    }
    match p.workspace {
        Workspace::Haeuser => p.haus.as_ref().map(|h| crate::haeuser::haus(p, h)),
        Workspace::Karte => p.plan.as_ref().map(|a| crate::karte::teile(p, a)),
        Workspace::Quellen => Some(crate::quellen::teile(p)),
        Workspace::Pruefen => Some(crate::pruefen::teile(p)),
    }
}

/// Aufgeklapptes Menü als Ebene über der Oberfläche.
pub fn menue_overlay(app: &App, menue: Menue) -> Element<'_, Message> {
    if menue == Menue::Tabs {
        return crate::titel::tabs_menue(app);
    }
    responsive(move |platz| {
        let offen = app.projekt().is_some();
        let bereiche = |auswahl: bool| {
            Workspace::ALLE
                .into_iter()
                .fold(Column::new().spacing(2), |liste, ws| {
                    liste.push(eintrag(
                        ws.name(),
                        Some(ws.beschreibung()),
                        ws.kuerzel(),
                        offen.then_some(Message::WorkspaceWaehlen(ws)),
                        Some(ws.pfad()),
                        auswahl && app.projekt().map(|p| p.workspace) == Some(ws),
                    ))
                })
        };
        let inhalt = match menue {
            Menue::Workspace => bereiche(true),
            Menue::Ansicht => bereiche(false).push(eintrag(
                anordnung::STANDARD.t(),
                Some(tr!(
                    "Stellt die Bereiche dieser Ansicht wieder wie am Anfang",
                    "Puts the areas of this view back where they were at first"
                )),
                "",
                offen.then_some(Message::Anordnung(anordnung::Nachricht::Standard)),
                None,
                false,
            )),
            Menue::Bearbeiten => {
                let zurueck = app.projekt().and_then(|p| p.rueckgaengig_text());
                let vor = app.projekt().and_then(|p| p.wiederholen_text());
                column![
                    eintrag(
                        hilfe::RUECKGAENGIG.1.t(),
                        zurueck,
                        hilfe::RUECKGAENGIG.0.t(),
                        zurueck.map(|_| Message::Rueckgaengig),
                        None,
                        false
                    ),
                    eintrag(
                        hilfe::WIEDERHOLEN.1.t(),
                        vor,
                        hilfe::WIEDERHOLEN.0.t(),
                        vor.map(|_| Message::Wiederholen),
                        None,
                        false
                    ),
                ]
                .spacing(2)
            }
            Menue::Hilfe | Menue::Tabs => column![
                eintrag(
                    tr!("Tastenkürzel", "Keyboard shortcuts"),
                    None,
                    "",
                    Some(Message::TastenkuerzelZeigen),
                    None,
                    false
                ),
                eintrag(
                    tr!("Nach neuer Fassung suchen", "Check for new version"),
                    Some(tr!("Auch ohne Klick sieht Hausgeschichte einmal am Tag nach (abschaltbar unter Einstellungen › Allgemein)", "Hausgeschichte also checks once a day by itself (can be turned off under Settings › General)")),
                    "",
                    Some(Message::Aktualisierung(AktualisierungNachricht::Suchen)),
                    None,
                    false
                ),
                eintrag(
                    tr!("Über Hausgeschichte", "About Hausgeschichte"),
                    Some(tr!(
                        concat!(
                            "Haus- und Ortsforschung, Version ",
                            env!("CARGO_PKG_VERSION")
                        ),
                        concat!(
                            "House and local history, version ",
                            env!("CARGO_PKG_VERSION")
                        )
                    )),
                    "",
                    None,
                    None,
                    false
                ),
            ]
            .spacing(2),
        };
        let (links, oben) = if menue == Menue::Workspace {
            (RAND, HOEHE + 1.0 + 48.0)
        } else {
            (crate::titel::menue_x(app, menue, platz.width), HOEHE)
        };
        container(container(inhalt).style(stil::menue).padding(6).width(300))
            .padding(Padding::ZERO.top(oben).left(links))
            .into()
    })
    .into()
}

/// Was ein Klick auf einen Treffer öffnet.
pub(crate) fn treffer_oeffnen(t: &kern::Treffer) -> Message {
    match t.fundstelle {
        Some(id) => Message::TrefferStelle(id),
        None => Message::TrefferOeffnen(t.haus.clone()),
    }
}

/// Trefferliste der Suche, rechts unter dem Suchfeld.
pub fn treffer_overlay(p: &ProjektTab) -> Element<'_, Message> {
    let mut liste = column![].spacing(2);
    for tr in &p.treffer {
        let (sym, unter) = match tr.art {
            kern::TrefferArt::Haus => (pfad::HAUS, tr!("Haus öffnen", "Open house").to_string()),
            kern::TrefferArt::Person => (pfad::PERSON, trf!("Haus {}", "House {}", tr.haus)),
            kern::TrefferArt::Fundstelle => (pfad::QUELLE, tr.haus.clone()),
        };
        liste = liste.push(
            button(
                row![
                    symbol(sym, 16.0, stil::BLAU),
                    t(tr.text.as_str()).width(Length::Fill),
                    klein(unter)
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(stil::flach)
            .on_press(treffer_oeffnen(tr)),
        );
    }
    container(container(liste).style(stil::menue).padding(6).width(460))
        .padding(Padding::ZERO.top(HOEHE).right(gestalt::titelzeile::RAND))
        .align_right(Length::Fill)
        .into()
}
