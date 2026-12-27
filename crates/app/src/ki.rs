//! Prüfen › Von KI: ob eine KI eintragen darf, ihre Durchgänge und ihre Vorschläge.

use iced::widget::{Space, button, checkbox, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kern::{Durchgang, Vorschlag, VorschlagInhalt};

use crate::app::{App, Message, ProjektTab, PruefArt};
use crate::ui::{self, halbfett, klein, t};
use crate::{freigabe, stil};

/// Kennzeichen einer Fundstelle, die eine KI eingetragen hat.
pub fn marke<'a>(offen: bool) -> Element<'a, Message> {
    let name = if offen {
        "KI, zu prüfen"
    } else {
        "KI, geprüft"
    };
    container(text(name).size(12).font(stil::SANS_HALBFETT))
        .padding([2, 8])
        .style(move |theme| {
            if offen {
                stil::pruefen_marke(theme)
            } else {
                iced::widget::container::Style {
                    border: stil::rand(stil::GEDAEMPFT, 1.0, 4.0),
                    text_color: Some(stil::GEDAEMPFT),
                    ..Default::default()
                }
            }
        })
        .into()
}

/// Was unter „Von KI“ auf den Menschen wartet.
pub fn offen(p: &ProjektTab) -> usize {
    p.durchgaenge.iter().map(|d| d.offen).sum::<usize>() + p.vorschlaege.len()
}

/// Liest nach, ob eine KI in das aktive Projekt eintragen darf.
pub fn freigabe_laden(app: &mut App) {
    let zuletzt = app.zuletzt_datei.clone();
    if let Some(p) = app.projekt_mut() {
        p.ki_frei = freigabe::erlaubt(zuletzt.as_deref(), &p.pfad);
    }
}

pub fn update(app: &mut App, m: Message) {
    let zuletzt = app.zuletzt_datei.clone();
    let Some(p) = app.projekt_mut() else { return };
    // Meldung und ob sie ein Fehler ist
    let mut meldung: Option<(String, bool)> = None;
    match m {
        Message::KiFreigeben(an) => {
            if let Err(e) = freigabe::setzen(zuletzt.as_deref(), &p.pfad, an) {
                meldung = Some((e, true));
            }
            p.ki_frei = freigabe::erlaubt(zuletzt.as_deref(), &p.pfad);
        }
        Message::KiDurchgangPruefen(id) => {
            p.pruef_durchgang = Some(id);
            p.pruef_quelle = None;
            p.pruef_pos = 0;
            p.pruef_art = PruefArt::Fundstellen;
        }
        Message::KiZuruecknehmenFragen(id) => p.ki_zuruecknehmen = id,
        Message::KiZuruecknehmen { durchgang, alles } => {
            p.ki_zuruecknehmen = None;
            meldung = Some(
                match p.aendern("Durchgang zurücknehmen", |pr| {
                    pr.durchgang_zuruecknehmen(durchgang, alles)
                }) {
                    Ok(z) => {
                        let rest = match z.geblieben {
                            0 => String::new(),
                            n => format!(" {n} geprüfte oder geänderte sind geblieben."),
                        };
                        let weg = match z.entfernt {
                            1 => "1 Fundstelle entfernt.".to_string(),
                            n => format!("{n} Fundstellen entfernt."),
                        };
                        (format!("{weg}{rest} Strg+Z holt alles zurück."), false)
                    }
                    Err(e) => (e, true),
                },
            );
        }
        Message::VorschlagAnnehmen(id) => {
            meldung = Some(
                match p.aendern("Vorschlag annehmen", |pr| pr.vorschlag_annehmen(id)) {
                    Ok(()) => ("Vorschlag angenommen.".into(), false),
                    Err(e) => (e, true),
                },
            );
        }
        Message::VorschlagAblehnen(id) => {
            if let Err(e) = p.aendern("Vorschlag ablehnen", |pr| pr.vorschlag_ablehnen(id)) {
                meldung = Some((e, true));
            }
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

/// „2026-12-26T14:12“ → „26.12.2026, 14:12“.
pub(crate) fn zeit(iso: &str) -> String {
    let Some((tag, uhr)) = iso.split_once('T') else {
        return iso.into();
    };
    let teile: Vec<&str> = tag.split('-').collect();
    match teile[..] {
        [j, m, t] => format!("{t}.{m}.{j}, {uhr}"),
        _ => iso.into(),
    }
}

fn absatz<'a>(s: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(s).size(14).font(stil::SANS).style(stil::text2)
}

fn knopf<'a>(name: &'a str, primaer: bool, m: Option<Message>) -> Element<'a, Message> {
    button(t(name))
        .padding([6, 12])
        .style(if primaer {
            stil::knopf_primaer
        } else {
            stil::knopf
        })
        .on_press_maybe(m)
        .into()
}

fn karte<'a>(inhalt: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
    container(inhalt.spacing(10))
        .padding([14, 16])
        .width(Length::Fill)
        .style(stil::karte)
        .into()
}

fn seitenleiste(p: &ProjektTab) -> Element<'_, Message> {
    let erklaerung = if p.ki_frei {
        "Ein verbundenes KI-Programm kann Quellen und Fundstellen eintragen. Zusammenführen, Ändern und Löschen kann es nur vorschlagen."
    } else {
        "Verbundene KI-Programme können dieses Projekt nur lesen."
    };
    container(column![
        container(crate::namen::umschalter(p)).padding([12, 12]),
        ui::linie(),
        column![
            checkbox(p.ki_frei)
                .label("KI darf hier eintragen")
                .on_toggle(Message::KiFreigeben)
                .font(stil::SANS)
                .text_size(14)
                .size(16)
                .style(stil::kaestchen),
            klein(erklaerung),
            klein("Gilt für dieses Projekt auf diesem Rechner."),
        ]
        .spacing(8)
        .padding([14, 14]),
    ])
    .width(300)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

fn durchgang<'a>(p: &'a ProjektTab, d: &'a Durchgang) -> Element<'a, Message> {
    let stand = if d.fundstellen == 0 {
        "Noch keine Fundstellen eingetragen".to_string()
    } else {
        format!(
            "{} {}: {} geprüft, {} offen",
            d.fundstellen,
            if d.fundstellen == 1 {
                "Fundstelle"
            } else {
                "Fundstellen"
            },
            d.fundstellen - d.offen,
            d.offen
        )
    };
    let vorschlaege = match d.vorschlaege_offen {
        0 => String::new(),
        1 => " · 1 Vorschlag".into(),
        n => format!(" · {n} Vorschläge"),
    };
    let zusatz = if d.zurueckgenommen {
        " · zurückgenommen"
    } else {
        ""
    };
    let mut c = column![
        column![
            klein(format!(
                "Durchgang {} · {} · {}{zusatz}",
                d.id,
                zeit(&d.begonnen),
                d.programm
            )),
            halbfett(d.beschreibung.as_str(), 16),
            absatz(format!("{stand}{vorschlaege}")),
        ]
        .spacing(3)
    ];
    if let Some(s) = &d.sicherung {
        c = c.push(klein(format!("Stand davor: {s}")));
    }
    if p.ki_zuruecknehmen == Some(d.id) {
        let bleiben = d.fundstellen - d.unberuehrt;
        let frage = match (d.unberuehrt, bleiben) {
            (0, 0) => "Den Durchgang mit seinen offenen Vorschlägen zurücknehmen?".into(),
            (0, _) => {
                "Alle Fundstellen hat inzwischen jemand geprüft oder geändert, sie bleiben.".into()
            }
            (1, 0) => "1 Fundstelle entfernen?".into(),
            (n, 0) => format!("{n} Fundstellen entfernen?"),
            (n, b) => format!(
                "{n} unberührte Fundstellen entfernen? {b} hat inzwischen jemand geprüft oder geändert, die bleiben."
            ),
        };
        let nehmen = |alles| Message::KiZuruecknehmen {
            durchgang: d.id,
            alles,
        };
        let mut knoepfe = row![knopf("Zurücknehmen", true, Some(nehmen(false)))].spacing(8);
        if bleiben > 0 {
            knoepfe = knoepfe.push(knopf("Auch die entfernen", false, Some(nehmen(true))));
        }
        knoepfe = knoepfe.push(knopf(
            "Abbrechen",
            false,
            Some(Message::KiZuruecknehmenFragen(None)),
        ));
        c = c.push(
            container(column![t(frage), knoepfe].spacing(10))
                .padding([10, 12])
                .width(Length::Fill)
                .style(stil::markiert),
        );
    } else {
        c = c.push(
            row![
                knopf(
                    "Nächste prüfen",
                    d.offen > 0,
                    (d.offen > 0).then_some(Message::KiDurchgangPruefen(d.id))
                ),
                knopf(
                    "Durchgang zurücknehmen …",
                    false,
                    Some(Message::KiZuruecknehmenFragen(Some(d.id)))
                ),
            ]
            .spacing(8),
        );
    }
    karte(c)
}

fn vorschlag(v: &Vorschlag) -> Element<'_, Message> {
    let personen = matches!(v.inhalt, VorschlagInhalt::Zusammenfuehren { .. });
    let mut c = column![
        column![
            klein(format!("Durchgang {} · {}", v.durchgang, v.programm)),
            halbfett(v.titel.as_str(), 16),
            absatz(format!("Begründung: {}", v.grund)),
        ]
        .spacing(3)
    ];
    if !v.zeilen.is_empty() {
        let feld = |s: String, breite| container(t(s)).width(Length::FillPortion(breite));
        let leer = |s: &str| {
            if s.is_empty() {
                "–".to_string()
            } else {
                s.to_string()
            }
        };
        let mut tabelle = column![].spacing(8);
        if !personen {
            tabelle = tabelle.push(
                row![
                    container(klein("")).width(Length::FillPortion(2)),
                    container(klein("Bisher")).width(Length::FillPortion(5)),
                    container(klein("Neu")).width(Length::FillPortion(5)),
                ]
                .spacing(12),
            );
        }
        for (name, bisher, neu) in &v.zeilen {
            let mut r = row![].spacing(12);
            if personen {
                r = r.push(feld(name.clone(), 3)).push(feld(leer(neu), 9));
            } else {
                r = r
                    .push(container(klein(name.as_str())).width(Length::FillPortion(2)))
                    .push(feld(leer(bisher), 5))
                    .push(feld(leer(neu), 5));
            }
            tabelle = tabelle.push(ui::linie()).push(r);
        }
        c = c.push(tabelle);
    }
    if let Some(h) = &v.hindernis {
        c = c.push(
            t(format!("{h} Der Vorschlag lässt sich nicht mehr annehmen.")).style(stil::bernstein),
        );
    }
    let ansehen = match &v.inhalt {
        VorschlagInhalt::FundstelleAendern { fundstelle, .. }
        | VorschlagInhalt::FundstelleLoeschen { fundstelle } => {
            Some(Message::FundstelleBearbeiten(*fundstelle))
        }
        _ => None,
    }
    .filter(|_| v.hindernis.is_none());
    let mut knoepfe = row![
        knopf(
            "Annehmen",
            v.hindernis.is_none(),
            v.hindernis
                .is_none()
                .then_some(Message::VorschlagAnnehmen(v.id))
        ),
        knopf(
            if v.hindernis.is_none() {
                "Ablehnen"
            } else {
                "Entfernen"
            },
            false,
            Some(Message::VorschlagAblehnen(v.id))
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if ansehen.is_some() {
        knoepfe = knoepfe.push(knopf("Fundstelle ansehen", false, ansehen));
    }
    karte(c.push(knoepfe))
}

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    let mut mitte = column![].spacing(14);
    if p.durchgaenge.is_empty() && p.vorschlaege.is_empty() {
        mitte = mitte.push(halbfett("Nichts von einer KI", 22)).push(absatz(
            "Hier erscheint, was ein verbundenes KI-Programm einträgt oder vorschlägt. Als geprüft gilt es erst, wenn ein Mensch die Fundstelle bestätigt hat.",
        ));
    }
    if !p.vorschlaege.is_empty() {
        mitte = mitte.push(halbfett("Vorschläge", 22));
        for v in &p.vorschlaege {
            mitte = mitte.push(vorschlag(v));
        }
        mitte = mitte.push(Space::new().height(8));
    }
    if !p.durchgaenge.is_empty() {
        mitte = mitte.push(halbfett("Durchgänge", 22));
        for d in &p.durchgaenge {
            mitte = mitte.push(durchgang(p, d));
        }
    }
    row![
        seitenleiste(p),
        ui::trenner(10000.0),
        scrollable(mitte.padding([20, 24]).max_width(900))
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .into()
}
