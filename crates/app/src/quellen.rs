//! Workspace Quellen: Liste der Quellen, Angaben, Fundstellen.

use iced::widget::{
    Space, button, column, container, responsive, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use kern::{NeueQuelle, QuelleInfo};

use crate::anordnung::{Bereich, LISTE, Teil};
use crate::app::{App, Message, ProjektTab, QuelleEntwurf, QuellenFeld};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

fn zeitraum(q: &QuelleInfo) -> String {
    match (q.von, q.bis) {
        (Some(a), Some(b)) => format!("{a}–{b}"),
        (Some(a), None) => trf!("ab {a}", "from {a}"),
        (None, Some(b)) => trf!("bis {b}", "until {b}"),
        _ => String::new(),
    }
}

fn jahr(feld: &str, wert: &str) -> Result<Option<i32>, String> {
    let wert = wert.trim();
    if wert.is_empty() {
        return Ok(None);
    }
    wert.parse::<i32>().map(Some).map_err(|_| {
        trf!(
            "„{wert}“ ist kein Jahr ({feld}). Bitte eine Zahl wie 1817 eingeben.",
            "“{wert}” is not a year ({feld}). Please enter a number such as 1817."
        )
    })
}

/// Die Angaben einer Quelle zum Bearbeiten.
pub fn entwurf_aus(q: &QuelleInfo) -> QuelleEntwurf {
    QuelleEntwurf {
        neu: false,
        titel: q.titel.clone(),
        signatur: q.signatur.clone().unwrap_or_default(),
        archiv: q.archiv.clone().unwrap_or_default(),
        von: q.von.map(|j| j.to_string()).unwrap_or_default(),
        bis: q.bis.map(|j| j.to_string()).unwrap_or_default(),
        bearbeitung: q.bearbeitung.clone().unwrap_or_default(),
        abschrift_von: q.abschrift_von,
        veraltet: false,
    }
}

/// Verarbeitet die Nachrichten des Workspace Quellen.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut fehler: Option<String> = None;
    let mut meldung: Option<String> = None;
    match m {
        Message::QuelleWaehlen(id) => {
            p.quelle_gewaehlt = Some(id);
            p.quelle_entwurf = None;
            p.fundstelle_markiert = None;
        }
        Message::QuelleAbschrift(original) => {
            if let Some(e) = p.quelle_entwurf.as_mut() {
                e.abschrift_von = original;
            }
            return;
        }
        Message::FundstellenFilter(an) => p.fundstellen_nur_pruefen = an,
        Message::QuelleBearbeiten => {
            if let Some(q) = p.quellen.iter().find(|q| Some(q.id) == p.quelle_gewaehlt) {
                p.quelle_entwurf = Some(entwurf_aus(q));
            }
            return;
        }
        Message::QuelleFeld(feld, wert) => {
            if let Some(e) = p.quelle_entwurf.as_mut() {
                let ziel = match feld {
                    QuellenFeld::Titel => &mut e.titel,
                    QuellenFeld::Signatur => &mut e.signatur,
                    QuellenFeld::Archiv => &mut e.archiv,
                    QuellenFeld::Von => &mut e.von,
                    QuellenFeld::Bis => &mut e.bis,
                    QuellenFeld::Bearbeitung => &mut e.bearbeitung,
                };
                *ziel = wert;
            }
            return;
        }
        Message::QuelleAbbrechen => {
            p.quelle_entwurf = None;
            return;
        }
        Message::QuelleNeu => {
            p.workspace = crate::app::Workspace::Quellen;
            p.erfassung = None;
            p.quelle_entwurf = Some(QuelleEntwurf {
                neu: true,
                ..Default::default()
            });
            return;
        }
        Message::QuelleSpeichern if p.quelle_entwurf.as_ref().is_some_and(|e| e.neu) => {
            let e = p.quelle_entwurf.clone().unwrap_or_default();
            match (
                jahr(tr!("von", "from"), &e.von),
                jahr(tr!("bis", "to"), &e.bis),
            ) {
                (Ok(von), Ok(bis)) if !e.titel.trim().is_empty() => {
                    let leer = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
                    let neu = NeueQuelle {
                        titel: e.titel.trim().to_string(),
                        typ: None,
                        signatur: leer(&e.signatur),
                        archiv: leer(&e.archiv),
                        von,
                        bis,
                        bearbeitung: leer(&e.bearbeitung),
                    };
                    match p.aendern(tr!("Quelle anlegen", "Create source"), |pr| {
                        pr.transaktion(|s| s.quelle_anlegen(&neu))
                    }) {
                        Ok(id) => {
                            p.quelle_entwurf = None;
                            p.quelle_gewaehlt = Some(id.0);
                        }
                        Err(err) => fehler = Some(err),
                    }
                }
                (Ok(_), Ok(_)) => {
                    fehler = Some(
                        tr!(
                            "Der Titel darf nicht leer sein.",
                            "The title must not be empty."
                        )
                        .into(),
                    )
                }
                (Err(f), _) | (_, Err(f)) => fehler = Some(f),
            }
        }
        Message::QuelleSpeichern if p.quelle_entwurf.as_ref().is_some_and(|e| e.veraltet) => {
            fehler = Some(tr!("Ein anderes Programm hat diese Quelle inzwischen geändert. Damit nichts verloren geht, bitte abbrechen und sie neu bearbeiten.", "Another program has changed this source in the meantime. So that nothing gets lost, please cancel and edit it again.").into());
        }
        Message::QuelleSpeichern => {
            let (Some(id), Some(e)) = (p.quelle_gewaehlt, p.quelle_entwurf.clone()) else {
                return;
            };
            let typ = p
                .quellen
                .iter()
                .find(|q| q.id == id)
                .and_then(|q| q.typ.clone());
            let abschrift_bisher = p
                .quellen
                .iter()
                .find(|q| q.id == id)
                .and_then(|q| q.abschrift_von);
            match (
                jahr(tr!("von", "from"), &e.von),
                jahr(tr!("bis", "to"), &e.bis),
            ) {
                (Ok(von), Ok(bis)) => {
                    let neu = NeueQuelle {
                        titel: e.titel.clone(),
                        typ,
                        signatur: Some(e.signatur.clone()),
                        archiv: Some(e.archiv.clone()),
                        von,
                        bis,
                        bearbeitung: Some(e.bearbeitung.clone()),
                    };
                    let abschrift = e.abschrift_von;
                    match p.aendern(
                        tr!("Angaben der Quelle ändern", "Change details of the source"),
                        |pr| {
                            pr.quelle_aendern(id, &neu)?;
                            if abschrift != abschrift_bisher {
                                return pr.abschrift_setzen(id, abschrift).map(Some);
                            }
                            Ok::<_, kern::Fehler>(None)
                        },
                    ) {
                        Ok(zusammen) => {
                            p.quelle_entwurf = None;
                            if let Some(n) = zusammen.filter(|_| abschrift.is_some()) {
                                meldung = Some(trf!(
                                    "Als Abschrift markiert. {n} Personen, die nur durch die Abschrift doppelt waren, sind mit ihrer Person der Vorlage zusammengeführt. Strg+Z nimmt es zurück.",
                                    "Marked as a copy. {n} persons who were only duplicated by the copy have been merged with their person in the original source. Ctrl+Z undoes it."
                                ));
                            }
                        }
                        Err(err) => fehler = Some(err),
                    }
                }
                (Err(f), _) | (_, Err(f)) => fehler = Some(f),
            }
        }
        _ => return,
    }
    if let Err(e) = p.neu_laden() {
        fehler = Some(e.to_string());
    }
    if let Some(f) = fehler {
        app.melden(f, true);
    } else if let Some(m) = meldung {
        app.melden(m, false);
    }
}

/// Eine Quelle in der Auswahl „Abschrift von“.
#[derive(Debug, Clone, PartialEq)]
struct Vorlage {
    id: Option<i64>,
    titel: String,
}

impl std::fmt::Display for Vorlage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.titel)
    }
}

fn fortschritt<'a>(q: &QuelleInfo) -> Element<'a, Message> {
    let sicher = q.fundstellen.saturating_sub(q.pruefen) as u16;
    let pruefen = q.pruefen as u16;
    let teil = |anteil: u16, farbe: iced::Color| -> Element<'a, Message> {
        container(Space::new().height(5))
            .width(Length::FillPortion(anteil.max(1)))
            .style(move |_| iced::widget::container::Style {
                background: Some(farbe.into()),
                ..Default::default()
            })
            .into()
    };
    let mut leiste = row![];
    if sicher > 0 {
        leiste = leiste.push(teil(sicher, iced::Color::from_rgb8(0x7F, 0xA3, 0x93)));
    }
    if pruefen > 0 {
        leiste = leiste.push(teil(pruefen, stil::BERNSTEIN_GRUND));
    }
    container(leiste).width(Length::Fill).into()
}

fn feld<'a>(name: &'a str, wert: &'a str, f: QuellenFeld) -> Element<'a, Message> {
    column![
        klein(name),
        text_input("", wert)
            .on_input(move |w| Message::QuelleFeld(f, w))
            .on_submit(Message::QuelleSpeichern)
            .font(stil::SANS)
            .size(14)
            .padding([6, 10])
            .style(stil::feld),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

fn angabe<'a>(name: &'a str, wert: String) -> Element<'a, Message> {
    column![
        klein(name),
        t(if wert.is_empty() {
            "–".to_string()
        } else {
            wert
        })
    ]
    .spacing(2)
    .into()
}

/// Ab dieser Breite stehen Titel, Angaben und Knöpfe einer Quelle nebeneinander.
const KOPF_BREIT: f32 = 700.0;

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let quelle = responsive(move |platz| quelle(p, platz.width < KOPF_BREIT));
    vec![
        Teil::neu(
            Bereich::Liste,
            "liste",
            tr!("Quellen", "Sources"),
            LISTE,
            liste(p),
        ),
        Teil::mitte(tr!("Quelle", "Source"), quelle),
    ]
}

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    let mut liste = column![halbfett(
        trf!("{} Quellen", "{} sources", p.quellen.len()),
        15
    )]
    .spacing(8);
    for q in &p.quellen {
        let aktiv = Some(q.id) == p.quelle_gewaehlt;
        liste = liste.push(
            button(
                column![
                    row![
                        halbfett(q.titel.as_str(), 14).width(Length::Fill),
                        klein(zeitraum(q))
                    ]
                    .spacing(8),
                    text(trf!(
                        "{} Fundstellen, {} zu prüfen",
                        "{} source entries, {} need review",
                        q.fundstellen,
                        q.pruefen
                    ))
                    .size(13)
                    .font(stil::SANS)
                    .style(stil::text2),
                    fortschritt(q),
                ]
                .spacing(6),
            )
            .padding([12, 14])
            .width(Length::Fill)
            .style(stil::karten_knopf(aktiv))
            .on_press(Message::QuelleWaehlen(q.id)),
        );
    }
    scrollable(liste.padding(14))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Die gewählte Quelle mit ihren Fundstellen; `eng`: die Angaben stehen untereinander.
fn quelle(p: &ProjektTab, eng: bool) -> Element<'_, Message> {
    if let Some(e) = p.quelle_entwurf.as_ref().filter(|e| e.neu) {
        let formular = container(quelle_formular(e, &p.quellen, None))
            .padding([16, 18])
            .width(Length::Fill)
            .style(stil::karte);
        return container(formular)
            .padding([22, 28])
            .width(Length::Fill)
            .into();
    }
    let Some(q) = p.quellen.iter().find(|q| Some(q.id) == p.quelle_gewaehlt) else {
        return container(t(tr!("Noch keine Quellen. „Neue Quelle“ oben in der Werkzeugleiste legt die erste von Hand an, „Tabelle importieren“ bringt eine ganze Tabelle als Quelle ins Projekt.", "No sources yet. “New source” at the top of the toolbar creates the first one by hand, “Import table” brings a whole table into the project as a source."))).padding(32).into();
    };

    let kopf: Element<'_, Message> = match &p.quelle_entwurf {
        None => {
            let titel = column![
                halbfett(q.titel.as_str(), 24),
                text(trf!(
                    "{} Fundstellen, {} zu prüfen{}{}",
                    "{} source entries, {} need review{}{}",
                    q.fundstellen,
                    q.pruefen,
                    if q.aus_lesepult {
                        tr!(", aus dem Lesepult", ", from Lesepult")
                    } else if q.von_ki {
                        tr!(", von KI angelegt", ", created by AI")
                    } else {
                        ""
                    },
                    q.umgezogen.as_deref().map_or(String::new(), |z| {
                        let tag = z.split('T').next().unwrap_or(z);
                        trf!(
                            ". Seit {} im Lesepult",
                            ". In Lesepult since {}",
                            kern::lesepult::datum_anzeige(tag)
                        )
                    })
                ))
                .size(14)
                .font(stil::SANS)
                .style(stil::text2)
            ]
            .spacing(2);
            let angaben = column![
                row![
                    angabe(
                        tr!("Signatur", "Shelfmark"),
                        q.signatur.clone().unwrap_or_default()
                    ),
                    angabe(tr!("Zeitraum", "Period"), zeitraum(q))
                ]
                .spacing(28),
                row![
                    angabe(
                        tr!("Archiv", "Archive"),
                        q.archiv.clone().unwrap_or_default()
                    ),
                    angabe(
                        tr!("Bearbeitung", "Transcribed by"),
                        q.bearbeitung.clone().unwrap_or_default()
                    )
                ]
                .spacing(28),
                angabe(
                    tr!("Abschrift von", "Copy of"),
                    q.abschrift_von
                        .and_then(|o| p.quellen.iter().find(|x| x.id == o))
                        .map(|o| o.titel.clone())
                        .unwrap_or_default()
                ),
            ]
            .spacing(6);
            let bearbeiten = button(
                row![
                    symbol(pfad::STIFT, 14.0, stil::TINTE),
                    t(tr!("Angaben bearbeiten", "Edit details"))
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(stil::knopf)
            .on_press(Message::QuelleBearbeiten);
            let umziehen = (!q.aus_lesepult && q.fundstellen > 0).then(|| {
                button(t(if q.umgezogen.is_some() {
                    tr!("Noch einmal umziehen …", "Move again …")
                } else {
                    tr!("Ins Lesepult umziehen …", "Move to Lesepult …")
                }))
                .padding([6, 12])
                .style(stil::knopf)
                .on_press(Message::Lesepult(
                    crate::lesepult::Nachricht::Umziehen(q.id),
                ))
            });
            if eng {
                column![
                    titel,
                    angaben,
                    row![bearbeiten].push(umziehen).spacing(8).wrap()
                ]
                .spacing(14)
                .into()
            } else {
                row![
                    titel.width(Length::FillPortion(2)),
                    angaben.width(Length::FillPortion(3)),
                    column![bearbeiten]
                        .push(umziehen)
                        .spacing(8)
                        .align_x(Alignment::End),
                ]
                .spacing(24)
                .align_y(Alignment::Start)
                .into()
            }
        }
        Some(e) => quelle_formular(e, &p.quellen, Some(q.id)),
    };
    let kopf = container(kopf)
        .padding([16, 18])
        .width(Length::Fill)
        .style(stil::karte);
    fundstellen_teil(p, q, kopf, eng)
}

fn quelle_formular<'a>(
    e: &'a QuelleEntwurf,
    quellen: &'a [QuelleInfo],
    selbst: Option<i64>,
) -> Element<'a, Message> {
    let mut vorlagen = vec![Vorlage {
        id: None,
        titel: tr!("– keine Abschrift –", "– not a copy –").into(),
    }];
    vorlagen.extend(
        quellen
            .iter()
            .filter(|q| Some(q.id) != selbst)
            .map(|q| Vorlage {
                id: Some(q.id),
                titel: q.titel.clone(),
            }),
    );
    let gewaehlt = vorlagen.iter().find(|v| v.id == e.abschrift_von).cloned();
    let abschrift: Element<'a, Message> = if e.neu {
        iced::widget::Space::new().into()
    } else {
        column![
            klein(tr!(
                "Abschrift von (Zweitschrift einer anderen Quelle)",
                "Copy of (duplicate of another source)"
            )),
            iced::widget::pick_list(vorlagen, gewaehlt, |v: Vorlage| {
                Message::QuelleAbschrift(v.id)
            })
            .font(stil::SANS)
            .text_size(14)
            .padding([6, 10])
            .style(stil::auswahl)
            .width(Length::Fill),
        ]
        .spacing(3)
        .width(Length::Fill)
        .into()
    };
    column![
        halbfett(
            if e.neu {
                tr!("Neue Quelle", "New source")
            } else {
                tr!("Angaben bearbeiten", "Edit details")
            },
            18
        ),
        row![
            feld(tr!("Titel", "Title"), &e.titel, QuellenFeld::Titel),
            feld(
                tr!("Signatur", "Shelfmark"),
                &e.signatur,
                QuellenFeld::Signatur
            ),
            feld(tr!("Archiv", "Archive"), &e.archiv, QuellenFeld::Archiv)
        ]
        .spacing(12),
        row![
            feld(tr!("Von", "From"), &e.von, QuellenFeld::Von),
            feld(tr!("Bis", "To"), &e.bis, QuellenFeld::Bis),
            feld(
                tr!("Bearbeitung", "Transcribed by"),
                &e.bearbeitung,
                QuellenFeld::Bearbeitung
            )
        ]
        .spacing(12),
        abschrift,
        row![
            Space::new().width(Length::Fill),
            button(t(tr!("Abbrechen", "Cancel")))
                .padding([6, 14])
                .style(stil::knopf)
                .on_press(Message::QuelleAbbrechen),
            button(t(tr!("Speichern", "Save")))
                .padding([6, 14])
                .style(stil::knopf_primaer)
                .on_press(Message::QuelleSpeichern),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .into()
}

fn fundstellen_teil<'a>(
    p: &'a ProjektTab,
    q: &'a QuelleInfo,
    kopf: iced::widget::Container<'a, Message>,
    eng: bool,
) -> Element<'a, Message> {
    let spalten = |a: Element<'static, Message>,
                   b: Element<'static, Message>,
                   c: Element<'static, Message>,
                   d: Element<'static, Message>,
                   e: Element<'static, Message>| {
        row![
            container(a).width(Length::FillPortion(3)),
            container(b).width(Length::FillPortion(1)),
            container(c).width(Length::FillPortion(2)),
            container(d).width(Length::FillPortion(6)),
            // „sicher“ mit Haken darf nicht umbrechen oder überstehen.
            container(e).width(if eng {
                Length::Fixed(76.0)
            } else {
                Length::FillPortion(1)
            }),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
    };
    let mut tabelle = column![
        spalten(
            klein(tr!("Fundstelle", "Source entry")).into(),
            klein(tr!("Haus", "House")).into(),
            klein(tr!("Zeilen", "Lines")).into(),
            klein(if p.fundstellen.iter().any(|f| !f.zaehlt) {
                tr!(
                    "Genannte in der Reihenfolge der Quelle",
                    "Persons named, in the order of the source"
                )
            } else {
                tr!(
                    "Besitzer in der Reihenfolge der Quelle",
                    "Owners in the order of the source"
                )
            })
            .into(),
            klein(tr!("Status", "Status")).into()
        )
        .padding([8, 12])
    ];
    for f in &p.fundstellen {
        let haus: Element<'static, Message> = match &f.haus {
            Some(nr) => button(
                text(nr.clone())
                    .size(13)
                    .font(stil::SANS)
                    .style(|_| text::Style {
                        color: Some(stil::BLAU),
                    }),
            )
            .padding(0)
            .style(stil::flach)
            .on_press(Message::HausOeffnen(nr.clone()))
            .into(),
            None => klein("–").into(),
        };
        let status: Element<'static, Message> = if f.aus_lesepult {
            crate::ki::marke(f.pruefstand, false)
                .filter(|_| f.pruefstand.ki_offen())
                .unwrap_or_else(|| crate::lesepult::marke(!f.pruefstand.zaehlt()))
        } else if let Some(m) = crate::ki::marke(f.pruefstand, f.von_ki) {
            m
        } else {
            row![
                symbol(pfad::HAKEN, 13.0, stil::GRUEN),
                text(tr!("sicher", "certain"))
                    .size(12)
                    .font(stil::SANS)
                    .style(|_| text::Style {
                        color: Some(stil::GRUEN)
                    })
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        };
        let markiert = p.fundstelle_markiert == Some(f.id);
        let ki = p
            .ki_taetigkeit
            .as_ref()
            .is_some_and(|k| k.ist_fundstelle(f.id));
        tabelle = tabelle.push(ui::linie()).push(
            container(
                spalten(
                    button(
                        text(f.angabe.clone())
                            .size(13)
                            .font(stil::SANS_MITTEL)
                            .style(|_| text::Style {
                                color: Some(stil::BLAU),
                            }),
                    )
                    .padding(0)
                    .style(stil::flach)
                    .on_press(Message::FundstelleBearbeiten(f.id))
                    .into(),
                    haus,
                    klein(
                        f.zeilen
                            .map(|(a, b)| trf!("Z. {a}–{b}", "ll. {a}–{b}"))
                            .unwrap_or_default(),
                    )
                    .into(),
                    text(f.besitzer.clone())
                        .size(13)
                        .font(stil::SANS)
                        .style(stil::text2)
                        .into(),
                    status,
                )
                .padding([7, 12]),
            )
            .style(move |th| {
                if ki {
                    iced::widget::container::Style {
                        background: Some(stil::VIOLETT_GRUND.into()),
                        border: stil::rand(stil::VIOLETT, 1.0, 4.0),
                        ..Default::default()
                    }
                } else if markiert {
                    stil::markiert(th)
                } else {
                    iced::widget::container::Style::default()
                }
            }),
        );
    }
    let fundstellen = container(column![
        row![
            halbfett(tr!("Fundstellen", "Source entries"), 16),
            button(
                text(trf!("Alle {}", "All {}", q.fundstellen))
                    .size(13)
                    .font(stil::SANS)
            )
            .padding([4, 10])
            .style(stil::filter(!p.fundstellen_nur_pruefen))
            .on_press(Message::FundstellenFilter(false)),
            button(
                text(trf!("Zu prüfen {}", "Needs review {}", q.pruefen))
                    .size(13)
                    .font(stil::SANS)
            )
            .padding([4, 10])
            .style(stil::filter(p.fundstellen_nur_pruefen))
            .on_press(Message::FundstellenFilter(true)),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([12, 16]),
        ui::linie(),
        tabelle,
    ])
    .style(stil::karte);

    scrollable(column![kopf, fundstellen].spacing(16).padding([22, 28]))
        .id(crate::original::FUNDSTELLEN_ID)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
