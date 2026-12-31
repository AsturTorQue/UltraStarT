//! Small internet helpers: synced lyrics from LRCLIB (a free public lyrics database)
//! and checking GitHub for a newer version of the app. Everything goes through the
//! system `curl`, which is on Linux, macOS and Windows 10+.

use crate::tools::Word;
use std::process::{Command, Stdio};

pub const REPO: &str = "AsturTorQue/UltraStarT";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version as people see it: Cargo writes a fourth number as «0.16.5+1», shown «0.16.5.1».
pub fn version_text() -> String {
    VERSION.replace('+', ".")
}

fn http_get(url: &str) -> Result<String, String> {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sSL", "--fail", "--max-time", "20", "-A"])
        .arg(format!("UltraStarT/{VERSION}"))
        .args(["-H", "Accept: application/json"])
        .arg(url)
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Save what a link gives into a file (a cover picture).
pub fn download_file(url: &str, out: &std::path::Path) -> Result<(), String> {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-sSL", "--fail", "--max-time", "60", "-A"]).arg(format!("UltraStarT/{VERSION}")).arg("-o").arg(out).arg(url).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let _ = std::fs::remove_file(out);
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(())
}

fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push_str("%20"),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

// ------------------------------------------------------------------ LRCLIB

#[derive(Clone, Debug)]
pub struct LrcResult {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration: f64,
    pub synced: Option<String>,
    pub plain: Option<String>,
}

/// Search LRCLIB by artist and title (either may be empty, not both).
pub fn lrclib_search(artist: &str, title: &str) -> Result<Vec<LrcResult>, String> {
    let mut q = vec![];
    if !title.trim().is_empty() {
        q.push(format!("track_name={}", url_encode(title.trim())));
    }
    if !artist.trim().is_empty() {
        q.push(format!("artist_name={}", url_encode(artist.trim())));
    }
    if q.is_empty() {
        return Ok(vec![]);
    }
    let body = http_get(&format!("https://lrclib.net/api/search?{}", q.join("&")))?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let s = |x: &serde_json::Value| x.as_str().map(std::string::ToString::to_string).filter(|s| !s.trim().is_empty());
    Ok(v.as_array()
        .map(|a| {
            a.iter()
                .map(|r| LrcResult {
                    artist: s(&r["artistName"]).unwrap_or_default(),
                    title: s(&r["trackName"]).unwrap_or_default(),
                    album: s(&r["albumName"]).unwrap_or_default(),
                    duration: r["duration"].as_f64().unwrap_or(0.0),
                    synced: s(&r["syncedLyrics"]),
                    plain: s(&r["plainLyrics"]),
                })
                .filter(|r| r.synced.is_some() || r.plain.is_some())
                .collect()
        })
        .unwrap_or_default())
}

/// "[01:02.34] text" lines → (seconds, text). Lines without a time are skipped.
pub fn parse_lrc(lrc: &str) -> Vec<(f64, String)> {
    let mut out = vec![];
    for line in lrc.lines() {
        let mut rest = line.trim();
        let mut times = vec![];
        while let Some(r) = rest.strip_prefix('[') {
            let Some(end) = r.find(']') else { break };
            let tag = &r[..end];
            rest = r[end + 1..].trim_start();
            let Some((m, s)) = tag.split_once(':') else { continue };
            if let (Ok(m), Ok(s)) = (m.trim().parse::<f64>(), s.trim().parse::<f64>()) {
                times.push(m * 60.0 + s);
            }
        }
        for t in times {
            out.push((t, rest.trim().to_string()));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Spread each line's words over the time until the next line, so they can be placed on
/// the notes like Whisper's words. Empty lines (instrumental breaks) only end the previous one.
pub fn lines_to_words(lines: &[(f64, String)], offset: f64, song_end: f64) -> Vec<Word> {
    let mut words = vec![];
    for (k, (t0, text)) in lines.iter().enumerate() {
        let ws: Vec<&str> = text.split_whitespace().collect();
        if ws.is_empty() {
            continue;
        }
        let next = lines.get(k + 1).map(|l| l.0).unwrap_or(song_end.max(t0 + 4.0));
        let chars: usize = ws.iter().map(|w| w.chars().count() + 1).sum();
        // a line is rarely sung slower than ~4 characters per second
        let span = (next - t0).min(chars as f64 / 4.0 + 1.0).max(0.3) - 0.1;
        let mut t = t0 + offset;
        for (i, w) in ws.iter().enumerate() {
            let d = span * (w.chars().count() + 1) as f64 / chars as f64;
            words.push(Word { text: w.to_string(), start: t, end: t + d * 0.9, line_end: i + 1 == ws.len() });
            t += d;
        }
    }
    words
}

// ------------------------------------------------------------------ updates

/// (version tag, page to download it) when GitHub has a newer release than this one.
pub fn newer_release() -> Option<(String, String)> {
    let body = http_get(&format!("https://api.github.com/repos/{REPO}/releases/latest")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    let url = v["html_url"].as_str().map(std::string::ToString::to_string).unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest"));
    is_newer(&tag, VERSION).then_some((tag, url))
}

/// The newest yt-dlp published (its version, like "2025.12.08").
pub fn latest_ytdlp() -> Option<String> {
    let body = http_get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest").ok()?;
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v["tag_name"].as_str().map(|s| s.trim().to_string())
}

/// The newest stable ffmpeg (like "8.0.1"), from the tags of its official mirror.
pub fn latest_ffmpeg() -> Option<String> {
    let body = http_get("https://api.github.com/repos/FFmpeg/FFmpeg/tags?per_page=100").ok()?;
    newest_ffmpeg_tag(&body)
}

/// Of the tags "n8.0.1", "n8.1-dev", "n7.1"… the highest stable one, without the "n".
fn newest_ffmpeg_tag(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.as_array()?
        .iter()
        .filter_map(|t| t["name"].as_str()?.strip_prefix('n'))
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .max_by(|a, b| if is_newer(a, b) { std::cmp::Ordering::Greater } else if is_newer(b, a) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal })
        .map(str::to_string)
}

/// Is version `installed` older than `latest`? None when they can't be compared (a
/// development build of ffmpeg, «N-118896-g…»).
pub fn is_outdated(installed: &str, latest: &str) -> Option<bool> {
    if version_parts(installed).is_empty() || version_parts(latest).is_empty() {
        return None;
    }
    Some(is_newer(latest, installed))
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (a, b) = (version_parts(candidate), version_parts(current));
    if a.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn open_url(url: &str) {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    let _ = c.arg(url).stdin(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lrc_lines() {
        let l = parse_lrc("[ar:Someone]\n[00:12.50] Hola mundo\n[00:15.00]\n[01:02.25][01:30.00] otra vez\n");
        assert_eq!(l.len(), 4);
        assert!((l[0].0 - 12.5).abs() < 1e-9 && l[0].1 == "Hola mundo");
        assert_eq!(l[1].1, "");
        assert!((l[2].0 - 62.25).abs() < 1e-9 && l[3].0 == 90.0);
        let w = lines_to_words(&l, 0.5, 120.0);
        assert_eq!(w.len(), 6);
        assert!((w[0].start - 13.0).abs() < 1e-9);
        assert!(w[1].line_end && !w[0].line_end);
        assert!(w[1].end <= 15.5, "a line ends before the next one");
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
        // a fourth number, written «0.16.5+1» by Cargo and tagged «v0.16.5.1»
        assert!(is_newer("v0.16.5.1", "0.16.5"));
        assert!(!is_newer("v0.16.5.1", "0.16.5+1"));
        assert!(is_newer("v0.16.6", "0.16.5+1"));
        assert_eq!(url_encode("Ñu & co"), "%C3%91u%20%26%20co");
    }

    #[test]
    fn finds_the_newest_ffmpeg_and_what_is_outdated() {
        let tags = r#"[{"name":"n8.1-dev"},{"name":"n8.0.1"},{"name":"n8.0"},{"name":"n10.0"},{"name":"n7.1.2"},{"name":"v1"}]"#;
        assert_eq!(newest_ffmpeg_tag(tags).as_deref(), Some("10.0"));
        assert_eq!(newest_ffmpeg_tag("[]"), None);
        assert_eq!(is_outdated("7.1.1-static", "8.0.1"), Some(true));
        assert_eq!(is_outdated("8.0.1", "8.0.1"), Some(false));
        assert_eq!(is_outdated("2025.12.08", "2025.11.12"), Some(false));
        assert_eq!(is_outdated("N-118896-g9f0970ee35-20250317", "8.0.1"), None);
    }
}
