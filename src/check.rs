//! Checks a song before saving (and for whole libraries): overlapping notes, empty syllables,
//! phrases too long to fit on screen, missing data… and fixes what can be fixed automatically.

use crate::i18n::{t, tf};
use crate::song::{Note, Song};
use std::path::Path;

/// A phrase with more characters than this doesn't fit on one line in UltraStar.
pub const MAX_PHRASE_CHARS: usize = 48;
/// …or with more notes than this.
pub const MAX_PHRASE_NOTES: usize = 24;
/// …or longer than this (seconds).
pub const MAX_PHRASE_SECS: f64 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Kind {
    Overlap,
    Empty,
    LongPhrase,
    BeforeStart,
    AfterEnd,
    BeforeAudio,
    NoTitle,
    NoArtist,
    NoAudio,
    MissingFile,
    BadBpm,
    NoNotes,
}

impl Kind {
    pub fn fixable(self) -> bool {
        matches!(self, Kind::Overlap | Kind::Empty | Kind::LongPhrase)
    }
    /// Serious problems: UltraStar may refuse the song or show it badly.
    pub fn serious(self) -> bool {
        matches!(self, Kind::Overlap | Kind::NoTitle | Kind::NoArtist | Kind::NoAudio | Kind::MissingFile | Kind::BadBpm | Kind::NoNotes | Kind::BeforeAudio)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Overlap => t("Notas que se pisan"),
            Kind::Empty => t("Sílabas vacías"),
            Kind::LongPhrase => t("Frases demasiado largas"),
            Kind::BeforeStart => t("Notas antes del inicio (#START)"),
            Kind::AfterEnd => t("Notas después del fin (#END)"),
            Kind::BeforeAudio => t("Notas antes de que empiece el audio"),
            Kind::NoTitle => t("Falta el título"),
            Kind::NoArtist => t("Falta el artista"),
            Kind::NoAudio => t("Falta el archivo de audio"),
            Kind::MissingFile => t("Archivo que no existe"),
            Kind::BadBpm => t("BPM fuera de lo normal"),
            Kind::NoNotes => t("No hay notas"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub kind: Kind,
    /// index of the note it refers to, if any
    pub note: Option<usize>,
    pub detail: String,
}

fn by_player(song: &Song) -> Vec<Vec<usize>> {
    let players = if song.duet { 2 } else { 1 };
    (0..players)
        .map(|p| {
            let mut v: Vec<usize> = (0..song.notes.len()).filter(|&i| !song.duet || song.notes[i].player == p as u8).collect();
            v.sort_by_key(|&i| song.notes[i].start);
            v
        })
        .collect()
}

fn phrases(song: &Song, idx: &[usize]) -> Vec<Vec<usize>> {
    let mut out = vec![];
    let mut cur = vec![];
    for &i in idx {
        cur.push(i);
        if song.notes[i].line_break_after {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn phrase_text(song: &Song, ph: &[usize]) -> String {
    ph.iter().map(|&i| song.notes[i].text.as_str()).collect::<String>().replace('~', "").trim().to_string()
}

fn phrase_too_long(song: &Song, ph: &[usize]) -> bool {
    if ph.len() < 2 {
        return false;
    }
    let first = &song.notes[ph[0]];
    let last = &song.notes[*ph.last().unwrap()];
    let secs = song.beat_to_sec(last.end() as f64) - song.beat_to_sec(first.start as f64);
    phrase_text(song, ph).chars().count() > MAX_PHRASE_CHARS || ph.len() > MAX_PHRASE_NOTES || secs > MAX_PHRASE_SECS
}

/// Everything that looks wrong in the song itself (no files needed).
pub fn check(song: &Song) -> Vec<Issue> {
    let mut out = vec![];
    let mut push = |kind, note, detail: String| out.push(Issue { kind, note, detail });
    if song.title.trim().is_empty() {
        push(Kind::NoTitle, None, String::new());
    }
    if song.artist.trim().is_empty() {
        push(Kind::NoArtist, None, String::new());
    }
    if song.audio_file.trim().is_empty() {
        push(Kind::NoAudio, None, String::new());
    }
    if !(10.0..=2000.0).contains(&song.bpm) {
        push(Kind::BadBpm, None, format!("#BPM {:.2}", song.bpm));
    }
    if song.notes.is_empty() {
        push(Kind::NoNotes, None, String::new());
        return out;
    }
    for idx in by_player(song) {
        for w in idx.windows(2) {
            let (a, b) = (&song.notes[w[0]], &song.notes[w[1]]);
            if a.end() > b.start {
                push(Kind::Overlap, Some(w[1]), tf("«{}» y «{}» en el pulso {}", &[a.text.trim().to_string(), b.text.trim().to_string(), b.start.to_string()]));
            }
        }
        for &i in &idx {
            let n = &song.notes[i];
            if n.text.trim().is_empty() {
                push(Kind::Empty, Some(i), tf("pulso {}", &[n.start.to_string()]));
            }
            let s = song.beat_to_sec(n.start as f64);
            if s < 0.0 {
                push(Kind::BeforeAudio, Some(i), format!("{s:.2} s"));
            } else if song.start > 0.0 && s < song.start {
                push(Kind::BeforeStart, Some(i), format!("{s:.2} s"));
            }
            if song.end > 0.0 && song.beat_to_sec(n.end() as f64) > song.end / 1000.0 + 0.01 {
                push(Kind::AfterEnd, Some(i), format!("{:.2} s", song.beat_to_sec(n.end() as f64)));
            }
        }
        for ph in phrases(song, &idx) {
            if phrase_too_long(song, &ph) {
                let txt: String = phrase_text(song, &ph).chars().take(40).collect();
                push(Kind::LongPhrase, Some(ph[0]), tf("«{}…» ({} notas)", &[txt, ph.len().to_string()]));
            }
        }
    }
    out
}

/// Files named in the song that aren't in its folder.
pub fn check_files(song: &Song, dir: &Path) -> Vec<Issue> {
    let mut out = vec![];
    for f in [&song.audio_file, &song.cover, &song.background, &song.video, &song.vocals_file, &song.instrumental_file] {
        if !f.trim().is_empty() && !dir.join(f.trim()).exists() {
            out.push(Issue { kind: Kind::MissingFile, note: None, detail: f.trim().to_string() });
        }
    }
    out
}

/// Fix the problems that have a safe automatic fix. Returns how many things were changed.
pub fn fix(song: &mut Song, kinds: &[Kind]) -> usize {
    let mut changed = 0;
    song.sort_notes();
    if kinds.contains(&Kind::Empty) {
        for n in song.notes.iter_mut() {
            if n.text.trim().is_empty() {
                n.text = "~".into();
                changed += 1;
            }
        }
    }
    if kinds.contains(&Kind::Overlap) {
        for idx in by_player(song) {
            for w in idx.windows(2) {
                let (a, b) = (song.notes[w[0]].clone(), song.notes[w[1]].clone());
                if a.end() > b.start {
                    if b.start > a.start {
                        song.notes[w[0]].len = b.start - a.start;
                    } else {
                        // same start: make room by pushing the second one after the first
                        song.notes[w[0]].len = a.len.max(1);
                        song.notes[w[1]].start = a.start + song.notes[w[0]].len;
                    }
                    changed += 1;
                }
            }
            // pushing notes can create new overlaps further on
            for w in idx.windows(2) {
                let end = song.notes[w[0]].end();
                if end > song.notes[w[1]].start {
                    song.notes[w[1]].start = end;
                }
            }
        }
    }
    if kinds.contains(&Kind::LongPhrase) {
        for _round in 0..8 {
            let mut split_any = false;
            for idx in by_player(song) {
                for ph in phrases(song, &idx) {
                    if phrase_too_long(song, &ph) {
                        if let Some(k) = best_split(song, &ph) {
                            song.notes[ph[k]].line_break_after = true;
                            changed += 1;
                            split_any = true;
                        }
                    }
                }
            }
            if !split_any {
                break;
            }
        }
    }
    song.sort_notes();
    changed
}

/// Where to cut a phrase in two: the biggest pause near the middle, preferably after a word ends.
fn best_split(song: &Song, ph: &[usize]) -> Option<usize> {
    if ph.len() < 2 {
        return None;
    }
    let n = ph.len();
    let mut best = None;
    let mut best_score = f64::MIN;
    for k in 0..n - 1 {
        let a: &Note = &song.notes[ph[k]];
        let b: &Note = &song.notes[ph[k + 1]];
        let pause = (b.start - a.end()).max(0) as f64;
        let mid = 1.0 - ((k as f64 + 1.0) / n as f64 - 0.5).abs() * 2.0; // 1 in the middle, 0 at the ends
        let word_end = a.text.ends_with(' ') || b.text.starts_with(' ');
        let score = pause * 2.0 + mid * 6.0 + if word_end { 4.0 } else { 0.0 };
        if score > best_score {
            best_score = score;
            best = Some(k);
        }
    }
    best
}

/// Short summary like "2 notas que se pisan · 1 frase demasiado larga".
pub fn summary(issues: &[Issue]) -> String {
    let mut counts: std::collections::BTreeMap<Kind, usize> = Default::default();
    for i in issues {
        *counts.entry(i.kind).or_default() += 1;
    }
    counts.iter().map(|(k, n)| format!("{} ({n})", k.label())).collect::<Vec<_>>().join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Song {
        let mut s = Song::default();
        s.title = "t".into();
        s.artist = "a".into();
        s.audio_file = "x.mp3".into();
        s.bpm = 300.0;
        s.gap = 1000.0;
        s
    }

    #[test]
    fn finds_and_fixes_overlaps_and_empty_syllables() {
        let mut s = song();
        s.notes = vec![Note::new(0, 6, 0, "Ho"), Note::new(4, 4, 2, ""), Note::new(8, 2, 4, "la")];
        let issues = check(&s);
        assert!(issues.iter().any(|i| i.kind == Kind::Overlap));
        assert!(issues.iter().any(|i| i.kind == Kind::Empty));
        fix(&mut s, &[Kind::Overlap, Kind::Empty]);
        let after = check(&s);
        assert!(after.is_empty(), "{after:?}");
        assert_eq!(s.notes[0].len, 4);
        assert_eq!(s.notes[1].text, "~");
    }

    #[test]
    fn splits_long_phrases() {
        let mut s = song();
        for k in 0..40 {
            s.notes.push(Note::new(k * 4, 3, 0, "pa "));
        }
        assert!(check(&s).iter().any(|i| i.kind == Kind::LongPhrase));
        fix(&mut s, &[Kind::LongPhrase]);
        assert!(!check(&s).iter().any(|i| i.kind == Kind::LongPhrase));
        assert!(s.notes.iter().filter(|n| n.line_break_after).count() >= 2);
    }

    #[test]
    fn same_start_notes_are_separated() {
        let mut s = song();
        s.notes = vec![Note::new(10, 4, 0, "a"), Note::new(10, 4, 0, "b"), Note::new(13, 2, 0, "c")];
        fix(&mut s, &[Kind::Overlap]);
        assert!(!check(&s).iter().any(|i| i.kind == Kind::Overlap), "{:?}", s.notes);
    }
}
