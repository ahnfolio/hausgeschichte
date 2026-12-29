//! Workspace Prüfen: ein Prüfgrund nach dem anderen, Originaltext mit markierter Zeile.

use iced::widget::{
    Space, button, column, container, responsive, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use kern::{FundstelleDetail, NennungDetail};

use crate::anzeige;
use crate::app::{App, KiAuswahl, Message, ProjektTab};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

/// Text, auf den sich ein Prüfgrund bezieht: der Teil in „…“, sonst der Teil nach „: “.
fn bezug(grund: &str) -> Option<&str> {
    if let (Some(a), Some(b)) = (grund.find('„'), grund.rfind('“')) {
        let start = a + '„'.len_utf8();
        if start < b {
            return Some(&grund[start..b]);
        }
    }
    grund
        .split_once(": ")
        .map(|(_, rest)| rest.trim())
        .filter(|r| !r.is_empty())
}

/// Index der ersten Zeile im Originaltext, auf die sich der Prüfgrund bezieht.
pub fn pruefgrund_zeile(original: &[String], grund: &str) -> Option<usize> {
    let gesucht = bezug(grund)?;
    original.iter().position(|z| z.contains(gesucht))
}

fn ueberschrift(grund: &str) -> &str {
    let ohne_klammer = grund.split(" („").next().unwrap_or(grund);
    ohne_klammer.split(": ").next().unwrap_or(ohne_klammer)
}

/// Verarbeitet die Nachrichten des Workspace Prüfen.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut fehler: Option<String> = None;
    match m {
        Message::PruefenQuelle(q) => {
            p.pruef_quelle = q;
            p.pruef_ki = None;
            p.pruef_pos = 0;
        }
        Message::PruefenGehe(i) => p.pruef_pos = i,
        Message::PruefenWeiter => {
            if p.pruef_pos + 1 < p.pruef_liste.len() {
                p.pruef_pos += 1;
            }
        }
        Message::PruefenZurueck => p.pruef_pos = p.pruef_pos.saturating_sub(1),
        Message::GrundWeiter => {
            let n = p.pruef_aktuell.as_ref().map_or(0, |f| f.pruefgruende.len());
            if p.grund_pos + 1 < n {
                p.grund_pos += 1;
            }
            return;
        }
        Message::GrundZurueck => {
            p.grund_pos = p.grund_pos.saturating_sub(1);
            return;
        }
        Message::AlsGeprueft => {
            if let Some(id) = p.pruef_aktuell.as_ref().map(|f| f.id)
                && let Err(e) = p.aendern(tr!("Als geprüft markieren", "Mark as reviewed"), |pr| {
                    pr.als_geprueft(id)
                })
            {
                fehler = Some(e.to_string());
            }
        }
        Message::NameFeld {
            person,
            vorname,
            nachname,
        } => {
            p.namen_entwurf.insert(person, (vorname, nachname));
            return;
        }
        Message::NameSpeichern(person) => {
            if let Some((vor, nach)) = p.namen_entwurf.get(&person).cloned() {
                match p.aendern(tr!("Name ändern", "Change name"), |pr| {
                    pr.person_umbenennen(person, &vor, &nach)
                }) {
                    Ok(()) => {
                        p.namen_entwurf.remove(&person);
                    }
                    Err(e) => fehler = Some(e.to_string()),
                }
            }
        }
        Message::Vertauschen(person) => {
            let n = p
                .pruef_aktuell
                .as_ref()
                .and_then(|f| f.nennungen.iter().find(|n| n.person_id == person))
                .cloned();
            if let Some(n) = n {
                if let Err(e) = p.aendern(
                    tr!("Vor- und Nachname vertauschen", "Swap first and last name"),
                    |pr| pr.person_umbenennen(person, &n.nachname, &n.vorname),
                ) {
                    fehler = Some(e);
                }
                p.namen_entwurf.remove(&person);
            }
        }
        _ => return,
    }
    if let Err(e) = p.neu_laden() {
        fehler = Some(e.to_string());
    }
    if let Some(f) = fehler {
        app.melden(f, true);
    }
}

/// Filter der Prüfliste nach Quelle („Alle“ und je Quelle mit offenen Fundstellen).
pub fn quellen_filter(p: &ProjektTab) -> Element<'_, Message> {
    let alle = p.quellen.iter().map(|q| q.pruefen).sum::<u64>();
    let ki = p
        .pruef_ki
        .filter(|_| p.pruef_art == crate::app::PruefArt::Fundstellen);
    let mut filter = row![
        button(
            text(trf!("Alle {alle}", "All {alle}"))
                .size(13)
                .font(stil::SANS)
        )
        .padding([4, 10])
        .style(stil::filter(p.pruef_quelle.is_none() && ki.is_none()))
        .on_press(Message::PruefenQuelle(None))
    ]
    .spacing(6);
    if let Some(auswahl) = ki {
        let n = p.pruef_liste.len();
        let (name, m) = match auswahl {
            KiAuswahl::Durchgang(d) => (
                trf!("KI, Durchgang {d}: {n}", "AI, pass {d}: {n}"),
                Message::KiDurchgangPruefen(d),
            ),
            KiAuswahl::Lesepult => (
                trf!("KI im Lesepult: {n}", "AI in Lesepult: {n}"),
                Message::KiLesepultPruefen,
            ),
        };
        filter = filter.push(
            button(text(name).size(13).font(stil::SANS))
                .padding([4, 10])
                .style(stil::filter(true))
                .on_press(m),
        );
    }
    for q in p.quellen.iter().filter(|q| q.pruefen > 0) {
        let name = q.signatur.clone().unwrap_or_else(|| q.titel.clone());
        filter = filter.push(
            button(
                text(format!("{name} {}", q.pruefen))
                    .size(13)
                    .font(stil::SANS),
            )
            .padding([4, 10])
            .style(stil::filter(p.pruef_quelle == Some(q.id)))
            .on_press(Message::PruefenQuelle(Some(q.id))),
        );
    }
    filter.wrap().vertical_spacing(6).into()
}

/// Breite der Liste links, wenn genug Platz ist.
const SEITE_BREIT: f32 = 300.0;

/// Breite der Liste links in einem Bereich mit `breite` Punkten.
pub(crate) fn seite_breite(breite: f32) -> f32 {
    (breite * 0.28).clamp(220.0, SEITE_BREIT)
}

fn warteschlange(p: &ProjektTab, breite: f32) -> Element<'_, Message> {
    let mut liste = column![];
    for (i, k) in p.pruef_liste.iter().enumerate() {
        let erster = k
            .gruende
            .first()
            .map(|g| anzeige::pruefgrund(ueberschrift(g)))
            .unwrap_or_default();
        let weitere = if k.gruende.len() > 1 {
            trf!(" und {} weitere", " and {} more", k.gruende.len() - 1)
        } else {
            String::new()
        };
        liste = liste.push(
            button(
                column![
                    halbfett(k.angabe.as_str(), 14),
                    text(format!("{erster}{weitere}"))
                        .size(13)
                        .font(stil::SANS)
                        .style(stil::bernstein)
                ]
                .spacing(2),
            )
            .padding([10, 14])
            .width(Length::Fill)
            .style(stil::zeile(i == p.pruef_pos))
            .on_press(Message::PruefenGehe(i)),
        );
        liste = liste.push(ui::linie());
    }
    container(column![
        container(crate::namen::umschalter(p)).padding([12, 12]),
        ui::linie(),
        container(quellen_filter(p)).padding(12),
        ui::linie(),
        scrollable(liste).height(Length::Fill)
    ])
    .width(breite)
    .height(Length::Fill)
    .style(stil::grund_hell)
    .into()
}

fn originaltext<'a>(f: &'a FundstelleDetail, jetzt: Option<usize>) -> Element<'a, Message> {
    let offen: Vec<usize> = f
        .pruefgruende
        .iter()
        .filter_map(|g| pruefgrund_zeile(&f.original, g))
        .collect();
    let mut zeilen = column![];
    for (i, z) in f.original.iter().enumerate() {
        let marke: Element<'_, Message> = if offen.contains(&i) {
            container(Space::new().width(7).height(7))
                .style(|_| iced::widget::container::Style {
                    background: Some(stil::BERNSTEIN_PUNKT.into()),
                    border: stil::rand(stil::BERNSTEIN_PUNKT, 0.0, 4.0),
                    ..Default::default()
                })
                .into()
        } else {
            Space::new().width(7).into()
        };
        let zeile = container(
            row![
                marke,
                ui::mono(z.replace('\t', "   ")).wrapping(text::Wrapping::None)
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([4, 10]);
        zeilen = zeilen.push(if jetzt == Some(i) {
            zeile.style(stil::markiert)
        } else {
            zeile
        });
    }
    container(scrollable(zeilen).direction(scrollable::Direction::Both {
        vertical: scrollable::Scrollbar::new().width(4).scroller_width(4),
        horizontal: scrollable::Scrollbar::new().width(4).scroller_width(4),
    }))
    .style(stil::karte)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn name_felder<'a>(p: &'a ProjektTab, n: &'a NennungDetail) -> Element<'a, Message> {
    let (vor, nach) = p
        .namen_entwurf
        .get(&n.person_id)
        .cloned()
        .unwrap_or_else(|| (n.vorname.clone(), n.nachname.clone()));
    let person = n.person_id;
    let (v2, n2) = (vor.clone(), nach.clone());
    let geaendert = p.namen_entwurf.contains_key(&person);
    row![
        text_input(tr!("Vorname", "First name"), &vor)
            .on_input(move |v| Message::NameFeld {
                person,
                vorname: v,
                nachname: n2.clone()
            })
            .font(stil::SANS)
            .size(14)
            .padding([6, 8])
            .style(stil::feld),
        text_input(tr!("Nachname", "Last name"), &nach)
            .on_input(move |x| Message::NameFeld {
                person,
                vorname: v2.clone(),
                nachname: x
            })
            .on_submit(Message::NameSpeichern(person))
            .font(stil::SANS)
            .size(14)
            .padding([6, 8])
            .style(stil::feld),
        button(t(tr!("Speichern", "Save")))
            .padding([6, 10])
            .style(stil::knopf)
            .on_press_maybe(geaendert.then_some(Message::NameSpeichern(person))),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn grund_karte<'a>(
    p: &'a ProjektTab,
    f: &'a FundstelleDetail,
    breite: f32,
) -> Element<'a, Message> {
    let n = f.pruefgruende.len();
    let grund = f
        .pruefgruende
        .get(p.grund_pos)
        .map(String::as_str)
        .unwrap_or("");
    let zeile = pruefgrund_zeile(&f.original, grund);
    let kopf = row![
        text(trf!(
            "Prüfgrund {} von {}",
            "Reason {} of {}",
            p.grund_pos + 1,
            n
        ))
        .size(13)
        .font(stil::SANS_HALBFETT)
        .style(stil::bernstein)
        .width(Length::Fill),
        button(symbol(pfad::ZURUECK, 16.0, stil::TEXT2))
            .padding(6)
            .style(stil::flach)
            .on_press_maybe((p.grund_pos > 0).then_some(Message::GrundZurueck)),
        button(symbol(pfad::WEITER, 16.0, stil::TEXT2))
            .padding(6)
            .style(stil::flach)
            .on_press_maybe((p.grund_pos + 1 < n).then_some(Message::GrundWeiter)),
    ]
    .align_y(Alignment::Center);

    let mut inhalt = column![halbfett(anzeige::pruefgrund(ueberschrift(grund)), 19)].spacing(12);
    if let Some(i) = zeile {
        inhalt = inhalt.push(klein(trf!(
            "{}. Zeile dieser Fundstelle",
            "Line {} of this source entry",
            i + 1
        )));
        inhalt = inhalt.push(
            container(ui::mono(f.original[i].trim().replace('\t', "   ")))
                .padding([10, 12])
                .width(Length::Fill)
                .style(stil::markiert),
        );
    }
    inhalt = inhalt.push(
        text(anzeige::pruefgrund(grund))
            .size(13)
            .font(stil::SANS)
            .style(stil::text2),
    );
    inhalt = inhalt.push(klein(if f.pruefstand.zaehlt() {
        tr!(
            "Zählt schon. Mit dem Original vergleichen und bestätigen oder berichtigen.",
            "Already counts. Compare it with the original and confirm or correct it."
        )
    } else {
        tr!(
            "Zählt erst, wenn du es geprüft hast.",
            "Only counts once you have reviewed it."
        )
    }));

    // „Vertauschen“ bei vermutlich vertauschten Namen
    if grund.starts_with(kern::pruefarten::ART_VERTAUSCHT)
        && let Some(nn) = bezug(grund).and_then(|b| {
            f.nennungen
                .iter()
                .find(|x| x.name_original.as_deref() == Some(b))
        })
    {
        {
            inhalt = inhalt.push(
                column![
                    halbfett(tr!("Vorschlag", "Suggestion"), 14),
                    text(trf!(
                        "Vorname „{}“, Nachname „{}“",
                        "First name “{}”, last name “{}”",
                        nn.nachname,
                        nn.vorname
                    ))
                    .size(14)
                    .font(stil::SANS),
                    button(t(tr!("Vorschlag übernehmen", "Accept suggestion")))
                        .padding([7, 14])
                        .style(stil::knopf_primaer)
                        .on_press(Message::Vertauschen(nn.person_id)),
                ]
                .spacing(6),
            );
        }
    }

    let mut personen = column![halbfett(
        tr!("Personen dieser Fundstelle", "Persons in this source entry"),
        14
    )]
    .spacing(8);
    let mut gesehen = Vec::new();
    for nn in f
        .nennungen
        .iter()
        .filter(|x| x.rolle == "Besitzer" || x.rolle == "Urkunde" || x.rolle == "Attest")
    {
        if gesehen.contains(&nn.person_id) {
            continue;
        }
        gesehen.push(nn.person_id);
        personen = personen.push(
            column![
                klein(nn.name_original.clone().unwrap_or_default()),
                name_felder(p, nn)
            ]
            .spacing(3),
        );
    }
    if gesehen.is_empty() {
        personen = personen.push(klein(tr!("Keine Personen genannt.", "No persons named.")));
    }

    let fuss = column![
        button(
            row![t(tr!(
                "Als geprüft markieren und weiter",
                "Mark as reviewed and continue"
            ))]
            .align_y(Alignment::Center)
        )
        .padding([8, 14])
        .width(Length::Fill)
        .style(stil::knopf_primaer)
        .on_press(Message::AlsGeprueft),
        button(
            row![
                symbol(pfad::STIFT, 14.0, stil::TINTE),
                t(tr!("Fundstelle berichtigen …", "Correct source entry …"))
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        )
        .padding([7, 12])
        .width(Length::Fill)
        .style(stil::knopf)
        .on_press(Message::PruefenBerichtigen),
        row![
            button(
                row![
                    symbol(pfad::ZURUECK, 14.0, stil::TINTE),
                    t(tr!("Zurück", "Back"))
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .padding([7, 12])
            .width(Length::Fill)
            .style(stil::knopf)
            .on_press_maybe((p.pruef_pos > 0).then_some(Message::PruefenZurueck)),
            button(t(tr!("Überspringen", "Skip")))
                .padding([7, 12])
                .width(Length::Fill)
                .style(stil::knopf)
                .on_press_maybe(
                    (p.pruef_pos + 1 < p.pruef_liste.len()).then_some(Message::PruefenWeiter)
                ),
        ]
        .spacing(8),
        klein(tr!(
            "Der Prüfgrund bleibt als Vermerk gespeichert.",
            "The reason for review is kept as a note."
        )),
    ]
    .spacing(8);

    container(column![
        container(kopf).padding([12, 18]),
        ui::linie(),
        scrollable(
            column![inhalt, ui::linie(), personen]
                .spacing(16)
                .padding([16, 18])
        )
        .height(Length::Fill),
        ui::linie(),
        container(fuss).padding([14, 18]),
    ])
    .width(breite)
    .height(Length::Fill)
    .style(stil::weiss)
    .into()
}

pub fn ansicht(p: &ProjektTab) -> Element<'_, Message> {
    match p.pruef_art {
        crate::app::PruefArt::Namen => return crate::namen::ansicht(p),
        crate::app::PruefArt::Arten => return crate::pruefarten::ansicht(p),
        crate::app::PruefArt::Personen => return crate::personen::ansicht(p),
        crate::app::PruefArt::Regeln => return crate::regeln::ansicht(p),
        crate::app::PruefArt::Ki => return crate::ki::ansicht(p),
        crate::app::PruefArt::Familien => return crate::familien::ansicht(p),
        crate::app::PruefArt::Lesepult => return crate::lesepult::ansicht(p),
        crate::app::PruefArt::Fundstellen => {}
    }
    let Some(f) = &p.pruef_aktuell else {
        return row![
            warteschlange(p, SEITE_BREIT),
            ui::trenner(10000.0),
            container(
                column![
                    halbfett(tr!("Nichts zu prüfen", "Nothing to review"), 22),
                    t(tr!(
                        "Alle Fundstellen dieser Auswahl sind geprüft.",
                        "All source entries in this selection have been reviewed."
                    ))
                ]
                .spacing(6)
            )
            .padding(40),
        ]
        .into();
    };
    // Schmale Fenster: Die Seiten geben Platz ab, damit die Mitte lesbar bleibt.
    responsive(move |platz| fundstelle(p, f, platz.width)).into()
}

fn fundstelle<'a>(p: &'a ProjektTab, f: &'a FundstelleDetail, breite: f32) -> Element<'a, Message> {
    let jetzt = f
        .pruefgruende
        .get(p.grund_pos)
        .and_then(|g| pruefgrund_zeile(&f.original, g));
    let mitte = column![
        column![
            klein(trf!(
                "Fundstelle {} von {}",
                "Source entry {} of {}",
                p.pruef_pos + 1,
                p.pruef_liste.len()
            )),
            row![
                halbfett(format!("{}, {}", f.quelle_titel, f.angabe), 22),
                f.lesepult
                    .as_ref()
                    .map(|_| crate::lesepult::marke(f.lesepult_offen())),
                crate::ki::marke(f.pruefstand, f.von_ki),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text(trf!(
                "{}{}. Der Punkt am Rand markiert Zeilen mit offenem Prüfgrund.",
                "{}{}. The dot at the edge marks lines with an open reason for review.",
                f.haus
                    .as_ref()
                    .map(|h| trf!("Haus {h}, ", "House {h}, "))
                    .unwrap_or_default(),
                f.zeilen
                    .map(|(a, b)| trf!(
                        "Zeilen {a}–{b} der Abschrift",
                        "Lines {a}–{b} of the transcript"
                    ))
                    .unwrap_or_else(|| tr!("ohne Zeilenangabe", "no line number").into())
            ))
            .size(13)
            .font(stil::SANS)
            .style(stil::gedaempft),
        ]
        .spacing(2),
        originaltext(f, jetzt),
    ]
    .spacing(12)
    .padding([20, 24])
    .width(Length::Fill);
    row![
        warteschlange(p, seite_breite(breite)),
        ui::trenner(10000.0),
        mitte,
        ui::trenner(10000.0),
        grund_karte(p, f, (breite * 0.4).clamp(320.0, 420.0))
    ]
    .into()
}
