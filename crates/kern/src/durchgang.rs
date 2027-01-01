//! Durchgänge: Was eine KI einträgt, ist gekennzeichnet, zu prüfen und auf einmal zurücknehmbar.
//! Vor dem ersten Eintrag eines Durchgangs entsteht eine Kopie der Projektdatei.

use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::erfassen::{aufraeumen, loeschen_in, speichern_in};
use crate::hausnummer::normalisieren;
use crate::projekt::sicherung_anlegen;
use crate::pruefarten::{ART_KI, TRENNER};
use crate::schreiben::schluessel;
use crate::{Erfassung, Fehler, NeueQuelle, Projekt, QuelleId, Result, Schreiber};

/// Höchstens so viele Fundstellen auf einmal.
pub const SCHUB: usize = 100;
/// So viele Sicherungen vor Durchgängen bleiben neben der Projektdatei.
const SICHERUNGEN: usize = 5;

/// Eine Fundstelle, wie eine KI sie einträgt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KiFundstelle {
    pub erfassung: Erfassung,
    /// Was sie unsicher gelesen hat; wird je ein Prüfgrund.
    pub unsicher: Vec<String>,
}

/// Was aus einer Fundstelle der KI wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eingetragen {
    pub fundstelle: i64,
    /// Gleiche Quelle, Angabe, Haus und Wortlaut: nichts eingetragen.
    pub schon_vorhanden: bool,
    /// Die Hausnummer gab es in der Zählung noch nicht.
    pub haus_neu: bool,
    /// Namen, für die es im Haus keine eindeutige Person gab.
    pub unklar: Vec<String>,
}

/// Ein Durchgang und was heute noch von ihm da ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Durchgang {
    pub id: i64,
    pub programm: String,
    pub beschreibung: String,
    /// Ortszeit, „2026-12-26T14:12“.
    pub begonnen: String,
    /// Dateiname der Kopie vor dem ersten Eintrag, solange es sie gibt.
    pub sicherung: Option<String>,
    pub zurueckgenommen: bool,
    pub quellen: usize,
    pub fundstellen: usize,
    /// Fundstellen, die noch kein Mensch bestätigt hat.
    pub offen: usize,
    /// Davon unsicher: Sie zählen erst nach dem Prüfen.
    pub unsicher: usize,
    /// Von den offenen unverändert seit dem Eintragen: Diese nimmt „Zurücknehmen“ weg.
    pub unberuehrt: usize,
    pub vorschlaege_offen: usize,
    /// Änderungen an Vorhandenem, die gelten; zurückgenommene zählen nicht.
    pub aenderungen: usize,
    /// Davon noch von keinem Menschen angesehen.
    pub aenderungen_offen: usize,
}

/// Was das Zurücknehmen bewirkt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zuruecknahme {
    pub entfernt: usize,
    /// Geprüfte oder geänderte Fundstellen, die noch da sind.
    pub geblieben: usize,
    /// Zurückgenommene Änderungen an Vorhandenem.
    pub aenderungen: usize,
    /// Änderungen, die geprüft sind oder an denen schon weitergearbeitet wurde.
    pub aenderungen_geblieben: usize,
}

/// Prüfsumme (FNV-1a) über alle Werte der Abfragen; für jede ist `?1` die Nummer `id`.
/// `None`, wenn die erste nichts findet. Muss über Programmversionen gleich bleiben.
pub(crate) fn pruefsumme(conn: &Connection, id: i64, abfragen: &[&str]) -> Result<Option<String>> {
    let mut summe: u64 = 0xcbf2_9ce4_8422_2325;
    let mut dazu = |bytes: &[u8]| {
        for b in bytes {
            summe = (summe ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (i, sql) in abfragen.iter().enumerate() {
        let mut stmt = conn.prepare_cached(sql)?;
        let spalten = stmt.column_count();
        let mut zeilen = stmt.query([id])?;
        let mut leer = true;
        while let Some(z) = zeilen.next()? {
            leer = false;
            for s in 0..spalten {
                match z.get_ref(s)? {
                    // leer und nicht angegeben ist dasselbe
                    ValueRef::Null => {}
                    ValueRef::Integer(n) => dazu(n.to_string().as_bytes()),
                    ValueRef::Real(n) => dazu(n.to_string().as_bytes()),
                    ValueRef::Text(t) | ValueRef::Blob(t) => dazu(t),
                }
                dazu(b"\x1f");
            }
            dazu(b"\x1e");
        }
        if i == 0 && leer {
            return Ok(None);
        }
        dazu(b"\x1d");
    }
    Ok(Some(format!("{summe:016x}")))
}

const SQL_FUNDSTELLE: &str = "SELECT c.source_id, h.hausnummer, c.angabe, c.originaltext, \
     c.bemerkung FROM citations c LEFT JOIN houses h ON h.id = c.haus_id WHERE c.id = ?1";
const SQL_GEBAEUDE: &str = "SELECT bezeichnung, wert_text, wert_fl, datum_text FROM buildings \
     WHERE citation_id = ?1 ORDER BY id";

/// Inhalt einer Fundstelle, ohne Status und Prüfgründe, mit den heutigen Namen der Personen.
pub(crate) fn stand_fundstelle(conn: &Connection, id: i64) -> Result<Option<String>> {
    pruefsumme(
        conn,
        id,
        &[
            SQL_FUNDSTELLE,
            "SELECT e.typ, p.vorname, p.nachname, e.beruf, e.zusatz, e.jahr, e.folge \
             FROM event_citations ec JOIN events e ON e.id = ec.event_id \
             JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1 \
             ORDER BY e.reihenfolge, e.id",
            SQL_GEBAEUDE,
        ],
    )
}

/// Wie [`stand_fundstelle`], aber mit den Namen, wie sie an der Stelle geschrieben sind: Eine
/// umbenannte oder zusammengeführte Person ändert nicht alle Fundstellen, die sie nennen.
fn stand_eintrag(conn: &Connection, id: i64) -> Result<Option<String>> {
    pruefsumme(
        conn,
        id,
        &[
            SQL_FUNDSTELLE,
            "SELECT e.typ, e.name_original, e.beruf, e.zusatz, e.jahr, e.folge \
             FROM event_citations ec JOIN events e ON e.id = ec.event_id \
             WHERE ec.citation_id = ?1 ORDER BY e.reihenfolge, e.id",
            SQL_GEBAEUDE,
        ],
    )
}

/// Angaben einer Quelle.
pub(crate) fn stand_quelle(conn: &Connection, id: i64) -> Result<Option<String>> {
    pruefsumme(
        conn,
        id,
        &[
            "SELECT titel, typ, signatur, archiv, von, bis, bearbeitung, abschrift_von \
           FROM sources WHERE id = ?1",
        ],
    )
}

/// Zähler im Kopf einer SQLite-Datei, der mit jeder Änderung steigt (Byte 24 bis 27).
pub(crate) fn aenderungszaehler(datei: &Path) -> Option<i64> {
    let mut kopf = [0; 28];
    std::fs::File::open(datei)
        .ok()?
        .read_exact(&mut kopf)
        .ok()?;
    Some(i64::from(u32::from_be_bytes([
        kopf[24], kopf[25], kopf[26], kopf[27],
    ])))
}

/// Heißt jede Person der Fundstelle noch so, wie es dort geschrieben steht?
fn namen_wie_geschrieben(conn: &Connection, fundstelle: i64) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "SELECT trim(p.vorname || ' ' || p.nachname), coalesce(e.name_original, '') \
         FROM event_citations ec JOIN events e ON e.id = ec.event_id \
         JOIN persons p ON p.id = e.person_id WHERE ec.citation_id = ?1",
    )?;
    let namen: Vec<(String, String)> = stmt
        .query_map([fundstelle], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(namen.iter().all(|(a, b)| schluessel(a) == schluessel(b)))
}

/// Fehler, wenn es den Durchgang nicht gibt oder er zurückgenommen ist.
pub(crate) fn durchgang_offen(conn: &Connection, id: i64) -> Result<()> {
    let zurueck: Option<bool> = conn
        .query_row(
            "SELECT zurueckgenommen FROM durchgaenge WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match zurueck {
        Some(false) => Ok(()),
        Some(true) => Err(Fehler::Ungueltig(trf!(
            "Durchgang {id} wurde in Hausgeschichte zurückgenommen. Nicht von selbst noch einmal \
             eintragen, sondern nachfragen.",
            "Pass {id} was undone in Hausgeschichte. Do not enter it again automatically, ask first."
        ))),
        None => Err(Fehler::Ungueltig(trf!(
            "Durchgang {id} gibt es nicht. Erst einen beginnen.",
            "There is no pass {id}. Start one first."
        ))),
    }
}

fn schreibbar(e: &KiFundstelle) -> Result<()> {
    if e.erfassung.originaltext.trim().is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Der Wortlaut fehlt. Ohne ihn kann niemand die Fundstelle prüfen.",
                "The wording is missing. Without it nobody can review the source entry."
            )
            .into(),
        ));
    }
    Ok(())
}

/// Schreibt die Fundstelle (`id` = `None`: neu) und kennzeichnet sie.
fn eintragen_in(
    s: &Schreiber,
    durchgang: i64,
    id: Option<i64>,
    f: &KiFundstelle,
) -> Result<Eingetragen> {
    schreibbar(f)?;
    let e = &f.erfassung;
    let aus_lesepult: bool = s.tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM lesepult_baende WHERE source_id = ?1)",
        [e.quelle],
        |r| r.get(0),
    )?;
    if aus_lesepult {
        return Err(Fehler::Ungueltig(
            tr!(
                "Diese Quelle kommt aus dem Lesepult. Einträge darin bitte dort ergänzen.",
                "This source comes from Lesepult. Please add entries to it there."
            )
            .into(),
        ));
    }
    let mut haus_neu = false;
    // ein unbekanntes Haus ist nur auffällig, wo schon jemand anders Häuser erfasst hat
    let mut haus_auffaellig = false;
    let nr = Some(e.haus.trim()).filter(|h| !h.is_empty());
    if let Some(nr) = nr.and_then(normalisieren) {
        let haus: Option<i64> =
            s.tx.query_row(
                "SELECT h.id FROM houses h JOIN sources q ON q.zaehlung_id = h.zaehlung_id \
                 WHERE q.id = ?1 AND h.hausnummer = ?2",
                params![e.quelle, nr],
                |r| r.get(0),
            )
            .optional()?;
        haus_neu = haus.is_none();
        // Was dieser Durchgang selbst eingetragen hat, macht die Nummer nicht bekannt
        let bekannt = haus.is_some()
            && s.tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM citations WHERE haus_id = ?1 AND durchgang_id IS NOT ?2) \
                 OR EXISTS (SELECT 1 FROM plan_flaechen WHERE haus_id = ?1) \
                 OR EXISTS (SELECT 1 FROM plan_zeichnung_haeuser WHERE haus_id = ?1)",
                params![haus, durchgang],
                |r| r.get(0),
            )?;
        haus_auffaellig = !bekannt
            && s.tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM houses h JOIN sources q ON q.zaehlung_id = h.zaehlung_id \
                 JOIN citations c ON c.haus_id = h.id \
                 WHERE q.id = ?1 AND c.durchgang_id IS NOT ?2)",
                params![e.quelle, durchgang],
                |r| r.get(0),
            )?;
    }
    if id.is_none() && !haus_neu {
        let da: Option<i64> =
            s.tx.query_row(
                "SELECT c.id FROM citations c LEFT JOIN houses h ON h.id = c.haus_id \
                 WHERE c.source_id = ?1 AND c.angabe = ?2 AND h.hausnummer IS ?3 \
                 AND trim(coalesce(c.originaltext, ''), char(9, 10, 13, 32)) = ?4",
                params![
                    e.quelle,
                    e.angabe.trim(),
                    nr.and_then(normalisieren),
                    e.originaltext.trim()
                ],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(fundstelle) = da {
            return Ok(Eingetragen {
                fundstelle,
                schon_vorhanden: true,
                haus_neu: false,
                unklar: Vec::new(),
            });
        }
    }
    let mut unklar = Vec::new();
    let fundstelle = speichern_in(s, id, e, Some(&mut unklar))?;
    let mut gruende: Vec<String> = f
        .unsicher
        .iter()
        .map(|u| u.trim())
        .filter(|u| !u.is_empty())
        .map(|u| format!("unsicher gelesen: {u}"))
        .collect();
    gruende.extend(
        unklar
            .iter()
            .map(|n| format!("Person nicht eindeutig: {n}")),
    );
    if haus_auffaellig {
        gruende.push(format!(
            "Hausnummer bisher nicht bekannt: {}",
            e.haus.trim()
        ));
    }
    // die genaueren Gründe zuerst
    gruende.push(ART_KI.into());
    let gruende: Vec<String> = gruende.iter().map(|g| g.replace(TRENNER, ", ")).collect();
    let stand = stand_eintrag(&s.tx, fundstelle)?;
    s.tx.execute(
        "UPDATE citations SET status = 'pruefen', pruefgrund = ?1, durchgang_id = ?2, \
         durchgang_stand = ?3 WHERE id = ?4",
        params![gruende.join(TRENNER), durchgang, stand, fundstelle],
    )?;
    Ok(Eingetragen {
        fundstelle,
        schon_vorhanden: false,
        haus_neu,
        unklar,
    })
}

/// Programme, die Schema 7 nicht kennen, hielten Unbestätigtes für belegt; ohne Schema 8 nähme
/// das Lesepult eigene Einträge für Belege. Sie dürfen die Datei deshalb nur lesen, solange
/// nichts von einer KI oder aus dem Lesepult darin steht.
pub(crate) fn lesbar_ab_setzen(s: &Schreiber) -> Result<()> {
    s.tx.execute(
        "UPDATE projekt_angaben SET lesbar_ab = \
         CASE WHEN EXISTS (SELECT 1 FROM lesepult_fundstellen) THEN 8 \
         WHEN EXISTS (SELECT 1 FROM citations WHERE durchgang_id IS NOT NULL) \
         THEN 7 ELSE 5 END WHERE lesbar_ab <= 8",
        [],
    )?;
    Ok(())
}

/// Fundstellen eines Durchgangs: Nummer, bestätigt, unverändert.
fn fundstellen_von(conn: &Connection, durchgang: i64) -> Result<Vec<(i64, bool, bool)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, status = 'ok', durchgang_stand FROM citations WHERE durchgang_id = ?1 ORDER BY id",
    )?;
    let liste: Vec<(i64, bool, Option<String>)> = stmt
        .query_map([durchgang], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    liste
        .into_iter()
        .map(|(id, geprueft, stand)| Ok((id, geprueft, stand_eintrag(conn, id)? == stand)))
        .collect()
}

impl Projekt {
    /// Beginnt einen Durchgang und gibt seine Nummer zurück.
    pub fn durchgang_beginnen(&mut self, programm: &str, beschreibung: &str) -> Result<i64> {
        let beschreibung = beschreibung.trim();
        if beschreibung.is_empty() {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Bitte beschreiben, was eingetragen wird.",
                    "Please describe what is being entered."
                )
                .into(),
            ));
        }
        self.transaktion(|s| {
            s.tx.execute(
                "INSERT INTO durchgaenge (art, programm, beschreibung, begonnen) \
                 VALUES ('ki', ?1, ?2, strftime('%Y-%m-%dT%H:%M', 'now', 'localtime'))",
                params![programm.trim(), beschreibung],
            )?;
            Ok(s.tx.last_insert_rowid())
        })
    }

    /// Ein Durchgang mit dem, was von ihm da ist; auch ein zurückgenommener.
    pub fn durchgang(&self, id: i64) -> Result<Option<Durchgang>> {
        let kopf = self
            .conn
            .query_row(
                "SELECT programm, beschreibung, begonnen, sicherung, zurueckgenommen, \
                 (SELECT count(*) FROM sources WHERE durchgang_id = d.id), \
                 (SELECT count(*) FROM vorschlaege WHERE durchgang_id = d.id AND status = 'offen'), \
                 (SELECT count(*) FROM ki_aenderungen WHERE durchgang_id = d.id AND status != 'zurueckgenommen'), \
                 (SELECT count(*) FROM ki_aenderungen WHERE durchgang_id = d.id AND status = 'offen'), \
                 (SELECT count(*) FROM zu_pruefen z JOIN citations c ON c.id = z.id \
                  WHERE c.durchgang_id = d.id AND NOT z.sicher) \
                 FROM durchgaenge d WHERE id = ?1",
                [id],
                |r| {
                    Ok(Durchgang {
                        id,
                        programm: r.get(0)?,
                        beschreibung: r.get(1)?,
                        begonnen: r.get(2)?,
                        sicherung: r.get(3)?,
                        zurueckgenommen: r.get(4)?,
                        quellen: r.get::<_, i64>(5)? as usize,
                        vorschlaege_offen: r.get::<_, i64>(6)? as usize,
                        aenderungen: r.get::<_, i64>(7)? as usize,
                        aenderungen_offen: r.get::<_, i64>(8)? as usize,
                        unsicher: r.get::<_, i64>(9)? as usize,
                        fundstellen: 0,
                        offen: 0,
                        unberuehrt: 0,
                    })
                },
            )
            .optional()?;
        let Some(mut d) = kopf else { return Ok(None) };
        // ältere Kopien löscht die App, und auch der Nutzer kann sie wegräumen
        let ordner = self.conn.path().map(Path::new);
        d.sicherung = d
            .sicherung
            .filter(|n| ordner.is_some_and(|p| p.with_file_name(n).exists()));
        for (_, geprueft, gleich) in fundstellen_von(&self.conn, id)? {
            d.fundstellen += 1;
            d.offen += usize::from(!geprueft);
            d.unberuehrt += usize::from(!geprueft && gleich);
        }
        Ok(Some(d))
    }

    /// Alle Durchgänge, der neueste zuerst; zurückgenommene nur, wenn noch etwas da ist.
    pub fn durchgaenge(&self) -> Result<Vec<Durchgang>> {
        let ids: Vec<i64> = self
            .conn
            .prepare("SELECT id FROM durchgaenge ORDER BY id DESC")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut liste = Vec::new();
        for id in ids {
            liste.extend(
                self.durchgang(id)?.filter(|d| {
                    !d.zurueckgenommen || d.fundstellen + d.quellen + d.aenderungen > 0
                }),
            );
        }
        Ok(liste)
    }

    /// Offene Fundstellen eines Durchgangs, unsichere zuerst, sonst in der Reihenfolge des
    /// Eintragens.
    pub fn durchgang_offene(&self, durchgang: i64) -> Result<Vec<i64>> {
        Ok(self
            .conn
            .prepare(
                "SELECT c.id FROM zu_pruefen z JOIN citations c ON c.id = z.id \
                 WHERE c.durchgang_id = ?1 ORDER BY z.sicher, c.id",
            )?
            .query_map([durchgang], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Was im Lesepult eine KI gelesen und noch kein Mensch geprüft hat, unsichere zuerst.
    pub fn lesepult_ki_offene(&self) -> Result<Vec<i64>> {
        Ok(self
            .conn
            .prepare(
                "SELECT z.id FROM zu_pruefen z JOIN lesepult_eintraege l ON l.citation_id = z.id \
                 ORDER BY z.sicher, z.id",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Führt `f` für den Durchgang aus. Vor seinem ersten Eintrag entsteht eine Kopie der Datei,
    /// in derselben Transaktion: So ist sie genau der Stand davor. `f` sagt auch, ob es etwas
    /// eingetragen hat; ohne Eintrag oder nach einem Fehler bleibt keine Kopie zurück.
    pub(crate) fn mit_sicherung<T>(
        &mut self,
        durchgang: i64,
        f: impl FnOnce(&Schreiber) -> Result<(T, bool)>,
    ) -> Result<T> {
        let pfad = self.conn.path().map(|p| Path::new(p).to_path_buf());
        let pfad = pfad.ok_or(Fehler::NurLesend)?;
        let mut kopie: Option<PathBuf> = None;
        let ergebnis = self.transaktion(|s| {
            durchgang_offen(&s.tx, durchgang)?;
            let da: bool = s.tx.query_row(
                "SELECT sicherung IS NOT NULL FROM durchgaenge WHERE id = ?1",
                [durchgang],
                |r| r.get(0),
            )?;
            if !da {
                // Über eine eigene Verbindung: Aus einer Schreibtransaktion heraus kopiert SQLite
                // nicht. Weil sie schon begonnen hat, ändert dazwischen auch niemand sonst etwas.
                let stand = Connection::open_with_flags(&pfad, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                kopie = Some(sicherung_anlegen(
                    &stand,
                    &pfad,
                    &format!("vor-ki-{durchgang}"),
                )?);
            }
            let (wert, eingetragen) = f(s)?;
            if let Some(k) = kopie.as_deref().filter(|_| eingetragen) {
                let name = k.file_name().unwrap_or_default().to_string_lossy();
                s.tx.execute(
                    "UPDATE durchgaenge SET sicherung = ?1, sicherung_stand = ?2 WHERE id = ?3",
                    params![name, aenderungszaehler(k), durchgang],
                )?;
            }
            Ok((wert, eingetragen))
        });
        match (ergebnis, kopie) {
            (Ok((wert, true)), Some(k)) => {
                self.alte_sicherungen_loeschen(&pfad, &k)?;
                Ok(wert)
            }
            (ergebnis, kopie) => {
                if let Some(k) = kopie {
                    let _ = std::fs::remove_file(k);
                }
                ergebnis.map(|(wert, _)| wert)
            }
        }
    }

    /// Behält `neu` und die neuesten anderen Kopien. Gelöscht wird nur, was dieses Projekt selbst
    /// angelegt hat (eine unter anderem Namen gespeicherte Kopie der Datei kennt auch die Kopien
    /// des Originals) und worin seither niemand gearbeitet hat.
    fn alte_sicherungen_loeschen(&self, pfad: &Path, neu: &Path) -> Result<()> {
        let eigene = format!(
            "{}.vor-ki-",
            pfad.file_stem().unwrap_or_default().to_string_lossy()
        );
        let alle: Vec<(String, Option<i64>)> = self
            .conn
            .prepare(
                "SELECT sicherung, sicherung_stand FROM durchgaenge WHERE sicherung IS NOT NULL \
                 ORDER BY id DESC",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut kopien: Vec<(std::time::SystemTime, PathBuf)> = alle
            .into_iter()
            // der Name kommt aus der Datei: nie aus dem Ordner hinaus
            .filter(|(name, _)| name.starts_with(&eigene) && !name.contains(['/', '\\']))
            .map(|(name, stand)| (pfad.with_file_name(name), stand))
            .filter(|(k, stand)| k != neu && stand.is_some() && aenderungszaehler(k) == *stand)
            .filter_map(|(k, _)| Some((k.metadata().ok()?.modified().ok()?, k)))
            .collect();
        kopien.sort_by_key(|(zeit, _)| std::cmp::Reverse(*zeit));
        for (_, k) in kopien.into_iter().skip(SICHERUNGEN - 1) {
            let _ = std::fs::remove_file(k);
        }
        Ok(())
    }

    /// Trägt eine Quelle ein; ohne Zählung in die erste.
    pub fn ki_quelle_eintragen(
        &mut self,
        durchgang: i64,
        q: &NeueQuelle,
        zaehlung: Option<i64>,
    ) -> Result<i64> {
        let titel = q.titel.trim();
        if titel.is_empty() {
            return Err(Fehler::Ungueltig(
                tr!(
                    "Der Titel darf nicht leer sein.",
                    "The title must not be empty."
                )
                .into(),
            ));
        }
        let gleich = self.quellen_info()?.into_iter().find(|x| {
            x.titel.trim() == titel
                && x.signatur.as_deref().unwrap_or("").trim()
                    == q.signatur.as_deref().unwrap_or("").trim()
        });
        if let Some(x) = gleich {
            return Err(Fehler::Ungueltig(trf!(
                "Diese Quelle gibt es schon, sie hat die Nummer {}.",
                "This source already exists, it has the number {}.",
                x.id
            )));
        }
        self.mit_sicherung(durchgang, |s| {
            let id = s.quelle_anlegen(&NeueQuelle {
                titel: titel.into(),
                ..q.clone()
            })?;
            if let Some(z) = zaehlung {
                s.quelle_in_zaehlung(QuelleId(id.0), z)?;
            }
            let stand = stand_quelle(&s.tx, id.0)?;
            s.tx.execute(
                "UPDATE sources SET durchgang_id = ?1, durchgang_stand = ?2 WHERE id = ?3",
                params![durchgang, stand, id.0],
            )?;
            Ok((id.0, true))
        })
    }

    /// Trägt Fundstellen ein, alle oder keine.
    pub fn ki_fundstellen_eintragen(
        &mut self,
        durchgang: i64,
        liste: &[KiFundstelle],
    ) -> Result<Vec<Eingetragen>> {
        if liste.is_empty() || liste.len() > SCHUB {
            return Err(Fehler::Ungueltig(trf!(
                "Es gehen 1 bis {SCHUB} Fundstellen auf einmal.",
                "1 to {SCHUB} source entries can be added at once."
            )));
        }
        self.mit_sicherung(durchgang, |s| {
            let mut aus = Vec::new();
            for (i, f) in liste.iter().enumerate() {
                aus.push(eintragen_in(s, durchgang, None, f).map_err(|e| match e {
                    Fehler::Ungueltig(t) => Fehler::Ungueltig(trf!(
                        "Fundstelle {} von {}: {t} Es wurde keine eingetragen.",
                        "Source entry {} of {}: {t} None was entered.",
                        i + 1,
                        liste.len()
                    )),
                    e => e,
                })?);
            }
            lesbar_ab_setzen(s)?;
            let eingetragen = aus.iter().any(|e: &Eingetragen| !e.schon_vorhanden);
            Ok((aus, eingetragen))
        })
    }

    /// Ersetzt eine Fundstelle desselben Durchgangs, die noch niemand geprüft oder geändert hat.
    pub fn ki_fundstelle_berichtigen(
        &mut self,
        durchgang: i64,
        fundstelle: i64,
        f: &KiFundstelle,
    ) -> Result<Eingetragen> {
        self.transaktion(|s| {
            durchgang_offen(&s.tx, durchgang)?;
            let eigene = fundstellen_von(&s.tx, durchgang)?
                .into_iter()
                .find(|(id, ..)| *id == fundstelle);
            match eigene {
                Some((_, false, true)) => {}
                Some(_) => {
                    return Err(Fehler::Ungueltig(
                        tr!("Diese Fundstelle hat inzwischen ein Mensch geprüft oder geändert. Eine \
                         Änderung bitte nur vorschlagen.", "A human has reviewed or changed this source entry in the meantime. Please only suggest a change.")
                            .into(),
                    ));
                }
                None => {
                    return Err(Fehler::Ungueltig(trf!(
                        "Fundstelle {fundstelle} gehört nicht zu Durchgang {durchgang}. Eine \
                         Änderung bitte nur vorschlagen.", "Source entry {fundstelle} does not belong to pass {durchgang}. Please only suggest a change."
                    )));
                }
            }
            if !namen_wie_geschrieben(&s.tx, fundstelle)? {
                return Err(Fehler::Ungueltig(
                    tr!("Eine Person dieser Fundstelle wurde inzwischen umbenannt oder zusammengeführt. \
                     Eine Änderung bitte nur vorschlagen.", "A person in this source entry has since been renamed or merged. Please only suggest a change.")
                        .into(),
                ));
            }
            let e = eintragen_in(s, durchgang, Some(fundstelle), f)?;
            aufraeumen(s)?;
            Ok(e)
        })
    }

    /// Entfernt die Fundstellen des Durchgangs, die noch niemand geprüft oder geändert hat (mit
    /// `alles` jede), seine leeren Quellen und offenen Vorschläge. Vorher gehen seine noch nicht
    /// geprüften Änderungen an Vorhandenem zurück, die letzte zuerst.
    pub fn durchgang_zuruecknehmen(&mut self, id: i64, alles: bool) -> Result<Zuruecknahme> {
        self.durchgang_umkehren(id, alles, false)
    }

    /// Die KI nimmt ihren eigenen Durchgang zurück: nur, was noch kein Mensch geprüft hat, und
    /// ohne etwas zu sperren.
    pub fn durchgang_verwerfen(&mut self, id: i64) -> Result<Zuruecknahme> {
        durchgang_offen(&self.conn, id)?;
        self.durchgang_umkehren(id, false, true)
    }

    fn durchgang_umkehren(
        &mut self,
        id: i64,
        alles: bool,
        verwerfen: bool,
    ) -> Result<Zuruecknahme> {
        let (aenderungen, aenderungen_geblieben) =
            self.ki_aenderungen_zuruecknehmen(id, alles, verwerfen)?;
        self.transaktion(|s| {
            let mut z = Zuruecknahme {
                entfernt: 0,
                geblieben: 0,
                aenderungen,
                aenderungen_geblieben,
            };
            for (fundstelle, geprueft, gleich) in fundstellen_von(&s.tx, id)? {
                if alles || (!geprueft && gleich) {
                    loeschen_in(s, fundstelle)?;
                    z.entfernt += 1;
                } else {
                    z.geblieben += 1;
                }
            }
            let quellen: Vec<(i64, Option<String>)> =
                s.tx.prepare(
                    "SELECT id, durchgang_stand FROM sources WHERE durchgang_id = ?1 \
                     AND id NOT IN (SELECT source_id FROM citations) \
                     AND id NOT IN (SELECT abschrift_von FROM sources WHERE abschrift_von IS NOT NULL)",
                )?
                .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (q, stand) in quellen {
                if alles || stand_quelle(&s.tx, q)? == stand {
                    s.tx.execute("DELETE FROM sources WHERE id = ?1", [q])?;
                }
            }
            s.tx.execute(
                "DELETE FROM vorschlaege WHERE durchgang_id = ?1 AND status = 'offen'",
                [id],
            )?;
            s.tx.execute(
                "UPDATE durchgaenge SET zurueckgenommen = 1 WHERE id = ?1",
                [id],
            )?;
            aufraeumen(s)?;
            lesbar_ab_setzen(s)?;
            Ok(z)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ErfassteNennung;
    use crate::ansicht::tests::{Beispiel, beispiel};

    pub(crate) fn fund(
        quelle: i64,
        angabe: &str,
        haus: &str,
        vor: &str,
        nach: &str,
    ) -> KiFundstelle {
        KiFundstelle {
            erfassung: Erfassung {
                quelle,
                angabe: angabe.into(),
                haus: haus.into(),
                originaltext: format!("{angabe}: {vor} {nach}"),
                nennungen: vec![ErfassteNennung {
                    rolle: "Besitzer".into(),
                    vorname: vor.into(),
                    nachname: nach.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            unsicher: Vec::new(),
        }
    }

    /// Alles, was Menschen sehen, als Text.
    fn inhalt(b: &Beispiel) -> String {
        let mut aus = String::new();
        for t in [
            "sources",
            "houses",
            "citations",
            "persons",
            "events",
            "buildings",
        ] {
            let mut stmt = b
                .projekt
                .conn
                .prepare(&format!("SELECT * FROM {t} ORDER BY id"))
                .unwrap();
            let n = stmt.column_count();
            let mut z = stmt.query([]).unwrap();
            while let Some(r) = z.next().unwrap() {
                for i in 0..n {
                    aus.push_str(&format!("{:?}|", r.get_ref(i).unwrap()));
                }
                aus.push('\n');
            }
        }
        aus
    }

    fn lesbar_ab(b: &Beispiel) -> i64 {
        b.projekt
            .conn
            .query_row("SELECT lesbar_ab FROM projekt_angaben", [], |r| r.get(0))
            .unwrap()
    }

    fn kopien(b: &Beispiel) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(b._dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("vor-ki"))
            .collect();
        l.sort();
        l
    }

    #[test]
    fn eingetragen_ist_gekennzeichnet_und_zurueckgenommen_ist_alles_wie_vorher() {
        let mut b = beispiel();
        let vorher = inhalt(&b);
        assert_eq!(lesbar_ab(&b), 5);
        let d = b
            .projekt
            .durchgang_beginnen("Claude", " Seite 12 ")
            .unwrap();
        assert!(kopien(&b).is_empty(), "erst mit dem ersten Eintrag");
        let q = b
            .projekt
            .ki_quelle_eintragen(
                d,
                &NeueQuelle {
                    titel: "Bürgerbuch".into(),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        let liste: Vec<_> = (0..40)
            .map(|i| {
                fund(
                    q,
                    &format!("Nr. {i}"),
                    &format!("{}", 101 + i),
                    "Eva",
                    "Neu",
                )
            })
            .collect();
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        assert_eq!(e.len(), 40);
        assert_eq!(kopien(&b), ["a.vor-ki-1.hausgeschichte"]);
        let kopie = Projekt::oeffnen(&b._dir.path().join("a.vor-ki-1.hausgeschichte")).unwrap();
        assert_eq!(kopie.quellen_info().unwrap().len(), 2, "Stand davor");
        assert_eq!(lesbar_ab(&b), 7);

        let f = b.projekt.fundstelle(e[0].fundstelle).unwrap().unwrap();
        assert!(f.von_ki && f.status_pruefen);
        assert_eq!(f.pruefgruende, [ART_KI]);
        assert!(!e[0].haus_neu && e[2].haus_neu);
        let f = b.projekt.fundstelle(e[2].fundstelle).unwrap().unwrap();
        assert_eq!(
            f.pruefgruende,
            ["Hausnummer bisher nicht bekannt: 103", ART_KI]
        );
        let d1 = b.projekt.durchgang(d).unwrap().unwrap();
        assert_eq!(
            (d1.fundstellen, d1.offen, d1.unberuehrt, d1.quellen),
            (40, 40, 40, 1)
        );
        assert_eq!(d1.beschreibung, "Seite 12");

        let z = b.projekt.durchgang_zuruecknehmen(d, false).unwrap();
        assert_eq!((z.entfernt, z.geblieben), (40, 0));
        assert_eq!(inhalt(&b), vorher);
        assert_eq!(lesbar_ab(&b), 5);
        assert!(b.projekt.durchgaenge().unwrap().is_empty());
        let f = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap_err();
        assert!(f.to_string().contains("zurückgenommen"), "{f}");
        assert_eq!(b.projekt.durchgang_beginnen("Claude", "x").unwrap(), d + 1);
    }

    #[test]
    fn geprueftes_und_geaendertes_uebersteht_das_zuruecknehmen() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let liste: Vec<_> = ["S. 1", "S. 2", "S. 3"]
            .map(|a| fund(b.b1.0, a, "102", "Georg", "Weber"))
            .into();
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        let weber = b
            .projekt
            .fundstelle(e[0].fundstelle)
            .unwrap()
            .unwrap()
            .nennungen[0]
            .person_id;
        assert_eq!(e[0].unklar, Vec::<String>::new());
        b.projekt.als_geprueft(e[0].fundstelle).unwrap();
        let mut anders = b.projekt.erfassung_von(e[1].fundstelle).unwrap().unwrap();
        anders.bemerkung = "berichtigt".into();
        b.projekt
            .fundstelle_speichern(Some(e[1].fundstelle), &anders)
            .unwrap();
        let d1 = b.projekt.durchgang(d).unwrap().unwrap();
        assert_eq!((d1.fundstellen, d1.offen, d1.unberuehrt), (3, 2, 1));

        let z = b.projekt.durchgang_zuruecknehmen(d, false).unwrap();
        assert_eq!((z.entfernt, z.geblieben), (1, 2));
        assert!(b.projekt.fundstelle(e[2].fundstelle).unwrap().is_none());
        assert_eq!(b.projekt.durchgaenge().unwrap().len(), 1);
        let z = b.projekt.durchgang_zuruecknehmen(d, true).unwrap();
        assert_eq!((z.entfernt, z.geblieben), (2, 0));
        assert!(
            b.projekt.person_ansicht(weber).unwrap().is_some(),
            "Georg Weber steht auch in anderen Quellen"
        );
    }

    #[test]
    fn nur_einzeln_pruefen() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let mut f = fund(b.b1.0, "S. 1", "102", "Georg", "Weber");
        f.unsicher = vec!["Weber; oder Wener".into()];
        let id = b.projekt.ki_fundstellen_eintragen(d, &[f]).unwrap()[0].fundstelle;
        let offen = |b: &Beispiel| b.projekt.fundstelle(id).unwrap().unwrap().status_pruefen;
        for g in b.projekt.pruefgruppen(None).unwrap() {
            for r in g.regeln(None) {
                b.projekt
                    .pruefgrund_erledigen(&[id], &g.art, None, r)
                    .unwrap();
            }
        }
        for r in [
            crate::PruefRegel::DeutungBestaetigen,
            crate::PruefRegel::Belassen,
        ] {
            assert!(
                b.projekt
                    .pruefgrund_erledigen(&[id], ART_KI, None, r)
                    .is_err()
            );
        }
        b.projekt.regeln_anwenden().unwrap();
        let mut e = b.projekt.erfassung_von(id).unwrap().unwrap();
        e.bemerkung = "x".into();
        b.projekt.fundstelle_speichern(Some(id), &e).unwrap();
        assert!(offen(&b));
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.pruefgruende, [ART_KI], "der andere Grund ist erledigt");
        b.projekt.als_geprueft(id).unwrap();
        assert!(!offen(&b));
        assert!(b.projekt.fundstelle(id).unwrap().unwrap().von_ki);
    }

    #[test]
    fn ein_fehler_laesst_alles_unveraendert() {
        let mut b = beispiel();
        let vorher = inhalt(&b);
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let mut liste: Vec<_> = (0..100)
            .map(|i| fund(b.b1.0, &format!("S. {i}"), "102", "Eva", "Neu"))
            .collect();
        liste[56].erfassung.originaltext = " ".into();
        let f = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap_err();
        assert!(f.to_string().contains("Fundstelle 57 von 100"), "{f}");
        assert_eq!(inhalt(&b), vorher);
        assert_eq!(lesbar_ab(&b), 5);
        liste.push(liste[0].clone());
        assert!(b.projekt.ki_fundstellen_eintragen(d, &liste).is_err());
        assert!(b.projekt.ki_fundstellen_eintragen(99, &liste[..1]).is_err());
    }

    #[test]
    fn doppeltes_wird_uebersprungen() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let f = fund(b.b1.0, "S. 1", "102", "Eva", "Neu");
        let mut anderes_haus = f.clone();
        anderes_haus.erfassung.haus = "101".into();
        let e = b
            .projekt
            .ki_fundstellen_eintragen(d, &[f.clone(), f.clone(), anderes_haus])
            .unwrap();
        assert_eq!(
            e.iter().map(|e| e.schon_vorhanden).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(e[0].fundstelle, e[1].fundstelle);
        let e = b.projekt.ki_fundstellen_eintragen(d, &[f]).unwrap();
        assert!(e[0].schon_vorhanden);
    }

    #[test]
    fn bei_gleichnamigen_wird_nicht_geraten() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let mut alt = fund(b.b1.0, "S. 1", "102", "Georg", "Weber");
        alt.erfassung.nennungen[0].zusatz = "alt".into();
        let mut jung = fund(b.b1.0, "S. 2", "102", "Georg", "Weber");
        jung.erfassung.nennungen[0].zusatz = "jung".into();
        let ohne = fund(b.b1.0, "S. 3", "102", "Georg", "Weber");
        let e = b
            .projekt
            .ki_fundstellen_eintragen(d, &[alt, jung, ohne])
            .unwrap();
        let person = |i: usize| {
            b.projekt
                .fundstelle(e[i].fundstelle)
                .unwrap()
                .unwrap()
                .nennungen[0]
                .person_id
        };
        assert!(
            e[0].unklar.is_empty(),
            "genau einer, nichts spricht dagegen"
        );
        assert_eq!(e[1].unklar, ["Georg Weber"]);
        assert_eq!(e[2].unklar, ["Georg Weber"]);
        assert!(person(1) != person(0) && person(2) != person(0) && person(2) != person(1));
        let f = b.projekt.fundstelle(e[2].fundstelle).unwrap().unwrap();
        assert_eq!(
            f.pruefgruende,
            ["Person nicht eindeutig: Georg Weber", ART_KI]
        );
    }

    #[test]
    fn berichtigen_nur_eigenes_und_unberuehrtes() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let id = b
            .projekt
            .ki_fundstellen_eintragen(d, &[fund(b.b1.0, "S. 1", "102", "Eva", "Neu")])
            .unwrap()[0]
            .fundstelle;
        let neu = fund(b.b1.0, "S. 1", "102", "Eva", "Neumann");
        b.projekt.ki_fundstelle_berichtigen(d, id, &neu).unwrap();
        let f = b.projekt.fundstelle(id).unwrap().unwrap();
        assert_eq!(f.nennungen[0].name(), "Eva Neumann");
        assert_eq!(b.projekt.durchgang(d).unwrap().unwrap().unberuehrt, 1);
        assert!(b.projekt.personen_suchen("Eva Neu").unwrap().len() == 1);

        let fremde = b.projekt.pruef_ids(None).unwrap();
        let fremde = *fremde.iter().find(|x| **x != id).unwrap();
        assert!(
            b.projekt
                .ki_fundstelle_berichtigen(d, fremde, &neu)
                .is_err()
        );
        let d2 = b.projekt.durchgang_beginnen("Claude", "y").unwrap();
        assert!(b.projekt.ki_fundstelle_berichtigen(d2, id, &neu).is_err());
        b.projekt.als_geprueft(id).unwrap();
        assert!(b.projekt.ki_fundstelle_berichtigen(d, id, &neu).is_err());
    }

    #[test]
    fn fuenf_sicherungen_bleiben_und_fremde_werden_nicht_geloescht() {
        let mut b = beispiel();
        for i in 1..=6 {
            let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
            b.projekt
                .ki_fundstellen_eintragen(d, &[fund(b.b1.0, &format!("S. {i}"), "102", "A", "B")])
                .unwrap();
        }
        assert_eq!(kopien(&b).len(), 5);
        assert!(!kopien(&b).contains(&"a.vor-ki-1.hausgeschichte".to_string()));
        // unter anderem Namen gespeichert: die Kopien des Originals gehören ihr nicht
        let zweite = b._dir.path().join("b.hausgeschichte");
        std::fs::copy(b._dir.path().join("a.hausgeschichte"), &zweite).unwrap();
        let mut p = Projekt::oeffnen(&zweite).unwrap();
        let d = p.durchgang_beginnen("Claude", "x").unwrap();
        p.ki_fundstellen_eintragen(d, &[fund(b.b1.0, "S. 9", "102", "A", "B")])
            .unwrap();
        assert_eq!(kopien(&b).len(), 6);
    }

    #[test]
    fn die_sicherung_ist_der_stand_vor_dem_ersten_eintrag() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let gut = fund(b.b1.0, "S. 1", "102", "Eva", "Neu");
        let mut falsch = fund(b.b1.0, "S. 2", "102", "Eva", "Neu");
        falsch.erfassung.nennungen[0].nachname = String::new();
        b.projekt
            .ki_fundstellen_eintragen(d, &[gut.clone(), falsch])
            .unwrap_err();
        assert!(kopien(&b).is_empty(), "nichts eingetragen, keine Kopie");
        // dazwischen arbeitet jemand weiter
        let fs = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt.als_geprueft(fs).unwrap();
        b.projekt.ki_fundstellen_eintragen(d, &[gut]).unwrap();
        let kopie = Projekt::oeffnen(&b._dir.path().join("a.vor-ki-1.hausgeschichte")).unwrap();
        assert!(!kopie.fundstelle(fs).unwrap().unwrap().status_pruefen);
    }

    #[test]
    fn ein_wieder_aufgenommener_durchgang_behaelt_seine_sicherung() {
        let mut b = beispiel();
        let erster = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let eintragen = |d: i64, b: &mut Beispiel| {
            let f = fund(b.b1.0, &format!("S. {d}"), "102", "A", "B");
            b.projekt.ki_fundstellen_eintragen(d, &[f]).unwrap();
        };
        for _ in 0..5 {
            let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
            eintragen(d, &mut b);
        }
        eintragen(erster, &mut b);
        assert_eq!(kopien(&b).len(), 5);
        assert!(kopien(&b).contains(&"a.vor-ki-1.hausgeschichte".to_string()));
        // was es nicht mehr gibt, wird nicht mehr genannt
        let genannt = |d| b.projekt.durchgang(d).unwrap().unwrap().sicherung;
        assert_eq!(genannt(1).as_deref(), Some("a.vor-ki-1.hausgeschichte"));
        assert_eq!((2..=6).filter(|d| genannt(*d).is_some()).count(), 4);
    }

    #[test]
    fn eine_sicherung_in_der_jemand_arbeitet_bleibt() {
        let mut b = beispiel();
        for i in 1..=7 {
            let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
            let f = fund(b.b1.0, &format!("S. {i}"), "102", "A", "B");
            b.projekt.ki_fundstellen_eintragen(d, &[f]).unwrap();
            if i == 1 {
                let mut k =
                    Projekt::oeffnen(&b._dir.path().join("a.vor-ki-1.hausgeschichte")).unwrap();
                let fs = k.pruef_ids(None).unwrap()[0];
                k.als_geprueft(fs).unwrap();
            }
        }
        let k = kopien(&b);
        assert!(
            k.contains(&"a.vor-ki-1.hausgeschichte".to_string()),
            "{k:?}"
        );
        assert!(
            !k.contains(&"a.vor-ki-2.hausgeschichte".to_string()),
            "{k:?}"
        );
    }

    #[test]
    fn unbekannte_hausnummer_bleibt_gekennzeichnet() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let liste = [
            fund(b.b1.0, "S. 1", "1080", "Eva", "Neu"),
            fund(b.b1.0, "S. 2", "1080", "Eva", "Neu"),
        ];
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        b.projekt
            .ki_fundstelle_berichtigen(
                d,
                e[0].fundstelle,
                &fund(b.b1.0, "S. 1a", "1080", "Eva", "Neu"),
            )
            .unwrap();
        for e in &e {
            let f = b.projekt.fundstelle(e.fundstelle).unwrap().unwrap();
            assert_eq!(
                f.pruefgruende,
                ["Hausnummer bisher nicht bekannt: 1080", ART_KI]
            );
        }
    }

    #[test]
    fn eine_umbenannte_person_macht_ihre_fundstellen_nicht_geaendert() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let liste = ["S. 1", "S. 2"].map(|a| fund(b.b1.0, a, "102", "Eva", "Neu"));
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        let eva = b
            .projekt
            .fundstelle(e[0].fundstelle)
            .unwrap()
            .unwrap()
            .nennungen[0]
            .person_id;
        b.projekt.person_umbenennen(eva, "Eva", "Neun").unwrap();
        assert_eq!(b.projekt.durchgang(d).unwrap().unwrap().unberuehrt, 2);
        // Berichtigen nähme den Namen zurück, den ein Mensch gesetzt hat
        let f = b
            .projekt
            .ki_fundstelle_berichtigen(d, e[0].fundstelle, &liste[1])
            .unwrap_err();
        assert!(f.to_string().contains("umbenannt"), "{f}");
        let z = b.projekt.durchgang_zuruecknehmen(d, false).unwrap();
        assert_eq!((z.entfernt, z.geblieben), (2, 0));
    }

    #[test]
    fn ohne_ki_fundstelle_lesen_auch_aeltere_programme_wieder() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let liste = ["S. 1", "S. 2"].map(|a| fund(b.b1.0, a, "102", "Eva", "Neu"));
        let e = b.projekt.ki_fundstellen_eintragen(d, &liste).unwrap();
        b.projekt.fundstelle_loeschen(e[0].fundstelle).unwrap();
        assert_eq!(lesbar_ab(&b), 7);
        let v = crate::VorschlagInhalt::FundstelleLoeschen {
            fundstelle: e[1].fundstelle,
        };
        let v = b.projekt.vorschlagen(d, &v, "doppelt").unwrap();
        b.projekt.vorschlag_annehmen(v).unwrap();
        assert_eq!(lesbar_ab(&b), 5);
    }

    #[test]
    fn ungeprueftes_ist_ueberall_gekennzeichnet() {
        let mut b = beispiel();
        let d = b.projekt.durchgang_beginnen("Claude", "x").unwrap();
        let mut f = fund(b.b1.0, "S. 1", "102", "Eva", "Neu");
        f.erfassung.gebaeude = vec![crate::ErfasstesGebaeude {
            art: "Backhaus".into(),
            wert: "50 fl.".into(),
            ..Default::default()
        }];
        let id = b.projekt.ki_fundstellen_eintragen(d, &[f]).unwrap()[0].fundstelle;
        let eva = b.projekt.fundstelle(id).unwrap().unwrap().nennungen[0].person_id;
        let offen = |b: &Beispiel| {
            let p = b.projekt.person_ansicht(eva).unwrap().unwrap();
            let h = b.projekt.haus_ansicht("102").unwrap().unwrap();
            let w = crate::wertgeschichte(&h);
            let s = w.zeilen.iter().find(|z| z.gebaeude == "Backhaus").unwrap();
            let e = serde_json::to_value(b.projekt.exportieren("x").unwrap()).unwrap();
            (
                p.haeuser[0].nennungen[0].pruefstand.ki_offen(),
                s.werte.iter().flatten().all(|s| s.pruefstand.ki_offen()),
                e.to_string().contains("\"ki_offen\":true"),
            )
        };
        assert_eq!(offen(&b), (true, true, true));
        b.projekt.als_geprueft(id).unwrap();
        assert_eq!(offen(&b), (false, false, false));
    }
}
