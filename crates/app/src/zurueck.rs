//! „Zurück“ nach einem Sprung: Führt ein Klick in einen anderen Bereich („Quelle öffnen“,
//! „Auf der Karte“, eine Hausnummer …), merkt sich [`App::update`] den Ort davor. Das gilt für
//! jede Nachricht, die den Bereich wechselt, auch für künftige; die Ansichten müssen dafür
//! nichts tun. Wer den Bereich selbst wählt, beginnt neu.
//!
//! Ein [`Ort`] enthält nur, was Sprünge verstellen. Alles Übrige bleibt im Projekt stehen.

use std::collections::HashMap;

use iced::Task;
use iced::widget::scrollable::{AbsoluteOffset, Scrollable};

use crate::app::{App, KiAuswahl, Message, PaarFilter, ProjektTab, PruefArt, Workspace};
use crate::karte::KartenSicht;
use crate::personen::Abschnitt;

/// So viele Sprünge lassen sich zurückgehen.
const MAX: usize = 20;

/// Wie weit gescrollt ist, je Kennung aus [`merken`].
pub type Gerollt = HashMap<&'static str, AbsoluteOffset>;

/// Wo man vor einem Sprung war.
#[derive(Debug, Clone)]
pub struct Ort {
    workspace: Workspace,
    zaehlungen_offen: bool,
    zaehlung: Option<i64>,
    haus: Option<(i64, String)>,
    auswahl: Option<i64>,
    karte_haus: bool,
    karten_sicht: KartenSicht,
    plan: Option<i64>,
    karte_schwebe: Option<i64>,
    karte_auswahl: Option<i64>,
    quelle: Option<i64>,
    fundstelle_markiert: Option<i64>,
    nur_pruefen: bool,
    pruef_art: PruefArt,
    pruef_quelle: Option<i64>,
    pruef_ki: Option<KiAuswahl>,
    pruef_pos: usize,
    stelle: Option<i64>,
    grund: usize,
    namens_pos: usize,
    gruppe: Vec<i64>,
    personen: Personen,
    gerollt: Gerollt,
}

/// Der Fall unter Prüfen › Personen.
#[derive(Debug, Clone)]
struct Personen {
    abschnitt: Abschnitt,
    fokus: Option<i64>,
    filter: PaarFilter,
    pos: usize,
    spalten: Vec<i64>,
    haken: Vec<i64>,
    name: Option<i64>,
    umgedreht: bool,
}

impl Ort {
    fn von(p: &ProjektTab) -> Ort {
        Ort {
            workspace: p.workspace,
            zaehlungen_offen: p.zaehlungen_offen,
            zaehlung: p.zaehlung,
            haus: p.haus.as_ref().map(|h| (h.zaehlung_id, h.nr.clone())),
            auswahl: p.auswahl,
            karte_haus: p.karte_haus,
            karten_sicht: p.karten_sicht,
            plan: p.plan_id,
            karte_schwebe: p.karte_schwebe,
            karte_auswahl: p.karte_auswahl,
            quelle: p.quelle_gewaehlt,
            fundstelle_markiert: p.fundstelle_markiert,
            nur_pruefen: p.fundstellen_nur_pruefen,
            pruef_art: p.pruef_art,
            pruef_quelle: p.pruef_quelle,
            pruef_ki: p.pruef_ki,
            pruef_pos: p.pruef_pos,
            stelle: p.pruef_aktuell.as_ref().map(|f| f.id),
            grund: p.grund_pos,
            namens_pos: p.namens_pos,
            gruppe: p.namens_gruppe(),
            personen: Personen {
                abschnitt: p.personen_abschnitt,
                fokus: p.personen_fokus,
                filter: p.personen_filter,
                pos: p.personen_pos,
                spalten: p.personen_spalten(),
                haken: p.personen_haken.clone(),
                name: p.personen_name,
                umgedreht: p.personen_umgedreht,
            },
            gerollt: p.gerollt.clone(),
        }
    }

    /// Beschriftung des Knopfs, der hierher führt.
    fn name(&self) -> &'static str {
        if self.zaehlungen_offen {
            return tr!("Zurück zu Zählungen", "Back to Numberings");
        }
        match self.workspace {
            Workspace::Haeuser if self.haus.is_some() => {
                tr!("Zurück zum Haus", "Back to the house")
            }
            Workspace::Haeuser => tr!("Zurück zu Häuser", "Back to Houses"),
            Workspace::Karte => tr!("Zurück zur Karte", "Back to the map"),
            Workspace::Quellen => tr!("Zurück zur Quelle", "Back to the source"),
            Workspace::Pruefen => match self.pruef_art {
                PruefArt::Personen => tr!("Zurück zu Personen", "Back to Persons"),
                PruefArt::Namen => tr!("Zurück zu Ähnliche Namen", "Back to Similar names"),
                _ => tr!("Zurück zu Prüfen", "Back to Review"),
            },
        }
    }

    /// Was nach einem Klick anders ist, wenn er woandershin geführt hat.
    fn stelle(&self) -> (Workspace, bool, &Option<(i64, String)>) {
        (self.workspace, self.zaehlungen_offen, &self.haus)
    }
}

/// Was eine Nachricht für „Zurück“ bedeutet.
enum Art {
    /// Selbst gewählt oder neu eingelesen: Der Weg zurück fängt neu an.
    Neu,
    /// Führt auch innerhalb eines Bereichs an eine andere Stelle.
    Sprung,
    /// Ein Sprung, wenn sie den Bereich wechselt.
    Andere,
}

fn art(m: &Message) -> Art {
    match m {
        Message::WorkspaceWaehlen(_)
        | Message::ImpImportieren
        | Message::TabelleGewaehlt(_)
        | Message::VorlageGewaehlt(_)
        | Message::KarteGewaehlt(_)
        | Message::KarteImpFertig => Art::Neu,
        Message::HausInZaehlung(..) | Message::TrefferOeffnen(_) => Art::Sprung,
        _ => Art::Andere,
    }
}

/// Der Stand vor einer Nachricht.
pub(crate) struct Davor {
    tab: usize,
    art: Art,
    ort: Ort,
    tiefe: usize,
}

impl App {
    pub(crate) fn davor(&self, m: &Message) -> Option<Davor> {
        // kommt beim Scrollen und Zeichnen ständig und führt nirgendwohin
        if matches!(m, Message::Gerollt(..) | Message::Zurueck) {
            return None;
        }
        self.projekt().map(|p| Davor {
            tab: self.aktiv,
            art: art(m),
            ort: Ort::von(p),
            tiefe: p.zurueck.len(),
        })
    }

    /// Merkt sich den Ort vor einer Nachricht, wenn sie ein Sprung war.
    pub(crate) fn danach(&mut self, davor: Option<Davor>) {
        let Some(d) = davor.filter(|d| d.tab == self.aktiv) else {
            return;
        };
        let Some(p) = self.projekt_mut() else { return };
        // sonst hat eine Nachricht darin den Sprung schon gemerkt
        if p.zurueck.len() != d.tiefe {
            return;
        }
        let gesprungen = match d.art {
            Art::Neu => {
                p.zurueck.clear();
                return;
            }
            Art::Sprung => Ort::von(p).stelle() != d.ort.stelle(),
            Art::Andere => p.workspace != d.ort.workspace,
        };
        if gesprungen {
            p.zurueck.push(d.ort);
            let zu_viel = p.zurueck.len().saturating_sub(MAX);
            p.zurueck.drain(..zu_viel);
        }
    }

    /// Geht zum Ort vor dem letzten Sprung.
    pub(crate) fn zurueckgehen(&mut self) -> Task<Message> {
        let Some(p) = self.projekt_mut() else {
            return Task::none();
        };
        if zurueck_name(p).is_none() {
            return Task::none();
        }
        let Some(ort) = p.zurueck.pop() else {
            return Task::none();
        };
        if let Err(e) = p.ort_herstellen(&ort) {
            self.melden(e.to_string(), true);
        }
        Task::batch(
            ort.gerollt
                .into_iter()
                .map(|(id, wohin)| iced::widget::operation::scroll_to(id, wohin)),
        )
    }
}

impl ProjektTab {
    fn ort_herstellen(&mut self, o: &Ort) -> kern::Result<()> {
        self.workspace = o.workspace;
        self.zaehlungen_offen = o.zaehlungen_offen;
        self.zaehlung = o.zaehlung;
        self.haus = match &o.haus {
            Some((z, nr)) => self.projekt.haus_ansicht_in(*z, nr)?,
            None => None,
        };
        self.auswahl = o.auswahl;
        self.karte_haus = o.karte_haus;
        self.karten_sicht = o.karten_sicht;
        self.plan_id = o.plan;
        self.karte_schwebe = o.karte_schwebe;
        self.karte_auswahl = o.karte_auswahl;
        // ein offenes Formular gehört zur gewählten Quelle
        if self.quelle_entwurf.is_none() {
            self.quelle_gewaehlt = o.quelle;
        }
        self.fundstelle_markiert = o.fundstelle_markiert;
        self.fundstellen_nur_pruefen = o.nur_pruefen;
        self.pruef_art = o.pruef_art;
        self.pruef_quelle = o.pruef_quelle;
        self.pruef_ki = o.pruef_ki;
        self.pruef_pos = o.pruef_pos;
        self.namens_pos = o.namens_pos;
        let personen = &o.personen;
        self.personen_abschnitt = personen.abschnitt;
        self.personen_fokus = personen.fokus;
        self.personen_filter = personen.filter;
        self.personen_pos = personen.pos;
        self.personen_bleiben(&personen.spalten, Self::neu_laden)?;
        if self.personen_spalten() == personen.spalten {
            self.personen_haken.clone_from(&personen.haken);
            self.personen_name = personen.name;
            self.personen_umgedreht = personen.umgedreht;
        }
        // inzwischen Erledigtes verschiebt die Listen
        self.zur_pruefstelle(o.stelle, o.grund)?;
        self.zur_namensgruppe(&o.gruppe);
        Ok(())
    }
}

/// Beschriftung von „Zurück“; `None`, wenn es nichts zurückzugehen gibt oder eine Eingabe offen
/// ist, die dabei verloren ginge.
pub fn zurueck_name(p: &ProjektTab) -> Option<&'static str> {
    let eingabe = p.erfassung.is_some()
        || p.tabellen_import.is_some()
        || p.karten_import.is_some()
        || p.lesepult.vorschau.is_some()
        || (p.workspace == Workspace::Quellen && p.quelle_entwurf.is_some());
    p.zurueck.last().filter(|_| !eingabe).map(Ort::name)
}

/// Gibt einem Scrollbereich eine Kennung und merkt sich, wie weit gescrollt ist, damit
/// „Zurück“ dieselbe Stelle zeigt.
pub fn merken<'a>(id: &'static str, s: Scrollable<'a, Message>) -> Scrollable<'a, Message> {
    s.id(id)
        .on_scroll(move |v| Message::Gerollt(id, v.absolute_offset()))
}
