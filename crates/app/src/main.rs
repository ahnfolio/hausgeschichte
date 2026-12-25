//! Startpunkt der Desktop-App.

// Unter Windows ohne zusätzliches Konsolenfenster starten (nur im Release-Build).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hausgeschichte_app::{app::App, stil};

fn main() -> iced::Result {
    let mut programm = iced::application(App::neu, App::update, App::view)
        .title(App::titel)
        .subscription(App::abo)
        .default_font(stil::SANS)
        .window_size((1440.0, 900.0));
    for schrift in stil::SCHRIFTEN {
        programm = programm.font(schrift);
    }
    programm.run()
}
