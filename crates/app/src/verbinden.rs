//! „KI verbinden“: trägt Hausgeschichte in die Konfiguration bekannter KI-Programme ein. Vorher
//! kommt eine Kopie der Datei daneben; was sonst darin steht, bleibt.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::aktualisierung::einbau;
use crate::austausch;

const NAME: &str = "hausgeschichte";

/// Ordner des Nutzers, in denen die Programme ihre Konfiguration haben.
#[derive(Debug, Clone, Default)]
pub struct Orte {
    pub daheim: Option<PathBuf>,
    /// macOS „Application Support“, Windows `%APPDATA%`, Linux `~/.config`
    pub einstellungen: Option<PathBuf>,
    /// Windows `%LOCALAPPDATA%`
    pub lokal: Option<PathBuf>,
}

impl Orte {
    pub fn dieses_rechners() -> Orte {
        Orte {
            daheim: dirs::home_dir(),
            einstellungen: dirs::config_dir(),
            lokal: dirs::data_local_dir().filter(|_| cfg!(windows)),
        }
    }
}

/// Ein KI-Programm auf diesem Rechner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programm {
    pub name: &'static str,
    /// Meist eine; Claude Desktop hat unter Windows je nach Fassung eine andere.
    pub dateien: Vec<PathBuf>,
    pub verbunden: bool,
}

/// Was die Seite zeigt. In Tests ohne Orte, also leer.
#[derive(Debug, Clone, Default)]
pub struct Zustand {
    pub orte: Orte,
    pub programme: Vec<Programm>,
    /// Was nach dem Klick zu tun oder schiefgegangen ist.
    pub meldung: Option<(String, bool)>,
}

/// Die vorhandenen Programme: die, deren Ordner es gibt.
pub fn programme(o: &Orte, befehl: &Path) -> Vec<Programm> {
    let mut claude: Vec<PathBuf> = o
        .einstellungen
        .iter()
        .map(|e| e.join("Claude"))
        .filter(|d| d.is_dir())
        .collect();
    if let Some(l) = &o.lokal {
        // Die Fassung aus dem Windows-Store liest an eigenen Orten, die neueren an einem anderen
        let unter = |ordner: &str| -> Vec<PathBuf> {
            std::fs::read_dir(l.join(ordner))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.starts_with("Claude_") || n.starts_with("AnthropicPBC.Claude_")
                })
                .map(|e| e.path())
                .collect()
        };
        claude.extend(unter("Claude-Data"));
        claude.extend(
            unter("Packages")
                .iter()
                .map(|p| p.join("LocalCache").join("Roaming").join("Claude")),
        );
        claude.retain(|d| d.is_dir());
    }
    let daheim = |ordner: &str| -> Vec<PathBuf> {
        o.daheim
            .iter()
            .map(|d| d.join(ordner))
            .filter(|d| d.is_dir())
            .collect()
    };
    [
        ("Claude Desktop", claude, "claude_desktop_config.json"),
        ("Cursor", daheim(".cursor"), "mcp.json"),
        ("LM Studio", daheim(".lmstudio"), "mcp.json"),
    ]
    .into_iter()
    .filter(|(_, ordner, _)| !ordner.is_empty())
    .map(|(name, ordner, datei)| {
        let dateien: Vec<PathBuf> = ordner.iter().map(|d| d.join(datei)).collect();
        let verbunden = dateien.iter().all(|d| eingetragen(d, befehl));
        Programm {
            name,
            dateien,
            verbunden,
        }
    })
    .collect()
}

/// Womit ein KI-Programm Hausgeschichte startet.
pub fn befehl() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    einbau::dauerhaft(&exe)
}

fn eintrag(befehl: &Path) -> Value {
    json!({"command": befehl, "args": ["--mcp"]})
}

/// Zum Einfügen in ein anderes Programm.
pub fn zum_kopieren(befehl: &Path) -> String {
    let v = json!({"mcpServers": {NAME: eintrag(befehl)}});
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

fn eingetragen(datei: &Path, befehl: &Path) -> bool {
    lesen(datei).is_ok_and(|m| {
        let da = &m.get("mcpServers").unwrap_or(&Value::Null)[NAME];
        da["command"] == json!(befehl) && da["args"] == json!(["--mcp"])
    })
}

/// Fehlt die Datei oder ist sie leer, gibt es noch keine Angaben.
fn lesen(datei: &Path) -> Result<Map<String, Value>, String> {
    let text = match std::fs::read_to_string(datei) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) if m.get("mcpServers").is_none_or(Value::is_object) => Ok(m),
        _ => Err(tr!(
            "Sie hat einen Aufbau, den Hausgeschichte nicht kennt.",
            "Its structure is not known to Hausgeschichte."
        )
        .into()),
    }
}

/// Trägt Hausgeschichte ein (`an`) oder nimmt es wieder heraus.
pub fn setzen(p: &Programm, befehl: &Path, an: bool) -> Result<(), String> {
    // erst alle lesen: Passt eine nicht, bleibt jede, wie sie ist
    let mut neu = Vec::new();
    for d in &p.dateien {
        let fehler = |e: String| {
            let d = d.display();
            trf!(
                "{d} ließ sich nicht ändern. {e}",
                "{d} could not be changed. {e}"
            )
        };
        let mut m = lesen(d).map_err(fehler)?;
        let server = m.entry("mcpServers").or_insert_with(|| json!({}));
        if let Some(s) = server.as_object_mut() {
            if an {
                s.insert(NAME.into(), eintrag(befehl));
            } else {
                s.remove(NAME);
            }
        }
        neu.push((d, m));
    }
    for (d, m) in neu {
        schreiben(d, &m).map_err(|e| {
            let d = d.display();
            trf!(
                "{d} ließ sich nicht ändern. {e}",
                "{d} could not be changed. {e}"
            )
        })?;
    }
    Ok(())
}

/// Kopie daneben, dann in einem Schritt ersetzen. Ein Verweis bleibt einer, und die Rechte der
/// Datei bleiben auch: Darin können Schlüssel stehen.
fn schreiben(datei: &Path, m: &Map<String, Value>) -> Result<(), String> {
    let wirklich = datei.canonicalize().unwrap_or_else(|_| datei.into());
    let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    let zwischen = wirklich.with_extension(format!("{}.neu", std::process::id()));
    let io = |e: std::io::Error| e.to_string();
    if wirklich.exists() {
        let ordner = wirklich.parent().unwrap_or(Path::new("."));
        let stamm = wirklich.file_stem().unwrap_or_default().to_string_lossy();
        let kopie =
            austausch::ablegen(ordner, &format!("{stamm} vor Hausgeschichte"), "json", b"")?;
        std::fs::copy(&wirklich, ordner.join(kopie)).map_err(io)?;
        std::fs::copy(&wirklich, &zwischen).map_err(io)?;
    }
    std::fs::write(&zwischen, text)
        .and_then(|()| std::fs::rename(&zwischen, &wirklich))
        .map_err(|e| {
            let _ = std::fs::remove_file(&zwischen);
            e.to_string()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eintragen_und_wieder_heraus() {
        let dir = tempfile::tempdir().unwrap();
        let p = |t: &str| dir.path().join(t);
        let neu_win = p("l/Claude-Data/Claude_abc");
        let store = p("l/Packages/AnthropicPBC.Claude_x/LocalCache/Roaming/Claude");
        for d in [&p("e/Claude"), &p("h/.cursor"), &neu_win, &store] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::create_dir_all(p("l/Packages/Anderes_x")).unwrap();
        let o = Orte {
            daheim: Some(p("h")),
            einstellungen: Some(p("e")),
            lokal: Some(p("l")),
        };
        let b = Path::new("/Apps/Haus geschichte");
        let l = programme(&o, b);
        let namen: Vec<_> = l.iter().map(|x| (x.name, x.dateien.len())).collect();
        assert_eq!(namen, [("Claude Desktop", 3), ("Cursor", 1)]);

        let datei = p("e/Claude/claude_desktop_config.json");
        let alt =
            r#"{"theme":"dark","mcpServers":{"anderer":{"command":"x","env":{"K":"geheim"}}}}"#;
        std::fs::write(&datei, alt).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&datei, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        setzen(&l[0], b, true).unwrap();
        let l = programme(&o, b);
        assert!(l[0].verbunden && !l[1].verbunden);
        assert!(!programme(&o, Path::new("/woanders"))[0].verbunden);
        let m = lesen(&datei).unwrap();
        assert_eq!(m["theme"], "dark");
        assert_eq!(m["mcpServers"]["anderer"]["env"]["K"], "geheim");
        let kopie = p("e/Claude/claude_desktop_config vor Hausgeschichte.json");
        assert_eq!(std::fs::read_to_string(&kopie).unwrap(), alt);
        #[cfg(unix)]
        for d in [&datei, &kopie] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(d.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }

        setzen(&l[0], b, false).unwrap();
        assert!(!programme(&o, b)[0].verbunden);
        assert_eq!(
            Value::Object(lesen(&datei).unwrap()),
            serde_json::from_str::<Value>(alt).unwrap()
        );
        assert_eq!(std::fs::read_to_string(&kopie).unwrap(), alt);

        // Unlesbares bleibt unangetastet, auch in den anderen Dateien
        let d2 = store.join("claude_desktop_config.json");
        for kaputt in ["{kaputt", "[1]", r#"{"mcpServers":[]}"#] {
            std::fs::write(&d2, kaputt).unwrap();
            let vorher = std::fs::read(&datei).unwrap();
            setzen(&l[0], b, true).unwrap_err();
            assert_eq!(std::fs::read_to_string(&d2).unwrap(), kaputt);
            assert_eq!(std::fs::read(&datei).unwrap(), vorher);
        }
        let k: Value = serde_json::from_str(&zum_kopieren(b)).unwrap();
        assert_eq!(k["mcpServers"][NAME]["args"][0], "--mcp");
    }
}
