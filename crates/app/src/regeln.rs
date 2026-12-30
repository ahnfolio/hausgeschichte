//! Prüfen › Regeln: die Zuordnungsregeln des Projekts (Muster → Bedeutung) einsehen,
//! ändern und auf die ganze Projektdatei anwenden. Jede Änderung ist ein Schritt im Verlauf.

use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use kern::Bedeutung;

use crate::anordnung::Teil;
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
                tr!("Regel ändern", "Change rule")
            } else {
                tr!("Regel anlegen", "Create rule")
            };
            match p.aendern(was, |pr| pr.regel_speichern(e.id, &e.muster, e.bedeutung)) {
                Ok(_) => p.regel_entwurf = RegelEntwurf::default(),
                Err(f) => meldung = Some((f, true)),
            }
        }
        Message::RegelLoeschen(id) => {
            if let Err(f) = p.aendern(tr!("Regel löschen", "Delete rule"), |pr| {
                pr.regel_loeschen(id)
            }) {
                meldung = Some((f, true));
            }
        }
        Message::RegelnAnwenden => {
            meldung = Some(
                match p.aendern(tr!("Regeln anwenden", "Apply rules"), |pr| {
                    pr.regeln_anwenden()
                }) {
                    Ok(b) => (
                        trf!(
                            "Regeln angewandt: {} Nennungen mit Folge (gemeinsam, Nachfolger), {} Zeilen nach Regel erledigt, {} neue Prüfgründe „Genitiv-s?“. Strg+Z nimmt es zurück.",
                            "Rules applied: {} mentions with an order (joint, successor), {} lines settled by rule, {} new reasons for review “Genitive -s?”. Ctrl+Z undoes it.",
                            b.folgen,
                            b.zeilen_erledigt,
                            b.genitiv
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
                halbfett(tr!("Zuordnungsregeln", "Assignment rules"), 14),
                klein(tr!("Was Verbindungswörter und Zeilen der Quellen bedeuten. Sie wirken beim Import, bei „Zeile nicht zugeordnet“ (Nach Art) und in der Besitzerfolge.", "What connecting words and lines in the sources mean. They apply during import, for “Line not assigned” (By kind) and in the succession of owners.")),
            ]
            .spacing(4)
        )
        .padding(12),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn formular(e: &RegelEntwurf) -> Element<'_, Message> {
    let wahl: Vec<Wahl> = Bedeutung::ALLE.into_iter().map(Wahl).collect();
    let mut knoepfe = row![
        button(t(if e.id.is_some() {
            tr!("Regel speichern", "Save rule")
        } else {
            tr!("Regel hinzufügen", "Add rule")
        }))
        .padding([6, 14])
        .style(stil::knopf_primaer)
        .on_press(Message::RegelSpeichern)
    ]
    .spacing(8);
    if e.id.is_some() {
        knoepfe = knoepfe.push(
            button(t(tr!("Abbrechen", "Cancel")))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::RegelAbbrechen),
        );
    }
    column![
        halbfett(
            if e.id.is_some() {
                tr!("Regel ändern", "Change rule")
            } else {
                tr!("Neue Regel", "New rule")
            },
            15
        ),
        row![
            column![
                klein(tr!(
                    "Muster (ganze Zeile; JJJJ = Jahr, … = beliebiger Text)",
                    "Pattern (whole line; JJJJ = year, … = any text)"
                )),
                text_input(
                    tr!(
                        "etwa „Wittib“ oder „abg. JJJJ“",
                        "e.g. “Wittib” or “abg. JJJJ”"
                    ),
                    &e.muster
                )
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
                klein(tr!("Bedeutung", "Meaning")),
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

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let mut zeilen = column![
        row![
            container(klein(tr!("Muster", "Pattern"))).width(Length::FillPortion(3)),
            container(klein(tr!("Bedeutung", "Meaning"))).width(Length::FillPortion(4)),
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
                    button(text(tr!("Ändern", "Change")).size(13).font(stil::SANS))
                        .padding([4, 10])
                        .style(stil::knopf)
                        .on_press(Message::RegelBearbeiten(r.id)),
                    button(text(tr!("Löschen", "Delete")).size(13).font(stil::SANS))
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
                halbfett(tr!("Auf die ganze Projektdatei anwenden", "Apply to the whole project file"), 15),
                text(tr!("Setzt gemeinsame Besitzer und Nachfolger aus dem Originaltext, erledigt nicht zugeordnete Zeilen, auf die eine Regel passt, und legt „Genitiv-s?“ vor. Zusammenführungen, geprüfte Fundstellen und Zuordnungen bleiben.", "Sets joint owners and successors from the original text, settles unassigned lines that match a rule, and raises “Genitive -s?”. Merges, reviewed source entries and assignments stay."))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
            ]
            .spacing(4)
            .width(Length::Fill),
            button(t(tr!("Regeln anwenden", "Apply rules")))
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
                klein(trf!("{} Regeln", "{} rules", p.regeln.len())),
                halbfett(tr!("Zuordnungsregeln", "Assignment rules"), 22),
                text(tr!("Ein Muster steht für eine ganze Zeile der Quelle; Groß- und Kleinschreibung zählen nicht. Verbindungswörter (Nachfolger, gemeinsame Besitzer) gelten auch am Anfang („nun Adam Reusner“) oder Ende („Joseph Hepp und“) einer Namenszeile.", "A pattern stands for a whole line of the source; upper and lower case do not matter. Connecting words (successor, joint owners) also apply at the beginning (“nun Adam Reusner”) or end (“Joseph Hepp und”) of a line with a name."))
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
    vec![
        Teil::liste(liste(p)),
        Teil::mitte(tr!("Regeln", "Rules"), mitte),
    ]
}
