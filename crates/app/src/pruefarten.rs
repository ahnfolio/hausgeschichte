//! Prüfen › Nach Art: die offenen Prüfgründe nach Art gruppiert. Eine Regel erledigt alle
//! Fälle einer Untergruppe (oder der ganzen Art) auf einmal; Strg+Z nimmt sie zurück.

use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kern::pruefarten::{ART_GENITIV, ART_VERTAUSCHT, ART_ZEILE};
use kern::{PruefFall, PruefRegel, Pruefgruppe};

use crate::anordnung::{Bereich, Breite, Teil};
use crate::anzeige;
use crate::app::{App, Message, ProjektTab};
use crate::stil;
use crate::ui::{self, halbfett, klein, pfad, symbol, t};

/// Verarbeitet die Nachrichten von „Nach Art“.
pub fn update(app: &mut App, m: Message) {
    let Some(p) = app.projekt_mut() else { return };
    let mut meldung: Option<(String, bool)> = None;
    match m {
        Message::ArtWaehlen(art) => {
            p.arten_art = Some(art);
            p.arten_detail = None;
        }
        Message::ArtDetailWaehlen(detail) => p.arten_detail = detail,
        Message::ArtRegel { detail, regel } => {
            if let Some(art) = p.arten_art.clone() {
                meldung = Some(
                    match p
                        .projekt
                        .pruef_faelle(&art, detail.as_deref(), p.pruef_quelle)
                    {
                        Ok(faelle) => {
                            let ids: Vec<i64> = faelle.iter().map(|f| f.id).collect();
                            anwenden(p, &ids, &art, detail.as_deref(), regel)
                        }
                        Err(e) => (e.to_string(), true),
                    },
                );
            }
        }
        Message::ArtFallRegel(id, regel) => {
            if let Some(art) = p.arten_art.clone() {
                let detail = p.arten_detail.clone();
                meldung = Some(anwenden(p, &[id], &art, detail.as_deref(), regel));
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

fn fundstellen(n: usize) -> String {
    if n == 1 {
        tr!("1 Fundstelle", "1 source entry").into()
    } else {
        trf!("{n} Fundstellen", "{n} source entries")
    }
}

/// Wendet die Regel als ein Schritt im Verlauf an; gibt die Meldung zurück.
fn anwenden(
    p: &mut ProjektTab,
    ids: &[i64],
    art: &str,
    detail: Option<&str>,
    regel: PruefRegel,
) -> (String, bool) {
    let was = trf!("Prüfgründe: {}", "Reasons for review: {}", regel.name());
    match p.aendern(&was, |pr| pr.pruefgrund_erledigen(ids, art, detail, regel)) {
        Ok(n) => {
            let mut text = trf!(
                "{} geprüft ({}).",
                "{} reviewed ({}).",
                fundstellen(n),
                regel.name()
            );
            if n < ids.len() {
                text.push_str(&trf!(
                    " Bei {} ließ sich die Person nicht finden; sie bleiben offen.",
                    " In {} the person could not be found; they stay open.",
                    fundstellen(ids.len() - n)
                ));
            }
            text.push_str(tr!(" Strg+Z nimmt es zurück.", " Ctrl+Z undoes it."));
            (text, false)
        }
        Err(e) => (e, true),
    }
}

/// Was die Regeln einer Art tun, in einem Satz.
fn erklaerung(art: &str) -> &'static str {
    match art {
        ART_ZEILE => {
            tr!(
                "Zeilen der Quelle, die der Import keinem Feld zuordnen konnte. „Regel anwenden“ deutet die Zeile nach der passenden Zuordnungsregel (Prüfen › Regeln), etwa „und“ als gemeinsame Besitzer; „Als Bemerkung übernehmen“ hängt die Zeile an die Bemerkung der Fundstelle; „Deutung bestätigen“ lässt sie nur im Originaltext stehen.",
                "Lines of the source that the import could not assign to any field. “Apply rule” interprets the line using the matching assignment rule (Review › Rules), for example “und” as joint owners; “Take over as remark” appends the line to the remark of the source entry; “Confirm interpretation” leaves it in the original text only."
            )
        }
        ART_GENITIV => {
            tr!(
                "Ein Nachname auf -s kann ein Genitiv sein („Klaus Reins Haus“ = Klaus Rein). „-s entfernen“ berichtigt den Nachnamen der Person; „Belassen“ lässt ihn, wie er ist (Haas, Kraus, Fuchs …).",
                "A last name ending in -s can be a German genitive (“Klaus Reins Haus” = the house of Klaus Rein). “Remove -s” corrects the person’s last name; “Leave” keeps it as it is (Haas, Kraus, Fuchs …)."
            )
        }
        ART_VERTAUSCHT => {
            tr!(
                "Der Nachname ist ein bekannter Vorname. „Tauschen“ macht den Vornamen zum Nachnamen und umgekehrt, für alle Nennungen der Person; „Belassen“ lässt die Namen, wie sie sind.",
                "The last name is a known first name. “Swap” turns the first name into the last name and vice versa, for all mentions of the person; “Leave” keeps the names as they are."
            )
        }
        _ => tr!(
            "„Deutung bestätigen“ übernimmt, was der Import gelesen hat, und erledigt den Grund.",
            "“Confirm interpretation” accepts what the import read and settles the reason."
        ),
    }
}

fn regel_knoepfe<'a>(g: &Pruefgruppe, detail: Option<&str>, n: usize) -> Element<'a, Message> {
    let mut knoepfe = row![].spacing(6);
    for (i, regel) in g.regeln(detail).iter().enumerate() {
        knoepfe = knoepfe.push(
            button(
                text(format!("{} ({n})", regel.knopf()))
                    .size(13)
                    .font(stil::SANS),
            )
            .padding([4, 10])
            .style(if i == 0 {
                stil::knopf_primaer
            } else {
                stil::knopf
            })
            .on_press(Message::ArtRegel {
                detail: detail.map(String::from),
                regel: *regel,
            }),
        );
    }
    knoepfe.wrap().vertical_spacing(6).into()
}

fn arten_liste(p: &ProjektTab) -> Element<'_, Message> {
    let mut liste = column![];
    for g in &p.pruef_gruppen {
        let aktiv = p.arten_art.as_deref() == Some(g.art.as_str());
        let regeln: Vec<&str> = g.regeln(None).iter().map(|r| r.knopf()).collect();
        liste = liste
            .push(
                button(
                    column![
                        row![
                            halbfett(anzeige::pruefgrund(&g.art), 14).width(Length::Fill),
                            text(g.anzahl.to_string())
                                .size(13)
                                .font(stil::SANS_HALBFETT)
                                .style(stil::bernstein),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        klein(regeln.join(" · ")),
                    ]
                    .spacing(2),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(stil::zeile(aktiv))
                .on_press(Message::ArtWaehlen(g.art.clone())),
            )
            .push(ui::linie());
    }
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        container(crate::pruefen::quellen_filter(p)).padding(12),
        ui::linie(),
        scrollable(liste).height(Length::Fill)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Eine Untergruppe (oder „alle Fälle“) als Karte: wählbar, mit den Regel-Knöpfen.
fn untergruppe<'a>(
    p: &ProjektTab,
    g: &'a Pruefgruppe,
    detail: Option<&'a str>,
    titel: String,
    anzahl: usize,
    unterzeile: String,
) -> Element<'a, Message> {
    let aktiv = p.arten_detail.as_deref() == detail;
    container(
        column![
            button(
                column![
                    row![
                        halbfett(titel, 14).width(Length::Fill),
                        klein(fundstellen(anzahl)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    text(unterzeile)
                        .size(13)
                        .font(stil::SANS)
                        .style(stil::text2),
                ]
                .spacing(2),
            )
            .padding([4, 6])
            .width(Length::Fill)
            .style(stil::flach)
            .on_press(Message::ArtDetailWaehlen(detail.map(String::from))),
            container(regel_knoepfe(g, detail, anzahl)).padding([0, 6]),
        ]
        .spacing(6),
    )
    .padding([8, 8])
    .width(Length::Fill)
    .style(stil::auswahl_karte(aktiv))
    .into()
}

fn mitte<'a>(p: &'a ProjektTab, g: &'a Pruefgruppe) -> Element<'a, Message> {
    let mut karten = column![].spacing(8);
    let mehrere = g.untergruppen.len() > 1;
    if mehrere {
        karten = karten.push(untergruppe(
            p,
            g,
            None,
            tr!("Alle Fälle dieser Art", "All cases of this kind").into(),
            g.anzahl,
            trf!("{} Untergruppen", "{} subgroups", g.untergruppen.len()),
        ));
    }
    for u in &g.untergruppen {
        let titel = match (&u.detail, mehrere) {
            (Some(d), _) => d.clone(),
            (None, true) => tr!("ohne Einzelheit", "no detail").into(),
            (None, false) => tr!("Alle Fälle dieser Art", "All cases of this kind").into(),
        };
        let mut unterzeile = trf!("z. B. {}", "e.g. {}", u.beispiele.join(" · "));
        if let Some(b) = u.regel {
            unterzeile = trf!(
                "Zuordnungsregel: {} · {unterzeile}",
                "Assignment rule: {} · {unterzeile}",
                b.name()
            );
        }
        karten = karten.push(untergruppe(
            p,
            g,
            u.detail.as_deref(),
            titel,
            u.anzahl,
            unterzeile,
        ));
    }
    column![
        column![
            klein(trf!(
                "{} · {} Untergruppe{}",
                "{} · {} subgroup{}",
                fundstellen(g.anzahl),
                g.untergruppen.len(),
                if g.untergruppen.len() == 1 {
                    ""
                } else {
                    tr!("n", "s")
                }
            )),
            halbfett(anzeige::pruefgrund(&g.art), 22),
            text(erklaerung(&g.art))
                .size(13)
                .font(stil::SANS)
                .style(stil::text2),
            klein(tr!(
                "Jede Entscheidung steht danach in den Notizen der Fundstelle.",
                "Every decision is then recorded in the notes of the source entry."
            )),
        ]
        .spacing(4)
        .padding([20, 24]),
        ui::linie(),
        scrollable(karten.padding([16, 24])).height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn fall<'a>(g: &Pruefgruppe, f: &'a PruefFall) -> Element<'a, Message> {
    let mut kopf = row![halbfett(format!("{}, {}", f.quelle, f.angabe), 14).width(Length::Fill)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(h) = &f.haus {
        kopf = kopf.push(klein(trf!("Haus {h}", "House {h}")));
    }
    let mut inhalt = column![
        kopf,
        text(anzeige::pruefgrund(&f.grund))
            .size(13)
            .font(stil::SANS)
            .style(stil::bernstein),
    ]
    .spacing(6);
    if let Some(z) = &f.originalzeile {
        inhalt = inhalt.push(
            container(ui::mono(z.trim().replace('\t', "   ")))
                .padding([6, 10])
                .width(Length::Fill)
                .style(stil::markiert),
        );
    }
    let mut fuss = row![].spacing(6).align_y(Alignment::Center);
    let detail = kern::pruefgrund_zerlegen(f.grund.split("; ").next().unwrap_or("")).detail;
    for regel in g.regeln(detail.as_deref()).iter() {
        fuss = fuss.push(
            button(text(regel.knopf()).size(13).font(stil::SANS))
                .padding([4, 10])
                .style(stil::knopf)
                .on_press(Message::ArtFallRegel(f.id, *regel)),
        );
    }
    fuss = fuss.push(
        button(
            row![
                symbol(pfad::STIFT, 13.0, stil::TINTE),
                text(tr!("Fundstelle berichtigen …", "Correct source entry …"))
                    .size(13)
                    .font(stil::SANS)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(stil::knopf)
        .on_press(Message::FundstelleBerichtigen(f.id)),
    );
    if f.weitere > 0 {
        fuss = fuss.push(Space::new().width(Length::Fill));
        fuss = fuss.push(klein(match f.weitere {
            1 => tr!("1 weiterer Prüfgrund", "1 more reason for review").to_string(),
            n => trf!("{n} weitere Prüfgründe", "{n} more reasons for review"),
        }));
    }
    column![inhalt, fuss.wrap().vertical_spacing(6)]
        .spacing(8)
        .padding([12, 18])
        .into()
}

fn faelle<'a>(p: &'a ProjektTab, g: &'a Pruefgruppe) -> Element<'a, Message> {
    let titel = match p.arten_detail.as_deref() {
        Some(d) => trf!("„{d}“", "“{d}”"),
        None => tr!("Alle Fälle dieser Art", "All cases of this kind").into(),
    };
    let mut liste = column![];
    for f in &p.arten_faelle {
        liste = liste.push(fall(g, f)).push(ui::linie());
    }
    container(column![
        column![
            klein(tr!("Fälle", "Cases")),
            row![
                halbfett(titel, 17).width(Length::Fill),
                klein(fundstellen(p.arten_faelle.len())),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
        .padding([16, 18]),
        ui::linie(),
        scrollable(liste).height(Length::Fill),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(stil::weiss)
    .into()
}

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let gruppe = p
        .arten_art
        .as_ref()
        .and_then(|a| p.pruef_gruppen.iter().find(|g| g.art == *a));
    let Some(g) = gruppe else {
        return vec![
            Teil::liste(arten_liste(p)),
            Teil::mitte(
                tr!("Prüfgründe", "Reasons for review"),
                container(
                    column![
                        halbfett(
                            tr!("Keine offenen Prüfgründe", "No open reasons for review"),
                            22
                        ),
                        t(tr!(
                            "Alle Fundstellen dieser Auswahl sind geprüft.",
                            "All source entries in this selection have been reviewed."
                        ))
                    ]
                    .spacing(6),
                )
                .padding(40),
            ),
        ];
    };
    vec![
        Teil::liste(arten_liste(p)),
        Teil::mitte(tr!("Prüfgründe", "Reasons for review"), mitte(p, g)),
        Teil::neu(
            Bereich::Daneben,
            "faelle",
            tr!("Fälle", "Cases"),
            Breite::Anteil(0.4, 320.0, 900.0),
            faelle(p, g),
        ),
    ]
}
