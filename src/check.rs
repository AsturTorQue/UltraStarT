//! Checks a song before saving (and for whole libraries): overlapping notes, empty syllables,
//! phrases too long to fit on screen, missing data… and fixes what can be fixed automatically.

use crate::i18n::{t, tf};
use crate::song::{Note, NoteKind, Song};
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
    /// a phrase sung so fast it's almost impossible
    FastPhrase,
    /// spaces between syllables in odd places (double, at the start of a phrase, around «~»)
    Spacing,
    /// a long silence of the voice inside a phrase: the phrase should end there
    PauseInPhrase,
    /// so many golden notes that the score loses its meaning
    TooMuchGolden,
}

/// More syllables per second than this is nearly impossible to sing.
pub const MAX_SYLLABLES_PER_SEC: f64 = 8.0;
/// A silence this long (seconds) inside a phrase means the phrase should end there.
pub const PAUSE_BREAK_SECS: f64 = 2.0;
/// Share of the sung time in golden notes above which they stop being special.
pub const MAX_GOLDEN_SHARE: f64 = 0.20;

impl Kind {
    pub fn fixable(self) -> bool {
        matches!(self, Kind::Overlap | Kind::Empty | Kind::LongPhrase | Kind::Spacing | Kind::PauseInPhrase | Kind::TooMuchGolden)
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
            Kind::FastPhrase => t("Frases casi imposibles de cantar"),
            Kind::Spacing => t("Espacios mal puestos entre sílabas"),
            Kind::PauseInPhrase => t("Pausas largas dentro de una frase"),
            Kind::TooMuchGolden => t("Demasiadas notas doradas"),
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
            let rate = phrase_rate(song, &ph);
            if rate > MAX_SYLLABLES_PER_SEC {
                let txt: String = phrase_text(song, &ph).chars().take(30).collect();
                push(Kind::FastPhrase, Some(ph[0]), tf("«{}…» ({} sílabas por segundo)", &[txt, format!("{rate:.1}")]));
            }
            for w in ph.windows(2) {
                let (a, b) = (&song.notes[w[0]], &song.notes[w[1]]);
                let pause = song.beat_to_sec(b.start as f64) - song.beat_to_sec(a.end() as f64);
                if pause >= PAUSE_BREAK_SECS {
                    push(Kind::PauseInPhrase, Some(w[1]), tf("{} s de silencio antes de «{}»", &[format!("{pause:.1}"), b.text.trim().to_string()]));
                }
            }
        }
        for (k, &i) in idx.iter().enumerate() {
            if spacing_wrong(song, &idx, k) {
                push(Kind::Spacing, Some(i), format!("«{}»", song.notes[i].text.replace(' ', "·")));
            }
        }
        let share = golden_share(song, &idx);
        if share > MAX_GOLDEN_SHARE {
            push(Kind::TooMuchGolden, None, tf("{}% del canto", &[format!("{:.0}", share * 100.0)]));
        }
    }
    out
}

/// Sung syllables per second in a phrase (freestyle and «~» don't count).
pub fn phrase_rate(song: &Song, ph: &[usize]) -> f64 {
    let sung: Vec<&Note> = ph.iter().map(|&i| &song.notes[i]).filter(|n| n.kind != NoteKind::Freestyle && n.text.trim() != "~").collect();
    if sung.len() < 4 {
        return 0.0;
    }
    let first = sung[0];
    let last = sung[sung.len() - 1];
    let secs = song.beat_to_sec(last.end() as f64) - song.beat_to_sec(first.start as f64);
    if secs <= 0.0 {
        return 0.0;
    }
    sung.len() as f64 / secs
}

fn is_golden(k: NoteKind) -> bool {
    matches!(k, NoteKind::Golden | NoteKind::RapGolden)
}

/// Share of the sung beats that are golden.
pub fn golden_share(song: &Song, idx: &[usize]) -> f64 {
    let total: i32 = idx.iter().map(|&i| &song.notes[i]).filter(|n| n.kind != NoteKind::Freestyle).map(|n| n.len).sum();
    if total <= 0 {
        return 0.0;
    }
    let gold: i32 = idx.iter().map(|&i| &song.notes[i]).filter(|n| is_golden(n.kind)).map(|n| n.len).sum();
    gold as f64 / total as f64
}

/// Spaces: never two in a row, never at the start of a phrase, never around «~», and a word end
/// marked only once (at the end of one syllable or the start of the next, not both).
fn spacing_wrong(song: &Song, idx: &[usize], k: usize) -> bool {
    let n = &song.notes[idx[k]];
    let t = n.text.as_str();
    if t.contains("  ") {
        return true;
    }
    let first_in_phrase = k == 0 || song.notes[idx[k - 1]].line_break_after;
    if first_in_phrase && t.starts_with(' ') && t.trim() != "" {
        return true;
    }
    if t.trim() == "~" && t != "~" {
        return true;
    }
    // the word before (skipping «~») already ends with a space
    if !first_in_phrase && t.starts_with(' ') && prev_word_end(song, idx, k).map(|j| song.notes[idx[j]].text.ends_with(' ')).unwrap_or(false) {
        return true;
    }
    false
}

/// Position in `idx` of the syllable before `k` in the same phrase, skipping «~».
fn prev_word_end(song: &Song, idx: &[usize], k: usize) -> Option<usize> {
    let mut j = k;
    while j > 0 {
        j -= 1;
        if song.notes[idx[j]].line_break_after {
            return None;
        }
        if song.notes[idx[j]].text.trim() != "~" {
            return Some(j);
        }
    }
    None
}

/// How hard a song is, from 0 (very easy) to 3 (very hard), with the numbers behind it.
pub struct Difficulty {
    pub level: usize,
    pub syllables_per_sec: f64,
    pub fastest: f64,
    pub range: i32,
    pub big_jumps: usize,
}

impl Difficulty {
    pub fn label(&self) -> &'static str {
        match self.level {
            0 => t("Fácil"),
            1 => t("Media"),
            2 => t("Difícil"),
            _ => t("Muy difícil"),
        }
    }
}

pub fn difficulty(song: &Song) -> Option<Difficulty> {
    let idx = by_player(song).into_iter().next()?;
    let sung: Vec<&Note> = idx.iter().map(|&i| &song.notes[i]).filter(|n| n.kind != NoteKind::Freestyle && !matches!(n.kind, NoteKind::Rap | NoteKind::RapGolden)).collect();
    if sung.len() < 8 {
        return None;
    }
    let mut rates: Vec<f64> = phrases(song, &idx).iter().map(|ph| phrase_rate(song, ph)).filter(|r| *r > 0.0).collect();
    rates.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let avg = if rates.is_empty() { 0.0 } else { rates.iter().sum::<f64>() / rates.len() as f64 };
    let fastest = rates.last().copied().unwrap_or(0.0);
    let lo = sung.iter().map(|n| n.pitch).min().unwrap_or(0);
    let hi = sung.iter().map(|n| n.pitch).max().unwrap_or(0);
    let range = hi - lo;
    let big_jumps = sung.windows(2).filter(|w| (w[1].pitch - w[0].pitch).abs() >= 7 && w[1].start - w[0].end() <= 2).count();
    // points: speed, range and jumps
    let mut pts = 0.0;
    pts += (avg - 2.5).max(0.0) * 1.0;
    pts += ((range - 12) as f64 / 4.0).max(0.0);
    pts += (big_jumps as f64 / sung.len() as f64 * 40.0).min(2.0);
    let level = if pts < 1.0 {
        0
    } else if pts < 2.5 {
        1
    } else if pts < 4.5 {
        2
    } else {
        3
    };
    Some(Difficulty { level, syllables_per_sec: avg, fastest, range, big_jumps })
}

/// Put the phrase ends where the voice pauses: every silence of at least `min_pause` seconds,
/// plus the long-phrase rule. The old ends are replaced. Returns the number of phrases.
pub fn breaks_at_pauses(song: &mut Song, min_pause: f64) -> usize {
    song.sort_notes();
    let mut count = 0;
    for idx in by_player(song) {
        if idx.is_empty() {
            continue;
        }
        for &i in &idx {
            song.notes[i].line_break_after = false;
        }
        let mut since = 0;
        for w in idx.windows(2) {
            since += 1;
            let (a, b) = (&song.notes[w[0]], &song.notes[w[1]]);
            let pause = song.beat_to_sec(b.start as f64) - song.beat_to_sec(a.end() as f64);
            // tiny phrases only with a really long silence
            if pause >= min_pause && (since >= 3 || pause >= min_pause * 2.5) {
                song.notes[w[0]].line_break_after = true;
                since = 0;
                count += 1;
            }
        }
        count += 1;
    }
    fix(song, &[Kind::LongPhrase]);
    count
}

/// Mark the longest held notes as golden, up to about `share` of the sung time (only when
/// the song has none). Returns how many were marked.
pub fn auto_golden(song: &mut Song, share: f64) -> usize {
    let mut marked = 0;
    for idx in by_player(song) {
        if idx.iter().any(|&i| is_golden(song.notes[i].kind)) {
            continue;
        }
        let total: i32 = idx.iter().map(|&i| &song.notes[i]).filter(|n| n.kind == NoteKind::Normal).map(|n| n.len).sum();
        let mut cand: Vec<usize> = idx.iter().cloned().filter(|&i| song.notes[i].kind == NoteKind::Normal && song.notes[i].text.trim() != "~").collect();
        cand.sort_by_key(|&i| -song.notes[i].len);
        let mut got = 0;
        for i in cand {
            if (got > 0 && (got + song.notes[i].len) as f64 > total as f64 * share) || song.notes[i].len < 4 {
                break;
            }
            song.notes[i].kind = NoteKind::Golden;
            got += song.notes[i].len;
            marked += 1;
        }
    }
    marked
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
            for (k, w) in idx.windows(2).enumerate() {
                let (a, b) = (song.notes[w[0]].clone(), song.notes[w[1]].clone());
                if a.end() > b.start {
                    if b.start > a.start {
                        song.notes[w[0]].len = b.start - a.start;
                        // a short note sitting on top of a long one: the long one ends where
                        // the short one starts and the short one takes the rest of its time
                        // (up to the note after it), so nothing sung is lost
                        if a.end() > b.end() {
                            let limit = idx.get(k + 2).map(|&j| song.notes[j].start).unwrap_or(i32::MAX);
                            let end = a.end().min(limit);
                            if end > b.end() {
                                song.notes[w[1]].len = end - b.start;
                            }
                        }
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
    if kinds.contains(&Kind::Spacing) {
        for idx in by_player(song) {
            for k in 0..idx.len() {
                if !spacing_wrong(song, &idx, k) {
                    continue;
                }
                let first_in_phrase = k == 0 || song.notes[idx[k - 1]].line_break_after;
                let mut t = song.notes[idx[k]].text.clone();
                while t.contains("  ") {
                    t = t.replace("  ", " ");
                }
                if t.trim() == "~" {
                    // a space around «~» belongs to the syllable before it
                    if t.ends_with(' ') && k > 0 && !song.notes[idx[k - 1]].text.ends_with(' ') {
                        song.notes[idx[k - 1]].text.push(' ');
                    }
                    t = "~".into();
                } else if t.starts_with(' ') {
                    t = t.trim_start().to_string();
                    if !first_in_phrase {
                        if let Some(j) = prev_word_end(song, &idx, k) {
                            if !song.notes[idx[j]].text.ends_with(' ') {
                                song.notes[idx[j]].text.push(' ');
                            }
                        }
                    }
                }
                song.notes[idx[k]].text = t;
                changed += 1;
            }
        }
    }
    if kinds.contains(&Kind::PauseInPhrase) {
        for idx in by_player(song) {
            for w in idx.windows(2) {
                let (a, b) = (&song.notes[w[0]], &song.notes[w[1]]);
                let pause = song.beat_to_sec(b.start as f64) - song.beat_to_sec(a.end() as f64);
                if pause >= PAUSE_BREAK_SECS && !a.line_break_after {
                    song.notes[w[0]].line_break_after = true;
                    changed += 1;
                }
            }
        }
    }
    if kinds.contains(&Kind::TooMuchGolden) {
        for idx in by_player(song) {
            // the shortest golden notes go back to normal until the share is reasonable
            let mut gold: Vec<usize> = idx.iter().cloned().filter(|&i| is_golden(song.notes[i].kind)).collect();
            gold.sort_by_key(|&i| song.notes[i].len);
            for i in gold {
                if golden_share(song, &idx) <= MAX_GOLDEN_SHARE * 0.6 {
                    break;
                }
                song.notes[i].kind = if song.notes[i].kind == NoteKind::RapGolden { NoteKind::Rap } else { NoteKind::Normal };
                changed += 1;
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
    fn spacing_pauses_golden_and_speed() {
        let mut s = song();
        s.notes = vec![
            Note::new(0, 2, 0, "Ho"),
            Note::new(2, 2, 0, "la "),
            Note::new(4, 2, 0, " ~ "),
            Note::new(6, 2, 0, " mun"),
            Note::new(8, 2, 0, "do  "),
            // 4 s of silence at 300 BPM (0.05 s per beat) = 80 beats
            Note::new(90, 20, 2, "otra"),
            Note::new(110, 20, 2, "vez"),
        ];
        s.notes[5].kind = NoteKind::Golden;
        s.notes[6].kind = NoteKind::Golden;
        let kinds: Vec<Kind> = check(&s).iter().map(|i| i.kind).collect();
        assert!(kinds.contains(&Kind::Spacing) && kinds.contains(&Kind::PauseInPhrase) && kinds.contains(&Kind::TooMuchGolden), "{kinds:?}");
        fix(&mut s, &[Kind::Spacing, Kind::PauseInPhrase, Kind::TooMuchGolden]);
        let after: Vec<Kind> = check(&s).iter().map(|i| i.kind).collect();
        assert!(after.is_empty(), "{after:?} {:?}", s.notes);
        assert_eq!(s.notes[2].text, "~");
        assert_eq!(s.notes[3].text, "mun");
        assert!(s.notes[4].line_break_after);

        // 12 syllables in one second
        let mut f = song();
        for k in 0..12 {
            f.notes.push(Note::new(k * 2, 1, 0, "ta"));
        }
        assert!(check(&f).iter().any(|i| i.kind == Kind::FastPhrase));
        assert!(difficulty(&f).unwrap().level >= 2);
    }

    #[test]
    fn breaks_follow_the_pauses_and_golden_is_added() {
        let mut s = song();
        for k in 0..6 {
            s.notes.push(Note::new(k * 4, 3, 0, "la "));
        }
        for k in 0..6 {
            s.notes.push(Note::new(100 + k * 4, 3, 0, "la "));
        }
        s.notes[11].len = 12;
        s.notes[3].line_break_after = true; // a wrong break
        breaks_at_pauses(&mut s, 0.6);
        let ends: Vec<usize> = (0..s.notes.len()).filter(|&i| s.notes[i].line_break_after).collect();
        assert_eq!(ends, vec![5], "the only break is at the silence");
        assert!(auto_golden(&mut s, 0.15) >= 1);
        assert_eq!(s.notes[11].kind, NoteKind::Golden);
    }

    #[test]
    fn a_short_note_on_top_of_a_long_one_takes_the_rest_of_it() {
        // «do» from 10 to 30, «un» on top of it from 20 to 23, «des» at 34
        let mut s = song();
        s.notes = vec![Note::new(10, 20, 0, "do "), Note::new(20, 3, 2, "un "), Note::new(34, 4, 4, "des")];
        fix(&mut s, &[Kind::Overlap]);
        assert!(!check(&s).iter().any(|i| i.kind == Kind::Overlap), "{:?}", s.notes);
        assert_eq!((s.notes[0].start, s.notes[0].len), (10, 10));
        assert_eq!((s.notes[1].start, s.notes[1].len), (20, 10));
        // the next note close by: it stops there
        s.notes = vec![Note::new(10, 20, 0, "do "), Note::new(20, 3, 2, "un "), Note::new(26, 4, 4, "des")];
        fix(&mut s, &[Kind::Overlap]);
        assert_eq!((s.notes[1].start, s.notes[1].len), (20, 6));
    }

    #[test]
    fn same_start_notes_are_separated() {
        let mut s = song();
        s.notes = vec![Note::new(10, 4, 0, "a"), Note::new(10, 4, 0, "b"), Note::new(13, 2, 0, "c")];
        fix(&mut s, &[Kind::Overlap]);
        assert!(!check(&s).iter().any(|i| i.kind == Kind::Overlap), "{:?}", s.notes);
    }
}
