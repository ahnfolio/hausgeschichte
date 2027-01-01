//! Was nur ein Mensch entscheiden kann („Prüfen › Aus Lesepult“).

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::abgleich::{
    Felder, GELOESCHT, als_text, aus_text, datum_anzeige, eintrag_feld_schreiben,
    haeuser_der_nennungen, nennung_feld_schreiben,
};
use super::zeilen;
use crate::durchgang::lesbar_ab_setzen;
use crate::erfassen::{aufraeumen, loeschen_in};
use crate::personen::personen_zusammenfuehren_in;
use crate::{Fehler, Folge, Projekt, Result, Schreiber};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrageArt {
    /// Eine Angabe wurde an beiden Stellen verschieden geändert.
    Feld,
    EintragEntfallen,
    NennungEntfallen,
    GebaeudeEntfallen,
    /// Hier gelöscht, im Lesepult inzwischen geändert.
    EintragGeloescht,
    NennungGeloescht,
    GebaeudeGeloescht,
    Zaehlung,
    Band,
    /// Die zugeordnete Person ist nicht mehr eindeutig.
    Person,
}

const ARTEN: [(FrageArt, &str); 10] = [
    (FrageArt::Feld, "feld"),
    (FrageArt::EintragEntfallen, "eintrag_entfallen"),
    (FrageArt::NennungEntfallen, "nennung_entfallen"),
    (FrageArt::EintragGeloescht, "eintrag_geloescht"),
    (FrageArt::NennungGeloescht, "nennung_geloescht"),
    (FrageArt::GebaeudeEntfallen, "gebaeude_entfallen"),
    (FrageArt::GebaeudeGeloescht, "gebaeude_geloescht"),
    (FrageArt::Zaehlung, "zaehlung"),
    (FrageArt::Band, "band"),
    (FrageArt::Person, "person"),
];

impl FrageArt {
    fn text(self) -> &'static str {
        ARTEN.iter().find(|a| a.0 == self).map_or("feld", |a| a.1)
    }

    fn aus(t: &str) -> FrageArt {
        ARTEN
            .iter()
            .find(|a| a.1 == t)
            .map_or(FrageArt::Feld, |a| a.0)
    }
}

/// Was man auf eine Frage antworten kann.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Antwort {
    /// So lassen, wie es hier steht.
    Hier,
    /// Wie im Lesepult.
    Lesepult,
    /// Diese Zählung ist gemeint; `None`: neu anlegen.
    Zaehlung(Option<i64>),
    /// Diese Quelle ist gemeint; `None`: neu anlegen.
    Quelle(Option<i64>),
    /// Diese Person ist gemeint.
    Person(i64),
}

/// Eine offene Frage, fertig zum Anzeigen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frage {
    pub id: i64,
    pub art: FrageArt,
    /// Titel des Lesepult-Projekts.
    pub projekt: String,
    pub ueberschrift: String,
    pub erklaerung: String,
    /// Was gegenübersteht: „Bisher“, „Hier“, „Lesepult“.
    pub staende: Vec<(String, String)>,
    /// Fundstelle zum Nachsehen, wenn es sie hier gibt.
    pub fundstelle: Option<i64>,
    /// Mögliche Antworten; die erste ändert hier nichts.
    pub antworten: Vec<(Antwort, String)>,
}

/// Fragen, die jede Übernahme neu bestimmt. Nur die nach einer Person bleiben, weil Personen
/// einmal übernommen werden.
pub(super) fn neu_zu_bestimmende_loeschen(s: &Schreiber, herkunft: &str) -> Result<()> {
    s.tx.execute(
        "DELETE FROM lesepult_fragen WHERE herkunft = ?1 AND art != 'person'",
        [herkunft],
    )?;
    Ok(())
}

pub(super) fn stellen(
    s: &Schreiber,
    herkunft: &str,
    art: FrageArt,
    gegenstand: &str,
    inhalt: &Value,
) -> Result<()> {
    s.tx.execute(
        "INSERT OR IGNORE INTO lesepult_fragen (herkunft, art, gegenstand, inhalt) \
         VALUES (?1, ?2, ?3, ?4)",
        params![herkunft, art.text(), gegenstand, inhalt.to_string()],
    )?;
    Ok(())
}

fn text<'a>(v: &'a Value, feld: &str) -> &'a str {
    v[feld].as_str().unwrap_or_default()
}

/// Fundstelle zu einem Eintrag, einer Nennung oder einem Gebäude.
fn fundstelle_zu(conn: &Connection, kennung: &str) -> Result<Option<(i64, String)>> {
    Ok(conn
        .query_row(
            "SELECT c.id, coalesce(s.signatur, s.titel) || ', ' || c.angabe FROM lesepult_eintraege l \
             JOIN citations c ON c.id = l.citation_id JOIN sources s ON s.id = c.source_id \
             WHERE l.kennung = ?1 \
             OR l.kennung = (SELECT eintrag FROM lesepult_nennungen WHERE kennung = ?1) \
             OR l.kennung = (SELECT eintrag FROM lesepult_zeilen WHERE kennung = ?1)",
            [kennung],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// „Scheuer, 50 fl.“
fn gebaeude_lesbar(v: &Value) -> String {
    let name = match text(v, "gebaeude") {
        "" => tr!("Gebäude ohne Namen", "Building without a name"),
        n => n,
    };
    match text(v, "wert") {
        "" => name.into(),
        w => format!("{name}, {w}"),
    }
}

/// Ein Wert, wie ihn Menschen lesen.
fn wert_lesbar(conn: &Connection, feld: &str, wert: &Value) -> Result<String> {
    let Some(w) = wert.as_str() else {
        return Ok(tr!("keine Angabe", "not given").into());
    };
    Ok(match feld {
        "haus" => {
            let (z, nr) = w.split_once('/').unwrap_or(("", w));
            let name: Option<String> = conn
                .query_row("SELECT name FROM zaehlungen WHERE id = ?1", [z], |r| {
                    r.get(0)
                })
                .optional()?;
            match name {
                Some(n) => trf!("Haus {nr} ({n})", "House {nr} ({n})"),
                None => trf!("Haus {nr}", "House {nr}"),
            }
        }
        "quelle" => conn
            .query_row(
                "SELECT coalesce(signatur, titel) FROM sources WHERE id = ?1",
                [w],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| tr!("nicht mehr vorhanden", "no longer there").into()),
        "datum" => datum_anzeige(w),
        "folge" => match Folge::aus_text(w) {
            Some(Folge::Gemeinsam) => tr!(
                "gemeinsam mit der Person davor",
                "jointly with the person before"
            )
            .into(),
            Some(Folge::Nachfolger) => {
                tr!("nach der Person davor", "after the person before").into()
            }
            None => w.to_string(),
        },
        _ => w.to_string(),
    })
}

impl Projekt {
    /// Offene Fragen aus allen Lesepult-Projekten, nach Projekt und Reihenfolge des Entstehens.
    pub fn lesepult_fragen(&self) -> Result<Vec<Frage>> {
        let roh: Vec<(i64, String, String, String)> = self
            .conn
            .prepare(
                "SELECT f.id, f.art, f.inhalt, p.titel FROM lesepult_fragen f \
                 JOIN lesepult_projekte p ON p.herkunft = f.herkunft \
                 WHERE f.status = 'offen' ORDER BY p.titel, p.herkunft, f.id",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        roh.into_iter()
            .map(|(id, art, inhalt, projekt)| {
                let v = serde_json::from_str(&inhalt).unwrap_or(Value::Null);
                self.frage_lesbar(id, FrageArt::aus(&art), projekt, &v)
            })
            .collect()
    }

    fn frage_lesbar(&self, id: i64, art: FrageArt, projekt: String, v: &Value) -> Result<Frage> {
        let conn = &self.conn;
        let mut f = Frage {
            id,
            art,
            projekt,
            ueberschrift: String::new(),
            erklaerung: String::new(),
            staende: Vec::new(),
            fundstelle: None,
            antworten: vec![
                (Antwort::Hier, tr!("Hier behalten", "Keep it here").into()),
                (
                    Antwort::Lesepult,
                    tr!("Wie im Lesepult", "As in Lesepult").into(),
                ),
            ],
        };
        let oder = |t: &str, sonst: &str| {
            if t.is_empty() {
                sonst.to_string()
            } else {
                t.to_string()
            }
        };
        match art {
            FrageArt::Feld => {
                let feld = text(v, "feld");
                let name = match feld {
                    "quelle" => tr!("Quelle", "Source"),
                    "angabe" => tr!("Stelle in der Quelle", "Place in the source"),
                    "haus" => tr!("Haus", "House"),
                    "vermerk" => tr!("Bemerkung", "Remark"),
                    "rolle" => tr!("Rolle", "Role"),
                    "datum" => tr!("Datum", "Date"),
                    "beruf" => tr!("Beruf", "Occupation"),
                    "geschrieben" => tr!("Name, wie geschrieben", "Name as written"),
                    "zusatz" => tr!("Zusatz", "Addition"),
                    "folge" => tr!("Besitz", "Ownership"),
                    "gebaeude" => tr!("Gebäude", "Building"),
                    "wert" => tr!("Wert", "Value"),
                    f => f,
                };
                let wo = fundstelle_zu(conn, text(v, "kennung"))?;
                let wer: Option<String> = conn
                    .query_row(
                        "SELECT trim(p.vorname || ' ' || p.nachname) FROM lesepult_nennungen n \
                         JOIN events e ON e.id = n.event_id JOIN persons p ON p.id = e.person_id \
                         WHERE n.kennung = ?1 UNION ALL \
                         SELECT b.bezeichnung FROM lesepult_zeilen z \
                         JOIN buildings b ON b.id = z.building_id WHERE z.kennung = ?1",
                        [text(v, "kennung")],
                        |r| r.get(0),
                    )
                    .optional()?
                    .filter(|w: &String| !w.is_empty() && feld != "gebaeude");
                f.ueberschrift = match (&wo, wer) {
                    (Some((_, wo)), Some(wer)) => {
                        trf!("{name} von {wer}: {wo}", "{name} of {wer}: {wo}")
                    }
                    (Some((_, wo)), None) => format!("{name}: {wo}"),
                    (None, _) => name.into(),
                };
                f.fundstelle = wo.map(|w| w.0);
                f.erklaerung = tr!(
                    "Diese Angabe wurde hier und im Lesepult verschieden geändert.",
                    "This detail was changed differently here and in Lesepult."
                )
                .into();
                for (titel, k) in [
                    (tr!("Bisher", "Before"), "bisher"),
                    (tr!("Hier", "Here"), "hier"),
                    ("Lesepult", "lesepult"),
                ] {
                    f.staende
                        .push((titel.into(), wert_lesbar(conn, feld, &v[k])?));
                }
            }
            FrageArt::EintragEntfallen
            | FrageArt::NennungEntfallen
            | FrageArt::GebaeudeEntfallen => {
                let nennung = art == FrageArt::NennungEntfallen;
                let gebaeude = art == FrageArt::GebaeudeEntfallen;
                let kennung: String = conn.query_row(
                    "SELECT gegenstand FROM lesepult_fragen WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )?;
                let wo = fundstelle_zu(conn, &kennung)?;
                let stelle = wo.as_ref().map_or("", |w| w.1.as_str());
                f.ueberschrift = if nennung {
                    let wer = oder(
                        text(v, "geschrieben"),
                        tr!("Nennung ohne Namen", "Mention without a name"),
                    );
                    trf!(
                        "{wer} fehlt im Lesepult: {stelle}",
                        "{wer} is missing in Lesepult: {stelle}"
                    )
                } else if gebaeude {
                    trf!(
                        "{} fehlt im Lesepult: {stelle}",
                        "{} is missing in Lesepult: {stelle}",
                        gebaeude_lesbar(v)
                    )
                } else {
                    trf!(
                        "{} fehlt im Lesepult: {stelle}",
                        "{} is missing in Lesepult: {stelle}",
                        oder(text(v, "art"), tr!("Eintrag", "Entry"))
                    )
                };
                f.fundstelle = wo.map(|w| w.0);
                f.erklaerung = if nennung {
                    tr!(
                        "Im Lesepult steht diese Person nicht mehr in dem Eintrag.",
                        "In Lesepult this person is no longer in the entry."
                    )
                } else if gebaeude {
                    tr!(
                        "Im Lesepult steht dieses Gebäude nicht mehr in dem Eintrag.",
                        "In Lesepult this building is no longer in the entry."
                    )
                } else {
                    tr!(
                        "Im Lesepult gibt es diesen Eintrag nicht mehr.",
                        "This entry no longer exists in Lesepult."
                    )
                }
                .into();
                f.antworten[1].1 = tr!("Auch hier entfernen", "Remove it here too").into();
            }
            FrageArt::EintragGeloescht
            | FrageArt::NennungGeloescht
            | FrageArt::GebaeudeGeloescht => {
                if art == FrageArt::GebaeudeGeloescht {
                    let kennung: String = conn.query_row(
                        "SELECT gegenstand FROM lesepult_fragen WHERE id = ?1",
                        [id],
                        |r| r.get(0),
                    )?;
                    f.fundstelle = fundstelle_zu(conn, &kennung)?.map(|w| w.0);
                }
                f.ueberschrift = if art == FrageArt::NennungGeloescht {
                    let wer = oder(
                        text(v, "geschrieben"),
                        tr!("Nennung ohne Namen", "Mention without a name"),
                    );
                    trf!(
                        "Hier gelöscht: {wer} ({})",
                        "Deleted here: {wer} ({})",
                        text(v, "rolle")
                    )
                } else if art == FrageArt::GebaeudeGeloescht {
                    trf!("Hier gelöscht: {}", "Deleted here: {}", gebaeude_lesbar(v))
                } else {
                    trf!(
                        "Hier gelöscht: {}, {}",
                        "Deleted here: {}, {}",
                        text(v, "art"),
                        text(v, "angabe")
                    )
                };
                f.erklaerung = tr!(
                    "Das wurde hier gelöscht und im Lesepult inzwischen geändert.",
                    "This was deleted here and has since been changed in Lesepult."
                )
                .into();
                f.antworten = vec![
                    (
                        Antwort::Hier,
                        tr!("Gelöscht lassen", "Leave it deleted").into(),
                    ),
                    (
                        Antwort::Lesepult,
                        tr!("Wieder eintragen", "Enter it again").into(),
                    ),
                ];
            }
            FrageArt::Zaehlung => {
                let name = text(v, "name");
                f.ueberschrift = trf!(
                    "Welche Zählung ist „{name}“?",
                    "Which numbering is “{name}”?"
                );
                f.erklaerung = tr!("Das Lesepult nennt eine Zählung, die hier noch nicht zugeordnet \
                                ist. Bis zur Antwort fehlen ihre Einträge.", "Lesepult names a numbering that has not been assigned here yet. Until you answer, its entries are missing.")
                    .into();
                f.antworten = self
                    .zaehlungen()?
                    .into_iter()
                    .map(|z| (Antwort::Zaehlung(Some(z.id)), z.name))
                    .collect();
                f.antworten.push((
                    Antwort::Zaehlung(None),
                    tr!("Neu anlegen", "Create new").into(),
                ));
            }
            FrageArt::Band => {
                let frueher = v["frueher"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .filter_map(Value::as_str)
                            .map(|b| format!("„{b}“"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                f.ueberschrift = trf!(
                    "Zu welcher Quelle gehört Band „{}“?",
                    "Which source does volume “{}” belong to?",
                    text(v, "band")
                );
                f.erklaerung = trf!(
                    "Einträge darin standen bisher in {frueher}. Bis zur Antwort bleibt dort alles, \
                     wie es ist.",
                    "Until now its entries were in {frueher}. Until you answer, everything there stays as it is."
                );
                f.antworten = self
                    .conn
                    .prepare(
                        "SELECT DISTINCT s.id, coalesce(s.signatur, s.titel) FROM sources s \
                         JOIN lesepult_baende b ON b.source_id = s.id \
                         WHERE b.herkunft = (SELECT herkunft FROM lesepult_fragen WHERE id = ?1) \
                         ORDER BY s.id",
                    )?
                    .query_map([id], |r| Ok((Antwort::Quelle(Some(r.get(0)?)), r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                f.antworten.push((
                    Antwort::Quelle(None),
                    tr!("Neue Quelle anlegen", "Create new source").into(),
                ));
            }
            FrageArt::Person => {
                let name = text(v, "name");
                let wo = fundstelle_zu(conn, text(v, "nennung"))?;
                f.ueberschrift = trf!("Ist das {name}?", "Is this {name}?");
                f.erklaerung = trf!(
                    "Im Lesepult ist diese Person „{name}“ aus der Hausgeschichte zugeordnet. Hier \
                     ist das nicht mehr eindeutig: Die Person wurde geteilt, umbenannt oder gelöscht, \
                     oder nur eine Regel hat sie zugeordnet.",
                    "In Lesepult this person is assigned to “{name}” from Hausgeschichte. Here that is no longer clear: the person was split, renamed or deleted, or only a rule assigned them."
                );
                f.fundstelle = wo.map(|w| w.0);
                f.antworten = vec![(
                    Antwort::Hier,
                    tr!("Eigene Person lassen", "Keep as a separate person").into(),
                )];
                for p in v["kandidaten"].as_array().into_iter().flatten() {
                    let da: Option<(i64, String)> = conn
                        .query_row(
                            "SELECT id, trim(vorname || ' ' || nachname) FROM persons WHERE id = ?1",
                            [p.as_i64()],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    if let Some((id, name)) = da {
                        f.antworten
                            .push((Antwort::Person(id), trf!("Ja, {name}", "Yes, {name}")));
                    }
                }
            }
        }
        Ok(f)
    }

    /// Aus welchem Lesepult-Projekt eine Frage stammt.
    pub fn lesepult_frage_herkunft(&self, frage: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT herkunft FROM lesepult_fragen WHERE id = ?1",
                [frage],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Beantwortet eine Frage. `true` heißt: Die Übergabedatei muss danach noch einmal
    /// übernommen werden, weil sich erst jetzt Einträge daraus zuordnen lassen.
    pub fn lesepult_antworten(&mut self, frage: i64, antwort: &Antwort) -> Result<bool> {
        self.transaktion(|s| beantworten_in(s, frage, antwort))
    }
}

/// Siehe [`Projekt::lesepult_antworten`].
pub(crate) fn beantworten_in(s: &Schreiber, frage: i64, antwort: &Antwort) -> Result<bool> {
    let erneut = antworten_in(s, frage, antwort)?;
    aufraeumen(s)?;
    lesbar_ab_setzen(s)?;
    Ok(erneut)
}

fn stand_nachfuehren(
    s: &Schreiber,
    tabelle: &str,
    kennung: &str,
    feld: &str,
    wert: &Value,
) -> Result<()> {
    let alt: String = s.tx.query_row(
        &format!("SELECT stand FROM {tabelle} WHERE kennung = ?1"),
        [kennung],
        |r| r.get(0),
    )?;
    let mut stand: Felder = aus_text(&alt);
    stand.remove(feld);
    if let Some(w) = wert.as_str() {
        stand.insert(feld.into(), w.into());
    }
    s.tx.execute(
        &format!("UPDATE {tabelle} SET stand = ?1 WHERE kennung = ?2"),
        params![als_text(&stand), kennung],
    )?;
    Ok(())
}

fn antworten_in(s: &Schreiber, frage: i64, antwort: &Antwort) -> Result<bool> {
    let da: Option<(String, String, String, String)> =
        s.tx.query_row(
            "SELECT herkunft, art, gegenstand, inhalt FROM lesepult_fragen \
             WHERE id = ?1 AND status = 'offen'",
            [frage],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((herkunft, art, gegenstand, inhalt)) = da else {
        return Err(Fehler::Ungueltig(
            tr!(
                "Diese Frage ist inzwischen erledigt.",
                "This question has been settled in the meantime."
            )
            .into(),
        ));
    };
    let art = FrageArt::aus(&art);
    let v: Value = serde_json::from_str(&inhalt).unwrap_or(json!({}));
    let mut erneut = false;
    match (art, antwort) {
        (FrageArt::Feld, Antwort::Hier | Antwort::Lesepult) => {
            let (kennung, feld) = (text(&v, "kennung"), text(&v, "feld"));
            let (tabelle, spalte) = match text(&v, "an") {
                "eintrag" => ("lesepult_eintraege", "citation_id"),
                "gebaeude" => ("lesepult_zeilen", "building_id"),
                _ => ("lesepult_nennungen", "event_id"),
            };
            stand_nachfuehren(s, tabelle, kennung, feld, &v["lesepult"])?;
            let ziel: Option<i64> = s.tx.query_row(
                &format!("SELECT {spalte} FROM {tabelle} WHERE kennung = ?1"),
                [kennung],
                |r| r.get(0),
            )?;
            if let (Some(id), Antwort::Lesepult) = (ziel, antwort) {
                let wert = v["lesepult"].as_str();
                match spalte {
                    "citation_id" => eintrag_feld_schreiben(s, id, feld, wert)?,
                    "building_id" => zeilen::feld_schreiben(s, id, feld, wert)?,
                    _ => nennung_feld_schreiben(s, id, feld, wert)?,
                }
            }
        }
        (FrageArt::EintragEntfallen, Antwort::Hier) => {
            s.tx.execute(
                "UPDATE lesepult_eintraege SET entfallen = 1 WHERE kennung = ?1",
                [&gegenstand],
            )?;
        }
        (FrageArt::EintragEntfallen, Antwort::Lesepult) => {
            eintrag_loeschen(s, &gegenstand)?;
        }
        (FrageArt::NennungEntfallen, Antwort::Hier) => {
            s.tx.execute(
                "UPDATE lesepult_nennungen SET entfallen = 1 WHERE kennung = ?1",
                [&gegenstand],
            )?;
        }
        (FrageArt::NennungEntfallen, Antwort::Lesepult) => {
            eltern_loesen(s, "kennung = ?1", &gegenstand)?;
            s.tx.execute(
                "DELETE FROM events WHERE id = \
                 (SELECT event_id FROM lesepult_nennungen WHERE kennung = ?1)",
                [&gegenstand],
            )?;
            s.tx.execute(
                "DELETE FROM lesepult_nennungen WHERE kennung = ?1",
                [&gegenstand],
            )?;
        }
        (FrageArt::GebaeudeEntfallen, Antwort::Hier) => {
            s.tx.execute(
                "UPDATE lesepult_zeilen SET entfallen = 1 WHERE kennung = ?1",
                [&gegenstand],
            )?;
        }
        (FrageArt::GebaeudeEntfallen, Antwort::Lesepult) => {
            s.tx.execute(
                "DELETE FROM buildings WHERE id = \
                 (SELECT building_id FROM lesepult_zeilen WHERE kennung = ?1)",
                [&gegenstand],
            )?;
            s.tx.execute(
                "DELETE FROM lesepult_zeilen WHERE kennung = ?1",
                [&gegenstand],
            )?;
        }
        (FrageArt::GebaeudeGeloescht, Antwort::Hier) => {
            s.tx.execute(
                "UPDATE lesepult_zeilen SET stand = ?1 WHERE kennung = ?2",
                params![text(&v, "neu"), gegenstand],
            )?;
        }
        (FrageArt::GebaeudeGeloescht, Antwort::Lesepult) => {
            s.tx.execute(
                "DELETE FROM lesepult_zeilen WHERE kennung = ?1",
                [&gegenstand],
            )?;
            erneut = true;
        }
        (FrageArt::EintragGeloescht, Antwort::Hier) => {
            stand_nachfuehren(
                s,
                "lesepult_eintraege",
                &gegenstand,
                GELOESCHT,
                &v["abdruck"],
            )?;
        }
        (FrageArt::NennungGeloescht, Antwort::Hier) => {
            s.tx.execute(
                "UPDATE lesepult_nennungen SET stand = ?1 WHERE kennung = ?2",
                params![text(&v, "neu"), gegenstand],
            )?;
        }
        (FrageArt::EintragGeloescht, Antwort::Lesepult) => {
            s.tx.execute(
                "DELETE FROM lesepult_eintraege WHERE kennung = ?1",
                [&gegenstand],
            )?;
            erneut = true;
        }
        (FrageArt::NennungGeloescht, Antwort::Lesepult) => {
            s.tx.execute(
                "DELETE FROM lesepult_nennungen WHERE kennung = ?1",
                [&gegenstand],
            )?;
            erneut = true;
        }
        (FrageArt::Zaehlung, Antwort::Zaehlung(ziel)) => {
            let (id, neu) = match ziel {
                Some(z) => (*z, false),
                None => {
                    s.tx.execute("INSERT INTO zaehlungen (name) VALUES (?1)", [&gegenstand])?;
                    (s.tx.last_insert_rowid(), true)
                }
            };
            s.tx.execute(
                "INSERT INTO lesepult_zaehlungen (herkunft, name, zaehlung_id, angelegt) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![herkunft, gegenstand, id, neu],
            )?;
            erneut = true;
        }
        (FrageArt::Band, Antwort::Quelle(ziel)) => {
            let (id, neu) = match ziel {
                Some(q) => (*q, false),
                None => {
                    s.tx.execute(
                        "INSERT INTO sources (titel, zaehlung_id) \
                         SELECT titel || ', Band ' || ?2, (SELECT min(id) FROM zaehlungen) \
                         FROM lesepult_projekte WHERE herkunft = ?1",
                        params![herkunft, gegenstand],
                    )?;
                    (s.tx.last_insert_rowid(), true)
                }
            };
            s.tx.execute(
                "INSERT INTO lesepult_baende (herkunft, band, source_id, angelegt) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![herkunft, gegenstand, id, neu],
            )?;
            erneut = true;
        }
        (FrageArt::Person, Antwort::Hier) => {}
        (FrageArt::Person, Antwort::Person(ziel)) => {
            let eigene: Option<i64> = s
                .tx
                .query_row(
                    "SELECT e.person_id FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
                     WHERE n.kennung = ?1",
                    [text(&v, "nennung")],
                    |r| r.get(0),
                )
                .optional()?;
            match eigene {
                Some(p) if p != *ziel => personen_zusammenfuehren_in(s, *ziel, &[p])?,
                _ => {}
            }
        }
        _ => {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Diese Antwort passt nicht zur Frage.",
                    "This answer does not fit the question."
                )
                .into(),
            ));
        }
    }
    if art == FrageArt::Person {
        // bleibt gemerkt, sonst käme sie mit einer neuen Nennung der Gruppe wieder
        s.tx.execute(
            "UPDATE lesepult_fragen SET status = 'beantwortet' WHERE id = ?1",
            [frage],
        )?;
    } else {
        s.tx.execute("DELETE FROM lesepult_fragen WHERE id = ?1", [frage])?;
    }
    if erneut {
        s.tx.execute(
            "UPDATE lesepult_projekte SET pruefsumme = '' WHERE herkunft = ?1",
            [&herkunft],
        )?;
    }
    Ok(erneut)
}

/// Löst Vater und Mutter, die das Einlesen über diese Nennungen eingetragen hat.
pub(super) fn eltern_loesen(s: &Schreiber, bedingung: &str, wert: &str) -> Result<()> {
    for teil in ["vater", "mutter"] {
        s.tx.execute(
            &format!(
                "UPDATE persons SET {teil}_id = NULL WHERE id IN (SELECT e.person_id \
                 FROM lesepult_nennungen n JOIN events e ON e.id = n.event_id \
                 WHERE n.{teil}_gesetzt = 1 AND n.{bedingung})"
            ),
            [wert],
        )?;
    }
    Ok(())
}

/// Entfernt einen Eintrag samt Fundstelle und Zeile.
pub(super) fn eintrag_loeschen(s: &Schreiber, kennung: &str) -> Result<()> {
    eltern_loesen(s, "eintrag = ?1", kennung)?;
    let fundstelle: Option<i64> = s.tx.query_row(
        "SELECT citation_id FROM lesepult_eintraege WHERE kennung = ?1",
        [kennung],
        |r| r.get(0),
    )?;
    if let Some(f) = fundstelle {
        haeuser_der_nennungen(s, f)?;
        loeschen_in(s, f)?;
    }
    s.tx.execute(
        "DELETE FROM lesepult_eintraege WHERE kennung = ?1",
        [kennung],
    )?;
    Ok(())
}
