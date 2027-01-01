//! Wie eine KI jeden Bedienschritt der App bekommt. Kein Auffangzweig: Wer eine Nachricht
//! hinzufügt, muss hier entscheiden, sonst lässt sich die App nicht bauen.

use crate::app::Message;
use crate::familien::Nachricht as Familien;
use crate::lesepult::Nachricht as Lesepult;
use crate::zeichnen::Nachricht as Zeichnen;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KiWeg {
    /// Mit diesen Werkzeugen
    Werkzeug(&'static [&'static str]),
    /// Soll ein Mensch tun: prüfen, freigeben, seine eigene Arbeit und seinen Rechner ändern.
    NurMensch,
    /// Hilft nur am Bildschirm oder gehört zu einem anderen Schritt (weiter, abbrechen).
    NurBildschirm,
    /// Fundstellen bearbeitet der Nutzer im Lesepult; wie es hier weitergeht, klärt ein Entwurf.
    ImLesepult,
    /// Fehlt noch; Teil des Bauplans vom 1. Januar 2027
    Teil(u8),
}

pub fn weg(m: &Message) -> KiWeg {
    use KiWeg::*;
    use Message as M;
    match m {
        M::KiStelleZeigen => Werkzeug(&["zeigen"]),
        M::PersonenGehe { .. }
        | M::PersonenFilter { .. }
        | M::PersonenHaeufigAusblenden { .. }
        | M::PersonenAbschnitt { .. }
        | M::PersonenFokus { .. }
        | M::PersonenHaken { .. }
        | M::PersonenAlleHaken { .. } => Werkzeug(&["personen_vergleichen"]),
        M::NamenBehalten { .. }
        | M::NamenVerschieden
        | M::NamenNichtDazu { .. }
        | M::NamenVaterSohn
        | M::PersonenName { .. }
        | M::PersonenDieselbe
        | M::PersonenVaterSohn
        | M::PersonenUmdrehen
        | M::PersonenVerschieden
        | M::FundstelleLoeschen
        | M::FundstelleBearbeiten { .. }
        | M::FundstelleBerichtigen { .. }
        | M::PruefenBerichtigen
        | M::ZuordnungSetzen { .. }
        | M::QuelleBearbeiten
        | M::QuelleFeld { .. }
        | M::QuelleAbschrift { .. }
        | M::QuelleZaehlung { .. }
        | M::PersonenWiederOffen
        | M::NameFeld { .. }
        | M::NameSpeichern { .. }
        | M::Vertauschen { .. }
        | M::QuelleSpeichern => Werkzeug(&["aendern", "vorschlagen"]),
        M::FundstelleNeu
        | M::ErfQuelle { .. }
        | M::ErfFeld { .. }
        | M::ErfOriginal { .. }
        | M::ErfZeile { .. }
        | M::ErfZeileNeu
        | M::ErfZeileWeg { .. }
        | M::ErfZeileFolge { .. }
        | M::ErfSpeichern => Werkzeug(&["fundstellen_eintragen", "aendern", "vorschlagen"]),
        M::QuelleNeu => Werkzeug(&["quelle_eintragen"]),
        M::ArtWaehlen { .. }
        | M::ArtDetailWaehlen { .. }
        | M::PruefenQuelle { .. }
        | M::FilterPruefen { .. }
        | M::FundstellenFilter { .. } => Werkzeug(&["pruefstellen"]),
        M::OriginalUmschalten { .. } | M::QuelleOeffnen { .. } => Werkzeug(&["fundstelle_lesen"]),
        M::HausOeffnen { .. }
        | M::HausInZaehlung { .. }
        | M::AlleHaeuser
        | M::ZaehlungWaehlen { .. }
        | M::NennungWaehlen { .. }
        | M::FolgeAnsichtWaehlen { .. }
        | M::KarteKlick { .. }
        | M::KarteGrundstueck { .. }
        | M::KarteHaus { .. } => Werkzeug(&["haus_lesen", "haeuser_auflisten"]),
        M::Suche { .. }
        | M::SucheAbschicken
        | M::TrefferOeffnen { .. }
        | M::TrefferStelle { .. } => Werkzeug(&["suchen"]),
        M::QuelleWaehlen { .. } => Werkzeug(&["quelle_lesen"]),
        M::PlanWaehlen { .. } => Werkzeug(&["karten_auflisten", "karte_lesen"]),
        M::BeispielOeffnen => Werkzeug(&["beispiel_oeffnen"]),
        M::Rueckgaengig => Werkzeug(&["aenderung_zuruecknehmen"]),
        M::KiVerbinden { .. }
        | M::KiEintragKopieren
        | M::KiNeueProjekte { .. }
        | M::KiAustauschOeffnen
        | M::KiFreigeben { .. }
        | M::KiAnhalten
        | M::KiDurchgangPruefen { .. }
        | M::KiLesepultPruefen
        | M::KiAenderungPasst { .. }
        | M::KiAenderungZuruecknehmen { .. }
        | M::VorschlagAnnehmen { .. }
        | M::VorschlagAblehnen { .. }
        | M::AlsGeprueft
        | M::ErfSpeichernGeprueft
        | M::Wiederholen
        | M::Aktualisierung { .. }
        | M::SpracheGewaehlt { .. } => NurMensch,
        M::ErfGebaeude { .. } | M::ErfGebaeudeNeu | M::ErfGebaeudeWeg { .. } => ImLesepult,
        M::KiZuruecknehmen { .. } => Werkzeug(&["durchgang_zuruecknehmen"]),
        M::NamenGehe { .. } => Werkzeug(&["schreibweisen"]),
        M::ArtRegel { .. }
        | M::ArtFallRegel { .. }
        | M::ZaehlungName { .. }
        | M::ZaehlungAnlegen
        | M::ZuordnungVorschlagen { .. }
        | M::VorschlaegeBestaetigen { .. } => Werkzeug(&["aendern", "vorschlagen"]),
        // deutet Zeilen von Fundstellen um
        M::RegelnAnwenden => ImLesepult,
        M::RegelMuster { .. }
        | M::RegelBedeutung { .. }
        | M::RegelBearbeiten { .. }
        | M::RegelSpeichern
        | M::RegelLoeschen { .. } => Werkzeug(&["regeln_lesen", "aendern", "vorschlagen"]),
        M::NeuesProjekt | M::NeuAusTabelle | M::NeuesProjektGewaehlt { .. } => {
            Werkzeug(&["projekt_anlegen"])
        }
        M::Oeffnen | M::OeffnenGewaehlt { .. } | M::ZuletztOeffnen { .. } => {
            Werkzeug(&["projekte_auflisten"])
        }
        M::TabelleImportieren
        | M::TabelleGewaehlt { .. }
        | M::VorlageGewaehlt { .. }
        | M::ImpZaehlung { .. }
        | M::ImpQuelleFeld { .. }
        | M::ImpSpalte { .. }
        | M::ImpDatenAb { .. }
        | M::ImpBeginn { .. }
        | M::ImpRolle { .. }
        | M::ImpImportieren => Werkzeug(&["tabelle_ansehen", "tabelle_importieren"]),
        M::Exportieren | M::ExportGewaehlt { .. } => Werkzeug(&["exportieren"]),
        M::KarteImportieren
        | M::KarteGewaehlt { .. }
        | M::KarteImpName { .. }
        | M::KarteImpJahr { .. }
        | M::KarteImpHerkunft { .. }
        | M::KarteImpZaehlung { .. }
        | M::KarteImpImportieren => Werkzeug(&["karte_importieren"]),
        M::KarteNummer { .. }
        | M::KarteZuordnen
        | M::KarteSetzen { .. }
        | M::KarteSetzenBei { .. }
        | M::KarteAnwaehlen { .. }
        | M::KarteWegnehmen => Teil(6),
        M::EinstellungenZeigen
        | M::KiEinstellungenZeigen
        | M::TastenkuerzelZeigen
        | M::DialogSchliessen
        | M::Beenden
        | M::PruefArtWaehlen { .. }
        | M::NamenWeiter
        | M::KiZuruecknehmenFragen { .. }
        | M::PersonenWeiter
        | M::RegelAbbrechen
        | M::ZaehlungenZeigen
        | M::ZaehlungenSchliessen
        | M::ErfAbbrechen
        | M::FokusWeiter { .. }
        | M::FensterOffen { .. }
        | M::Fenster { .. }
        | M::FensterSchliessen { .. }
        | M::Anordnung { .. }
        | M::FremdPruefen
        | M::AktivenTabSchliessen
        | M::TabWaehlen { .. }
        | M::TabSchliessen { .. }
        | M::DateiAnsicht
        | M::ZurueckZumProjekt
        | M::MenueUmschalten { .. }
        | M::MenueSchliessen
        | M::WorkspaceWaehlen { .. }
        | M::MeldungSchliessen
        | M::ImpWeiter
        | M::ImpZurueck
        | M::ImpAbbrechen
        | M::HerkunftSchliessen
        | M::QuelleAbbrechen
        | M::PruefenGehe { .. }
        | M::PruefenWeiter
        | M::PruefenZurueck
        | M::GrundWeiter
        | M::GrundZurueck
        | M::KarteImpAbbrechen
        | M::KarteImpFertig
        | M::KarteZoom { .. }
        | M::KarteVerschieben { .. }
        | M::KarteGanz
        | M::KarteSchweben { .. }
        | M::KarteHausZu
        | M::KarteHausGross
        | M::KarteZeigen { .. }
        | M::KarteAuswahlWeg
        | M::KarteSetzenEnde
        | M::KarteStelle { .. } => NurBildschirm,
        M::Familien(n) => match n {
            Familien::Form { .. } | Familien::Ziel { .. } | Familien::Schreiben => {
                Werkzeug(&["aendern", "vorschlagen"])
            }
            Familien::Gehe { .. } => Werkzeug(&["schreibweisen"]),
            Familien::Suche { .. } => NurBildschirm,
        },
        M::Lesepult(n) => lesepult(n),
        M::Zeichnen(n) => zeichnen(n),
    }
}

fn lesepult(n: &Lesepult) -> KiWeg {
    use KiWeg::*;
    match n {
        Lesepult::Waehlen | Lesepult::Gewaehlt { .. } => Werkzeug(&["lesepult_lesen"]),
        Lesepult::Ansehen { .. }
        | Lesepult::Quelle { .. }
        | Lesepult::Zaehlung { .. }
        | Lesepult::Einlesen
        | Lesepult::Uebernehmen { .. } => Werkzeug(&["lesepult_lesen", "lesepult_einlesen"]),
        // Eine ältere Übergabe beruhen lassen entscheidet, was gilt
        Lesepult::Uebergehen { .. } => NurMensch,
        Lesepult::Automatisch { .. }
        | Lesepult::Schalter { .. }
        | Lesepult::Antworten { .. }
        | Lesepult::Entfernen { .. } => Werkzeug(&["aendern", "vorschlagen"]),
        Lesepult::Gelesen { .. } | Lesepult::Abbrechen | Lesepult::EntfernenFragen { .. } => {
            NurBildschirm
        }
        // kommt nach dem Umzug des Nutzers wieder aus der App
        Lesepult::Umziehen { .. }
        | Lesepult::UmziehenNach { .. }
        | Lesepult::Zuruecknehmen
        | Lesepult::RueckgabeSchliessen => NurMensch,
    }
}

fn zeichnen(n: &Zeichnen) -> KiWeg {
    use KiWeg::*;
    match n {
        Zeichnen::Name { .. }
        | Zeichnen::Haeuser { .. }
        | Zeichnen::Von { .. }
        | Zeichnen::Bis { .. } => Werkzeug(&["aendern", "vorschlagen"]),
        Zeichnen::Jahr { .. } => Werkzeug(&["karte_lesen"]),
        Zeichnen::HausAnsehen => Werkzeug(&["haus_lesen"]),
        Zeichnen::Werkzeug { .. }
        | Zeichnen::Klick { .. }
        | Zeichnen::Ziehen { .. }
        | Zeichnen::Breite { .. }
        | Zeichnen::UeberallSoBreit
        | Zeichnen::Fertig
        | Zeichnen::Speichern
        | Zeichnen::EckeLoeschen
        | Zeichnen::WieImPlan
        | Zeichnen::Loeschen => Teil(6),
        Zeichnen::Umschalten
        | Zeichnen::Waehlen { .. }
        | Zeichnen::Gruppe { .. }
        | Zeichnen::Auge { .. }
        | Zeichnen::Zeiger { .. }
        | Zeichnen::Losgelassen
        | Zeichnen::Verwerfen => NurBildschirm,
    }
}

#[cfg(test)]
mod tests {
    /// Jedes oben genannte Werkzeug gibt es auch.
    #[test]
    fn werkzeuge_gibt_es() {
        let q = crate::mcp::Quellen::default();
        let m = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let liste = crate::mcp::antwort(&q, m).unwrap().to_string();
        let hier = include_str!("ki_wege.rs")
            .split("cfg(test)")
            .next()
            .unwrap();
        let genannt: Vec<&str> = hier
            .split("Werkzeug(&[")
            .skip(1)
            .filter_map(|t| t.split(']').next())
            .flat_map(|t| t.split('"').skip(1).step_by(2))
            .collect();
        assert!(genannt.len() > 20, "{genannt:?}");
        for name in genannt {
            assert!(liste.contains(&format!("\"name\":\"{name}\"")), "{name}");
        }
    }
}
