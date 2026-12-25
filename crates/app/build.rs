//! Windows: Symbol und Versionsangaben ins Programm einbauen (Startmenü, Taskleiste,
//! Eigenschaften der Datei). Auf den anderen Systemen gibt es nichts zu tun.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../packaging/windows/hausgeschichte.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../packaging/windows/hausgeschichte.ico")
            .set("ProductName", "Hausgeschichte")
            .set("FileDescription", "Hausgeschichte")
            .compile()
            .expect("Symbol und Versionsangaben einbauen");
    }
}
