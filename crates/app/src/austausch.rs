//! Der Ordner „Austausch“: Nur hier liest und schreibt eine KI Dateien. Der Nutzer legt hinein,
//! was sie einlesen soll, und findet hier, was sie ausgibt. Andere Orte erreicht sie nicht.

use std::io::Write;
use std::path::{Path, PathBuf};

const NAME: &str = "Austausch";

/// Der Ordner neben den Projekten (`basis` wie [`crate::beispiel::ordner`]); wird angelegt.
pub(crate) fn ordner(basis: &[PathBuf]) -> Result<PathBuf, String> {
    let alle: Vec<PathBuf> = basis.iter().map(|b| b.join(NAME)).collect();
    if let Some(da) = alle.iter().find(|o| o.is_dir()) {
        return Ok(da.clone());
    }
    let mut grund = tr!("Es gibt keinen Ordner dafür.", "There is no folder for it.").to_owned();
    for o in alle {
        match std::fs::create_dir_all(&o) {
            Ok(()) => return Ok(o),
            Err(e) => grund = e.to_string(),
        }
    }
    Err(trf!(
        "Der Ordner „Austausch“ ließ sich nicht anlegen: {grund}",
        "The “Austausch” folder could not be created: {grund}"
    ))
}

/// Die Dateien darin, nach Namen; Verstecktes und Verweise nach draußen zählen nicht.
pub(crate) fn dateien(ordner: &Path) -> Vec<(String, PathBuf)> {
    let Ok(l) = std::fs::read_dir(ordner) else {
        return Vec::new();
    };
    let mut aus: Vec<(String, PathBuf)> = l
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| !n.starts_with(['.', '~']))
        .collect();
    aus.sort();
    aus
}

/// Eine Datei, die darin liegt. Ein Name mit Pfad passt auf keine.
pub(crate) fn datei(ordner: &Path, name: &str) -> Result<PathBuf, String> {
    dateien(ordner)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, p)| p)
        .ok_or_else(|| {
            trf!(
                "Keine Datei „{name}“ im Ordner „Austausch“. Die vorhandenen nennt austausch_auflisten.", "No file “{name}” in the “Austausch” folder. austausch_auflisten lists the available ones."
            )
        })
}

/// Ein Name, der auf jedem System als Datei geht; `None`, wenn nichts übrig bleibt.
pub(crate) fn dateiname(text: &str) -> Option<String> {
    let n: String = text
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(80)
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = n.trim_matches(['.', ' ', '~']).to_owned();
    // Namen, unter denen Windows Geräte versteht
    let geraet = ["con", "prn", "aux", "nul"].contains(&n.to_lowercase().as_str())
        || (n.len() == 4
            && ["com", "lpt"].contains(&n.get(..3).unwrap_or_default().to_lowercase().as_str()));
    (!n.is_empty() && !geraet).then_some(n)
}

/// Schreibt eine neue Datei; gibt es den Namen schon, kommt eine Zahl dahinter.
pub(crate) fn ablegen(
    ordner: &Path,
    stamm: &str,
    endung: &str,
    inhalt: &[u8],
) -> Result<String, String> {
    for n in 1..1000 {
        let name = match n {
            1 => format!("{stamm}.{endung}"),
            n => format!("{stamm} {n}.{endung}"),
        };
        let pfad = ordner.join(&name);
        match std::fs::File::create_new(&pfad) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(inhalt).and_then(|()| f.sync_all()) {
                    drop(f);
                    let _ = std::fs::remove_file(&pfad);
                    return Err(e.to_string());
                }
                return Ok(name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(tr!(
        "Im Ordner „Austausch“ gibt es schon zu viele Dateien dieses Namens.",
        "There are already too many files of this name in the “Austausch” folder."
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namen_und_grenzen() {
        assert_eq!(
            dateiname("Ober/Dorf: 1820 ").as_deref(),
            Some("Ober Dorf 1820")
        );
        assert_eq!(dateiname("..\\..").as_deref(), None);
        assert_eq!(dateiname("CON"), None);
        assert_eq!(dateiname("lpt1"), None);
        let dir = tempfile::tempdir().unwrap();
        let o = ordner(&[dir.path().join("H")]).unwrap();
        assert!(o.ends_with("H/Austausch"));
        assert_eq!(ablegen(&o, "a", "json", b"1").unwrap(), "a.json");
        assert_eq!(ablegen(&o, "a", "json", b"2").unwrap(), "a 2.json");
        assert_eq!(std::fs::read(o.join("a.json")).unwrap(), b"1");
        std::fs::write(dir.path().join("geheim"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("geheim"), o.join("verweis")).unwrap();
        for n in ["verweis", "../../geheim", "", "fehlt"] {
            datei(&o, n).unwrap_err();
        }
        assert!(datei(&o, "a.json").is_ok());
    }
}
