//! Zählungen: verschiedene Hausnummerierungen eines Ortes und ihre Zuordnung.
//!
//! Jede Quelle gehört zu einer Zählung, jedes Haus ist „Nummer in einer Zählung“. Wurde ein
//! Ort umnummeriert, verknüpft eine Zuordnung das Haus der alten mit dem der neuen Zählung.
//! Den Vorschlag dafür liefert ein Abgleich der beiden Hausfolgen wie bei einem Textvergleich:
//! Die Reihenfolge bleibt erhalten, Lücken sind erlaubt, gemeinsame Namen sind die Belege.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::folge::ereignisse_daneben;
use crate::kennung::{Uebergang, kennung_weitergeben};
use crate::{Fehler, Projekt, Result, Schreiber};

/// Eine Zählung mit Umfang.
#[derive(Debug, Clone, PartialEq)]
pub struct ZaehlungInfo {
    pub id: i64,
    pub name: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub quellen: u64,
    pub haeuser: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZuordnungsStatus {
    Vorschlag,
    Sicher,
    Abgelehnt,
}

impl ZuordnungsStatus {
    pub fn als_text(self) -> &'static str {
        match self {
            ZuordnungsStatus::Vorschlag => "vorschlag",
            ZuordnungsStatus::Sicher => "sicher",
            ZuordnungsStatus::Abgelehnt => "abgelehnt",
        }
    }

    pub fn aus_text(t: &str) -> ZuordnungsStatus {
        match t {
            "sicher" => ZuordnungsStatus::Sicher,
            "abgelehnt" => ZuordnungsStatus::Abgelehnt,
            _ => ZuordnungsStatus::Vorschlag,
        }
    }
}

/// Dasselbe Haus in einer anderen Zählung, aus Sicht eines Hauses.
#[derive(Debug, Clone, PartialEq)]
pub struct HausZuordnung {
    pub id: i64,
    /// Das andere Haus.
    pub haus_id: i64,
    pub zaehlung_id: i64,
    pub zaehlung: String,
    pub nr: String,
    pub status: ZuordnungsStatus,
    pub begruendung: Option<String>,
    /// Das andere Haus ist die frühere Nummer.
    pub frueher: bool,
}

/// Eine Zeile der Zuordnungsliste zwischen zwei Zählungen.
#[derive(Debug, Clone, PartialEq)]
pub struct ZuordnungZeile {
    pub id: i64,
    pub alt: String,
    pub neu: String,
    pub status: ZuordnungsStatus,
    pub begruendung: Option<String>,
}

/// Ein vorgeschlagenes Paar alt → neu.
#[derive(Debug, Clone, PartialEq)]
pub struct ZuordnungsVorschlag {
    pub alt_id: i64,
    pub neu_id: i64,
    pub alt: String,
    pub neu: String,
    /// Gemeinsame Namen, die das Paar belegen.
    pub belege: Vec<String>,
    pub gewicht: f64,
}

/// Vereinfachte Schreibung für den Namensvergleich (Jörg/Georg, Petter/Peter, ff/f …).
pub(crate) fn schluessel(wort: &str) -> String {
    vereinfachen(&vorname_angleichen(wort))
}

/// Vornamen-Varianten auf eine Form bringen (Jörg → Georg, Michel → Michael …).
fn vorname_angleichen(wort: &str) -> String {
    let w = wort.trim().trim_end_matches('.').to_lowercase();
    match w.as_str() {
        "jörg" | "jorg" | "görg" => "georg".to_string(),
        "joh" | "hans" | "johannes" => "johann".to_string(),
        "niclaus" | "nicolaus" | "niklaus" | "niclauß" => "nikolaus".to_string(),
        "michel" => "michael".to_string(),
        "philip" => "philipp".to_string(),
        "killian" => "kilian".to_string(),
        "petter" => "peter".to_string(),
        "jacob" => "jakob".to_string(),
        "josef" => "joseph".to_string(),
        "catharina" => "katharina".to_string(),
        "lorentz" => "lorenz".to_string(),
        "caspar" => "kaspar".to_string(),
        "margarethe" => "margaretha".to_string(),
        _ => w,
    }
}

/// Schreibung vereinfachen (ä → a, ph → f, th → t, Doppelbuchstaben …), ohne Vornamen-Angleichung.
pub(crate) fn vereinfachen(wort: &str) -> String {
    let mut s = wort.trim().trim_end_matches('.').to_lowercase();
    for (a, b) in [
        ("ä", "a"),
        ("ö", "o"),
        ("ü", "u"),
        ("ß", "s"),
        ("ph", "f"),
        ("th", "t"),
        ("dt", "t"),
        ("ck", "k"),
        ("tz", "z"),
        ("c", "k"),
        ("y", "i"),
        ("ie", "i"),
        ("d", "t"),
        ("v", "f"),
    ] {
        s = s.replace(a, b);
    }
    let mut aus = String::new();
    for c in s.chars() {
        if !aus.ends_with(c) {
            aus.push(c);
        }
    }
    aus
}

/// Ein Haus in der Folge einer Zählung mit den Namen seiner Personen.
struct Glied {
    id: i64,
    nr: String,
    voll: HashMap<String, String>,
    nach: HashMap<String, String>,
}

/// Siehe [`Projekt::quelle_verschieben`].
pub(crate) fn quelle_verschieben_in(s: &Schreiber, quelle: i64, zaehlung: i64) -> Result<()> {
    let da: Option<i64> =
        s.tx.query_row("SELECT id FROM zaehlungen WHERE id = ?1", [zaehlung], |r| {
            r.get(0)
        })
        .optional()?;
    if da.is_none() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Diese Zählung gibt es nicht.",
                "This numbering does not exist."
            )
            .into(),
        ));
    }
    let aus_lesepult: bool = s.tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM lesepult_baende WHERE source_id = ?1)",
        [quelle],
        |r| r.get(0),
    )?;
    if aus_lesepult {
        return Err(Fehler::Ungueltig(
                    tr!("Diese Quelle kommt aus dem Lesepult. Dort steht bei jedem Eintrag, zu welcher \
                     Zählung sein Haus gehört.", "This source comes from Lesepult. There, every entry states which numbering its house belongs to.")
                        .into(),
                ));
    }
    let vorher = s.quelle_zaehlung(crate::QuelleId(quelle))?;
    // Personen dieser Quelle, die nur in einem Haus stehen: so legt sie der Import an
    let mut stmt = s.tx.prepare(
        "SELECT e.person_id FROM events e WHERE e.haus_id IS NOT NULL AND e.person_id IN \
                 (SELECT x.person_id FROM events x JOIN event_citations ec ON ec.event_id = x.id \
                  JOIN citations c ON c.id = ec.citation_id WHERE c.source_id = ?1) \
                 GROUP BY e.person_id HAVING count(DISTINCT e.haus_id) = 1",
    )?;
    let einzeln: Vec<i64> = stmt
        .query_map([quelle], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    drop(stmt);
    s.quelle_in_zaehlung(crate::QuelleId(quelle), zaehlung)?;
    let mut stmt = s.tx.prepare(
        "SELECT c.id, h.hausnummer FROM citations c JOIN houses h ON h.id = c.haus_id \
                 WHERE c.source_id = ?1",
    )?;
    let liste: Vec<(i64, String)> = stmt
        .query_map([quelle], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    drop(stmt);
    for (fundstelle, nr) in liste {
        let haus = s.haus_in(zaehlung, &nr)?;
        s.tx.execute(
            "UPDATE citations SET haus_id = ?1 WHERE id = ?2",
            params![haus.0, fundstelle],
        )?;
        s.tx.execute(
            "UPDATE events SET haus_id = ?1 WHERE id IN \
                     (SELECT event_id FROM event_citations WHERE citation_id = ?2)",
            params![haus.0, fundstelle],
        )?;
        s.tx.execute(
            "UPDATE buildings SET haus_id = ?1 WHERE citation_id = ?2",
            params![haus.0, fundstelle],
        )?;
    }
    if vorher != zaehlung {
        for p in einzeln {
            nach_verschieben_trennen(s, p, zaehlung)?;
        }
    }
    crate::erfassen::aufraeumen(s)?;
    s.tx.execute(
        "DELETE FROM zaehlungen WHERE id NOT IN (SELECT zaehlung_id FROM sources) \
                 AND id NOT IN (SELECT zaehlung_id FROM houses) \
                 AND id NOT IN (SELECT zaehlung_id FROM plaene) \
                 AND (SELECT count(*) FROM zaehlungen) > 1",
        [],
    )?;
    Ok(())
}

impl Projekt {
    /// Alle Zählungen mit Zahl der Quellen und Häuser.
    pub fn zaehlungen(&self) -> Result<Vec<ZaehlungInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT z.id, z.name, z.von, z.bis, \
             (SELECT count(*) FROM sources s WHERE s.zaehlung_id = z.id), \
             (SELECT count(*) FROM houses h WHERE h.zaehlung_id = z.id \
              AND EXISTS (SELECT 1 FROM citations c WHERE c.haus_id = h.id)) \
             FROM zaehlungen z ORDER BY coalesce(z.von, 0), z.id",
        )?;
        let liste = stmt
            .query_map([], |r| {
                Ok(ZaehlungInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    von: r.get(2)?,
                    bis: r.get(3)?,
                    quellen: r.get::<_, i64>(4)? as u64,
                    haeuser: r.get::<_, i64>(5)? as u64,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Legt eine Zählung an; gibt es den Namen schon, wird diese zurückgegeben.
    pub fn zaehlung_anlegen(
        &mut self,
        name: &str,
        von: Option<i32>,
        bis: Option<i32>,
    ) -> Result<i64> {
        zaehlung_anlegen_in(&self.conn, name, von, bis)
    }

    /// Kennung des Hauses mit dieser Nummer in einer Zählung.
    pub fn haus_id(&self, zaehlung: i64, nr: &str) -> Result<Option<i64>> {
        let Some(nr) = crate::hausnummer::normalisieren(nr) else {
            return Ok(None);
        };
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM houses WHERE zaehlung_id = ?1 AND hausnummer = ?2",
                params![zaehlung, nr],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Legt eine Quelle mit allen Fundstellen in eine andere Zählung. Die Häuser werden dort
    /// unter derselben Nummer geführt; leere Häuser und Zählungen ohne Quelle verschwinden.
    /// Eine Person aus dem Import (nur in einem Haus genannt) verbindet danach keine Häuser
    /// verschiedener Zählungen: Ihre Nennungen in der neuen Zählung gehen an eine Person
    /// gleichen Namens und Stands im Zielhaus, sonst an eine Kopie (Name, Zusatz, Stand, Beruf).
    /// Bleibt dabei nichts zurück, wird sie mit dieser Person im Zielhaus zusammengeführt;
    /// so ergeben B VII 4 und B VII 5 nacheinander verschoben wieder eine Person.
    pub fn quelle_verschieben(&mut self, quelle: i64, zaehlung: i64) -> Result<()> {
        self.transaktion(|s| quelle_verschieben_in(s, quelle, zaehlung))
    }

    /// Repariert Dateien aus der Zeit, als `quelle_verschieben` Personen nicht trennte: Eine
    /// Person, die Häuser verschiedener Zählungen verbindet, die alle dieselbe Nummer tragen,
    /// stammt aus dem Import in eine Zählung und wird je Zählung getrennt (die früheste behält
    /// sie). Bewusst zusammengeführte Personen verbinden meist verschiedene Nummern und bleiben;
    /// gespeichert ist das nicht.
    pub fn reparieren(&mut self) -> Result<Reparatur> {
        self.transaktion(|s| {
            let mut stmt = s.tx.prepare(
                "SELECT e.person_id FROM events e JOIN houses h ON h.id = e.haus_id \
                 WHERE e.id NOT IN (SELECT id FROM lesepult_ereignisse) GROUP BY e.person_id \
                 HAVING count(DISTINCT h.zaehlung_id) > 1 AND count(DISTINCT h.hausnummer) = 1",
            )?;
            let personen: Vec<i64> = stmt
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            drop(stmt);
            for &p in &personen {
                let mut stmt = s.tx.prepare(
                    "SELECT DISTINCT h.zaehlung_id, z.von FROM events e \
                     JOIN houses h ON h.id = e.haus_id JOIN zaehlungen z ON z.id = h.zaehlung_id \
                     WHERE e.person_id = ?1 ORDER BY z.von IS NULL, z.von, h.zaehlung_id",
                )?;
                let zaehlungen: Vec<i64> = stmt
                    .query_map([p], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                drop(stmt);
                for &z in &zaehlungen[1..] {
                    let teil = person_kopieren(s, p)?;
                    nennungen_uebergeben(s, p, teil, z)?;
                }
            }
            Ok(Reparatur {
                personen_getrennt: personen.len(),
            })
        })
    }

    /// Setzt die Zuordnung zweier Häuser (früher → später); eine vorhandene wird überschrieben.
    pub fn zuordnung_setzen(
        &mut self,
        haus: i64,
        ziel: i64,
        status: ZuordnungsStatus,
        begruendung: Option<&str>,
    ) -> Result<()> {
        zuordnung_setzen_in(&self.conn, haus, ziel, status, begruendung)
    }

    /// Ändert den Status einer Zuordnung.
    pub fn zuordnung_status(&mut self, id: i64, status: ZuordnungsStatus) -> Result<()> {
        self.conn.execute(
            "UPDATE haus_zuordnungen SET status = ?1 WHERE id = ?2",
            params![status.als_text(), id],
        )?;
        Ok(())
    }

    /// Zuordnungen eines Hauses in beide Richtungen, ohne abgelehnte.
    pub fn zuordnungen_des_hauses(&self, haus: i64) -> Result<Vec<HausZuordnung>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, h.id, h.zaehlung_id, z.name, h.hausnummer, a.status, a.begruendung, a.ziel_id = ?1 \
             FROM haus_zuordnungen a JOIN houses h ON h.id = CASE WHEN a.haus_id = ?1 THEN a.ziel_id ELSE a.haus_id END \
             JOIN zaehlungen z ON z.id = h.zaehlung_id \
             WHERE (a.haus_id = ?1 OR a.ziel_id = ?1) AND a.status != 'abgelehnt' ORDER BY z.von, z.id",
        )?;
        let liste = stmt
            .query_map([haus], |r| {
                Ok(HausZuordnung {
                    id: r.get(0)?,
                    haus_id: r.get(1)?,
                    zaehlung_id: r.get(2)?,
                    zaehlung: r.get(3)?,
                    nr: r.get(4)?,
                    status: ZuordnungsStatus::aus_text(&r.get::<_, String>(5)?),
                    begruendung: r.get(6)?,
                    frueher: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Alle Zuordnungen von einer Zählung in eine andere, nach alter Nummer.
    pub fn zuordnungen_zwischen(&self, alt: i64, neu: i64) -> Result<Vec<ZuordnungZeile>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.id, ha.hausnummer, hn.hausnummer, a.status, a.begruendung FROM haus_zuordnungen a \
             JOIN houses ha ON ha.id = a.haus_id JOIN houses hn ON hn.id = a.ziel_id \
             WHERE ha.zaehlung_id = ?1 AND hn.zaehlung_id = ?2 ORDER BY ha.sortierung, hn.sortierung",
        )?;
        let liste = stmt
            .query_map(params![alt, neu], |r| {
                Ok(ZuordnungZeile {
                    id: r.get(0)?,
                    alt: r.get(1)?,
                    neu: r.get(2)?,
                    status: ZuordnungsStatus::aus_text(&r.get::<_, String>(3)?),
                    begruendung: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(liste)
    }

    /// Schlägt Paare alt → neu vor: Abgleich der beiden Hausfolgen (Reihenfolge bleibt, Lücken
    /// erlaubt). Gemeinsame volle Namen zählen doppelt, seltene mehr als häufige.
    pub fn zuordnung_vorschlagen(&self, alt: i64, neu: i64) -> Result<Vec<ZuordnungsVorschlag>> {
        zuordnung_vorschlagen_in(&self.conn, alt, neu)
    }

    /// Bestätigt alle offenen Vorschläge zwischen zwei Zählungen; abgelehnte bleiben abgelehnt.
    pub fn vorschlaege_bestaetigen(&mut self, alt: i64, neu: i64) -> Result<usize> {
        vorschlaege_bestaetigen_in(&self.conn, alt, neu)
    }

    /// Speichert Vorschläge als Zuordnungen mit Status „vorschlag“; vorhandene bleiben unberührt.
    /// Gibt die Zahl der neu gespeicherten zurück.
    pub fn vorschlaege_speichern(
        &mut self,
        alt: i64,
        neu: i64,
        vorschlaege: &[ZuordnungsVorschlag],
    ) -> Result<usize> {
        let _ = (alt, neu);
        self.transaktion(|s| vorschlaege_speichern_in(&s.tx, vorschlaege))
    }
}

/// Siehe [`Projekt::zaehlung_anlegen`].
pub(crate) fn zaehlung_anlegen_in(
    conn: &Connection,
    name: &str,
    von: Option<i32>,
    bis: Option<i32>,
) -> Result<i64> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Fehler::Ungueltig(
            tr!(
                "Bitte der Zählung einen Namen geben.",
                "Please give the numbering a name."
            )
            .into(),
        ));
    }
    if let Some(id) = conn
        .query_row("SELECT id FROM zaehlungen WHERE name = ?1", [name], |r| {
            r.get(0)
        })
        .optional()?
    {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO zaehlungen (name, von, bis) VALUES (?1, ?2, ?3)",
        params![name, von, bis],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Siehe [`Projekt::zuordnung_setzen`].
pub(crate) fn zuordnung_setzen_in(
    conn: &Connection,
    haus: i64,
    ziel: i64,
    status: ZuordnungsStatus,
    begruendung: Option<&str>,
) -> Result<()> {
    if haus == ziel {
        return Err(Fehler::Ungueltig(
            tr!(
                "Ein Haus kann nicht sich selbst zugeordnet werden.",
                "A house cannot be assigned to itself."
            )
            .into(),
        ));
    }
    conn.execute(
            "INSERT INTO haus_zuordnungen (haus_id, ziel_id, status, begruendung) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (haus_id, ziel_id) DO UPDATE SET status = excluded.status, \
             begruendung = coalesce(excluded.begruendung, haus_zuordnungen.begruendung)",
            params![haus, ziel, status.als_text(), begruendung],
        )?;
    Ok(())
}

/// Siehe [`Projekt::zuordnung_vorschlagen`].
pub(crate) fn zuordnung_vorschlagen_in(
    conn: &Connection,
    alt: i64,
    neu: i64,
) -> Result<Vec<ZuordnungsVorschlag>> {
    let a = hausfolge(conn, alt)?;
    let b = hausfolge(conn, neu)?;
    let mut haeufig: HashMap<&str, f64> = HashMap::new();
    for g in a.iter().chain(b.iter()) {
        for k in g.voll.keys().chain(g.nach.keys()) {
            *haeufig.entry(k.as_str()).or_default() += 1.0;
        }
    }
    let wert = |x: &Glied, y: &Glied| -> (f64, Vec<String>) {
        let mut w = 0.0;
        let mut belege = Vec::new();
        let mut nach_belegt: HashSet<&str> = HashSet::new();
        for (k, anzeige) in &x.voll {
            if y.voll.contains_key(k) {
                w += 2.0 / haeufig[k.as_str()];
                belege.push(anzeige.clone());
                if let Some(n) = k.split(' ').next_back() {
                    nach_belegt.insert(n);
                }
            }
        }
        for (k, anzeige) in &x.nach {
            if y.nach.contains_key(k) && !nach_belegt.contains(k.as_str()) {
                w += 1.0 / haeufig[k.as_str()];
                belege.push(anzeige.clone());
            }
        }
        belege.sort();
        (w, belege)
    };
    const LUECKE: f64 = -0.15;
    const FEHLER: f64 = -0.2;
    let (n, m) = (a.len(), b.len());
    let mut f = vec![vec![0.0f64; m + 1]; n + 1];
    for (i, zeile) in f.iter_mut().enumerate() {
        zeile[0] = i as f64 * LUECKE;
    }
    for (j, x) in f[0].iter_mut().enumerate() {
        *x = j as f64 * LUECKE;
    }
    let treffer = |i: usize, j: usize| {
        let w = wert(&a[i], &b[j]).0;
        if w > 0.0 { w * 3.0 } else { FEHLER }
    };
    for i in 1..=n {
        for j in 1..=m {
            f[i][j] = (f[i - 1][j - 1] + treffer(i - 1, j - 1))
                .max(f[i - 1][j] + LUECKE)
                .max(f[i][j - 1] + LUECKE);
        }
    }
    let (mut i, mut j) = (n, m);
    let mut paare = Vec::new();
    while i > 0 && j > 0 {
        if (f[i][j] - (f[i - 1][j - 1] + treffer(i - 1, j - 1))).abs() < 1e-9 {
            let (w, belege) = wert(&a[i - 1], &b[j - 1]);
            if w > 0.0 {
                paare.push(ZuordnungsVorschlag {
                    alt_id: a[i - 1].id,
                    neu_id: b[j - 1].id,
                    alt: a[i - 1].nr.clone(),
                    neu: b[j - 1].nr.clone(),
                    belege,
                    gewicht: w,
                });
            }
            i -= 1;
            j -= 1;
        } else if (f[i][j] - (f[i - 1][j] + LUECKE)).abs() < 1e-9 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    paare.reverse();
    Ok(paare)
}

/// Siehe [`Projekt::vorschlaege_bestaetigen`].
pub(crate) fn vorschlaege_bestaetigen_in(conn: &Connection, alt: i64, neu: i64) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE haus_zuordnungen SET status = 'sicher' WHERE status = 'vorschlag' \
             AND haus_id IN (SELECT id FROM houses WHERE zaehlung_id = ?1) \
             AND ziel_id IN (SELECT id FROM houses WHERE zaehlung_id = ?2)",
        params![alt, neu],
    )?)
}

/// Siehe [`Projekt::vorschlaege_speichern`].
pub(crate) fn vorschlaege_speichern_in(
    conn: &Connection,
    vorschlaege: &[ZuordnungsVorschlag],
) -> Result<usize> {
    let mut n = 0;
    for v in vorschlaege {
        n += conn.execute(
            "INSERT OR IGNORE INTO haus_zuordnungen (haus_id, ziel_id, status, begruendung) \
                     VALUES (?1, ?2, 'vorschlag', ?3)",
            params![
                v.alt_id,
                v.neu_id,
                format!("Belege: {}", v.belege.join(", "))
            ],
        )?;
    }
    Ok(n)
}

fn hausfolge(conn: &Connection, zaehlung: i64) -> Result<Vec<Glied>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id, h.hausnummer, p.vorname, p.nachname FROM houses h \
             LEFT JOIN events e ON e.haus_id = h.id \
             AND e.id NOT IN ({}) LEFT JOIN persons p ON p.id = e.person_id \
             WHERE h.zaehlung_id = ?1 AND EXISTS (SELECT 1 FROM citations c WHERE c.haus_id = h.id \
             AND c.id NOT IN (SELECT id FROM lesepult_fundstellen_daneben)) \
             ORDER BY h.sortierung, h.hausnummer, h.id",
        ereignisse_daneben()
    ))?;
    let mut folge: Vec<Glied> = Vec::new();
    let mut zeilen = stmt.query([zaehlung])?;
    while let Some(z) = zeilen.next()? {
        let id: i64 = z.get(0)?;
        if folge.last().is_none_or(|g| g.id != id) {
            folge.push(Glied {
                id,
                nr: z.get(1)?,
                voll: HashMap::new(),
                nach: HashMap::new(),
            });
        }
        let (Some(vor), Some(nach)) = (
            z.get::<_, Option<String>>(2)?,
            z.get::<_, Option<String>>(3)?,
        ) else {
            continue;
        };
        let nach_s = schluessel(&nach);
        if nach_s.chars().count() < 3 {
            continue;
        }
        let g = folge.last_mut().expect("eben angelegt");
        if !vor.trim().is_empty() {
            g.voll.insert(
                format!(
                    "{} {nach_s}",
                    schluessel(vor.split_whitespace().next().unwrap_or(""))
                ),
                format!("{} {}", vor.trim(), nach.trim()),
            );
        }
        g.nach.insert(nach_s, nach.trim().to_string());
    }
    Ok(folge)
}

/// Nach dem Verschieben: Person `p` (vorher in einem Haus) nicht über Zählungen verbinden.
fn nach_verschieben_trennen(s: &Schreiber, p: i64, zaehlung: i64) -> Result<()> {
    let haus: Option<i64> =
        s.tx.query_row(
            "SELECT e.haus_id FROM events e JOIN houses h ON h.id = e.haus_id \
             WHERE e.person_id = ?1 AND h.zaehlung_id = ?2 LIMIT 1",
            params![p, zaehlung],
            |r| r.get(0),
        )
        .optional()?;
    let Some(haus) = haus else {
        return Ok(());
    };
    let rest: i64 = s.tx.query_row(
        "SELECT count(*) FROM events e JOIN houses h ON h.id = e.haus_id \
         WHERE e.person_id = ?1 AND h.zaehlung_id != ?2",
        params![p, zaehlung],
        |r| r.get(0),
    )?;
    let zwilling = zwilling_im_haus(s, p, haus)?;
    if rest > 0 {
        let teil = match zwilling {
            Some(q) => {
                verschieden_uebernehmen(s, p, q)?;
                q
            }
            None => person_kopieren(s, p)?,
        };
        nennungen_uebergeben(s, p, teil, zaehlung)?;
    } else if let Some(q) = zwilling {
        crate::personen::zusammenfuehren_in(s, q, p)?;
    }
    Ok(())
}

/// Eine andere Person im Haus mit gleichem Vor- und Nachnamen und Stand (wie
/// `person_im_haus`), nicht als verschieden markiert und nicht Vater oder Sohn.
fn zwilling_im_haus(s: &Schreiber, p: i64, haus: i64) -> Result<Option<i64>> {
    let (vor, nach, stand, vater): (String, String, String, Option<i64>) = s.tx.query_row(
        "SELECT vorname, nachname, coalesce(stand, ''), vater_id FROM persons WHERE id = ?1",
        [p],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let gesucht = (schluessel(&vor), schluessel(&nach), schluessel(&stand));
    let mut stmt = s.tx.prepare(
        "SELECT DISTINCT q.id, q.vorname, q.nachname, coalesce(q.stand, ''), q.vater_id \
         FROM persons q JOIN events e ON e.person_id = q.id \
         WHERE e.haus_id = ?1 AND q.id != ?2 \
         AND e.id NOT IN (SELECT id FROM lesepult_ereignisse) \
         AND NOT EXISTS (SELECT 1 FROM personen_verschieden v \
                         WHERE v.a = min(q.id, ?2) AND v.b = max(q.id, ?2)) \
         ORDER BY q.id",
    )?;
    let mut zeilen = stmt.query(params![haus, p])?;
    while let Some(z) = zeilen.next()? {
        let q: i64 = z.get(0)?;
        let kandidat = (
            schluessel(&z.get::<_, String>(1)?),
            schluessel(&z.get::<_, String>(2)?),
            schluessel(&z.get::<_, String>(3)?),
        );
        let q_vater: Option<i64> = z.get(4)?;
        if kandidat == gesucht && q_vater != Some(p) && vater != Some(q) {
            return Ok(Some(q));
        }
    }
    Ok(None)
}

/// Neue Person mit Name, Zusatz, Stand, Beruf und Geschlecht von `p`; „verschieden von“
/// gilt auch für sie.
fn person_kopieren(s: &Schreiber, p: i64) -> Result<i64> {
    s.tx.execute(
        "INSERT INTO persons (vorname, nachname, zusatz, stand, beruf, geschlecht) \
         SELECT vorname, nachname, zusatz, stand, beruf, geschlecht FROM persons WHERE id = ?1",
        [p],
    )?;
    let neu = s.tx.last_insert_rowid();
    verschieden_uebernehmen(s, p, neu)?;
    Ok(neu)
}

fn verschieden_uebernehmen(s: &Schreiber, von: i64, nach: i64) -> Result<()> {
    s.tx.execute(
        "INSERT OR IGNORE INTO personen_verschieden (a, b) \
         SELECT min(?2, x), max(?2, x) FROM \
         (SELECT CASE WHEN a = ?1 THEN b ELSE a END AS x FROM personen_verschieden \
          WHERE a = ?1 OR b = ?1) WHERE x != ?2",
        params![von, nach],
    )?;
    Ok(())
}

/// Die Nennungen von `von` in Häusern der Zählung gehen an `an`; die Kennung von `von` führt
/// danach zu beiden.
fn nennungen_uebergeben(s: &Schreiber, von: i64, an: i64, zaehlung: i64) -> Result<()> {
    s.tx.execute(
        "UPDATE events SET person_id = ?2 WHERE person_id = ?1 \
         AND haus_id IN (SELECT id FROM houses WHERE zaehlung_id = ?3)",
        params![von, an, zaehlung],
    )?;
    kennung_weitergeben(s, von, an, Uebergang::Abgeteilt)
}

/// Ergebnis von `Projekt::reparieren`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reparatur {
    pub personen_getrennt: usize,
}

#[cfg(test)]
mod tests {
    use crate::ansicht::tests::beispiel;
    use crate::*;

    fn quelle(titel: &str) -> NeueQuelle {
        NeueQuelle {
            titel: titel.into(),
            ..Default::default()
        }
    }

    use crate::ansicht::tests::Beispiel;
    use crate::ueber_haeuser::tests::{nennen, person_ids};

    /// Weitere Nennung einer Quelle in ihrer Zählung (Person nach `person_im_haus`).
    fn nennung(b: &mut Beispiel, q: QuelleId, nr: &str, vor: &str, nach: &str) {
        b.projekt
            .transaktion(|s| {
                let z = s.quelle_zaehlung(q)?;
                nennen(s, q, z, nr, vor, nach, "Besitzer", None)
            })
            .unwrap();
    }

    /// Zählungen, in denen die Person genannt ist, mit der Zahl ihrer Nennungen.
    fn zaehlungen_der_person(p: &Projekt, person: i64) -> Vec<(i64, i64)> {
        p.conn
            .prepare(
                "SELECT h.zaehlung_id, count(*) FROM events e JOIN houses h ON h.id = e.haus_id \
                 WHERE e.person_id = ?1 GROUP BY h.zaehlung_id ORDER BY h.zaehlung_id",
            )
            .unwrap()
            .query_map([person], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn verschieben_trennt_person_ueber_zaehlungen() {
        let mut b = beispiel();
        let b4 = b.b4;
        // Import in eine Zählung: Georg Weber in Nr. 102 aus B VII 1 und B VII 4 ist eine Person
        nennung(&mut b, b4, "102", "Georg", "Weber");
        let weber = person_ids(&b.projekt, "Weber");
        assert_eq!(weber.len(), 1);
        b.projekt
            .conn
            .execute(
                "UPDATE persons SET beruf = 'Häcker', stand = 'ledig', zusatz = 'der Ältere' \
                 WHERE id = ?1",
                [weber[0]],
            )
            .unwrap();
        let andere = b.projekt.zaehlung_anlegen("X", None, None).unwrap();
        let x = person_ids(&b.projekt, "Hofmann")[0];
        b.projekt.als_verschieden(&[weber[0], x]).unwrap();
        let alt = b.projekt.zaehlungen().unwrap()[0].id;
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        assert_ne!(andere, neu);
        b.projekt.quelle_verschieben(b4.0, neu).unwrap();

        let weber = person_ids(&b.projekt, "Weber");
        assert_eq!(weber.len(), 2, "getrennt");
        assert_eq!(zaehlungen_der_person(&b.projekt, weber[0]), [(alt, 1)]);
        assert_eq!(zaehlungen_der_person(&b.projekt, weber[1]), [(neu, 1)]);
        let angaben: (String, String, String, String, String) = b
            .projekt
            .conn
            .query_row(
                "SELECT vorname, nachname, beruf, stand, zusatz FROM persons WHERE id = ?1",
                [weber[1]],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            angaben,
            (
                "Georg".into(),
                "Weber".into(),
                "Häcker".into(),
                "ledig".into(),
                "der Ältere".into()
            )
        );
        let verschieden: i64 = b
            .projekt
            .conn
            .query_row(
                "SELECT count(*) FROM personen_verschieden WHERE a = min(?1, ?2) AND b = max(?1, ?2)",
                [weber[1], x],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(verschieden, 1, "„verschieden von“ gilt für beide Teile");
    }

    #[test]
    fn quellen_nacheinander_verschieben_bleibt_eine_person() {
        let mut b = beispiel();
        let (b1, b4) = (b.b1, b.b4);
        let b5 = b
            .projekt
            .transaktion(|s| s.quelle_anlegen(&quelle("B VII 5")))
            .unwrap();
        // Adam Rein in Nr. 101 aus B VII 4 und B VII 5, Georg Weber in Nr. 102 aus allen dreien
        nennung(&mut b, b5, "101", "Adam", "Rein");
        nennung(&mut b, b4, "102", "Georg", "Weber");
        nennung(&mut b, b5, "102", "Georg", "Weber");
        assert_eq!(person_ids(&b.projekt, "Rein").len(), 1);
        assert_eq!(person_ids(&b.projekt, "Weber").len(), 1);
        let z17 = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b4.0, z17).unwrap();
        b.projekt.quelle_verschieben(b5.0, z17).unwrap();
        let rein = person_ids(&b.projekt, "Rein");
        assert_eq!(rein.len(), 1, "wieder eine Person: {rein:?}");
        assert_eq!(zaehlungen_der_person(&b.projekt, rein[0]), [(z17, 2)]);
        let weber = person_ids(&b.projekt, "Weber");
        assert_eq!(weber.len(), 2, "{weber:?}");
        let mut verteilt: Vec<Vec<(i64, i64)>> = weber
            .iter()
            .map(|&w| zaehlungen_der_person(&b.projekt, w))
            .collect();
        verteilt.sort();
        let alt = b.projekt.zaehlungen().unwrap()[0].id;
        assert_eq!(verteilt, [vec![(alt, 1)], vec![(z17, 2)]]);
        // leere Zählungen räumt quelle_verschieben weg: erst jetzt anlegen
        let z96 = b
            .projekt
            .zaehlung_anlegen("Zählung 1796", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b1.0, z96).unwrap();
        assert_eq!(person_ids(&b.projekt, "Weber").len(), 2);
    }

    #[test]
    fn bewusst_zusammengefuehrte_person_bleibt() {
        let mut b = beispiel();
        let weber = person_ids(&b.projekt, "Weber")[0];
        let rein = person_ids(&b.projekt, "Rein")[0];
        b.projekt.personen_zusammenfuehren(weber, &[rein]).unwrap();
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b.b4.0, neu).unwrap();
        assert_eq!(person_ids(&b.projekt, "Weber"), [weber]);
        assert_eq!(person_ids(&b.projekt, "Rein"), Vec::<i64>::new());
        assert_eq!(zaehlungen_der_person(&b.projekt, weber).len(), 2);
    }

    #[test]
    fn reparieren_trennt_nur_gleiche_nummer() {
        let mut b = beispiel();
        let (b1, b4) = (b.b1, b.b4);
        nennung(&mut b, b4, "102", "Georg", "Weber");
        nennung(&mut b, b1, "100", "Adam", "Rein");
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b4.0, neu).unwrap();
        // Stand alter Dateien: Weber verbindet Nr. 102 beider Zählungen
        let weber = person_ids(&b.projekt, "Weber");
        assert_eq!(weber.len(), 2);
        b.projekt
            .personen_zusammenfuehren(weber[0], &weber[1..])
            .unwrap();
        // bewusst zusammengeführt: Nr. 100 und Nr. 101
        let rein = person_ids(&b.projekt, "Rein");
        assert_eq!(rein.len(), 2);
        b.projekt
            .personen_zusammenfuehren(rein[0], &rein[1..])
            .unwrap();

        assert_eq!(b.projekt.reparieren().unwrap().personen_getrennt, 1);
        let weber = person_ids(&b.projekt, "Weber");
        assert_eq!(weber.len(), 2);
        for w in &weber {
            assert_eq!(zaehlungen_der_person(&b.projekt, *w).len(), 1);
        }
        assert_eq!(person_ids(&b.projekt, "Rein").len(), 1);
        assert_eq!(b.projekt.reparieren().unwrap().personen_getrennt, 0);
    }

    #[test]
    fn neues_projekt_hat_eine_zaehlung() {
        let b = beispiel();
        let z = b.projekt.zaehlungen().unwrap();
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].name, "Hausnummern");
        assert_eq!(z[0].quellen, 2);
        assert_eq!(z[0].haeuser, 3);
    }

    #[test]
    fn gleiche_nummer_in_zwei_zaehlungen() {
        let mut b = beispiel();
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", Some(1817), None)
            .unwrap();
        assert_eq!(
            b.projekt
                .zaehlung_anlegen("Zählung 1817", None, None)
                .unwrap(),
            neu,
            "gleicher Name: dieselbe Zählung"
        );
        b.projekt
            .transaktion(|s| {
                let q = s.quelle_anlegen(&quelle("Steuerliste"))?;
                s.quelle_in_zaehlung(q, neu)?;
                let h = s.haus_in(neu, "102")?;
                let alt = s.haus("102")?;
                assert_ne!(h, alt);
                Ok(())
            })
            .unwrap();
        let z = b.projekt.zaehlungen().unwrap();
        assert_eq!(z[1].name, "Zählung 1817");
        assert_eq!(z[1].quellen, 1);
        assert_eq!(
            b.projekt.haeuser_kurz_in(neu).unwrap().len(),
            0,
            "ohne Fundstelle nicht in der Übersicht"
        );
    }

    #[test]
    fn quelle_in_andere_zaehlung_verschieben() {
        let mut b = beispiel();
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b.b4.0, neu).unwrap();
        let alt = b.projekt.zaehlungen().unwrap()[0].id;
        let in_neu: Vec<String> = b
            .projekt
            .haeuser_kurz_in(neu)
            .unwrap()
            .into_iter()
            .map(|h| h.nr)
            .collect();
        assert_eq!(in_neu, ["101", "101 ½", "102"]);
        let in_alt: Vec<String> = b
            .projekt
            .haeuser_kurz_in(alt)
            .unwrap()
            .into_iter()
            .map(|h| h.nr)
            .collect();
        assert_eq!(in_alt, ["102"], "B VII 1 hat nur 102");
        let h = b.projekt.haus_ansicht_in(neu, "102").unwrap().unwrap();
        assert_eq!(h.quellen.len(), 1);
        assert_eq!(h.quellen[0].quelle.signatur.as_deref(), Some("B VII 4"));
        // leere Häuser der alten Zählung verschwinden
        assert!(b.projekt.haus_ansicht_in(alt, "101").unwrap().is_none());
    }

    #[test]
    fn neue_quelle_nach_entfernter_standardzaehlung() {
        let mut b = beispiel();
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b.b1.0, neu).unwrap();
        b.projekt.quelle_verschieben(b.b4.0, neu).unwrap();
        assert_eq!(
            b.projekt.zaehlungen().unwrap().len(),
            1,
            "leere Standardzählung entfernt"
        );
        let q = b
            .projekt
            .transaktion(|s| s.quelle_anlegen(&quelle("Bürgerbuch")))
            .expect("neue Quelle trotz entfernter Zählung 1");
        let z = b.projekt.transaktion(|s| s.quelle_zaehlung(q)).unwrap();
        assert_eq!(z, neu);
    }

    #[test]
    fn zuordnung_zeigt_fruehere_fundstellen_im_haus() {
        let mut b = beispiel();
        let alt = b.projekt.zaehlungen().unwrap()[0].id;
        let neu = b
            .projekt
            .zaehlung_anlegen("Zählung 1817", None, None)
            .unwrap();
        b.projekt.quelle_verschieben(b.b4.0, neu).unwrap();
        let h_alt = b.projekt.haus_id(alt, "102").unwrap().unwrap();
        let h_neu = b.projekt.haus_id(neu, "102").unwrap().unwrap();
        b.projekt
            .zuordnung_setzen(
                h_alt,
                h_neu,
                ZuordnungsStatus::Sicher,
                Some("Georg Hofmann"),
            )
            .unwrap();
        let h = b.projekt.haus_ansicht_in(neu, "102").unwrap().unwrap();
        assert_eq!(h.quellen.len(), 2, "B VII 1 über die Zuordnung");
        let frueher = h
            .quellen
            .iter()
            .find(|q| q.quelle.signatur.as_deref() == Some("B VII 1"))
            .unwrap();
        assert_eq!(frueher.als.as_deref(), Some("Nr. 102 (Hausnummern)"));
        assert_eq!(h.zuordnungen.len(), 1);
        assert_eq!(h.zuordnungen[0].nr, "102");
        assert_eq!(h.zuordnungen[0].status, ZuordnungsStatus::Sicher);
        // abgelehnte Zuordnungen zählen nicht
        b.projekt
            .zuordnung_setzen(h_alt, h_neu, ZuordnungsStatus::Abgelehnt, None)
            .unwrap();
        assert_eq!(
            b.projekt
                .haus_ansicht_in(neu, "102")
                .unwrap()
                .unwrap()
                .quellen
                .len(),
            1
        );
    }

    #[test]
    fn vorschlag_richtet_hausfolgen_aus() {
        // alte Zählung: 1 Adam Rein, 2 Georg Weber, 2 ½ Eva Kraus, 3 Hans Faber
        // neue Zählung: 1 Adam Rein, 2 Georg Weber, 3 Eva Kraus, 4 Hans Faber (½ wurde ganze Nummer)
        let dir = tempfile::tempdir().unwrap();
        let mut p = Projekt::neu(&dir.path().join("t.hausgeschichte")).unwrap();
        let alt = p.zaehlungen().unwrap()[0].id;
        let neu = p.zaehlung_anlegen("neu", None, None).unwrap();
        let leute = [
            ("1", "1", "Adam", "Rein"),
            ("2", "2", "Georg", "Weber"),
            ("2 ½", "3", "Eva", "Kraus"),
            ("3", "4", "Hans", "Faber"),
        ];
        for (z, quelle_titel, spalte) in [(alt, "Alt", 0usize), (neu, "Neu", 1usize)] {
            let e = Erfassung {
                quelle: 0,
                ..Default::default()
            };
            let _ = e;
            let q = p
                .transaktion(|s| {
                    let q = s.quelle_anlegen(&quelle(quelle_titel))?;
                    s.quelle_in_zaehlung(q, z)?;
                    Ok(q)
                })
                .unwrap();
            for l in leute {
                let nr = if spalte == 0 { l.0 } else { l.1 };
                p.fundstelle_speichern(
                    None,
                    &Erfassung {
                        quelle: q.0,
                        angabe: format!("Nr. {nr}"),
                        haus: nr.into(),
                        nennungen: vec![ErfassteNennung {
                            rolle: "Besitzer".into(),
                            vorname: l.2.into(),
                            nachname: l.3.into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
            }
        }
        let v = p.zuordnung_vorschlagen(alt, neu).unwrap();
        let paare: Vec<(String, String)> =
            v.iter().map(|x| (x.alt.clone(), x.neu.clone())).collect();
        assert_eq!(
            paare,
            [
                ("1".into(), "1".into()),
                ("2".into(), "2".into()),
                ("2 ½".into(), "3".into()),
                ("3".into(), "4".into())
            ]
        );
        assert!(
            v[2].belege.contains(&"Eva Kraus".to_string()),
            "{:?}",
            v[2].belege
        );
        let n = p.vorschlaege_speichern(alt, neu, &v).unwrap();
        assert_eq!(n, 4);
        assert_eq!(
            p.vorschlaege_speichern(alt, neu, &v).unwrap(),
            0,
            "nichts doppelt"
        );
        let h = p.haus_ansicht_in(neu, "3").unwrap().unwrap();
        assert_eq!(h.zuordnungen[0].status, ZuordnungsStatus::Vorschlag);
        assert_eq!(
            h.quellen.len(),
            1,
            "Vorschläge zeigen noch keine fremden Fundstellen"
        );
        // eine ablehnen, den Rest auf einmal bestätigen
        let id = p.zuordnungen_zwischen(alt, neu).unwrap()[0].id;
        p.zuordnung_status(id, ZuordnungsStatus::Abgelehnt).unwrap();
        assert_eq!(p.vorschlaege_bestaetigen(alt, neu).unwrap(), 3);
        let z = p.zuordnungen_zwischen(alt, neu).unwrap();
        assert_eq!(
            z[0].status,
            ZuordnungsStatus::Abgelehnt,
            "Abgelehntes bleibt abgelehnt"
        );
        assert!(z[1..].iter().all(|x| x.status == ZuordnungsStatus::Sicher));
        assert_eq!(
            p.haus_ansicht_in(neu, "3").unwrap().unwrap().quellen.len(),
            2
        );
    }
}
