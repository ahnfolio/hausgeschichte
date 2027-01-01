//! Zustand der App, Nachrichten und Verteilung auf die Bildschirme.

use std::path::{Path, PathBuf};

use iced::widget::{column, container, mouse_area, stack, text_editor};
use iced::{Element, Event, Length, Subscription, Task, event, keyboard};
use kern::{FundstelleZeile, HausAnsicht, HausKurz, Projekt, QuelleInfo};

use sprache::Sprache;

use crate::aktualisierung::einstellungen::SprachWahl;
use crate::aktualisierung::{self, AktualisierungNachricht};
use crate::{
    datei, einstellungsfenster, erfassen, hilfe, karte, ki, menueleiste, namen, personen,
    pruefarten, pruefen, quellen, regeln, shell, start, stil, tabelle, titel, ui, zaehlungen,
    zuletzt,
};

/// Die vier Arbeitsbereiche eines Projekts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Haeuser,
    Karte,
    Quellen,
    Pruefen,
}

impl Workspace {
    pub const ALLE: [Workspace; 4] = [
        Workspace::Haeuser,
        Workspace::Karte,
        Workspace::Quellen,
        Workspace::Pruefen,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Workspace::Haeuser => tr!("Häuser", "Houses"),
            Workspace::Karte => tr!("Karte", "Map"),
            Workspace::Quellen => tr!("Quellen", "Sources"),
            Workspace::Pruefen => tr!("Prüfen", "Review"),
        }
    }

    pub fn beschreibung(self) -> &'static str {
        match self {
            Workspace::Haeuser => tr!("Besitzerfolge je Haus", "Succession of owners per house"),
            Workspace::Karte => tr!("Häuser im Plan", "Houses on the plan"),
            Workspace::Quellen => tr!("Bücher und ihre Fundstellen", "Books and their entries"),
            Workspace::Pruefen => tr!("Unsichere Lesungen", "Uncertain readings"),
        }
    }

    pub fn pfad(self) -> &'static str {
        match self {
            Workspace::Haeuser => ui::pfad::HAUS,
            Workspace::Karte => ui::pfad::KARTE,
            Workspace::Quellen => ui::pfad::QUELLE,
            // Das Warndreieck gehört zu „n zu prüfen“.
            Workspace::Pruefen => ui::pfad::HAKEN,
        }
    }

    pub fn kuerzel(self) -> &'static str {
        match self {
            Workspace::Haeuser => hilfe::HAEUSER,
            Workspace::Karte => hilfe::KARTE,
            Workspace::Quellen => hilfe::QUELLEN,
            Workspace::Pruefen => hilfe::PRUEFEN,
        }
        .0
        .t()
    }
}

/// Einträge einer KI, auf die sich „Prüfen“ beschränkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KiAuswahl {
    Durchgang(i64),
    Lesepult,
}

/// Was im Workspace Prüfen geprüft wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PruefArt {
    /// Fundstellen mit unsicherer Deutung.
    Fundstellen,
    /// Die offenen Prüfgründe nach Art gruppiert, mit Regeln für alle Fälle.
    Arten,
    /// Ähnlich geschriebene Personen im selben Haus.
    Namen,
    /// Ähnlich geschriebene Personen in verschiedenen Häusern, Paar für Paar.
    Personen,
    /// Die Zuordnungsregeln des Projekts (Muster → Bedeutung).
    Regeln,
    /// Durchgänge und Vorschläge einer KI.
    Ki,
    /// Ein Familienname in allen Häusern gleich.
    Familien,
    /// Übergaben aus dem Lesepult und Fragen dazu.
    Lesepult,
}

pub use crate::personen::PaarFilter;

/// Wie die Hausansicht die Besitzer zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolgeAnsicht {
    /// Eine Zeile je Besitzer über alle Quellen und Zählungen hinweg.
    #[default]
    Fortlaufend,
    /// Die Namen je Quelle mit Zeitleiste.
    NachQuellen,
}

/// Aufgeklappte Menüs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menue {
    Workspace,
    Bearbeiten,
    Ansicht,
    Hilfe,
    /// Alle offenen Projekte, wenn die Tabs keinen Platz haben.
    Tabs,
}

/// Dialog über der ganzen Oberfläche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Einstellungen,
    /// Einstellungen › KI
    Ki,
    Tastenkuerzel,
}

/// Eine Meldung unter der Werkzeugleiste.
#[derive(Debug, Clone, PartialEq)]
pub struct Meldung {
    pub text: String,
    pub fehler: bool,
    /// Knopf „Zur Download-Seite“ daneben.
    pub download_seite: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Neue Fassung suchen, laden, einbauen.
    Aktualisierung(AktualisierungNachricht),
    EinstellungenZeigen,
    KiEinstellungenZeigen,
    /// Ein KI-Programm verbinden oder trennen (Stelle in der Liste).
    KiVerbinden(usize, bool),
    /// Den Eintrag für ein anderes Programm in die Zwischenablage.
    KiEintragKopieren,
    /// Eine KI darf neue Projekte anlegen.
    KiNeueProjekte(bool),
    /// Den Ordner „Austausch“ zeigen.
    KiAustauschOeffnen,
    TastenkuerzelZeigen,
    DialogSchliessen,
    /// Einstellungen › Sprache.
    SpracheGewaehlt(SprachWahl),
    /// Das Fenster soll zu.
    Beenden,
    /// Übergabedateien aus dem Lesepult.
    Lesepult(crate::lesepult::Nachricht),
    /// Prüfen › Familiennamen.
    Familien(crate::familien::Nachricht),
    // Prüfen › Ähnliche Namen
    PruefArtWaehlen(PruefArt),
    NamenGehe(usize),
    /// Gruppe unter dem Namen dieser Person zusammenführen.
    NamenBehalten(i64),
    NamenVerschieden,
    /// Diese Person gehört nicht zur Gruppe.
    NamenNichtDazu(i64),
    NamenWeiter,
    // Prüfen › Von KI
    KiFreigeben(bool),
    /// Die Stelle öffnen, an der die KI gerade arbeitet.
    KiStelleZeigen,
    /// Die KI darf hier ab sofort nur noch lesen.
    KiAnhalten,
    /// Die offenen Fundstellen dieses Durchgangs der Reihe nach prüfen.
    KiDurchgangPruefen(i64),
    /// Ebenso, was im Lesepult eine KI gelesen hat.
    KiLesepultPruefen,
    /// Eine Änderung der KI gelten lassen oder zurücknehmen.
    KiAenderungPasst(i64),
    KiAenderungZuruecknehmen(i64),
    /// Vor dem Zurücknehmen fragen; `None` bricht ab.
    KiZuruecknehmenFragen(Option<i64>),
    KiZuruecknehmen {
        durchgang: i64,
        /// Auch geprüfte und geänderte Fundstellen.
        alles: bool,
    },
    VorschlagAnnehmen(i64),
    VorschlagAblehnen(i64),
    // Prüfen › Personen
    PersonenGehe(usize),
    PersonenFilter(PaarFilter),
    PersonenHaeufigAusblenden(bool),
    PersonenAbschnitt(crate::personen::Abschnitt),
    PersonenHaken {
        person: i64,
        an: bool,
    },
    PersonenAlleHaken(bool),
    /// Gemeinsamer Name: der dieser Person.
    PersonenName(i64),
    /// Die Angehakten sind dieselbe Person.
    PersonenDieselbe,
    /// Die zwei Angehakten als Vater und Sohn verknüpfen (Richtung nach Zeitraum, umdrehbar).
    PersonenVaterSohn,
    PersonenUmdrehen,
    PersonenVerschieden,
    /// „Verschieden“ zwischen den Angehakten aufheben.
    PersonenWiederOffen,
    PersonenWeiter,
    /// Prüfen › Personen öffnen, auf Vergleiche mit dieser Person beschränkt (`None` = alle).
    PersonenFokus(Option<i64>),
    // Prüfen › Nach Art
    ArtWaehlen(String),
    /// Untergruppe der gewählten Art; `None` = alle Fälle der Art.
    ArtDetailWaehlen(Option<String>),
    /// Regel auf alle Fälle einer Untergruppe (`None` = der ganzen Art) anwenden.
    ArtRegel {
        detail: Option<String>,
        regel: kern::PruefRegel,
    },
    /// Regel auf einen einzelnen Fall der gewählten Untergruppe anwenden.
    ArtFallRegel(i64, kern::PruefRegel),
    // Original in den Prüfansichten
    /// Originaltext dieser Fundstelle ein- oder ausblenden.
    OriginalUmschalten(i64),
    /// Workspace Quellen mit dieser Quelle öffnen, die Fundstelle markiert.
    QuelleOeffnen {
        quelle: i64,
        fundstelle: i64,
    },
    /// Ähnliche Namen: das Paar „alt“/„jung“ als Vater und Sohn verknüpfen.
    NamenVaterSohn,
    // Prüfen › Regeln
    RegelMuster(String),
    RegelBedeutung(kern::Bedeutung),
    RegelBearbeiten(i64),
    RegelAbbrechen,
    RegelSpeichern,
    RegelLoeschen(i64),
    /// Die Regeln auf die ganze Projektdatei anwenden (Neu-Deutung).
    RegelnAnwenden,
    // Zählungen
    ZaehlungWaehlen(i64),
    ZaehlungenZeigen,
    ZaehlungenSchliessen,
    ZaehlungName(String),
    ZaehlungAnlegen,
    /// Quelle in eine andere Zählung legen.
    QuelleZaehlung(i64, i64),
    ZuordnungVorschlagen {
        alt: i64,
        neu: i64,
    },
    /// Zuordnung (id) bestätigen oder ablehnen.
    ZuordnungSetzen(i64, kern::ZuordnungsStatus),
    /// Alle offenen Vorschläge zwischen zwei Zählungen bestätigen.
    VorschlaegeBestaetigen {
        alt: i64,
        neu: i64,
    },
    /// Haus einer bestimmten Zählung öffnen.
    HausInZaehlung(i64, String),
    ImpZaehlung(i64),
    // Fundstellen-Maske
    FundstelleNeu,
    FundstelleBearbeiten(i64),
    FundstelleLoeschen,
    ErfQuelle(i64),
    ErfFeld(ErfFeld, String),
    ErfOriginal(text_editor::Action),
    ErfZeile(usize, ZeilenFeld, String),
    ErfZeileNeu,
    ErfZeileWeg(usize),
    /// Folge der Zeile zur vorigen umschalten: ohne → „und“ (gemeinsam) → „nun“ (Nachfolger).
    ErfZeileFolge(usize),
    ErfGebaeude(usize, GebaeudeFeld, String),
    ErfGebaeudeNeu,
    ErfGebaeudeWeg(usize),
    ErfSpeichern,
    /// Speichern und die Fundstelle als geprüft markieren (aus „Prüfen“).
    ErfSpeichernGeprueft,
    ErfAbbrechen,
    /// Die aktuelle Fundstelle der Prüfliste in der Maske berichtigen.
    PruefenBerichtigen,
    /// Eine Fundstelle aus „Prüfen“ in der Maske berichtigen (danach zurück nach „Prüfen“).
    FundstelleBerichtigen(i64),
    QuelleNeu,
    /// Tab / Umschalt+Tab: nächstes bzw. vorheriges Eingabefeld.
    FokusWeiter(bool),
    // Tabs und Menüs
    /// Das Fenster ist offen (dann lässt sich die macOS-Menüleiste einrichten).
    FensterOffen(iced::window::Id),
    /// Größe, Lage oder Skalierung eines Fensters ist anders.
    Fenster(iced::window::Id, crate::anordnung::FensterArt),
    FensterSchliessen(iced::window::Id),
    /// Bereiche verschieben, eigene Fenster.
    Anordnung(crate::anordnung::Nachricht),
    /// Nachsehen, ob ein anderes Programm eine offene Projektdatei geändert hat.
    FremdPruefen,
    AktivenTabSchliessen,
    Rueckgaengig,
    Wiederholen,
    TabWaehlen(usize),
    TabSchliessen(usize),
    DateiAnsicht,
    ZurueckZumProjekt,
    MenueUmschalten(Menue),
    MenueSchliessen,
    WorkspaceWaehlen(Workspace),
    MeldungSchliessen,
    // Datei
    NeuesProjekt,
    NeuAusTabelle,
    NeuesProjektGewaehlt(Option<PathBuf>),
    Oeffnen,
    OeffnenGewaehlt(Option<PathBuf>),
    ZuletztOeffnen(PathBuf),
    BeispielOeffnen,
    TabelleImportieren,
    TabelleGewaehlt(Option<Vec<PathBuf>>),
    /// Brandkataster-Abschriften mit dem eigenen Leser importieren.
    VorlageGewaehlt(Option<Vec<PathBuf>>),
    // Tabelle importieren (Assistent)
    ImpQuelleFeld(QuellenFeld, String),
    ImpSpalte(usize, import_tabelle::Spalte),
    /// Index der ersten Datenzeile (alles darüber ist Kopf).
    ImpDatenAb(usize),
    ImpBeginn(import_tabelle::Beginn),
    ImpRolle(String),
    ImpWeiter,
    ImpZurueck,
    ImpAbbrechen,
    ImpImportieren,
    Exportieren,
    ExportGewaehlt(Option<PathBuf>),
    // Suche
    Suche(String),
    SucheAbschicken,
    TrefferOeffnen(String),
    /// Ein Suchtreffer in einer Fundstelle.
    TrefferStelle(i64),
    // Häuser
    HausOeffnen(String),
    AlleHaeuser,
    FilterPruefen(bool),
    NennungWaehlen(i64),
    HerkunftSchliessen,
    FolgeAnsichtWaehlen(FolgeAnsicht),
    // Quellen
    QuelleWaehlen(i64),
    QuelleBearbeiten,
    QuelleFeld(QuellenFeld, String),
    QuelleSpeichern,
    QuelleAbbrechen,
    /// Im Formular: Abschrift von dieser Quelle (`None` = keine Abschrift).
    QuelleAbschrift(Option<i64>),
    FundstellenFilter(bool),
    // Prüfen
    PruefenQuelle(Option<i64>),
    PruefenGehe(usize),
    PruefenWeiter,
    PruefenZurueck,
    GrundWeiter,
    GrundZurueck,
    AlsGeprueft,
    NameFeld {
        person: i64,
        vorname: String,
        nachname: String,
    },
    NameSpeichern(i64),
    Vertauschen(i64),
    // Karte
    KarteImportieren,
    KarteGewaehlt(Option<PathBuf>),
    KarteImpName(String),
    KarteImpJahr(String),
    KarteImpHerkunft(String),
    KarteImpZaehlung(i64),
    KarteImpImportieren,
    KarteImpAbbrechen,
    /// Nach dem Abgleich zur Karte.
    KarteImpFertig,
    PlanWaehlen(i64),
    /// Zoomen um einen Punkt im Plan (`None` = um die Mitte).
    KarteZoom {
        faktor: f32,
        um: Option<[f64; 2]>,
    },
    /// Die Mitte um so viel in Plankoordinaten verschieben.
    KarteVerschieben([f64; 2]),
    KarteGanz,
    /// Fläche unter der Maus.
    KarteSchweben(Option<i64>),
    KarteKlick(i64),
    /// Klick auf ein Grundstück: zeigt das Haus, zu dem es gehört.
    KarteGrundstueck(i64),
    /// Zeigt dieses Haus der Zählung des Plans neben der Karte und rückt es in die Mitte.
    KarteHaus(String),
    KarteHausZu,
    /// Das Haus neben der Karte im Bereich Häuser öffnen.
    KarteHausGross,
    /// Die Karte mit dieser Fläche in der Mitte öffnen (aus der Hausansicht).
    KarteZeigen(i64),
    KarteNummer(String),
    KarteZuordnen,
    KarteAuswahlWeg,
    /// Diese Hausnummer mit dem nächsten Klick auf die Karte setzen.
    KarteSetzen(String),
    /// Klick beim Setzen, in Plankoordinaten.
    KarteSetzenBei([f64; 2]),
    KarteSetzenEnde,
    /// Ein von Hand gesetztes Haus zeigen und zum Wegnehmen wählen.
    KarteAnwaehlen(i64),
    KarteWegnehmen,
    /// Diese Stelle des Plans in die Mitte, nah heran.
    KarteStelle([f64; 2]),
    /// Karte bearbeiten.
    Zeichnen(crate::zeichnen::Nachricht),
}

/// Eintrag der Prüf-Warteschlange.
#[derive(Debug, Clone, PartialEq)]
pub struct PruefKurz {
    pub id: i64,
    pub angabe: String,
    pub gruende: Vec<String>,
}

/// Felder der Angaben zu einer Quelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuellenFeld {
    Titel,
    Signatur,
    Archiv,
    Von,
    Bis,
    Bearbeitung,
}

/// Felder der Fundstellen-Maske (außer Quelle, Originaltext und Personen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErfFeld {
    Angabe,
    Haus,
    Bemerkung,
}

/// Spalten einer Personenzeile in der Fundstellen-Maske.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeilenFeld {
    Rolle,
    Vorname,
    Nachname,
    Beruf,
    Zusatz,
    Jahr,
}

/// Spalten einer Gebäudezeile in der Fundstellen-Maske.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GebaeudeFeld {
    Art,
    Wert,
    WertNeu,
    Datum,
    Bemerkung,
}

/// Eine Personenzeile, wie getippt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZeilenEntwurf {
    /// Bestehende Nennung beim Bearbeiten.
    pub ereignis: Option<i64>,
    pub rolle: String,
    pub vorname: String,
    pub nachname: String,
    pub beruf: String,
    pub zusatz: String,
    pub jahr: String,
    /// Gemeinsam mit der vorigen Zeile („und“) oder ihr Nachfolger („nun“).
    pub folge: Option<kern::Folge>,
}

/// Inhalt der Fundstellen-Maske, wie getippt.
pub struct ErfassungsEntwurf {
    /// Bestehende Fundstelle beim Bearbeiten, sonst `None`.
    pub id: Option<i64>,
    pub quelle: Option<i64>,
    pub angabe: String,
    pub haus: String,
    pub originaltext: text_editor::Content,
    pub bemerkung: String,
    pub zeilen: Vec<ZeilenEntwurf>,
    /// Gebäude mit ihren Werten, wie getippt.
    pub gebaeude: Vec<kern::ErfasstesGebaeude>,
    /// Vorhandene Gebäudearten zur Auswahl, die häufigsten zuerst.
    pub gebaeude_arten: Vec<String>,
    /// Aus „Prüfen“ geöffnet: nach dem Speichern zurück in die Prüfliste.
    pub aus_pruefen: bool,
    /// Lässt sich beim Speichern als geprüft markieren.
    pub pruefbar: bool,
    /// Prüfgründe der Fundstelle, oben in der Maske angezeigt.
    pub pruefgruende: Vec<String>,
    /// Die bestehende Fundstelle, wie sie beim Öffnen der Maske war.
    pub vorher: Option<kern::Erfassung>,
    /// Die Fundstelle kommt aus dem Lesepult.
    pub aus_lesepult: bool,
    /// Eigene Angaben von dort, je Person mit ihrem Namen dahinter; hier nur zu lesen.
    pub lesepult_angaben: Vec<kern::EigeneAngabe>,
}

/// Schritte des Tabellen-Imports nach der Wahl der Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSchritt {
    Quelle,
    Spalten,
    Vorschau,
}

/// Laufender Tabellen-Import.
pub struct TabellenImport {
    pub pfad: PathBuf,
    pub tabelle: import_tabelle::Tabelle,
    pub schritt: ImportSchritt,
    pub quelle: QuelleEntwurf,
    pub zuordnung: import_tabelle::Zuordnung,
    /// Ergebnis der Zuordnung, gebildet beim Wechsel zur Vorschau.
    pub eintraege: Vec<import_tabelle::Eintrag>,
    /// Zählung der Hausnummern dieser Tabelle.
    pub zaehlung: Option<i64>,
}

/// Angaben einer Quelle während des Bearbeitens (Texte, wie getippt).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuelleEntwurf {
    /// Neue Quelle statt der gewählten.
    pub neu: bool,
    pub titel: String,
    pub signatur: String,
    pub archiv: String,
    pub von: String,
    pub bis: String,
    pub bearbeitung: String,
    /// Diese Quelle ist eine Abschrift jener Quelle.
    pub abschrift_von: Option<i64>,
    /// Ein anderes Programm hat die Quelle seitdem geändert oder gelöscht.
    pub veraltet: bool,
}

/// Ein offenes Projekt.
pub struct ProjektTab {
    pub pfad: PathBuf,
    pub name: String,
    pub projekt: Projekt,
    pub workspace: Workspace,
    pub suche: String,
    pub treffer: Vec<kern::Treffer>,
    pub haeuser: Vec<HausKurz>,
    pub pruefen: u64,
    pub nur_pruefen: bool,
    pub haus: Option<HausAnsicht>,
    pub auswahl: Option<i64>,
    /// Besitzerfolge der Hausansicht: fortlaufend oder nach Quellen.
    pub folge_ansicht: FolgeAnsicht,
    pub quellen: Vec<QuelleInfo>,
    pub quelle_gewaehlt: Option<i64>,
    pub fundstellen: Vec<FundstelleZeile>,
    pub fundstellen_nur_pruefen: bool,
    pub quelle_entwurf: Option<QuelleEntwurf>,
    /// Prüfen: Filter auf eine Quelle, Warteschlange, Position, aktueller Prüfgrund.
    pub pruef_quelle: Option<i64>,
    /// Nur diese offenen Fundstellen einer KI.
    pub pruef_ki: Option<KiAuswahl>,
    /// Prüfen › Von KI: Durchgänge, offene Vorschläge, ob eingetragen werden darf, Rückfrage.
    pub durchgaenge: Vec<kern::Durchgang>,
    pub vorschlaege: Vec<kern::Vorschlag>,
    /// Was die KI selbst geändert und noch kein Mensch angesehen hat.
    pub ki_aenderungen: Vec<kern::KiAenderung>,
    /// Offene Fundstellen, die im Lesepult eine KI gelesen hat.
    pub lesepult_ki: Vec<i64>,
    pub ki_frei: bool,
    /// Wo eine KI hier gerade arbeitet oder eben noch war.
    pub ki_taetigkeit: Option<crate::taetigkeit::Gezeigt>,
    pub ki_zuruecknehmen: Option<i64>,
    pub pruef_liste: Vec<PruefKurz>,
    pub pruef_pos: usize,
    pub grund_pos: usize,
    pub pruef_aktuell: Option<kern::FundstelleDetail>,
    /// Namen, wie gerade getippt (Person → Vorname, Nachname).
    pub namen_entwurf: std::collections::HashMap<i64, (String, String)>,
    /// Stände vor den letzten Änderungen (neueste zuletzt) und rückgängig gemachte Schritte.
    pub verlauf_zurueck: Vec<(String, kern::Stand)>,
    pub verlauf_vor: Vec<(String, kern::Stand)>,
    /// Offene Fundstellen-Maske.
    pub erfassung: Option<ErfassungsEntwurf>,
    /// Offener Tabellen-Import.
    pub tabellen_import: Option<TabellenImport>,
    /// Prüfen: Fundstellen oder ähnliche Namen; Gruppen ähnlicher Namen und Position.
    pub pruef_art: PruefArt,
    pub namens_gruppen: Vec<kern::NamensGruppe>,
    pub namens_pos: usize,
    /// Prüfen › Nach Art: Gruppen, gewählte Art und Untergruppe, deren Fälle.
    pub pruef_gruppen: Vec<kern::Pruefgruppe>,
    pub arten_art: Option<String>,
    pub arten_detail: Option<String>,
    pub arten_faelle: Vec<kern::PruefFall>,
    /// Zählungen des Projekts und die in „Häuser“ gewählte.
    pub zaehlungen: Vec<kern::ZaehlungInfo>,
    pub zaehlung: Option<i64>,
    /// Ansicht „Zählungen“ offen; Name der neuen Zählung; Zuordnungsliste des gewählten Paars.
    pub zaehlungen_offen: bool,
    pub zaehlung_name: String,
    pub zuordnung_paar: Option<(i64, i64)>,
    pub zuordnungs_liste: Vec<kern::ZuordnungZeile>,
    /// Zuletzt in der Maske benutzte Quelle (Vorbelegung der nächsten).
    pub letzte_quelle: Option<i64>,
    /// Prüfen › Personen: alle Gruppen (sortiert), die beiden Listen mit Entschiedenem und ob
    /// alles zum aktuellen Stand passt.
    pub personen_gruppen: Vec<kern::PersonenKandidat>,
    pub personen_erledigt: Vec<kern::PersonVerweis>,
    pub personen_verschiedene: Vec<kern::Verschiedene>,
    pub personen_geladen: bool,
    pub personen_abschnitt: crate::personen::Abschnitt,
    /// Filter, Schalter „Häufige Namen ausblenden“, Fokus auf eine Person, Position.
    pub personen_filter: PaarFilter,
    pub personen_ohne_haeufige: bool,
    pub personen_fokus: Option<i64>,
    pub personen_pos: usize,
    /// Vater → Sohn umgedreht: der Spätere ist Vater.
    pub personen_umgedreht: bool,
    /// Die Personen des gewählten Eintrags nebeneinander, wer angehakt ist und wessen Name gilt.
    pub personen_gegenueber: Option<kern::Gegenueber>,
    pub personen_haken: Vec<i64>,
    pub personen_name: Option<i64>,
    /// Dieselben Personen mit ihren Nennungen.
    pub personen_ansichten: Vec<kern::PersonAnsicht>,
    /// Herkunft-Leiste: die Person der gewählten Nennung und ihre Paare über Häuser.
    pub herkunft_person: Option<kern::PersonAnsicht>,
    pub herkunft_aehnliche: usize,
    /// Karte: alle Pläne, der gewählte mit Flächen und Abgleich, Ausschnitt, Fläche unter
    /// der Maus, zum Zuordnen gewählte Fläche und die getippte Nummer, offener Import.
    pub plaene: Vec<kern::PlanInfo>,
    pub plan_id: Option<i64>,
    pub plan: Option<kern::PlanAnsicht>,
    pub plan_abgleich: Option<kern::PlanImport>,
    pub karten_sicht: karte::KartenSicht,
    pub karte_schwebe: Option<i64>,
    pub karte_auswahl: Option<i64>,
    pub karte_nummer: String,
    /// Hausnummer, die der nächste Klick auf die Karte setzt.
    pub karte_setzen: Option<String>,
    /// Neben der Karte steht [`ProjektTab::haus`] statt der Legende.
    pub karte_haus: bool,
    /// Bild unter dem gewählten Plan, mit dessen Kennung.
    pub plan_bild: Option<(i64, iced::widget::image::Handle)>,
    pub karten_import: Option<karte::KartenImport>,
    /// Karte bearbeiten: Werkzeug, Auswahl, Entwurf
    pub zeichnen: crate::zeichnen::Zustand,
    /// Prüfen › Regeln: die Zuordnungsregeln und die Regel im Formular.
    pub regeln: Vec<kern::Zuordnungsregel>,
    pub regel_entwurf: regeln::RegelEntwurf,
    /// Eine fremde Änderung ist bemerkt, aber noch nicht geladen; `true`, wenn dabei der Verlauf
    /// geleert wurde. Bis das Laden gelingt, gilt die Ansicht als veraltet.
    pub nachzuladen: Option<bool>,
    /// Eingeblendete Originaltexte in den Prüfansichten (Fundstelle → Inhalt).
    pub originale: std::collections::HashMap<i64, kern::FundstelleDetail>,
    /// Quellen: die aus einer Prüfansicht geöffnete Fundstelle, hervorgehoben.
    pub fundstelle_markiert: Option<i64>,
    pub lesepult: crate::lesepult::Zustand,
    pub familien: crate::familien::Zustand,
}

/// Höchstzahl der Schritte, die sich rückgängig machen lassen.
pub const VERLAUF_MAX: usize = 50;
/// … und so viel Speicher zusammen: Mit einem Scan als Plan ist jeder Stand mehrere MB groß.
pub const VERLAUF_MAX_BYTES: usize = 256 * 1024 * 1024;

/// Wie viele der ältesten Stände wegfallen, damit der Verlauf in seine Grenzen passt. Der
/// letzte bleibt immer, damit sich jede Änderung zurücknehmen lässt.
pub fn zu_viele_staende(groessen: &[usize]) -> usize {
    let mut summe = 0;
    let bleiben = groessen
        .iter()
        .rev()
        .take(VERLAUF_MAX)
        .take_while(|g| {
            summe += **g;
            summe <= VERLAUF_MAX_BYTES
        })
        .count();
    groessen.len() - bleiben.max(1).min(groessen.len())
}

impl ProjektTab {
    pub fn oeffnen(pfad: &Path) -> kern::Result<ProjektTab> {
        Self::mit(pfad, Projekt::oeffnen(pfad)?)
    }

    pub fn mit(pfad: &Path, projekt: Projekt) -> kern::Result<ProjektTab> {
        let name = pfad
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr!("Projekt", "Project").into());
        let name = {
            let mut z = name.chars();
            z.next()
                .map(|c| c.to_uppercase().chain(z).collect())
                .unwrap_or(name)
        };
        let mut tab = ProjektTab {
            pfad: pfad.to_path_buf(),
            name,
            projekt,
            workspace: Workspace::Haeuser,
            suche: String::new(),
            treffer: Vec::new(),
            haeuser: Vec::new(),
            pruefen: 0,
            nur_pruefen: false,
            haus: None,
            auswahl: None,
            folge_ansicht: FolgeAnsicht::default(),
            quellen: Vec::new(),
            quelle_gewaehlt: None,
            fundstellen: Vec::new(),
            fundstellen_nur_pruefen: false,
            quelle_entwurf: None,
            pruef_quelle: None,
            pruef_ki: None,
            durchgaenge: Vec::new(),
            vorschlaege: Vec::new(),
            ki_aenderungen: Vec::new(),
            lesepult_ki: Vec::new(),
            ki_taetigkeit: None,
            ki_frei: false,
            ki_zuruecknehmen: None,
            pruef_liste: Vec::new(),
            pruef_pos: 0,
            grund_pos: 0,
            pruef_aktuell: None,
            namen_entwurf: Default::default(),
            verlauf_zurueck: Vec::new(),
            verlauf_vor: Vec::new(),
            erfassung: None,
            tabellen_import: None,
            pruef_art: PruefArt::Fundstellen,
            namens_gruppen: Vec::new(),
            namens_pos: 0,
            pruef_gruppen: Vec::new(),
            arten_art: None,
            arten_detail: None,
            arten_faelle: Vec::new(),
            zaehlungen: Vec::new(),
            zaehlung: None,
            zaehlungen_offen: false,
            zaehlung_name: String::new(),
            zuordnung_paar: None,
            zuordnungs_liste: Vec::new(),
            letzte_quelle: None,
            personen_gruppen: Vec::new(),
            personen_erledigt: Vec::new(),
            personen_verschiedene: Vec::new(),
            personen_geladen: false,
            personen_abschnitt: Default::default(),
            personen_filter: PaarFilter::Alle,
            personen_ohne_haeufige: false,
            personen_fokus: None,
            personen_pos: 0,
            personen_umgedreht: false,
            personen_gegenueber: None,
            personen_haken: Vec::new(),
            personen_name: None,
            personen_ansichten: Vec::new(),
            herkunft_person: None,
            herkunft_aehnliche: 0,
            plaene: Vec::new(),
            plan_id: None,
            plan: None,
            plan_abgleich: None,
            karten_sicht: karte::KartenSicht::default(),
            karte_schwebe: None,
            karte_auswahl: None,
            karte_nummer: String::new(),
            karte_setzen: None,
            karte_haus: false,
            plan_bild: None,
            karten_import: None,
            zeichnen: Default::default(),
            regeln: Vec::new(),
            regel_entwurf: regeln::RegelEntwurf::default(),
            nachzuladen: None,
            originale: Default::default(),
            fundstelle_markiert: None,
            lesepult: Default::default(),
            familien: Default::default(),
        };
        tab.neu_laden()?;
        Ok(tab)
    }

    /// Lädt neu, wenn ein anderes Programm die Datei geändert hat; dann der Hinweis dazu.
    /// Der Verlauf wird geleert: Seine Stände kennen die fremde Änderung nicht, „Rückgängig“
    /// würde sie löschen. Offene Masken und die gewählte Prüfstelle bleiben.
    pub fn fremdes_uebernehmen(&mut self) -> Result<Option<String>, String> {
        let neu = self.projekt.fremde_aenderung().map_err(|e| e.to_string())?;
        if !neu && self.nachzuladen.is_none() {
            return Ok(None);
        }
        let verlauf = self.nachzuladen == Some(true)
            || !self.verlauf_zurueck.is_empty()
            || !self.verlauf_vor.is_empty();
        self.nachzuladen = Some(verlauf);
        self.verlauf_zurueck.clear();
        self.verlauf_vor.clear();
        self.plan_bild = None;
        self.neu_laden_mit_stellen()?;
        self.nachzuladen = None;
        let mut text = trf!(
            "Ein anderes Programm hat „{}“ geändert, der neue Stand ist geladen.",
            "Another program has changed “{}”, the new state is loaded.",
            self.name
        );
        if verlauf {
            text.push_str(tr!(
                " Frühere Schritte lassen sich nicht mehr zurücknehmen.",
                " Earlier steps can no longer be undone."
            ));
        }
        Ok(Some(text))
    }

    /// Lädt neu, ohne dass sich unter der Hand verschiebt, was gerade angesehen wird: offene
    /// Masken, die gewählte Prüfstelle, Gruppe und das Paar bleiben.
    pub(crate) fn neu_laden_mit_stellen(&mut self) -> Result<(), String> {
        let gewaehlt = |p: &ProjektTab| {
            p.quelle_gewaehlt
                .and_then(|id| p.quellen.iter().find(|q| q.id == id))
                .map(quellen::entwurf_aus)
        };
        let quelle = gewaehlt(self).zip(self.quelle_gewaehlt);
        let stelle = self.pruef_aktuell.as_ref().map(|f| f.id);
        let (grund, getippt) = (self.grund_pos, self.namen_entwurf.clone());
        let namen: Option<Vec<i64>> = self
            .namens_gruppen
            .get(self.namens_pos)
            .map(|g| g.personen.iter().map(|p| p.id).collect());
        let personen = self.personen_spalten();

        let geladen = self.personen_bleiben(&personen, Self::neu_laden);
        // auch wenn das Laden mittendrin scheiterte: Beim nächsten Mal fiele es nicht mehr auf
        if quelle != gewaehlt(self).zip(self.quelle_gewaehlt)
            && let Some(e) = self.quelle_entwurf.as_mut().filter(|e| !e.neu)
        {
            e.veraltet = true;
        }
        geladen.map_err(|e| e.to_string())?;
        if let Some(i) = self.pruef_liste.iter().position(|k| Some(k.id) == stelle) {
            self.pruef_pos = i;
            self.pruef_aktuell_laden().map_err(|e| e.to_string())?;
            let gruende = self.pruef_liste[i].gruende.len();
            self.grund_pos = grund.min(gruende.saturating_sub(1));
            self.namen_entwurf = getippt;
        }
        if let Some(i) = namen.and_then(|ids| {
            self.namens_gruppen
                .iter()
                .position(|g| g.personen.iter().map(|p| p.id).eq(ids.iter().copied()))
        }) {
            self.namens_pos = i;
        }
        Ok(())
    }

    /// Wie `fremdes_uebernehmen`, aber eine fremde Änderung hält den laufenden Klick auf: Er
    /// galt dem alten Stand.
    pub(crate) fn ist_aktuell(&mut self) -> Result<(), String> {
        match self.fremdes_uebernehmen()? {
            None => Ok(()),
            Some(text) => Err(trf!(
                "{text} Bitte ansehen und noch einmal auslösen.",
                "{text} Please have a look and trigger it again."
            )),
        }
    }

    /// Führt eine Änderung aus und merkt sich den Stand davor für „Rückgängig“.
    /// Schlägt sie fehl, bleibt der Verlauf unverändert. Hat inzwischen ein anderes Programm
    /// die Datei geändert, geschieht nichts, und der neue Stand wird geladen.
    pub fn aendern<T, E: std::fmt::Display>(
        &mut self,
        was: &str,
        f: impl FnOnce(&mut Projekt) -> Result<T, E>,
    ) -> Result<T, String> {
        self.ist_aktuell()?;
        let vorher = self.projekt.stand_sichern().map_err(|e| e.to_string())?;
        let ergebnis = f(&mut self.projekt).map_err(|e| e.to_string())?;
        self.verlauf_zurueck.push((was.to_string(), vorher));
        let groessen: Vec<usize> = self.verlauf_zurueck.iter().map(|v| v.1.groesse()).collect();
        self.verlauf_zurueck.drain(..zu_viele_staende(&groessen));
        self.verlauf_vor.clear();
        // Die eigene Änderung ist schon gespeichert: Lässt sich gerade nicht nachsehen, ist sie
        // trotzdem gelungen, und der Verlauf gilt vorsichtshalber nicht mehr.
        if self.projekt.fremde_aenderung().unwrap_or(true) {
            // genau dazwischen: Der Stand davor kennt die fremde Änderung nicht
            self.verlauf_zurueck.clear();
        }
        Ok(ergebnis)
    }

    pub fn rueckgaengig_text(&self) -> Option<&str> {
        self.verlauf_zurueck.last().map(|v| v.0.as_str())
    }

    pub fn wiederholen_text(&self) -> Option<&str> {
        self.verlauf_vor.last().map(|v| v.0.as_str())
    }

    /// Geht einen Schritt zurück (`zurueck`) oder wieder vor. Gibt den Namen des Schritts zurück.
    pub fn schritt(&mut self, zurueck: bool) -> Option<Result<String, String>> {
        if let Err(e) = self.ist_aktuell() {
            return Some(Err(e));
        }
        let (von, nach) = if zurueck {
            (&mut self.verlauf_zurueck, &mut self.verlauf_vor)
        } else {
            (&mut self.verlauf_vor, &mut self.verlauf_zurueck)
        };
        let (was, stand) = von.pop()?;
        let uebernommen = self.projekt.lesepult_projekte().unwrap_or_default();
        let ergebnis = self
            .projekt
            .stand_sichern()
            .and_then(|jetzt| {
                self.projekt.stand_herstellen(&stand)?;
                Ok(jetzt)
            })
            .map_err(|e| e.to_string());
        Some(match ergebnis {
            Ok(jetzt) => {
                nach.push((was.clone(), jetzt));
                self.namen_entwurf.clear();
                self.quelle_entwurf = None;
                self.karten_import = None;
                let vorher = self.fehlt_auf_der_karte();
                self.neu_laden()
                    .map(|_| {
                        // beim Setzen verklickt: dieselbe Nummer ist wieder dran
                        let wieder: Vec<String> = self
                            .fehlt_auf_der_karte()
                            .into_iter()
                            .filter(|nr| !vorher.contains(nr))
                            .collect();
                        if let (true, Some(nr), [eine]) =
                            (zurueck, self.karte_setzen.as_mut(), wieder.as_slice())
                        {
                            nr.clone_from(eine);
                        }
                        was
                    })
                    .and_then(|was| {
                        // sonst käme dieselbe Übergabe gleich wieder von selbst herein
                        if zurueck && self.lesepult_anhalten(&uebernommen)? {
                            Ok(trf!(
                                "{was}. Von selbst wird aus dem Lesepult vorerst nichts mehr \
                                 übernommen; einschalten unter „Prüfen › Aus Lesepult“.", "{was}. For now nothing more is taken over from Lesepult automatically; switch it on under “Review › From Lesepult”."
                            ))
                        } else {
                            Ok(was)
                        }
                    })
                    .map_err(|e| e.to_string())
            }
            Err(e) => {
                von.push((was, stand));
                Err(e)
            }
        })
    }

    /// Liest Übersicht, Zähler und das offene Haus neu aus der Projektdatei.
    pub fn neu_laden(&mut self) -> kern::Result<()> {
        self.zaehlungen = self.projekt.zaehlungen()?;
        if !self
            .zaehlung
            .is_some_and(|z| self.zaehlungen.iter().any(|x| x.id == z))
        {
            // die jüngste Zählung ist meist die heutige
            self.zaehlung = self.zaehlungen.last().map(|z| z.id);
        }
        self.haeuser = match self.zaehlung {
            Some(z) => self.projekt.haeuser_kurz_in(z)?,
            None => self.projekt.haeuser_kurz()?,
        };
        self.pruefen = self.projekt.pruef_ids(None)?.len() as u64;
        if let Some((z, nr)) = self.haus.as_ref().map(|h| (h.zaehlung_id, h.nr.clone())) {
            self.haus = self.projekt.haus_ansicht_in(z, &nr)?;
        }
        if let Some((a, n)) = self.zuordnung_paar {
            self.zuordnungs_liste = self.projekt.zuordnungen_zwischen(a, n)?;
        }
        if self.pruef_art == PruefArt::Namen {
            self.namens_gruppen = self.projekt.aehnliche_namen()?;
            self.namens_pos = self
                .namens_pos
                .min(self.namens_gruppen.len().saturating_sub(1));
        }
        if self.pruef_art == PruefArt::Arten {
            self.arten_laden()?;
        }
        if self.pruef_art == PruefArt::Familien {
            self.familien_laden()?;
        }
        self.lesepult_laden()?;
        // Gruppen über Häuser sind teuer (≈ 0,25 s): nur rechnen, wo sie zu sehen sind
        self.personen_geladen = false;
        if self.pruef_art == PruefArt::Personen && self.workspace == Workspace::Pruefen {
            self.personen_laden()?;
        }
        // die Herkunft-Leiste braucht die Paare nur, wenn sie zu sehen ist
        if self.workspace == Workspace::Haeuser || self.haus_neben_der_karte().is_some() {
            self.herkunft_laden()?;
        }
        self.regeln = self.projekt.zuordnungsregeln()?.0;
        let offen: Vec<i64> = self.originale.keys().copied().collect();
        for id in offen {
            match self.projekt.fundstelle(id)? {
                Some(f) => {
                    self.originale.insert(id, f);
                }
                None => {
                    self.originale.remove(&id);
                }
            }
        }
        self.quellen = self.projekt.quellen_info()?;
        if !self
            .quelle_gewaehlt
            .is_some_and(|id| self.quellen.iter().any(|q| q.id == id))
        {
            self.quelle_gewaehlt = self.quellen.first().map(|q| q.id);
        }
        self.fundstellen = match self.quelle_gewaehlt {
            Some(id) => self
                .projekt
                .fundstellen_der_quelle(id, self.fundstellen_nur_pruefen)?,
            None => Vec::new(),
        };
        self.durchgaenge = self.projekt.durchgaenge()?;
        self.vorschlaege = self.projekt.vorschlaege()?;
        self.ki_aenderungen = self.projekt.ki_aenderungen()?;
        self.lesepult_ki = self.projekt.lesepult_ki_offene()?;
        let nur: Option<Vec<i64>> = match self.pruef_ki {
            Some(KiAuswahl::Durchgang(d)) => Some(self.projekt.durchgang_offene(d)?),
            Some(KiAuswahl::Lesepult) => Some(self.lesepult_ki.clone()),
            None => None,
        };
        self.pruef_liste = self
            .projekt
            .pruef_ids(self.pruef_quelle)?
            .into_iter()
            .filter(|id| nur.as_ref().is_none_or(|n| n.contains(id)))
            .filter_map(|id| self.projekt.fundstelle(id).ok().flatten())
            .map(|f| PruefKurz {
                id: f.id,
                angabe: f.angabe,
                gruende: f.pruefgruende,
            })
            .collect();
        self.pruef_pos = self.pruef_pos.min(self.pruef_liste.len().saturating_sub(1));
        self.pruef_aktuell_laden()?;
        self.karte_laden()?;
        Ok(())
    }

    /// Häuser der Zählung, die im gewählten Plan noch keinen Platz haben.
    pub fn fehlt_auf_der_karte(&self) -> Vec<String> {
        self.plan_abgleich
            .as_ref()
            .map(|a| a.nur_im_projekt.clone())
            .unwrap_or_default()
    }

    /// Pläne und den gewählten Plan neu lesen; gibt es ihn nicht mehr, gilt der jüngste.
    pub fn karte_laden(&mut self) -> kern::Result<()> {
        self.plaene = self.projekt.plaene()?;
        if !self
            .plan_id
            .is_some_and(|id| self.plaene.iter().any(|p| p.id == id))
        {
            self.plan_id = self.plaene.last().map(|p| p.id);
            self.karten_sicht = karte::KartenSicht::default();
        }
        (self.plan, self.plan_abgleich) = match self.plan_id {
            Some(id) => (
                self.projekt.plan_ansicht(id)?,
                Some(self.projekt.plan_abgleich(id)?),
            ),
            None => (None, None),
        };
        let da = |id: Option<i64>, plan: &Option<kern::PlanAnsicht>| {
            id.filter(|id| plan.as_ref().is_some_and(|a| a.flaeche(*id).is_some()))
        };
        match self.plan.as_ref().filter(|a| a.bild).map(|a| a.plan.id) {
            // das Bild eines Plans ändert sich nie, einmal lesen genügt
            Some(id) if self.plan_bild.as_ref().is_some_and(|b| b.0 == id) => {}
            Some(id) => {
                self.plan_bild = self
                    .projekt
                    .plan_bild(id)?
                    .map(|b| (id, iced::widget::image::Handle::from_bytes(b)));
            }
            None => self.plan_bild = None,
        }
        // eine Nummer, die inzwischen auf der Karte steht, ist nicht mehr dran
        let fehlt = self.plan_abgleich.as_ref().map(|a| &a.nur_im_projekt);
        self.karte_setzen
            .take_if(|nr| !fehlt.is_some_and(|f| f.contains(nr)));
        self.karte_schwebe = da(self.karte_schwebe, &self.plan);
        self.karte_auswahl = da(self.karte_auswahl, &self.plan);
        self.zeichnen.angleichen(self.plan.as_ref());
        Ok(())
    }

    /// Prüfen › Nach Art: Gruppen und Fälle neu lesen. Gibt es die gewählte Art oder
    /// Untergruppe nicht mehr, gilt die größte Art bzw. die ganze Art.
    pub fn arten_laden(&mut self) -> kern::Result<()> {
        self.pruef_gruppen = self.projekt.pruefgruppen(self.pruef_quelle)?;
        let gruppe = self
            .arten_art
            .as_ref()
            .and_then(|a| self.pruef_gruppen.iter().find(|g| g.art == *a))
            .or(self.pruef_gruppen.first());
        self.arten_art = gruppe.map(|g| g.art.clone());
        let detail_da = gruppe.is_some_and(|g| {
            g.untergruppen
                .iter()
                .any(|u| u.detail.is_some() && u.detail == self.arten_detail)
        });
        if !detail_da {
            self.arten_detail = None;
        }
        self.arten_faelle = match &self.arten_art {
            Some(art) => {
                self.projekt
                    .pruef_faelle(art, self.arten_detail.as_deref(), self.pruef_quelle)?
            }
            None => Vec::new(),
        };
        Ok(())
    }

    /// Lädt die Fundstelle an der aktuellen Position der Warteschlange.
    pub fn pruef_aktuell_laden(&mut self) -> kern::Result<()> {
        let id = self.pruef_liste.get(self.pruef_pos).map(|k| k.id);
        let neu = match id {
            Some(id) => self.projekt.fundstelle(id)?,
            None => None,
        };
        if neu.as_ref().map(|f| f.id) != self.pruef_aktuell.as_ref().map(|f| f.id) {
            self.grund_pos = 0;
            self.namen_entwurf.clear();
        }
        if let Some(f) = &neu {
            self.grund_pos = self.grund_pos.min(f.pruefgruende.len().saturating_sub(1));
        }
        self.pruef_aktuell = neu;
        Ok(())
    }
}

pub enum Tab {
    Start,
    Projekt(Box<ProjektTab>),
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub aktiv: usize,
    pub zuletzt: Vec<PathBuf>,
    pub zuletzt_datei: Option<PathBuf>,
    /// Wohin die Kopie des Beispiels kommt ([`crate::beispiel::ordner`]); in Tests leer.
    pub beispiel_ordner: Vec<PathBuf>,
    /// Sprache des Rechners für „Wie das System“; in Tests Deutsch.
    pub systemsprache: Sprache,
    pub meldung: Option<Meldung>,
    pub menue: Option<Menue>,
    pub dialog: Option<Dialog>,
    /// Zuletzt aktiver Projekt-Tab (wohin es nach dem Schließen eines Tabs geht).
    pub letztes_projekt: Option<usize>,
    /// Datei-Ansicht über dem aktiven Projekt-Tab (wie „Datei“ in Word); der Tab bleibt.
    pub datei_offen: bool,
    /// Nach dem Anlegen gleich eine Tabelle zum Import wählen („Aus einer Tabelle“).
    pub tabelle_nach_neu: bool,
    pub aktualisierung: aktualisierung::Zustand,
    /// Fenster und was gerade verschoben wird.
    pub(crate) lage: crate::anordnung::Lage,
    /// Zeit der letzten Bitte einer KI, etwas zu zeigen.
    pub(crate) ki_gezeigt: u64,
    /// Einstellungen › KI
    pub ki_verbinden: crate::verbinden::Zustand,
}

impl App {
    pub fn neu() -> (App, Task<Message>) {
        let mut app = App::mit_zuletzt(zuletzt::standard_datei());
        app.beispiel_ordner = crate::beispiel::ordner();
        app.ki_verbinden.orte = crate::verbinden::Orte::dieses_rechners();
        app.systemsprache = Sprache::aus_kennung(&sys_locale::get_locale().unwrap_or_default());
        app.sprache_anwenden();
        let start = app.aktualisierung_beim_start();
        (app, start)
    }

    /// Stellt die Oberfläche auf die gewählte Sprache um, unter macOS auch die Menüleiste.
    fn sprache_anwenden(&self) {
        let neu = match self.aktualisierung.einstellungen.sprache {
            SprachWahl::System => self.systemsprache,
            SprachWahl::Deutsch => Sprache::Deutsch,
            SprachWahl::Englisch => Sprache::Englisch,
        };
        if neu != sprache::aktuell() {
            sprache::setzen(neu);
            menueleiste::sprache_geaendert();
        }
    }

    pub fn mit_zuletzt(zuletzt_datei: Option<PathBuf>) -> App {
        let zuletzt = zuletzt_datei
            .as_deref()
            .map(zuletzt::laden)
            .unwrap_or_default();
        App {
            tabs: vec![Tab::Start],
            aktiv: 0,
            aktualisierung: aktualisierung::Zustand::laden(zuletzt_datei.as_deref()),
            lage: Default::default(),
            ki_gezeigt: 0,
            ki_verbinden: Default::default(),
            zuletzt,
            zuletzt_datei,
            beispiel_ordner: Vec::new(),
            systemsprache: Sprache::Deutsch,
            meldung: None,
            menue: None,
            dialog: None,
            letztes_projekt: None,
            datei_offen: false,
            tabelle_nach_neu: false,
        }
    }

    pub fn titel(&self) -> String {
        match self.projekt() {
            Some(p) => format!("{} – Hausgeschichte", p.name),
            None => "Hausgeschichte".into(),
        }
    }

    pub fn projekt(&self) -> Option<&ProjektTab> {
        match self.tabs.get(self.aktiv) {
            Some(Tab::Projekt(p)) => Some(p),
            _ => None,
        }
    }

    pub fn projekt_mut(&mut self) -> Option<&mut ProjektTab> {
        match self.tabs.get_mut(self.aktiv) {
            Some(Tab::Projekt(p)) => Some(p),
            _ => None,
        }
    }

    /// Ist die Datei-Ansicht zu sehen (Start-Tab oder „Datei“ über einem Projekt)?
    pub fn datei_ansicht_sichtbar(&self) -> bool {
        self.datei_offen || self.projekt().is_none()
    }

    pub(crate) fn melden(&mut self, text: impl Into<String>, fehler: bool) {
        self.meldung = Some(Meldung {
            text: text.into(),
            fehler,
            download_seite: false,
        });
    }

    /// Übernimmt fremde Änderungen in allen Tabs.
    fn fremd_pruefen(&mut self) -> Task<Message> {
        let texte: Vec<_> = self
            .tabs
            .iter_mut()
            .filter_map(|t| match t {
                Tab::Projekt(p) => p.fremdes_uebernehmen().transpose(),
                Tab::Start => None,
            })
            .collect();
        for t in texte {
            match t {
                Ok(text) => self.melden(text, false),
                Err(e) => self.melden(e, true),
            }
        }
        let ki = crate::taetigkeit::nachsehen(self);
        Task::batch([ki, crate::lesepult::nachsehen(self)])
    }

    pub(crate) fn tab_waehlen(&mut self, i: usize) {
        if i < self.tabs.len() {
            if matches!(self.tabs[i], Tab::Projekt(_)) {
                self.letztes_projekt = Some(i);
            }
            self.aktiv = i;
            self.datei_offen = false;
        }
    }

    pub fn update(&mut self, m: Message) -> Task<Message> {
        let task = self.verarbeiten(m);
        let p = self.projekt();
        menueleiste::zustand(
            p.and_then(|p| p.rueckgaengig_text()),
            p.and_then(|p| p.wiederholen_text()),
            p.is_some(),
        );
        Task::batch([task, self.fenster_abgleichen()])
    }

    fn verarbeiten(&mut self, m: Message) -> Task<Message> {
        let m = match m {
            Message::Aktualisierung(n) => {
                if !n.hintergrund() {
                    self.menue = None;
                }
                return self.aktualisierung_nachricht(n);
            }
            Message::Beenden => {
                self.fenster_merken();
                return self.beenden();
            }
            Message::FensterSchliessen(id) => return self.fenster_schliessen(id),
            Message::Fenster(id, art) => {
                self.fenster_ereignis(id, art);
                return Task::none();
            }
            Message::Anordnung(n) => {
                self.menue = None;
                return self.anordnung_nachricht(n);
            }
            Message::FremdPruefen => {
                self.fenster_merken();
                return self.fremd_pruefen();
            }
            Message::Lesepult(n) => {
                if !n.hintergrund() {
                    self.menue = None;
                }
                return crate::lesepult::update(self, n);
            }
            Message::Familien(n) => {
                self.menue = None;
                crate::familien::update(self, n);
                return Task::none();
            }
            Message::KiStelleZeigen | Message::KiAnhalten => {
                self.menue = None;
                return crate::taetigkeit::update(self, m);
            }
            m => m,
        };
        if !matches!(m, Message::MenueUmschalten(_)) {
            self.menue = None;
        }
        // Ein Kürzel, das die Ansicht wechselt, soll nicht unter dem Dialog wirken.
        if matches!(
            m,
            Message::NeuesProjekt
                | Message::Oeffnen
                | Message::BeispielOeffnen
                | Message::WorkspaceWaehlen(_)
                | Message::AktivenTabSchliessen
                | Message::DateiAnsicht
        ) {
            self.dialog = None;
        }
        if matches!(
            m,
            Message::NeuesProjekt
                | Message::NeuAusTabelle
                | Message::NeuesProjektGewaehlt(_)
                | Message::Oeffnen
                | Message::OeffnenGewaehlt(_)
                | Message::ZuletztOeffnen(_)
                | Message::BeispielOeffnen
                | Message::TabelleImportieren
                | Message::TabelleGewaehlt(_)
                | Message::VorlageGewaehlt(_)
                | Message::Exportieren
                | Message::ExportGewaehlt(_)
        ) {
            return datei::update(self, m);
        }
        if matches!(
            m,
            Message::FundstelleNeu
                | Message::FundstelleBearbeiten(_)
                | Message::FundstelleLoeschen
                | Message::ErfQuelle(_)
                | Message::ErfFeld(..)
                | Message::ErfOriginal(_)
                | Message::ErfZeile(..)
                | Message::ErfZeileNeu
                | Message::ErfZeileWeg(_)
                | Message::ErfZeileFolge(_)
                | Message::ErfGebaeude(..)
                | Message::ErfGebaeudeNeu
                | Message::ErfGebaeudeWeg(_)
                | Message::ErfSpeichern
                | Message::ErfSpeichernGeprueft
                | Message::ErfAbbrechen
                | Message::PruefenBerichtigen
                | Message::FundstelleBerichtigen(_)
        ) {
            erfassen::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::ImpQuelleFeld(..)
                | Message::ImpSpalte(..)
                | Message::ImpDatenAb(_)
                | Message::ImpBeginn(_)
                | Message::ImpRolle(_)
                | Message::ImpZaehlung(_)
                | Message::ImpWeiter
                | Message::ImpZurueck
                | Message::ImpAbbrechen
                | Message::ImpImportieren
        ) {
            tabelle::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::PruefArtWaehlen(_)
                | Message::NamenGehe(_)
                | Message::NamenBehalten(_)
                | Message::NamenVerschieden
                | Message::NamenNichtDazu(_)
                | Message::NamenWeiter
                | Message::NamenVaterSohn
        ) {
            if matches!(m, Message::PruefArtWaehlen(PruefArt::Ki)) {
                ki::freigabe_laden(self);
            }
            namen::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::KiFreigeben(_)
                | Message::KiDurchgangPruefen(_)
                | Message::KiLesepultPruefen
                | Message::KiAenderungPasst(_)
                | Message::KiAenderungZuruecknehmen(_)
                | Message::KiZuruecknehmenFragen(_)
                | Message::KiZuruecknehmen { .. }
                | Message::VorschlagAnnehmen(_)
                | Message::VorschlagAblehnen(_)
        ) {
            ki::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::PersonenGehe(_)
                | Message::PersonenFilter(_)
                | Message::PersonenHaeufigAusblenden(_)
                | Message::PersonenAbschnitt(_)
                | Message::PersonenHaken { .. }
                | Message::PersonenAlleHaken(_)
                | Message::PersonenName(_)
                | Message::PersonenWiederOffen
                | Message::PersonenDieselbe
                | Message::PersonenVaterSohn
                | Message::PersonenUmdrehen
                | Message::PersonenVerschieden
                | Message::PersonenWeiter
                | Message::PersonenFokus(_)
        ) {
            personen::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::ArtWaehlen(_)
                | Message::ArtDetailWaehlen(_)
                | Message::ArtRegel { .. }
                | Message::ArtFallRegel(..)
        ) {
            pruefarten::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::OriginalUmschalten(_) | Message::QuelleOeffnen { .. }
        ) {
            return crate::original::update(self, m);
        }
        if matches!(
            m,
            Message::RegelMuster(_)
                | Message::RegelBedeutung(_)
                | Message::RegelBearbeiten(_)
                | Message::RegelAbbrechen
                | Message::RegelSpeichern
                | Message::RegelLoeschen(_)
                | Message::RegelnAnwenden
        ) {
            regeln::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::ZaehlungWaehlen(_)
                | Message::ZaehlungenZeigen
                | Message::ZaehlungenSchliessen
                | Message::ZaehlungName(_)
                | Message::ZaehlungAnlegen
                | Message::QuelleZaehlung(..)
                | Message::ZuordnungVorschlagen { .. }
                | Message::ZuordnungSetzen(..)
                | Message::VorschlaegeBestaetigen { .. }
                | Message::HausInZaehlung(..)
        ) {
            zaehlungen::update(self, m);
            return Task::none();
        }
        if let Message::Zeichnen(n) = m {
            return crate::zeichnen::update(self, n);
        }
        if matches!(
            m,
            Message::KarteImportieren
                | Message::KarteGewaehlt(_)
                | Message::KarteImpName(_)
                | Message::KarteImpJahr(_)
                | Message::KarteImpHerkunft(_)
                | Message::KarteImpZaehlung(_)
                | Message::KarteImpImportieren
                | Message::KarteImpAbbrechen
                | Message::KarteImpFertig
                | Message::PlanWaehlen(_)
                | Message::KarteZoom { .. }
                | Message::KarteVerschieben(_)
                | Message::KarteGanz
                | Message::KarteSchweben(_)
                | Message::KarteKlick(_)
                | Message::KarteGrundstueck(_)
                | Message::KarteHaus(_)
                | Message::KarteStelle(_)
                | Message::KarteHausZu
                | Message::KarteHausGross
                | Message::KarteZeigen(_)
                | Message::KarteNummer(_)
                | Message::KarteZuordnen
                | Message::KarteAuswahlWeg
                | Message::KarteSetzen(_)
                | Message::KarteSetzenBei(_)
                | Message::KarteSetzenEnde
                | Message::KarteAnwaehlen(_)
                | Message::KarteWegnehmen
        ) {
            if matches!(m, Message::KarteGewaehlt(Some(_))) {
                self.datei_offen = false;
            }
            return karte::update(self, m);
        }
        if let Message::FokusWeiter(vor) = m {
            return if vor {
                iced::widget::operation::focus_next()
            } else {
                iced::widget::operation::focus_previous()
            };
        }
        if matches!(
            m,
            Message::QuelleNeu
                | Message::QuelleWaehlen(_)
                | Message::QuelleBearbeiten
                | Message::QuelleFeld(..)
                | Message::QuelleSpeichern
                | Message::QuelleAbbrechen
                | Message::QuelleAbschrift(_)
                | Message::FundstellenFilter(_)
        ) {
            quellen::update(self, m);
            return Task::none();
        }
        if matches!(
            m,
            Message::PruefenQuelle(_)
                | Message::PruefenGehe(_)
                | Message::PruefenWeiter
                | Message::PruefenZurueck
                | Message::GrundWeiter
                | Message::GrundZurueck
                | Message::AlsGeprueft
                | Message::NameFeld { .. }
                | Message::NameSpeichern(_)
                | Message::Vertauschen(_)
        ) {
            pruefen::update(self, m);
            return Task::none();
        }
        match m {
            Message::Rueckgaengig | Message::Wiederholen => {
                // beim Zeichnen nimmt Strg+Z nur den letzten Punkt weg
                if let Some(p) = self
                    .projekt_mut()
                    .filter(|p| p.workspace == Workspace::Karte && p.zeichnen.zeichnet())
                {
                    if matches!(m, Message::Rueckgaengig) {
                        p.zeichnen.punkt_zurueck();
                    }
                    return Task::none();
                }
                // beim Tippen soll Strg+Z keine gespeicherte Änderung zurücknehmen
                if self
                    .projekt()
                    .is_some_and(|p| p.erfassung.is_some() || p.quelle_entwurf.is_some())
                {
                    self.melden(
                        tr!("Rückgängig wirkt auf gespeicherte Änderungen. Bitte erst speichern oder abbrechen.", "Undo works on saved changes. Please save or cancel first."),
                        false,
                    );
                    return Task::none();
                }
                let zurueck = matches!(m, Message::Rueckgaengig);
                match self.projekt_mut().and_then(|p| p.schritt(zurueck)) {
                    Some(Ok(was)) => {
                        let wort = if zurueck {
                            tr!("Rückgängig", "Undone")
                        } else {
                            tr!("Wiederholt", "Redone")
                        };
                        self.melden(format!("{wort}: {was}"), false);
                    }
                    Some(Err(e)) => self.melden(e, true),
                    None => {}
                }
            }
            Message::SpracheGewaehlt(wahl) => {
                self.aktualisierung.einstellungen.sprache = wahl;
                self.sprache_anwenden();
                self.einstellungen_speichern();
                if let Some(grund) = &self.aktualisierung.kaputt {
                    let text = trf!(
                        "Die Sprache gilt nur bis zum Beenden: Die Einstellungen (einstellungen.json) sind nicht lesbar ({grund}).",
                        "The language only applies until you quit: the settings (einstellungen.json) cannot be read ({grund})."
                    );
                    self.melden(text, true);
                }
            }
            Message::EinstellungenZeigen => self.dialog = Some(Dialog::Einstellungen),
            Message::KiEinstellungenZeigen
            | Message::KiVerbinden(..)
            | Message::KiEintragKopieren
            | Message::KiNeueProjekte(_)
            | Message::KiAustauschOeffnen => return einstellungsfenster::ki_update(self, m),
            Message::TastenkuerzelZeigen => self.dialog = Some(Dialog::Tastenkuerzel),
            Message::DialogSchliessen => self.dialog = None,
            Message::FensterOffen(id) => {
                menueleiste::einrichten();
                return self.fenster_offen(id);
            }
            Message::AktivenTabSchliessen => {
                if matches!(self.tabs.get(self.aktiv), Some(Tab::Projekt(_))) {
                    return self.verarbeiten(Message::TabSchliessen(self.aktiv));
                }
            }
            Message::TabWaehlen(i) => self.tab_waehlen(i),
            Message::TabSchliessen(i) => {
                if i > 0 && i < self.tabs.len() {
                    self.tabs.remove(i);
                    self.letztes_projekt = (1..self.tabs.len()).last();
                    self.aktiv = if self.aktiv >= i {
                        self.aktiv.saturating_sub(1)
                    } else {
                        self.aktiv
                    };
                    if self.aktiv == 0
                        && let Some(l) = self.letztes_projekt
                    {
                        self.aktiv = l;
                    }
                }
            }
            Message::DateiAnsicht => self.datei_offen = self.projekt().is_some(),
            Message::ZurueckZumProjekt => self.datei_offen = false,
            Message::MenueUmschalten(menue) => {
                self.menue = if self.menue == Some(menue) {
                    None
                } else {
                    Some(menue)
                };
            }
            Message::MenueSchliessen if self.aktualisierung.dialog => {
                self.aktualisierung.dialog = false;
            }
            Message::MenueSchliessen if self.dialog.is_some() => self.dialog = None,
            Message::MenueSchliessen if self.lage.menue_zu() => {}
            Message::MenueSchliessen => {
                let nichts_offen = self.menue.is_none() && !self.datei_offen;
                if self.menue.is_none() {
                    self.datei_offen = false;
                }
                if let Some(p) = self.projekt_mut() {
                    let sonst = p.karte_setzen.take().is_some() || !p.treffer.is_empty();
                    p.treffer.clear();
                    if nichts_offen && !sonst && p.workspace == Workspace::Karte {
                        if p.haus_neben_der_karte().is_none() {
                            p.zeichnen.abbrechen();
                        } else if p.auswahl.take().is_none() {
                            // erst die Herkunft, dann das Haus
                            p.karte_haus = false;
                        }
                    }
                }
            }
            Message::MeldungSchliessen => self.meldung = None,
            Message::WorkspaceWaehlen(w) => {
                let mut fehler = None;
                if let Some(p) = self.projekt_mut() {
                    p.workspace = w;
                    p.zaehlungen_offen = false;
                    let laden = w == Workspace::Pruefen
                        && p.pruef_art == PruefArt::Personen
                        && !p.personen_geladen;
                    if laden {
                        fehler = p.personen_laden().err();
                    }
                    if w == Workspace::Haeuser && p.auswahl.is_some() {
                        fehler = fehler.or(p.herkunft_laden().err());
                    }
                }
                if let Some(e) = fehler {
                    self.melden(e.to_string(), true);
                }
            }
            Message::Suche(text) => {
                if let Some(p) = self.projekt_mut() {
                    p.treffer = p.projekt.suchen_ueberall(&text, 8).unwrap_or_default();
                    p.suche = text;
                }
            }
            Message::SucheAbschicken => {
                let erster = self.projekt().and_then(|p| p.treffer.first());
                if let Some(m) = erster.map(shell::treffer_oeffnen) {
                    return self.update(m);
                }
            }
            Message::TrefferOeffnen(nr) => {
                if let Some(p) = self.projekt_mut() {
                    p.suche.clear();
                    p.treffer.clear();
                }
                self.haus_oeffnen(&nr);
            }
            Message::TrefferStelle(id) => {
                if let Some(p) = self.projekt_mut() {
                    p.suche.clear();
                    p.treffer.clear();
                }
                return crate::taetigkeit::springen(
                    self,
                    &crate::taetigkeit::Stelle::Fundstelle(id),
                );
            }
            Message::HausOeffnen(nr) => self.haus_oeffnen(&nr),
            Message::AlleHaeuser => {
                if let Some(p) = self.projekt_mut() {
                    p.workspace = Workspace::Haeuser;
                    p.haus = None;
                    p.auswahl = None;
                }
            }
            Message::FilterPruefen(an) => {
                if let Some(p) = self.projekt_mut() {
                    p.nur_pruefen = an;
                }
            }
            Message::NennungWaehlen(ereignis) => {
                let fehler = self.projekt_mut().and_then(|p| {
                    p.auswahl = Some(ereignis);
                    p.herkunft_laden().err()
                });
                if let Some(e) = fehler {
                    self.melden(e.to_string(), true);
                }
            }
            Message::HerkunftSchliessen => {
                if let Some(p) = self.projekt_mut() {
                    p.auswahl = None;
                }
            }
            Message::FolgeAnsichtWaehlen(ansicht) => {
                if let Some(p) = self.projekt_mut() {
                    p.folge_ansicht = ansicht;
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// Öffnet ein Haus im Workspace Häuser.
    pub fn haus_oeffnen(&mut self, nr: &str) {
        let Some(p) = self.projekt_mut() else { return };
        let ansicht = match p.zaehlung {
            Some(z) => p.projekt.haus_ansicht_in(z, nr),
            None => p.projekt.haus_ansicht(nr),
        };
        match ansicht {
            Ok(Some(h)) => {
                p.workspace = Workspace::Haeuser;
                p.zaehlungen_offen = false;
                p.haus = Some(h);
                p.auswahl = None;
            }
            Ok(None) => self.melden(
                trf!(
                    "Ein Haus „{nr}“ gibt es in diesem Projekt nicht.",
                    "There is no house “{nr}” in this project."
                ),
                true,
            ),
            Err(e) => self.melden(e.to_string(), true),
        }
    }

    pub fn abo(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(taste),
            event::listen_with(fenster_ereignis),
            iced::window::open_events().map(Message::FensterOffen),
            iced::window::close_requests().map(Message::FensterSchliessen),
            menueleiste::abo(),
            if self.tabs.iter().any(|t| matches!(t, Tab::Projekt(_))) {
                Subscription::run(fremd_takt)
            } else {
                Subscription::none()
            },
        ])
    }

    pub fn view(&self) -> Element<'_, Message> {
        let mut spalte = column![titel::ansicht(self)];
        if let Some(p) = self.projekt()
            && !self.datei_offen
        {
            spalte = spalte.push(shell::werkzeugleiste(p));
        }
        if let Some(m) = &self.meldung {
            spalte = spalte.push(shell::meldung(m));
        }
        let inhalt: Element<'_, Message> = match self.tabs.get(self.aktiv) {
            Some(Tab::Projekt(p)) if !self.datei_offen => shell::workspace(self, p),
            _ => start::datei_ansicht(self),
        };
        spalte = spalte.push(container(inhalt).width(Length::Fill).height(Length::Fill));
        let basis = container(spalte)
            .style(stil::grund)
            .width(Length::Fill)
            .height(Length::Fill);
        if self.aktualisierung.dialog {
            return stack![basis, aktualisierung::dialog(self)].into();
        }
        if let Some(d) = self.dialog {
            let dialog = match d {
                Dialog::Einstellungen => einstellungsfenster::dialog(self),
                Dialog::Ki => einstellungsfenster::ki(self),
                Dialog::Tastenkuerzel => hilfe::dialog(),
            };
            return stack![basis, dialog].into();
        }
        if self.menue.is_none()
            && !self.datei_offen
            && let Some(p) = self.projekt()
            && !p.treffer.is_empty()
        {
            return stack![basis, shell::treffer_overlay(p)].into();
        }
        match self.menue {
            Some(menue) => stack![
                basis,
                mouse_area(
                    container(ui::abstand::<Message>(0.0))
                        .width(Length::Fill)
                        .height(Length::Fill)
                )
                .on_press(Message::MenueSchliessen),
                shell::menue_overlay(self, menue),
            ]
            .into(),
            None => basis.into(),
        }
    }
}

/// Alle zwei Sekunden `FremdPruefen`. Der Faden endet mit dem Abo.
fn fremd_takt() -> impl iced::futures::Stream<Item = Message> {
    let (mut tx, rx) = iced::futures::channel::mpsc::channel(1);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            // voll heißt: die Oberfläche ist beschäftigt, der nächste Takt genügt
            if tx
                .try_send(Message::FremdPruefen)
                .is_err_and(|e| e.is_disconnected())
            {
                return;
            }
        }
    });
    rx
}

/// Größe beim Öffnen und bei Änderung, Lage und Skalierung der Fenster.
fn fenster_ereignis(
    ereignis: Event,
    _status: event::Status,
    id: iced::window::Id,
) -> Option<Message> {
    use crate::anordnung::FensterArt;
    use iced::window::Event as F;
    let art = match ereignis {
        Event::Window(F::Opened { size, .. } | F::Resized(size)) => FensterArt::Groesse(size),
        Event::Window(F::Rescaled(f)) => FensterArt::Skalierung(f),
        Event::Window(F::Moved(p)) => FensterArt::Ort(p),
        _ => return None,
    };
    Some(Message::Fenster(id, art))
}

/// Tastenkürzel, aufgeführt in [`hilfe::KUERZEL`].
fn taste(ereignis: Event, status: event::Status, _fenster: iced::window::Id) -> Option<Message> {
    let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ereignis else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::MenueSchliessen),
        // in einem Textfeld gehören diese Tasten dem Feld
        keyboard::Key::Named(keyboard::key::Named::Delete | keyboard::key::Named::Backspace)
            if status == event::Status::Ignored =>
        {
            Some(crate::zeichnen::Nachricht::EckeLoeschen.into())
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) if status == event::Status::Ignored => {
            Some(crate::zeichnen::Nachricht::Fertig.into())
        }
        keyboard::Key::Named(keyboard::key::Named::Tab) => {
            Some(Message::FokusWeiter(!modifiers.shift()))
        }
        // diese Kürzel gehören dann der Menüleiste von macOS
        keyboard::Key::Character(_) if modifiers.command() && menueleiste::aktiv() => None,
        keyboard::Key::Character(c) if modifiers.command() => match c {
            "1" => Some(Message::WorkspaceWaehlen(Workspace::Haeuser)),
            "2" => Some(Message::WorkspaceWaehlen(Workspace::Karte)),
            "3" => Some(Message::WorkspaceWaehlen(Workspace::Quellen)),
            "4" => Some(Message::WorkspaceWaehlen(Workspace::Pruefen)),
            "z" if modifiers.shift() => Some(Message::Wiederholen),
            "z" | "Z" if !modifiers.shift() => Some(Message::Rueckgaengig),
            "Z" | "y" => Some(Message::Wiederholen),
            "n" => Some(Message::NeuesProjekt),
            "o" => Some(Message::Oeffnen),
            "w" => Some(Message::AktivenTabSchliessen),
            "," => Some(Message::EinstellungenZeigen),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::{StreamExt, executor::block_on};

    #[test]
    fn takt_kommt_wieder() {
        let mut takt = Box::pin(fremd_takt());
        for _ in 0..2 {
            assert!(matches!(block_on(takt.next()), Some(Message::FremdPruefen)));
        }
    }
}
