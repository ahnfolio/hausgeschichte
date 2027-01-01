//! Zählungen: Hausnummerierungen anlegen, Quellen zuordnen, Häuser verschiedener Zählungen
//! einander zuordnen (Vorschlag über den Abgleich der Hausfolgen, Mensch bestätigt).

use iced::widget::{
    Space, button, column, container, pick_list, row, scrollable, text, text_input, tooltip,
};
use iced::{Alignment, Element, Length};
use kern::{ZaehlungInfo, ZuordnungsStatus};

use crate::app::{App, Message, ProjektTab, Workspace};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

/// Verarbeitet die Nachrichten rund um Zählungen.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut meldung: Option<(String, bool)> = None;
    let mut oeffnen: Option<String> = None;
    match m {
        Message::ZaehlungWaehlen(z) => {
            p.zaehlung = Some(z);
            p.haus = None;
            p.auswahl = None;
        }
        Message::ZaehlungenZeigen => {
            p.zaehlungen_offen = true;
            p.erfassung = None;
        }
        Message::ZaehlungenSchliessen => p.zaehlungen_offen = false,
        Message::ZaehlungName(n) => {
            p.zaehlung_name = n;
            return;
        }
        Message::ZaehlungAnlegen => {
            let name = p.zaehlung_name.clone();
            match p.aendern(tr!("Zählung anlegen", "Create numbering"), |pr| {
                pr.zaehlung_anlegen(&name, None, None)
            }) {
                Ok(_) => {
                    p.zaehlung_name.clear();
                    meldung = Some((
                        trf!(
                            "Zählung „{}“ angelegt. Jetzt Quellen zuordnen.",
                            "Numbering “{}” created. Now assign sources.",
                            name.trim()
                        ),
                        false,
                    ));
                }
                Err(e) => meldung = Some((e, true)),
            }
        }
        Message::QuelleZaehlung(quelle, zaehlung) => {
            if let Err(e) = p.aendern(
                tr!(
                    "Quelle in andere Zählung",
                    "Move source to another numbering"
                ),
                |pr| pr.quelle_verschieben(quelle, zaehlung),
            ) {
                meldung = Some((e, true));
            }
        }
        Message::ZuordnungVorschlagen { alt, neu } => {
            let ergebnis = p.aendern(tr!("Zuordnung vorschlagen", "Suggest assignment"), |pr| {
                let v = pr.zuordnung_vorschlagen(alt, neu)?;
                let n = pr.vorschlaege_speichern(alt, neu, &v)?;
                Ok::<_, kern::Fehler>((v.len(), n))
            });
            p.zuordnung_paar = Some((alt, neu));
            meldung = Some(match ergebnis {
                Ok((paare, neu_gespeichert)) => (
                    trf!(
                        "{paare} Paare gefunden, {neu_gespeichert} neue Vorschläge. Bitte in der Liste oder im Haus bestätigen.",
                        "{paare} pairs found, {neu_gespeichert} new suggestions. Please confirm them in the list or in the house."
                    ),
                    false,
                ),
                Err(e) => (e, true),
            });
        }
        Message::ZuordnungSetzen(id, status) => {
            let was = match status {
                ZuordnungsStatus::Sicher => tr!("Zuordnung bestätigen", "Confirm assignment"),
                ZuordnungsStatus::Abgelehnt => tr!("Zuordnung ablehnen", "Reject assignment"),
                ZuordnungsStatus::Vorschlag => tr!("Zuordnung zurücksetzen", "Reset assignment"),
            };
            if let Err(e) = p.aendern(was, |pr| pr.zuordnung_status(id, status)) {
                meldung = Some((e, true));
            }
        }
        Message::VorschlaegeBestaetigen { alt, neu } => {
            match p.aendern(
                tr!("Alle Vorschläge bestätigen", "Confirm all suggestions"),
                |pr| pr.vorschlaege_bestaetigen(alt, neu),
            ) {
                Ok(n) => {
                    meldung = Some((
                        trf!(
                            "{n} Zuordnungen bestätigt. Strg+Z nimmt das zurück.",
                            "{n} assignments confirmed. Ctrl+Z undoes this."
                        ),
                        false,
                    ))
                }
                Err(e) => meldung = Some((e, true)),
            }
        }
        Message::HausInZaehlung(z, nr) => {
            p.zaehlung = Some(z);
            p.zaehlungen_offen = false;
            p.workspace = Workspace::Haeuser;
            oeffnen = Some(nr);
        }
        _ => {}
    }
    if let Err(e) = p.neu_laden() {
        meldung = Some((e.to_string(), true));
    }
    if let Some(nr) = oeffnen {
        app.haus_oeffnen(&nr);
    }
    if let Some((text, fehler)) = meldung {
        app.melden(text, fehler);
    }
}

/// Eine Zählung in einer Auswahlliste.
#[derive(Debug, Clone, PartialEq)]
pub struct ZaehlungWahl {
    pub id: i64,
    pub name: String,
}

impl std::fmt::Display for ZaehlungWahl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub fn wahl(z: &[ZaehlungInfo]) -> Vec<ZaehlungWahl> {
    z.iter()
        .map(|z| ZaehlungWahl {
            id: z.id,
            name: z.name.clone(),
        })
        .collect()
}

/// Auswahl der Zählung, nur wenn es mehrere gibt.
pub fn auswahl<'a>(p: &'a ProjektTab) -> Option<(Element<'a, Message>, f32)> {
    if p.zaehlungen.len() < 2 {
        return None;
    }
    let liste = wahl(&p.zaehlungen);
    let gewaehlt = liste.iter().find(|w| Some(w.id) == p.zaehlung).cloned();
    let namen: Vec<String> = liste.iter().map(ToString::to_string).collect();
    let breite = crate::shell::auswahl_breite(namen.iter().map(String::as_str));
    Some((
        pick_list(liste, gewaehlt, |w: ZaehlungWahl| {
            Message::ZaehlungWaehlen(w.id)
        })
        .font(stil::SANS)
        .text_size(13)
        .padding([6, 10])
        .width(breite)
        .style(stil::auswahl)
        .into(),
        breite,
    ))
}

fn zeitraum(z: &ZaehlungInfo) -> String {
    match (z.von, z.bis) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => trf!("ab {a}", "from {a}"),
        (None, Some(b)) => trf!("bis {b}", "until {b}"),
        _ => String::new(),
    }
}

fn status_text(s: ZuordnungsStatus) -> &'static str {
    match s {
        ZuordnungsStatus::Vorschlag => tr!("Vorschlag", "Suggestion"),
        ZuordnungsStatus::Sicher => tr!("bestätigt", "confirmed"),
        ZuordnungsStatus::Abgelehnt => tr!("abgelehnt", "rejected"),
    }
}

fn knopf<'a>(beschriftung: &'a str, nachricht: Message, primaer: bool) -> Element<'a, Message> {
    button(text(beschriftung).size(13).font(stil::SANS))
        .padding([4, 10])
        .style(if primaer {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press(nachricht)
        .into()
}

/// Ansicht „Zählungen“ (aus dem Workspace Quellen).
pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let alle = wahl(&p.zaehlungen);
    let kopf = row![
        column![
            halbfett(tr!("Zählungen", "Numberings"), 22),
            text(tr!("Wurde ein Ort umnummeriert, gehört jede Quelle zu der Zählung, die sie benutzt. Häuser verschiedener Zählungen werden einander zugeordnet: Die App schlägt Paare vor, du bestätigst sie.", "If a place was renumbered, each source belongs to the numbering it uses. Houses of different numberings are assigned to each other: the app suggests pairs, you confirm them."))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
        ]
        .spacing(4)
        .width(Length::Fill),
        knopf(tr!("Fertig", "Done"), Message::ZaehlungenSchliessen, false),
    ]
    .spacing(16)
    .align_y(Alignment::Start);

    let mut liste = column![].spacing(12);
    for z in &p.zaehlungen {
        let mut quellen = column![].spacing(4);
        for q in p.quellen.iter().filter(|q| q.zaehlung_id == z.id) {
            let gewaehlt = alle.iter().find(|w| w.id == z.id).cloned();
            let quelle_id = q.id;
            quellen = quellen.push(
                row![
                    t(q.titel.as_str()).width(Length::Fill),
                    pick_list(alle.clone(), gewaehlt, move |w: ZaehlungWahl| {
                        Message::QuelleZaehlung(quelle_id, w.id)
                    })
                    .font(stil::SANS)
                    .text_size(13)
                    .padding([4, 8])
                    .style(stil::auswahl),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            );
        }
        liste = liste.push(
            container(
                column![
                    row![
                        halbfett(z.name.as_str(), 16).width(Length::Fill),
                        klein(trf!(
                            "{} {} Quellen, {} Häuser",
                            "{} {} sources, {} houses",
                            zeitraum(z),
                            z.quellen,
                            z.haeuser
                        )),
                    ]
                    .align_y(Alignment::Center),
                    quellen,
                ]
                .spacing(8),
            )
            .padding([12, 16])
            .width(Length::Fill)
            .style(stil::karte),
        );
    }
    let neu = row![
        text_input(
            tr!(
                "Name der neuen Zählung, etwa „Zählung 1817“",
                "Name of the new numbering, e.g. “Zählung 1817”"
            ),
            &p.zaehlung_name
        )
        .on_input(Message::ZaehlungName)
        .on_submit(Message::ZaehlungAnlegen)
        .font(stil::SANS)
        .size(14)
        .padding([6, 10])
        .style(stil::feld),
        knopf(
            tr!("Zählung anlegen", "Create numbering"),
            Message::ZaehlungAnlegen,
            false
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut zuordnung = column![halbfett(tr!("Häuser zuordnen", "Assign houses"), 17)].spacing(10);
    if p.zaehlungen.len() < 2 {
        zuordnung = zuordnung.push(klein(tr!(
            "Mit einer zweiten Zählung lassen sich die Häuser beider einander zuordnen.",
            "With a second numbering, the houses of both can be assigned to each other."
        )));
    } else {
        let mut paare = row![].spacing(8);
        for paar in p.zaehlungen.windows(2) {
            paare = paare.push(knopf(
                tr!("Zuordnung vorschlagen", "Suggest assignment"),
                Message::ZuordnungVorschlagen {
                    alt: paar[0].id,
                    neu: paar[1].id,
                },
                true,
            ));
            paare = paare.push(klein(format!("{} → {}", paar[0].name, paar[1].name)));
        }
        zuordnung = zuordnung.push(paare.align_y(Alignment::Center));
        if !p.zuordnungs_liste.is_empty() {
            let offen = p
                .zuordnungs_liste
                .iter()
                .filter(|z| z.status == ZuordnungsStatus::Vorschlag)
                .count();
            zuordnung = zuordnung.push(klein(trf!(
                "{} Paare, davon {offen} noch zu bestätigen. Bestätigte Paare zeigen die Fundstellen beider Nummern im Haus.", "{} pairs, {offen} of them still to be confirmed. Confirmed pairs show the source entries of both numbers in the house.",
                p.zuordnungs_liste.len()
            )));
            if let (true, Some((alt, neu))) = (offen > 0, p.zuordnung_paar) {
                zuordnung = zuordnung.push(knopf(
                    tr!("Alle Vorschläge bestätigen", "Confirm all suggestions"),
                    Message::VorschlaegeBestaetigen { alt, neu },
                    false,
                ));
            }
            let mut tabelle = column![].spacing(0);
            for z in &p.zuordnungs_liste {
                let mut r = row![
                    text(format!("{} → {}", z.alt, z.neu))
                        .size(13)
                        .font(stil::MONO)
                        .width(140),
                    text(status_text(z.status))
                        .size(12)
                        .font(stil::SANS_HALBFETT)
                        .width(90),
                    text(
                        z.begruendung
                            .as_deref()
                            .map(crate::anzeige::begruendung)
                            .unwrap_or_default()
                    )
                    .size(12)
                    .font(stil::SANS)
                    .style(stil::text2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                if z.status != ZuordnungsStatus::Sicher {
                    r = r.push(knopf(
                        tr!("Bestätigen", "Confirm"),
                        Message::ZuordnungSetzen(z.id, ZuordnungsStatus::Sicher),
                        false,
                    ));
                }
                if z.status != ZuordnungsStatus::Abgelehnt {
                    r = r.push(knopf(
                        tr!("Ablehnen", "Reject"),
                        Message::ZuordnungSetzen(z.id, ZuordnungsStatus::Abgelehnt),
                        false,
                    ));
                }
                tabelle = tabelle
                    .push(container(r).padding([6, 12]))
                    .push(ui::linie());
            }
            zuordnung = zuordnung.push(
                container(scrollable(tabelle).height(Length::Fixed(380.0)))
                    .style(stil::karte)
                    .width(Length::Fill),
            );
        }
    }

    scrollable(
        container(
            column![kopf, liste, neu, Space::new().height(8), zuordnung]
                .spacing(16)
                .max_width(1100),
        )
        .padding([22, 28]),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Knopf mit der Nummer des Hauses in einer anderen Zählung: „früher Nr. 106 (Zählung 1796)“.
fn andere_nummer<'a>(h: &kern::HausAnsicht, z: &kern::HausZuordnung) -> Element<'a, Message> {
    let auch = if z.nr == h.nr {
        tr!("auch ", "also ")
    } else {
        ""
    };
    button(
        text(trf!(
            "{} {auch}Nr. {} ({})",
            "{} {auch}no. {} ({})",
            if z.frueher {
                tr!("früher", "earlier")
            } else {
                tr!("später", "later")
            },
            z.nr,
            z.zaehlung
        ))
        .size(14)
        .font(stil::SANS)
        .style(|_| text::Style {
            color: Some(stil::BLAU),
        }),
    )
    .padding(0)
    .style(stil::flach)
    .on_press(Message::HausInZaehlung(z.zaehlung_id, z.nr.clone()))
    .into()
}

/// Bestätigte Nummern desselben Hauses in anderen Zählungen; worauf das beruht, steht beim
/// Darüberfahren.
pub fn bestaetigte<'a>(h: &'a kern::HausAnsicht) -> Vec<Element<'a, Message>> {
    h.zuordnungen
        .iter()
        .filter(|z| z.status == ZuordnungsStatus::Sicher)
        .map(|z| {
            let nummer = andere_nummer(h, z);
            let Some(b) = &z.begruendung else {
                return nummer;
            };
            let grund = container(klein(crate::anzeige::begruendung(b)))
                .padding([8, 10])
                .style(stil::menue);
            tooltip(nummer, grund, tooltip::Position::Bottom)
                .gap(4)
                .into()
        })
        .collect()
}

/// Je vorgeschlagener Nummer eine Frage mit „Stimmt“ und „Stimmt nicht“.
pub fn fragen<'a>(h: &'a kern::HausAnsicht) -> Vec<Element<'a, Message>> {
    h.zuordnungen
        .iter()
        .filter(|z| z.status == ZuordnungsStatus::Vorschlag)
        .map(|z| {
            let mut satz = row![t(tr!("Vermutlich", "Probably")), andere_nummer(h, z)]
                .spacing(5)
                .align_y(Alignment::Center);
            if let Some(b) = &z.begruendung {
                satz = satz
                    .push(t(format!("· {}", crate::anzeige::begruendung(b))).style(stil::text2));
            }
            let antworten = row![
                knopf(
                    tr!("Stimmt", "Correct"),
                    Message::ZuordnungSetzen(z.id, ZuordnungsStatus::Sicher),
                    true,
                ),
                knopf(
                    tr!("Stimmt nicht", "Not correct"),
                    Message::ZuordnungSetzen(z.id, ZuordnungsStatus::Abgelehnt),
                    false,
                ),
            ]
            .spacing(8);
            container(
                row![satz, antworten]
                    .spacing(18)
                    .align_y(Alignment::Center)
                    .wrap()
                    .vertical_spacing(6),
            )
            .padding([7, 12])
            .style(|_| iced::widget::container::Style {
                background: Some(stil::BLAU_GRUND.into()),
                border: stil::rand(iced::Color::TRANSPARENT, 0.0, 6.0),
                ..Default::default()
            })
            .into()
        })
        .collect()
}
