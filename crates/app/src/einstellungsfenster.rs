//! Einstellungen-Fenster (Datei › Einstellungen …, macOS Hausgeschichte › Einstellungen …,
//! Strg/Cmd+,), aufgebaut wie im Lesepult. Jede Änderung gilt sofort und wird gespeichert.

use iced::widget::{button, column, pick_list, row, space, text};
use iced::{Alignment, Element, Length, Task};

use crate::aktualisierung::AktualisierungNachricht;
use crate::aktualisierung::einstellungen::SprachWahl;
use crate::aktualisierung::seite_oeffnen;
use crate::app::{App, Dialog, Message};
use crate::{austausch, freigabe, stil, verbinden};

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
    seite(0, inhalt.into())
}

fn seite(gewaehlt: usize, inhalt: Element<'_, Message>) -> Element<'_, Message> {
    gestalt::einstellungen(
        &[
            (tr!("Allgemein", "General"), Message::EinstellungenZeigen),
            (tr!("KI", "AI"), Message::KiEinstellungenZeigen),
        ],
        gewaehlt,
        inhalt,
        Message::DialogSchliessen,
    )
}

/// Einstellungen › KI: verbinden, und was sie außerhalb der Projekte darf.
pub fn ki(app: &App) -> Element<'_, Message> {
    let z = &app.ki_verbinden;
    let knopf = |name, m| {
        button(text(name).size(14))
            .padding([5, 12])
            .style(stil::knopf)
            .on_press(m)
    };
    let zeile = |name, rechts: Element<'static, Message>| {
        row![text(name).size(14), space().width(Length::Fill), rechts].align_y(Alignment::Center)
    };
    let mut l = column![gestalt::einstellungs_titel(
        tr!("KI verbinden", "Connect an AI"),
        tr!(
            "Verbindet ein KI-Programm auf diesem Rechner mit Hausgeschichte. Es kann dann deine zuletzt geöffneten Projekte lesen; was es liest, geht an seinen Anbieter. Eintragen darf es erst, wenn du es im Projekt erlaubst: Prüfen › Von KI.",
            "Connects an AI program on this computer to Hausgeschichte. It can then read your recently opened projects; what it reads goes to its provider. It may enter data only once you allow it in the project: Review › From AI."
        ),
    )]
    .spacing(8);
    for (i, p) in z.programme.iter().enumerate() {
        let name = if p.verbunden {
            tr!("Trennen", "Disconnect")
        } else {
            tr!("Verbinden", "Connect")
        };
        l = l.push(zeile(
            p.name,
            knopf(name, Message::KiVerbinden(i, !p.verbunden)).into(),
        ));
    }
    let anderes = if z.programme.is_empty() {
        tr!("KI-Programm", "AI program")
    } else {
        tr!("Anderes Programm", "Other program")
    };
    l = l.push(zeile(
        anderes,
        gestalt::hinweis(
            knopf(
                tr!("Eintrag kopieren", "Copy entry"),
                Message::KiEintragKopieren,
            ),
            tr!(
                "Zum Einfügen in die MCP-Einstellungen des Programms",
                "To paste into the program's MCP settings"
            ),
        ),
    ));
    if let Some((t, fehler)) = &z.meldung {
        let t = text(t).size(14);
        l = l.push(if *fehler { t.color(stil::ROT) } else { t });
    }
    let inhalt = l
        .push(space().height(8))
        .push(gestalt::einstellungs_schalter(
            tr!("KI darf neue Projekte anlegen", "AI may create new projects"),
            tr!(
                "In einem Projekt, das sie anlegt, darf sie dann auch eintragen.",
                "In a project it creates, it may then also enter data."
            ),
            freigabe::neue_projekte(app.zuletzt_datei.as_deref()),
            Some(Message::KiNeueProjekte),
        ))
        .push(gestalt::einstellungs_zeile(
            tr!("Ordner „Austausch“", "“Austausch” folder"),
            tr!(
                "Tabellen und Pläne, die eine KI einlesen soll, hier hineinlegen. Was sie ausgibt, liegt auch hier. Andere Dateien erreicht sie nicht.",
                "Put tables and maps here that an AI is to import. What it exports is here too. It cannot reach other files."
            ),
            knopf(tr!("Öffnen", "Open"), Message::KiAustauschOeffnen).into(),
        ));
    seite(1, inhalt.into())
}

pub(crate) fn ki_update(app: &mut App, m: Message) -> Task<Message> {
    app.dialog = Some(Dialog::Ki);
    app.ki_verbinden.meldung = None;
    let mut aufgabe = Task::none();
    let r = match m {
        Message::KiVerbinden(i, an) => match app.ki_verbinden.programme.get(i) {
            Some(p) => verbinden::befehl()
                .and_then(|b| verbinden::setzen(p, &b, an))
                .map(|()| {
                    let name = p.name;
                    Some(trf!("{name} jetzt neu starten.", "Now restart {name}."))
                }),
            None => Ok(None),
        },
        Message::KiEintragKopieren => verbinden::befehl().map(|b| {
            aufgabe = iced::clipboard::write(verbinden::zum_kopieren(&b));
            Some(tr!("Kopiert.", "Copied.").to_owned())
        }),
        Message::KiNeueProjekte(an) => {
            freigabe::neue_projekte_setzen(app.zuletzt_datei.as_deref(), an).map(|()| None)
        }
        Message::KiAustauschOeffnen => austausch::ordner(&app.beispiel_ordner)
            .and_then(|o| seite_oeffnen(&o.to_string_lossy()))
            .map(|()| None),
        _ => Ok(None),
    };
    app.ki_verbinden.meldung = match r {
        Ok(t) => t.map(|t| (t, false)),
        Err(e) => Some((e, true)),
    };
    // ohne festen Ort ist auch nichts verbunden
    let b = verbinden::befehl().unwrap_or_default();
    app.ki_verbinden.programme = verbinden::programme(&app.ki_verbinden.orte, &b);
    aufgabe
}
