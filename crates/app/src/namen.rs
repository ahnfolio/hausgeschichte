//! Prüfen › Ähnliche Namen: Personen im selben Haus mit gleicher oder fast gleicher Schreibung.
//! Zusammenführen unter einem gewählten Namen oder als verschieden markieren.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

use crate::app::{App, Message, ProjektTab, PruefArt};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut fehler: Option<String> = None;
    let gruppe = p.namens_gruppen.get(p.namens_pos).cloned();
    match m {
        Message::PruefArtWaehlen(art) => {
            // „Fundstellen“ zeigt wieder alle, nicht nur einen Durchgang
            p.pruef_durchgang = None;
            p.pruef_art = art;
            p.erfassung = None;
        }
        Message::NamenGehe(i) => {
            p.namens_pos = i;
            return;
        }
        Message::NamenWeiter => {
            if p.namens_pos + 1 < p.namens_gruppen.len() {
                p.namens_pos += 1;
            }
            return;
        }
        Message::NamenBehalten(behalten) => {
            if let Some(g) = gruppe {
                let andere: Vec<i64> = g
                    .personen
                    .iter()
                    .map(|x| x.id)
                    .filter(|id| *id != behalten)
                    .collect();
                if let Err(e) = p.aendern("Personen zusammenführen", |pr| {
                    pr.personen_zusammenfuehren(behalten, &andere)
                }) {
                    fehler = Some(e);
                }
            }
        }
        Message::NamenVaterSohn => {
            if let Some(kern::GruppenArt::VaterSohn { vater, sohn }) = gruppe.map(|g| g.art)
                && let Err(e) = p.aendern("Vater und Sohn verknüpfen", |pr| {
                    pr.als_vater_sohn(vater, sohn)
                })
            {
                fehler = Some(e);
            }
        }
        Message::NamenVerschieden => {
            if let Some(g) = gruppe {
                let ids: Vec<i64> = g.personen.iter().map(|x| x.id).collect();
                if let Err(e) =
                    p.aendern("Als verschieden markieren", |pr| pr.als_verschieden(&ids))
                {
                    fehler = Some(e);
                }
            }
        }
        Message::NamenNichtDazu(person) => {
            if let Some(g) = gruppe {
                // diese Person ist von jeder anderen der Gruppe verschieden
                let mut fehler_ = None;
                if let Err(e) = p.aendern("Person aus der Gruppe nehmen", |pr| {
                    for andere in g.personen.iter().filter(|x| x.id != person) {
                        pr.als_verschieden(&[person, andere.id])?;
                    }
                    Ok::<_, kern::Fehler>(())
                }) {
                    fehler_ = Some(e);
                }
                fehler = fehler_;
            }
        }
        _ => {}
    }
    if let Err(e) = p.neu_laden() {
        fehler = Some(e.to_string());
    }
    if let Some(f) = fehler {
        app.melden(f, true);
    }
}

/// Umschalter oben in der Prüfliste.
pub fn umschalter(p: &ProjektTab) -> Element<'_, Message> {
    let knopf = |name: String, art: PruefArt| {
        button(text(name).size(13).font(stil::SANS))
            .padding([4, 8])
            .style(stil::filter(p.pruef_art == art))
            .on_press(Message::PruefArtWaehlen(art))
    };
    let namen = if p.pruef_art == PruefArt::Namen {
        format!("Ähnliche Namen {}", p.namens_gruppen.len())
    } else {
        "Ähnliche Namen".to_string()
    };
    let personen = if p.pruef_art == PruefArt::Personen {
        format!("Personen {}", p.personen_sichtbar().len())
    } else {
        "Personen".to_string()
    };
    row![
        knopf("Fundstellen".into(), PruefArt::Fundstellen),
        knopf("Nach Art".into(), PruefArt::Arten),
        knopf(namen, PruefArt::Namen),
        knopf(personen, PruefArt::Personen),
        knopf("Familiennamen".into(), PruefArt::Familien),
        knopf("Regeln".into(), PruefArt::Regeln),
        knopf(
            match crate::ki::offen(p) {
                0 => "Von KI".to_string(),
                n => format!("Von KI {n}"),
            },
            PruefArt::Ki
        ),
        knopf(
            match p.lesepult.offen() {
                0 => "Aus Lesepult".to_string(),
                n => format!("Aus Lesepult {n}"),
            },
            PruefArt::Lesepult
        )
    ]
    .spacing(4)
    .wrap()
    .vertical_spacing(6)
    .into()
}

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    let mut l = column![];
    for (i, g) in p.namens_gruppen.iter().enumerate() {
        let namen: Vec<&str> = g.personen.iter().map(|x| x.name.as_str()).collect();
        let titel = match g.art {
            kern::GruppenArt::VaterSohn { .. } => format!("Haus {} · Vater → Sohn?", g.nr),
            kern::GruppenArt::Aehnlich => format!("Haus {}", g.nr),
        };
        l = l
            .push(
                button(
                    column![
                        halbfett(titel, 14),
                        text(namen.join(" · "))
                            .size(13)
                            .font(stil::SANS)
                            .style(stil::text2),
                        klein(g.zaehlung.as_str()),
                    ]
                    .spacing(2),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(stil::zeile(i == p.namens_pos))
                .on_press(Message::NamenGehe(i)),
            )
            .push(ui::linie());
    }
    container(column![
        container(umschalter(p)).padding(12),
        ui::linie(),
        scrollable(l).height(Length::Fill)
    ])
    .width(300)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let Some(g) = p.namens_gruppen.get(p.namens_pos) else {
        return row![
            liste(p),
            ui::trenner(10000.0),
            container(
                column![
                    halbfett("Keine ähnlichen Namen", 22),
                    t("Alle Gruppen sind entschieden.")
                ]
                .spacing(6)
            )
            .padding(40),
        ]
        .into();
    };
    let vater_sohn = matches!(g.art, kern::GruppenArt::VaterSohn { .. });
    let mut personen = column![].spacing(12);
    for person in &g.personen {
        let mut nennungen = column![].spacing(8);
        for n in &person.nennungen {
            let mut z = format!("{}, {} · {}", n.quelle, n.angabe, n.rolle);
            if let Some(j) = n.jahr {
                z.push_str(&format!(" · {j}"));
            }
            let mut original =
                format!("im Original: {}", n.name_original.as_deref().unwrap_or("–"));
            if let Some(b) = &n.beruf {
                original.push_str(&format!(" · {b}"));
            }
            if let Some(zu) = &n.zusatz {
                original.push_str(&format!(" · Zusatz: {zu}"));
            }
            nennungen = nennungen.push(
                column![
                    text(z).size(13).font(stil::SANS),
                    klein(original),
                    column(
                        ui::lesepult_hinweise(n.haus_vermutet, n.namenshilfe, false)
                            .into_iter()
                            .map(|h| klein(h).into())
                    ),
                    crate::original::werkzeuge(
                        p,
                        n.fundstelle_id,
                        n.quelle_id,
                        n.name_original.as_deref()
                    ),
                ]
                .spacing(3),
            );
        }
        let mut knoepfe = row![].spacing(8);
        if !vater_sohn {
            knoepfe = knoepfe.push(
                button(t("Zusammenführen unter diesem Namen"))
                    .padding([6, 12])
                    .style(stil::knopf)
                    .on_press(Message::NamenBehalten(person.id)),
            );
        }
        if g.personen.len() > 2 {
            knoepfe = knoepfe.push(
                button(t("gehört nicht dazu"))
                    .padding([6, 12])
                    .style(stil::knopf)
                    .on_press(Message::NamenNichtDazu(person.id)),
            );
        }
        // Jahre aus der Quelle halbfett, sonst der Zeitraum der Quellen gedämpft
        let zeitraum: Element<'_, Message> = match person.zeitraum {
            Some(z) if z.nur_quellen => klein(z.als_text()).into(),
            Some(z) => text(z.als_text())
                .size(13)
                .font(stil::SANS_MITTEL)
                .style(stil::text2)
                .into(),
            None => klein("ohne Jahr").into(),
        };
        let mut kopf = row![halbfett(person.name.as_str(), 17)]
            .spacing(10)
            .align_y(Alignment::Center);
        if let Some(generation) = person.generation {
            kopf = kopf.push(
                container(
                    text(match generation {
                        kern::Generation::Alt => "alt · Vater?",
                        kern::Generation::Jung => "jung · Sohn?",
                    })
                    .size(12)
                    .font(stil::SANS_HALBFETT),
                )
                .padding([2, 8])
                .style(stil::pruefen_marke),
            );
        }
        kopf = kopf
            .push(Space::new().width(Length::Fill))
            .push(zeitraum)
            .push(klein(format!(
                "{} Nennung{}",
                person.nennungen.len(),
                if person.nennungen.len() == 1 {
                    ""
                } else {
                    "en"
                }
            )));
        let mut familie = column![].spacing(2);
        let u = &person.umfeld;
        for (titel, namen) in [
            ("Beruf", u.berufe.clone()),
            ("Ehe mit", u.ehepartner()),
            ("Kinder", u.kinder()),
            ("Vater", u.vater().into_iter().collect()),
            ("Mutter", u.mutter().into_iter().collect()),
        ] {
            if !namen.is_empty() {
                familie = familie.push(
                    row![
                        klein(titel).width(64),
                        text(namen.join(", "))
                            .size(13)
                            .font(stil::SANS)
                            .width(Length::Fill)
                    ]
                    .spacing(8),
                );
            }
        }
        let mut karte = column![kopf].spacing(8);
        if !u.ist_leer() {
            karte = karte.push(familie);
        }
        karte = karte.push(nennungen);
        if !vater_sohn || g.personen.len() > 2 {
            karte = karte.push(knoepfe);
        }
        personen = personen.push(
            container(karte)
                .padding([14, 16])
                .width(Length::Fill)
                .style(stil::karte),
        );
    }
    let (frage, erklaerung) = if vater_sohn {
        (
            "Vater → Sohn?",
            format!(
                "Haus {} ({}). Gleicher Name, aber „alt“ und „jung“: zwei Personen, meist Vater und Sohn. Der Alte ist der Vater.",
                g.nr, g.zaehlung
            ),
        )
    } else {
        (
            "Dieselbe Person?",
            format!(
                "Haus {} ({}). Gleich oder fast gleich geschrieben. Über Jahrzehnte können es Vater und Sohn sein; die Jahre und Quellen helfen beim Entscheiden. Die Schreibweise der Quelle bleibt beim Zusammenführen erhalten.",
                g.nr, g.zaehlung
            ),
        )
    };
    let mut unten = row![].spacing(8);
    if vater_sohn {
        unten = unten.push(
            button(t("Vater → Sohn verknüpfen"))
                .padding([7, 14])
                .style(stil::knopf_primaer)
                .on_press(Message::NamenVaterSohn),
        );
    }
    let unten = unten
        .push(
            button(t("Verschiedene Personen"))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press(Message::NamenVerschieden),
        )
        .push(
            button(t("Überspringen"))
                .padding([7, 14])
                .style(stil::knopf)
                .on_press_maybe(
                    (p.namens_pos + 1 < p.namens_gruppen.len()).then_some(Message::NamenWeiter),
                ),
        )
        .push(Space::new().width(Length::Fill));
    let mitte = scrollable(
        column![
            column![
                klein(format!(
                    "Gruppe {} von {}",
                    p.namens_pos + 1,
                    p.namens_gruppen.len()
                )),
                halbfett(frage, 22),
                text(erklaerung)
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
            ]
            .spacing(4),
            column(g.gemeinsam().into_iter().map(|x| {
                text(format!("Auch gleich: {x}"))
                    .size(14)
                    .font(stil::SANS_HALBFETT)
                    .into()
            })),
            personen,
            unten,
        ]
        .spacing(16)
        .padding([20, 24])
        .max_width(900),
    )
    .width(Length::Fill)
    .height(Length::Fill);
    row![liste(p), ui::trenner(10000.0), mitte].into()
}
