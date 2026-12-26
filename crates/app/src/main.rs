//! Startpunkt der Desktop-App.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hausgeschichte_app::{app::App, stil};

/// Symbol des Fensters (Windows, Linux); unter macOS kommt es aus der App.
const SYMBOL: &[u8] = include_bytes!("../../../packaging/linux/hausgeschichte.png");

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
    let mut programm = iced::application(App::neu, App::update, App::view)
        .title(App::titel)
        .subscription(App::abo)
        .default_font(stil::SANS)
        .window(iced::window::Settings {
            size: iced::Size::new(1440.0, 900.0),
            min_size: Some(iced::Size::new(800.0, 560.0)),
            icon: iced::window::icon::from_file_data(SYMBOL, None).ok(),
            // Gleicher Name wie die `.desktop`-Datei: So findet der Schreibtisch das Symbol.
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "io.github.joberndo.hausgeschichte".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        // Erst `Message::Beenden`: Ein laufender Download hört dann auf.
        .exit_on_close_request(false);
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
