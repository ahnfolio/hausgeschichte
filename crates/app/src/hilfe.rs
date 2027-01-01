//! Hilfe › Tastenkürzel: die eine Liste aller Tastenkürzel ([`KUERZEL`]). Sie speist den
//! Dialog, die Menüs und die Tooltips.

use iced::Element;
use sprache::Wort;

use crate::app::Message;

/// Strg (Windows, Linux) bzw. Cmd (macOS) und eine Taste.
macro_rules! kuerzel {
    ($de:literal) => {
        kuerzel!($de, $de)
    };
    ($de:literal, $en:literal) => {
        if cfg!(target_os = "macos") {
            Wort::neu(concat!("Cmd+", $de), concat!("Cmd+", $en))
        } else {
            Wort::neu(concat!("Strg+", $de), concat!("Ctrl+", $en))
        }
    };
}

pub const HAEUSER: (Wort, Wort) = (kuerzel!("1"), Wort::neu("Häuser", "Houses"));
pub const KARTE: (Wort, Wort) = (kuerzel!("2"), Wort::neu("Karte", "Map"));
pub const QUELLEN: (Wort, Wort) = (kuerzel!("3"), Wort::neu("Quellen", "Sources"));
pub const PRUEFEN: (Wort, Wort) = (kuerzel!("4"), Wort::neu("Prüfen", "Review"));
pub const NEU: (Wort, Wort) = (kuerzel!("N"), Wort::neu("Neues Projekt …", "New project …"));
pub const OEFFNEN: (Wort, Wort) = (kuerzel!("O"), Wort::neu("Öffnen …", "Open …"));
pub const SCHLIESSEN: (Wort, Wort) = (
    kuerzel!("W"),
    Wort::neu("Projekt schließen", "Close project"),
);
pub const EINSTELLUNGEN: (Wort, Wort) = (kuerzel!(","), Wort::neu("Einstellungen …", "Settings …"));
pub const RUECKGAENGIG: (Wort, Wort) = (kuerzel!("Z"), Wort::neu("Rückgängig", "Undo"));
pub const WIEDERHOLEN: (Wort, Wort) = (
    if cfg!(target_os = "macos") {
        kuerzel!("Umschalt+Z", "Shift+Z")
    } else {
        kuerzel!("Y")
    },
    Wort::neu("Wiederholen", "Redo"),
);
pub const FELD: (Wort, Wort) = (
    Wort::neu("Tab oder Umschalt+Tab", "Tab or Shift+Tab"),
    Wort::neu("Nächstes oder voriges Feld", "Next or previous field"),
);
pub const ESC: (Wort, Wort) = (
    Wort::gleich("Esc"),
    Wort::neu(
        "Menü, Dialog oder Datei-Ansicht schließen",
        "Close menu, dialog or file view",
    ),
);

pub const ECKE: (Wort, Wort) = (
    Wort::neu("Entf", "Delete"),
    Wort::neu(
        "Karte bearbeiten: gewählte Ecke löschen",
        "Edit map: delete the chosen corner",
    ),
);
pub const SCHLUSS: (Wort, Wort) = (
    Wort::neu("Eingabe", "Enter"),
    Wort::neu(
        "Karte bearbeiten: fertig gezeichnet",
        "Edit map: finish drawing",
    ),
);

pub const BREITE: (Wort, Wort) = (
    Wort::neu("Umschalt+Mausrad", "Shift+mouse wheel"),
    Wort::neu(
        "Karte bearbeiten: Breite der Straße beim Zeichnen",
        "Edit map: width of the street while drawing",
    ),
);

/// Alle Tastenkürzel: (Taste, Bedeutung), in der Reihenfolge des Dialogs.
pub const KUERZEL: &[(Wort, Wort)] = &[
    HAEUSER,
    KARTE,
    QUELLEN,
    PRUEFEN,
    NEU,
    OEFFNEN,
    SCHLIESSEN,
    EINSTELLUNGEN,
    RUECKGAENGIG,
    WIEDERHOLEN,
    FELD,
    ESC,
    ECKE,
    SCHLUSS,
    BREITE,
];

/// Dialog „Tastenkürzel“.
pub fn dialog<'a>() -> Element<'a, Message> {
    gestalt::menue::tastenkuerzel(
        KUERZEL.iter().map(|(t, b)| (t.t(), b.t())),
        300.0,
        Message::DialogSchliessen,
    )
}
