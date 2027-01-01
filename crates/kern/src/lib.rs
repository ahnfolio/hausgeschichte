//! Kern von Hausgeschichte: Projektdatei, Datenmodell, Prüfliste und Export.

#[macro_use]
extern crate sprache;

pub mod abfragen;
pub mod abschrift;
pub mod ansicht;
pub mod anzeige;
pub mod bearbeiten;
pub mod datum;
pub mod durchgang;
pub mod erfassen;
pub mod export;
pub mod familiennamen;
pub mod folge;
pub mod gebaeude;
pub mod gegenueber;
pub mod hausnummer;
pub mod jahr;
pub mod karte;
pub mod kennung;
pub mod lesepult;
pub mod personen;
pub mod projekt;
pub mod pruefarten;
pub mod regeln;
pub mod schreiben;
pub mod suche;
pub mod ueber_haeuser;
pub mod umfeld;
pub(crate) mod umkehr;
pub mod verlauf;
pub mod vorschlag;
pub mod zaehlungen;
pub mod zusatz;

pub use abfragen::{PruefEintrag, Zaehler};
pub use ansicht::{
    FundstelleDetail, FundstelleZeile, HausAnsicht, HausKurz, LesepultFundstelle, LesepultKi,
    LesepultNennung, NennungDetail, Pruefstand, QuelleImHaus, QuelleInfo,
};
pub use durchgang::{Durchgang, Eingetragen, KiFundstelle, Zuruecknahme};
pub use erfassen::{ErfassteNennung, Erfassung};
pub use export::{Export, als_json};
pub use folge::{Beleg, Besitzer, belegt_haus};
pub use gebaeude::{ErfasstesGebaeude, Wertgeschichte, wertgeschichte};
pub use gegenueber::{Gegenueber, Hindernis, Merkmal, Verschiedene, Zeichen, Zelle};
pub use jahr::{BesitzerImJahr, HausImJahr, ImJahr, WertImJahr};
pub use karte::zeichnen::{NeueZeichnung, Zeichnung, ZeichnungAngaben, ZeichnungArt};
pub use karte::{
    FlaechenArt, NeuerPlan, PlanAnsicht, PlanBeschriftung, PlanFlaeche, PlanImport, PlanInfo,
};
pub use kennung::{KennungPerson, PersonZuKennung};
pub use lesepult::EigeneAngabe;
pub use personen::{GruppenArt, NamensGruppe, NennungKurz, PersonKurz};
pub use projekt::Projekt;
pub use pruefarten::{
    PruefFall, PruefRegel, PruefUntergruppe, Pruefgrund, Pruefgruppe,
    zerlegen as pruefgrund_zerlegen,
};
pub use regeln::{Bedeutung, Folge, Zuordnungsregel, Zuordnungsregeln};
pub use schreiben::{
    EreignisId, FundstelleId, HausId, NeueFundstelle, NeuePerson, NeueQuelle, NeuesEreignis,
    NeuesGebaeude, PersonId, QuelleId, Schreiber,
};
pub use suche::{Fundort, PersonTreffer, StellenTreffer, Treffer, TrefferArt};
pub use ueber_haeuser::{
    Einschaetzung, HausKennung, Hinweis, KandidatPerson, NennungenImHaus, PersonAnsicht,
    PersonNennung, PersonVerweis, PersonenKandidat, Zeitraum,
};
pub use verlauf::Stand;
pub use vorschlag::{KiAenderung, KiErgebnis, KiPruefregel, Vorschlag, VorschlagInhalt};
pub use zaehlungen::{
    HausZuordnung, Reparatur, ZaehlungInfo, ZuordnungZeile, ZuordnungsStatus, ZuordnungsVorschlag,
};
pub use zusatz::Generation;

use std::path::PathBuf;

/// Fehler des Kerns. Meldungen sind für Menschen geschrieben.
#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("{}", trf!("Die Datei {0} gibt es schon. Bitte einen neuen Dateinamen wählen.", "The file {0} already exists. Please choose a new file name.", .0.display()))]
    DateiExistiert(PathBuf),
    #[error("{}", tr!("Die Projektdatei enthält schon Daten.", "The project file already contains data."))]
    NichtLeer,
    #[error("{}", trf!("Datenbankfehler: {0}", "Database error: {0}", .0))]
    Datenbank(#[source] rusqlite::Error),
    #[error("{}", tr!("Die Projektdatei ist nur zum Lesen geöffnet (oder schreibgeschützt); \
         Änderungen sind nicht möglich.", "The project file is open for reading only (or write-protected); changes are not possible."))]
    NurLesend,
    #[error("{}", tr!("Die Projektdatei wird gerade von einem anderen Programm geschrieben. Bitte gleich noch \
         einmal versuchen.", "Another program is writing to the project file right now. Please try again in a moment."))]
    Belegt,
    #[error("{0}")]
    Ungueltig(String),
}

impl From<rusqlite::Error> for Fehler {
    /// Schreibversuche auf eine lesend geöffnete Datei bekommen eine eigene Meldung.
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::ReadOnly) => Fehler::NurLesend,
            Some(rusqlite::ErrorCode::DatabaseBusy) => Fehler::Belegt,
            _ => Fehler::Datenbank(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Fehler>;
