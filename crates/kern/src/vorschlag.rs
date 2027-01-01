//! Vorschläge einer KI zu Vorhandenem: zusammenführen, bestätigen, ändern, löschen. Entschieden
//! wird in der App; ein Vorschlag gilt nur, solange sein Gegenstand unverändert ist.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::abschrift::abschrift_setzen_in;
use crate::bearbeiten::{person_umbenennen_in, quelle_aendern_in};
use crate::durchgang::{durchgang_offen, lesbar_ab_setzen, stand_fundstelle, stand_quelle};
use crate::erfassen::{aufraeumen, loeschen_in, speichern_in};
use crate::familiennamen::{familienname_in, schreibung_festhalten};
use crate::gegenueber::verschieden_aufheben_in;
use crate::karte::zeichnen::{ZeichnungAngaben, ZeichnungArt, angaben_setzen, zeichnung};
use crate::personen::{als_verschieden_in, personen_zusammenfuehren_in};
use crate::ueber_haeuser::als_vater_sohn_in;
use crate::umkehr;
use crate::zaehlungen::quelle_verschieben_in;
use crate::{Erfassung, Fehler, NeueQuelle, Projekt, Result, Schreiber};

mod namen;
mod ordnung;

/// So viele Nennungen je Person stehen bei einem Vorschlag zum Zusammenführen.
const BELEGE: usize = 6;

/// Feld, bisher, neu.
pub type Zeile = (String, String, String);

/// Worum es geht und was danach gelten soll.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum VorschlagInhalt {
    /// Dauerhafte Kennungen; die erste Person bleibt.
    Zusammenfuehren {
        personen: Vec<String>,
    },
    /// Dauerhafte Kennungen: gleicher Name, aber nicht dieselbe Person.
    Verschieden {
        personen: Vec<String>,
    },
    /// Dauerhafte Kennungen.
    VaterSohn {
        vater: String,
        sohn: String,
    },
    /// Vorgeschlagene Zuordnung zweier Häuser bestätigen oder ablehnen.
    Zuordnung {
        zuordnung: i64,
        bestaetigen: bool,
    },
    FundstelleAendern {
        fundstelle: i64,
        neu: Box<Erfassung>,
    },
    FundstelleLoeschen {
        fundstelle: i64,
    },
    QuelleAendern {
        quelle: i64,
        neu: NeueQuelle,
    },
    /// Dauerhafte Kennungen: doch nicht als verschieden markiert.
    VerschiedenAufheben {
        personen: Vec<String>,
    },
    /// Dauerhafte Kennung; die Schreibung der Quelle bleibt an jeder Nennung.
    PersonUmbenennen {
        person: String,
        vorname: String,
        nachname: String,
    },
    /// Alle, die `formen` heißen, heißen danach `neu`.
    Familienname {
        formen: Vec<String>,
        neu: String,
    },
    /// Abschrift von einer anderen Quelle; `None` hebt es auf.
    Abschrift {
        quelle: i64,
        original: Option<i64>,
    },
    QuelleZaehlung {
        quelle: i64,
        zaehlung: i64,
    },
    /// Gleichartige Prüfgründe erledigen, ohne die Fundstelle selbst zu ändern.
    Prueffaelle {
        pruefart: String,
        einzelheit: Option<String>,
        regel: KiPruefregel,
        fundstellen: Vec<i64>,
    },
    /// Zuordnungsregel anlegen (ohne Nummer) oder ändern; `bedeutung` wie in der Projektdatei.
    RegelSpeichern {
        regel: Option<i64>,
        muster: String,
        bedeutung: String,
    },
    RegelLoeschen {
        regel: i64,
    },
    ZaehlungAnlegen {
        name: String,
        von: Option<i32>,
        bis: Option<i32>,
    },
    /// Passende Häuser zweier Zählungen suchen; jedes Paar bleibt zu bestätigen.
    ZuordnungenSuchen {
        alt: i64,
        neu: i64,
    },
    /// Alle offenen Paare zweier Zählungen bestätigen.
    ZuordnungenBestaetigen {
        alt: i64,
        neu: i64,
    },
    /// Zwei Häuser, gleich ob schon ein Paar: „sicher“, „abgelehnt“ oder wieder „vorschlag“.
    ZuordnungSetzen {
        haus: i64,
        ziel: i64,
        stand: String,
    },
    /// Eine Übergabe einlesen; nur mit [`Projekt::ki_lesepult_uebernehmen`].
    LesepultEinlesen {
        herkunft: String,
        titel: String,
        pruefsumme: String,
    },
    LesepultAntwort {
        frage: i64,
        antwort: crate::lesepult::Antwort,
    },
    /// Neue Übergaben eines Lesepult-Projekts von selbst übernehmen.
    LesepultSchalter {
        herkunft: String,
        an: bool,
    },
    LesepultEntfernen {
        herkunft: String,
    },
    /// Eine Tabelle als neue Quelle; nur mit [`Projekt::ki_importieren`].
    TabelleImportieren {
        datei: String,
        quellen: Vec<i64>,
        fundstellen: usize,
    },
    /// Ein Plan; nur mit [`Projekt::ki_importieren`].
    KarteImportieren {
        karte: i64,
        name: String,
    },
    /// Name, Häuser und Jahre eines gezeichneten Grundstücks oder einer Straße; nie die Form.
    ZeichnungAendern {
        zeichnung: i64,
        neu: ZeichnungAngaben,
    },
}

/// Die Regeln für Prüfgründe, die eine KI anwenden darf. Was Zeilen der Fundstelle umdeutet,
/// fehlt: Fundstellen werden im Lesepult bearbeitet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KiPruefregel {
    Bestaetigen,
    Tauschen,
    Belassen,
    GenitivEntfernen,
}

/// Ein offener Vorschlag, wie die App ihn zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct Vorschlag {
    pub id: i64,
    pub durchgang: i64,
    pub programm: String,
    pub inhalt: VorschlagInhalt,
    pub grund: String,
    pub titel: String,
    /// Was sich ändert: Feld, bisher, neu. Geht es um Personen, je Person: Name, leer, Nennungen.
    pub zeilen: Vec<Zeile>,
    /// Warum er sich nicht mehr annehmen lässt.
    pub hindernis: Option<String>,
}

/// Was eine KI an Vorhandenem selbst geändert hat.
#[derive(Debug, Clone, PartialEq)]
pub struct KiAenderung {
    pub id: i64,
    pub durchgang: i64,
    pub programm: String,
    /// Ortszeit, „2026-12-29T14:12“.
    pub zeit: String,
    pub inhalt: VorschlagInhalt,
    pub grund: String,
    pub titel: String,
    /// Wie bei [`Vorschlag::zeilen`], mit dem Stand vor der Änderung.
    pub zeilen: Vec<Zeile>,
}

/// Was aus einer Änderung wurde, bei der die KI sicher war.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KiErgebnis {
    /// Gilt; Nummer der Änderung.
    Geaendert(i64),
    /// Es geht um etwas, das schon ein Mensch entschieden hat: Nummer des Vorschlags.
    Vorgeschlagen(i64),
}

/// Hat das schon ein Mensch entschieden? Dann ändert eine KI es nicht selbst.
fn von_menschen_entschieden(conn: &Connection, v: &VorschlagInhalt) -> Result<bool> {
    let ja = |sql: &str, id: i64| -> Result<bool> { Ok(conn.query_row(sql, [id], |r| r.get(0))?) };
    match v {
        // „Verschieden“ ist schon ein Hindernis
        VorschlagInhalt::Zusammenfuehren { .. } | VorschlagInhalt::Verschieden { .. } => Ok(false),
        VorschlagInhalt::VaterSohn { sohn, .. } => Ok(conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM persons WHERE kennung = ?1 AND vater_id IS NOT NULL)",
            [sohn],
            |r| r.get(0),
        )?),
        VorschlagInhalt::Zuordnung { zuordnung, .. } => ja(
            "SELECT EXISTS (SELECT 1 FROM haus_zuordnungen WHERE id = ?1 AND status != 'vorschlag')",
            *zuordnung,
        ),
        VorschlagInhalt::FundstelleAendern { fundstelle, .. }
        | VorschlagInhalt::FundstelleLoeschen { fundstelle } => ja(
            "SELECT EXISTS (SELECT 1 FROM citations WHERE id = ?1 AND status = 'ok')",
            *fundstelle,
        ),
        VorschlagInhalt::VerschiedenAufheben { personen } => {
            namen::verschieden_von_menschen(conn, &personen_ids(conn, personen)?)
        }
        VorschlagInhalt::PersonUmbenennen { .. } | VorschlagInhalt::Familienname { .. } => {
            Ok(false)
        }
        VorschlagInhalt::Abschrift { quelle, .. } => namen::abschrift_von_menschen(conn, *quelle),
        VorschlagInhalt::QuelleAendern { quelle, .. }
        | VorschlagInhalt::QuelleZaehlung { quelle, .. } => {
            let eigen: Option<String> = conn
                .query_row(
                    "SELECT durchgang_stand FROM sources WHERE id = ?1 AND durchgang_id IS NOT NULL",
                    [quelle],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            Ok(eigen.is_none() || eigen != stand_quelle(conn, *quelle)?)
        }
        VorschlagInhalt::Prueffaelle { .. }
        | VorschlagInhalt::RegelSpeichern { .. }
        | VorschlagInhalt::RegelLoeschen { .. }
        | VorschlagInhalt::ZaehlungAnlegen { .. }
        | VorschlagInhalt::ZuordnungenSuchen { .. }
        | VorschlagInhalt::ZuordnungenBestaetigen { .. }
        | VorschlagInhalt::ZuordnungSetzen { .. }
        | VorschlagInhalt::LesepultEinlesen { .. }
        | VorschlagInhalt::LesepultAntwort { .. }
        | VorschlagInhalt::LesepultSchalter { .. }
        | VorschlagInhalt::LesepultEntfernen { .. }
        | VorschlagInhalt::TabelleImportieren { .. }
        | VorschlagInhalt::KarteImportieren { .. } => ordnung::von_menschen(conn, v),
        // gezeichnet hat es immer ein Mensch
        VorschlagInhalt::ZeichnungAendern { .. } => Ok(true),
    }
}

fn person_id(conn: &Connection, kennung: &str) -> Result<Option<i64>> {
    // nur die lebende Person: Eine zusammengeführte ist nicht mehr die, um die es ging
    Ok(conn
        .query_row(
            "SELECT id FROM persons WHERE kennung = ?1",
            [kennung],
            |r| r.get(0),
        )
        .optional()?)
}

fn personen_ids(conn: &Connection, kennungen: &[String]) -> Result<Vec<i64>> {
    let mut ids = Vec::new();
    for k in kennungen {
        ids.extend(person_id(conn, k)?);
    }
    Ok(ids)
}

fn person_text(conn: &Connection, id: i64) -> Result<String> {
    Ok(conn.query_row(
        "SELECT trim(vorname || ' ' || nachname) || coalesce((SELECT ' (' || ?2 || ' ' || \
         group_concat(DISTINCT h.hausnummer) || ')' FROM events e JOIN houses h ON h.id = e.haus_id \
         WHERE e.person_id = p.id), '') FROM persons p WHERE id = ?1",
        params![id, tr!("Haus", "house")],
        |r| r.get(0),
    )?)
}

/// Namen dieser Personen; `None`, wenn es eine nicht mehr gibt.
fn namen_von(conn: &Connection, kennungen: &[&String]) -> Result<Option<String>> {
    let mut namen = Vec::new();
    for k in kennungen {
        let name: Option<String> = conn
            .query_row(
                "SELECT vorname || ' ' || nachname FROM persons WHERE kennung = ?1",
                [k],
                |r| r.get(0),
            )
            .optional()?;
        let Some(name) = name else { return Ok(None) };
        namen.push(name);
    }
    Ok(Some(namen.join("; ")))
}

/// Wie viele Paare unter diesen Personen sind als verschieden markiert?
fn verschiedene_paare(conn: &Connection, kennungen: &[String]) -> Result<i64> {
    let liste = serde_json::to_string(kennungen).unwrap_or_default();
    Ok(conn.query_row(
        "SELECT count(*) FROM personen_verschieden v \
         JOIN persons a ON a.id = v.a JOIN persons b ON b.id = v.b \
         WHERE a.kennung IN (SELECT value FROM json_each(?1)) \
         AND b.kennung IN (SELECT value FROM json_each(?1))",
        [liste],
        |r| r.get(0),
    )?)
}

/// Stand des Gegenstands; `None`, wenn es ihn nicht mehr gibt.
fn stand(conn: &Connection, v: &VorschlagInhalt) -> Result<Option<String>> {
    match v {
        VorschlagInhalt::Zusammenfuehren { personen } => {
            namen_von(conn, &personen.iter().collect::<Vec<_>>())
        }
        VorschlagInhalt::Verschieden { personen }
        | VorschlagInhalt::VerschiedenAufheben { personen } => {
            let paare = verschiedene_paare(conn, personen)?;
            Ok(namen_von(conn, &personen.iter().collect::<Vec<_>>())?
                .map(|n| format!("{n} | {paare}")))
        }
        VorschlagInhalt::VaterSohn { vater, sohn } => {
            let Some(namen) = namen_von(conn, &[vater, sohn])? else {
                return Ok(None);
            };
            let bisher: Option<i64> = conn.query_row(
                "SELECT vater_id FROM persons WHERE kennung = ?1",
                [sohn],
                |r| r.get(0),
            )?;
            Ok(Some(format!("{namen} | {}", bisher.unwrap_or_default())))
        }
        VorschlagInhalt::Zuordnung { zuordnung, .. } => Ok(conn
            .query_row(
                "SELECT haus_id || ' ' || ziel_id || ' ' || status FROM haus_zuordnungen WHERE id = ?1",
                [zuordnung],
                |r| r.get(0),
            )
            .optional()?),
        VorschlagInhalt::FundstelleAendern { fundstelle, .. }
        | VorschlagInhalt::FundstelleLoeschen { fundstelle } => stand_fundstelle(conn, *fundstelle),
        VorschlagInhalt::QuelleAendern { quelle, .. }
        | VorschlagInhalt::Abschrift { quelle, .. } => stand_quelle(conn, *quelle),
        VorschlagInhalt::QuelleZaehlung { quelle, .. } => Ok(conn
            .query_row(
                "SELECT titel || ' ' || zaehlung_id FROM sources WHERE id = ?1",
                [quelle],
                |r| r.get(0),
            )
            .optional()?),
        VorschlagInhalt::PersonUmbenennen { person, .. } => namen::stand_person(conn, person),
        VorschlagInhalt::Familienname { formen, neu } => namen::stand_formen(conn, formen, neu),
        VorschlagInhalt::Prueffaelle { .. }
        | VorschlagInhalt::RegelSpeichern { .. }
        | VorschlagInhalt::RegelLoeschen { .. }
        | VorschlagInhalt::ZaehlungAnlegen { .. }
        | VorschlagInhalt::ZuordnungenSuchen { .. }
        | VorschlagInhalt::ZuordnungenBestaetigen { .. }
        | VorschlagInhalt::ZuordnungSetzen { .. }
        | VorschlagInhalt::LesepultEinlesen { .. }
        | VorschlagInhalt::LesepultAntwort { .. }
        | VorschlagInhalt::LesepultSchalter { .. }
        | VorschlagInhalt::LesepultEntfernen { .. }
        | VorschlagInhalt::TabelleImportieren { .. }
        | VorschlagInhalt::KarteImportieren { .. } => ordnung::stand(conn, v),
        VorschlagInhalt::ZeichnungAendern { zeichnung: z, .. } => zeichnung(conn, *z)?
            .map(|z| als_json(&z.angaben()))
            .transpose(),
    }
}

fn hindernis(conn: &Connection, v: &VorschlagInhalt, vorher: &str) -> Result<Option<String>> {
    let aus_lesepult: bool = match v {
        VorschlagInhalt::FundstelleAendern { fundstelle, .. }
        | VorschlagInhalt::FundstelleLoeschen { fundstelle } => conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM lesepult_fundstellen WHERE id = ?1)",
            [fundstelle],
            |r| r.get(0),
        )?,
        VorschlagInhalt::QuelleAendern { quelle, .. } => conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM lesepult_baende WHERE source_id = ?1)",
            [quelle],
            |r| r.get(0),
        )?,
        _ => false,
    };
    if aus_lesepult {
        return Ok(Some(
            tr!(
                "Das kommt aus dem Lesepult und wird dort berichtigt.",
                "This comes from Lesepult and is corrected there."
            )
            .into(),
        ));
    }
    match stand(conn, v)? {
        None => {
            return Ok(Some(
                tr!(
                    "Das gibt es inzwischen nicht mehr.",
                    "This no longer exists."
                )
                .into(),
            ));
        }
        Some(s) if s != vorher => {
            return Ok(Some(
                tr!(
                    "Das wurde inzwischen geändert.",
                    "This has been changed in the meantime."
                )
                .into(),
            ));
        }
        Some(_) => {}
    }
    if let VorschlagInhalt::Zusammenfuehren { personen } = v
        && verschiedene_paare(conn, personen)? > 0
    {
        return Ok(Some(
            tr!(
                "Diese Personen sind als verschieden markiert.",
                "These persons are marked as different."
            )
            .into(),
        ));
    }
    Ok(None)
}

fn ausfuehren(s: &Schreiber, v: &VorschlagInhalt) -> Result<()> {
    match v {
        VorschlagInhalt::Zusammenfuehren { personen } => {
            let ids = personen_ids(&s.tx, personen)?;
            let (erste, andere) = ids.split_first().ok_or_else(|| {
                Fehler::Ungueltig(
                    tr!("Es braucht zwei Personen.", "Two persons are needed.").into(),
                )
            })?;
            personen_zusammenfuehren_in(s, *erste, andere)?;
        }
        VorschlagInhalt::Verschieden { personen } => {
            als_verschieden_in(s, &personen_ids(&s.tx, personen)?)?;
        }
        VorschlagInhalt::VaterSohn { vater, sohn } => {
            // Gibt es einen nicht mehr, meldet das schon `hindernis`
            if let (Some(v), Some(k)) = (person_id(&s.tx, vater)?, person_id(&s.tx, sohn)?) {
                als_vater_sohn_in(s, v, k)?;
            }
        }
        VorschlagInhalt::Zuordnung {
            zuordnung,
            bestaetigen,
        } => {
            let status = if *bestaetigen { "sicher" } else { "abgelehnt" };
            s.tx.execute(
                "UPDATE haus_zuordnungen SET status = ?1 WHERE id = ?2",
                params![status, zuordnung],
            )?;
        }
        VorschlagInhalt::FundstelleAendern { fundstelle, neu } => {
            speichern_in(s, Some(*fundstelle), neu, None)?;
            aufraeumen(s)?;
        }
        VorschlagInhalt::FundstelleLoeschen { fundstelle } => {
            loeschen_in(s, *fundstelle)?;
            aufraeumen(s)?;
            lesbar_ab_setzen(s)?;
        }
        VorschlagInhalt::QuelleAendern { quelle, neu } => quelle_aendern_in(&s.tx, *quelle, neu)?,
        VorschlagInhalt::VerschiedenAufheben { personen } => {
            verschieden_aufheben_in(s, &personen_ids(&s.tx, personen)?)?;
        }
        VorschlagInhalt::PersonUmbenennen {
            person,
            vorname,
            nachname,
        } => {
            if let Some(id) = person_id(&s.tx, person)? {
                schreibung_festhalten(&s.tx, "person_id = ?1", id)?;
                person_umbenennen_in(&s.tx, id, vorname, nachname)?;
            }
        }
        VorschlagInhalt::Familienname { formen, neu } => {
            familienname_in(s, formen, neu)?;
        }
        VorschlagInhalt::Abschrift { quelle, original } => {
            abschrift_setzen_in(s, *quelle, *original)?;
        }
        VorschlagInhalt::QuelleZaehlung { quelle, zaehlung } => {
            quelle_verschieben_in(s, *quelle, *zaehlung)?;
        }
        VorschlagInhalt::Prueffaelle { .. }
        | VorschlagInhalt::RegelSpeichern { .. }
        | VorschlagInhalt::RegelLoeschen { .. }
        | VorschlagInhalt::ZaehlungAnlegen { .. }
        | VorschlagInhalt::ZuordnungenSuchen { .. }
        | VorschlagInhalt::ZuordnungenBestaetigen { .. }
        | VorschlagInhalt::ZuordnungSetzen { .. }
        | VorschlagInhalt::LesepultEinlesen { .. }
        | VorschlagInhalt::LesepultAntwort { .. }
        | VorschlagInhalt::LesepultSchalter { .. }
        | VorschlagInhalt::LesepultEntfernen { .. }
        | VorschlagInhalt::TabelleImportieren { .. }
        | VorschlagInhalt::KarteImportieren { .. } => ordnung::ausfuehren(s, v)?,
        VorschlagInhalt::ZeichnungAendern { zeichnung, neu } => {
            angaben_setzen(s, *zeichnung, neu)?;
        }
    }
    Ok(())
}

/// Hält eine geltende Änderung fest, mit allem, was sie zurücknimmt.
fn eintragen(
    s: &Schreiber,
    durchgang: i64,
    inhalt: &VorschlagInhalt,
    (titel, zeilen): (&str, &[Zeile]),
    grund: &str,
    umkehr: &[umkehr::Eintrag],
) -> Result<i64> {
    s.tx.execute(
        "INSERT INTO ki_aenderungen (durchgang_id, inhalt, titel, zeilen, grund, zeit, umkehr) \
         VALUES (?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M', 'now', 'localtime'), ?6)",
        params![
            durchgang,
            als_json(inhalt)?,
            titel,
            als_json(&zeilen)?,
            grund.trim(),
            als_json(&umkehr)?
        ],
    )?;
    Ok(s.tx.last_insert_rowid())
}

fn als_json(v: &impl Serialize) -> Result<String> {
    serde_json::to_string(v).map_err(|e| {
        Fehler::Ungueltig(trf!(
            "Vorschlag nicht speicherbar: {e}",
            "Suggestion cannot be saved: {e}"
        ))
    })
}

/// Geht es um dasselbe? Bei mehreren Personen genügt ein gemeinsames Paar.
fn gleich(a: &VorschlagInhalt, b: &VorschlagInhalt) -> bool {
    match (a, b) {
        (
            VorschlagInhalt::Zusammenfuehren { personen: a },
            VorschlagInhalt::Zusammenfuehren { personen: b },
        )
        | (
            VorschlagInhalt::Verschieden { personen: a },
            VorschlagInhalt::Verschieden { personen: b },
        )
        | (
            VorschlagInhalt::VerschiedenAufheben { personen: a },
            VorschlagInhalt::VerschiedenAufheben { personen: b },
        ) => a.iter().filter(|k| b.contains(k)).count() > 1,
        _ => a == b,
    }
}

fn nennungen_text(e: &Erfassung) -> String {
    let zeile = |n: &crate::ErfassteNennung| {
        let mut t = format!("{} {}", n.vorname.trim(), n.nachname.trim())
            .trim()
            .to_string();
        for x in [&n.zusatz, &n.beruf] {
            if !x.trim().is_empty() {
                t.push_str(&format!(", {}", x.trim()));
            }
        }
        if let Some(j) = n.jahr {
            t.push_str(&format!(", {j}"));
        }
        let folge = match n.folge {
            Some(crate::Folge::Gemeinsam) => tr!(
                ", gemeinsam mit voriger",
                ", together with the previous one"
            ),
            Some(crate::Folge::Nachfolger) => tr!(", Nachfolger", ", successor"),
            None => "",
        };
        format!("{}: {t}{folge}", n.rolle.trim())
    };
    e.nennungen.iter().map(zeile).collect::<Vec<_>>().join("\n")
}

impl Projekt {
    /// Legt einen Vorschlag an und gibt seine Nummer zurück. Er wird probeweise ausgeführt:
    /// Was sich nicht annehmen ließe, wird gar nicht erst vorgeschlagen.
    pub fn vorschlagen(
        &mut self,
        durchgang: i64,
        inhalt: &VorschlagInhalt,
        grund: &str,
    ) -> Result<i64> {
        let (vorher, veraltet) = self.vorschlag_pruefen(durchgang, inhalt, grund, false)?;
        let json = als_json(inhalt)?;
        self.transaktion(|s| {
            durchgang_offen(&s.tx, durchgang)?;
            for id in veraltet {
                s.tx.execute("DELETE FROM vorschlaege WHERE id = ?1", [id])?;
            }
            s.tx.execute(
                "INSERT INTO vorschlaege (durchgang_id, inhalt, vorher, grund) VALUES (?1, ?2, ?3, ?4)",
                params![durchgang, json, vorher, grund.trim()],
            )?;
            Ok(s.tx.last_insert_rowid())
        })
    }

    /// Eine Änderung, bei der die KI sicher ist: Sie gilt sofort, bleibt gekennzeichnet und lässt
    /// sich einzeln zurücknehmen. Was schon ein Mensch entschieden hat, wird nur vorgeschlagen.
    pub fn ki_aendern(
        &mut self,
        durchgang: i64,
        inhalt: &VorschlagInhalt,
        grund: &str,
    ) -> Result<KiErgebnis> {
        if von_menschen_entschieden(&self.conn, inhalt)? {
            return self
                .vorschlagen(durchgang, inhalt, grund)
                .map(KiErgebnis::Vorgeschlagen);
        }
        let (vorher, ersetzt) = self.vorschlag_pruefen(durchgang, inhalt, grund, true)?;
        let (titel, zeilen) = self.beschreiben(inhalt)?;
        self.mit_sicherung(durchgang, |s| {
            // seit dem Nachsehen kann die App etwas geändert haben
            if let Some(h) = hindernis(&s.tx, inhalt, &vorher)? {
                return Err(Fehler::Ungueltig(h));
            }
            if von_menschen_entschieden(&s.tx, inhalt)? {
                return Err(Fehler::Belegt);
            }
            let ((), umkehr) = umkehr::aufzeichnen(s, |s| ausfuehren(s, inhalt))?;
            for id in ersetzt {
                s.tx.execute("DELETE FROM vorschlaege WHERE id = ?1", [id])?;
            }
            let id = eintragen(s, durchgang, inhalt, (&titel, &zeilen), grund, &umkehr)?;
            Ok((KiErgebnis::Geaendert(id), true))
        })
    }

    /// Änderungen einer KI, die noch kein Mensch angesehen hat, die neueste zuerst.
    pub fn ki_aenderungen(&self) -> Result<Vec<KiAenderung>> {
        type Roh = (i64, i64, String, String, String, String, String, String);
        let roh: Vec<Roh> = self
            .conn
            .prepare(
                "SELECT a.id, a.durchgang_id, d.programm, a.zeit, a.inhalt, a.grund, a.titel, a.zeilen \
                 FROM ki_aenderungen a JOIN durchgaenge d ON d.id = a.durchgang_id \
                 WHERE a.status = 'offen' ORDER BY a.id DESC",
            )?
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(roh
            .into_iter()
            .filter_map(
                |(id, durchgang, programm, zeit, inhalt, grund, titel, zeilen)| {
                    Some(KiAenderung {
                        id,
                        durchgang,
                        programm,
                        zeit,
                        // aus einer neueren Fassung: hier nicht zu verstehen
                        inhalt: serde_json::from_str(&inhalt).ok()?,
                        grund,
                        titel,
                        zeilen: serde_json::from_str(&zeilen).unwrap_or_default(),
                    })
                },
            )
            .collect())
    }

    /// Ein Mensch hat die Änderung angesehen und lässt sie gelten.
    pub fn ki_aenderung_geprueft(&mut self, id: i64) -> Result<()> {
        self.transaktion(|s| {
            let n = s.tx.execute(
                "UPDATE ki_aenderungen SET status = 'geprueft' WHERE id = ?1 AND status = 'offen'",
                [id],
            )?;
            if n > 0 {
                ordnung::prueffaelle_bestaetigen(&s.tx, id)?;
            }
            Ok(())
        })
    }

    /// Nimmt eine Änderung zurück. Dasselbe ändert oder schlägt die KI nicht noch einmal vor.
    pub fn ki_aenderung_zuruecknehmen(&mut self, id: i64) -> Result<()> {
        self.aenderung_umkehren(id, false)
    }

    /// Die KI nimmt eine eigene Änderung zurück, solange sie niemand geprüft hat. Das ist keine
    /// Entscheidung des Nutzers und sperrt nichts.
    pub fn ki_aenderung_verwerfen(&mut self, durchgang: i64, id: i64) -> Result<()> {
        let eigen: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM ki_aenderungen WHERE id = ?1 AND durchgang_id = ?2 \
             AND status = 'offen')",
            [id, durchgang],
            |r| r.get(0),
        )?;
        if !eigen {
            return Err(Fehler::Ungueltig(trf!(
                "Durchgang {durchgang} hat keine ungeprüfte Änderung {id}.",
                "Pass {durchgang} has no unreviewed change {id}."
            )));
        }
        self.aenderung_umkehren(id, true)
    }

    fn aenderung_umkehren(&mut self, id: i64, verwerfen: bool) -> Result<()> {
        // Eingeschaltet nähmen Fremdschlüssel beim Entfernen Späteres mit; umschalten lässt es
        // sich nur außerhalb einer Transaktion
        self.conn.pragma_update(None, "foreign_keys", false)?;
        let ergebnis = self.transaktion(|s| {
            let umkehr: Option<String> =
                s.tx.query_row(
                    "SELECT umkehr FROM ki_aenderungen WHERE id = ?1 AND status != 'zurueckgenommen'",
                    [id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(umkehr) = umkehr else {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Diese Änderung ist schon zurückgenommen.",
                        "This change has already been undone."
                    )
                    .into(),
                ));
            };
            let umkehr: Vec<umkehr::Eintrag> = serde_json::from_str(&umkehr).map_err(|e| {
                Fehler::Ungueltig(trf!(
                    "Änderung nicht lesbar: {e}",
                    "Change cannot be read: {e}"
                ))
            })?;
            umkehr::zuruecknehmen(s, &umkehr)?;
            s.tx.execute(
                if verwerfen {
                    "DELETE FROM ki_aenderungen WHERE id = ?1"
                } else {
                    "UPDATE ki_aenderungen SET status = 'zurueckgenommen' WHERE id = ?1"
                },
                [id],
            )?;
            Ok(())
        });
        self.conn.pragma_update(None, "foreign_keys", true)?;
        ergebnis?;
        self.transaktion(|s| {
            aufraeumen(s)?;
            lesbar_ab_setzen(s)
        })
    }

    /// Nimmt die ungeprüften Änderungen eines Durchgangs zurück (mit `alles` auch geprüfte), die
    /// letzte zuerst. Gibt zurück, wie viele es waren und wie viele bleiben mussten.
    pub(crate) fn ki_aenderungen_zuruecknehmen(
        &mut self,
        durchgang: i64,
        alles: bool,
        verwerfen: bool,
    ) -> Result<(usize, usize)> {
        let liste: Vec<(i64, bool)> = self
            .conn
            .prepare(
                "SELECT id, status = 'offen' FROM ki_aenderungen WHERE durchgang_id = ?1 \
                 AND status != 'zurueckgenommen' ORDER BY id DESC",
            )?
            .query_map([durchgang], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let (mut zurueck, mut geblieben) = (0, 0);
        for (id, offen) in liste {
            if !offen && !alles {
                geblieben += 1;
                continue;
            }
            match self.aenderung_umkehren(id, verwerfen) {
                Ok(()) => zurueck += 1,
                Err(Fehler::Ungueltig(_)) => geblieben += 1,
                Err(e) => return Err(e),
            }
        }
        Ok((zurueck, geblieben))
    }

    /// Lässt sich das vorschlagen oder ändern? Gibt den heutigen Stand zurück und die offenen
    /// Vorschläge, die damit hinfällig sind; mit `gleich_aendern` auch gültige zum selben.
    fn vorschlag_pruefen(
        &mut self,
        durchgang: i64,
        inhalt: &VorschlagInhalt,
        grund: &str,
        gleich_aendern: bool,
    ) -> Result<(String, Vec<i64>)> {
        let ungueltig = |t: &str| Err(Fehler::Ungueltig(t.into()));
        if grund.trim().is_empty() {
            return ungueltig(tr!(
                "Ein Vorschlag braucht eine Begründung.",
                "A suggestion needs a reason."
            ));
        }
        durchgang_offen(&self.conn, durchgang)?;
        let Some(vorher) = stand(&self.conn, inhalt)? else {
            return ungueltig(tr!(
                "Das, worum es geht, gibt es nicht.",
                "What this is about does not exist."
            ));
        };
        if let Some(h) = hindernis(&self.conn, inhalt, &vorher)? {
            return ungueltig(&h);
        }
        match inhalt {
            VorschlagInhalt::FundstelleAendern { fundstelle, neu } => {
                let da = self.erfassung_von(*fundstelle)?.unwrap_or_default();
                let fremd = neu.nennungen.iter().any(|n| {
                    n.ereignis.is_some() && !da.nennungen.iter().any(|d| d.ereignis == n.ereignis)
                });
                if fremd {
                    return ungueltig(tr!(
                        "Eine der Nennungen gehört nicht zu dieser Fundstelle.",
                        "One of the mentions does not belong to this source entry."
                    ));
                }
                // Neu angelegt verlöre eine bestehende Nennung still ihr Datum und ihre Notizen
                let dazu = neu.nennungen.iter().any(|n| n.ereignis.is_none());
                let weg: Vec<String> = da
                    .nennungen
                    .iter()
                    .filter(|d| !neu.nennungen.iter().any(|n| n.ereignis == d.ereignis))
                    .map(|d| {
                        let nr = d.ereignis.map(|e| e.to_string()).unwrap_or_default();
                        format!("{nr} ({} {})", d.vorname, d.nachname)
                    })
                    .collect();
                if dazu && !weg.is_empty() {
                    return ungueltig(&trf!(
                        "Bei Personen, die schon dastehen, gehört die Nummer ihrer Nennung dazu \
                         („nennung“). Es fehlt: {}. Soll eine wegfallen und eine andere \
                         dazukommen, bitte nacheinander vorschlagen.",
                        "For persons already listed, the number of their mention is required (“nennung”). Missing: {}. If one is to go and another to be added, please suggest one after the other.",
                        weg.join(", ")
                    ));
                }
            }
            VorschlagInhalt::Zusammenfuehren { personen }
            | VorschlagInhalt::Verschieden { personen }
            | VorschlagInhalt::VerschiedenAufheben { personen } => {
                let mut einzeln = personen.clone();
                einzeln.sort();
                einzeln.dedup();
                if einzeln.len() < 2 || einzeln.len() != personen.len() {
                    return ungueltig(tr!(
                        "Es braucht mindestens zwei Personen, jede nur einmal.",
                        "At least two persons are needed, each only once."
                    ));
                }
            }
            _ => {}
        }
        let bisher: Vec<(i64, String, String, String)> = self
            .conn
            .prepare(
                "SELECT id, inhalt, status, vorher FROM vorschlaege \
                 WHERE status IN ('offen', 'abgelehnt') \
                 UNION ALL SELECT id, inhalt, 'abgelehnt', '' FROM ki_aenderungen \
                 WHERE status = 'zurueckgenommen'",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        // offene zum selben Gegenstand, die sich nicht mehr annehmen lassen: Der neue ersetzt sie
        let mut veraltet = Vec::new();
        for (id, alt, status, damals) in bisher {
            let Ok(alt) = serde_json::from_str::<VorschlagInhalt>(&alt) else {
                continue;
            };
            if !gleich(&alt, inhalt) {
                continue;
            }
            if status != "offen" {
                return ungueltig(tr!(
                    "Dieser Vorschlag wurde schon abgelehnt.",
                    "This suggestion has already been rejected."
                ));
            }
            if !gleich_aendern && hindernis(&self.conn, &alt, &damals)?.is_none() {
                return ungueltig(tr!(
                    "Dieser Vorschlag liegt schon vor.",
                    "This suggestion already exists."
                ));
            }
            veraltet.push(id);
        }
        {
            let probe = Schreiber {
                tx: self
                    .conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?,
            };
            ausfuehren(&probe, inhalt)?;
            if stand(&probe.tx, inhalt)?.is_some_and(|s| s == vorher) {
                return ungueltig(tr!(
                    "Der Vorschlag ändert nichts.",
                    "The suggestion does not change anything."
                ));
            }
            // ohne `commit` bleibt nichts davon
        }
        Ok((vorher, veraltet))
    }

    /// Die offenen Vorschläge, der älteste zuerst.
    pub fn vorschlaege(&self) -> Result<Vec<Vorschlag>> {
        let roh: Vec<(i64, i64, String, String, String, String)> = self
            .conn
            .prepare(
                "SELECT v.id, v.durchgang_id, d.programm, v.inhalt, v.vorher, v.grund \
                 FROM vorschlaege v JOIN durchgaenge d ON d.id = v.durchgang_id \
                 WHERE v.status = 'offen' ORDER BY v.id",
            )?
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut aus = Vec::new();
        for (id, durchgang, programm, inhalt, vorher, grund) in roh {
            // aus einer neueren Fassung: hier nicht zu verstehen
            let Ok(inhalt) = serde_json::from_str::<VorschlagInhalt>(&inhalt) else {
                continue;
            };
            let (titel, zeilen) = self.beschreiben(&inhalt)?;
            aus.push(Vorschlag {
                id,
                durchgang,
                programm,
                hindernis: hindernis(&self.conn, &inhalt, &vorher)?,
                inhalt,
                grund,
                titel,
                zeilen,
            });
        }
        Ok(aus)
    }

    /// Namen und je Person eine Zeile mit ihren Nennungen.
    fn personen_beschreiben(&self, personen: &[String]) -> Result<(Vec<String>, Vec<Zeile>)> {
        let mut namen = Vec::new();
        let mut zeilen = Vec::new();
        for k in personen {
            let Some(id) = person_id(&self.conn, k)? else {
                namen.push(
                    tr!(
                        "eine Person, die es nicht mehr gibt",
                        "a person who no longer exists"
                    )
                    .into(),
                );
                continue;
            };
            let name = person_text(&self.conn, id)?;
            let nennungen: Vec<String> = self
                .person_ansicht(id)?
                .into_iter()
                .flat_map(|a| a.haeuser)
                .flat_map(|h| h.nennungen)
                .map(|n| {
                    let jahr = n.jahr.map(|j| format!(" {j}")).unwrap_or_default();
                    let ki = match n.pruefstand.text() {
                        "" => String::new(),
                        t => format!(" ({t})"),
                    };
                    format!(
                        "{}, {}: {}{jahr}{ki}",
                        n.quelle,
                        n.angabe,
                        crate::anzeige::rolle(&n.rolle)
                    )
                })
                .collect();
            let mut text = nennungen
                .iter()
                .take(BELEGE)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            if nennungen.len() > BELEGE {
                text.push_str(&trf!(
                    "\nund {} weitere",
                    "\nand {} more",
                    nennungen.len() - BELEGE
                ));
            }
            zeilen.push((name.clone(), String::new(), text));
            namen.push(name);
        }
        Ok((namen, zeilen))
    }

    fn beschreiben(&self, v: &VorschlagInhalt) -> Result<(String, Vec<Zeile>)> {
        let wo = |id: i64| -> Result<String> {
            Ok(match self.fundstelle(id)? {
                Some(f) => {
                    let haus = f
                        .haus
                        .map(|h| trf!(", Haus {h}", ", house {h}"))
                        .unwrap_or_default();
                    format!("{}, {}{haus}", f.quelle_titel, f.angabe)
                }
                None => tr!("gelöschte Fundstelle", "deleted source entry").into(),
            })
        };
        let anders = |paare: Vec<(&str, String, String)>| {
            paare
                .into_iter()
                .map(|(f, a, b)| (f.to_string(), a.trim().to_string(), b.trim().to_string()))
                .filter(|(_, a, b)| a != b)
                .collect()
        };
        Ok(match v {
            VorschlagInhalt::Zusammenfuehren { personen } => {
                let (namen, zeilen) = self.personen_beschreiben(personen)?;
                let namen = namen.join(tr!(" und ", " and "));
                (trf!("Zusammenführen: {namen}", "Merge: {namen}"), zeilen)
            }
            VorschlagInhalt::Verschieden { personen } => {
                let (namen, zeilen) = self.personen_beschreiben(personen)?;
                let namen = namen.join(tr!(" und ", " and "));
                (
                    trf!(
                        "Verschiedene Personen: {namen}",
                        "Different persons: {namen}"
                    ),
                    zeilen,
                )
            }
            VorschlagInhalt::VerschiedenAufheben { personen } => {
                let (namen, zeilen) = self.personen_beschreiben(personen)?;
                let namen = namen.join(tr!(" und ", " and "));
                (
                    trf!(
                        "Nicht mehr als verschieden markiert: {namen}",
                        "No longer marked as different: {namen}"
                    ),
                    zeilen,
                )
            }
            VorschlagInhalt::PersonUmbenennen {
                person,
                vorname,
                nachname,
            } => namen::umbenennen_beschreiben(&self.conn, person, vorname, nachname)?,
            VorschlagInhalt::Familienname { formen, neu } => {
                namen::familienname_beschreiben(&self.conn, formen, neu)?
            }
            VorschlagInhalt::Abschrift { quelle, original } => {
                namen::abschrift_beschreiben(&self.conn, *quelle, *original)?
            }
            VorschlagInhalt::QuelleZaehlung { quelle, zaehlung } => {
                namen::zaehlung_beschreiben(&self.conn, *quelle, *zaehlung)?
            }
            VorschlagInhalt::VaterSohn { vater, sohn } => {
                let (namen, zeilen) = self.personen_beschreiben(&[vater.clone(), sohn.clone()])?;
                (
                    trf!(
                        "Vater und Sohn: {} ist Vater von {}",
                        "Father and son: {} is the father of {}",
                        namen[0],
                        namen[1]
                    ),
                    zeilen,
                )
            }
            VorschlagInhalt::Zuordnung {
                zuordnung,
                bestaetigen,
            } => {
                let haeuser: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT ?2 || a.hausnummer || ' (' || za.name || ?3 || \
                         b.hausnummer || ' (' || zb.name || ')' FROM haus_zuordnungen z \
                         JOIN houses a ON a.id = z.haus_id JOIN zaehlungen za ON za.id = a.zaehlung_id \
                         JOIN houses b ON b.id = z.ziel_id JOIN zaehlungen zb ON zb.id = b.zaehlung_id \
                         WHERE z.id = ?1",
                        params![
                            zuordnung,
                            tr!("Nr. ", "no. "),
                            tr!(") und Nr. ", ") and no. ")
                        ],
                        |r| r.get(0),
                    )
                    .optional()?;
                let haeuser = haeuser
                    .unwrap_or_else(|| tr!("gelöschte Zuordnung", "deleted assignment").into());
                let titel = if *bestaetigen {
                    trf!("Dasselbe Haus: {haeuser}", "The same house: {haeuser}")
                } else {
                    trf!(
                        "Nicht dasselbe Haus: {haeuser}",
                        "Not the same house: {haeuser}"
                    )
                };
                (titel, Vec::new())
            }
            VorschlagInhalt::FundstelleLoeschen { fundstelle } => (
                trf!(
                    "Fundstelle löschen: {}",
                    "Delete source entry: {}",
                    wo(*fundstelle)?
                ),
                Vec::new(),
            ),
            VorschlagInhalt::FundstelleAendern { fundstelle, neu } => {
                let a = self.erfassung_von(*fundstelle)?.unwrap_or_default();
                let titel_von = |id: i64| -> Result<String> {
                    Ok(self
                        .quellen_info()?
                        .into_iter()
                        .find(|q| q.id == id)
                        .map(|q| q.titel)
                        .unwrap_or_default())
                };
                (
                    trf!(
                        "Fundstelle ändern: {}",
                        "Change source entry: {}",
                        wo(*fundstelle)?
                    ),
                    anders(vec![
                        (
                            tr!("Quelle", "Source"),
                            titel_von(a.quelle)?,
                            titel_von(neu.quelle)?,
                        ),
                        (tr!("Angabe", "Place"), a.angabe.clone(), neu.angabe.clone()),
                        (tr!("Haus", "House"), a.haus.clone(), neu.haus.clone()),
                        (
                            tr!("Wortlaut", "Wording"),
                            a.originaltext.clone(),
                            neu.originaltext.clone(),
                        ),
                        (
                            tr!("Bemerkung", "Remark"),
                            a.bemerkung.clone(),
                            neu.bemerkung.clone(),
                        ),
                        (
                            tr!("Personen", "Persons"),
                            nennungen_text(&a),
                            nennungen_text(neu),
                        ),
                    ]),
                )
            }
            VorschlagInhalt::Prueffaelle { .. }
            | VorschlagInhalt::RegelSpeichern { .. }
            | VorschlagInhalt::RegelLoeschen { .. }
            | VorschlagInhalt::ZaehlungAnlegen { .. }
            | VorschlagInhalt::ZuordnungenSuchen { .. }
            | VorschlagInhalt::ZuordnungenBestaetigen { .. }
            | VorschlagInhalt::ZuordnungSetzen { .. }
            | VorschlagInhalt::LesepultEinlesen { .. }
            | VorschlagInhalt::LesepultAntwort { .. }
            | VorschlagInhalt::LesepultSchalter { .. }
            | VorschlagInhalt::LesepultEntfernen { .. }
            | VorschlagInhalt::TabelleImportieren { .. }
            | VorschlagInhalt::KarteImportieren { .. } => self.ordnung_beschreiben(v)?,
            VorschlagInhalt::ZeichnungAendern { zeichnung: z, neu } => {
                let Some(alt) = zeichnung(&self.conn, *z)? else {
                    return Ok((
                        tr!("Karte: gelöschte Zeichnung", "Map: deleted drawing").into(),
                        Vec::new(),
                    ));
                };
                let a = alt.angaben();
                let haeuser = a.haeuser.join(", ");
                let titel = match (alt.art, &alt.name) {
                    (ZeichnungArt::Strasse, Some(n)) => {
                        trf!("Straße auf der Karte: {n}", "Street on the map: {n}")
                    }
                    (ZeichnungArt::Strasse, None) => tr!(
                        "Straße ohne Namen auf der Karte",
                        "Unnamed street on the map"
                    )
                    .into(),
                    (_, Some(n)) => trf!("Grundstück: {n}", "Plot: {n}"),
                    (_, None) if !haeuser.is_empty() => {
                        trf!("Grundstück zu Haus {haeuser}", "Plot of house {haeuser}")
                    }
                    _ => tr!("Grundstück ohne Haus", "Plot without a house").into(),
                };
                let j = |x: Option<i32>| x.map(|j| j.to_string()).unwrap_or_default();
                let t = |x: &Option<String>| x.clone().unwrap_or_default();
                (
                    titel,
                    anders(vec![
                        (tr!("Name", "Name"), t(&a.name), t(&neu.name)),
                        (tr!("Häuser", "Houses"), haeuser, neu.haeuser.join(", ")),
                        (tr!("Seit", "From"), j(a.von), j(neu.von)),
                        (tr!("Bis", "Until"), j(a.bis), j(neu.bis)),
                    ]),
                )
            }
            VorschlagInhalt::QuelleAendern { quelle, neu } => {
                let q = self.quellen_info()?.into_iter().find(|q| q.id == *quelle);
                let Some(q) = q else {
                    return Ok((
                        tr!(
                            "Quelle ändern: gelöschte Quelle",
                            "Change source: deleted source"
                        )
                        .into(),
                        Vec::new(),
                    ));
                };
                let t = |x: &Option<String>| x.clone().unwrap_or_default();
                let j = |x: Option<i32>| x.map(|j| j.to_string()).unwrap_or_default();
                (
                    trf!("Quelle ändern: {}", "Change source: {}", q.titel),
                    anders(vec![
                        (tr!("Titel", "Title"), q.titel.clone(), neu.titel.clone()),
                        (tr!("Art", "Kind"), t(&q.typ), t(&neu.typ)),
                        (
                            tr!("Signatur", "Shelfmark"),
                            t(&q.signatur),
                            t(&neu.signatur),
                        ),
                        (tr!("Archiv", "Archive"), t(&q.archiv), t(&neu.archiv)),
                        (tr!("Von", "From"), j(q.von), j(neu.von)),
                        (tr!("Bis", "To"), j(q.bis), j(neu.bis)),
                        (
                            tr!("Bearbeitung", "Transcribed by"),
                            t(&q.bearbeitung),
                            t(&neu.bearbeitung),
                        ),
                    ]),
                )
            }
        })
    }

    /// Führt den Vorschlag aus, wenn er noch zum heutigen Stand passt.
    pub fn vorschlag_annehmen(&mut self, id: i64) -> Result<()> {
        self.transaktion(|s| {
            let da: Option<(String, String)> =
                s.tx.query_row(
                    "SELECT inhalt, vorher FROM vorschlaege WHERE id = ?1 AND status = 'offen'",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((inhalt, vorher)) = da else {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Dieser Vorschlag ist nicht mehr offen.",
                        "This suggestion is no longer open."
                    )
                    .into(),
                ));
            };
            let inhalt: VorschlagInhalt = serde_json::from_str(&inhalt).map_err(|e| {
                Fehler::Ungueltig(trf!(
                    "Vorschlag nicht lesbar: {e}",
                    "Suggestion cannot be read: {e}"
                ))
            })?;
            if let Some(h) = hindernis(&s.tx, &inhalt, &vorher)? {
                return Err(Fehler::Ungueltig(h));
            }
            ausfuehren(s, &inhalt)?;
            s.tx.execute(
                "UPDATE vorschlaege SET status = 'angenommen' WHERE id = ?1",
                [id],
            )?;
            Ok(())
        })
    }

    /// Lehnt den Vorschlag ab; dasselbe kann nicht noch einmal vorgeschlagen werden. Einer, der
    /// sich ohnehin nicht mehr annehmen lässt, wird nur entfernt: Das ist kein Nein in der Sache.
    pub fn vorschlag_ablehnen(&mut self, id: i64) -> Result<()> {
        self.transaktion(|s| {
            let da: Option<(String, String)> =
                s.tx.query_row(
                    "SELECT inhalt, vorher FROM vorschlaege WHERE id = ?1 AND status = 'offen'",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((inhalt, vorher)) = da else {
                return Ok(());
            };
            let veraltet = match serde_json::from_str::<VorschlagInhalt>(&inhalt) {
                Ok(v) => hindernis(&s.tx, &v, &vorher)?.is_some(),
                Err(_) => false,
            };
            s.tx.execute(
                if veraltet {
                    "DELETE FROM vorschlaege WHERE id = ?1"
                } else {
                    "UPDATE vorschlaege SET status = 'abgelehnt' WHERE id = ?1"
                },
                [id],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ansicht::tests::{Beispiel, beispiel};
    use crate::durchgang::tests::fund;

    fn mit_durchgang() -> (Beispiel, i64) {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        (b, d)
    }

    /// Zwei Personen mit Kennung aus Haus 102 und einem neuen Haus.
    fn paar(b: &mut Beispiel) -> (i64, i64, VorschlagInhalt) {
        let e = fund(b.b1.0, "S. 9", "88", "Georg", "Weber").erfassung;
        let f = b.projekt.fundstelle_speichern(None, &e).unwrap();
        let zweite = b.projekt.fundstelle(f).unwrap().unwrap().nennungen[0].person_id;
        let erste = b.projekt.haus_ansicht("102").unwrap().unwrap().quellen[0].fundstellen[0]
            .nennungen[0]
            .person_id;
        let k = |id| b.projekt.kennung_der_person(id).unwrap().unwrap();
        let v = VorschlagInhalt::Zusammenfuehren {
            personen: vec![k(erste), k(zweite)],
        };
        (erste, zweite, v)
    }

    #[test]
    fn zusammenfuehren_annehmen() {
        let (mut b, d) = mit_durchgang();
        let (erste, zweite, v) = paar(&mut b);
        assert!(
            b.projekt.vorschlagen(d, &v, " ").is_err(),
            "ohne Begründung"
        );
        let id = b.projekt.vorschlagen(d, &v, "Umzug").unwrap();
        assert!(
            b.projekt.person_ansicht(zweite).unwrap().is_some(),
            "nur vorgeschlagen"
        );
        assert!(b.projekt.vorschlagen(d, &v, "Umzug").is_err(), "doppelt");
        let l = b.projekt.vorschlaege().unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(
            l[0].titel,
            "Zusammenführen: Georg Weber (Haus 102) und Georg Weber (Haus 88)"
        );
        assert_eq!(l[0].hindernis, None);
        b.projekt.vorschlag_annehmen(id).unwrap();
        assert!(b.projekt.person_ansicht(zweite).unwrap().is_none());
        assert!(b.projekt.person_ansicht(erste).unwrap().is_some());
        assert!(b.projekt.vorschlaege().unwrap().is_empty());
        assert!(b.projekt.vorschlag_annehmen(id).is_err());
    }

    #[test]
    fn abgelehntes_und_verschiedenes_kommt_nicht_wieder() {
        let (mut b, d) = mit_durchgang();
        let (erste, zweite, v) = paar(&mut b);
        let id = b.projekt.vorschlagen(d, &v, "Umzug").unwrap();
        b.projekt.vorschlag_ablehnen(id).unwrap();
        let VorschlagInhalt::Zusammenfuehren { personen } = &v else {
            unreachable!()
        };
        let umgekehrt = VorschlagInhalt::Zusammenfuehren {
            personen: personen.iter().rev().cloned().collect(),
        };
        let f = b.projekt.vorschlagen(d, &umgekehrt, "doch").unwrap_err();
        assert!(f.to_string().contains("abgelehnt"), "{f}");

        let (mut b, d) = mit_durchgang();
        let (a, z, v) = paar(&mut b);
        assert_eq!((a, z), (erste, zweite));
        let id = b.projekt.vorschlagen(d, &v, "Umzug").unwrap();
        b.projekt.als_verschieden(&[a, z]).unwrap();
        assert!(b.projekt.vorschlaege().unwrap()[0].hindernis.is_some());
        assert!(b.projekt.vorschlag_annehmen(id).is_err());
        assert!(b.projekt.vorschlagen(d, &v, "Umzug").is_err());
    }

    #[test]
    fn veraltetes_laesst_sich_nicht_annehmen() {
        // Person inzwischen in einer anderen aufgegangen
        let (mut b, d) = mit_durchgang();
        let (erste, zweite, v) = paar(&mut b);
        let id = b.projekt.vorschlagen(d, &v, "Umzug").unwrap();
        b.projekt
            .personen_zusammenfuehren(erste, &[zweite])
            .unwrap();
        let f = b.projekt.vorschlag_annehmen(id).unwrap_err();
        assert!(f.to_string().contains("nicht mehr"), "{f}");

        // Fundstelle geändert, dann gelöscht
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let mut neu = b.projekt.erfassung_von(fs).unwrap().unwrap();
        let alt = neu.clone();
        neu.bemerkung = "Vorschlag".into();
        let v = VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(neu),
        };
        let id = b.projekt.vorschlagen(d, &v, "steht so da").unwrap();
        assert_eq!(
            b.projekt.erfassung_von(fs).unwrap().unwrap(),
            alt,
            "die Probe hinterlässt nichts"
        );
        let mut mensch = alt.clone();
        mensch.bemerkung = "Mensch".into();
        b.projekt.fundstelle_speichern(Some(fs), &mensch).unwrap();
        assert!(b.projekt.vorschlag_annehmen(id).is_err());
        assert_eq!(b.projekt.erfassung_von(fs).unwrap().unwrap(), mensch);
        b.projekt.fundstelle_loeschen(fs).unwrap();
        assert!(b.projekt.vorschlag_annehmen(id).is_err());
        assert!(b.projekt.vorschlaege().unwrap()[1].hindernis.is_some());
    }

    #[test]
    fn fundstelle_und_quelle_aendern() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let vorher = b.projekt.fundstelle(fs).unwrap().unwrap();
        let mut neu = b.projekt.erfassung_von(fs).unwrap().unwrap();
        let gleich = VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(neu.clone()),
        };
        assert!(
            b.projekt.vorschlagen(d, &gleich, "x").is_err(),
            "ändert nichts"
        );
        neu.nennungen[0].beruf = "Müller".into();
        let v = VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(neu.clone()),
        };
        let id = b.projekt.vorschlagen(d, &v, "steht da").unwrap();
        let l = b.projekt.vorschlaege().unwrap();
        assert_eq!(l[0].zeilen.len(), 1);
        assert_eq!(l[0].zeilen[0].0, "Personen");
        assert!(l[0].zeilen[0].2.contains("Müller"));
        b.projekt.vorschlag_annehmen(id).unwrap();
        let f = b.projekt.fundstelle(fs).unwrap().unwrap();
        assert_eq!(f.nennungen[0].beruf.as_deref(), Some("Müller"));
        assert_eq!(f.nennungen[0].person_id, vorher.nennungen[0].person_id);
        assert_eq!(f.gebaeude, vorher.gebaeude);

        neu.nennungen[0].ereignis = Some(9999);
        let v = VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(neu),
        };
        assert!(b.projekt.vorschlagen(d, &v, "x").is_err(), "fremde Nennung");

        let v = VorschlagInhalt::QuelleAendern {
            quelle: b.b1.0,
            neu: NeueQuelle {
                titel: "Neuer Titel".into(),
                ..Default::default()
            },
        };
        let id = b.projekt.vorschlagen(d, &v, "Titelblatt").unwrap();
        b.projekt.vorschlag_annehmen(id).unwrap();
        assert!(
            b.projekt
                .quellen_info()
                .unwrap()
                .iter()
                .any(|q| q.titel == "Neuer Titel")
        );

        let v = VorschlagInhalt::FundstelleLoeschen { fundstelle: fs };
        b.projekt.vorschlagen(d, &v, "doppelt").unwrap();
        b.projekt.durchgang_zuruecknehmen(d, false).unwrap();
        assert!(b.projekt.vorschlaege().unwrap().is_empty());
        assert!(b.projekt.fundstelle(fs).unwrap().is_some());
        assert!(b.projekt.vorschlagen(d, &v, "doppelt").is_err());
    }

    #[test]
    fn bestehende_nennungen_brauchen_ihre_nummer() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let mut neu = b.projekt.erfassung_von(fs).unwrap().unwrap();
        let v = |e: &Erfassung| VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(e.clone()),
        };
        // ohne Nummer entstünde sie neu: Datum und Notizen wären weg
        let alt = neu.nennungen[0].clone();
        neu.nennungen[0].ereignis = None;
        neu.nennungen[0].beruf = "Müller".into();
        let f = b.projekt.vorschlagen(d, &v(&neu), "x").unwrap_err();
        let nr = alt.ereignis.unwrap().to_string();
        assert!(f.to_string().contains(&nr), "{f}");
        // dazu kommen darf jemand
        neu.nennungen[0] = alt;
        neu.nennungen.push(crate::ErfassteNennung {
            nachname: "Neu".into(),
            ..Default::default()
        });
        b.projekt.vorschlagen(d, &v(&neu), "x").unwrap();
    }

    #[test]
    fn veraltetes_sperrt_keinen_neuen_vorschlag() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let v = VorschlagInhalt::FundstelleLoeschen { fundstelle: fs };
        let aendern = |b: &mut Beispiel, text: &str| {
            let mut e = b.projekt.erfassung_von(fs).unwrap().unwrap();
            e.bemerkung = text.into();
            b.projekt.fundstelle_speichern(Some(fs), &e).unwrap();
        };
        b.projekt.vorschlagen(d, &v, "doppelt").unwrap();
        aendern(&mut b, "eins");
        // ersetzt den veralteten
        let id = b.projekt.vorschlagen(d, &v, "doppelt").unwrap();
        assert_eq!(b.projekt.vorschlaege().unwrap().len(), 1);
        // einen veralteten wegzuräumen ist keine Entscheidung in der Sache
        aendern(&mut b, "zwei");
        b.projekt.vorschlag_ablehnen(id).unwrap();
        assert!(b.projekt.vorschlaege().unwrap().is_empty());
        let id = b.projekt.vorschlagen(d, &v, "doppelt").unwrap();
        // ein Nein zum heutigen Stand gilt
        b.projekt.vorschlag_ablehnen(id).unwrap();
        aendern(&mut b, "drei");
        assert!(b.projekt.vorschlagen(d, &v, "doppelt").is_err());
    }

    #[test]
    fn verschieden_und_vater_sohn() {
        use crate::ueber_haeuser::tests::{fall, person_ids};
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "Personen").unwrap();
        let k = |p: &Projekt, id: i64| p.kennung_der_person(id).unwrap().unwrap();
        let weber: Vec<String> = person_ids(p, "Weber").iter().map(|i| k(p, *i)).collect();
        let haas = person_ids(p, "Haas");
        let verschieden = VorschlagInhalt::Verschieden {
            personen: weber.clone(),
        };
        let vater_sohn = VorschlagInhalt::VaterSohn {
            vater: k(p, haas[0]),
            sohn: k(p, haas[1]),
        };
        let v = p.vorschlagen(d, &verschieden, "andere Frau").unwrap();
        let w = p.vorschlagen(d, &vater_sohn, "eine Generation").unwrap();
        assert!(p.vorschlagen(d, &verschieden, "nochmal").is_err());
        let l = p.vorschlaege().unwrap();
        assert!(
            l[0].titel.starts_with("Verschiedene Personen: "),
            "{}",
            l[0].titel
        );
        assert!(l[1].titel.contains(" ist Vater von "), "{}", l[1].titel);
        assert_eq!((l[0].zeilen.len(), l[1].zeilen.len()), (weber.len(), 2));
        let vorher = p.personen_verschiedene().unwrap().len();
        assert_eq!(vorher, 1, "nur Kraus, wie von Anfang an");

        p.vorschlag_annehmen(v).unwrap();
        p.vorschlag_annehmen(w).unwrap();
        assert_eq!(p.personen_verschiedene().unwrap().len(), 3);
        // steht schon so da: ändert nichts
        assert!(p.vorschlagen(d, &verschieden, "x").is_err());
        assert!(p.vorschlagen(d, &vater_sohn, "x").is_err());
        // im Kreis geht es nicht, und eine Person allein ist nicht verschieden
        let kreis = VorschlagInhalt::VaterSohn {
            vater: k(p, haas[1]),
            sohn: k(p, haas[0]),
        };
        assert!(p.vorschlagen(d, &kreis, "x").is_err());
        for personen in [vec![weber[0].clone()], vec![weber[0].clone(); 2]] {
            assert!(
                p.vorschlagen(d, &VorschlagInhalt::Verschieden { personen }, "x")
                    .is_err()
            );
        }
        // Inzwischen von Hand entschieden: nicht mehr annehmbar
        p.verschieden_aufheben(&person_ids(p, "Weber")).unwrap();
        let v = p.vorschlagen(d, &verschieden, "doch").unwrap();
        let ids = person_ids(p, "Weber");
        p.als_verschieden(&ids[..2]).unwrap();
        assert!(p.vorschlag_annehmen(v).is_err());
        assert!(p.vorschlaege().unwrap()[0].hindernis.is_some());
    }

    /// Der ganze Inhalt der Datei, ohne die Buchführung über Durchgänge.
    pub(super) fn inhalt(p: &Projekt) -> Vec<String> {
        let mut aus = Vec::new();
        for t in [
            "sources",
            "houses",
            "citations",
            "persons",
            "events",
            "event_citations",
            "buildings",
            "personen_verschieden",
            "personen_verlauf",
            "haus_zuordnungen",
            "ehepaare",
        ] {
            let mut stmt = p.conn.prepare(&format!("SELECT * FROM {t}")).unwrap();
            let n = stmt.column_count();
            let zeilen = stmt
                .query_map([], |r| {
                    (0..n)
                        .map(|i| Ok(format!("{:?}", r.get_ref(i)?)))
                        .collect::<rusqlite::Result<Vec<_>>>()
                })
                .unwrap();
            let mut l: Vec<String> = zeilen
                .map(|z| format!("{t} {}", z.unwrap().join("|")))
                .collect();
            l.sort();
            aus.extend(l);
        }
        aus
    }

    pub(super) fn geaendert(e: KiErgebnis) -> i64 {
        match e {
            KiErgebnis::Geaendert(id) => id,
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn sichere_aenderungen_gelten_gleich_und_gehen_spurlos_zurueck() {
        use crate::ueber_haeuser::tests::{fall, person_ids};
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("Claude", "Personen").unwrap();
        let k = |p: &Projekt, id: i64| p.kennung_der_person(id).unwrap().unwrap();
        let weber = person_ids(p, "Weber");
        let haas = person_ids(p, "Haas");
        let rein: Vec<String> = person_ids(p, "Rein").iter().map(|i| k(p, *i)).collect();
        let zuordnung: i64 = p
            .conn
            .query_row(
                "SELECT id FROM haus_zuordnungen WHERE status = 'vorschlag' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let alle = [
            VorschlagInhalt::Zusammenfuehren {
                personen: weber.iter().map(|i| k(p, *i)).collect(),
            },
            VorschlagInhalt::VaterSohn {
                vater: k(p, haas[0]),
                sohn: k(p, haas[1]),
            },
            VorschlagInhalt::Verschieden { personen: rein },
            VorschlagInhalt::Zuordnung {
                zuordnung,
                bestaetigen: true,
            },
        ];
        let vorher = inhalt(p);
        for v in &alle {
            let id = geaendert(p.ki_aendern(d, v, "steht da").unwrap());
            assert_ne!(inhalt(p), vorher, "{v:?}");
            assert_eq!(p.ki_aenderungen().unwrap()[0].id, id);
            p.ki_aenderung_verwerfen(d, id).unwrap();
            assert_eq!(inhalt(p), vorher, "{v:?}");
        }
        // verworfen sperrt nichts; vom Nutzer zurückgenommen schon
        for v in &alle {
            geaendert(p.ki_aendern(d, v, "steht da").unwrap());
        }
        let dg = p.durchgang(d).unwrap().unwrap();
        assert_eq!((dg.aenderungen, dg.aenderungen_offen), (4, 4));
        assert!(dg.sicherung.is_some());
        let l = p.ki_aenderungen().unwrap();
        assert!(l[3].titel.starts_with("Zusammenführen: Georg Weber"));
        assert_eq!(l[3].zeilen.len(), 2, "beide, wie sie vorher waren");
        let z = p.durchgang_zuruecknehmen(d, false).unwrap();
        assert_eq!((z.aenderungen, z.aenderungen_geblieben), (4, 0));
        assert_eq!(inhalt(p), vorher);
        let d = p.durchgang_beginnen("Claude", "nochmal").unwrap();
        for v in &alle {
            assert!(p.ki_aendern(d, v, "doch").is_err());
            assert!(p.vorschlagen(d, v, "doch").is_err());
        }
    }

    #[test]
    fn zuruecknehmen_laesst_spaeteres_stehen() {
        let (mut b, d) = mit_durchgang();
        let (erste, zweite, v) = paar(&mut b);
        let id = geaendert(b.projekt.ki_aendern(d, &v, "Umzug").unwrap());
        assert!(b.projekt.person_ansicht(zweite).unwrap().is_none());
        // die frei gewordene Nummer bekommt jemand anders; eine Nennung kommt dazu
        let neu = fund(b.b1.0, "S. 10", "88", "Eva", "Neu").erfassung;
        let f = b.projekt.fundstelle_speichern(None, &neu).unwrap();
        let eva = b.projekt.fundstelle(f).unwrap().unwrap().nennungen[0].person_id;
        assert_eq!(eva, zweite, "SQLite vergibt sie neu");
        let mehr = fund(b.b1.0, "S. 11", "102", "Georg", "Weber").erfassung;
        let g = b.projekt.fundstelle_speichern(None, &mehr).unwrap();

        b.projekt.ki_aenderung_zuruecknehmen(id).unwrap();
        let person = |b: &Beispiel, f| {
            b.projekt.fundstelle(f).unwrap().unwrap().nennungen[0]
                .name()
                .clone()
        };
        assert_eq!(person(&b, f), "Eva Neu");
        assert_eq!(person(&b, g), "Georg Weber");
        let VorschlagInhalt::Zusammenfuehren { personen } = &v else {
            unreachable!()
        };
        let zurueck = person_id(&b.projekt.conn, &personen[1]).unwrap().unwrap();
        assert!(zurueck != zweite && zurueck != erste);
        let a = b.projekt.person_ansicht(zurueck).unwrap().unwrap();
        assert_eq!(a.haeuser[0].haus.as_ref().unwrap().nr, "88");
        assert!(b.projekt.ki_aenderung_zuruecknehmen(id).is_err());
    }

    #[test]
    fn eine_neue_person_mit_spaeteren_nennungen_bleibt() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let mut neu = b.projekt.erfassung_von(fs).unwrap().unwrap();
        neu.nennungen.push(crate::ErfassteNennung {
            rolle: "Besitzer".into(),
            vorname: "Eva".into(),
            nachname: "Neu".into(),
            ..Default::default()
        });
        let haus = neu.haus.clone();
        let v = VorschlagInhalt::FundstelleAendern {
            fundstelle: fs,
            neu: Box::new(neu),
        };
        let id = geaendert(b.projekt.ki_aendern(d, &v, "steht da").unwrap());
        let mehr = fund(b.b4.0, "S. 10", &haus, "Eva", "Neu").erfassung;
        let f = b.projekt.fundstelle_speichern(None, &mehr).unwrap();
        b.projekt.ki_aenderung_zuruecknehmen(id).unwrap();
        let f = b.projekt.fundstelle(f).unwrap().unwrap();
        assert_eq!(f.nennungen[0].name(), "Eva Neu", "geht nicht mit verloren");
        assert!(
            b.projekt
                .fundstelle(fs)
                .unwrap()
                .unwrap()
                .nennungen
                .iter()
                .all(|n| n.nachname != "Neu")
        );
    }

    #[test]
    fn weiterbearbeitetes_laesst_sich_nicht_zuruecknehmen() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        let aendern = |b: &mut Beispiel, text: &str| {
            let mut e = b.projekt.erfassung_von(fs).unwrap().unwrap();
            e.bemerkung = text.into();
            let v = VorschlagInhalt::FundstelleAendern {
                fundstelle: fs,
                neu: Box::new(e),
            };
            geaendert(b.projekt.ki_aendern(d, &v, "x").unwrap())
        };
        let vorher = inhalt(&b.projekt);
        let eins = aendern(&mut b, "eins");
        let zwei = aendern(&mut b, "zwei");
        let stand = inhalt(&b.projekt);
        let f = b.projekt.ki_aenderung_zuruecknehmen(eins).unwrap_err();
        assert!(f.to_string().contains("spätere"), "{f}");
        assert_eq!(inhalt(&b.projekt), stand, "nichts halb zurückgenommen");
        b.projekt.ki_aenderung_zuruecknehmen(zwei).unwrap();
        b.projekt.ki_aenderung_zuruecknehmen(eins).unwrap();
        assert_eq!(inhalt(&b.projekt), vorher);
        let an: bool = b
            .projekt
            .conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert!(an);
    }

    #[test]
    fn geloeschtes_kommt_zurueck_auch_wenn_das_haus_neu_angelegt_ist() {
        let (mut b, d) = mit_durchgang();
        let e = fund(b.b1.0, "S. 1", "77", "Eva", "Neu");
        let f = b.projekt.ki_fundstellen_eintragen(d, &[e]).unwrap()[0].fundstelle;
        let vorher = inhalt(&b.projekt);
        let v = VorschlagInhalt::FundstelleLoeschen { fundstelle: f };
        let id = geaendert(b.projekt.ki_aendern(d, &v, "doppelt").unwrap());
        b.projekt.ki_aenderung_verwerfen(d, id).unwrap();
        assert_eq!(inhalt(&b.projekt), vorher);
        let id = geaendert(b.projekt.ki_aendern(d, &v, "doppelt").unwrap());
        // Nummern von Fundstelle, Haus, Nennung und Person sind danach neu vergeben
        let andere = fund(b.b1.0, "S. 2", "77", "Ida", "Andere").erfassung;
        b.projekt.fundstelle_speichern(None, &andere).unwrap();
        b.projekt.ki_aenderung_zuruecknehmen(id).unwrap();
        let h = b.projekt.haus_ansicht("77").unwrap().unwrap();
        let mut da: Vec<String> = h.quellen[0]
            .fundstellen
            .iter()
            .map(|f| format!("{} {}", f.angabe, f.nennungen[0].name()))
            .collect();
        da.sort();
        assert_eq!(da, ["S. 1 Eva Neu", "S. 2 Ida Andere"]);
    }

    #[test]
    fn von_menschen_entschiedenes_wird_nur_vorgeschlagen() {
        let (mut b, d) = mit_durchgang();
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt.als_geprueft(fs).unwrap();
        let vorher = inhalt(&b.projekt);
        let v = VorschlagInhalt::FundstelleLoeschen { fundstelle: fs };
        let q = VorschlagInhalt::QuelleAendern {
            quelle: b.b1.0,
            neu: NeueQuelle {
                titel: "Anders".into(),
                ..Default::default()
            },
        };
        for v in [&v, &q] {
            let e = b.projekt.ki_aendern(d, v, "doppelt").unwrap();
            assert!(matches!(e, KiErgebnis::Vorgeschlagen(_)));
        }
        assert_eq!(inhalt(&b.projekt), vorher);
        assert_eq!(b.projekt.vorschlaege().unwrap().len(), 2);
        assert!(b.projekt.ki_aenderungen().unwrap().is_empty());
    }

    #[test]
    fn aus_unsicher_wird_sicher_und_gepruefte_aenderung_bleibt() {
        let (mut b, d) = mit_durchgang();
        let (_, zweite, v) = paar(&mut b);
        b.projekt.vorschlagen(d, &v, "vielleicht").unwrap();
        let id = geaendert(b.projekt.ki_aendern(d, &v, "Umzug").unwrap());
        assert!(b.projekt.vorschlaege().unwrap().is_empty(), "ersetzt");
        b.projekt.ki_aenderung_geprueft(id).unwrap();
        assert!(b.projekt.ki_aenderungen().unwrap().is_empty());
        assert!(b.projekt.ki_aenderung_verwerfen(d, id).is_err());
        let z = b.projekt.durchgang_zuruecknehmen(d, false).unwrap();
        assert_eq!((z.aenderungen, z.aenderungen_geblieben), (0, 1));
        assert!(b.projekt.person_ansicht(zweite).unwrap().is_none());
        assert_eq!(b.projekt.durchgaenge().unwrap().len(), 1);
        let z = b.projekt.durchgang_zuruecknehmen(d, true).unwrap();
        assert_eq!((z.aenderungen, z.aenderungen_geblieben), (1, 0));
        assert!(b.projekt.person_ansicht(zweite).unwrap().is_some());
    }

    #[test]
    fn unsicheres_zaehlt_erst_nach_dem_pruefen() {
        use crate::{ErfasstesGebaeude, Pruefstand, wertgeschichte};
        let (mut b, d) = mit_durchgang();
        let eintrag = |angabe: &str, jahr: i32, wert: &str, unsicher: &[&str]| {
            let mut f = fund(b.b1.0, angabe, "300", "Eva", "Neu");
            f.erfassung.nennungen[0].jahr = Some(jahr);
            f.erfassung.gebaeude = vec![ErfasstesGebaeude {
                art: angabe.into(),
                wert: wert.into(),
                ..Default::default()
            }];
            f.unsicher = unsicher.iter().map(|u| u.to_string()).collect();
            f
        };
        // sonst wäre die Hausnummer neu und deshalb unsicher
        let bekannt = fund(b.b4.0, "S. 1", "300", "Ida", "Andere").erfassung;
        b.projekt.fundstelle_speichern(None, &bekannt).unwrap();
        let liste = [
            eintrag("Haus", 1800, "100 fl.", &[]),
            eintrag("Scheuer", 1850, "50 fl.", &["Jahr"]),
        ];
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        let stand = |b: &Beispiel, i: usize| {
            b.projekt
                .fundstelle(e[i].fundstelle)
                .unwrap()
                .unwrap()
                .pruefstand
        };
        assert_eq!(
            (stand(&b, 0), stand(&b, 1)),
            (Pruefstand::KiUngeprueft, Pruefstand::KiUnsicher)
        );
        // unsichere zuerst
        assert_eq!(
            b.projekt.durchgang_offene(d).unwrap(),
            [e[1].fundstelle, e[0].fundstelle]
        );
        let lage = |b: &Beispiel| {
            let h = b.projekt.haus_ansicht("300").unwrap().unwrap();
            let q = wertgeschichte(&h).quellen[0].clone();
            let folge = h.besitzerfolge();
            let f = folge.iter().find(|x| x.name == "Eva Neu").unwrap();
            (q.summe, q.vollstaendig, f.genannt, f.gesichert)
        };
        assert_eq!(lage(&b), (vec![100], false, Some((1800, 1800)), true));
        b.projekt.als_geprueft(e[1].fundstelle).unwrap();
        assert_eq!(lage(&b), (vec![150], true, Some((1800, 1850)), true));
        // ein unsicherer Mensch zählt genauso wenig
        b.projekt
            .conn
            .execute_batch("UPDATE citations SET status = 'pruefen', pruefgrund = 'Zahl' WHERE angabe IN ('Haus', 'Scheuer'); UPDATE citations SET durchgang_id = NULL")
            .unwrap();
        assert_eq!(stand(&b, 0), Pruefstand::Unsicher);
        assert_eq!(
            lage(&b),
            (vec![0], false, Some((1800, 1850)), false),
            "ohne Gesichertes sind die Jahre zu sehen, aber gekennzeichnet"
        );
    }
}
