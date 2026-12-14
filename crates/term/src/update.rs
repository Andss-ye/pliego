//! Actualización en segundo plano con el `pliego-update` que deja el instalador.
//! Revisa como mucho una vez al día, al abrir un tablero; en reposo no gasta nada.

use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Lanza la revisión si toca y devuelve la versión nueva si pliego se actualizó desde la última vez.
pub fn start() -> Option<String> {
    let dir = state_dir()?;
    let seen = dir.join("version");
    let previous = std::fs::read_to_string(&seen).ok();
    let news = updated(previous.as_deref(), VERSION);
    if previous.as_deref() != Some(VERSION) && std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(&seen, VERSION);
    }
    let updater = std::env::current_exe().ok().map(|e| e.with_file_name("pliego-update"));
    let stamp = dir.join("update-check");
    let last = std::fs::metadata(&stamp).and_then(|m| m.modified()).ok();
    let off = std::env::var_os("PLIEGO_NO_UPDATE").is_some_and(|v| v == "1");
    if let Some(updater) = updater.filter(|u| due(u.is_file(), off, last, SystemTime::now())) {
        run(&updater, &dir, &stamp);
    }
    news
}

/// Corre el actualizador sin salida y sin esperarlo; un hilo dormido recoge su fin.
/// En su propio grupo de procesos: cerrar el panel no lo corta a medias.
fn run(updater: &Path, dir: &Path, stamp: &Path) {
    if std::fs::create_dir_all(dir).is_err() || std::fs::write(stamp, b"").is_err() {
        return;
    }
    let child = Command::new(updater)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

/// `$XDG_CACHE_HOME/pliego` o `~/.cache/pliego`.
fn state_dir() -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(cache.join("pliego"))
}

/// Toca revisar si hay actualizador, no está apagado y pasó un día (o el reloj volvió atrás).
fn due(updater: bool, off: bool, last: Option<SystemTime>, now: SystemTime) -> bool {
    updater && !off && last.is_none_or(|t| !matches!(now.duration_since(t), Ok(d) if d < DAY))
}

/// La versión actual si es distinta de la que se vio antes; la primera vez no hay aviso.
fn updated(previous: Option<&str>, current: &str) -> Option<String> {
    previous
        .map(str::trim)
        .filter(|p| *p != current)
        .map(|_| current.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_once_a_day_and_only_with_the_installer_updater() {
        let now = SystemTime::now();
        assert!(due(true, false, None, now), "nunca revisó");
        assert!(due(true, false, Some(now - DAY), now));
        assert!(!due(true, false, Some(now - DAY / 2), now), "revisó hace 12 h");
        assert!(due(true, false, Some(now + DAY), now), "el reloj volvió atrás");
        assert!(!due(false, false, None, now), "instalado con cargo o brew");
        assert!(!due(true, true, None, now), "PLIEGO_NO_UPDATE=1");
    }

    #[test]
    fn announces_a_new_version_once() {
        assert_eq!(updated(Some("0.1.0"), "0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(updated(Some("0.2.0\n"), "0.2.0"), None);
        assert_eq!(updated(None, "0.2.0"), None, "primera vez");
    }
}
