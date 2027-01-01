//! Startpunkt der Desktop-App.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hausgeschichte_app::{app::App, stil};

fn main() -> iced::Result {
    // Nur die Fassung nennen, ohne Fenster: So prüfen die CI und die Aktualisierung ein Programm.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("Hausgeschichte {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // Ohne Fenster: Auskunft für KI-Programme (siehe `mcp`).
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        #[cfg(windows)]
        laeuft_anzeigen("Hausgeschichte-ki-laeuft\0");
        let q = hausgeschichte_app::mcp::Quellen {
            zuletzt: hausgeschichte_app::zuletzt::standard_datei(),
            beispiel: hausgeschichte_app::beispiel::ordner(),
            systemsprache: Some(sprache::Sprache::aus_kennung(
                &sys_locale::get_locale().unwrap_or_default(),
            )),
            ..Default::default()
        };
        if let Err(e) =
            hausgeschichte_app::mcp::dienen(&q, std::io::stdin().lock(), std::io::stdout())
        {
            eprintln!("Hausgeschichte: {e}");
        }
        return Ok(());
    }
    #[cfg(windows)]
    laeuft_anzeigen("Hausgeschichte-laeuft\0");
    // Kein `application`: Bereiche können eigene Fenster haben (siehe `anordnung`).
    let mut programm = iced::daemon(App::starten, App::update, App::ansicht_von)
        .title(App::titel_von)
        .subscription(App::abo)
        .default_font(stil::SANS);
    for schrift in stil::SCHRIFTEN {
        programm = programm.font(schrift);
    }
    programm.run()
}

/// Meldet Windows unter einem festen Namen, dass Hausgeschichte läuft, bis das Programm endet.
/// Installation und Deinstallation (`AppMutex` in `packaging/windows/hausgeschichte.iss`)
/// warten darauf bzw. bitten darum, es erst zu schließen. Für KI-Programme gilt ein eigener
/// Name: Sie halten eine neue Fassung nicht auf.
#[cfg(windows)]
fn laeuft_anzeigen(name: &str) {
    let name: Vec<u16> = name.encode_utf16().collect();
    // SAFETY: `name` endet mit 0 und lebt über den Aufruf. Das Handle bleibt absichtlich
    // offen; Windows schließt es mit dem Programm. Ein Fehler ist hier ohne Folgen.
    unsafe {
        windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    }
}
