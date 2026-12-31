//! What has been sung in the game: how many times each song, and its best score (who, when,
//! on which difficulty). Kept in the app's data folder, so it lasts between sessions and
//! doesn't depend on where the song files are (songs are known by artist and title).

use crate::project::SongEntry;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Default, PartialEq, Debug)]
pub(super) struct SongStat {
    pub artist: String,
    pub title: String,
    pub plays: u32,
    pub best: u32,
    pub best_name: String,
    /// day of the record, «2026-12-18»
    pub best_day: String,
    /// difficulty of the record (Difficulty::index)
    pub best_diff: usize,
    /// last time sung (seconds since 1970)
    pub last: u64,
    /// marked with a star
    pub fav: bool,
}

#[derive(Default)]
pub(super) struct Stats {
    pub songs: HashMap<String, SongStat>,
    /// file it is kept in (None: not saved, as in tests)
    path: Option<PathBuf>,
}

/// The name a song is known by: artist and title, ignoring case and extra spaces.
pub(super) fn key(artist: &str, title: &str) -> String {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    format!("{}\u{1f}{}", clean(artist), clean(title))
}

/// «2026-12-18» for a time in seconds since 1970 (UTC).
pub(super) fn day_of(secs: u64) -> String {
    // days to civil date (Howard Hinnant's algorithm)
    let z = (secs / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Stats {
    pub fn load() -> Stats {
        let path = crate::config::data_dir().join("estadisticas_juego.json");
        let mut s = Stats::from_json(&std::fs::read_to_string(&path).unwrap_or_default());
        s.path = Some(path);
        s
    }

    fn from_json(text: &str) -> Stats {
        let mut songs = HashMap::new();
        if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text) {
            for v in list {
                let st = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let num = |k: &str| v.get(k).and_then(serde_json::Value::as_u64).unwrap_or(0);
                let s = SongStat {
                    artist: st("artista"),
                    title: st("titulo"),
                    plays: num("veces") as u32,
                    best: num("record") as u32,
                    best_name: st("record_de"),
                    best_day: st("record_dia"),
                    best_diff: num("record_dificultad") as usize,
                    last: num("ultima"),
                    fav: v.get("favorita").and_then(serde_json::Value::as_bool).unwrap_or(false),
                };
                songs.insert(key(&s.artist, &s.title), s);
            }
        }
        Stats { songs, path: None }
    }

    fn to_json(&self) -> String {
        let mut v: Vec<&SongStat> = self.songs.values().collect();
        v.sort_by(|a, b| a.artist.cmp(&b.artist).then(a.title.cmp(&b.title)));
        let list: Vec<Value> = v
            .iter()
            .map(|s| {
                json!({
                    "artista": s.artist, "titulo": s.title, "veces": s.plays, "record": s.best,
                    "record_de": s.best_name, "record_dia": s.best_day, "record_dificultad": s.best_diff, "ultima": s.last,
                    "favorita": s.fav,
                })
            })
            .collect();
        serde_json::to_string_pretty(&Value::Array(list)).unwrap_or_default()
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, self.to_json());
        }
    }

    pub fn get(&self, e: &SongEntry) -> Option<&SongStat> {
        self.songs.get(&key(&e.artist, &e.title))
    }

    /// A song was sung: one more time, and maybe a new record. Returns true if it is one.
    pub fn record(&mut self, artist: &str, title: &str, scores: &[(String, u32)], diff: usize) -> bool {
        let at = now();
        let s = self.songs.entry(key(artist, title)).or_default();
        s.artist = artist.to_string();
        s.title = title.to_string();
        s.plays += 1;
        s.last = at;
        let mut new_best = false;
        if let Some((name, pts)) = scores.iter().max_by_key(|x| x.1) {
            if *pts > s.best {
                s.best = *pts;
                s.best_name = name.clone();
                s.best_day = day_of(at);
                s.best_diff = diff;
                new_best = true;
            }
        }
        self.save();
        new_best
    }

    /// The most sung songs, most first.
    pub fn most_sung(&self, n: usize) -> Vec<&SongStat> {
        let mut v: Vec<&SongStat> = self.songs.values().filter(|s| s.plays > 0).collect();
        v.sort_by(|a, b| b.plays.cmp(&a.plays).then(b.last.cmp(&a.last)));
        v.truncate(n);
        v
    }

    /// The highest scores, best first.
    pub fn best_scores(&self, n: usize) -> Vec<&SongStat> {
        let mut v: Vec<&SongStat> = self.songs.values().filter(|s| s.best > 0).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.best));
        v.truncate(n);
        v
    }

    /// Is this song marked with a star?
    pub fn is_fav(&self, e: &SongEntry) -> bool {
        self.get(e).map(|s| s.fav).unwrap_or(false)
    }

    /// Star or unstar a song; returns whether it is a favourite now.
    pub fn toggle_fav(&mut self, e: &SongEntry) -> bool {
        let s = self.songs.entry(key(&e.artist, &e.title)).or_default();
        s.artist = e.artist.clone();
        s.title = e.title.clone();
        s.fav = !s.fav;
        let on = s.fav;
        self.save();
        on
    }

    /// Wipe the plays and records (the favourites stay).
    pub fn clear(&mut self) {
        self.songs.retain(|_, s| s.fav);
        for s in self.songs.values_mut() {
            *s = SongStat { artist: std::mem::take(&mut s.artist), title: std::mem::take(&mut s.title), fav: true, ..Default::default() };
        }
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_and_records_are_kept() {
        let mut s = Stats::default();
        assert!(s.record("ABBA", "Waterloo", &[("Ana".into(), 6000), ("Luis".into(), 7000)], 1));
        assert!(!s.record("abba ", " waterloo", &[("Ana".into(), 6500)], 1));
        assert!(s.record("ABBA", "Waterloo", &[("Ana".into(), 9100)], 2));
        let w = &s.songs[&key("ABBA", "Waterloo")];
        assert_eq!((w.plays, w.best, w.best_name.as_str(), w.best_diff), (3, 9100, "Ana", 2));
        s.record("Otro", "Tema", &[("Luis".into(), 100)], 0);
        assert_eq!(s.most_sung(5)[0].title, "Waterloo");
        assert_eq!(s.best_scores(1)[0].best, 9100);
        // saved and read back
        let back = Stats::from_json(&s.to_json());
        assert_eq!(back.songs, s.songs);
    }

    #[test]
    fn favourites_are_kept_when_the_stats_are_wiped() {
        let mut s = Stats::default();
        let e = SongEntry { artist: "ABBA".into(), title: "Waterloo".into(), ..Default::default() };
        let o = SongEntry { artist: "Otro".into(), title: "Tema".into(), ..Default::default() };
        s.record("ABBA", "Waterloo", &[("Ana".into(), 6000)], 1);
        s.record("Otro", "Tema", &[("Ana".into(), 6000)], 1);
        assert!(s.toggle_fav(&e));
        assert!(s.is_fav(&e) && !s.is_fav(&o));
        assert!(Stats::from_json(&s.to_json()).is_fav(&e));
        s.clear();
        assert!(s.is_fav(&e) && s.get(&o).is_none());
        assert_eq!(s.get(&e).unwrap().plays, 0);
        assert!(!s.toggle_fav(&e));
    }

    #[test]
    fn days_are_written_as_dates() {
        assert_eq!(day_of(0), "1970-01-01");
        assert_eq!(day_of(1_797_552_000), "2026-12-18");
        assert_eq!(day_of(951_782_400), "2000-02-29");
    }
}
