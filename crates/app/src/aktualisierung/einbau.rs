//! Neue Fassung laden, prüfen und an den Platz der alten setzen.
//!
//! [`vorbereiten`] läuft im Hintergrund und ändert an der alten Fassung nichts.
//! [`Einbau::ausfuehren`] kommt erst, wenn alles gespeichert ist: Es tauscht (Mac, Linux) bzw.
//! startet das Setup (Windows), das wartet, bis Hausgeschichte zu ist.

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::einstellungen::Fassung;
use super::netz::{self, NetzFehler};

/// Wo und wie das laufende Hausgeschichte installiert ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ort {
    /// Das Bündel `Hausgeschichte.app`.
    Mac(PathBuf),
    /// Die AppImage-Datei.
    AppImage(PathBuf),
    /// Mit dem Setup installiert (Windows).
    Setup,
}

const ANDERER_ORT: sprache::Wort = sprache::Wort::neu(
    "Hausgeschichte läuft hier nicht aus einer fertigen Installation und kann sich deshalb nicht selbst aktualisieren.",
    "Hausgeschichte is not running from a regular installation here and therefore cannot update itself.",
);
const MAC_ZIEHEN: sprache::Wort = sprache::Wort::neu(
    "Hausgeschichte liegt nicht im Ordner „Programme“. Zieh es erst dorthin und starte es von da.",
    "Hausgeschichte is not in the “Applications” folder. Drag it there first and start it from there.",
);
const KEIN_RECHT: sprache::Wort = sprache::Wort::neu(
    "Hausgeschichte darf in ihrem Ordner nichts ändern.",
    "Hausgeschichte is not allowed to change anything in its folder.",
);

/// Der Ort der laufenden Hausgeschichte, oder warum es sich hier nicht aktualisieren kann.
pub fn ort() -> Result<Ort, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ort = if cfg!(target_os = "macos") {
        mac_ort(&exe)?
    } else if cfg!(windows) {
        setup_ort(&exe)?
    } else {
        let datei = std::env::var_os("APPIMAGE").map(PathBuf::from);
        let eingehaengt = std::env::var_os("APPDIR").map(PathBuf::from);
        appimage_ort(datei.as_deref(), eingehaengt.as_deref(), &exe)?
    };
    if let Ort::Mac(ziel) | Ort::AppImage(ziel) = &ort {
        beschreibbar(ziel)?;
    }
    Ok(ort)
}

/// Das Programm an dem Ort, an dem es auch nach dem Beenden noch liegt.
pub(crate) fn dauerhaft(exe: &Path) -> Result<PathBuf, String> {
    if exe.starts_with("/Volumes") || exe.iter().any(|t| t == "AppTranslocation") {
        return Err(MAC_ZIEHEN.into());
    }
    let datei = std::env::var_os("APPIMAGE").map(PathBuf::from);
    let eingehaengt = std::env::var_os("APPDIR").map(PathBuf::from);
    Ok(
        match appimage_ort(datei.as_deref(), eingehaengt.as_deref(), exe) {
            Ok(Ort::AppImage(p)) => p,
            _ => exe.into(),
        },
    )
}

fn mac_ort(exe: &Path) -> Result<Ort, String> {
    // …/Hausgeschichte.app/Contents/MacOS/hausgeschichte-app
    let buendel = exe
        .ancestors()
        .nth(3)
        .filter(|b| b.extension().is_some_and(|e| e == "app"))
        .ok_or(ANDERER_ORT)?;
    // Aus dem Abbild gestartet, oder von macOS an einen Ersatzort gestellt.
    if exe.starts_with("/Volumes") || exe.iter().any(|t| t == "AppTranslocation") {
        return Err(MAC_ZIEHEN.into());
    }
    Ok(Ort::Mac(buendel.to_path_buf()))
}

/// `APPIMAGE` und `APPDIR` erben auch Programme, die aus einem anderen AppImage heraus gestartet
/// werden. Nur wenn `exe` im eingehängten Abbild liegt, ist die Datei die von Hausgeschichte.
fn appimage_ort(
    datei: Option<&Path>,
    eingehaengt: Option<&Path>,
    exe: &Path,
) -> Result<Ort, String> {
    let echt = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.into());
    if !eingehaengt.is_some_and(|d| d.is_absolute() && echt(exe).starts_with(echt(d))) {
        return Err(ANDERER_ORT.into());
    }
    let datei = datei
        .filter(|d| d.is_absolute() && d.is_file())
        .ok_or(ANDERER_ORT)?;
    // Ein Verweis bleibt; getauscht wird die Datei dahinter.
    let echt = std::fs::canonicalize(datei).map_err(|e| e.to_string())?;
    Ok(Ort::AppImage(echt))
}

fn setup_ort(exe: &Path) -> Result<Ort, String> {
    if exe.with_file_name("unins000.exe").is_file() {
        Ok(Ort::Setup)
    } else {
        Err(ANDERER_ORT.into())
    }
}

fn beschreibbar(ziel: &Path) -> Result<(), String> {
    let probe = neben(ziel, "probe");
    std::fs::write(&probe, "").map_err(|_| KEIN_RECHT)?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// `.Hausgeschichte.app.neu` neben `Hausgeschichte.app`: derselbe Ordner, damit Umbenennen genügt.
fn neben(ziel: &Path, was: &str) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(ziel.file_name().unwrap_or_default());
    name.push(".");
    name.push(was);
    ziel.with_file_name(name)
}

/// Solange es sie gibt, aktualisiert kein zweites Hausgeschichte im selben Ordner.
#[derive(Debug, Clone)]
pub struct Sperre(#[expect(dead_code, reason = "hält die Datei gesperrt")] Arc<Gesperrt>);

#[derive(Debug)]
struct Gesperrt(File);

impl Drop for Gesperrt {
    /// Ausdrücklich: Ein Programm, das gerade gestartet wird, hat die Datei für einen Augenblick
    /// mit offen. Schließen allein gäbe sie dann noch nicht frei.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl PartialEq for Sperre {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Sperre {}

const SPERRE: &str = "sperre";

impl Sperre {
    /// `None`: Ein anderes Hausgeschichte aktualisiert gerade.
    pub fn nehmen(ablage: &Path) -> io::Result<Option<Self>> {
        std::fs::create_dir_all(ablage)?;
        let f = File::create(ablage.join(SPERRE))?;
        match f.try_lock() {
            Ok(()) => Ok(Some(Self(Arc::new(Gesperrt(f))))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

/// Fertig geladen und geprüft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Einbau {
    pub version: String,
    pub art: Art,
    /// Ordner für den Merkzettel ([`nach_neustart`]).
    pub ablage: PathBuf,
    pub sperre: Sperre,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Art {
    /// `neu` kommt an den Platz von `ziel`.
    Tausch {
        neu: PathBuf,
        ziel: PathBuf,
    },
    Setup(PathBuf),
}

/// Lädt die Fassung und prüft sie. `melden` bekommt die geladenen Bytes.
pub fn vorbereiten(
    ort: &Ort,
    f: &Fassung,
    ablage: &Path,
    abbrechen: &AtomicBool,
    melden: &mut dyn FnMut(u64),
) -> Result<Einbau, String> {
    let sperre = Sperre::nehmen(ablage)
        .map_err(|e| e.to_string())?
        .ok_or(tr!(
            "Ein anderes Fenster von Hausgeschichte aktualisiert gerade.",
            "Another Hausgeschichte window is updating right now."
        ))?;
    let datei = laden(f, ablage, abbrechen, melden)?;
    let art = match ort {
        Ort::Setup => Art::Setup(datei),
        Ort::Mac(ziel) | Ort::AppImage(ziel) => {
            let neu = neben(ziel, "neu");
            loeschen(&neu).map_err(|e| e.to_string())?;
            let fertig = if matches!(ort, Ort::Mac(_)) {
                aus_abbild(&datei, &neu, ablage)
            } else {
                kopieren(&datei, &neu)
            }
            .and_then(|programm| nennt(&programm, &f.version));
            if let Err(e) = fertig {
                let _ = loeschen(&neu);
                return Err(e);
            }
            Art::Tausch {
                neu,
                ziel: ziel.clone(),
            }
        }
    };
    let e = Einbau {
        version: f.version.clone(),
        art,
        ablage: ablage.to_path_buf(),
        sperre,
    };
    if abbrechen.load(Ordering::Relaxed) {
        e.verwerfen();
        return Err(NetzFehler::Abgebrochen.to_string());
    }
    Ok(e)
}

fn laden(
    f: &Fassung,
    ablage: &Path,
    abbrechen: &AtomicBool,
    melden: &mut dyn FnMut(u64),
) -> Result<PathBuf, String> {
    let name = f.url.rsplit('/').next().unwrap_or("Hausgeschichte");
    let datei = ablage.join(format!("{}-{name}", f.version));
    let passt = |d: &Path| netz::passt(d, &f.sha256).map_err(|e| e.to_string());
    if passt(&datei)? {
        return Ok(datei);
    }
    // Erst unter anderem Namen, damit nie ein halbes Setup startbar daliegt.
    let teil = ablage.join(format!("{}-{name}.teil", f.version));
    if !passt(&teil)? {
        netz::holen(&f.url, &teil, abbrechen, melden).map_err(|e| match e {
            NetzFehler::Netz(grund) => trf!(
                "Laden nicht möglich ({grund}).",
                "Download not possible ({grund})."
            ),
            e => e.to_string(),
        })?;
        if !passt(&teil)? {
            let _ = std::fs::remove_file(&teil);
            return Err(tr!(
                "Die geladene Datei ist beschädigt und wurde gelöscht.",
                "The downloaded file is damaged and has been deleted."
            )
            .into());
        }
    }
    std::fs::rename(&teil, &datei).map_err(|e| e.to_string())?;
    Ok(datei)
}

/// Kopiert die AppImage neben die alte und macht sie ausführbar.
fn kopieren(datei: &Path, neu: &Path) -> Result<PathBuf, String> {
    std::fs::copy(datei, neu).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(neu, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    Ok(neu.to_path_buf())
}

/// Kopiert die App aus dem Abbild neben die alte und prüft ihre Unterschrift.
fn aus_abbild(dmg: &Path, neu: &Path, ablage: &Path) -> Result<PathBuf, String> {
    let punkt = ablage.join("abbild");
    // Von einem abgebrochenen Versuch vielleicht noch eingehängt.
    let aushaengen = || {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-force"])
            .arg(&punkt)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    };
    aushaengen();
    std::fs::create_dir_all(&punkt).map_err(|e| e.to_string())?;
    befehl(
        Command::new("/usr/bin/hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
            .arg(&punkt)
            .arg(dmg),
    )?;
    let kopiert = befehl(
        Command::new("/usr/bin/ditto")
            .arg(punkt.join("Hausgeschichte.app"))
            .arg(neu),
    );
    aushaengen();
    kopiert?;
    befehl(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(neu),
    )?;
    Ok(neu.join("Contents/MacOS/hausgeschichte-app"))
}

fn befehl(c: &mut Command) -> Result<String, String> {
    let name = c.get_program().to_string_lossy().into_owned();
    c.stdin(Stdio::null());
    // Startet nebenher ein anderes Programm, hält es eine eben geschriebene Datei für einen
    // Augenblick noch zum Schreiben offen; Linux startet sie so lange nicht.
    let mut versuche = 0;
    let aus = loop {
        match c.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && versuche < 20 => {
                versuche += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            aus => break aus.map_err(|e| format!("{name}: {e}"))?,
        }
    };
    if aus.status.success() {
        return Ok(String::from_utf8_lossy(&aus.stdout).into_owned());
    }
    let grund = String::from_utf8_lossy(&aus.stderr);
    Err(format!(
        "{name}: {}",
        grund
            .lines()
            .last()
            .unwrap_or(tr!("fehlgeschlagen", "failed"))
            .trim()
    ))
}

/// Startet das neue Programm hier, und ist es die erwartete Fassung?
fn nennt(programm: &Path, version: &str) -> Result<(), String> {
    let aus = befehl(ohne_appimage(&mut Command::new(programm)).arg("--version")).map_err(|e| {
        trf!(
            "Die neue Fassung startet hier nicht ({e}).",
            "The new version does not start here ({e})."
        )
    })?;
    if aus.trim() == format!("Hausgeschichte {version}") {
        Ok(())
    } else {
        Err(tr!(
            "Die geladene Datei enthält eine andere Fassung.",
            "The downloaded file contains a different version."
        )
        .into())
    }
}

/// Die Variablen der laufenden AppImage gelten nicht für die neue.
fn ohne_appimage(c: &mut Command) -> &mut Command {
    for v in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        c.env_remove(v);
    }
    c
}

fn loeschen(p: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
    }
}

/// Setzt `neu` an den Platz von `ziel`; das Alte liegt danach daneben ([`zurueck`]). Geht es
/// nicht, liegt wieder das Alte an seinem Platz. Eine Datei wird in einem Schritt ersetzt;
/// beim Bündel (Mac) fehlt sie zwischen den beiden Umbenennungen einen Augenblick.
fn tauschen(neu: &Path, ziel: &Path) -> io::Result<()> {
    let alt = neben(ziel, "alt");
    loeschen(&alt)?;
    if ziel.is_file() && std::fs::hard_link(ziel, &alt).is_ok() {
        return std::fs::rename(neu, ziel).inspect_err(|_| {
            let _ = std::fs::remove_file(&alt);
        });
    }
    std::fs::rename(ziel, &alt)?;
    std::fs::rename(neu, ziel).inspect_err(|_| {
        let _ = std::fs::rename(&alt, ziel);
    })
}

fn zurueck(ziel: &Path) {
    let alt = neben(ziel, "alt");
    if alt.exists() && loeschen(ziel).is_ok() {
        let _ = std::fs::rename(&alt, ziel);
    }
}

const MERKZETTEL: &str = "eingebaut.txt";

impl Einbau {
    /// Doch nicht: Die geladene Datei bleibt für das nächste Mal, die Kopie daneben nicht.
    pub fn verwerfen(&self) {
        if let Art::Tausch { neu, .. } = &self.art {
            let _ = loeschen(neu);
        }
    }

    /// Baut ein und startet die neue Fassung. Danach muss sich dieses Hausgeschichte beenden. Bei
    /// einem Fehler ist alles wie vorher.
    pub fn ausfuehren(&self) -> Result<(), String> {
        let zettel = self.ablage.join(MERKZETTEL);
        // Zweite Zeile: was nach dem Neustart weg kann.
        let ziel = match &self.art {
            Art::Tausch { ziel, .. } => ziel.to_string_lossy().into_owned(),
            Art::Setup(_) => String::new(),
        };
        std::fs::write(&zettel, format!("{}\n{ziel}\n", self.version))
            .map_err(|e| e.to_string())?;
        self.starten().inspect_err(|_| {
            let _ = std::fs::remove_file(&zettel);
        })
    }

    fn starten(&self) -> Result<(), String> {
        match &self.art {
            Art::Setup(setup) => {
                let mut c = Command::new(setup);
                c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
                    .arg("/AKTUALISIEREN");
                // Was es wieder startet, wenn der Einbau scheitert.
                if let Ok(exe) = std::env::current_exe() {
                    let mut wert = OsString::from("/PROGRAMM=");
                    wert.push(exe);
                    c.arg(wert);
                }
                c.spawn().map(drop).map_err(|e| e.to_string())
            }
            Art::Tausch { neu, ziel } => {
                tauschen(neu, ziel).map_err(|e| format!("{KEIN_RECHT} ({e})"))?;
                let gestartet = if ziel.extension().is_some_and(|e| e == "app") {
                    // `-n`: neu, obwohl dieses hier noch läuft. Endet, sobald es gestartet ist.
                    befehl(Command::new("/usr/bin/open").arg("-n").arg(ziel)).map(drop)
                } else {
                    ohne_appimage(&mut Command::new(ziel))
                        .stdin(Stdio::null())
                        .spawn()
                        .map(drop)
                        .map_err(|e| e.to_string())
                };
                gestartet.inspect_err(|_| zurueck(ziel))
            }
        }
    }
}

/// Beim Start: Sollte eben eine neue Fassung eingebaut werden, dann welche. Räumt die alte und
/// Geladenes weg, wenn nicht gerade ein anderes Hausgeschichte aktualisiert.
pub fn nach_neustart(ablage: &Path) -> Option<String> {
    if !ablage.is_dir() {
        return None;
    }
    let zettel = ablage.join(MERKZETTEL);
    let text = std::fs::read_to_string(&zettel).unwrap_or_default();
    let mut zeilen = text.lines();
    let version = zeilen.next().map(str::to_owned);
    // Das alte Hausgeschichte beendet sich vielleicht noch.
    let versuche = if version.is_some() { 50 } else { 1 };
    let sperre = (0..versuche).find_map(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(200));
        }
        Sperre::nehmen(ablage).ok().flatten()
    });
    if sperre.is_none() {
        // Nur einmal melden.
        if version.is_some() {
            let _ = std::fs::remove_file(&zettel);
        }
        return version;
    }
    if let Some(ziel) = zeilen.next().filter(|z| !z.is_empty()) {
        for was in ["alt", "neu"] {
            let _ = loeschen(&neben(Path::new(ziel), was));
        }
    }
    // Das Setup läuft unter Windows vielleicht noch; dann bleibt es bis zum nächsten Mal.
    for e in std::fs::read_dir(ablage).into_iter().flatten().flatten() {
        if e.path().is_file() && e.file_name() != SPERRE {
            let _ = std::fs::remove_file(e.path());
        }
    }
    version
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn fassung() -> Fassung {
        Fassung {
            version: "0.9.1".into(),
            seite: String::new(),
            // Kein https: Hier darf nichts aus dem Netz kommen.
            url: "file:///nirgends/Hausgeschichte.x".into(),
            sha256: ABC.into(),
            groesse: 3,
        }
    }

    #[test]
    fn orte() {
        let app = "Hausgeschichte.app/Contents/MacOS/hausgeschichte-app";
        assert_eq!(
            mac_ort(Path::new(&format!("/Applications/{app}"))),
            Ok(Ort::Mac("/Applications/Hausgeschichte.app".into()))
        );
        for p in [
            format!("/Volumes/Hausgeschichte/{app}"),
            format!("/private/var/folders/x/AppTranslocation/Y/d/{app}"),
        ] {
            assert_eq!(mac_ort(Path::new(&p)), Err(MAC_ZIEHEN.into()));
        }
        assert!(mac_ort(Path::new("/x/target/release/hausgeschichte-app")).is_err());
        assert!(mac_ort(Path::new("/hausgeschichte-app")).is_err());

        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("Hausgeschichte.exe");
        assert!(setup_ort(&exe).is_err(), "aus der Zip-Datei");
        std::fs::write(d.path().join("unins000.exe"), "").unwrap();
        assert_eq!(setup_ort(&exe), Ok(Ort::Setup));

        let abbild = d.path().join("eingehängt");
        let innen = abbild.join("usr/bin/hausgeschichte-app");
        let datei = d.path().join("Hausgeschichte.AppImage");
        std::fs::write(&datei, "x").unwrap();
        let ort = |datei: Option<&Path>, exe: &Path| appimage_ort(datei, Some(&abbild), exe);
        assert_eq!(
            ort(Some(&datei), &innen),
            Ok(Ort::AppImage(datei.canonicalize().unwrap()))
        );
        assert!(ort(None, &innen).is_err());
        assert!(ort(Some(&d.path().join("fehlt")), &innen).is_err());
        // aus einem anderen AppImage heraus gestartet: Dessen Datei bleibt, wie sie ist
        assert!(ort(Some(&datei), &d.path().join("hausgeschichte-app")).is_err());
        assert!(appimage_ort(Some(&datei), None, &innen).is_err());
    }

    #[test]
    fn tausch_mit_datei_und_ordner() {
        let d = tempfile::tempdir().unwrap();
        for ordner in [false, true] {
            let ziel = d.path().join(if ordner { "L.app" } else { "L" });
            let neu = neben(&ziel, "neu");
            let anlegen = |p: &Path, t: &str| {
                if ordner {
                    std::fs::create_dir(p).unwrap();
                    std::fs::write(p.join("x"), t).unwrap();
                } else {
                    std::fs::write(p, t).unwrap();
                }
            };
            let lesen = || {
                let p = if ordner { ziel.join("x") } else { ziel.clone() };
                std::fs::read_to_string(p).unwrap()
            };
            anlegen(&ziel, "alt");
            assert!(tauschen(&neu, &ziel).is_err(), "neu fehlt");
            assert_eq!(lesen(), "alt");
            anlegen(&neu, "neu");
            tauschen(&neu, &ziel).unwrap();
            assert_eq!(lesen(), "neu");
            zurueck(&ziel);
            assert_eq!(lesen(), "alt");
            assert!(!neben(&ziel, "alt").exists());
        }
    }

    #[test]
    fn geladenes_wird_geprueft() {
        let d = tempfile::tempdir().unwrap();
        let f = fassung();
        let nie = AtomicBool::new(false);
        let laden = || laden(&f, d.path(), &nie, &mut |_| ());
        assert!(laden().is_err(), "nichts da, kein Netz");
        // Ein ganzer Download vom letzten Mal braucht kein Netz.
        std::fs::write(d.path().join("0.9.1-Hausgeschichte.x.teil"), "abc").unwrap();
        let p = laden().unwrap();
        assert_eq!(p, d.path().join("0.9.1-Hausgeschichte.x"));
        // Verfälscht: gilt nicht.
        std::fs::write(&p, "abd").unwrap();
        assert!(laden().is_err());
    }

    /// Die neue Datei ist noch kurz zum Schreiben offen, etwa in einem eben gestarteten Programm.
    #[cfg(unix)]
    #[test]
    fn noch_offene_datei_wird_abgewartet() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("neu");
        std::fs::write(&p, "#!/bin/sh\necho 'Hausgeschichte 0.9.1'\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let offen = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        let warten = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(offen);
        });
        nennt(&p, "0.9.1").unwrap();
        warten.join().unwrap();
    }

    /// Von der geladenen Datei bis zum Neustart, mit einem Skript als neuer Fassung.
    #[cfg(unix)]
    #[test]
    fn einbau_ganz() {
        use sha2::{Digest, Sha256};
        let d = tempfile::tempdir().unwrap();
        let ablage = d.path().join("ablage");
        std::fs::create_dir(&ablage).unwrap();
        let ziel = d.path().join("Mein Hausgeschichte");
        std::fs::write(&ziel, "alt").unwrap();
        let skript = |v: &str| {
            format!(
                "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'Hausgeschichte {v}'; else echo \"$0\" > '{}'; fi\n",
                d.path().join("gestartet").display()
            )
        };
        let fassung = |t: &str| Fassung {
            sha256: Sha256::digest(t)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            ..fassung()
        };
        let vorbereiten = |t: &str| {
            std::fs::write(ablage.join("0.9.1-Hausgeschichte.x"), t).unwrap();
            vorbereiten(
                &Ort::AppImage(ziel.clone()),
                &fassung(t),
                &ablage,
                &AtomicBool::new(false),
                &mut |_| (),
            )
        };
        // Andere Fassung drin, oder sie startet nicht: nichts ändert sich.
        assert!(vorbereiten(&skript("0.9.0")).is_err());
        assert!(vorbereiten("#!/bin/sh\nexit 1\n").is_err());
        assert_eq!(std::fs::read_to_string(&ziel).unwrap(), "alt");
        assert!(!neben(&ziel, "neu").exists());

        let e = vorbereiten(&skript("0.9.1")).unwrap();
        assert_eq!(std::fs::read_to_string(&ziel).unwrap(), "alt");
        // Ein zweites Hausgeschichte kommt nicht dazwischen und räumt nichts weg.
        assert!(vorbereiten(&skript("0.9.1")).is_err());
        assert_eq!(nach_neustart(&ablage), None, "noch nicht eingebaut");
        // „Später“: Daneben bleibt nichts liegen.
        e.verwerfen();
        assert!(!neben(&ziel, "neu").exists());
        drop(e);
        let e = vorbereiten(&skript("0.9.1")).unwrap();
        e.ausfuehren().unwrap();
        drop(e);
        assert_eq!(std::fs::read_to_string(&ziel).unwrap(), skript("0.9.1"));
        for _ in 0..200 {
            if d.path().join("gestartet").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(d.path().join("gestartet").exists());
        assert_eq!(nach_neustart(&ablage).as_deref(), Some("0.9.1"));
        assert_eq!(nach_neustart(&ablage), None, "nur einmal");
        assert!(!neben(&ziel, "alt").exists());
        let reste = || std::fs::read_dir(&ablage).unwrap().count();
        assert_eq!(reste(), 1, "nur die Sperre");
        // Reste ohne Merkzettel (Setup unter Windows) verschwinden beim nächsten Start.
        std::fs::write(ablage.join("0.9.1-Hausgeschichte-Setup.exe"), "x").unwrap();
        assert_eq!(nach_neustart(&ablage), None);
        assert_eq!(reste(), 1);
    }

    /// Mit einem echten Abbild (CI, `packaging/macos/aktualisieren-proben.sh`): Es kommt über
    /// eine ältere App in `HG_PROBE_ZIEL`; gestartet wird nichts.
    #[test]
    #[ignore = "braucht macOS und ein gebautes Abbild"]
    fn echtes_abbild() {
        let von = |v: &str| std::env::var(v).unwrap_or_else(|_| panic!("{v} fehlt"));
        let ziel = PathBuf::from(von("HG_PROBE_ZIEL"));
        beschreibbar(&ziel).unwrap();
        let d = tempfile::tempdir().unwrap();
        let version = von("HG_PROBE_VERSION");
        let sha256 = von("HG_PROBE_SHA256");
        std::fs::copy(
            von("HG_PROBE_DMG"),
            d.path().join(format!("{version}-Hausgeschichte.x")),
        )
        .unwrap();
        let e = vorbereiten(
            &Ort::Mac(ziel.clone()),
            &Fassung {
                version,
                sha256,
                ..fassung()
            },
            d.path(),
            &AtomicBool::new(false),
            &mut |_| (),
        )
        .unwrap();
        let Art::Tausch { neu, .. } = &e.art else {
            panic!("{e:?}")
        };
        tauschen(neu, &ziel).unwrap();
        loeschen(&neben(&ziel, "alt")).unwrap();
    }
}
