//! Datei-Ansicht: Start, Neu, Öffnen, zuletzt geöffnet, Import und Export.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

use crate::app::{App, Message};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

fn leisten_knopf<'a>(
    name: &'a str,
    kuerzel: &'a str,
    nachricht: Option<Message>,
    aktiv: bool,
) -> Element<'a, Message> {
    button(
        row![
            t(name).width(Length::Fill),
            text(kuerzel)
                .size(11)
                .font(stil::MONO)
                .style(stil::gedaempft)
        ]
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .width(Length::Fill)
    .style(if aktiv {
        stil::flach_aktiv
    } else {
        stil::flach
    })
    .on_press_maybe(nachricht)
    .into()
}

fn kachel<'a>(
    p: &'static str,
    titel: &'a str,
    text_: &'a str,
    nachricht: Option<Message>,
    hervor: bool,
) -> Element<'a, Message> {
    let symbolflaeche = container(symbol(
        p,
        22.0,
        if hervor { stil::FLAECHE } else { stil::BLAU },
    ))
    .padding(11)
    .style(move |_| iced::widget::container::Style {
        background: Some((if hervor { stil::BLAU } else { stil::LEISTE }).into()),
        border: stil::rand(stil::LINIE, 0.0, 10.0),
        ..Default::default()
    });
    button(
        column![
            symbolflaeche,
            halbfett(titel, 17),
            text(text_).size(13).font(stil::SANS).style(stil::text2)
        ]
        .spacing(6),
    )
    .padding(18)
    .width(Length::FillPortion(1))
    .style(stil::kachel(hervor))
    .on_press_maybe(nachricht)
    .into()
}

pub fn datei_ansicht(app: &App) -> Element<'_, Message> {
    // über einem Projekt-Tab gilt alles für dieses Projekt
    let projekt = app.projekt();
    let projekt_offen = projekt.is_some();
    let projekt_leer = projekt.is_some_and(|p| p.haeuser.is_empty() && p.quellen.is_empty());
    let mut leiste = column![].spacing(2).padding([16, 10]);
    if let Some(name) = projekt.map(|p| p.name.as_str()) {
        leiste = leiste
            .push(
                button(
                    row![
                        symbol(pfad::ZURUECK, 16.0, stil::TINTE),
                        t(format!("Zurück zu {name}")).width(Length::Fill),
                        text("Esc").size(11).font(stil::MONO).style(stil::gedaempft)
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([9, 14])
                .width(Length::Fill)
                .style(stil::flach)
                .on_press(Message::ZurueckZumProjekt),
            )
            .push(ui::linie());
    }
    leiste = leiste
        .push(leisten_knopf(
            if projekt_offen { "Projekt" } else { "Start" },
            "",
            None,
            true,
        ))
        .push(leisten_knopf(
            "Neues Projekt",
            "Strg+N",
            Some(Message::NeuesProjekt),
            false,
        ))
        .push(leisten_knopf(
            "Öffnen …",
            "Strg+O",
            Some(Message::Oeffnen),
            false,
        ))
        .push(container(ui::linie()).padding([8, 6]))
        .push(leisten_knopf(
            "Tabelle importieren …",
            "",
            // ohne offenes Projekt wird erst eins angelegt
            Some(if projekt_offen {
                Message::TabelleImportieren
            } else {
                Message::NeuAusTabelle
            }),
            false,
        ))
        .push(leisten_knopf(
            "Aus Lesepult einlesen …",
            "",
            projekt_offen.then_some(Message::Lesepult(crate::lesepult::Nachricht::Waehlen)),
            false,
        ))
        .push(leisten_knopf(
            "Karte importieren …",
            "",
            projekt_offen.then_some(Message::KarteImportieren),
            false,
        ))
        .push(leisten_knopf(
            "Für die Website exportieren …",
            "",
            projekt_offen.then_some(Message::Exportieren),
            false,
        ));
    let leiste = container(leiste)
        .width(240)
        .height(Length::Fill)
        .style(stil::grund_hell);

    let neu = row![
        kachel(
            pfad::PLUS,
            "Neues Projekt",
            "Ein leerer Ort. Häuser, Quellen und eine Karte kommen danach dazu.",
            Some(Message::NeuesProjekt),
            true
        ),
        kachel(
            pfad::TABELLE,
            "Aus einer Tabelle",
            "Eine Abschrift oder Liste (.ods, .xlsx, .csv) wird die erste Quelle. Die Zellinger Brandkataster erkennt die App selbst.",
            Some(Message::NeuAusTabelle),
            false
        ),
    ]
    .spacing(16)
    .width(Length::Fill);
    let neu = container(neu).max_width(980);

    let mut zuletzt = column![].spacing(8).max_width(980);
    zuletzt = zuletzt.push(
        row![
            halbfett("Zuletzt geöffnet", 18).width(Length::Fill),
            button(
                text("Andere Projektdatei öffnen …")
                    .size(13)
                    .font(stil::SANS)
            )
            .style(stil::flach)
            .on_press(Message::Oeffnen)
        ]
        .align_y(Alignment::Center),
    );
    if app.zuletzt.is_empty() {
        zuletzt = zuletzt.push(klein(
            "Noch keine Projekte geöffnet. Lege ein neues an oder öffne eine Projektdatei.",
        ));
    }
    for pfad_ in &app.zuletzt {
        let name = pfad_
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        zuletzt = zuletzt.push(
            button(column![halbfett(name, 16), klein(pfad_.display().to_string())].spacing(2))
                .padding([12, 14])
                .width(Length::Fill)
                .style(stil::karten_knopf(false))
                .on_press(Message::ZuletztOeffnen(pfad_.clone())),
        );
    }

    let mut spalte = column![].spacing(14).padding([36, 48]);
    if let Some(p) = projekt {
        spalte = spalte
            .push(projekt_info(p, projekt_leer))
            .push(Space::new().height(18));
    }
    let inhalt = scrollable(
        spalte
            .push(halbfett("Neu", 26))
            .push(neu)
            .push(Space::new().height(18))
            .push(zuletzt),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    row![leiste, ui::trenner(10000.0), inhalt].into()
}

/// Kopf der Datei-Ansicht über einem Projekt: Name, Speicherort, Umfang.
fn projekt_info(p: &crate::app::ProjektTab, leer: bool) -> Element<'_, Message> {
    let zahl = |n: usize, wort: &'static str| -> Element<'_, Message> {
        column![halbfett(n.to_string(), 22), klein(wort)]
            .spacing(2)
            .into()
    };
    let mut kopf = column![
        halbfett(p.name.as_str(), 26),
        klein(p.pfad.display().to_string()),
    ]
    .spacing(4)
    .max_width(980);
    if leer {
        kopf = kopf.push(Space::new().height(8)).push(t(
            "Das Projekt ist noch leer. Links unter „Tabelle importieren …“ kommt die erste Quelle hinein, oder von Hand über Häuser › Neue Fundstelle.",
        ));
    } else {
        kopf = kopf.push(Space::new().height(8)).push(
            row![
                zahl(p.haeuser.len(), "Häuser"),
                zahl(p.quellen.len(), "Quellen"),
                zahl(p.pruefen as usize, "zu prüfen"),
            ]
            .spacing(36),
        );
    }
    kopf.into()
}
