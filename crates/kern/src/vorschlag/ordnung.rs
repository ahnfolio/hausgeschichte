//! Was eine KI an Prüfgründen, Regeln, Zählungen und Übergaben aus dem Lesepult ändert.

use rusqlite::{Connection, OptionalExtension, params};

use super::{KiPruefregel, VorschlagInhalt, Zeile, eintragen};
use crate::lesepult::{Antwort, Bericht, Lage, Uebergabe, Zuordnung};
use crate::pruefarten::{ART_KI_ERLEDIGT, erledigen_in};
use crate::regeln::{regel_loeschen_in, regel_speichern_in};
use crate::zaehlungen::{
    vorschlaege_bestaetigen_in, vorschlaege_speichern_in, zaehlung_anlegen_in, zuordnung_setzen_in,
    zuordnung_vorschlagen_in,
};
use crate::{Bedeutung, Fehler, Projekt, PruefRegel, Result, Schreiber, ZuordnungsStatus, umkehr};

/// So viele Fundstellen stehen als Beispiele bei einer Sammeländerung.
const BEISPIELE: i64 = 5;

impl From<KiPruefregel> for PruefRegel {
    fn from(r: KiPruefregel) -> PruefRegel {
        match r {
            KiPruefregel::Bestaetigen => PruefRegel::DeutungBestaetigen,
            KiPruefregel::Tauschen => PruefRegel::Tauschen,
            KiPruefregel::Belassen => PruefRegel::Belassen,
            KiPruefregel::GenitivEntfernen => PruefRegel::GenitivEntfernen,
        }
    }
}

fn als_liste(ids: &[i64]) -> String {
    serde_json::to_string(ids).unwrap_or_default()
}

fn zahl(conn: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<i64> {
    Ok(conn.query_row(sql, p, |r| r.get(0))?)
}

const OFFENE_PAARE: &str = "SELECT count(*) FROM haus_zuordnungen WHERE status = 'vorschlag' \
     AND haus_id IN (SELECT id FROM houses WHERE zaehlung_id = ?1) \
     AND ziel_id IN (SELECT id FROM houses WHERE zaehlung_id = ?2)";

pub(super) fn von_menschen(conn: &Connection, v: &VorschlagInhalt) -> Result<bool> {
    Ok(match v {
        // Wer eine Regel angelegt hat, steht nicht in der Datei
        VorschlagInhalt::RegelSpeichern { regel, .. } => regel.is_some(),
        VorschlagInhalt::RegelLoeschen { .. } | VorschlagInhalt::LesepultEntfernen { .. } => true,
        VorschlagInhalt::ZuordnungSetzen { haus, ziel, .. } => {
            zahl(
                conn,
                "SELECT count(*) FROM haus_zuordnungen WHERE haus_id = ?1 AND ziel_id = ?2 \
                 AND status != 'vorschlag'",
                [haus, ziel],
            )? > 0
        }
        // Gefragt wird, weil hier jemand etwas geändert hat; „Wie im Lesepult“ überschriebe das
        VorschlagInhalt::LesepultAntwort { antwort, .. } => *antwort == Antwort::Lesepult,
        _ => false,
    })
}

pub(super) fn stand(conn: &Connection, v: &VorschlagInhalt) -> Result<Option<String>> {
    let text = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Result<Option<String>> {
        Ok(conn
            .query_row(sql, p, |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten())
    };
    match v {
        VorschlagInhalt::Prueffaelle { fundstellen, .. } => text(
            "SELECT group_concat(id || ' ' || status || ' ' || coalesce(pruefgrund, ''), char(10)) \
             FROM citations WHERE id IN (SELECT value FROM json_each(?1)) AND status = 'pruefen' \
             AND id NOT IN (SELECT id FROM lesepult_fundstellen)",
            &[&als_liste(fundstellen)],
        ),
        VorschlagInhalt::RegelSpeichern { regel: None, .. } => text(
            "SELECT coalesce(group_concat(muster, char(10)), '') FROM zuordnungsregeln",
            &[],
        ),
        VorschlagInhalt::RegelSpeichern {
            regel: Some(id), ..
        }
        | VorschlagInhalt::RegelLoeschen { regel: id } => text(
            "SELECT muster || char(10) || bedeutung FROM zuordnungsregeln WHERE id = ?1",
            &[id],
        ),
        VorschlagInhalt::ZaehlungAnlegen { name, .. } => text(
            "SELECT CAST(count(*) AS TEXT) FROM zaehlungen WHERE name = trim(?1)",
            &[name],
        ),
        VorschlagInhalt::ZuordnungenSuchen { alt, neu } => text(
            "SELECT CAST(count(*) AS TEXT) FROM haus_zuordnungen \
             WHERE haus_id IN (SELECT id FROM houses WHERE zaehlung_id = ?1) \
             AND ziel_id IN (SELECT id FROM houses WHERE zaehlung_id = ?2)",
            &[alt, neu],
        ),
        VorschlagInhalt::ZuordnungenBestaetigen { alt, neu } => {
            let n = zahl(conn, OFFENE_PAARE, [alt, neu])?;
            Ok((n > 0).then(|| n.to_string()))
        }
        VorschlagInhalt::ZuordnungSetzen { haus, ziel, .. } => text(
            "SELECT coalesce((SELECT status FROM haus_zuordnungen WHERE haus_id = ?1 \
             AND ziel_id = ?2), '') WHERE (SELECT count(*) FROM houses WHERE id IN (?1, ?2)) = 2",
            &[haus, ziel],
        ),
        VorschlagInhalt::LesepultAntwort { frage, .. } => text(
            "SELECT art || inhalt FROM lesepult_fragen WHERE id = ?1 AND status = 'offen'",
            &[frage],
        ),
        VorschlagInhalt::LesepultSchalter { herkunft, .. } => text(
            "SELECT CAST(automatisch AS TEXT) FROM lesepult_projekte WHERE herkunft = ?1",
            &[herkunft],
        ),
        VorschlagInhalt::LesepultEinlesen { herkunft, .. }
        | VorschlagInhalt::LesepultEntfernen { herkunft } => text(
            "SELECT pruefsumme FROM lesepult_projekte WHERE herkunft = ?1",
            &[herkunft],
        ),
        _ => Ok(None),
    }
}

pub(super) fn ausfuehren(s: &Schreiber, v: &VorschlagInhalt) -> Result<()> {
    match v {
        VorschlagInhalt::Prueffaelle {
            pruefart,
            einzelheit,
            regel,
            fundstellen,
        } => {
            let regel = PruefRegel::from(*regel);
            if !regel.passt_zu(pruefart) {
                return Err(Fehler::Ungueltig(trf!(
                    "Die Regel „{}“ passt nicht zu „{pruefart}“.",
                    "The rule “{}” does not fit “{pruefart}”.",
                    regel.name()
                )));
            }
            // nur für „Nach Zuordnungsregel“, das einer KI nicht offensteht
            let regeln = crate::Zuordnungsregeln(Vec::new());
            let offen: Vec<i64> =
                s.tx.prepare(
                    "SELECT id FROM citations WHERE id IN (SELECT value FROM json_each(?1)) \
                     AND status = 'pruefen' AND id NOT IN (SELECT id FROM lesepult_fundstellen)",
                )?
                .query_map([als_liste(fundstellen)], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in offen {
                let detail = einzelheit.as_deref();
                erledigen_in(&s.tx, id, pruefart, detail, regel, &regeln, true)?;
            }
        }
        VorschlagInhalt::RegelSpeichern {
            regel,
            muster,
            bedeutung,
        } => {
            let b = Bedeutung::aus_text(bedeutung).ok_or_else(|| {
                Fehler::Ungueltig(trf!(
                    "Die Bedeutung „{bedeutung}“ gibt es nicht.",
                    "The meaning “{bedeutung}” does not exist."
                ))
            })?;
            regel_speichern_in(&s.tx, *regel, muster, b)?;
        }
        VorschlagInhalt::RegelLoeschen { regel } => regel_loeschen_in(&s.tx, *regel)?,
        VorschlagInhalt::ZaehlungAnlegen { name, von, bis } => {
            zaehlung_anlegen_in(&s.tx, name, *von, *bis)?;
        }
        VorschlagInhalt::ZuordnungenSuchen { alt, neu } => {
            let paare = zuordnung_vorschlagen_in(&s.tx, *alt, *neu)?;
            vorschlaege_speichern_in(&s.tx, &paare)?;
        }
        VorschlagInhalt::ZuordnungenBestaetigen { alt, neu } => {
            vorschlaege_bestaetigen_in(&s.tx, *alt, *neu)?;
        }
        VorschlagInhalt::ZuordnungSetzen { haus, ziel, stand } => {
            let status = ZuordnungsStatus::aus_text(stand);
            zuordnung_setzen_in(&s.tx, *haus, *ziel, status, None)?;
        }
        VorschlagInhalt::LesepultAntwort { frage, antwort } => {
            crate::lesepult::beantworten_in(s, *frage, antwort)?;
        }
        VorschlagInhalt::LesepultSchalter { herkunft, an } => {
            s.tx.execute(
                "UPDATE lesepult_projekte SET automatisch = ?1 WHERE herkunft = ?2",
                params![an, herkunft],
            )?;
        }
        VorschlagInhalt::LesepultEntfernen { herkunft } => {
            crate::lesepult::entfernen_in(s, herkunft)?;
        }
        _ => {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Das lässt sich nicht vorschlagen.",
                    "This cannot be suggested."
                )
                .into(),
            ));
        }
    }
    Ok(())
}

/// Ein Mensch lässt eine Sammeländerung oder einen Import gelten: Die Fundstellen sind damit auch geprüft, wenn
/// dort sonst nichts mehr offen ist.
pub(super) fn prueffaelle_bestaetigen(conn: &Connection, aenderung: i64) -> Result<()> {
    conn.execute(
        "UPDATE citations SET status = 'ok', pruefgrund = NULL \
         WHERE status = 'pruefen' AND pruefgrund = ?2 AND id IN ( \
           SELECT f.value FROM ki_aenderungen k, json_each(k.inhalt, '$.fundstellen') f \
           WHERE k.id = ?1 AND json_extract(k.inhalt, '$.art') = 'prueffaelle')",
        params![aenderung, ART_KI_ERLEDIGT],
    )?;
    conn.execute(
        "UPDATE citations SET status = 'ok', pruefgrund = NULL \
         WHERE status = 'pruefen' AND pruefgrund = ?2 AND source_id IN ( \
           SELECT q.value FROM ki_aenderungen k, json_each(k.inhalt, '$.quellen') q \
           WHERE k.id = ?1 AND json_extract(k.inhalt, '$.art') = 'tabelle_importieren')",
        params![aenderung, ART_KI_ERLEDIGT],
    )?;
    Ok(())
}

fn paar_text(conn: &Connection, haus: i64, ziel: i64) -> Result<String> {
    let text = |id: i64| -> Result<String> {
        Ok(conn
            .query_row(
                "SELECT ?2 || h.hausnummer || ' (' || z.name || ')' FROM houses h \
                 JOIN zaehlungen z ON z.id = h.zaehlung_id WHERE h.id = ?1",
                params![id, tr!("Nr. ", "no. ")],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| tr!("gelöschtes Haus", "deleted house").into()))
    };
    Ok(trf!("{} und {}", "{} and {}", text(haus)?, text(ziel)?))
}

fn import_beschreiben(v: &VorschlagInhalt) -> (String, Vec<Zeile>) {
    match v {
        VorschlagInhalt::TabelleImportieren {
            datei, fundstellen, ..
        } => (
            trf!("Tabelle importiert: {datei}", "Table imported: {datei}"),
            vec![(
                tr!("Fundstellen", "Source entries").into(),
                String::new(),
                fundstellen.to_string(),
            )],
        ),
        VorschlagInhalt::KarteImportieren { name, .. } => (
            trf!("Karte geladen: {name}", "Map loaded: {name}"),
            Vec::new(),
        ),
        _ => (String::new(), Vec::new()),
    }
}

impl Projekt {
    pub(super) fn ordnung_beschreiben(&self, v: &VorschlagInhalt) -> Result<(String, Vec<Zeile>)> {
        let conn = &self.conn;
        let name_der_zaehlung = |id: i64| -> Result<String> {
            Ok(conn
                .query_row("SELECT name FROM zaehlungen WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .optional()?
                .unwrap_or_else(|| tr!("gelöschte Zählung", "deleted numbering").into()))
        };
        let lesepult = |herkunft: &str| -> Result<String> {
            Ok(conn
                .query_row(
                    "SELECT titel FROM lesepult_projekte WHERE herkunft = ?1",
                    [herkunft],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or_default())
        };
        let z = |feld: &str, alt: String, neu: String| (feld.to_owned(), alt, neu);
        Ok(match v {
            VorschlagInhalt::Prueffaelle {
                pruefart,
                einzelheit,
                regel,
                fundstellen,
            } => {
                let was = match einzelheit {
                    Some(e) => format!("{pruefart}: {e}"),
                    None => pruefart.clone(),
                };
                let beispiele: Vec<String> = conn
                    .prepare(
                        "SELECT coalesce(s.signatur, s.titel) || ', ' || c.angabe FROM citations c \
                         JOIN sources s ON s.id = c.source_id \
                         WHERE c.id IN (SELECT value FROM json_each(?1)) ORDER BY c.id LIMIT ?2",
                    )?
                    .query_map(params![als_liste(fundstellen), BEISPIELE], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let n = fundstellen.len();
                let mut stellen = beispiele.join("\n");
                if n > beispiele.len() {
                    stellen.push_str(&trf!(
                        "\nund {} weitere",
                        "\nand {} more",
                        n - beispiele.len()
                    ));
                }
                (
                    trf!(
                        "Prüfgrund erledigt: {}",
                        "Review reason settled: {}",
                        crate::anzeige::pruefgrund(&was)
                    ),
                    vec![z(
                        tr!("Fundstellen", "Source entries"),
                        stellen,
                        PruefRegel::from(*regel).name().t().to_owned(),
                    )],
                )
            }
            VorschlagInhalt::RegelSpeichern { .. } | VorschlagInhalt::RegelLoeschen { .. } => {
                let (id, neu) = match v {
                    VorschlagInhalt::RegelSpeichern {
                        regel,
                        muster,
                        bedeutung,
                    } => (*regel, Some((muster.clone(), bedeutung.clone()))),
                    VorschlagInhalt::RegelLoeschen { regel } => (Some(*regel), None),
                    _ => (None, None),
                };
                let alt: Option<(String, String)> = conn
                    .query_row(
                        "SELECT muster, bedeutung FROM zuordnungsregeln WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                let text = |r: Option<(String, String)>| {
                    r.map(|(m, b)| match Bedeutung::aus_text(&b) {
                        Some(b) => format!("{m}: {}", b.name()),
                        None => m,
                    })
                    .unwrap_or_default()
                };
                let titel = match (&alt, &neu) {
                    (_, None) => tr!("Regel löschen", "Delete rule"),
                    (None, _) => tr!("Neue Regel", "New rule"),
                    _ => tr!("Regel ändern", "Change rule"),
                };
                (
                    titel.into(),
                    vec![z(tr!("Regel", "Rule"), text(alt), text(neu))],
                )
            }
            VorschlagInhalt::ZaehlungAnlegen { name, von, bis } => {
                let jahre = [von, bis].map(|j| j.map(|j| j.to_string()).unwrap_or_default());
                let mut zeilen = Vec::new();
                if von.is_some() || bis.is_some() {
                    zeilen.push(z(tr!("Jahre", "Years"), String::new(), jahre.join("–")));
                }
                (
                    trf!("Neue Zählung: {}", "New numbering: {}", name.trim()),
                    zeilen,
                )
            }
            VorschlagInhalt::ZuordnungenSuchen { alt, neu } => (
                trf!(
                    "Gleiche Häuser gesucht: {} und {}",
                    "Looked for the same houses: {} and {}",
                    name_der_zaehlung(*alt)?,
                    name_der_zaehlung(*neu)?
                ),
                Vec::new(),
            ),
            VorschlagInhalt::ZuordnungenBestaetigen { alt, neu } => {
                let n = zahl(conn, OFFENE_PAARE, [alt, neu])?;
                (
                    trf!(
                        "{n} Häuser als dieselben bestätigt: {} und {}",
                        "{n} houses confirmed as the same: {} and {}",
                        name_der_zaehlung(*alt)?,
                        name_der_zaehlung(*neu)?
                    ),
                    Vec::new(),
                )
            }
            VorschlagInhalt::ZuordnungSetzen { haus, ziel, stand } => {
                let paar = paar_text(conn, *haus, *ziel)?;
                let titel = match ZuordnungsStatus::aus_text(stand) {
                    ZuordnungsStatus::Sicher => {
                        trf!("Dasselbe Haus: {paar}", "The same house: {paar}")
                    }
                    ZuordnungsStatus::Abgelehnt => {
                        trf!("Nicht dasselbe Haus: {paar}", "Not the same house: {paar}")
                    }
                    ZuordnungsStatus::Vorschlag => {
                        trf!("Wieder offen: {paar}", "Open again: {paar}")
                    }
                };
                (titel, Vec::new())
            }
            VorschlagInhalt::LesepultAntwort { frage, antwort } => {
                let fragen = self.lesepult_fragen()?;
                let Some(f) = fragen.into_iter().find(|f| f.id == *frage) else {
                    let weg = tr!("Frage aus dem Lesepult", "Question from Lesepult");
                    return Ok((weg.into(), Vec::new()));
                };
                let gewaehlt = f
                    .antworten
                    .iter()
                    .find(|a| a.0 == *antwort)
                    .map(|a| a.1.clone())
                    .unwrap_or_default();
                let staende: Vec<String> = f
                    .staende
                    .iter()
                    .map(|(wo, was)| format!("{wo}: {was}"))
                    .collect();
                (
                    trf!("Aus dem Lesepult: {}", "From Lesepult: {}", f.ueberschrift),
                    vec![z(tr!("Antwort", "Answer"), staende.join("\n"), gewaehlt)],
                )
            }
            VorschlagInhalt::LesepultSchalter { herkunft, an } => {
                let ja = |an: bool| {
                    if an {
                        tr!("an", "on")
                    } else {
                        tr!("aus", "off")
                    }
                };
                (
                    trf!(
                        "Übergaben aus dem Lesepult: {}",
                        "Handovers from Lesepult: {}",
                        lesepult(herkunft)?
                    ),
                    vec![z(
                        tr!("Von selbst übernehmen", "Take over automatically"),
                        ja(!*an).into(),
                        ja(*an).into(),
                    )],
                )
            }
            VorschlagInhalt::LesepultEinlesen { titel, .. } => (
                trf!("Aus dem Lesepult: {titel}", "From Lesepult: {titel}"),
                Vec::new(),
            ),
            VorschlagInhalt::LesepultEntfernen { herkunft } => {
                let e = self.lesepult_entfernen_vorschau(herkunft)?;
                let mut zeilen = vec![z(
                    tr!("Fundstellen", "Source entries"),
                    e.fundstellen.to_string(),
                    String::new(),
                )];
                if !e.geaendert.is_empty() {
                    zeilen.push(z(
                        tr!("Davon hier geändert", "Changed here"),
                        e.geaendert.join("\n"),
                        String::new(),
                    ));
                }
                (
                    trf!(
                        "Wieder entfernen: {}",
                        "Remove again: {}",
                        lesepult(herkunft)?
                    ),
                    zeilen,
                )
            }
            _ => import_beschreiben(v),
        })
    }

    /// Nimmt für die KI eine Datei auf: `f` schreibt und sagt, was es war. Es zählt, bleibt aber
    /// „KI, ungeprüft“, bis ein Mensch den Import gelten lässt, und geht als Ganzes zurück.
    pub fn ki_importieren<T>(
        &mut self,
        durchgang: i64,
        grund: &str,
        f: impl FnOnce(&Schreiber) -> Result<(T, VorschlagInhalt)>,
    ) -> Result<(i64, T)> {
        if grund.trim().is_empty() {
            return Err(Fehler::Ungueltig(
                tr!("Die Begründung fehlt.", "The reason is missing.").into(),
            ));
        }
        self.mit_sicherung(durchgang, |s| {
            let ((wert, inhalt), umkehr) = umkehr::aufzeichnen(s, |s| {
                let (wert, inhalt) = f(s)?;
                if let VorschlagInhalt::TabelleImportieren { quellen, .. } = &inhalt {
                    s.tx.execute(
                        "UPDATE citations SET status = 'pruefen', pruefgrund = ?1 \
                         WHERE status = 'ok' AND source_id IN (SELECT value FROM json_each(?2))",
                        params![ART_KI_ERLEDIGT, als_liste(quellen)],
                    )?;
                }
                Ok((wert, inhalt))
            })?;
            let (titel, zeilen) = import_beschreiben(&inhalt);
            let id = eintragen(s, durchgang, &inhalt, (&titel, &zeilen), grund, &umkehr)?;
            Ok(((id, wert), true))
        })
    }

    /// Liest eine Übergabe für die KI ein. Was die Datei nicht selbst diesem Projekt zuordnet
    /// oder Neueres überschreiben könnte, bleibt beim Menschen.
    pub fn ki_lesepult_uebernehmen(
        &mut self,
        durchgang: i64,
        u: &Uebergabe,
        zuordnung: Option<&Zuordnung>,
        grund: &str,
    ) -> Result<(i64, Bericht)> {
        match self.lesepult_lage(u)? {
            Lage::Neu { ziel_passt: true } | Lage::Uebernehmen { .. } => {}
            Lage::Unveraendert => {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Diese Übergabe ist schon eingelesen.",
                        "This handover has already been read in."
                    )
                    .into(),
                ));
            }
            _ => {
                return Err(Fehler::Ungueltig(
                    tr!(
                        "Ob diese Übergabe hierher gehört und neuer ist, muss der Nutzer entscheiden: Prüfen › Aus Lesepult.",
                        "Whether this handover belongs here and is newer is for the user to decide: Review › From Lesepult."
                    )
                    .into(),
                ));
            }
        }
        let inhalt = VorschlagInhalt::LesepultEinlesen {
            herkunft: u.herkunft().into(),
            titel: u.titel().into(),
            pruefsumme: u.pruefsumme.clone(),
        };
        let zurueckgenommen = self
            .conn
            .prepare("SELECT inhalt FROM ki_aenderungen WHERE status = 'zurueckgenommen'")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .iter()
            .any(|i| serde_json::from_str::<VorschlagInhalt>(i).is_ok_and(|i| i == inhalt));
        if zurueckgenommen {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Diese Übergabe hat der Nutzer zurückgenommen.",
                    "The user has undone this handover."
                )
                .into(),
            ));
        }
        let (titel, _) = self.ordnung_beschreiben(&inhalt)?;
        self.mit_sicherung(durchgang, |s| {
            let (bericht, umkehr) =
                umkehr::aufzeichnen(s, |s| crate::lesepult::uebernehmen_in(s, u, zuordnung))?;
            let mut zeilen: Vec<Zeile> = Vec::new();
            for (feld, n) in [
                (tr!("Neue Einträge", "New entries"), bericht.neu),
                (
                    tr!("Geänderte Einträge", "Changed entries"),
                    bericht.geaendert,
                ),
                (tr!("Offene Fragen", "Open questions"), bericht.fragen),
            ] {
                if n > 0 {
                    zeilen.push((feld.into(), String::new(), n.to_string()));
                }
            }
            let id = eintragen(s, durchgang, &inhalt, (&titel, &zeilen), grund, &umkehr)?;
            Ok(((id, bericht), true))
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::{geaendert, inhalt};
    use super::*;
    use crate::ansicht::tests::beispiel;
    use crate::lesepult::tests::{datei, eintrag, inhalt as uebergabe, person};
    use crate::ueber_haeuser::tests::fall;
    use crate::{KiErgebnis, Pruefstand};

    fn vorgeschlagen(e: KiErgebnis) -> bool {
        matches!(e, KiErgebnis::Vorgeschlagen(_))
    }

    #[test]
    fn erledigte_prueffaelle_bleiben_ungeprueft_bis_ein_mensch_sie_bestaetigt() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let d = p.durchgang_beginnen("KI", "Prüfen").unwrap();
        let id = p.pruef_ids(None).unwrap()[0];
        let gruende = p.fundstelle(id).unwrap().unwrap().pruefgruende;
        assert_eq!(gruende, ["Datum ohne Person", "Gesamtwert"]);
        let vorher = inhalt(p);
        let v = |art: &str, regel| VorschlagInhalt::Prueffaelle {
            pruefart: art.into(),
            einzelheit: None,
            regel,
            fundstellen: vec![id],
        };
        let eins = v("Gesamtwert", KiPruefregel::Bestaetigen);
        let zwei = v("Datum ohne Person", KiPruefregel::Bestaetigen);
        assert!(
            p.ki_aendern(d, &v("Gesamtwert", KiPruefregel::Tauschen), "x")
                .is_err(),
            "die Regel passt nicht"
        );
        geaendert(p.ki_aendern(d, &eins, "Summe der Zeilen").unwrap());
        let f = p.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.pruefgruende, ["Datum ohne Person"]);
        assert_eq!(f.pruefstand, Pruefstand::Unsicher, "einer ist noch offen");
        let a = geaendert(p.ki_aendern(d, &zwei, "Datum der Aufnahme").unwrap());
        let f = p.fundstelle(id).unwrap().unwrap();
        assert!(f.status_pruefen, "nie geprüft durch eine KI");
        assert_eq!(f.pruefstand, Pruefstand::KiUngeprueft);
        assert_eq!(f.pruefgruende, [ART_KI_ERLEDIGT]);
        let l = p.ki_aenderungen().unwrap();
        assert_eq!(l[0].titel, "Prüfgrund erledigt: Datum ohne Person");
        assert!(l[0].zeilen[0].1.contains("Nr. "), "{:?}", l[0].zeilen);
        // schon erledigt: nichts mehr zu tun
        assert!(p.ki_aendern(d, &zwei, "x").is_err());
        // zurück geht es spurlos, bestätigen heißt geprüft
        p.ki_aenderung_verwerfen(d, a).unwrap();
        assert_eq!(p.fundstelle(id).unwrap().unwrap().pruefgruende.len(), 1);
        let a = geaendert(p.ki_aendern(d, &zwei, "Datum der Aufnahme").unwrap());
        p.ki_aenderung_geprueft(a).unwrap();
        let f = p.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.pruefstand, Pruefstand::Geprueft);
        p.durchgang_zuruecknehmen(d, true).unwrap();
        // auch nach der Bestätigung lässt sich alles zurücknehmen, was seither gleich blieb
        let zurueck = p.fundstelle(id).unwrap().unwrap();
        assert!(zurueck.pruefgruende.len() == 2 || inhalt(p) != vorher);
    }

    #[test]
    fn regeln_und_zaehlungen() {
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "Ordnen").unwrap();
        let vorher = (
            inhalt(p),
            p.zuordnungsregeln().unwrap(),
            p.zaehlungen().unwrap(),
        );
        let regel = |regel, muster: &str, bedeutung: &str| VorschlagInhalt::RegelSpeichern {
            regel,
            muster: muster.into(),
            bedeutung: bedeutung.into(),
        };
        assert!(
            p.ki_aendern(d, &regel(None, "modo", "unsinn"), "x")
                .is_err()
        );
        let neu = geaendert(
            p.ki_aendern(d, &regel(None, "modo", "nachfolger"), "steht so da")
                .unwrap(),
        );
        assert_eq!(
            p.ki_aenderungen().unwrap()[0].zeilen[0].2,
            "modo: Nachfolger (ohne Jahr)"
        );
        let id = vorher.1.0[0].id;
        for v in [
            regel(Some(id), "nun aber", "nachfolger"),
            VorschlagInhalt::RegelLoeschen { regel: id },
        ] {
            assert!(vorgeschlagen(p.ki_aendern(d, &v, "x").unwrap()));
        }
        let z = VorschlagInhalt::ZaehlungAnlegen {
            name: "Zählung 1900".into(),
            von: Some(1900),
            bis: None,
        };
        let zaehlung = geaendert(p.ki_aendern(d, &z, "Adressbuch").unwrap());
        assert!(p.ki_aendern(d, &z, "x").is_err(), "gibt es schon");
        for id in [zaehlung, neu] {
            p.ki_aenderung_verwerfen(d, id).unwrap();
        }
        assert_eq!(
            vorher,
            (
                inhalt(p),
                p.zuordnungsregeln().unwrap(),
                p.zaehlungen().unwrap()
            )
        );
    }

    #[test]
    fn haeuser_zweier_zaehlungen() {
        let mut f = fall();
        let p = &mut f.projekt;
        let d = p.durchgang_beginnen("KI", "Ordnen").unwrap();
        let (alt, neu): (i64, i64) = p
            .conn
            .query_row(
                "SELECT a.zaehlung_id, b.zaehlung_id FROM haus_zuordnungen z \
                 JOIN houses a ON a.id = z.haus_id JOIN houses b ON b.id = z.ziel_id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let vorher = inhalt(p);
        let stand = |p: &Projekt| {
            let l = p.zuordnungen_zwischen(alt, neu).unwrap();
            let sicher = |z: &&crate::ZuordnungZeile| z.status == ZuordnungsStatus::Sicher;
            (l.len(), l.iter().filter(sicher).count())
        };
        assert_eq!(stand(p), (1, 0));
        let suchen = VorschlagInhalt::ZuordnungenSuchen { alt, neu };
        let s = geaendert(p.ki_aendern(d, &suchen, "gleiche Besitzer").unwrap());
        let (paare, _) = stand(p);
        assert!(paare > 1);
        let alle = VorschlagInhalt::ZuordnungenBestaetigen { alt, neu };
        let a = geaendert(p.ki_aendern(d, &alle, "gleiche Folge").unwrap());
        assert_eq!(stand(p), (paare, paare));
        assert!(
            p.ki_aenderungen().unwrap()[0]
                .titel
                .starts_with(&format!("{paare} "))
        );
        p.ki_aenderung_verwerfen(d, a).unwrap();
        p.ki_aenderung_verwerfen(d, s).unwrap();
        assert_eq!(inhalt(p), vorher);
        // ein Paar von Hand; was ein Mensch bestätigt hat, nur als Vorschlag
        let haus = p.haus_id(alt, "3").unwrap().unwrap();
        let ziel = p.haus_id(neu, "4").unwrap().unwrap();
        let paar = |stand: &str| VorschlagInhalt::ZuordnungSetzen {
            haus,
            ziel,
            stand: stand.into(),
        };
        geaendert(p.ki_aendern(d, &paar("vorschlag"), "Haas").unwrap());
        geaendert(p.ki_aendern(d, &paar("sicher"), "Haas").unwrap());
        assert!(vorgeschlagen(
            p.ki_aendern(d, &paar("abgelehnt"), "x").unwrap()
        ));
        let weg = VorschlagInhalt::ZuordnungSetzen {
            haus,
            ziel: 9999,
            stand: "sicher".into(),
        };
        assert!(p.ki_aendern(d, &weg, "x").is_err());
    }

    #[test]
    fn uebergabe_einlesen_beantworten_und_zuruecknehmen() {
        let mut b = beispiel();
        let p = &mut b.projekt;
        let d = p.durchgang_beginnen("KI", "Lesepult").unwrap();
        let eva = || person(1, "hauptperson", "Eva", "Beispiel");
        let mut i = uebergabe(vec![eintrag(1, "Taufe", "1808-03-01", "114", vec![eva()])]);
        let u = datei(1, &i);
        let z = p.lesepult_vorschau(&u).unwrap().zuordnung();
        assert!(
            p.ki_lesepult_uebernehmen(d, &u, Some(&z), "x").is_err(),
            "ohne Ziel weiß nur der Mensch, ob sie hierher gehört"
        );
        i["ziel"] = json!(p.projekt_kennung().unwrap());
        let u = datei(1, &i);
        let vorher = inhalt(p);
        let (id, bericht) = p
            .ki_lesepult_uebernehmen(d, &u, Some(&z), "liegt da")
            .unwrap();
        assert_eq!(bericht.neu, 1);
        assert!(
            p.ki_lesepult_uebernehmen(d, &u, None, "x").is_err(),
            "schon da"
        );
        p.ki_aenderung_verwerfen(d, id).unwrap();
        assert_eq!(inhalt(p), vorher);
        assert!(p.lesepult_projekte().unwrap().is_empty());
        p.ki_lesepult_uebernehmen(d, &u, Some(&z), "liegt da")
            .unwrap();

        // beidseitig geändert: behalten gilt gleich, überschreiben nur als Vorschlag
        let f: i64 = p
            .conn
            .query_row("SELECT citation_id FROM lesepult_eintraege", [], |r| {
                r.get(0)
            })
            .unwrap();
        let mut e = p.erfassung_von(f).unwrap().unwrap();
        e.haus = "116".into();
        p.fundstelle_speichern(Some(f), &e).unwrap();
        i["eintraege"][0]["haus"]["nummer"] = json!("117");
        let (_, bericht) = p
            .ki_lesepult_uebernehmen(d, &datei(2, &i), None, "neu")
            .unwrap();
        assert_eq!(bericht.fragen, 1);
        let frage = p.lesepult_fragen().unwrap()[0].id;
        let antwort = |antwort| VorschlagInhalt::LesepultAntwort { frage, antwort };
        let dort = antwort(Antwort::Lesepult);
        assert!(vorgeschlagen(p.ki_aendern(d, &dort, "dort neuer").unwrap()));
        let l = p.vorschlaege().unwrap();
        assert!(
            l[0].titel.starts_with("Aus dem Lesepult: Haus"),
            "{}",
            l[0].titel
        );
        assert_eq!(l[0].zeilen[0].2, "Wie im Lesepult");
        geaendert(p.ki_aendern(d, &antwort(Antwort::Hier), "Plan").unwrap());
        assert!(p.lesepult_fragen().unwrap().is_empty());
        assert!(p.vorschlaege().unwrap()[0].hindernis.is_some());

        let herkunft = u.herkunft().to_owned();
        let aus = VorschlagInhalt::LesepultSchalter {
            herkunft: herkunft.clone(),
            an: false,
        };
        geaendert(p.ki_aendern(d, &aus, "gewünscht").unwrap());
        assert!(!p.lesepult_projekte().unwrap()[0].automatisch);
        let weg = VorschlagInhalt::LesepultEntfernen { herkunft };
        assert!(vorgeschlagen(p.ki_aendern(d, &weg, "doppelt").unwrap()));
        let v = p.vorschlaege().unwrap().pop().unwrap();
        assert!(v.titel.starts_with("Wieder entfernen: "));
        p.vorschlag_annehmen(v.id).unwrap();
        assert!(p.lesepult_projekte().unwrap().is_empty());
    }
}
