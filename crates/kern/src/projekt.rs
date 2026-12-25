//! Projektdatei: eine SQLite-Datei pro Forschung.

use std::path::Path;

use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};

use crate::{Fehler, Result};

/// Schema-Migrationen in Reihenfolge; die Nummer ist der `user_version`-Stand danach.
const MIGRATIONEN: &[(i64, &str)] = &[
    (1, include_str!("schema/0001_grundmodell.sql")),
    (2, include_str!("schema/0002_zaehlungen.sql")),
    (3, include_str!("schema/0003_personen_verschieden.sql")),
    (4, include_str!("schema/0004_karten.sql")),
    (5, include_str!("schema/0005_regeln.sql")),
];

/// Eine geöffnete Projektdatei.
pub struct Projekt {
    pub(crate) conn: Connection,
    lesend: bool,
}

impl Projekt {
    /// Legt eine neue Projektdatei an. Bricht ab, wenn es die Datei schon gibt.
    pub fn neu(pfad: &Path) -> Result<Projekt> {
        if pfad.exists() {
            return Err(Fehler::DateiExistiert(pfad.to_path_buf()));
        }
        let conn = Connection::open_with_flags(
            pfad,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        let mut projekt = Projekt {
            conn,
            lesend: false,
        };
        projekt.vorbereiten()?;
        Ok(projekt)
    }

    /// Öffnet eine vorhandene Projektdatei und bringt ihr Schema auf den neuesten Stand.
    pub fn oeffnen(pfad: &Path) -> Result<Projekt> {
        datei_pruefen(pfad)?;
        let conn = Connection::open_with_flags(pfad, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        schemastand(&conn, pfad)?;
        let mut projekt = Projekt {
            conn,
            lesend: false,
        };
        projekt.vorbereiten()?;
        Ok(projekt)
    }

    /// Öffnet eine vorhandene Projektdatei nur zum Lesen; die Datei bleibt Byte für Byte
    /// unverändert. Hat sie ein älteres Schema, wird eine Kopie im Speicher umgestellt und
    /// daraus gelesen. Schreibversuche enden mit [`Fehler::NurLesend`].
    pub fn oeffnen_lesend(pfad: &Path) -> Result<Projekt> {
        datei_pruefen(pfad)?;
        let datei = Connection::open_with_flags(pfad, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let stand = schemastand(&datei, pfad)?;
        let conn = if stand < hoechster_stand() {
            let mut kopie = Connection::open_in_memory()?;
            Backup::new(&datei, &mut kopie)?.run_to_completion(1024, Duration::ZERO, None)?;
            kopie
        } else {
            datei
        };
        let mut projekt = Projekt { conn, lesend: true };
        projekt.vorbereiten()?;
        // Auch die umgestellte Kopie nimmt keine Änderungen an; sie gingen sonst verloren.
        projekt.conn.pragma_update(None, "query_only", true)?;
        Ok(projekt)
    }

    /// Wahr, wenn das Projekt mit [`Projekt::oeffnen_lesend`] geöffnet wurde.
    pub fn ist_lesend(&self) -> bool {
        self.lesend
    }

    /// Wahr, solange weder Quellen noch Häuser noch Personen erfasst sind.
    pub fn ist_leer(&self) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT (SELECT count(*) FROM sources) + (SELECT count(*) FROM houses) \
             + (SELECT count(*) FROM persons)",
            [],
            |r| r.get(0),
        )?;
        Ok(n == 0)
    }

    fn vorbereiten(&mut self) -> Result<()> {
        self.conn.pragma_update(None, "foreign_keys", true)?;
        let stand: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let hoechste = hoechster_stand();
        if stand > hoechste {
            return Err(Fehler::Ungueltig(format!(
                "Die Datei stammt aus einer neueren Version des Programms (Schema {stand}, \
                 dieses Programm kennt bis {hoechste}). Bitte das Programm aktualisieren."
            )));
        }
        // Fremdschlüssel aus, solange Tabellen umgebaut werden (Ablauf nach der SQLite-Doku)
        self.conn.pragma_update(None, "foreign_keys", false)?;
        for (version, sql) in MIGRATIONEN.iter().filter(|m| m.0 > stand) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            let fehler: i64 =
                tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                    r.get(0)
                })?;
            if fehler > 0 {
                return Err(Fehler::Ungueltig(format!(
                    "Umstellung auf Schema {version} ergibt {fehler} ungültige Verweise."
                )));
            }
            tx.pragma_update(None, "user_version", version)?;
            tx.commit()?;
        }
        self.conn.pragma_update(None, "foreign_keys", true)?;
        Ok(())
    }
}

fn hoechster_stand() -> i64 {
    MIGRATIONEN.last().map_or(0, |m| m.0)
}

fn datei_pruefen(pfad: &Path) -> Result<()> {
    if pfad.exists() {
        Ok(())
    } else {
        Err(Fehler::Ungueltig(format!(
            "Die Projektdatei {} gibt es nicht.",
            pfad.display()
        )))
    }
}

/// Schemastand der Datei. `neu` setzt ihn sofort; Stand 0 heißt: fremde Datei, nicht anfassen.
fn schemastand(conn: &Connection, pfad: &Path) -> Result<i64> {
    let fremd = || {
        Fehler::Ungueltig(format!(
            "{} ist keine Hausgeschichte-Projektdatei.",
            pfad.display()
        ))
    };
    let stand: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| fremd())?;
    if stand == 0 {
        return Err(fremd());
    }
    Ok(stand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn neu_legt_schema_an() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        let projekt = Projekt::neu(&pfad).unwrap();
        let version: i64 = projekt
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 5);
        for tabelle in [
            "sources",
            "houses",
            "citations",
            "persons",
            "events",
            "event_citations",
            "buildings",
        ] {
            let n: i64 = projekt
                .conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [tabelle],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "Tabelle {tabelle} fehlt");
        }
    }

    #[test]
    fn neu_auf_vorhandene_datei_bricht_ab() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        fs::write(&pfad, b"x").unwrap();
        let fehler = Projekt::neu(&pfad).err().expect("muss fehlschlagen");
        assert!(matches!(fehler, Fehler::DateiExistiert(_)));
        assert_eq!(fs::read(&pfad).unwrap(), b"x");
    }

    #[test]
    fn neues_projekt_ist_leer() {
        let dir = tempfile::tempdir().unwrap();
        let projekt = Projekt::neu(&dir.path().join("a.hausgeschichte")).unwrap();
        assert!(projekt.ist_leer().unwrap());
    }

    #[test]
    fn oeffnen_prueft_version() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("zukunft.hausgeschichte");
        {
            let conn = rusqlite::Connection::open(&pfad).unwrap();
            conn.pragma_update(None, "user_version", 7).unwrap();
        }
        let fehler = Projekt::oeffnen(&pfad).err().expect("muss fehlschlagen");
        assert!(matches!(fehler, Fehler::Ungueltig(_)));
    }

    #[test]
    fn oeffnen_lehnt_fremde_datenbank_ab() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("fremd.db");
        {
            let conn = rusqlite::Connection::open(&pfad).unwrap();
            conn.execute("CREATE TABLE notizen (x)", []).unwrap();
        }
        let fehler = Projekt::oeffnen(&pfad).err().expect("muss fehlschlagen");
        assert!(matches!(fehler, Fehler::Ungueltig(_)));
        let conn = rusqlite::Connection::open(&pfad).unwrap();
        let tabellen: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tabellen, 1, "fremde Datei darf nicht verändert werden");
    }

    /// Projektdatei auf einem älteren Schemastand mit einer Quelle, einem Haus und einer Fundstelle.
    fn alte_datei(pfad: &Path, stand: i64) {
        let conn = Connection::open(pfad).unwrap();
        for (version, sql) in MIGRATIONEN.iter().filter(|m| m.0 <= stand) {
            conn.execute_batch(sql).unwrap();
            conn.pragma_update(None, "user_version", version).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sources (id, titel) VALUES (1, 'Brandkataster');
             INSERT INTO houses (id, hausnummer, sortierung) VALUES (1, '12', 12);
             INSERT INTO citations (source_id, haus_id, angabe) VALUES (1, 1, 'Hans Müller');",
        )
        .unwrap();
    }

    fn stand_der_datei(pfad: &Path) -> (Vec<u8>, std::time::SystemTime) {
        (
            fs::read(pfad).unwrap(),
            fs::metadata(pfad).unwrap().modified().unwrap(),
        )
    }

    #[test]
    fn lesend_laesst_alte_datei_unveraendert() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("alt.hausgeschichte");
        alte_datei(&pfad, 3);
        let vorher = stand_der_datei(&pfad);
        {
            let projekt = Projekt::oeffnen_lesend(&pfad).unwrap();
            assert!(projekt.ist_lesend());
            let export = projekt.exportieren("2026-01-01T00:00:00Z").unwrap();
            assert_eq!(export.quellen.len(), 1);
            assert_eq!(export.haeuser.len(), 1);
            // die Kopie hat das aktuelle Schema (Zuordnungsregeln kommen erst mit Schema 5)
            assert!(!projekt.zuordnungsregeln().unwrap().0.is_empty());
        }
        assert!(
            stand_der_datei(&pfad) == vorher,
            "Datei darf sich nicht ändern"
        );
        let stand: i64 = Connection::open(&pfad)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stand, 3);
        let dateien = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(dateien, 1, "keine Begleitdateien (Journal, WAL)");
    }

    #[test]
    fn lesend_verweigert_schreiben() {
        let dir = tempfile::tempdir().unwrap();
        for (name, stand) in [("alt.hausgeschichte", 3), ("aktuell.hausgeschichte", 5)] {
            let pfad = dir.path().join(name);
            alte_datei(&pfad, stand);
            let vorher = stand_der_datei(&pfad);
            let mut projekt = Projekt::oeffnen_lesend(&pfad).unwrap();
            let fehler = projekt
                .zaehlung_anlegen("Neu", None, None)
                .expect_err("Schreiben muss fehlschlagen");
            assert!(matches!(fehler, Fehler::NurLesend), "{name}: {fehler:?}");
            assert!(fehler.to_string().contains("nur zum Lesen"), "{fehler}");
            drop(projekt);
            assert!(stand_der_datei(&pfad) == vorher, "{name}");
        }
    }

    #[test]
    fn lesend_lehnt_neueres_schema_ab() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("zukunft.hausgeschichte");
        {
            let conn = Connection::open(&pfad).unwrap();
            conn.pragma_update(None, "user_version", 7).unwrap();
        }
        let vorher = stand_der_datei(&pfad);
        let fehler = Projekt::oeffnen_lesend(&pfad)
            .err()
            .expect("muss fehlschlagen");
        assert!(
            fehler
                .to_string()
                .contains("Die Datei stammt aus einer neueren Version"),
            "{fehler}"
        );
        assert!(stand_der_datei(&pfad) == vorher,);
    }

    #[test]
    fn lesend_lehnt_fremde_und_fehlende_dateien_ab() {
        let dir = tempfile::tempdir().unwrap();
        let fremd = dir.path().join("fremd.db");
        Connection::open(&fremd)
            .unwrap()
            .execute("CREATE TABLE notizen (x)", [])
            .unwrap();
        assert!(matches!(
            Projekt::oeffnen_lesend(&fremd).err(),
            Some(Fehler::Ungueltig(_))
        ));
        let fehlt = dir.path().join("fehlt.hausgeschichte");
        assert!(Projekt::oeffnen_lesend(&fehlt).is_err());
        assert!(!fehlt.exists());
    }

    #[test]
    fn oeffnen_liest_vorhandenes_projekt() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        drop(Projekt::neu(&pfad).unwrap());
        assert!(Projekt::oeffnen(&pfad).unwrap().ist_leer().unwrap());
    }
}
