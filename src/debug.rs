//! Help for finding problems: an optional log file with what the app does, a report written
//! when it crashes, and a text with what the app sees of the computer (versions, tools,
//! microphones…) to paste when asking for help.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static ON: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();
/// The log starts again when it grows past this.
const MAX_LOG: u64 = 4 * 1024 * 1024;

pub fn log_path() -> PathBuf {
    crate::config::data_dir().join("registro_depuracion.log")
}

pub fn crash_path() -> PathBuf {
    crate::config::data_dir().join("ultimo_fallo.txt")
}

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Turn the log file on or off.
pub fn set_logging(on: bool) {
    START.get_or_init(Instant::now);
    let Ok(mut f) = FILE.lock() else { return };
    if on && f.is_none() {
        let p = log_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let big = std::fs::metadata(&p).map(|m| m.len() > MAX_LOG).unwrap_or(false);
        let file = std::fs::OpenOptions::new().create(true).append(!big).write(true).truncate(big).open(&p);
        if let Ok(mut file) = file {
            let _ = writeln!(file, "\n==== UltraStarT {} · {} · {} {} ====", crate::net::VERSION, now_text(), std::env::consts::OS, std::env::consts::ARCH);
            *f = Some(file);
        }
    } else if !on {
        *f = None;
    }
    ON.store(on && f.is_some(), Ordering::Relaxed);
}

/// Write one line to the log (nothing happens when it is off).
pub fn log(msg: impl AsRef<str>) {
    if !enabled() {
        return;
    }
    let t = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    if let Ok(mut f) = FILE.lock() {
        if let Some(file) = f.as_mut() {
            let _ = writeln!(file, "[{t:9.3}] {}", msg.as_ref());
            let _ = file.flush();
        }
    }
}

/// When the app crashes, keep what happened (and where in the code) in a file.
pub fn install_crash_report() {
    START.get_or_init(Instant::now);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format!(
            "UltraStarT {} ({} {})\n{}\nHilo: {thread}\n{info}\n\n{bt}\n",
            crate::net::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
            now_text()
        );
        let p = crash_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&p, &text);
        log(format!("FALLO en el hilo {thread}: {info}"));
        before(info);
    }));
}

/// «2026-12-20 01:35:07 UTC».
pub fn now_text() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    time_text(secs)
}

fn time_text(secs: u64) -> String {
    // days since 1970 → year, month, day (the civil calendar)
    let (days, rest) = ((secs / 86400) as i64, secs % 86400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", rest / 3600, rest / 60 % 60, rest % 60)
}

/// The name of the operating system, as precise as it can be read.
fn os_name() -> String {
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    #[cfg(target_os = "linux")]
    if let Ok(s) = std::fs::read_to_string("/etc/os-release") {
        if let Some(n) = s.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")) {
            return format!("{} ({base})", n.trim_matches('"'));
        }
    }
    base
}

/// What the app sees of this computer, to paste when reporting a problem. `extra` adds lines
/// only the window knows (how it draws, for example). It runs the helper programs once, so
/// call it off the screen's thread.
pub fn report(extra: &[(String, String)]) -> String {
    let mut lines: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, v: String| lines.push((k.to_string(), v));
    add("UltraStarT", crate::net::VERSION.to_string());
    add("Sistema", os_name());
    add("Idioma", crate::i18n::LANGS.get(crate::i18n::lang()).map(|l| l.1.to_string()).unwrap_or_default());
    add("Datos", crate::config::data_dir().display().to_string());
    add("Ajustes", crate::config::config_dir().join("ajustes.txt").display().to_string());
    let cfg = crate::config::Config::load();
    add("Biblioteca", cfg.get("biblioteca").unwrap_or("(la de por defecto)").to_string());
    if let Ok(r) = std::env::var("ULTRASTART_RENDERER") {
        add("ULTRASTART_RENDERER", r);
    }
    for (k, v) in extra {
        add(k, v.clone());
    }
    for name in ["ffmpeg", "yt-dlp"] {
        let v = match crate::tools::dep_info(name) {
            Some(d) => format!("{} · {}{}", if d.version.is_empty() { "?" } else { &d.version }, d.real.as_ref().unwrap_or(&d.found).display(), if d.own { " (de la app)" } else { " (del sistema)" }),
            None => "no está".to_string(),
        };
        add(name, v);
    }
    let yes = |b: bool| if b { "sí" } else { "no" }.to_string();
    use crate::tools;
    add("Demucs", yes(tools::find_tool("demucs").is_some()));
    add("Whisper", yes(tools::find_tool("whisper").is_some()));
    add("WhisperX", yes(tools::find_whisperx().is_some()));
    add("RoFormer", yes(tools::find_tool("audio-separator").is_some()));
    add("CREPE", yes(tools::has_crepe()));
    add("RMVPE", yes(tools::has_rmvpe()));
    let mics = crate::mic::list_inputs();
    add("Micrófonos", if mics.is_empty() { "ninguno".to_string() } else { mics.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(" | ") });
    add("Registro de depuración", if enabled() { format!("activado · {}", log_path().display()) } else { "apagado".to_string() });
    let crash = crash_path();
    let last = std::fs::metadata(&crash).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| format!("{} · {}", time_text(d.as_secs()), crash.display()));
    add("Último fallo", last.unwrap_or_else(|| "ninguno".to_string()));
    let w = lines.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    let mut out = format!("Informe de UltraStarT · {}\n", now_text());
    for (k, v) in lines {
        out.push_str(&format!("{k:<w$}  {v}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_the_report() {
        assert_eq!(time_text(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(time_text(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(time_text(1_797_726_907), "2026-12-20 00:35:07 UTC");
        let r = report(&[("Dibujo".into(), "prueba".into())]);
        assert!(r.contains("UltraStarT") && r.contains("Dibujo") && r.contains("prueba") && r.contains("Micrófonos"));
    }
}
