//! Automatische Aktualisierung: Knopf, Dialog, Einstellung und Einbau. Nichts hier geht ins Netz.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hausgeschichte_app::aktualisierung::einbau::{Art, Einbau, Sperre};
use hausgeschichte_app::aktualisierung::einstellungen::{Fassung, laden};
use hausgeschichte_app::aktualisierung::{AktualisierungNachricht as N, EIGENE, Phase, quelle};
use hausgeschichte_app::app::{App, Menue, Message};
use iced::Task;
use iced_test::simulator;

const NEU: &str = "99.1.0";

fn leere_app() -> (tempfile::TempDir, App) {
    let d = tempfile::tempdir().unwrap();
    let app = App::mit_zuletzt(Some(d.path().join("zuletzt.json")));
    (d, app)
}

fn fassung(version: &str) -> Fassung {
    let datei = quelle::DATEI.expect("System mit fertiger Fassung");
    Fassung {
        version: version.into(),
        seite: format!("{}/tag/v{version}", quelle::SEITE),
        url: format!("{}/download/v{version}/{datei}", quelle::SEITE),
        sha256: "a1".repeat(32),
        groesse: 46_100_000,
    }
}

fn an(app: &mut App, n: N) {
    let _ = app.update(Message::Aktualisierung(n));
}

fn gefunden(app: &mut App, wunsch: bool, ergebnis: Result<Option<Fassung>, String>) {
    an(app, N::Gefunden { wunsch, ergebnis });
}

fn sichtbar(app: &App, text: &str) -> bool {
    simulator(app.view()).find(text).is_ok()
}

fn klick(app: &App, text: &str) -> Vec<Message> {
    let mut ui = simulator(app.view());
    ui.click(text).unwrap_or_else(|_| panic!("„{text}“ fehlt"));
    ui.into_messages().collect()
}

fn meldung(app: &App) -> &str {
    app.meldung.as_ref().map_or("", |m| &m.text)
}

fn tag(app: &mut App, tag: &str) {
    app.aktualisierung.heute = Some(tag.into());
}

fn laedt(app: &mut App) -> Arc<AtomicBool> {
    let abbrechen = Arc::new(AtomicBool::new(false));
    app.aktualisierung.phase = Phase::Laedt {
        bytes: 0,
        abbrechen: abbrechen.clone(),
    };
    abbrechen
}

fn mit_fund() -> (tempfile::TempDir, App) {
    let (d, mut app) = leere_app();
    app.aktualisierung.einstellungen.aktualisierung.gefunden = Some(fassung(NEU));
    (d, app)
}

/// Führt `task` aus; `true`, wenn sich das Programm dabei beenden will.
fn beendet(app: &mut App, task: Task<Message>) -> bool {
    use iced::futures::{StreamExt, executor::block_on};
    let mut exit = false;
    let mut offen = vec![task];
    while let Some(t) = offen.pop() {
        let Some(strom) = iced_runtime::task::into_stream(t) else {
            continue;
        };
        for a in block_on(strom.collect::<Vec<_>>()) {
            match a {
                iced_runtime::Action::Output(m) => offen.push(app.update(m)),
                iced_runtime::Action::Exit => exit = true,
                _ => {}
            }
        }
    }
    exit
}

/// Einbau einer Datei `neu` über `ziel` in `ordner`.
fn einbau(ordner: &Path) -> Einbau {
    let (neu, ziel) = (ordner.join("neu"), ordner.join("ziel"));
    std::fs::write(&ziel, "alt").unwrap();
    std::fs::write(&neu, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&neu, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    Einbau {
        version: NEU.into(),
        art: Art::Tausch { neu, ziel },
        ablage: ordner.to_path_buf(),
        sperre: Sperre::nehmen(ordner).unwrap().unwrap(),
    }
}

fn inhalt(ordner: &Path) -> String {
    std::fs::read_to_string(ordner.join("ziel")).unwrap()
}

#[test]
fn fund_zeigt_nur_den_knopf() {
    let (dir, mut app) = leere_app();
    tag(&mut app, "2026-12-25");
    assert!(app.aktualisierung.faellig());
    assert!(!sichtbar(&app, "Neue Fassung"));
    gefunden(&mut app, false, Ok(Some(fassung(NEU))));
    assert!(!app.aktualisierung.dialog && app.meldung.is_none());

    let n = klick(&app, "Neue Fassung");
    assert!(
        matches!(n.as_slice(), [Message::Aktualisierung(N::Zeigen)]),
        "{n:?}"
    );
    an(&mut app, N::Zeigen);
    for t in [
        format!("Hausgeschichte {NEU} ist da").as_str(),
        format!("Du hast {EIGENE}.").as_str(),
        "Hausgeschichte schließt sich kurz und startet neu; deine Projekte sind gespeichert. Dafür werden 47 MB geladen.",
        "Was ist neu?",
        "Später",
        "Jetzt aktualisieren",
    ] {
        assert!(sichtbar(&app, t), "{t}");
    }
    let _ = app.update(Message::MenueSchliessen);
    assert!(!app.aktualisierung.dialog, "Esc schließt den Dialog");

    // Am selben Tag nicht noch einmal nachsehen; der Fund bleibt auch nach einem Neustart.
    assert!(!app.aktualisierung.faellig());
    let mut neu = App::mit_zuletzt(Some(dir.path().join("zuletzt.json")));
    tag(&mut neu, "2026-12-25");
    assert!(!neu.aktualisierung.faellig());
    assert_eq!(neu.aktualisierung.angebot().unwrap().version, NEU);
    tag(&mut neu, "2026-12-26");
    assert!(neu.aktualisierung.faellig());
}

#[test]
fn spaeter_bis_morgen() {
    let (_d, mut app) = mit_fund();
    tag(&mut app, "2026-12-25");
    an(&mut app, N::Zeigen);
    an(&mut app, N::Spaeter);
    assert!(!app.aktualisierung.dialog);
    assert!(app.aktualisierung.angebot().is_none());
    tag(&mut app, "2026-12-26");
    assert!(app.aktualisierung.angebot().is_some());
}

#[test]
fn hilfe_menue_sucht_und_schaltet() {
    let (dir, mut app) = leere_app();
    app.menue = Some(Menue::Hilfe);
    assert!(
        klick(&app, "Nach neuer Fassung suchen")
            .iter()
            .any(|m| matches!(m, Message::Aktualisierung(N::Suchen)))
    );
    for m in klick(&app, "Beim Start nachsehen: an") {
        let _ = app.update(m);
    }
    assert!(!app.aktualisierung.faellig());
    let e = laden(&dir.path().join("einstellungen.json")).unwrap();
    assert!(!e.aktualisierung.suchen);
    app.menue = Some(Menue::Hilfe);
    assert!(sichtbar(&app, "Beim Start nachsehen: aus"));
}

/// Eine Antwort im Hintergrund klappt kein Menü zu.
#[test]
fn hintergrund_laesst_das_menue_offen() {
    let (_d, mut app) = leere_app();
    app.menue = Some(Menue::Hilfe);
    gefunden(&mut app, false, Ok(None));
    assert_eq!(app.menue, Some(Menue::Hilfe));
}

#[test]
fn kaputte_einstellungen_bleiben_liegen() {
    let dir = tempfile::tempdir().unwrap();
    let datei = dir.path().join("einstellungen.json");
    std::fs::write(&datei, "{kaputt").unwrap();
    let mut app = App::mit_zuletzt(Some(dir.path().join("zuletzt.json")));
    assert!(!app.aktualisierung.faellig());
    an(&mut app, N::BeimStartUmschalten);
    assert!(app.meldung.as_ref().unwrap().fehler);
    gefunden(&mut app, true, Ok(None));
    assert_eq!(std::fs::read_to_string(&datei).unwrap(), "{kaputt");
}

#[test]
fn nur_neuere_und_eigene_quelle() {
    let (_d, mut app) = leere_app();
    let fremd = Fassung {
        url: "https://example.org/Hausgeschichte-Setup.exe".into(),
        ..fassung(NEU)
    };
    for f in [fassung(EIGENE), fassung("0.0.1"), fremd] {
        // auch von der Platte (inzwischen eingebaut, oder verändert)
        app.aktualisierung.einstellungen.aktualisierung.gefunden = Some(f.clone());
        assert!(app.aktualisierung.angebot().is_none(), "{f:?}");
    }
}

#[test]
fn auf_wunsch_gibt_es_eine_antwort() {
    let (_d, mut app) = leere_app();
    gefunden(&mut app, false, Err("kein Netz".into()));
    assert!(app.meldung.is_none(), "beim Start still");
    assert!(app.aktualisierung.faellig(), "beim nächsten Start wieder");
    gefunden(&mut app, true, Err("kein Netz".into()));
    assert!(app.meldung.as_ref().unwrap().fehler);
    let n = klick(&app, "Zur Download-Seite");
    assert!(matches!(n.as_slice(), [Message::Aktualisierung(N::Seite)]));
    for f in [None, Some(fassung(EIGENE))] {
        gefunden(&mut app, true, Ok(f));
        assert_eq!(
            meldung(&app),
            format!("Hausgeschichte ist aktuell ({EIGENE}).")
        );
    }
    // Auch wenn heute schon „Später“ kam.
    an(&mut app, N::Spaeter);
    gefunden(&mut app, true, Ok(Some(fassung(NEU))));
    assert!(app.aktualisierung.dialog);
    assert!(app.aktualisierung.angebot().is_some());
}

#[test]
fn laden_abbrechen_und_fehler() {
    let (_d, mut app) = mit_fund();
    an(&mut app, N::Zeigen);
    let abbrechen = laedt(&mut app);
    an(&mut app, N::Fortschritt(12_000_000));
    assert!(sichtbar(&app, "12 von 47 MB geladen"));
    an(&mut app, N::Abbrechen);
    assert!(abbrechen.load(Ordering::Relaxed));
    assert!(!app.aktualisierung.dialog);
    an(&mut app, N::Bereit(Err("abgebrochen".into())));
    assert!(matches!(app.aktualisierung.phase, Phase::Ruhe));

    an(&mut app, N::Zeigen);
    laedt(&mut app);
    an(&mut app, N::Bereit(Err("Kein Platz.".into())));
    for t in [
        "Das hat nicht geklappt: Kein Platz.",
        "Zur Download-Seite",
        "Noch einmal versuchen",
    ] {
        assert!(sichtbar(&app, t), "{t}");
    }
}

/// Aus der Entwicklung gestartet gibt es nichts zu tauschen; das sagt der Dialog.
#[test]
fn ohne_installation_mit_grund() {
    if std::env::var_os("APPIMAGE").is_some() {
        return;
    }
    let (_d, mut app) = mit_fund();
    an(&mut app, N::Zeigen);
    let t = app.update(Message::Aktualisierung(N::Jetzt));
    assert!(!beendet(&mut app, t));
    assert!(
        matches!(&app.aktualisierung.phase, Phase::Fehler(g) if g.contains("Installation")),
        "{:?}",
        app.aktualisierung.phase
    );
}

/// Aus dem Abbild gestartet: gleich der Weg zur Download-Seite, kein vergeblicher Versuch.
#[test]
fn wo_es_nicht_geht_steht_es_sofort_da() {
    let (_d, mut app) = mit_fund();
    app.aktualisierung.ort = Some(|| Err("Zieh es erst nach „Programme“.".into()));
    an(&mut app, N::Zeigen);
    assert!(sichtbar(&app, "Zieh es erst nach „Programme“."));
    assert!(sichtbar(&app, "Zur Download-Seite"));
    assert!(!sichtbar(&app, "Jetzt aktualisieren"));
    an(&mut app, N::Jetzt);
    assert!(matches!(app.aktualisierung.phase, Phase::Unmoeglich(_)));
}

#[test]
fn nach_dem_neustart() {
    let (_d, mut app) = leere_app();
    an(&mut app, N::Neugestartet(None));
    assert!(app.meldung.is_none());
    an(&mut app, N::Neugestartet(Some(EIGENE.into())));
    assert!(meldung(&app).contains("neuesten Stand"));
    an(&mut app, N::Neugestartet(Some(NEU.into())));
    assert!(app.meldung.as_ref().unwrap().fehler);
}

/// Fertig geladen, der Dialog offen: einbauen, beenden. Ist er zu, wartet es.
#[cfg(unix)]
#[test]
fn fertig_baut_ein_und_beendet() {
    let d = tempfile::tempdir().unwrap();
    let (_d, mut app) = mit_fund();
    laedt(&mut app);
    let e = einbau(d.path());
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(e))));
    assert!(!beendet(&mut app, t));
    assert_eq!(inhalt(d.path()), "alt");
    an(&mut app, N::Zeigen);
    assert!(sichtbar(&app, "Jetzt neu starten"));
    let t = app.update(Message::Aktualisierung(N::Jetzt));
    assert!(beendet(&mut app, t));
    assert_eq!(inhalt(d.path()), "#!/bin/sh\n");
}

/// Eine angefangene Eingabe geht nicht verloren: Der Neustart wartet, bis sie weg ist.
#[cfg(unix)]
#[test]
fn offene_eingabe_haelt_den_neustart_auf() {
    let d = tempfile::tempdir().unwrap();
    let (dir, mut app) = mit_fund();
    let _ = app.update(Message::NeuesProjektGewaehlt(Some(
        dir.path().join("dorf.hausgeschichte"),
    )));
    let _ = app.update(Message::QuelleNeu);
    assert!(app.projekt().unwrap().quelle_entwurf.is_some());
    // Auch wenn gerade ein anderer Tab vorne ist.
    let _ = app.update(Message::TabWaehlen(0));
    an(&mut app, N::Zeigen);
    laedt(&mut app);
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(einbau(d.path())))));
    assert!(!beendet(&mut app, t));
    assert_eq!(inhalt(d.path()), "alt");
    assert_eq!(
        app.offene_eingabe(),
        Some(("die Angaben einer Quelle", "Dorf"))
    );
    assert!(sichtbar(
        &app,
        "Die neue Fassung ist geladen. Im Projekt „Dorf“ ist noch etwas offen und nicht gespeichert: die Angaben einer Quelle."
    ));
    assert!(!sichtbar(&app, "Jetzt neu starten"));
    an(&mut app, N::Zu);
    assert!(sichtbar(&app, "Neue Fassung"), "der Knopf bleibt");
    let _ = app.update(Message::TabWaehlen(1));
    app.projekt_mut().unwrap().quelle_entwurf = None;
    // auch kleine Formulare zählen
    app.projekt_mut().unwrap().regel_entwurf.muster = "modo".into();
    assert_eq!(app.offene_eingabe(), Some(("eine Zuordnungsregel", "Dorf")));
    app.projekt_mut().unwrap().regel_entwurf = Default::default();
    app.projekt_mut().unwrap().zaehlung_name = "Neu 1900".into();
    assert!(app.offene_eingabe().is_some());
    app.projekt_mut().unwrap().zaehlung_name.clear();
    an(&mut app, N::Zeigen);
    let t = app.update(Message::Aktualisierung(N::Jetzt));
    assert!(beendet(&mut app, t));
    assert_eq!(inhalt(d.path()), "#!/bin/sh\n");
}

/// Schließen beim Laden bricht den Download ab.
#[test]
fn beenden_beim_laden_bricht_ab() {
    let (_d, mut app) = leere_app();
    let abbrechen = laedt(&mut app);
    let t = app.update(Message::Beenden);
    assert!(beendet(&mut app, t));
    assert!(abbrechen.load(Ordering::Relaxed));
}

/// „Später“ oder ein gewöhnliches Schließen, wenn schon alles geladen ist: Eingebaut wird
/// nichts, und neben der alten Fassung bleibt nichts liegen.
#[test]
fn ohne_neustart_bleibt_nichts_liegen() {
    for n in [Message::Aktualisierung(N::Spaeter), Message::Beenden] {
        let d = tempfile::tempdir().unwrap();
        let (_d, mut app) = mit_fund();
        app.aktualisierung.phase = Phase::Bereit(einbau(d.path()));
        let _ = app.update(n);
        assert!(!d.path().join("neu").exists());
        assert_eq!(inhalt(d.path()), "alt");
    }
}

/// Der Tausch geht nicht: Hausgeschichte bleibt offen und sagt es.
#[test]
fn einbau_scheitert() {
    let d = tempfile::tempdir().unwrap();
    let (_d, mut app) = mit_fund();
    an(&mut app, N::Zeigen);
    laedt(&mut app);
    let e = einbau(d.path());
    std::fs::remove_file(d.path().join("neu")).unwrap();
    let t = app.update(Message::Aktualisierung(N::Bereit(Ok(e))));
    assert!(!beendet(&mut app, t));
    assert!(matches!(app.aktualisierung.phase, Phase::Fehler(_)));
    assert!(app.aktualisierung.dialog);
    assert_eq!(inhalt(d.path()), "alt");
}
