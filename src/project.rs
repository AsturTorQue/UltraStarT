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

/// A name any system accepts for a file or folder: without forbidden signs, without spaces or
/// dots at the ends (Windows drops them) and not too long.
pub fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let ends = |c: char| c == '.' || c.is_whitespace();
    let s = s.trim_matches(ends);
    // (255 bytes at most, and an ending such as « [INSTR].wav» comes after)
    let mut end = s.len().min(180);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].trim_end_matches(ends).to_string()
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
    /// when its .txt arrived in the folder (seconds since 1970)
    pub added: u64,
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
                        others.push(v.trim().into());
                    }
                    "BACKGROUND" => {
                        background = v.trim().to_string();
                        others.push(v.trim().into());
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
        added: std::fs::metadata(txt).map(|m| added_at(&m)).unwrap_or(0),
    })
}

/// When a file was put where it is: its creation date (saving changes in it keeps it), or the
/// date of its last change on disks that don't know the other.
fn added_at(m: &std::fs::Metadata) -> u64 {
    let secs = |t: std::io::Result<std::time::SystemTime>| t.ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs()).filter(|s| *s > 0);
    secs(m.created()).or_else(|| secs(m.modified())).unwrap_or(0)
}

/// All UltraStar songs below `root` (a few levels deep, like a song library).
pub fn scan_library(root: &Path) -> Vec<SongEntry> {
    let mut out = vec![];
    scan(root, 0, &mut out);
    out.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    save_cache();
    out
}

// ------------------------------------------------------------------ what was read, kept
//
// Reading every .txt of a big collection takes a while, so what was read of each song is kept
// (also on disk, for the next time). It is only used while nothing has changed: the .txt has
// the same date and size, and its folder the same date. A folder's date changes when a file is
// added to it, deleted or renamed, which is what «has its audio / what is missing» depends on.

struct Cached {
    txt_m: u64,
    txt_len: u64,
    dir_m: u64,
    entry: Option<SongEntry>,
}

type Cache = std::collections::HashMap<PathBuf, Cached>;

fn cache() -> &'static std::sync::Mutex<(Cache, bool)> {
    static C: std::sync::OnceLock<std::sync::Mutex<(Cache, bool)>> = std::sync::OnceLock::new();
    C.get_or_init(|| std::sync::Mutex::new((load_cache(), false)))
}

fn cache_path() -> PathBuf {
    crate::config::data_dir().join("cache_canciones.json")
}

/// When a file or folder was last changed (in nanoseconds) and its size.
fn stamp(p: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64;
    Some((t, m.len()))
}

/// `read_entry`, but without reading the file again when it hasn't changed.
pub fn read_entry_cached(txt: &Path) -> Option<SongEntry> {
    let Some((txt_m, txt_len)) = stamp(txt) else { return read_entry(txt) };
    let dir_m = txt.parent().and_then(stamp).map(|x| x.0).unwrap_or(0);
    if let Ok(c) = cache().lock() {
        if let Some(k) = c.0.get(txt) {
            if k.txt_m == txt_m && k.txt_len == txt_len && k.dir_m == dir_m {
                // (the date isn't kept on disk: a song moved in place of another has its own)
                let added = std::fs::metadata(txt).map(|m| added_at(&m)).unwrap_or(0);
                return k.entry.clone().map(|e| SongEntry { added, ..e });
            }
        }
    }
    let entry = read_entry(txt);
    if let Ok(mut c) = cache().lock() {
        c.0.insert(txt.to_path_buf(), Cached { txt_m, txt_len, dir_m, entry: entry.clone() });
        c.1 = true;
    }
    entry
}

fn load_cache() -> Cache {
    let mut out = Cache::new();
    let Ok(text) = std::fs::read_to_string(cache_path()) else { return out };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return out };
    if v["v"].as_u64() != Some(1) {
        return out;
    }
    let st = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or_default().to_string();
    let b = |x: &serde_json::Value, k: &str| x[k].as_bool().unwrap_or(false);
    for s in v["songs"].as_array().into_iter().flatten() {
        let Some(path) = s["p"].as_str() else { continue };
        let txt = PathBuf::from(path);
        let e = &s["e"];
        let entry = e.is_object().then(|| SongEntry {
            txt: txt.clone(),
            artist: st(e, "artist"),
            title: st(e, "title"),
            has_audio: b(e, "has_audio"),
            has_video: b(e, "has_video"),
            notes: e["notes"].as_u64().unwrap_or(0) as usize,
            genre: st(e, "genre"),
            language: st(e, "language"),
            edition: st(e, "edition"),
            year: st(e, "year"),
            creator: st(e, "creator"),
            missing: e["missing"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect(),
            old_encoding: b(e, "old_encoding"),
            duet: b(e, "duet"),
            audio: st(e, "audio"),
            video: st(e, "video"),
            cover: st(e, "cover"),
            background: st(e, "background"),
            medley: b(e, "medley"),
            added: 0,
        });
        let n = |k: &str| s[k].as_u64().unwrap_or(0);
        out.insert(txt, Cached { txt_m: n("tm"), txt_len: n("tl"), dir_m: n("dm"), entry });
    }
    out
}

/// Write what was read to disk (only if something new was read).
pub fn save_cache() {
    use serde_json::json;
    let Ok(mut c) = cache().lock() else { return };
    if !c.1 {
        return;
    }
    // songs that are gone are left out
    c.0.retain(|p, _| p.exists());
    let songs: Vec<serde_json::Value> = c
        .0
        .iter()
        .map(|(p, k)| {
            let e = k.entry.as_ref().map(|e| {
                json!({
                    "artist": e.artist, "title": e.title, "has_audio": e.has_audio, "has_video": e.has_video,
                    "notes": e.notes, "genre": e.genre, "language": e.language, "edition": e.edition, "year": e.year,
                    "creator": e.creator, "missing": e.missing, "old_encoding": e.old_encoding, "duet": e.duet,
                    "audio": e.audio, "video": e.video, "cover": e.cover, "background": e.background, "medley": e.medley,
                })
            });
            json!({ "p": p.to_string_lossy(), "tm": k.txt_m, "tl": k.txt_len, "dm": k.dir_m, "e": e })
        })
        .collect();
    let path = cache_path();
    if crate::files::write_whole(&path, json!({ "v": 1, "songs": songs }).to_string()).is_ok() {
        c.1 = false;
    }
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
            if let Some(s) = read_entry_cached(&p) {
                out.push(s);
            }
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn names_any_system_accepts() {
        assert_eq!(safe_name(" AC/DC: ¿Qué? "), "AC_DC_ ¿Qué_");
        assert_eq!(safe_name("Fin . ."), "Fin");
        assert_eq!(safe_name("a\tb\n"), "a_b_");
        assert!(safe_name(&"ñ".repeat(300)).len() <= 180);
    }

    #[test]
    fn what_was_read_is_kept_until_the_song_changes() {
        let dir = std::env::temp_dir().join(format!("usc_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let txt = dir.join("a.txt");
        std::fs::write(&txt, "#TITLE:Uno\n#ARTIST:A\n#MP3:a.mp3\n#BPM:300\n: 0 2 0 la\nE\n").unwrap();
        let e = read_entry_cached(&txt).unwrap();
        assert_eq!(e.title, "Uno");
        assert!(!e.has_audio);
        // the same, from what was kept
        let again = read_entry_cached(&txt).unwrap();
        assert_eq!(again.title, "Uno");
        assert!(again.added > 0 && again.added == e.added);
        // the audio appears in the folder: read again
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("a.mp3"), b"x").unwrap();
        assert!(read_entry_cached(&txt).unwrap().has_audio);
        // the .txt changes: read again
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&txt, "#TITLE:Dos larga\n#ARTIST:A\n#MP3:a.mp3\n#BPM:300\n: 0 2 0 la\nE\n").unwrap();
        assert_eq!(read_entry_cached(&txt).unwrap().title, "Dos larga");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
