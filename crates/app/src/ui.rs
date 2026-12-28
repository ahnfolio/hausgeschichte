//! Kleine Bausteine aus [`gestalt`] und Hinweise, die mehrere Ansichten zeigen.

pub use gestalt::ui::*;
pub use gestalt::{hinweis, info, pfad};

/// Woran man bei einer Nennung aus dem Lesepult zweifeln darf.
pub fn lesepult_hinweise(
    haus_vermutet: bool,
    namenshilfe: bool,
    nach_regel: bool,
) -> Vec<&'static str> {
    [
        (
            haus_vermutet,
            tr!(
                "Hausnummer im Lesepult erschlossen, nicht im Eintrag",
                "House number inferred in Lesepult, not in the entry"
            ),
        ),
        (
            namenshilfe,
            tr!(
                "Name mit Hilfe dieser Projektdatei gelesen, kein eigener Beleg",
                "Name read with the help of this project file, not independent evidence"
            ),
        ),
        (
            nach_regel,
            tr!(
                "im Lesepult nur nach Regel zugeordnet",
                "assigned in Lesepult by rule only"
            ),
        ),
    ]
    .into_iter()
    .filter_map(|(gilt, text)| gilt.then_some(text))
    .collect()
}
