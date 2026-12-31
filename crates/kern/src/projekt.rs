//! Projektdatei: eine SQLite-Datei pro Forschung.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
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
    (6, include_str!("schema/0006_kennungen.sql")),
    (7, include_str!("schema/0007_durchgaenge.sql")),
    (8, include_str!("schema/0008_lesepult.sql")),
    (9, include_str!("schema/0009_eigene_arten.sql")),
    (10, include_str!("schema/0010_umzug.sql")),
    (11, include_str!("schema/0011_ki_aenderungen.sql")),
    (12, include_str!("schema/0012_karte_zeichnen.sql")),
];

/// Ab diesem Schemastand stehen dauerhafte Kennungen in der Datei.
const STAND_KENNUNGEN: i64 = 6;

/// Eine geöffnete Projektdatei.
pub struct Projekt {
    pub(crate) conn: Connection,
    lesend: bool,
    /// `data_version` beim letzten Blick (siehe [`Projekt::fremde_aenderung`]).
    pub(crate) gesehen: i64,
    /// Kopie des Stands vor der Umstellung, wenn dieses Öffnen das Schema angehoben hat.
    sicherung: Option<PathBuf>,
    /// Nur im Speicher umgestellt: Die Kennungen gelten nur bis zum Schließen.
    pub(crate) kennungen_fluechtig: bool,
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
            gesehen: 0,
            sicherung: None,
            kennungen_fluechtig: false,
        };
        projekt.vorbereiten()?;
        Ok(projekt)
    }

    /// Öffnet eine vorhandene Projektdatei und bringt ihr Schema auf den neuesten Stand. Vor
    /// einer Umstellung entsteht daneben eine Kopie ([`Projekt::sicherung`]); gelingt sie
    /// nicht, bleibt die Datei, wie sie ist.
    pub fn oeffnen(pfad: &Path) -> Result<Projekt> {
        datei_pruefen(pfad)?;
        let conn = Connection::open_with_flags(pfad, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let stand = schemastand(&conn, pfad)?;
        let sicherung = if stand < hoechster_stand() {
            // sonst bliebe bei jedem vergeblichen Versuch eine Kopie liegen
            if conn.is_readonly("main")? {
                return Err(Fehler::NurLesend);
            }
            let name = format!("vor-schema-{}", hoechster_stand());
            Some(sicherung_anlegen(&conn, pfad, &name)?)
        } else {
            None
        };
        let mut projekt = Projekt {
            conn,
            lesend: false,
            gesehen: 0,
            sicherung,
            kennungen_fluechtig: false,
        };
        if let Err(e) = projekt.vorbereiten() {
            // Nichts umgestellt: Die eben angelegte Kopie ist überflüssig
            if let Some(kopie) = &projekt.sicherung
                && schemastand(&projekt.conn, pfad).is_ok_and(|s| s == stand)
            {
                let _ = fs::remove_file(kopie);
            }
            return Err(e);
        }
        Ok(projekt)
    }

    /// Wie [`Projekt::oeffnen`], stellt aber nie um: Eine Datei mit älterem Schema wird abgelehnt.
    pub fn oeffnen_ohne_umstellung(pfad: &Path) -> Result<Projekt> {
        datei_pruefen(pfad)?;
        let conn = Connection::open_with_flags(pfad, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if schemastand(&conn, pfad)? < hoechster_stand() {
            return Err(Fehler::Ungueltig(
                tr!("Diese Projektdatei muss erst umgestellt werden. Bitte sie einmal in \
                 Hausgeschichte öffnen.", "This project file has to be converted first. Please open it once in Hausgeschichte.")
                    .into(),
            ));
        }
        Projekt::oeffnen(pfad)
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
        let mut projekt = Projekt {
            conn,
            lesend: true,
            gesehen: 0,
            sicherung: None,
            kennungen_fluechtig: stand < STAND_KENNUNGEN,
        };
        projekt.vorbereiten()?;
        // Auch die umgestellte Kopie nimmt keine Änderungen an; sie gingen sonst verloren.
        projekt.conn.pragma_update(None, "query_only", true)?;
        Ok(projekt)
    }

    /// Wahr, wenn das Projekt mit [`Projekt::oeffnen_lesend`] geöffnet wurde.
    pub fn ist_lesend(&self) -> bool {
        self.lesend
    }

    /// Kopie des vorherigen Stands, wenn dieses Öffnen die Datei umgestellt hat.
    pub fn sicherung(&self) -> Option<&Path> {
        self.sicherung.as_deref()
    }

    /// Hinweis für die Nutzer, wenn dieses Öffnen die Datei umgestellt hat.
    pub fn umstellung_meldung(&self) -> Option<String> {
        let name = self.sicherung()?.file_name()?.to_string_lossy();
        Some(trf!(
            "Projektdatei umgestellt. Der vorherige Stand liegt daneben als {name}.",
            "Project file converted. The previous state is next to it as {name}."
        ))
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
            return Err(Fehler::Ungueltig(trf!(
                "Die Datei stammt aus einer neueren Version des Programms (Schema {stand}, \
                 dieses Programm kennt bis {hoechste}). Bitte das Programm aktualisieren.",
                "The file comes from a newer version of the program (schema {stand}, this program knows up to {hoechste}). Please update the program."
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
                return Err(Fehler::Ungueltig(trf!(
                    "Umstellung auf Schema {version} ergibt {fehler} ungültige Verweise.",
                    "Converting to schema {version} results in {fehler} invalid references."
                )));
            }
            tx.pragma_update(None, "user_version", version)?;
            tx.commit()?;
        }
        self.conn.pragma_update(None, "foreign_keys", true)?;
        self.gesehen = self.fassung()?;
        Ok(())
    }
}

fn hoechster_stand() -> i64 {
    MIGRATIONEN.last().map_or(0, |m| m.0)
}

/// Legt neben die Datei eine Kopie ihres jetzigen Stands, etwa
/// „Zellingen.vor-schema-12.hausgeschichte“ (`name` ist „vor-schema-8“). Vorhandene Dateien
/// bleiben; dann wird gezählt.
pub(crate) fn sicherung_anlegen(conn: &Connection, pfad: &Path, name: &str) -> Result<PathBuf> {
    let stamm = pfad.file_stem().unwrap_or_default().to_string_lossy();
    let endung = pfad
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let fehler = |grund: String| {
        Fehler::Ungueltig(trf!(
            "Vor dieser Änderung braucht es eine Sicherungskopie neben der Projektdatei, aber sie \
             ließ sich nicht anlegen ({grund}). Die Datei ist unverändert.",
            "Before this change a backup copy next to the project file is needed, but it could not be created ({grund}). The file is unchanged."
        ))
    };
    let mut nr = 1;
    let ziel = loop {
        let zaehler = if nr > 1 {
            format!("-{nr}")
        } else {
            String::new()
        };
        let ziel = pfad.with_file_name(format!("{stamm}.{name}{zaehler}{endung}"));
        // legt an oder schlägt fehl, überschreibt aber nie
        match OpenOptions::new().write(true).create_new(true).open(&ziel) {
            Ok(_) => break ziel,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => nr += 1,
            Err(e) => return Err(fehler(e.to_string())),
        }
    };
    let kopieren = || -> rusqlite::Result<()> {
        let mut kopie = Connection::open_with_flags(&ziel, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        Backup::new(conn, &mut kopie)?.run_to_completion(1024, Duration::ZERO, None)
    };
    if let Err(e) = kopieren() {
        let _ = fs::remove_file(&ziel);
        return Err(fehler(e.to_string()));
    }
    Ok(ziel)
}

fn datei_pruefen(pfad: &Path) -> Result<()> {
    if pfad.exists() {
        Ok(())
    } else {
        Err(Fehler::Ungueltig(trf!(
            "Die Projektdatei {} gibt es nicht.",
            "The project file {} does not exist.",
            pfad.display()
        )))
    }
}

/// Schemastand der Datei. `neu` setzt ihn sofort; Stand 0 heißt: fremde Datei, nicht anfassen.
fn schemastand(conn: &Connection, pfad: &Path) -> Result<i64> {
    let fremd = || {
        Fehler::Ungueltig(trf!(
            "{} ist keine Hausgeschichte-Projektdatei.",
            "{} is not a Hausgeschichte project file.",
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

    #[test]
    fn neu_legt_schema_an() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        let projekt = Projekt::neu(&pfad).unwrap();
        let version: i64 = projekt
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 12);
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
    fn datei_sagt_ab_welchem_stand_sie_lesbar_ist() {
        let dir = tempfile::tempdir().unwrap();
        let lesbar_ab = |p: &Projekt| -> i64 {
            p.conn
                .query_row("SELECT lesbar_ab FROM projekt_angaben", [], |r| r.get(0))
                .unwrap()
        };
        let neu = Projekt::neu(&dir.path().join("neu.hausgeschichte")).unwrap();
        assert_eq!(lesbar_ab(&neu), 5);
        let pfad = dir.path().join("alt.hausgeschichte");
        alte_datei(&pfad, 5);
        assert_eq!(lesbar_ab(&Projekt::oeffnen(&pfad).unwrap()), 5);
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
            conn.pragma_update(None, "user_version", 99).unwrap();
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
        for (name, stand) in [
            ("alt.hausgeschichte", 3),
            ("aktuell.hausgeschichte", hoechster_stand()),
        ] {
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
            conn.pragma_update(None, "user_version", 99).unwrap();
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

    /// Alle Tabellen mit den Spalten, die es in der Datei gibt, Zeile für Zeile.
    fn inhalt(conn: &Connection, spalten_von: &Connection) -> Vec<String> {
        let tabellen: Vec<String> = spalten_von
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let mut aus = Vec::new();
        for t in tabellen {
            let spalten: Vec<String> = spalten_von
                .prepare("SELECT 'quote(' || name || ')' FROM pragma_table_info(?1)")
                .unwrap()
                .query_map([&t], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            let sql = format!("SELECT {} FROM {t}", spalten.join(" || '|' || "));
            let mut stmt = conn.prepare(&sql).unwrap();
            let mut zeilen = stmt.query([]).unwrap();
            while let Some(z) = zeilen.next().unwrap() {
                aus.push(format!("{t}: {}", z.get::<_, String>(0).unwrap()));
            }
        }
        aus
    }

    fn mit_personen(pfad: &Path, stand: i64) {
        alte_datei(pfad, stand);
        Connection::open(pfad)
            .unwrap()
            .execute_batch(
                "INSERT INTO persons (id, vorname, nachname) VALUES (1, 'Hans', 'Müller'),
                     (2, 'Hans', 'Müller'), (7, '', 'Gemeinde');
                 INSERT INTO events (person_id, haus_id, typ) VALUES (1, 1, 'Besitzer');",
            )
            .unwrap();
    }

    #[test]
    fn umstellung_gibt_kennungen_und_laesst_eine_sicherung() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("Zellingen.hausgeschichte");
        mit_personen(&pfad, 5);
        let vorher = inhalt(
            &Connection::open(&pfad).unwrap(),
            &Connection::open(&pfad).unwrap(),
        );
        assert!(vorher.len() > 5, "{vorher:?}");
        let lesend = Projekt::oeffnen_lesend(&pfad).unwrap();
        let export = |p: &Projekt| crate::als_json(&p.exportieren("x").unwrap());
        let export_vorher = export(&lesend);
        drop(lesend);

        let p = Projekt::oeffnen(&pfad).unwrap();
        let kopie = dir.path().join("Zellingen.vor-schema-12.hausgeschichte");
        assert_eq!(p.sicherung(), Some(kopie.as_path()));
        assert_eq!(
            p.umstellung_meldung().unwrap(),
            "Projektdatei umgestellt. Der vorherige Stand liegt daneben als \
             Zellingen.vor-schema-12.hausgeschichte."
        );
        let alt = Connection::open(&kopie).unwrap();
        assert_eq!(schemastand(&alt, &kopie).unwrap(), 5);
        assert_eq!(inhalt(&alt, &alt), vorher, "Sicherung vollständig");
        assert_eq!(inhalt(&p.conn, &alt), vorher, "sonst nichts verändert");
        assert_eq!(export(&p), export_vorher);
        let k: Vec<String> = [1, 2, 7]
            .iter()
            .map(|id| p.kennung_der_person(*id).unwrap().unwrap())
            .collect();
        assert!(k.iter().all(|k| k.len() == 32), "{k:?}");
        assert!(k[0] != k[1] && k[1] != k[2] && k[0] != k[2]);
        let projekt = p.projekt_kennung().unwrap();
        drop(p);

        // Zweites Öffnen: nichts mehr umzustellen, Kennungen bleiben, auch lesend
        let p = Projekt::oeffnen(&pfad).unwrap();
        assert_eq!(p.sicherung(), None);
        assert_eq!(p.umstellung_meldung(), None);
        drop(p);
        let p = Projekt::oeffnen_lesend(&pfad).unwrap();
        assert_eq!(p.kennung_der_person(2).unwrap().unwrap(), k[1]);
        assert_eq!(p.projekt_kennung().unwrap(), projekt);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn umstellung_ueber_mehrere_schritte() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        mit_personen(&pfad, 3);
        let p = Projekt::oeffnen(&pfad).unwrap();
        assert!(p.kennung_der_person(1).unwrap().is_some());
        let kopie = p.sicherung().unwrap().to_path_buf();
        let alt = Connection::open(&kopie).unwrap();
        assert_eq!(schemastand(&alt, &kopie).unwrap(), 3);
    }

    #[test]
    fn vorhandene_sicherung_bleibt() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        mit_personen(&pfad, 5);
        let erste = dir.path().join("a.vor-schema-12.hausgeschichte");
        fs::write(&erste, b"wichtig").unwrap();
        let p = Projekt::oeffnen(&pfad).unwrap();
        assert_eq!(
            p.sicherung(),
            Some(
                dir.path()
                    .join("a.vor-schema-12-2.hausgeschichte")
                    .as_path()
            )
        );
        assert_eq!(fs::read(&erste).unwrap(), b"wichtig");
    }

    /// Der Name der Sicherung wird für das Dateisystem zu lang (höchstens 255 Bytes).
    #[cfg(unix)]
    #[test]
    fn ohne_sicherung_keine_umstellung() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir
            .path()
            .join(format!("{}.hausgeschichte", "a".repeat(229)));
        mit_personen(&pfad, 5);
        let vorher = stand_der_datei(&pfad);
        let fehler = Projekt::oeffnen(&pfad).err().expect("muss fehlschlagen");
        assert!(fehler.to_string().contains("Sicherungskopie"), "{fehler}");
        assert!(stand_der_datei(&pfad) == vorher);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn gescheiterte_umstellung_laesst_keine_kopie_liegen() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        mit_personen(&pfad, 5);
        Connection::open(&pfad)
            .unwrap()
            .execute_batch("CREATE TABLE personen_verlauf (x)")
            .unwrap();
        assert!(Projekt::oeffnen(&pfad).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let conn = Connection::open(&pfad).unwrap();
        assert_eq!(schemastand(&conn, &pfad).unwrap(), 5);
    }

    #[test]
    fn schreibgeschuetzte_alte_datei() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        mit_personen(&pfad, 5);
        let mut rechte = fs::metadata(&pfad).unwrap().permissions();
        rechte.set_readonly(true);
        fs::set_permissions(&pfad, rechte).unwrap();
        // Als root (Container) gilt der Schreibschutz nicht, dann gibt es nichts zu prüfen
        if OpenOptions::new().append(true).open(&pfad).is_ok() {
            return;
        }
        assert!(matches!(
            Projekt::oeffnen(&pfad).err(),
            Some(Fehler::NurLesend)
        ));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn umgestellte_lesekopie_gibt_keine_kennung_heraus() {
        let dir = tempfile::tempdir().unwrap();
        let pfad = dir.path().join("a.hausgeschichte");
        mit_personen(&pfad, 5);
        let p = Projekt::oeffnen_lesend(&pfad).unwrap();
        for fehler in [
            p.projekt_kennung().err(),
            p.kennung_der_person(1).err(),
            p.person_zu_kennung("x").err(),
        ] {
            let fehler = fehler.expect("muss fehlschlagen").to_string();
            assert!(fehler.contains("keine dauerhaften Kennungen"), "{fehler}");
        }
    }
}
