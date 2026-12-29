//! Lesepult-Projekte dieser Datei: Vorschau, Lage einer neuen Übergabe, Sicherung, Entfernen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use super::abgleich::{
    FELDER_EINTRAG, FELDER_NENNUNG, Zuordnung, bekannte, eintrag_hier, nennung_hier,
};
use super::ausleihe::ist_ausleihe;
use super::datei::Uebergabe;
use super::fragen::{eintrag_loeschen, eltern_loesen};
use super::zeilen::{self, FELDER_ZEILE};
use crate::durchgang::{aenderungszaehler, lesbar_ab_setzen};
use crate::erfassen::aufraeumen;
use crate::projekt::sicherung_anlegen;
use crate::{Fehler, Projekt, Result};

/// So viele Sicherungen vor Übernahmen bleiben neben der Projektdatei.
const SICHERUNGEN: usize = 5;

/// Ein Lesepult-Projekt, aus dem hier schon eingelesen wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LesepultProjekt {
    pub herkunft: String,
    pub titel: String,
    /// Ortszeit, „2026-12-26T14:12“.
    pub eingelesen: String,
    pub automatisch: bool,
    /// Prüfsumme der zuletzt übernommenen Datei.
    pub pruefsumme: String,
    pub fundstellen: usize,
    pub fragen: usize,
}

/// Was mit einer Übergabedatei zu tun ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lage {
    /// Noch nie eingelesen: Vorschau zeigen. `ziel_passt`: Die Datei nennt diese Projektdatei.
    Neu {
        ziel_passt: bool,
    },
    /// Die Datei ist für eine andere Projektdatei bestimmt.
    AnderesZiel,
    Unveraendert,
    /// Ältere Datei, oder dieselbe Nummer mit anderem Inhalt (ein anderer Rechner): fragen.
    NichtNeuer,
    /// Übernehmen; `automatisch`: ohne Nachfrage.
    Uebernehmen {
        automatisch: bool,
    },
    /// Eine Quelle von hier, die ins Lesepult umgezogen ist, kommt zurück.
    Rueckgabe,
    /// Umgezogen, aber nicht aus dieser Projektdatei (oder der Umzug ist rückgängig gemacht).
    /// Nie einlesen: Alles stünde doppelt da.
    FremdeAusleihe,
}

/// Was in einer Datei steht, vor dem ersten Einlesen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vorschau {
    pub titel: String,
    pub eintraege: usize,
    pub nennungen: usize,
    pub haus_vermutet: usize,
    /// Einträge, in denen im Lesepult noch etwas zu prüfen ist.
    pub offen: usize,
    pub baende: Vec<BandVorschau>,
    pub zaehlungen: Vec<ZaehlungVorschau>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandVorschau {
    pub band: String,
    pub von: Option<i32>,
    pub bis: Option<i32>,
    pub eintraege: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZaehlungVorschau {
    pub name: String,
    /// Gleichnamige Zählung hier.
    pub vorschlag: Option<i64>,
}

impl Vorschau {
    /// Vorauswahl: gleichnamige Zählungen, jeder Band eine neue Quelle.
    pub fn zuordnung(&self) -> Zuordnung {
        Zuordnung {
            zaehlungen: self
                .zaehlungen
                .iter()
                .map(|z| (z.name.clone(), z.vorschlag))
                .collect(),
            baende: self.baende.iter().map(|b| (b.band.clone(), None)).collect(),
            automatisch: true,
        }
    }
}

/// Was das Entfernen eines Lesepult-Projekts bewirkt (oder bewirken würde).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entfernt {
    pub fundstellen: usize,
    /// Fundstellen, an denen hier von Hand etwas geändert wurde („Band V: SAM_9001, Z. 4“).
    pub geaendert: Vec<String>,
}

impl Projekt {
    pub fn lesepult_projekte(&self) -> Result<Vec<LesepultProjekt>> {
        Ok(self
            .conn
            .prepare(
                "SELECT herkunft, titel, eingelesen, automatisch, \
                 (SELECT count(citation_id) FROM lesepult_eintraege e WHERE e.herkunft = p.herkunft), \
                 (SELECT count(*) FROM lesepult_fragen f WHERE f.herkunft = p.herkunft \
                  AND f.status = 'offen'), pruefsumme FROM lesepult_projekte p ORDER BY titel, herkunft",
            )?
            .query_map([], |r| {
                Ok(LesepultProjekt {
                    herkunft: r.get(0)?,
                    titel: r.get(1)?,
                    eingelesen: r.get(2)?,
                    automatisch: r.get(3)?,
                    fundstellen: r.get::<_, i64>(4)? as usize,
                    fragen: r.get::<_, i64>(5)? as usize,
                    pruefsumme: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Was mit dieser Datei zu tun ist.
    pub fn lesepult_lage(&self, u: &Uebergabe) -> Result<Lage> {
        let i = &u.inhalt;
        let eigene = self.projekt_kennung()?;
        if i.ziel.as_ref().is_some_and(|z| *z != eigene) {
            return Ok(Lage::AnderesZiel);
        }
        if ist_ausleihe(&i.herkunft) {
            return self.ausleihe_lage(u);
        }
        let da: Option<(i64, String, bool)> = self
            .conn
            .query_row(
                "SELECT nummer, pruefsumme, automatisch FROM lesepult_projekte WHERE herkunft = ?1",
                [&i.herkunft],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let ziel_passt = i.ziel.is_some();
        Ok(match da {
            None => Lage::Neu { ziel_passt },
            Some((_, summe, _)) if summe == u.pruefsumme => Lage::Unveraendert,
            // eine beantwortete Frage verlangt, dieselbe Datei noch einmal zu übernehmen
            Some((nummer, summe, _))
                if u.nummer < nummer || (u.nummer == nummer && !summe.is_empty()) =>
            {
                Lage::NichtNeuer
            }
            Some((_, _, automatisch)) => Lage::Uebernehmen {
                automatisch: automatisch && ziel_passt && i.umfang.is_none(),
            },
        })
    }

    pub fn lesepult_vorschau(&self, u: &Uebergabe) -> Result<Vorschau> {
        let i = &u.inhalt;
        let genannt: BTreeSet<&str> = i
            .eintraege
            .iter()
            .filter_map(|e| e.haus.as_ref()?.zaehlung.as_deref())
            .collect();
        let hier = self.zaehlungen()?;
        Ok(Vorschau {
            titel: i.titel.clone(),
            eintraege: i.eintraege.len(),
            nennungen: i.eintraege.iter().map(|e| e.personen.len()).sum(),
            haus_vermutet: i
                .eintraege
                .iter()
                .filter(|e| e.haus.as_ref().is_some_and(|h| h.vermutet))
                .count(),
            offen: i
                .eintraege
                .iter()
                .filter(|e| {
                    !e.pruefen.is_empty()
                        || e.personen
                            .iter()
                            .any(|n| n.pruefen.iter().any(|p| p.feld != "person"))
                        || e.listen.iter().any(|z| !z.pruefen.is_empty())
                })
                .count(),
            baende: i
                .baende
                .iter()
                .map(|b| BandVorschau {
                    band: b.band.clone(),
                    von: b.von,
                    bis: b.bis,
                    eintraege: i.eintraege.iter().filter(|e| e.band == b.band).count(),
                })
                .collect(),
            zaehlungen: genannt
                .into_iter()
                .map(|name| ZaehlungVorschau {
                    name: name.into(),
                    vorschlag: hier.iter().find(|z| z.name == name).map(|z| z.id),
                })
                .collect(),
        })
    }

    /// Schaltet die automatische Übernahme für ein Lesepult-Projekt an oder ab.
    pub fn lesepult_automatisch(&mut self, herkunft: &str, an: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE lesepult_projekte SET automatisch = ?1 WHERE herkunft = ?2",
            params![an, herkunft],
        )?;
        Ok(())
    }

    /// Merkt sich eine nicht neuere Datei, ohne sie zu übernehmen: Zu ihr wird nicht mehr gefragt.
    pub fn lesepult_uebergehen(&mut self, u: &Uebergabe) -> Result<()> {
        self.conn.execute(
            "UPDATE lesepult_projekte SET pruefsumme = ?1 WHERE herkunft = ?2",
            params![u.pruefsumme, u.inhalt.herkunft],
        )?;
        Ok(())
    }

    /// Kopie der Projektdatei vor einer Übernahme, höchstens eine am Tag; vor dem ersten Einlesen
    /// eines Lesepult-Projekts immer. Gelingt sie nicht, darf nichts übernommen werden.
    pub fn lesepult_sichern(&mut self, herkunft: &str) -> Result<Option<PathBuf>> {
        let pfad = self.conn.path().map(|p| Path::new(p).to_path_buf());
        let pfad = pfad.ok_or(Fehler::NurLesend)?;
        let schon: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM lesepult_projekte WHERE herkunft = ?1) \
             AND EXISTS (SELECT 1 FROM lesepult_sicherungen WHERE tag = date('now', 'localtime'))",
            [herkunft],
            |r| r.get(0),
        )?;
        if schon {
            return Ok(None);
        }
        // eigene Verbindung wie bei den Durchgängen einer KI
        let stand = Connection::open_with_flags(&pfad, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let kopie = sicherung_anlegen(&stand, &pfad, "vor-lesepult-1")?;
        drop(stand);
        let name = kopie.file_name().unwrap_or_default().to_string_lossy();
        self.conn.execute(
            "INSERT OR REPLACE INTO lesepult_sicherungen (name, tag, stand) \
             VALUES (?1, date('now', 'localtime'), ?2)",
            params![name, aenderungszaehler(&kopie)],
        )?;
        self.alte_lesepult_sicherungen_loeschen(&pfad, &kopie)?;
        Ok(Some(kopie))
    }

    /// Behält `neu` und die neuesten anderen; gelöscht wird nur, worin seither niemand
    /// gearbeitet hat.
    fn alte_lesepult_sicherungen_loeschen(&mut self, pfad: &Path, neu: &Path) -> Result<()> {
        let eigene = format!(
            "{}.vor-lesepult-",
            pfad.file_stem().unwrap_or_default().to_string_lossy()
        );
        let alle: Vec<(String, Option<i64>)> = self
            .conn
            .prepare("SELECT name, stand FROM lesepult_sicherungen")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut kopien: Vec<(std::time::SystemTime, PathBuf, String)> = alle
            .into_iter()
            // der Name kommt aus der Datei: nie aus dem Ordner hinaus
            .filter(|(name, _)| name.starts_with(&eigene) && !name.contains(['/', '\\']))
            .map(|(name, stand)| (pfad.with_file_name(&name), stand, name))
            .filter(|(k, stand, _)| k != neu && stand.is_some() && aenderungszaehler(k) == *stand)
            .filter_map(|(k, _, name)| Some((k.metadata().ok()?.modified().ok()?, k, name)))
            .collect();
        kopien.sort_by_key(|(zeit, ..)| std::cmp::Reverse(*zeit));
        for (_, k, name) in kopien.into_iter().skip(SICHERUNGEN - 1) {
            if std::fs::remove_file(k).is_ok() {
                self.conn
                    .execute("DELETE FROM lesepult_sicherungen WHERE name = ?1", [name])?;
            }
        }
        Ok(())
    }

    /// Was beim Entfernen verloren ginge.
    pub fn lesepult_entfernen_vorschau(&self, herkunft: &str) -> Result<Entfernt> {
        let mut aus = Entfernt::default();
        let namen: BTreeMap<i64, String> = self
            .quellen_info()?
            .into_iter()
            .map(|q| (q.id, q.titel))
            .collect();
        for e in bekannte(&self.conn, herkunft)? {
            let Some(f) = e.fundstelle else { continue };
            aus.fundstellen += 1;
            let hier = eintrag_hier(&self.conn, f)?;
            let mut anders = FELDER_EINTRAG
                .iter()
                .any(|x| hier.get(*x) != e.stand.get(*x));
            for n in &e.nennungen {
                anders |= match n.ereignis {
                    None => true,
                    Some(id) => {
                        let h = nennung_hier(&self.conn, id, &n.stand)?;
                        FELDER_NENNUNG.iter().any(|x| h.get(*x) != n.stand.get(*x))
                    }
                };
            }
            for z in &e.zeilen {
                anders |= match z.gebaeude {
                    None => true,
                    Some(id) => {
                        let h = zeilen::hier(&self.conn, id, &z.stand)?;
                        FELDER_ZEILE.iter().any(|x| h.get(*x) != z.stand.get(*x))
                    }
                };
            }
            // von Hand ergänzte Nennungen, Gebäude oder Wortlaut
            anders |= self.conn.query_row(
                "SELECT (SELECT count(*) FROM event_citations WHERE citation_id = ?1) > \
                 (SELECT count(event_id) FROM lesepult_nennungen WHERE eintrag = ?2) \
                 OR EXISTS (SELECT 1 FROM buildings WHERE citation_id = ?1 \
                  AND id NOT IN (SELECT building_id FROM lesepult_zeilen \
                                 WHERE building_id IS NOT NULL)) \
                 OR EXISTS (SELECT 1 FROM citations WHERE id = ?1 AND originaltext IS NOT NULL)",
                params![f, e.kennung],
                |r| r.get::<_, bool>(0),
            )?;
            if anders {
                let quelle = hier
                    .get("quelle")
                    .and_then(|q| namen.get(&q.parse().ok()?))
                    .cloned()
                    .unwrap_or_default();
                let angabe = hier.get("angabe").cloned().unwrap_or_default();
                aus.geaendert.push(format!("{quelle}: {angabe}"));
            }
        }
        Ok(aus)
    }

    /// Nimmt alles aus einem Lesepult-Projekt wieder heraus, auch hier Geändertes
    /// ([`Projekt::lesepult_entfernen_vorschau`]).
    pub fn lesepult_entfernen(&mut self, herkunft: &str) -> Result<Entfernt> {
        let vorschau = self.lesepult_entfernen_vorschau(herkunft)?;
        self.transaktion(|s| {
            for e in bekannte(&s.tx, herkunft)? {
                eltern_loesen(s, "eintrag = ?1", &e.kennung)?;
            }
            for e in bekannte(&s.tx, herkunft)? {
                eintrag_loeschen(s, &e.kennung)?;
            }
            let ids = |sql: &str| -> Result<Vec<i64>> {
                Ok(s.tx
                    .prepare(sql)?
                    .query_map([herkunft], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?)
            };
            let quellen = ids(
                "SELECT DISTINCT source_id FROM lesepult_baende WHERE herkunft = ?1 AND angelegt = 1",
            )?;
            let zaehlungen = ids(
                "SELECT zaehlung_id FROM lesepult_zaehlungen WHERE herkunft = ?1 AND angelegt = 1",
            )?;
            s.tx.execute("DELETE FROM lesepult_projekte WHERE herkunft = ?1", [herkunft])?;
            aufraeumen(s)?;
            for q in quellen {
                s.tx.execute(
                    "DELETE FROM sources WHERE id = ?1 \
                     AND id NOT IN (SELECT source_id FROM citations) \
                     AND id NOT IN (SELECT source_id FROM lesepult_baende) \
                     AND id NOT IN (SELECT abschrift_von FROM sources WHERE abschrift_von IS NOT NULL)",
                    [q],
                )?;
            }
            for z in zaehlungen {
                s.tx.execute(
                    "DELETE FROM zaehlungen WHERE id = ?1 \
                     AND id NOT IN (SELECT zaehlung_id FROM sources) \
                     AND id NOT IN (SELECT zaehlung_id FROM houses) \
                     AND id NOT IN (SELECT zaehlung_id FROM plaene) \
                     AND id NOT IN (SELECT zaehlung_id FROM lesepult_zaehlungen) \
                     AND (SELECT count(*) FROM zaehlungen) > 1",
                    [z],
                )?;
            }
            lesbar_ab_setzen(s)
        })?;
        Ok(vorschau)
    }
}
