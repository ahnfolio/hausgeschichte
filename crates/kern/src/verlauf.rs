//! Stände der Projektdatei für Rückgängig und Wiederholen.
//!
//! Ein Stand ist eine vollständige Kopie der Datenbank im Speicher (SQLite-Backup).
//! Das ist bei Projektgrößen um 1 MB billig und deckt jede Art von Änderung ab. Mit einem
//! gescannten Plan wird ein Stand größer; [`Stand::groesse`] hilft, den Verlauf zu begrenzen.

use std::time::Duration;

use rusqlite::Connection;
use rusqlite::backup::Backup;

use crate::{Projekt, Result};

/// Gesicherter Stand einer Projektdatei.
pub struct Stand {
    conn: Connection,
}

impl std::fmt::Debug for Stand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stand")
    }
}

impl Stand {
    /// Größe im Speicher in Bytes; ein eingebetteter Scan zählt in jedem Stand mit.
    pub fn groesse(&self) -> usize {
        let wert = |name| {
            self.conn
                .pragma_query_value(None, name, |r| r.get::<_, i64>(0))
                .unwrap_or(0) as usize
        };
        wert("page_count") * wert("page_size")
    }
}

fn kopieren(von: &Connection, nach: &mut Connection) -> Result<()> {
    Backup::new(von, nach)?.run_to_completion(1 << 20, Duration::ZERO, None)?;
    Ok(())
}

impl Projekt {
    /// Sichert den aktuellen Stand in den Speicher.
    pub fn stand_sichern(&self) -> Result<Stand> {
        let mut conn = Connection::open_in_memory()?;
        kopieren(&self.conn, &mut conn)?;
        Ok(Stand { conn })
    }

    /// Schreibt einen gesicherten Stand zurück in die Projektdatei.
    pub fn stand_herstellen(&mut self, stand: &Stand) -> Result<()> {
        kopieren(&stand.conn, &mut self.conn)?;
        self.conn.pragma_update(None, "foreign_keys", true)?;
        Ok(())
    }

    /// Zähler, den SQLite nur bei Änderungen über andere Verbindungen erhöht.
    pub(crate) fn fassung(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "data_version", |r| r.get(0))?)
    }

    /// Hat seit dem letzten Aufruf (oder dem Öffnen) ein anderes Programm die Datei geändert?
    /// Eigene Änderungen und zurückgeholte Stände zählen nicht. Stände von vorher enthalten
    /// die fremde Änderung nicht: Sie wiederherzustellen würde sie löschen.
    pub fn fremde_aenderung(&mut self) -> Result<bool> {
        let jetzt = self.fassung()?;
        Ok(std::mem::replace(&mut self.gesehen, jetzt) != jetzt)
    }
}

#[cfg(test)]
mod tests {
    use crate::Projekt;
    use crate::ansicht::tests::beispiel;

    #[test]
    fn nur_fremde_aenderungen_melden_sich() {
        let mut b = beispiel();
        let pfad = b._dir.path().join("a.hausgeschichte");
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        let vorher = b.projekt.stand_sichern().unwrap();
        b.projekt.als_geprueft(id).unwrap();
        assert!(!b.projekt.fremde_aenderung().unwrap(), "eigene Änderung");
        b.projekt.stand_herstellen(&vorher).unwrap();
        assert!(!b.projekt.fremde_aenderung().unwrap(), "Rückgängig");

        let mut zweite = Projekt::oeffnen(&pfad).unwrap();
        assert!(!b.projekt.fremde_aenderung().unwrap(), "nur geöffnet");
        zweite.als_geprueft(id).unwrap();
        assert!(b.projekt.fremde_aenderung().unwrap());
        assert!(!b.projekt.fremde_aenderung().unwrap(), "nur einmal");
        assert!(b.projekt.pruef_ids(None).unwrap().is_empty());
    }

    #[test]
    fn stand_herstellen_macht_aenderung_rueckgaengig_auch_in_der_datei() {
        let mut b = beispiel();
        let pfad = b._dir.path().join("a.hausgeschichte");
        let vorher = b.projekt.stand_sichern().unwrap();
        let id = b.projekt.pruef_ids(None).unwrap()[0];
        b.projekt.als_geprueft(id).unwrap();
        assert!(b.projekt.pruef_ids(None).unwrap().is_empty());
        let nachher = b.projekt.stand_sichern().unwrap();

        let datei = std::fs::metadata(&pfad).unwrap().len() as usize;
        assert_eq!(vorher.groesse(), datei, "so groß wie die Datei");

        b.projekt.stand_herstellen(&vorher).unwrap();
        assert_eq!(b.projekt.pruef_ids(None).unwrap(), [id]);
        let zweite = Projekt::oeffnen(&pfad).unwrap();
        assert_eq!(zweite.pruef_ids(None).unwrap(), [id], "steht in der Datei");

        b.projekt.stand_herstellen(&nachher).unwrap();
        assert!(b.projekt.pruef_ids(None).unwrap().is_empty(), "wiederholen");
    }
}
