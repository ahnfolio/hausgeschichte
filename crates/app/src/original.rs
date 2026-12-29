//! Zugriff auf das Original aus den Prüfansichten („Ähnliche Namen“, „Personen“): je Nennung
//! den Originaltext der Fundstelle einblenden, die Fundstelle in der Maske öffnen oder die
//! Quelle mit der Fundstelle zeigen.

use iced::widget::{button, column, row, text};
use iced::{Alignment, Element, Task};

use crate::app::{App, Message, Workspace};
use crate::stil;
use crate::ui::{pfad, symbol};

/// Kennung der Fundstellen-Tabelle im Workspace Quellen (zum Hinscrollen).
pub const FUNDSTELLEN_ID: &str = "quellen-fundstellen";

/// Verarbeitet „Original“ und „Quelle öffnen“.
pub fn update(app: &mut App, m: Message) -> Task<Message> {
    let Some(p) = app.projekt_mut() else {
        return Task::none();
    };
    match m {
        Message::OriginalUmschalten(id) => {
            if p.originale.remove(&id).is_none() {
                match p.projekt.fundstelle(id) {
                    Ok(Some(f)) => {
                        p.originale.insert(id, f);
                    }
                    Ok(None) => app.melden(
                        tr!(
                            "Diese Fundstelle gibt es nicht mehr.",
                            "This source entry no longer exists."
                        ),
                        true,
                    ),
                    Err(e) => app.melden(e.to_string(), true),
                }
            }
            Task::none()
        }
        Message::QuelleOeffnen { quelle, fundstelle } => {
            p.workspace = Workspace::Quellen;
            p.erfassung = None;
            p.zaehlungen_offen = false;
            p.quelle_entwurf = None;
            p.quelle_gewaehlt = Some(quelle);
            p.fundstellen_nur_pruefen = false;
            p.fundstelle_markiert = Some(fundstelle);
            if let Err(e) = p.neu_laden() {
                app.melden(e.to_string(), true);
                return Task::none();
            }
            let Some(p) = app.projekt() else {
                return Task::none();
            };
            let n = p.fundstellen.len();
            let i = p.fundstellen.iter().position(|f| f.id == fundstelle);
            match i {
                Some(i) if n > 1 => iced::widget::operation::snap_to(
                    FUNDSTELLEN_ID,
                    iced::widget::operation::RelativeOffset {
                        x: 0.0,
                        y: i as f32 / (n - 1) as f32,
                    },
                ),
                _ => Task::none(),
            }
        }
        _ => Task::none(),
    }
}

/// Knöpfe einer Nennung: Original einblenden, Fundstelle öffnen, Quelle öffnen; darunter
/// der Originaltext, wenn er eingeblendet ist (Zeilen mit dem Namen markiert).
pub fn werkzeuge<'a>(
    p: &'a crate::app::ProjektTab,
    fundstelle: i64,
    quelle: i64,
    name_original: Option<&str>,
) -> Element<'a, Message> {
    let offen = p.originale.get(&fundstelle);
    let knopf = |inhalt: Element<'a, Message>, m: Message, aktiv: bool| {
        button(inhalt)
            .padding([2, 8])
            .style(stil::filter(aktiv))
            .on_press(m)
    };
    let zeile = row![
        knopf(
            text(if offen.is_some() {
                tr!("Original ausblenden", "Hide original")
            } else {
                tr!("Original", "Original")
            })
            .size(12)
            .font(stil::SANS)
            .into(),
            Message::OriginalUmschalten(fundstelle),
            offen.is_some()
        ),
        knopf(
            row![
                symbol(pfad::STIFT, 12.0, stil::TINTE),
                text(tr!("Fundstelle öffnen", "Open source entry"))
                    .size(12)
                    .font(stil::SANS)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            Message::FundstelleBerichtigen(fundstelle),
            false
        ),
        knopf(
            row![
                symbol(pfad::QUELLE, 12.0, stil::TINTE),
                text(tr!("Quelle öffnen", "Open source"))
                    .size(12)
                    .font(stil::SANS)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
            Message::QuelleOeffnen { quelle, fundstelle },
            false
        ),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(4);
    match offen {
        Some(f) => {
            let hell = crate::haeuser::zeilen_mit(&f.original, name_original);
            column![zeile, crate::haeuser::originaltext(f, &hell)]
                .spacing(6)
                .into()
        }
        None => zeile.into(),
    }
}
