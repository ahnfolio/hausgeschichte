//! Anwendungsleiste, Werkzeugleiste, Menüs und Verteilung auf die Workspaces.

use iced::widget::{Space, button, column, container, row, svg, text, text_input};
use iced::{Alignment, Element, Length, Padding};

use crate::aktualisierung::AktualisierungNachricht;
use crate::app::{App, Menue, Message, ProjektTab, Tab, Workspace};
use crate::stil;
use crate::ui::{self, klein, pfad, symbol, t};

/// Oberste Leiste: Logo, Menüs, Rückgängig/Wiederholen, Tabs.
pub fn anwendungsleiste(app: &App) -> Element<'_, Message> {
    let menue_knopf = |name: &'static str, nachricht: Message, aktiv: bool| {
        button(t(name))
            .padding([4, 10])
            .style(if aktiv {
                stil::flach_aktiv
            } else {
                stil::flach
            })
            .on_press(nachricht)
    };
    let datei_aktiv = app.datei_ansicht_sichtbar();
    let mut menues = row![menue_knopf("Datei", Message::DateiAnsicht, datei_aktiv)].spacing(2);
    // unter macOS stehen die übrigen Menüs in der Systemleiste
    if !crate::menueleiste::aktiv() {
        menues = menues.push(
            row![
                menue_knopf(
                    "Bearbeiten",
                    Message::MenueUmschalten(Menue::Bearbeiten),
                    app.menue == Some(Menue::Bearbeiten)
                ),
                menue_knopf(
                    "Ansicht",
                    Message::MenueUmschalten(Menue::Ansicht),
                    app.menue == Some(Menue::Ansicht)
                ),
                menue_knopf(
                    "Hilfe",
                    Message::MenueUmschalten(Menue::Hilfe),
                    app.menue == Some(Menue::Hilfe)
                ),
            ]
            .spacing(2),
        );
    }
    let verlauf_knopf = |p: &'static str, nachricht: Option<Message>| {
        let farbe = if nachricht.is_some() {
            stil::TINTE
        } else {
            stil::RAND
        };
        button(symbol(p, 16.0, farbe))
            .padding([5, 7])
            .style(stil::flach)
            .on_press_maybe(nachricht)
    };
    let projekt = app.projekt();
    let zurueck = projekt
        .and_then(|p| p.rueckgaengig_text())
        .map(|_| Message::Rueckgaengig);
    let vor = projekt
        .and_then(|p| p.wiederholen_text())
        .map(|_| Message::Wiederholen);

    let mut tabs = row![].spacing(2).align_y(Alignment::End);
    for (i, tab) in app.tabs.iter().enumerate() {
        let aktiv = i == app.aktiv;
        let inhalt: Element<'_, Message> = match tab {
            Tab::Start => t("Start").into(),
            Tab::Projekt(p) => row![
                text(p.name.as_str()).size(13).font(if aktiv {
                    stil::SANS_HALBFETT
                } else {
                    stil::SANS
                }),
                button(symbol(pfad::KREUZ, 12.0, stil::GEDAEMPFT))
                    .padding(2)
                    .style(stil::flach)
                    .on_press(Message::TabSchliessen(i)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        };
        tabs = tabs.push(
            button(inhalt)
                .padding([7, 12])
                .style(stil::tab(aktiv))
                .on_press(Message::TabWaehlen(i)),
        );
    }

    let leiste = row![
        svg(svg::Handle::from_memory(stil::LOGO))
            .width(20)
            .height(20),
        Space::new().width(6),
        menues,
        ui::trenner(20.0),
        verlauf_knopf(pfad::RUECKGAENGIG, zurueck),
        verlauf_knopf(pfad::WIEDERHOLEN, vor),
        Space::new().width(10),
        // Viele Projekte schieben den Knopf „Neue Fassung“ nicht aus dem Fenster.
        container(tabs).width(Length::Fill).clip(true),
    ]
    .push(crate::aktualisierung::leistenknopf(app))
    .spacing(4)
    .align_y(Alignment::Center)
    .padding(Padding {
        top: 6.0,
        right: 10.0,
        bottom: 0.0,
        left: 10.0,
    })
    .height(42);
    column![
        container(leiste).style(stil::leiste).width(Length::Fill),
        ui::linie()
    ]
    .into()
}

/// Werkzeugleiste eines Projekts: Workspace-Umschalter, Werkzeuge, Suche, Prüfzähler.
pub fn werkzeugleiste(p: &ProjektTab) -> Element<'_, Message> {
    let ws = p.workspace;
    let umschalter = button(
        row![
            symbol(
                ws.pfad(),
                18.0,
                if ws == Workspace::Pruefen {
                    stil::BERNSTEIN_PUNKT
                } else {
                    stil::BLAU
                }
            ),
            ui::halbfett(ws.name(), 14),
            symbol(pfad::UNTEN, 14.0, stil::TINTE),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([7, 12])
    .style(stil::knopf)
    .on_press(Message::MenueUmschalten(Menue::Workspace));

    let suche = container(
        row![
            symbol(pfad::LUPE, 16.0, stil::GEDAEMPFT),
            text_input("Haus, Person oder Fundstelle suchen", &p.suche)
                .on_input(Message::Suche)
                .on_submit(Message::SucheAbschicken)
                .font(stil::SANS)
                .size(14)
                .padding([7, 4])
                .style(stil::suchfeld),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .max_width(460);

    let pruefen = button(
        row![
            symbol(pfad::PRUEFEN, 14.0, stil::BERNSTEIN),
            text(format!("{} zu prüfen", p.pruefen))
                .size(13)
                .font(stil::SANS_HALBFETT)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(stil::pruef_knopf)
    .on_press(Message::WorkspaceWaehlen(Workspace::Pruefen));

    let leiste = row![
        umschalter,
        ui::trenner(32.0),
        werkzeuge(p),
        Space::new().width(Length::Fill),
        suche,
        Space::new().width(Length::Fill),
        pruefen,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([6, 12]);
    column![
        container(leiste).style(stil::weiss).width(Length::Fill),
        ui::linie()
    ]
    .into()
}

pub(crate) fn werkzeug<'a>(
    p: &'static str,
    name: &'static str,
    nachricht: Option<Message>,
) -> Element<'a, Message> {
    button(
        column![
            symbol(p, 20.0, stil::TINTE),
            text(name).size(12).font(stil::SANS)
        ]
        .spacing(2)
        .align_x(Alignment::Center),
    )
    .padding([4, 8])
    .style(stil::flach)
    .on_press_maybe(nachricht)
    .into()
}

fn werkzeuge(p: &ProjektTab) -> Element<'_, Message> {
    match p.workspace {
        Workspace::Haeuser => {
            let mut r = row![
                werkzeug(pfad::RASTER, "Alle Häuser", Some(Message::AlleHaeuser)),
                werkzeug(pfad::PLUS, "Neue Fundstelle", Some(Message::FundstelleNeu)),
            ]
            .align_y(Alignment::Center)
            .spacing(4);
            if let Some(a) = crate::zaehlungen::auswahl(p) {
                r = r.push(ui::trenner(32.0)).push(a);
            }
            r.into()
        }
        Workspace::Quellen => row![
            werkzeug(pfad::QUELLE, "Neue Quelle", Some(Message::QuelleNeu)),
            werkzeug(
                pfad::TABELLE,
                "Tabelle importieren",
                Some(Message::TabelleImportieren)
            ),
            werkzeug(pfad::RASTER, "Zählungen", Some(Message::ZaehlungenZeigen)),
            werkzeug(
                pfad::STIFT,
                "Angaben bearbeiten",
                p.quelle_gewaehlt.map(|_| Message::QuelleBearbeiten)
            ),
            werkzeug(pfad::PLUS, "Neue Fundstelle", Some(Message::FundstelleNeu)),
        ]
        .into(),
        Workspace::Pruefen => {
            // die Knöpfe gelten der Fundstelle der Prüfliste, nur dort sichtbar
            if p.pruef_art != crate::app::PruefArt::Fundstellen {
                return Space::new().into();
            }
            let da = p.pruef_aktuell.is_some();
            row![
                werkzeug(pfad::HAKEN, "Geprüft", da.then_some(Message::AlsGeprueft)),
                werkzeug(
                    pfad::PFEIL,
                    "Überspringen",
                    da.then_some(Message::PruefenWeiter)
                ),
            ]
            .into()
        }
        Workspace::Karte => crate::karte::werkzeuge(p),
    }
}

/// Meldungsleiste unter der Werkzeugleiste.
pub fn meldung(m: &crate::app::Meldung) -> Element<'_, Message> {
    container(
        row![
            t(m.text.as_str()).width(Length::Fill),
            m.download_seite.then(|| {
                button(t("Zur Download-Seite"))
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
pub fn workspace(p: &ProjektTab) -> Element<'_, Message> {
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
        Workspace::Haeuser => match &p.haus {
            Some(h) => crate::haeuser::haus(p, h),
            None => crate::haeuser::uebersicht(p),
        },
        Workspace::Karte => crate::karte::ansicht(p),
        Workspace::Quellen => crate::quellen::ansicht(p),
        Workspace::Pruefen => crate::pruefen::ansicht(p),
    }
}

/// Aufgeklapptes Menü als Ebene über der Oberfläche.
pub fn menue_overlay<'a>(app: &'a App, menue: Menue) -> Element<'a, Message> {
    let eintrag = |titel: &'static str,
                   beschreibung: &'a str,
                   kuerzel: &'static str,
                   nachricht: Option<Message>,
                   p: Option<&'static str>,
                   aktiv: bool| {
        let mut zeile = row![].spacing(10).align_y(Alignment::Center);
        if let Some(p) = p {
            zeile = zeile.push(symbol(p, 20.0, stil::BLAU));
        }
        zeile = zeile
            .push(column![ui::halbfett(titel, 14), klein(beschreibung)].width(Length::Fill))
            .push(
                text(kuerzel)
                    .size(11)
                    .font(stil::MONO)
                    .style(stil::gedaempft),
            );
        button(zeile)
            .padding([8, 12])
            .width(Length::Fill)
            .style(if aktiv {
                stil::flach_aktiv
            } else {
                stil::flach
            })
            .on_press_maybe(nachricht)
    };
    let (links, inhalt): (f32, Element<'_, Message>) = match menue {
        Menue::Workspace => {
            let aktiv = app.projekt().map(|p| p.workspace);
            let mut liste = column![].spacing(2);
            for (i, ws) in Workspace::ALLE.into_iter().enumerate() {
                let kuerzel = ["Strg+1", "Strg+2", "Strg+3", "Strg+4"][i];
                liste = liste.push(eintrag(
                    ws.name(),
                    ws.beschreibung(),
                    kuerzel,
                    Some(Message::WorkspaceWaehlen(ws)),
                    Some(ws.pfad()),
                    aktiv == Some(ws),
                ));
            }
            (12.0, liste.into())
        }
        Menue::Bearbeiten => (70.0, {
            let zurueck = app.projekt().and_then(|p| p.rueckgaengig_text());
            let vor = app.projekt().and_then(|p| p.wiederholen_text());
            column![
                eintrag(
                    "Rückgängig",
                    zurueck.unwrap_or("Nichts rückgängig zu machen"),
                    "Strg+Z",
                    zurueck.map(|_| Message::Rueckgaengig),
                    None,
                    false
                ),
                eintrag(
                    "Wiederholen",
                    vor.unwrap_or("Nichts zu wiederholen"),
                    "Strg+Y",
                    vor.map(|_| Message::Wiederholen),
                    None,
                    false
                ),
            ]
            .into()
        }),
        Menue::Ansicht => {
            let mut liste = column![].spacing(2);
            for (i, ws) in Workspace::ALLE.into_iter().enumerate() {
                let kuerzel = ["Strg+1", "Strg+2", "Strg+3", "Strg+4"][i];
                let n = app.projekt().map(|_| Message::WorkspaceWaehlen(ws));
                liste = liste.push(eintrag(
                    ws.name(),
                    ws.beschreibung(),
                    kuerzel,
                    n,
                    Some(ws.pfad()),
                    false,
                ));
            }
            (150.0, liste.into())
        }
        Menue::Hilfe => (
            214.0,
            column![
                eintrag(
                    "Nach neuer Fassung suchen",
                    "Fragt bei GitHub nach",
                    "",
                    Some(Message::Aktualisierung(AktualisierungNachricht::Suchen)),
                    None,
                    false
                ),
                eintrag(
                    if app.aktualisierung.sucht_beim_start() {
                        "Beim Start nachsehen: an"
                    } else {
                        "Beim Start nachsehen: aus"
                    },
                    "Höchstens einmal am Tag. Klick schaltet um.",
                    "",
                    Some(Message::Aktualisierung(
                        AktualisierungNachricht::BeimStartUmschalten
                    )),
                    None,
                    false
                ),
                eintrag(
                    "Über Hausgeschichte",
                    concat!(
                        "Haus- und Ortsforschung, Version ",
                        env!("CARGO_PKG_VERSION")
                    ),
                    "",
                    None,
                    None,
                    false
                ),
            ]
            .into(),
        ),
    };
    let oben = if menue == Menue::Workspace {
        92.0
    } else {
        44.0
    };
    container(container(inhalt).style(stil::menue).padding(6).width(310))
        .padding(Padding {
            top: oben,
            left: links,
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

/// Trefferliste der Suche, mittig unter der Werkzeugleiste.
pub fn treffer_overlay(p: &ProjektTab) -> Element<'_, Message> {
    let mut liste = column![].spacing(2);
    for tr in &p.treffer {
        let (sym, unter) = match tr.art {
            kern::TrefferArt::Haus => (pfad::HAUS, "Haus öffnen".to_string()),
            kern::TrefferArt::Person => (pfad::PERSON, format!("Haus {}", tr.haus)),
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
            .on_press(Message::TrefferOeffnen(tr.haus.clone())),
        );
    }
    container(container(liste).style(stil::menue).padding(6).width(460))
        .padding(Padding {
            top: 92.0,
            ..Padding::ZERO
        })
        .center_x(Length::Fill)
        .into()
}
