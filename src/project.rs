//! Projects: each song lives in its own folder ("Artist - Title") inside a library folder,
//! with its .txt, audio, video, cover and vocal/instrumental tracks.

use std::path::{Path, PathBuf};

pub fn default_library() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    home.join("UltraStar Creador")
}

/// UltraStar Deluxe / Vocaluxe / Performous song folders that exist on this computer.
pub fn detect_song_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut c: Vec<PathBuf> = vec![
        home.join(".ultrastardx/songs"),
        home.join(".local/share/ultrastardx/songs"),
        home.join(".var/app/eu.usdx.UltraStarDeluxe/.ultrastardx/songs"),
        home.join(".var/app/eu.usdx.UltraStarDeluxe/data/ultrastardx/songs"),
        home.join("Library/Application Support/UltraStarDeluxe/songs"),
        home.join(".local/share/performous/songs"),
        home.join(".local/share/vocaluxe/Songs"),
        PathBuf::from("/usr/share/ultrastardx/songs"),
        PathBuf::from("/usr/local/share/ultrastardx/songs"),
        PathBuf::from("/Applications/UltraStarDeluxe.app/Contents/songs"),
    ];
    for k in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = env(k) {
            c.push(p.join("UltraStar Deluxe").join("songs"));
            c.push(p.join("Vocaluxe").join("Songs"));
        }
    }
    if let Some(p) = env("APPDATA") {
        c.push(p.join("ultrastardx").join("songs"));
    }
    if let Some(p) = env("USERPROFILE") {
        c.push(p.join("Documents").join("UltraStar Deluxe").join("songs"));
    }
    // writable ones first
    let mut found: Vec<PathBuf> = c.into_iter().filter(|p| p.is_dir()).collect();
    found.sort_by_key(|p| std::fs::metadata(p).map(|m| m.permissions().readonly()).unwrap_or(true));
    found.dedup();
    found
}

pub fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    s.trim().trim_matches('.').to_string()
}

pub fn base_name(artist: &str, title: &str) -> String {
    let a = if artist.trim().is_empty() { "Artista" } else { artist.trim() };
    let t = if title.trim().is_empty() { "Canción" } else { title.trim() };
    safe_name(&format!("{a} - {t}"))
}

/// A new, unused folder inside the library.
pub fn new_project_dir(library: &Path, base: &str) -> PathBuf {
    let mut dir = library.join(base);
    let mut n = 2;
    while dir.exists() {
        dir = library.join(format!("{base} ({n})"));
        n += 1;
    }
    dir
}

#[derive(Clone, Debug, Default)]
pub struct SongEntry {
    pub txt: PathBuf,
    pub artist: String,
    pub title: String,
    pub has_audio: bool,
    pub has_video: bool,
    pub notes: usize,
    pub genre: String,
    pub language: String,
    pub edition: String,
    pub year: String,
    pub creator: String,
    /// files named in the .txt that aren't in the folder (or no audio at all)
    pub missing: Vec<String>,
    /// text encoding of the file when it isn't plain UTF-8
    pub old_encoding: bool,
    /// sung by two singers (P1 / P2)
    pub duet: bool,
    /// file names as the .txt gives them (#MP3, #VIDEO, #COVER, #BACKGROUND), maybe empty
    pub audio: String,
    pub video: String,
    pub cover: String,
    pub background: String,
    /// it says where its medley (the chorus) is
    pub medley: bool,
}

/// Read just enough of a .txt to list it.
pub fn read_entry(txt: &Path) -> Option<SongEntry> {
    let (text, enc) = crate::textenc::read(txt).ok()?;
    if !text.contains("#BPM") && !text.contains("#bpm") {
        return None;
    }
    let dir = txt.parent()?;
    let (mut artist, mut title, mut audio, mut video) = (String::new(), String::new(), String::new(), String::new());
    let (mut genre, mut language, mut edition, mut year, mut creator) = (String::new(), String::new(), String::new(), String::new(), String::new());
    let mut others: Vec<String> = vec![];
    let (mut cover, mut background) = (String::new(), String::new());
    let mut notes = 0;
    let mut duet = false;
    let mut medley = false;
    for l in text.lines() {
        if let Some(r) = l.strip_prefix('#') {
            if let Some((k, v)) = r.split_once(':') {
                match k.trim().to_uppercase().as_str() {
                    "ARTIST" => artist = v.trim().into(),
                    "TITLE" => title = v.trim().into(),
                    "MP3" | "AUDIO" => audio = v.trim().into(),
                    "VIDEO" => video = v.trim().into(),
                    "GENRE" => genre = v.trim().into(),
                    "LANGUAGE" => language = v.trim().into(),
                    "EDITION" => edition = v.trim().into(),
                    "YEAR" => year = v.trim().into(),
                    "CREATOR" | "AUTHOR" => creator = v.trim().into(),
                    "COVER" => {
                        cover = v.trim().to_string();
                        others.push(v.trim().into())
                    }
                    "BACKGROUND" => {
                        background = v.trim().to_string();
                        others.push(v.trim().into())
                    }
                    "VOCALS" | "INSTRUMENTAL" => others.push(v.trim().into()),
                    "P1" | "P2" | "DUETSINGERP1" | "DUETSINGERP2" => duet = true,
                    "MEDLEYSTARTBEAT" => medley = !v.trim().is_empty(),
                    _ => {}
                }
            }
        } else if l.starts_with([':', '*', 'F', 'R', 'G']) {
            notes += 1;
        } else if let Some(r) = l.strip_prefix('P') {
            // «P1» / «P 2» lines split a duet between its two singers
            duet |= matches!(r.trim(), "1" | "2" | "3");
        }
    }
    let has_audio = !audio.is_empty() && dir.join(&audio).exists();
    let (audio, video) = (audio.trim().to_string(), video.trim().to_string());
    let has_video = !video.is_empty() && dir.join(&video).exists();
    let mut missing = vec![];
    if audio.is_empty() {
        missing.push("#MP3".to_string());
    }
    for f in [audio.clone(), video.clone()].into_iter().chain(others) {
        if !f.is_empty() && !dir.join(&f).exists() {
            missing.push(f);
        }
    }
    Some(SongEntry {
        txt: txt.to_path_buf(),
        artist,
        title,
        has_audio,
        has_video,
        notes,
        genre,
        language,
        edition,
        year,
        creator,
        missing,
        old_encoding: enc != crate::textenc::Encoding::Utf8,
        duet,
        audio,
        video,
        cover,
        background,
        medley,
    })
}

/// All UltraStar songs below `root` (a few levels deep, like a song library).
pub fn scan_library(root: &Path) -> Vec<SongEntry> {
    let mut out = vec![];
    scan(root, 0, &mut out);
    out.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    out
}

fn scan(dir: &Path, depth: usize, out: &mut Vec<SongEntry>) {
    if depth > 3 || out.len() > 50_000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            scan(&p, depth + 1, out);
        } else if p.extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false) {
            if let Some(s) = read_entry(&p) {
                out.push(s);
            }
        }
    }
}
