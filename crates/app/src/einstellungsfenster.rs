//! Einstellungen-Fenster (Datei › Einstellungen …, macOS Hausgeschichte › Einstellungen …,
//! Strg/Cmd+,), aufgebaut wie im Lesepult. Jede Änderung gilt sofort und wird gespeichert.

use iced::Element;
use iced::widget::{column, pick_list, space, text};

use crate::aktualisierung::AktualisierungNachricht;
use crate::aktualisierung::einstellungen::SprachWahl;
use crate::app::{App, Message};
use crate::stil;

/// Eine Sprache zur Wahl. Die Namen der Sprachen stehen immer in der eigenen Sprache da,
/// damit man auch aus einer fremden zurückfindet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SprachZeile(SprachWahl);

const SPRACHEN: [SprachZeile; 3] = [
    SprachZeile(SprachWahl::System),
    SprachZeile(SprachWahl::Deutsch),
    SprachZeile(SprachWahl::Englisch),
];

impl std::fmt::Display for SprachZeile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            SprachWahl::System => tr!("Wie das System", "Same as system"),
            SprachWahl::Deutsch => "Deutsch",
            SprachWahl::Englisch => "English",
        })
    }
}

pub fn dialog(app: &App) -> Element<'_, Message> {
    let sprache = pick_list(
        SPRACHEN,
        Some(SprachZeile(app.aktualisierung.einstellungen.sprache)),
        |s| Message::SpracheGewaehlt(s.0),
    )
    .text_size(14)
    .padding([4, 8])
    .style(stil::auswahl);
    let kaputt = app.aktualisierung.kaputt.as_ref().map(|_| {
        text(tr!(
            "Die Einstellungsdatei ist nicht lesbar – Änderungen gelten nur bis zum Beenden.",
            "The settings file cannot be read – changes only apply until you quit."
        ))
        .size(13)
        .color(stil::ROT)
    });
    let inhalt = column![
        kaputt,
        gestalt::einstellungs_zeile(
            "Sprache / Language",
            tr!(
                "Sprache der Oberfläche. Quellen, Namen und andere Inhalte bleiben, wie sie sind.",
                "Language of the interface. Sources, names and other content stay as they are."
            ),
            sprache.into(),
        ),
        space().height(8),
        gestalt::einstellungs_schalter(
            tr!("Nach neuen Fassungen suchen", "Check for new versions"),
            tr!(
                "Beim Start, höchstens einmal am Tag. Hausgeschichte fragt dafür bei GitHub nach und schickt nichts über dich oder deine Projekte mit. Eingebaut wird eine neue Fassung nur auf Klick.",
                "At startup, at most once a day. Hausgeschichte asks GitHub for this and sends nothing about you or your projects. A new version is only installed when you click."
            ),
            app.aktualisierung.sucht_beim_start(),
            Some(|_| Message::Aktualisierung(AktualisierungNachricht::BeimStartUmschalten)),
        ),
    ]
    .spacing(8);
    gestalt::einstellungen(
        &[(tr!("Allgemein", "General"), Message::EinstellungenZeigen)],
        0,
        inhalt.into(),
        Message::DialogSchliessen,
    )
}
