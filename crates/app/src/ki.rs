//! Prüfen › Von KI: ob eine KI eintragen darf, ihre Vorschläge, Änderungen und Durchgänge.

use iced::widget::{Space, button, checkbox, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use kern::{Durchgang, KiAenderung, Pruefstand, Vorschlag, VorschlagInhalt};

use crate::anordnung::Teil;
use crate::app::{App, KiAuswahl, Message, ProjektTab, PruefArt};
use crate::ui::{self, halbfett, klein, t};
use crate::{freigabe, stil};

/// Kennzeichen einer Fundstelle: was unsicher ist oder nur eine KI gelesen hat. Bei `von_ki`
/// steht auch da, dass ein Mensch es geprüft hat.
pub fn marke<'a>(stand: Pruefstand, von_ki: bool) -> Option<Element<'a, Message>> {
    let name = match stand {
        Pruefstand::Geprueft if von_ki => tr!("KI, geprüft", "AI, reviewed"),
        Pruefstand::Geprueft => return None,
        _ => stand.text(),
    };
    Some(
        container(text(name).size(12).font(stil::SANS_HALBFETT))
            .padding([2, 8])
            .style(move |theme| match stand {
                Pruefstand::KiUnsicher | Pruefstand::Unsicher => stil::pruefen_marke(theme),
                Pruefstand::KiUngeprueft => container::Style {
                    background: Some(stil::HELLBLAU.into()),
                    border: stil::rand(stil::HELLBLAU, 0.0, 4.0),
                    text_color: Some(stil::BLAU_DUNKEL),
                    ..Default::default()
                },
                Pruefstand::Geprueft => container::Style {
                    border: stil::rand(stil::GEDAEMPFT, 1.0, 4.0),
                    text_color: Some(stil::GEDAEMPFT),
                    ..Default::default()
                },
            })
            .into(),
    )
}

/// Was unter „Von KI“ auf den Menschen wartet.
pub fn offen(p: &ProjektTab) -> usize {
    p.durchgaenge.iter().map(|d| d.offen).sum::<usize>()
        + p.vorschlaege.len()
        + p.ki_aenderungen.len()
        + p.lesepult_ki.len()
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
        Message::KiDurchgangPruefen(_) | Message::KiLesepultPruefen => {
            p.pruef_ki = Some(match m {
                Message::KiDurchgangPruefen(id) => KiAuswahl::Durchgang(id),
                _ => KiAuswahl::Lesepult,
            });
            p.pruef_quelle = None;
            p.pruef_pos = 0;
            p.pruef_art = PruefArt::Fundstellen;
        }
        Message::KiAenderungPasst(id) => {
            if let Err(e) = p.aendern(
                tr!("Änderung der KI bestätigen", "Confirm AI change"),
                |pr| pr.ki_aenderung_geprueft(id),
            ) {
                meldung = Some((e, true));
            }
        }
        Message::KiAenderungZuruecknehmen(id) => {
            meldung = Some(
                match p.aendern(
                    tr!("Änderung der KI zurücknehmen", "Undo AI change"),
                    |pr| pr.ki_aenderung_zuruecknehmen(id),
                ) {
                    Ok(()) => (
                        tr!(
                            "Zurückgenommen. Es ist wieder wie vor der Änderung.",
                            "Undone. Everything is as it was before the change."
                        )
                        .into(),
                        false,
                    ),
                    Err(e) => (e, true),
                },
            );
        }
        Message::KiZuruecknehmenFragen(id) => p.ki_zuruecknehmen = id,
        Message::KiZuruecknehmen { durchgang, alles } => {
            p.ki_zuruecknehmen = None;
            meldung = Some(
                match p.aendern(tr!("Durchgang zurücknehmen", "Undo AI pass"), |pr| {
                    pr.durchgang_zuruecknehmen(durchgang, alles)
                }) {
                    Ok(z) => {
                        let rest = match z.geblieben {
                            0 => String::new(),
                            n => trf!(
                                " {n} geprüfte oder geänderte sind geblieben.",
                                " {n} reviewed or changed ones were kept."
                            ),
                        };
                        let weg = match z.entfernt {
                            1 => {
                                tr!("1 Fundstelle entfernt.", "1 source entry removed.").to_string()
                            }
                            n => trf!("{n} Fundstellen entfernt.", "{n} source entries removed."),
                        };
                        let geaendert = match z.aenderungen {
                            0 => String::new(),
                            1 => tr!(" 1 Änderung zurückgenommen.", " 1 change undone.").into(),
                            n => trf!(" {n} Änderungen zurückgenommen.", " {n} changes undone."),
                        };
                        let gilt_weiter = match z.aenderungen_geblieben {
                            0 => String::new(),
                            1 => tr!(
                                " 1 Änderung gilt weiter: Sie ist geprüft, oder es wurde daran weitergearbeitet.",
                                " 1 change still applies: it was reviewed or worked on since."
                            )
                            .into(),
                            n => trf!(
                                " {n} Änderungen gelten weiter: Sie sind geprüft, oder es wurde daran weitergearbeitet.",
                                " {n} changes still apply: they were reviewed or worked on since."
                            ),
                        };
                        let rest = format!("{rest}{geaendert}{gilt_weiter}");
                        (
                            trf!(
                                "{weg}{rest} Strg+Z holt alles zurück.",
                                "{weg}{rest} Ctrl+Z brings everything back."
                            ),
                            false,
                        )
                    }
                    Err(e) => (e, true),
                },
            );
        }
        Message::VorschlagAnnehmen(id) => {
            meldung = Some(
                match p.aendern(tr!("Vorschlag annehmen", "Accept suggestion"), |pr| {
                    pr.vorschlag_annehmen(id)
                }) {
                    Ok(()) => (
                        tr!("Vorschlag angenommen.", "Suggestion accepted.").into(),
                        false,
                    ),
                    Err(e) => (e, true),
                },
            );
        }
        Message::VorschlagAblehnen(id) => {
            if let Err(e) = p.aendern(tr!("Vorschlag ablehnen", "Reject suggestion"), |pr| {
                pr.vorschlag_ablehnen(id)
            }) {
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
        tr!(
            "Ein verbundenes KI-Programm kann eintragen, ändern und zusammenführen. Alles davon steht hier zum Prüfen und lässt sich zurücknehmen. Wo es unsicher ist oder du schon entschieden hast, macht es nur einen Vorschlag.",
            "A connected AI program can enter, change and merge things. All of it is listed here for review and can be undone. Where it is uncertain or you have already decided, it only makes a suggestion."
        )
    } else {
        tr!(
            "Verbundene KI-Programme können dieses Projekt nur lesen.",
            "Connected AI programs can only read this project."
        )
    };
    container(column![
        container(crate::namen::umschalter(p)).padding([12, 12]),
        ui::linie(),
        column![
            checkbox(p.ki_frei)
                .label(tr!("KI darf hier eintragen", "AI may make entries here"))
                .on_toggle(Message::KiFreigeben)
                .font(stil::SANS)
                .text_size(14)
                .size(16)
                .style(stil::kaestchen),
            klein(erklaerung),
            klein(tr!(
                "Gilt für dieses Projekt auf diesem Rechner.",
                "Applies to this project on this computer."
            )),
        ]
        .spacing(8)
        .padding([14, 14]),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn durchgang<'a>(p: &'a ProjektTab, d: &'a Durchgang) -> Element<'a, Message> {
    let stand = if d.fundstellen == 0 {
        tr!(
            "Noch keine Fundstellen eingetragen",
            "No source entries made yet"
        )
        .to_string()
    } else {
        let mut teile = Vec::new();
        if d.unsicher > 0 {
            teile.push(trf!("{} unsicher", "{} uncertain", d.unsicher));
        }
        teile.push(trf!(
            "{} ungeprüft",
            "{} not reviewed",
            d.offen - d.unsicher
        ));
        teile.push(trf!("{} geprüft", "{} reviewed", d.fundstellen - d.offen));
        format!(
            "{} {}: {}",
            d.fundstellen,
            if d.fundstellen == 1 {
                tr!("Fundstelle", "source entry")
            } else {
                tr!("Fundstellen", "source entries")
            },
            teile.join(", ")
        )
    };
    let aenderungen = match (d.aenderungen, d.aenderungen_offen) {
        (0, _) => String::new(),
        (1, 0) => tr!(" · 1 Änderung, geprüft", " · 1 change, reviewed").into(),
        (1, _) => tr!(" · 1 Änderung, ungeprüft", " · 1 change, not reviewed").into(),
        (n, o) => trf!(
            " · {n} Änderungen, {o} ungeprüft",
            " · {n} changes, {o} not reviewed"
        ),
    };
    let vorschlaege = match d.vorschlaege_offen {
        0 => String::new(),
        1 => tr!(" · 1 Vorschlag", " · 1 suggestion").into(),
        n => trf!(" · {n} Vorschläge", " · {n} suggestions"),
    };
    let zusatz = if d.zurueckgenommen {
        tr!(" · zurückgenommen", " · undone")
    } else {
        ""
    };
    let mut c = column![
        column![
            klein(trf!(
                "Durchgang {} · {} · {}{zusatz}",
                "Pass {} · {} · {}{zusatz}",
                d.id,
                zeit(&d.begonnen),
                d.programm
            )),
            halbfett(d.beschreibung.as_str(), 16),
            absatz(format!("{stand}{aenderungen}{vorschlaege}")),
        ]
        .spacing(3)
    ];
    if let Some(s) = &d.sicherung {
        c = c.push(klein(trf!("Stand davor: {s}", "State before: {s}")));
    }
    if p.ki_zuruecknehmen == Some(d.id) {
        let bleiben = d.fundstellen - d.unberuehrt;
        let frage = match (d.unberuehrt, bleiben) {
            (0, 0) => tr!(
                "Den Durchgang mit seinen offenen Vorschlägen zurücknehmen?",
                "Undo this pass with its open suggestions?"
            )
            .into(),
            (0, _) => tr!(
                "Alle Fundstellen hat inzwischen jemand geprüft oder geändert, sie bleiben.",
                "Someone has since reviewed or changed all the entries; they stay."
            )
            .into(),
            (1, 0) => tr!("1 Fundstelle entfernen?", "Remove 1 source entry?").into(),
            (n, 0) => trf!("{n} Fundstellen entfernen?", "Remove {n} source entries?"),
            (n, b) => trf!(
                "{n} unberührte Fundstellen entfernen? {b} hat inzwischen jemand geprüft oder geändert, die bleiben.",
                "Remove {n} untouched source entries? Someone has since reviewed or changed {b}; those stay."
            ),
        };
        let frage: String = frage;
        let frage = match d.aenderungen_offen {
            0 => frage,
            1 => trf!(
                "{frage} Auch 1 ungeprüfte Änderung wird zurückgenommen.",
                "{frage} 1 unreviewed change will be undone too."
            ),
            n => trf!(
                "{frage} Auch {n} ungeprüfte Änderungen werden zurückgenommen.",
                "{frage} {n} unreviewed changes will be undone too."
            ),
        };
        let nehmen = |alles| Message::KiZuruecknehmen {
            durchgang: d.id,
            alles,
        };
        let mut knoepfe = row![knopf(
            tr!("Zurücknehmen", "Undo"),
            true,
            Some(nehmen(false))
        )]
        .spacing(8);
        if bleiben > 0 || d.aenderungen > d.aenderungen_offen {
            knoepfe = knoepfe.push(knopf(
                tr!("Auch das Geprüfte", "Reviewed ones too"),
                false,
                Some(nehmen(true)),
            ));
        }
        knoepfe = knoepfe.push(knopf(
            tr!("Abbrechen", "Cancel"),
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
                    tr!("Nächste prüfen", "Review next"),
                    d.offen > 0,
                    (d.offen > 0).then_some(Message::KiDurchgangPruefen(d.id))
                ),
                knopf(
                    tr!("Durchgang zurücknehmen …", "Undo pass …"),
                    false,
                    Some(Message::KiZuruecknehmenFragen(Some(d.id)))
                ),
            ]
            .spacing(8),
        );
    }
    karte(c)
}

/// Was sich ändert, Zeile für Zeile; bei Personen ihre Angaben.
fn tabelle<'a>(
    inhalt: &VorschlagInhalt,
    zeilen: &'a [(String, String, String)],
) -> Option<Element<'a, Message>> {
    if zeilen.is_empty() {
        return None;
    }
    let personen = matches!(
        inhalt,
        VorschlagInhalt::Zusammenfuehren { .. }
            | VorschlagInhalt::Verschieden { .. }
            | VorschlagInhalt::VerschiedenAufheben { .. }
            | VorschlagInhalt::VaterSohn { .. }
    );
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
                container(klein(tr!("Bisher", "Before"))).width(Length::FillPortion(5)),
                container(klein(tr!("Neu", "New"))).width(Length::FillPortion(5)),
            ]
            .spacing(12),
        );
    }
    for (name, bisher, neu) in zeilen {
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
    Some(tabelle.into())
}

/// Eine Änderung, die schon gilt: ansehen, gelten lassen oder zurücknehmen.
fn aenderung(a: &KiAenderung) -> Element<'_, Message> {
    let mut knoepfe = row![
        knopf(
            tr!("Passt", "Looks right"),
            true,
            Some(Message::KiAenderungPasst(a.id))
        ),
        knopf(
            tr!("Zurücknehmen", "Undo"),
            false,
            Some(Message::KiAenderungZuruecknehmen(a.id))
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let VorschlagInhalt::FundstelleAendern { fundstelle, .. } = &a.inhalt {
        knoepfe = knoepfe.push(knopf(
            tr!("Fundstelle bearbeiten", "Edit source entry"),
            false,
            Some(Message::FundstelleBerichtigen(*fundstelle)),
        ));
    }
    karte(
        column![
            column![
                row![
                    klein(trf!(
                        "Durchgang {} · {} · {}",
                        "Pass {} · {} · {}",
                        a.durchgang,
                        zeit(&a.zeit),
                        a.programm
                    ))
                    .width(Length::Fill),
                    marke(Pruefstand::KiUngeprueft, true),
                ]
                .align_y(Alignment::Center),
                halbfett(a.titel.as_str(), 16),
                absatz(trf!("Begründung: {}", "Reason: {}", a.grund)),
            ]
            .spacing(3)
        ]
        .push(tabelle(&a.inhalt, &a.zeilen))
        .push(knoepfe),
    )
}

/// Was im Lesepult eine KI gelesen hat und noch kein Mensch geprüft.
fn aus_lesepult(p: &ProjektTab) -> Element<'_, Message> {
    let n = p.lesepult_ki.len();
    karte(column![
        column![
            klein(tr!("Aus dem Lesepult", "From Lesepult")),
            halbfett(
                if n == 1 {
                    tr!(
                        "1 Eintrag, den dort eine KI gelesen hat",
                        "1 entry read there by an AI"
                    )
                    .to_string()
                } else {
                    trf!(
                        "{n} Einträge, die dort eine KI gelesen hat",
                        "{n} entries read there by an AI"
                    )
                },
                16
            ),
            absatz(tr!(
                "Du kannst sie hier prüfen und berichtigen. Das bleibt auch nach der nächsten Übergabe so, solange der Eintrag im Lesepult gleich bleibt.",
                "You can review and correct them here. That is kept after the next handover too, as long as the entry stays the same in Lesepult."
            )),
        ]
        .spacing(3),
        row![knopf(
            tr!("Nächste prüfen", "Review next"),
            true,
            Some(Message::KiLesepultPruefen)
        )],
    ])
}

fn vorschlag(v: &Vorschlag) -> Element<'_, Message> {
    let mut c = column![
        column![
            klein(trf!(
                "Durchgang {} · {}",
                "Pass {} · {}",
                v.durchgang,
                v.programm
            )),
            halbfett(v.titel.as_str(), 16),
            absatz(trf!("Begründung: {}", "Reason: {}", v.grund)),
        ]
        .spacing(3)
    ];
    c = c.push(tabelle(&v.inhalt, &v.zeilen));
    if let Some(h) = &v.hindernis {
        c = c.push(
            t(trf!(
                "{h} Der Vorschlag lässt sich nicht mehr annehmen.",
                "{h} The suggestion can no longer be accepted."
            ))
            .style(stil::bernstein),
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
            tr!("Annehmen", "Accept"),
            v.hindernis.is_none(),
            v.hindernis
                .is_none()
                .then_some(Message::VorschlagAnnehmen(v.id))
        ),
        knopf(
            if v.hindernis.is_none() {
                tr!("Ablehnen", "Reject")
            } else {
                tr!("Entfernen", "Remove")
            },
            false,
            Some(Message::VorschlagAblehnen(v.id))
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if ansehen.is_some() {
        knoepfe = knoepfe.push(knopf(
            tr!("Fundstelle ansehen", "View source entry"),
            false,
            ansehen,
        ));
    }
    karte(c.push(knoepfe))
}

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let mut mitte = column![].spacing(14);
    if p.durchgaenge.is_empty() && p.vorschlaege.is_empty() && p.lesepult_ki.is_empty() {
        mitte = mitte.push(halbfett(tr!("Nichts von einer KI", "Nothing from an AI"), 22)).push(absatz(
            tr!("Hier erscheint, was ein verbundenes KI-Programm einträgt, ändert oder vorschlägt. Als geprüft gilt es erst, wenn ein Mensch es bestätigt hat.", "This is where you see what a connected AI program enters, changes or suggests. It only counts as reviewed once a human has confirmed it."),
        ));
    }
    if !p.vorschlaege.is_empty() {
        mitte = mitte.push(halbfett(tr!("Vorschläge", "Suggestions"), 22));
        for v in &p.vorschlaege {
            mitte = mitte.push(vorschlag(v));
        }
        mitte = mitte.push(Space::new().height(8));
    }
    if !p.ki_aenderungen.is_empty() {
        mitte = mitte
            .push(halbfett(tr!("Von der KI geändert", "Changed by AI"), 22))
            .push(absatz(tr!(
                "Das gilt schon. „Passt“ bestätigt es, „Zurücknehmen“ stellt den Stand davor her.",
                "This already applies. “Looks right” confirms it, “Undo” restores the state before it."
            )));
        for a in &p.ki_aenderungen {
            mitte = mitte.push(aenderung(a));
        }
        mitte = mitte.push(Space::new().height(8));
    }
    if !p.lesepult_ki.is_empty() {
        mitte = mitte.push(aus_lesepult(p)).push(Space::new().height(8));
    }
    if !p.durchgaenge.is_empty() {
        mitte = mitte.push(halbfett(tr!("Durchgänge", "Passes"), 22));
        for d in &p.durchgaenge {
            mitte = mitte.push(durchgang(p, d));
        }
    }
    vec![
        Teil::liste(seitenleiste(p)),
        Teil::mitte(
            tr!("Von der KI", "From the AI"),
            scrollable(mitte.padding([20, 24]).max_width(900))
                .width(Length::Fill)
                .height(Length::Fill),
        ),
    ]
}
