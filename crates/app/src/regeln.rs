//! Prüfen › Regeln: die Zuordnungsregeln des Projekts (Muster → Bedeutung) einsehen,
//! ändern und auf die ganze Projektdatei anwenden. Jede Änderung ist ein Schritt im Verlauf.

use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use kern::Bedeutung;

use crate::app::{App, Message, ProjektTab};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// Die Regel, die gerade angelegt oder geändert wird.
#[derive(Debug, Clone, PartialEq)]
pub struct RegelEntwurf {
    /// Bestehende Regel, sonst eine neue.
    pub id: Option<i64>,
    pub muster: String,
    pub bedeutung: Bedeutung,
}

impl Default for RegelEntwurf {
    fn default() -> Self {
        RegelEntwurf {
            id: None,
            muster: String::new(),
            bedeutung: Bedeutung::Bemerkung,
        }
    }
}

/// Eine Bedeutung in der Auswahlliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wahl(Bedeutung);

impl std::fmt::Display for Wahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name())
    }
}

/// Verarbeitet die Nachrichten der Regelliste.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut meldung: Option<(String, bool)> = None;
    match m {
        Message::RegelMuster(w) => {
            p.regel_entwurf.muster = w;
            return;
        }
        Message::RegelBedeutung(b) => {
            p.regel_entwurf.bedeutung = b;
            return;
        }
        Message::RegelBearbeiten(id) => {
            if let Some(r) = p.regeln.iter().find(|r| r.id == id) {
                p.regel_entwurf = RegelEntwurf {
                    id: Some(id),
                    muster: r.muster.clone(),
                    bedeutung: r.bedeutung,
                };
            }
            return;
        }
        Message::RegelAbbrechen => {
            p.regel_entwurf = RegelEntwurf::default();
            return;
        }
        Message::RegelSpeichern => {
            let e = p.regel_entwurf.clone();
            let was = if e.id.is_some() {
                "Regel ändern"
            } else {
                "Regel anlegen"
            };
            match p.aendern(was, |pr| pr.regel_speichern(e.id, &e.muster, e.bedeutung)) {
                Ok(_) => p.regel_entwurf = RegelEntwurf::default(),
                Err(f) => meldung = Some((f, true)),
            }
        }
        Message::RegelLoeschen(id) => {
            if let Err(f) = p.aendern("Regel löschen", |pr| pr.regel_loeschen(id)) {
                meldung = Some((f, true));
            }
        }
        Message::RegelnAnwenden => {
            meldung = Some(
                match p.aendern("Regeln anwenden", |pr| pr.regeln_anwenden()) {
                    Ok(b) => (
                        format!(
                            "Regeln angewandt: {} Nennungen mit Folge (gemeinsam, Nachfolger), {} Zeilen nach Regel erledigt, {} neue Prüfgründe „Genitiv-s?“. Strg+Z nimmt es zurück.",
                            b.folgen, b.zeilen_erledigt, b.genitiv
                        ),
                        false,
                    ),
                    Err(f) => (f, true),
                },
            );
        }
        _ => return,
    }
    if let Err(e) = p.neu_laden() {
        meldung = Some((e.to_string(), true));
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
}

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        container(
            column![
                halbfett("Zuordnungsregeln", 14),
                klein("Was Verbindungswörter und Zeilen der Quellen bedeuten. Sie wirken beim Import, bei „Zeile nicht zugeordnet“ (Nach Art) und in der Besitzerfolge."),
            ]
            .spacing(4)
        )
        .padding(12),
    ])
    .width(300)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

fn formular(e: &RegelEntwurf) -> Element<'_, Message> {
    let wahl: Vec<Wahl> = Bedeutung::ALLE.into_iter().map(Wahl).collect();
    let mut knoepfe = row![
        button(t(if e.id.is_some() {
            "Regel speichern"
        } else {
            "Regel hinzufügen"
        }))
        .padding([6, 14])
        .style(stil::knopf_primaer)
        .on_press(Message::RegelSpeichern)
    ]
    .spacing(8);
    if e.id.is_some() {
        knoepfe = knoepfe.push(
            button(t("Abbrechen"))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::RegelAbbrechen),
        );
    }
    column![
        halbfett(
            if e.id.is_some() {
                "Regel ändern"
            } else {
                "Neue Regel"
            },
            15
        ),
        row![
            column![
                klein("Muster (ganze Zeile; JJJJ = Jahr, … = beliebiger Text)"),
                text_input("etwa „Wittib“ oder „abg. JJJJ“", &e.muster)
                    .on_input(Message::RegelMuster)
                    .on_submit(Message::RegelSpeichern)
                    .font(stil::MONO)
                    .size(14)
                    .padding([6, 10])
                    .style(stil::feld),
            ]
            .spacing(3)
            .width(Length::FillPortion(3)),
            column![
                klein("Bedeutung"),
                pick_list(wahl, Some(Wahl(e.bedeutung)), |w: Wahl| {
                    Message::RegelBedeutung(w.0)
                })
                .font(stil::SANS)
                .text_size(14)
                .padding([6, 10])
                .style(stil::auswahl)
                .width(Length::Fill),
            ]
            .spacing(3)
            .width(Length::FillPortion(3)),
        ]
        .spacing(12),
        knoepfe,
    ]
    .spacing(10)
    .into()
}

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let mut zeilen = column![
        row![
            container(klein("Muster")).width(Length::FillPortion(3)),
            container(klein("Bedeutung")).width(Length::FillPortion(4)),
            Space::new().width(170),
        ]
        .spacing(12)
        .padding([8, 14])
    ];
    for r in &p.regeln {
        let aktiv = p.regel_entwurf.id == Some(r.id);
        zeilen = zeilen.push(ui::linie()).push(
            container(
                row![
                    container(ui::mono(r.muster.as_str())).width(Length::FillPortion(3)),
                    row![
                        text("→").size(14).style(stil::gedaempft),
                        text(r.bedeutung.name()).size(14).font(stil::SANS)
                    ]
                    .spacing(8)
                    .width(Length::FillPortion(4)),
                    button(text("Ändern").size(13).font(stil::SANS))
                        .padding([4, 10])
                        .style(stil::knopf)
                        .on_press(Message::RegelBearbeiten(r.id)),
                    button(text("Löschen").size(13).font(stil::SANS))
                        .padding([4, 10])
                        .style(stil::knopf)
                        .on_press(Message::RegelLoeschen(r.id)),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([6, 14])
            .style(move |th| {
                if aktiv {
                    stil::markiert(th)
                } else {
                    iced::widget::container::Style::default()
                }
            }),
        );
    }
    let tabelle = container(zeilen).width(Length::Fill).style(stil::karte);
    let anwenden = container(
        row![
            column![
                halbfett("Auf die ganze Projektdatei anwenden", 15),
                text("Setzt gemeinsame Besitzer und Nachfolger aus dem Originaltext, erledigt nicht zugeordnete Zeilen, auf die eine Regel passt, und legt „Genitiv-s?“ vor. Zusammenführungen, geprüfte Fundstellen und Zuordnungen bleiben.")
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
            ]
            .spacing(4)
            .width(Length::Fill),
            button(t("Regeln anwenden"))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(Message::RegelnAnwenden),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .padding([14, 16])
    .width(Length::Fill)
    .style(stil::karte);
    let mitte = scrollable(
        column![
            column![
                klein(format!("{} Regeln", p.regeln.len())),
                halbfett("Zuordnungsregeln", 22),
                text("Ein Muster steht für eine ganze Zeile der Quelle; Groß- und Kleinschreibung zählen nicht. Verbindungswörter (Nachfolger, gemeinsame Besitzer) gelten auch am Anfang („nun Adam Reusner“) oder Ende („Joseph Hepp und“) einer Namenszeile.")
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
            ]
            .spacing(4),
            container(formular(&p.regel_entwurf))
                .padding([14, 16])
                .width(Length::Fill)
                .style(stil::karte),
            tabelle,
            anwenden,
        ]
        .spacing(16)
        .padding([20, 24])
        .max_width(900),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    row![liste(p), ui::trenner(10000.0), mitte].into()
}
