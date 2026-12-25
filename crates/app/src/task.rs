//! Blockierende Arbeit (Netz, große Dateien) außerhalb des Oberflächen-Threads.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};

use iced::futures::channel::oneshot;

/// Führt `arbeit` auf einem eigenen Thread aus. Stürzt sie ab, liefert die Zukunft einen
/// Fehler, statt nie zu enden.
pub fn blockierend<T: Send + 'static>(
    arbeit: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl Future<Output = Result<T, String>> {
    let (sender, empfaenger) = oneshot::channel();
    let gestartet = std::thread::Builder::new()
        .name("hausgeschichte-arbeit".into())
        .spawn(move || {
            let ergebnis = catch_unwind(AssertUnwindSafe(arbeit))
                .unwrap_or_else(|_| Err("Die Arbeit im Hintergrund ist abgestürzt.".into()));
            let _ = sender.send(ergebnis);
        });
    async move {
        gestartet.map_err(|e| format!("Arbeits-Thread nicht gestartet: {e}"))?;
        empfaenger
            .await
            .unwrap_or_else(|_| Err("Arbeit im Hintergrund abgebrochen".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::blockierend;
    use iced::futures::executor::block_on;

    #[test]
    fn ergebnis_fehler_und_absturz() {
        let hier = std::thread::current().id();
        let dort = block_on(blockierend(|| Ok(std::thread::current().id()))).unwrap();
        assert_ne!(hier, dort);
        assert_eq!(
            block_on(blockierend(|| Err::<(), _>("x".into()))),
            Err("x".into())
        );
        let r = block_on(blockierend(|| -> Result<(), String> { panic!("Test") }));
        assert!(r.unwrap_err().contains("abgestürzt"));
    }
}
