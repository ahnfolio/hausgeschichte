//! Prüfen › Familiennamen: denselben Familiennamen in allen Häusern gleich schreiben. Die
//! Schreibweise der Quelle bleibt an jeder Nennung; zusammengeführt wird niemand.

use std::collections::BTreeSet;

use iced::widget::{
    button, checkbox, column, container, responsive, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};
use kern::familiennamen::{Familienname, Namensform};

use crate::anordnung::Teil;
use crate::app::{App, Message, ProjektTab};
use crate::stil;
use crate::ui::{self, halbfett, klein, t};

#[derive(Debug, Default)]
pub struct Zustand {
    pub liste: Vec<Familienname>,
    pub suche: String,
    pub pos: usize,
    /// Angehakte Schreibungen des gewählten Namens.
    pub gewaehlt: BTreeSet<String>,
    /// So sollen sie alle heißen.
    pub ziel: String,
}

#[derive(Debug, Clone)]
pub enum Nachricht {
    Suche(String),
    Gehe(usize),
    Form(String, bool),
    Ziel(String),
    Schreiben,
}

/// Höchstens so viele Namen links.
const LISTE_MAX: usize = 200;

impl Zustand {
    /// Namen, auf die die Suche passt.
    pub fn sichtbar(&self) -> Vec<&Familienname> {
        let suche = self.suche.trim().to_lowercase();
        self.liste
            .iter()
            .filter(|f| {
                suche.is_empty()
                    || f.formen
                        .iter()
                        .any(|x| x.name.to_lowercase().contains(&suche))
            })
            .collect()
    }

    /// Vorauswahl: alles, was nur anders geschrieben ist, unter dem häufigsten Namen. Fast
    /// gleiche können eine andere Familie sein und bleiben ohne Haken.
    fn waehlen(&mut self, pos: usize) {
        let name = self.sichtbar().get(pos).map(|f| (*f).clone());
        self.pos = pos;
        let formen = name.map(|f| f.formen).unwrap_or_default();
        self.ziel = formen.first().map(|f| f.name.clone()).unwrap_or_default();
        self.gewaehlt = formen
            .into_iter()
            .filter(|f| !f.nur_aehnlich)
            .map(|f| f.name)
            .collect();
    }
}

impl ProjektTab {
    pub fn familien_laden(&mut self) -> kern::Result<()> {
        let neu = self.projekt.familiennamen()?;
        if neu != self.familien.liste {
            self.familien.liste = neu;
            let n = self.familien.sichtbar().len();
            let pos = self.familien.pos.min(n.saturating_sub(1));
            self.familien.waehlen(pos);
        }
        Ok(())
    }
}

pub fn update(app: &mut App, n: Nachricht) {
    let Some(p) = app.projekt_mut() else { return };
    let z = &mut p.familien;
    match n {
        Nachricht::Suche(s) => {
            z.suche = s;
            z.waehlen(0);
        }
        Nachricht::Gehe(i) => z.waehlen(i),
        Nachricht::Form(name, an) => {
            if an {
                z.gewaehlt.insert(name);
            } else {
                z.gewaehlt.remove(&name);
            }
        }
        Nachricht::Ziel(s) => z.ziel = s,
        Nachricht::Schreiben => {
            let formen: Vec<String> = z.gewaehlt.iter().cloned().collect();
            let ziel = z.ziel.trim().to_string();
            let ergebnis = p.aendern(
                tr!("Familienname vereinheitlichen", "Unify family name"),
                |pr| pr.familienname_vereinheitlichen(&formen, &ziel),
            );
            let geladen = p.neu_laden();
            match (ergebnis, geladen) {
                (Ok(n), Ok(())) => app.melden(
                    trf!(
                        "{} heißen jetzt „{ziel}“. Die Schreibweise der Quelle bleibt an jeder Nennung. Strg+Z nimmt es zurück.", "{} are now called “{ziel}”. The spelling of the source is kept with every mention. Ctrl+Z undoes it.",
                        personen(n)
                    ),
                    false,
                ),
                (Err(e), _) => app.melden(e, true),
                (_, Err(e)) => app.melden(e.to_string(), true),
            }
        }
    }
}

fn personen(n: usize) -> String {
    match n {
        1 => tr!("1 Person", "1 person").into(),
        n => trf!("{n} Personen", "{n} persons"),
    }
}

fn liste(p: &ProjektTab) -> Element<'_, Message> {
    let sichtbar = p.familien.sichtbar();
    let mut l = column![];
    for (i, f) in sichtbar.iter().take(LISTE_MAX).enumerate() {
        let namen: Vec<&str> = f.formen.iter().skip(1).map(|x| x.name.as_str()).collect();
        l = l
            .push(
                button(
                    column![
                        halbfett(f.formen[0].name.clone(), 14),
                        text(namen.join(" · "))
                            .size(13)
                            .font(stil::SANS)
                            .style(stil::text2),
                    ]
                    .spacing(2),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(stil::zeile(i == p.familien.pos))
                .on_press(Message::Familien(Nachricht::Gehe(i))),
            )
            .push(ui::linie());
    }
    if sichtbar.len() > LISTE_MAX {
        l = l.push(
            container(klein(trf!(
                "und {} weitere, bitte suchen",
                "and {} more, please search",
                sichtbar.len() - LISTE_MAX
            )))
            .padding([10, 14]),
        );
    }
    container(column![
        container(crate::namen::umschalter(p)).padding(12),
        ui::linie(),
        container(
            text_input(tr!("Name suchen", "Search name"), &p.familien.suche)
                .on_input(|s| Message::Familien(Nachricht::Suche(s)))
                .font(stil::SANS)
                .size(14)
                .padding([6, 10])
                .style(stil::feld)
        )
        .padding([10, 12]),
        ui::linie(),
        scrollable(l).height(Length::Fill)
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// `eng`: Die Angaben stehen unter dem Namen statt daneben.
fn form<'a>(z: &'a Zustand, f: &'a Namensform, eng: bool) -> Element<'a, Message> {
    let name = f.name.clone();
    let mut angaben = trf!(
        "{} in {} {}",
        "{} in {} {}",
        personen(f.personen),
        f.haeuser,
        if f.haeuser == 1 {
            tr!("Haus", "House")
        } else {
            tr!("Häusern", "houses")
        }
    );
    if f.nur_aehnlich {
        angaben.push_str(tr!(
            " · nur ähnlich, vielleicht eine andere Familie",
            " · only similar, perhaps another family"
        ));
    }
    let wahl = checkbox(z.gewaehlt.contains(&f.name))
        .label(f.name.as_str())
        .on_toggle(move |an| Message::Familien(Nachricht::Form(name.clone(), an)))
        .font(stil::SANS_MITTEL)
        .text_size(15)
        .size(16)
        .style(stil::kaestchen);
    let angaben = klein(angaben).size(13);
    let links: Element<'a, Message> = if eng {
        column![wahl, angaben].spacing(4).into()
    } else {
        row![
            wahl.width(Length::FillPortion(2)),
            angaben.width(Length::FillPortion(4))
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    };
    row![
        container(links).width(Length::Fill),
        button(
            text(tr!("diesen Namen nehmen", "use this name"))
                .size(13)
                .font(stil::SANS)
        )
        .padding([4, 10])
        .style(stil::knopf)
        .on_press_maybe(
            (z.ziel != f.name).then(|| Message::Familien(Nachricht::Ziel(f.name.clone())))
        ),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

pub fn teile(p: &ProjektTab) -> Vec<Teil<'_>> {
    let mitte = responsive(move |platz| mitte(p, platz.width < 700.0));
    vec![
        Teil::liste(liste(p)),
        Teil::mitte(tr!("Schreibungen", "Spellings"), mitte),
    ]
}

fn mitte(p: &ProjektTab, eng: bool) -> Element<'_, Message> {
    let z = &p.familien;
    let sichtbar = z.sichtbar();
    match sichtbar.get(z.pos) {
        None => container(
            column![
                halbfett(tr!("Nichts zu vereinheitlichen", "Nothing to unify"), 22),
                t(tr!(
                    "Kein Familienname ist hier verschieden geschrieben.",
                    "No family name is spelled in different ways here."
                ))
            ]
            .spacing(6),
        )
        .padding(40)
        .into(),
        Some(f) => {
            let mut formen = column![].spacing(10);
            for (i, x) in f.formen.iter().enumerate() {
                if i > 0 {
                    formen = formen.push(ui::linie());
                }
                formen = formen.push(form(z, x, eng));
            }
            let ziel = z.ziel.trim();
            let betroffen: usize = f
                .formen
                .iter()
                .filter(|x| z.gewaehlt.contains(&x.name) && x.name != ziel)
                .map(|x| x.personen)
                .sum();
            let bereit = betroffen > 0 && !ziel.is_empty();
            scrollable(
                column![
                    column![
                        halbfett(tr!("Derselbe Familienname?", "The same family name?"), 22),
                        text(tr!("Angehakte Schreibungen bekommen in allen Häusern denselben Familiennamen. Was in der Quelle steht, bleibt an jeder Nennung. Zusammengeführt wird dabei niemand.", "Ticked spellings get the same family name in all houses. What the source says is kept with every mention. Nobody is merged by this."))
                            .size(13)
                            .font(stil::SANS)
                            .style(stil::text2),
                    ]
                    .spacing(4),
                    container(formen)
                        .padding([14, 16])
                        .width(Length::Fill)
                        .style(stil::karte),
                    row![
                        t(tr!("Gemeinsamer Name", "Shared name")),
                        text_input(tr!("Familienname", "Family name"), &z.ziel)
                            .on_input(|s| Message::Familien(Nachricht::Ziel(s)))
                            .font(stil::SANS)
                            .size(14)
                            .padding([6, 10])
                            .width(240)
                            .style(stil::feld),
                        button(t(if bereit {
                            trf!("{} so schreiben", "Spell {} this way", personen(betroffen))
                        } else {
                            tr!("So schreiben", "Spell this way").into()
                        }))
                        .padding([7, 14])
                        .style(stil::knopf_primaer)
                        .on_press_maybe(
                            bereit.then_some(Message::Familien(Nachricht::Schreiben))
                        ),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
.wrap()
.vertical_spacing(8),
                ]
                .spacing(16)
                .padding([20, 24])
                .max_width(900),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        }
    }
}
