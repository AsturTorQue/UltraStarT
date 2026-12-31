//! Command line: utilities that work without opening the window (check songs, analyse an
//! audio, show what the app sees of the computer) and options for debugging the window.
//! Everything is also usable from scripts: the results go to the standard output and the
//! exit code says how it went.

use crate::song::Song;
use std::path::{Path, PathBuf};

const HELP: &str = "UltraStarT — crea y canta canciones de karaoke UltraStar

Uso:
  UltraStarT [archivo]                 abre la app (y ese .txt, audio o vídeo)

Utilidades (sin abrir la ventana):
  --check <.txt o carpeta>…           revisa canciones y dice qué problemas tienen
       --json                          el resultado en JSON, para scripts
  --analyze <audio>                    saca las notas, el tempo y el GAP y guarda un .txt
       --output <archivo.txt>          dónde guardarlo (por defecto, junto al audio)
       --resolution <1|2|4|8>          multiplicador del #BPM (por defecto 4)
       --bpm <tempo>                   tempo fijo en vez de detectarlo
       --artist <nombre>  --title <nombre>
       --force                         sobrescribir el .txt si ya existe
  --info                               versión, sistema, herramientas y micrófonos
  --version                            la versión
  --help                               esta ayuda

Para depurar la ventana:
  --log                                guarda un registro de lo que hace la app
  --renderer <wgpu|glow>               cómo dibuja la ventana (también ULTRASTART_RENDERER)
  --screenshot <archivo.png>           guarda una captura de la ventana y se cierra

Códigos de salida: 0 bien, 1 hay problemas graves en alguna canción, 2 error.";

/// Handle the command line. Ok = open the window with these arguments; Err = done, exit
/// with this code.
pub fn run(args: Vec<String>) -> Result<Vec<String>, i32> {
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-h" | "--help" => {
                console();
                println!("{HELP}");
                return Err(0);
            }
            "-V" | "--version" => {
                console();
                println!("UltraStarT {}", crate::net::version_text());
                return Err(0);
            }
            "--info" => {
                console();
                print!("{}", crate::debug::report(&[]));
                return Err(0);
            }
            "--check" => {
                console();
                return Err(check_cmd(&args[i + 1..]));
            }
            "--analyze" => {
                console();
                return Err(analyze_cmd(&args[i + 1..]));
            }
            "--log" => crate::debug::set_logging(true),
            "--renderer" if i + 1 < args.len() => {
                std::env::set_var("ULTRASTART_RENDERER", &args[i + 1]);
                i += 1;
            }
            _ if a.starts_with("--") && a != "--screenshot" => {
                console();
                eprintln!("Opción desconocida: {a}\n\n{HELP}");
                return Err(2);
            }
            _ => rest.push(args[i].clone()),
        }
        i += 1;
    }
    Ok(rest)
}

/// The window-less Windows build has no console of its own: write to the one it was started from.
fn console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        // SAFETY: a plain Win32 call with no pointers; failing (no console) is harmless
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// The value after an option like `--output x`.
fn value_of<'a>(args: &'a [String], names: &[&str]) -> Option<&'a str> {
    args.iter().position(|a| names.contains(&a.as_str())).and_then(|k| args.get(k + 1)).map(std::string::String::as_str)
}

/// Every .txt under `paths` (folders are searched inside).
fn txt_files(paths: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        let p = Path::new(p);
        if p.is_dir() {
            let mut stack = vec![p.to_path_buf()];
            while let Some(d) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                entries.sort();
                for e in entries {
                    if e.is_dir() {
                        stack.push(e);
                    } else if e.extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false) {
                        out.push(e);
                    }
                }
            }
        } else {
            out.push(p.to_path_buf());
        }
    }
    out
}

fn json_str(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

/// `--check`: read each song (never changes it) and list its problems.
fn check_cmd(args: &[String]) -> i32 {
    let json = args.iter().any(|a| a == "--json");
    let paths: Vec<&str> = args.iter().map(std::string::String::as_str).filter(|a| !a.starts_with("--")).collect();
    if paths.is_empty() {
        eprintln!("Falta qué comprobar: --check <archivo.txt o carpeta>");
        return 2;
    }
    let files = txt_files(&paths);
    let (mut serious_any, mut unreadable) = (false, false);
    let mut items = Vec::new();
    for f in &files {
        let parsed = crate::textenc::read(f).map_err(|e| e.to_string()).and_then(|(text, _)| Song::from_txt(&text));
        let song = match parsed {
            Ok(s) => s,
            Err(e) => {
                // in a folder, other .txt files (lyrics, notes) are not songs: skip them quietly
                if paths.iter().any(|p| Path::new(p) == f.as_path()) {
                    unreadable = true;
                    if json {
                        items.push(format!("{{\"archivo\":{},\"error\":{}}}", json_str(&f.display().to_string()), json_str(&e)));
                    } else {
                        println!("✖ {}: no se puede leer: {e}", f.display());
                    }
                }
                continue;
            }
        };
        let mut issues = crate::check::check(&song);
        if let Some(dir) = f.parent() {
            issues.extend(crate::check::check_files(&song, dir));
        }
        let serious = issues.iter().filter(|i| i.kind.serious()).count();
        serious_any |= serious > 0;
        if json {
            let list: Vec<String> = issues
                .iter()
                .map(|i| format!("{{\"tipo\":{},\"texto\":{},\"grave\":{},\"nota\":{},\"detalle\":{}}}", json_str(&format!("{:?}", i.kind)), json_str(i.kind.label()), i.kind.serious(), i.note.map(|n| n.to_string()).unwrap_or_else(|| "null".into()), json_str(&i.detail)))
                .collect();
            items.push(format!("{{\"archivo\":{},\"artista\":{},\"titulo\":{},\"problemas\":[{}]}}", json_str(&f.display().to_string()), json_str(&song.artist), json_str(&song.title), list.join(",")));
        } else if issues.is_empty() {
            println!("✔ {}", f.display());
        } else {
            println!("{} {}: {} problemas ({serious} graves)", if serious > 0 { "✖" } else { "•" }, f.display(), issues.len());
            for i in &issues {
                let at = i.note.map(|n| format!(" (nota {})", n + 1)).unwrap_or_default();
                println!("    - {}{at}{}{}", i.kind.label(), if i.detail.is_empty() { "" } else { ": " }, i.detail);
            }
        }
    }
    if json {
        println!("[{}]", items.join(","));
    } else if files.is_empty() {
        println!("No hay archivos .txt ahí.");
    }
    if unreadable {
        2
    } else if serious_any {
        1
    } else {
        0
    }
}

/// `--analyze`: the same analysis as the «Analizar audio» button, saved as a .txt.
fn analyze_cmd(args: &[String]) -> i32 {
    let Some(audio) = args.first().filter(|a| !a.starts_with("--")) else {
        eprintln!("Falta el audio: --analyze <archivo de audio>");
        return 2;
    };
    let audio = PathBuf::from(audio);
    let out = value_of(args, &["--output"]).map(PathBuf::from).unwrap_or_else(|| audio.with_extension("txt"));
    if out.exists() && !args.iter().any(|a| a == "--force") {
        eprintln!("{} ya existe: no se toca. Usa --force para sobrescribirlo o --output para otro nombre.", out.display());
        return 2;
    }
    let mut settings = crate::analysis::AnalysisSettings::default();
    if let Some(m) = value_of(args, &["--resolution"]) {
        match m.parse::<u32>() {
            Ok(m @ (1 | 2 | 4 | 8)) => settings.bpm_multiplier = m as f64,
            _ => {
                eprintln!("--resolution tiene que ser 1, 2, 4 u 8");
                return 2;
            }
        }
    }
    if let Some(b) = value_of(args, &["--bpm"]) {
        match b.replace(',', ".").parse::<f64>() {
            Ok(b) if b > 20.0 && b < 400.0 => settings.tempo_override = Some(b),
            _ => {
                eprintln!("--bpm tiene que ser un tempo entre 20 y 400");
                return 2;
            }
        }
    }
    eprintln!("Leyendo {}…", audio.display());
    let a = match crate::audio::load_audio(&audio) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("No se puede leer el audio: {e}");
            return 2;
        }
    };
    let progress = crate::analysis::Progress::new();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (p2, d2) = (progress.clone(), done.clone());
    let shower = std::thread::spawn(move || {
        while !d2.load(std::sync::atomic::Ordering::Relaxed) {
            eprint!("\rAnalizando… {:3.0} %", p2.get() * 100.0);
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        eprintln!("\rAnalizando… 100 %");
    });
    let res = crate::analysis::analyze(&a.channels, a.sr, None, &settings, &progress);
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = shower.join();
    let stem = audio.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let (guess_artist, guess_title) = stem.split_once(" - ").map(|(a, t)| (a.trim().to_string(), t.trim().to_string())).unwrap_or((String::new(), stem.clone()));
    let mut song = Song {
        artist: value_of(args, &["--artist"]).map(str::to_string).unwrap_or(guess_artist),
        title: value_of(args, &["--title"]).map(str::to_string).unwrap_or(guess_title),
        audio_file: audio.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        bpm: (res.bpm * 100.0).round() / 100.0,
        gap: res.gap_ms.round(),
        notes: res.notes,
        ..Song::default()
    };
    song.sort_notes();
    if let Err(e) = std::fs::write(&out, song.to_txt(crate::song::FormatVersion::Classic)) {
        eprintln!("No se pudo guardar {}: {e}", out.display());
        return 2;
    }
    println!("{} notas · tempo {:.1} · #BPM {} · GAP {} ms · tonalidad {}", song.notes.len(), res.tempo, song.bpm, song.gap, res.key_name);
    println!("Guardado en {}", out.display());
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_command_line_reads_its_options() {
        assert_eq!(run(s(&["cancion.txt"])), Ok(s(&["cancion.txt"])));
        assert_eq!(run(s(&["--screenshot", "a.png"])), Ok(s(&["--screenshot", "a.png"])));
        assert_eq!(run(s(&["--version"])), Err(0));
        assert_eq!(run(s(&["--nada"])), Err(2));
        assert_eq!(value_of(&s(&["x", "--output", "o.txt"]), &["--output"]), Some("o.txt"));
        assert_eq!(value_of(&s(&["--output"]), &["--output"]), None);
    }

    #[test]
    fn check_and_analyze_without_a_window() {
        let dir = std::env::temp_dir().join(format!("ust_cli_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a sung tone: two seconds of A4, then of C5, with silence around
        let sr = 22050;
        let mut buf = vec![0.0f32; sr];
        for (f, secs) in [(440.0f32, 2), (523.25, 2)] {
            buf.extend((0..sr * secs).map(|i| 0.5 * (i as f32 * f * std::f32::consts::TAU / sr as f32).sin()));
        }
        buf.extend(vec![0.0; sr]);
        crate::audio::write_wav(&dir.join("A - B.wav"), &buf, sr as u32).unwrap();
        let wav = dir.join("A - B.wav").display().to_string();
        assert_eq!(analyze_cmd(&s(&[&wav, "--resolution", "3"])), 2);
        assert_eq!(analyze_cmd(&s(&[&wav])), 0);
        let txt = dir.join("A - B.txt");
        let song = Song::from_txt(&std::fs::read_to_string(&txt).unwrap()).unwrap();
        assert_eq!((song.artist.as_str(), song.title.as_str(), song.audio_file.as_str()), ("A", "B", "A - B.wav"));
        assert!(!song.notes.is_empty());
        // it never overwrites a song unless told to
        assert_eq!(analyze_cmd(&s(&[&wav])), 2);
        assert_eq!(analyze_cmd(&s(&[&wav, "--force"])), 0);
        // checking: a folder, one file, and something that is not a song
        assert!(check_cmd(&s(&[&dir.display().to_string()])) <= 1);
        std::fs::write(dir.join("roto.txt"), "esto no es una canción").unwrap();
        assert_eq!(check_cmd(&s(&[&dir.join("roto.txt").display().to_string(), "--json"])), 2);
        assert_eq!(check_cmd(&s(&[])), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
