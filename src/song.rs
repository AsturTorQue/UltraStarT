//! UltraStar song model: notes, tags, reading and writing the .txt format.

use crate::i18n::{t, tf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoteKind {
    Normal,
    Golden,
    Freestyle,
    Rap,
    RapGolden,
}

impl NoteKind {
    pub const ALL: [NoteKind; 5] = [
        NoteKind::Normal,
        NoteKind::Golden,
        NoteKind::Freestyle,
        NoteKind::Rap,
        NoteKind::RapGolden,
    ];
    pub fn symbol(self) -> &'static str {
        match self {
            NoteKind::Normal => ":",
            NoteKind::Golden => "*",
            NoteKind::Freestyle => "F",
            NoteKind::Rap => "R",
            NoteKind::RapGolden => "G",
        }
    }
    pub fn from_symbol(c: char) -> Option<NoteKind> {
        Some(match c {
            ':' => NoteKind::Normal,
            '*' => NoteKind::Golden,
            'F' => NoteKind::Freestyle,
            'R' => NoteKind::Rap,
            'G' => NoteKind::RapGolden,
            _ => return None,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            NoteKind::Normal => t("Normal"),
            NoteKind::Golden => t("Dorada"),
            NoteKind::Freestyle => t("Libre (freestyle)"),
            NoteKind::Rap => t("Rap"),
            NoteKind::RapGolden => t("Rap dorado"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub start: i32,
    pub len: i32,
    /// UltraStar pitch: 0 = C4 (MIDI 60)
    pub pitch: i32,
    pub text: String,
    pub kind: NoteKind,
    pub line_break_after: bool,
    /// 0 = P1, 1 = P2 (duets)
    pub player: u8,
}

impl Note {
    pub fn new(start: i32, len: i32, pitch: i32, text: &str) -> Note {
        Note {
            start,
            len: len.max(1),
            pitch,
            text: text.to_string(),
            kind: NoteKind::Normal,
            line_break_after: false,
            player: 0,
        }
    }
    /// A «~» note: it holds the syllable of the note before (one syllable over several notes).
    pub fn is_hold(&self) -> bool {
        self.text.trim() == "~"
    }

    pub fn end(&self) -> i32 {
        self.start + self.len
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub audio_file: String,
    pub vocals_file: String,
    pub instrumental_file: String,
    pub cover: String,
    pub background: String,
    pub video: String,
    pub video_gap: f64,
    pub language: String,
    pub genre: String,
    pub year: String,
    pub edition: String,
    pub creator: String,
    pub bpm: f64,
    /// milliseconds
    pub gap: f64,
    pub preview_start: f64,
    /// #START: seconds of audio skipped before the song begins
    pub start: f64,
    /// #END: milliseconds where the song stops (0 = until the end of the audio)
    pub end: f64,
    pub medley_start: Option<i32>,
    pub medley_end: Option<i32>,
    pub duet: bool,
    pub p1_name: String,
    pub p2_name: String,
    pub extra_tags: Vec<(String, String)>,
    pub notes: Vec<Note>,
}

impl Default for Song {
    fn default() -> Self {
        Song {
            title: String::new(),
            artist: String::new(),
            audio_file: String::new(),
            vocals_file: String::new(),
            instrumental_file: String::new(),
            cover: String::new(),
            background: String::new(),
            video: String::new(),
            video_gap: 0.0,
            language: "Spanish".into(),
            genre: String::new(),
            year: String::new(),
            edition: String::new(),
            creator: String::new(),
            bpm: 300.0,
            gap: 0.0,
            preview_start: 0.0,
            start: 0.0,
            end: 0.0,
            medley_start: None,
            medley_end: None,
            duet: false,
            p1_name: t("Cantante 1").into(),
            p2_name: t("Cantante 2").into(),
            extra_tags: vec![],
            notes: vec![],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatVersion {
    Classic,
    V110,
}

pub const NOTE_NAMES: [&str; 12] = [
    "Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si",
];

pub const NOTE_NAMES_EN: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// German names: B is the note English calls B♭ (A#), and H is English B.
pub const NOTE_NAMES_DE: [&str; 12] = ["C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "B", "H"];

/// How notes are named: automatic (by the language), Latin (Do Re Mi), English (C D E) or German (… A B H).
pub const NOTATION_AUTO: usize = 0;
pub const NOTATION_LATIN: usize = 1;
pub const NOTATION_ENGLISH: usize = 2;
pub const NOTATION_GERMAN: usize = 3;
pub const NOTATION_KEYS: [&str; 4] = ["auto", "latina", "anglosajona", "alemana"];

static NOTATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(NOTATION_AUTO);

pub fn notation() -> usize {
    NOTATION.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_notation(n: usize) {
    NOTATION.store(n.min(NOTATION_GERMAN), std::sync::atomic::Ordering::Relaxed);
}

/// The notation actually used: «automatic» follows the interface language.
pub fn notation_for(choice: usize, lang: usize) -> usize {
    match choice {
        NOTATION_AUTO => match lang {
            1 => NOTATION_ENGLISH,
            4 => NOTATION_GERMAN,
            _ => NOTATION_LATIN,
        },
        n => n,
    }
}

pub fn note_name(n: usize) -> &'static str {
    match notation_for(notation(), crate::i18n::lang()) {
        NOTATION_ENGLISH => NOTE_NAMES_EN[n % 12],
        NOTATION_GERMAN => NOTE_NAMES_DE[n % 12],
        _ => NOTE_NAMES[n % 12],
    }
}

pub fn midi_name(midi: i32) -> String {
    let n = midi.rem_euclid(12) as usize;
    let oct = midi.div_euclid(12) - 1;
    format!("{}{}", note_name(n), oct)
}

/// A number as UltraStar writes it (comma, no zeros at the end), with at most `dec` decimals.
fn fmt_num(v: f64, dec: usize) -> String {
    let s = format!("{v:.dec$}");
    if !s.contains('.') {
        return s;
    }
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    s.replace('.', ",")
}

fn parse_num(s: &str) -> Option<f64> {
    // («inf» and «nan» are numbers for the computer, not for a song)
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

impl Song {
    pub fn beat_secs(&self) -> f64 {
        15.0 / self.bpm.max(1.0)
    }
    pub fn beat_to_sec(&self, beat: f64) -> f64 {
        self.gap / 1000.0 + beat * self.beat_secs()
    }
    pub fn sec_to_beat(&self, sec: f64) -> f64 {
        (sec - self.gap / 1000.0) / self.beat_secs()
    }

    pub fn sort_notes(&mut self) {
        self.notes
            .sort_by(|a, b| a.player.cmp(&b.player).then(a.start.cmp(&b.start)));
    }

    /// Lines (phrases) as index ranges for one player.
    pub fn lines(&self, player: u8) -> Vec<Vec<usize>> {
        let mut out = vec![];
        let mut cur = vec![];
        for (i, n) in self.notes.iter().enumerate() {
            if n.player != player {
                continue;
            }
            cur.push(i);
            if n.line_break_after {
                out.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }

    /// The beat where the last note of `line` ends (`or` when it has no notes).
    pub fn line_end_or(&self, line: &[usize], or: i32) -> i32 {
        line.iter().map(|&i| self.notes[i].end()).max().unwrap_or(or)
    }

    /// The beat where the last note of `line` ends (0 when it has no notes).
    pub fn line_end(&self, line: &[usize]) -> i32 {
        self.line_end_or(line, 0)
    }

    /// The phrase being sung at `beat`: the first one that hasn't ended yet (else the last one).
    pub fn line_at(&self, lines: &[Vec<usize>], beat: f64) -> usize {
        lines
            .iter()
            .position(|l| l.last().map(|&i| self.notes[i].end() as f64 > beat).unwrap_or(false))
            .unwrap_or(lines.len().saturating_sub(1))
    }

    pub fn to_txt(&self, version: FormatVersion) -> String {
        let mut s = String::new();
        let mut tag = |k: &str, v: &str| {
            if !v.trim().is_empty() {
                s.push_str(&format!("#{}:{}\n", k, v.trim()));
            }
        };
        if version == FormatVersion::V110 {
            tag("VERSION", "1.1.0");
        }
        tag("TITLE", &self.title);
        tag("ARTIST", &self.artist);
        if self.duet {
            tag("P1", &self.p1_name);
            tag("P2", &self.p2_name);
        }
        tag("MP3", &self.audio_file);
        if version == FormatVersion::V110 {
            tag("AUDIO", &self.audio_file);
            tag("VOCALS", &self.vocals_file);
            tag("INSTRUMENTAL", &self.instrumental_file);
        }
        tag("COVER", &self.cover);
        tag("BACKGROUND", &self.background);
        tag("VIDEO", &self.video);
        if !self.video.is_empty() && self.video_gap != 0.0 {
            tag("VIDEOGAP", &fmt_num(self.video_gap, 3));
        }
        tag("LANGUAGE", &self.language);
        tag("GENRE", &self.genre);
        tag("YEAR", &self.year);
        tag("EDITION", &self.edition);
        tag("CREATOR", &self.creator);
        if self.preview_start > 0.0 {
            tag("PREVIEWSTART", &fmt_num(self.preview_start, 2));
        }
        if self.start > 0.0 {
            tag("START", &fmt_num(self.start, 2));
        }
        if self.end > 0.0 {
            tag("END", &fmt_num(self.end, 0));
        }
        if let (Some(a), Some(b)) = (self.medley_start, self.medley_end) {
            tag("MEDLEYSTARTBEAT", &a.to_string());
            tag("MEDLEYENDBEAT", &b.to_string());
        }
        for (k, v) in &self.extra_tags {
            tag(k, v);
        }
        tag("BPM", &fmt_num(self.bpm, 4));
        tag("GAP", &fmt_num(self.gap, 0));

        let players: Vec<u8> = if self.duet { vec![0, 1] } else { vec![0] };
        for p in players {
            let idx: Vec<usize> = (0..self.notes.len())
                .filter(|&i| !self.duet || self.notes[i].player == p)
                .collect();
            if self.duet {
                s.push_str(&format!("P{}\n", p + 1));
            }
            let mut sorted = idx;
            sorted.sort_by_key(|&i| self.notes[i].start);
            for (k, &i) in sorted.iter().enumerate() {
                let n = &self.notes[i];
                let text = if n.text.is_empty() { "~" } else { n.text.as_str() };
                s.push_str(&format!(
                    "{} {} {} {} {}\n",
                    n.kind.symbol(),
                    n.start,
                    n.len.max(1),
                    n.pitch,
                    text
                ));
                if n.line_break_after {
                    if let Some(&j) = sorted.get(k + 1) {
                        let next = &self.notes[j];
                        let brk = n.end().min(next.start).max(n.start);
                        s.push_str(&format!("- {}\n", brk));
                    }
                }
            }
        }
        s.push_str("E\n");
        s
    }

    pub fn from_txt(text: &str) -> Result<Song, String> {
        let mut song = Song::default();
        song.language.clear();
        song.extra_tags.clear();
        let mut relative = false;
        let mut offset = 0i32;
        let mut player = 0u8;
        let mut bpm_found = false;
        let text = text.trim_start_matches('\u{feff}');
        for raw in text.lines() {
            let line = raw.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix('#') {
                let (k, v) = match rest.split_once(':') {
                    Some(x) => x,
                    None => continue,
                };
                let key = k.trim().to_uppercase();
                let v = v.trim().to_string();
                match key.as_str() {
                    "TITLE" => song.title = v,
                    "ARTIST" => song.artist = v,
                    "MP3" => {
                        if song.audio_file.is_empty() {
                            song.audio_file = v;
                        }
                    }
                    "AUDIO" => song.audio_file = v,
                    "VOCALS" => song.vocals_file = v,
                    "INSTRUMENTAL" => song.instrumental_file = v,
                    "COVER" => song.cover = v,
                    "BACKGROUND" => song.background = v,
                    "VIDEO" => song.video = v,
                    "VIDEOGAP" => song.video_gap = parse_num(&v).unwrap_or(0.0),
                    "LANGUAGE" => song.language = v,
                    "GENRE" => song.genre = v,
                    "YEAR" => song.year = v,
                    "EDITION" => song.edition = v,
                    "CREATOR" => song.creator = v,
                    "BPM" => {
                        song.bpm = parse_num(&v).filter(|b| *b > 0.0 && *b < 100_000.0).ok_or(t("BPM no válido"))?;
                        bpm_found = true;
                    }
                    "GAP" => song.gap = parse_num(&v).unwrap_or(0.0),
                    "PREVIEWSTART" => song.preview_start = parse_num(&v).unwrap_or(0.0),
                    "START" => song.start = parse_num(&v).unwrap_or(0.0).max(0.0),
                    "END" => song.end = parse_num(&v).unwrap_or(0.0).max(0.0),
                    "MEDLEYSTARTBEAT" => song.medley_start = v.parse().ok(),
                    "MEDLEYENDBEAT" => song.medley_end = v.parse().ok(),
                    "RELATIVE" => relative = v.to_lowercase() == "yes",
                    "P1" | "DUETSINGERP1" => {
                        song.p1_name = v;
                        song.duet = true;
                    }
                    "P2" | "DUETSINGERP2" => {
                        song.p2_name = v;
                        song.duet = true;
                    }
                    "VERSION" | "ENCODING" => {}
                    _ => song.extra_tags.push((key, v)),
                }
                continue;
            }
            let first = line.chars().next().unwrap();
            if first == 'E' {
                break;
            }
            if first == 'P' {
                let n: String = line[1..].trim().chars().take_while(char::is_ascii_digit).collect();
                player = if n == "2" { 1 } else { 0 };
                song.duet = true;
                offset = 0;
                continue;
            }
            if first == '-' {
                let nums: Vec<i32> = line[1..]
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if let Some(last) = song.notes.iter_mut().rev().find(|n| n.player == player) {
                    last.line_break_after = true;
                }
                if relative {
                    if nums.len() >= 2 {
                        offset = offset.saturating_add(nums[1]).clamp(-100_000_000, 100_000_000);
                    } else if let Some(a) = nums.first() {
                        offset = offset.saturating_add(*a).clamp(-100_000_000, 100_000_000);
                    }
                }
                continue;
            }
            if let Some(kind) = NoteKind::from_symbol(first) {
                // symbol, then 3 numbers, then a single space and the text (may start with space)
                let rest = &line[first.len_utf8()..];
                let mut it = rest.char_indices().peekable();
                let mut nums = vec![];
                let mut text_start = rest.len();
                while nums.len() < 3 {
                    while let Some(&(_, c)) = it.peek() {
                        if c == ' ' || c == '\t' {
                            it.next();
                        } else {
                            break;
                        }
                    }
                    let start = match it.peek() {
                        Some(&(i, _)) => i,
                        None => break,
                    };
                    let mut end = rest.len();
                    while let Some(&(i, c)) = it.peek() {
                        if c == ' ' || c == '\t' {
                            end = i;
                            break;
                        }
                        it.next();
                    }
                    nums.push(&rest[start..end]);
                    text_start = (end + 1).min(rest.len());
                }
                if nums.len() < 3 {
                    continue;
                }
                let start: i32 = nums[0].parse().map_err(|_| tf("Línea no válida: {}", &[(line).to_string()]))?;
                // absurd numbers (a broken file) are kept in a range where the sums can't overflow
                const BIG: i32 = 100_000_000;
                let start = start.clamp(-BIG, BIG);
                let len: i32 = nums[1].parse::<i32>().unwrap_or(1).clamp(0, BIG);
                let pitch: i32 = nums[2].parse::<i32>().unwrap_or(0).clamp(-200, 200);
                let txt = &rest[text_start..];
                let mut n = Note::new((start + offset).clamp(-BIG, BIG), len, pitch, txt);
                n.kind = kind;
                n.player = player;
                song.notes.push(n);
            }
        }
        if !bpm_found {
            return Err(t("El archivo no tiene #BPM; no parece una canción UltraStar").into());
        }
        if song.language.is_empty() {
            song.language = "Spanish".into();
        }
        song.sort_notes();
        Ok(song)
    }

}

// ---------------------------------------------------------------- syllables

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyllableLang {
    Spanish,
    English,
    Words,
}

fn is_vowel_es(c: char) -> bool {
    "aeiouáéíóúüAEIOUÁÉÍÓÚÜ".contains(c)
}
fn is_strong_es(c: char) -> bool {
    "aeoáéíóúAEOÁÉÍÓÚ".contains(c)
}

fn split_spanish(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let n = chars.len();
    // classify vowel positions
    let mut vowel = vec![false; n];
    for i in 0..n {
        let c = lower[i];
        vowel[i] = is_vowel_es(c);
        // 'y' as vowel at end or between consonants
        if c == 'y' {
            let next_v = i + 1 < n && is_vowel_es(lower[i + 1]);
            let prev_v = i > 0 && is_vowel_es(lower[i - 1]);
            vowel[i] = !next_v && (i + 1 == n || !prev_v || i + 1 == n);
            if i == 0 {
                vowel[i] = n == 1;
            }
        }
        // silent u in que, qui, gue, gui
        if c == 'u' && i > 0 && (lower[i - 1] == 'q' || lower[i - 1] == 'g') && i + 1 < n && "eéií".contains(lower[i + 1]) {
            vowel[i] = false;
        }
    }
    // nuclei
    let mut nuclei: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < n {
        if vowel[i] {
            let s = i;
            let mut e = i + 1;
            while e < n && vowel[e] {
                let a = lower[e - 1];
                let b = lower[e];
                let hiatus = (is_strong_es(a) && is_strong_es(b)) || "íú".contains(a) || "íú".contains(b);
                if hiatus {
                    break;
                }
                e += 1;
            }
            nuclei.push((s, e));
            i = e;
        } else {
            i += 1;
        }
    }
    if nuclei.len() <= 1 {
        return vec![word.to_string()];
    }
    let insep = |a: char, b: char| -> bool {
        matches!(
            (a, b),
            ('b', 'l') | ('b', 'r') | ('c', 'l') | ('c', 'r') | ('d', 'r') | ('f', 'l') | ('f', 'r')
                | ('g', 'l') | ('g', 'r') | ('k', 'l') | ('k', 'r') | ('p', 'l') | ('p', 'r')
                | ('t', 'r') | ('t', 'l') | ('c', 'h') | ('l', 'l') | ('r', 'r')
        )
    };
    let mut cuts = vec![];
    for k in 0..nuclei.len() - 1 {
        let a = nuclei[k].1;
        let b = nuclei[k + 1].0;
        let cons = b - a;
        let cut = match cons {
            0 => a,
            1 => a,
            2 => {
                if insep(lower[a], lower[a + 1]) {
                    a
                } else {
                    a + 1
                }
            }
            3 => {
                if insep(lower[a + 1], lower[a + 2]) {
                    a + 1
                } else {
                    a + 2
                }
            }
            _ => {
                if insep(lower[b - 2], lower[b - 1]) {
                    b - 2
                } else {
                    b - 1
                }
            }
        };
        cuts.push(cut);
    }
    let mut out = vec![];
    let mut prev = 0;
    for c in cuts {
        if c > prev {
            out.push(chars[prev..c].iter().collect());
            prev = c;
        }
    }
    out.push(chars[prev..].iter().collect());
    out
}

fn split_english(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let lower: Vec<char> = chars.iter().map(char::to_ascii_lowercase).collect();
    let n = chars.len();
    let isv = |i: usize| -> bool {
        let c = lower[i];
        "aeiou".contains(c) || (c == 'y' && i > 0)
    };
    let mut nuclei = vec![];
    let mut i = 0;
    while i < n {
        if isv(i) {
            let s = i;
            while i < n && isv(i) {
                i += 1;
            }
            nuclei.push((s, i));
        } else {
            i += 1;
        }
    }
    // silent final e
    if nuclei.len() > 1 {
        let last = *nuclei.last().unwrap();
        // «-e» at the end (not «-le» after a consonant), or «-es» / «-ed» that don't add a syllable
        let final_e = last.0 == n - 1 && lower[n - 1] == 'e' && n >= 3 && !(lower[n - 2] == 'l' && !isv(n - 3));
        let final_es_ed = n >= 3
            && last.0 == n - 2
            && ((lower[n - 2..] == ['e', 's'] && !"scxzgh".contains(lower[n - 3])) || (lower[n - 2..] == ['e', 'd'] && !"td".contains(lower[n - 3])));
        if final_e || final_es_ed {
            nuclei.pop();
        }
    }
    if nuclei.len() <= 1 {
        return vec![word.to_string()];
    }
    let digraph = |a: char, b: char| matches!((a, b), ('t', 'h') | ('s', 'h') | ('c', 'h') | ('p', 'h') | ('w', 'h') | ('c', 'k') | ('n', 'g') | ('g', 'h'));
    let mut cuts = vec![];
    for k in 0..nuclei.len() - 1 {
        let a = nuclei[k].1;
        let b = nuclei[k + 1].0;
        let cons = b - a;
        let cut = match cons {
            0 => a,
            1 => a,
            2 => {
                if digraph(lower[a], lower[a + 1]) {
                    if matches!((lower[a], lower[a + 1]), ('c', 'k') | ('n', 'g')) {
                        a + 2
                    } else {
                        a
                    }
                } else {
                    a + 1
                }
            }
            _ => a + 1,
        };
        cuts.push(cut.min(b));
    }
    let mut out = vec![];
    let mut prev = 0;
    for c in cuts {
        if c > prev && c < n {
            out.push(chars[prev..c].iter().collect());
            prev = c;
        }
    }
    out.push(chars[prev..].iter().collect());
    out
}

pub fn split_word(word: &str, lang: SyllableLang) -> Vec<String> {
    // keep punctuation attached
    let core_start = word.find(|c: char| c.is_alphanumeric()).unwrap_or(0);
    let core_end = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(word.len());
    if core_start >= core_end {
        return vec![word.to_string()];
    }
    let pre = &word[..core_start];
    let core = &word[core_start..core_end];
    let post = &word[core_end..];
    let mut parts = match lang {
        SyllableLang::Spanish => split_spanish(core),
        SyllableLang::English => split_english(core),
        SyllableLang::Words => vec![core.to_string()],
    };
    if parts.is_empty() {
        parts.push(core.to_string());
    }
    parts[0] = format!("{}{}", pre, parts[0]);
    let l = parts.len() - 1;
    parts[l] = format!("{}{}", parts[l], post);
    parts
}

/// Byte ranges of the syllables of a word written with «-» or «·» between them («can-ción»,
/// «can·ción»). The Catalan «l·l» (col·lecció) is a letter, not a break.
pub fn syllable_ranges(w: &str) -> Vec<std::ops::Range<usize>> {
    let chars: Vec<(usize, char)> = w.char_indices().collect();
    let mut out = vec![];
    let mut start = 0;
    for (k, &(i, c)) in chars.iter().enumerate() {
        let geminate = c == '·'
            && k > 0
            && chars[k - 1].1.eq_ignore_ascii_case(&'l')
            && chars.get(k + 1).is_some_and(|x| x.1.eq_ignore_ascii_case(&'l'));
        if c == '-' || (c == '·' && !geminate) {
            out.push(start..i);
            start = i + c.len_utf8();
        }
    }
    out.push(start..w.len());
    out
}

/// The word has syllables marked with «-» or «·».
pub fn has_syllable_marks(w: &str) -> bool {
    syllable_ranges(w).len() > 1
}

/// The syllables of a word marked with «-» or «·» (empty pieces left out).
pub fn split_marked(w: &str) -> Vec<&str> {
    syllable_ranges(w).into_iter().map(|r| &w[r]).filter(|p| !p.is_empty()).collect()
}

/// Turn plain lyrics into hyphenated lyrics ("can-ción"), keeping existing hyphens.
pub fn hyphenate_text(text: &str, lang: SyllableLang) -> String {
    text.lines()
        .map(|line| {
            line.split_whitespace()
                .map(|w| {
                    if has_syllable_marks(w) {
                        w.to_string()
                    } else {
                        // «de_a»: words sung on one note (sinalefa) stay joined by «_»
                        w.split('_').map(|p| split_word(p, lang).join("-")).collect::<Vec<_>>().join("_")
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Sinalefa: a word ending in a vowel and the next one starting with a vowel (or a silent «h»
/// before one) are sung on one note, so they are joined with «_»: «vuel-ve a» → «vuel-ve_a»,
/// «tiem-po a-rras-tró» → «tiem-po_a-rras-tró», «la ho-ra» → «la_ho-ra». Not across
/// punctuation, nor when the «h», «i» or «u» sound like a consonant («de hie-lo», «hoy es»), nor
/// onto a syllable that is already a sinalefa.
pub fn join_sinalefas(text: &str) -> String {
    const V: &str = "aeiouáéíóúüAEIOUÁÉÍÓÚÜ";
    let is_v = |c: char| V.contains(c);
    let ends_in_vowel = |w: &str| {
        let last_syl = w.rsplit(['-', '·']).next().unwrap_or(w);
        if last_syl.contains('_') || w.contains('~') {
            return false;
        }
        w.eq_ignore_ascii_case("y") || w.chars().last().is_some_and(is_v)
    };
    let starts_with_vowel = |w: &str| {
        if w.contains('~') {
            return false;
        }
        let c: Vec<char> = w.chars().take(3).collect();
        let lower: Vec<char> = c.iter().flat_map(|c| c.to_lowercase()).collect();
        match lower.as_slice() {
            ['y'] => true,
            ['h', v, next, ..] if "iuíú".contains(*v) => !is_v(*next) && *next != '-',
            ['h', v, ..] => is_v(*v),
            [v, ..] => is_v(*v),
            _ => false,
        }
    };
    text.split('\n')
        .map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let mut out = String::new();
            for (k, w) in words.iter().enumerate() {
                if k > 0 {
                    let prev = words[k - 1];
                    out.push(if ends_in_vowel(prev) && starts_with_vowel(w) && !out.ends_with('_') { '_' } else { ' ' });
                }
                out.push_str(w);
            }
            if words.is_empty() {
                line.to_string()
            } else {
                out
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Hyphenated lyrics -> list of lines, each a list of syllables
/// (last syllable of a word carries a trailing space).
pub fn syllables_from_hyphenated(text: &str) -> Vec<Vec<String>> {
    let mut lines = vec![];
    for line in text.lines() {
        let mut syl = vec![];
        let words: Vec<&str> = line.split_whitespace().collect();
        for w in words.iter() {
            let parts: Vec<&str> = split_marked(w);
            let l = parts.len();
            for (k, p) in parts.iter().enumerate() {
                // «de_a»: two words on one note (sinalefa); the note says «de a»
                let p = p.replace('_', " ");
                let p = p.trim();
                if p.is_empty() {
                    continue;
                }
                if k + 1 == l {
                    syl.push(format!("{} ", p));
                } else {
                    syl.push(p.to_string());
                }
            }
        }
        // «~» (held note) goes without a space; the space moves to the word before it.
        for k in 0..syl.len() {
            if syl[k] == "~ " {
                syl[k] = "~".into();
                if let Some(j) = (0..k).rev().find(|&j| syl[j].trim() != "~") {
                    if !syl[j].ends_with(' ') {
                        syl[j].push(' ');
                    }
                }
            }
        }
        if !syl.is_empty() {
            lines.push(syl);
        }
    }
    lines
}

/// Some files glue the word after a held note «~» to the word before it (« so», «~», «numb»
/// is read «sonumb»). Returns, for each such note, its index and the two pieces («so», «numb»),
/// so the person can choose which ones really are two words (and not «On~ly»).
pub fn glued_after_hold(song: &Song, player: u8) -> Vec<(usize, String, String)> {
    let mut out = vec![];
    for line in song.lines(player) {
        for (k, &i) in line.iter().enumerate() {
            let t = &song.notes[i].text;
            if k == 0 || t.trim() == "~" || t.trim().is_empty() || t.starts_with(' ') {
                continue;
            }
            // just after one or more «~», and the syllable before them doesn't end its word
            let mut j = k;
            while j > 0 && song.notes[line[j - 1]].text.trim() == "~" {
                j -= 1;
            }
            if j == k || j == 0 || song.notes[line[j - 1]].text.ends_with(' ') || song.notes[line[k - 1]].text.ends_with(' ') {
                continue;
            }
            // the word before: its syllables back to the one that starts it
            let mut word = String::new();
            let mut m = j;
            while m > 0 {
                let s = &song.notes[line[m - 1]].text;
                if s.trim() != "~" {
                    if s.ends_with(' ') {
                        break;
                    }
                    word.insert_str(0, s.trim());
                    // stop at the start of the word, or where another «~» glued it on
                    if s.starts_with(' ') || (m >= 2 && song.notes[line[m - 2]].text.trim() == "~") {
                        break;
                    }
                }
                m -= 1;
            }
            // and the word after, up to its end
            let mut next = String::new();
            for &n in &line[k..] {
                let s = &song.notes[n].text;
                if s.trim() == "~" {
                    break;
                }
                if !next.is_empty() && s.starts_with(' ') {
                    break;
                }
                next.push_str(s.trim());
                if s.ends_with(' ') {
                    break;
                }
            }
            out.push((i, word, next));
        }
    }
    out
}

fn is_phrase_line(l: &str) -> bool {
    l.chars().any(|c| !c.is_whitespace() && c != '-' && c != '·')
}

/// The blank lines between phrases in the lyrics text (the verses): after which phrases (0, 1…)
/// there is one. UltraStar's .txt has no place for them, so they're kept apart.
pub fn stanza_breaks(text: &str) -> Vec<usize> {
    let mut out = vec![];
    let mut phrases = 0;
    for l in text.lines() {
        if is_phrase_line(l) {
            phrases += 1;
        } else if l.trim().is_empty() && phrases > 0 && out.last() != Some(&(phrases - 1)) {
            out.push(phrases - 1);
        }
    }
    // a blank line at the very end is not between verses
    if out.last() == Some(&(phrases.max(1) - 1)) {
        out.pop();
    }
    out
}

/// The text with a blank line after the phrases `breaks` says (and no other blank lines).
pub fn with_stanza_breaks(text: &str, breaks: &[usize]) -> String {
    let mut out = String::new();
    let mut phrases = 0;
    for l in text.lines() {
        if !is_phrase_line(l) {
            continue;
        }
        if phrases > 0 && breaks.contains(&(phrases - 1)) {
            out.push('\n');
        }
        out.push_str(l);
        out.push('\n');
        phrases += 1;
    }
    out
}

/// Rebuild hyphenated lyrics from the notes' texts.
pub fn lyrics_from_notes(song: &Song, player: u8) -> String {
    let mut out = String::new();
    for line in song.lines(player) {
        let mut s = String::new();
        // a phrase of only «~» notes has no line in the box
        let only_holds = line.iter().all(|&i| song.notes[i].is_hold());
        for &i in &line {
            let t = &song.notes[i].text;
            if only_holds {
                break;
            }
            if t.trim() == "~" {
                // the «~» is written in the box as it is in the notes, so the box reads the same
                // on any computer: «vo-lar ~ ~» after a word, «sa-~-ber» inside one
                if s.is_empty() || s.ends_with(' ') {
                    s.push_str("~ ");
                } else {
                    s.push('~');
                    s.push(if t.ends_with(' ') { ' ' } else { '-' });
                }
                continue;
            }
            let trimmed = t.trim_end();
            if t.starts_with(' ') && !s.is_empty() && !s.ends_with(' ') {
                s.push(' ');
            }
            // a space inside a note («de a», a sinalefa) is written «de_a» in the box
            s.push_str(&trimmed.split_whitespace().collect::<Vec<_>>().join("_"));
            if t.ends_with(' ') {
                s.push(' ');
            } else {
                s.push('-');
            }
        }
        out.push_str(s.trim_end_matches([' ', '-']));
        out.push('\n');
    }
    out.replace("- ", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_kept_and_odd_ones_ignored() {
        let txt = "#TITLE:a\n#ARTIST:b\n#BPM:291,3456\n#GAP:1000\n#START:inf\n#PREVIEWSTART:nan\n#VIDEOGAP:-1,125\n: 0 4 5 la\nE\n";
        let s = Song::from_txt(txt).unwrap();
        assert_eq!((s.start, s.preview_start, s.video_gap), (0.0, 0.0, -1.125));
        // saving doesn't round the tempo (in five minutes the notes would end up out of place)
        assert_eq!(Song::from_txt(&s.to_txt(FormatVersion::Classic)).unwrap().bpm, 291.3456);
        assert_eq!((fmt_num(300.0, 4), fmt_num(12.5, 2), fmt_num(1500.0, 0)), ("300".into(), "12,5".into(), "1500".into()));
    }

    #[test]
    fn syllables_can_be_split_with_a_middle_dot() {
        let read = syllables_from_hyphenated("can·ción de-mar col·lec·ció");
        assert_eq!(read, vec![vec!["can".to_string(), "ción ".into(), "de".into(), "mar ".into(), "col·lec".into(), "ció ".into()]]);
        // «·» takes two bytes: the ranges skip it whole
        assert_eq!(syllable_ranges("can·ción"), vec![0..3, 5..10]);
        assert_eq!(split_marked("Col·legi"), vec!["Col·legi"]);
    }

    #[test]
    fn sinalefas_are_joined() {
        assert_eq!(join_sinalefas("vuel-ve a vo-lar"), "vuel-ve_a vo-lar");
        assert_eq!(join_sinalefas("que el tiem-po a-rras-tró"), "que_el tiem-po_a-rras-tró");
        assert_eq!(join_sinalefas("la ho-ra\n\nte y yo"), "la_ho-ra\n\nte_y yo");
        // not: a consonant sound, punctuation, an «y» at the end, already joined
        assert_eq!(join_sinalefas("de hie-lo, a-mor hoy es su yo"), "de hie-lo, a-mor hoy es su yo");
        assert_eq!(join_sinalefas("de_a u-no"), "de_a u-no");
        // the syllables stay as they were
        let s = join_sinalefas("Co-mo un án-gel sin luz que el");
        assert_eq!(s, "Co-mo_un án-gel sin luz que_el");
        assert_eq!(syllables_from_hyphenated(&s)[0].len(), 7);
    }

    #[test]
    fn holds_are_shown_in_the_box_and_read_back_the_same() {
        let mut song = Song::default();
        let texts = ["vuel", "ve a ", "vo", "lar ", "~", "~", "sa", "~", "ber ", "~ ", "por", "que ", "~"];
        for (k, t) in texts.iter().enumerate() {
            let mut n = Note::new(k as i32 * 4, 2, 0, t);
            n.line_break_after = k == 5;
            song.notes.push(n);
        }
        let mut n = Note::new(60, 2, 0, "~");
        n.line_break_after = false;
        song.notes[12].line_break_after = true;
        song.notes.push(n);
        let box_text = lyrics_from_notes(&song, 0);
        assert_eq!(box_text, "vuel-ve_a vo-lar ~ ~\nsa-~-ber ~ por-que ~\n\n");
        // read back: the same notes, place by place
        let read: Vec<String> = syllables_from_hyphenated(&box_text).concat();
        let own: Vec<String> = song.notes[..13].iter().map(|n| n.text.clone()).collect();
        assert_eq!(read.len(), own.len());
        for (a, b) in read.iter().zip(&own) {
            assert_eq!(a.trim(), b.trim());
        }
        // and writing it again gives the same box
        let mut again = song.clone();
        for (n, t) in again.notes.iter_mut().zip(&read) {
            n.text = t.clone();
        }
        assert_eq!(lyrics_from_notes(&again, 0), box_text);
        // the syllable and sinalefa buttons leave the «~» where they are
        assert_eq!(hyphenate_text("vuelve a volar ~ ~\nsa-~-ber ~ amor ~", SyllableLang::Spanish), "vuel-ve a vo-lar ~ ~\nsa-~-ber ~ a-mor ~");
        assert_eq!(join_sinalefas("vuel-ve a vo-lar ~ ~ y ~ a-mor"), "vuel-ve_a vo-lar ~ ~ y ~ a-mor");
    }

    #[test]
    fn a_sinalefa_is_written_with_an_underscore() {
        let read = syllables_from_hyphenated("que_el tiem-po_a-trás");
        assert_eq!(read, vec![vec!["que el ".to_string(), "tiem".into(), "po a".into(), "trás ".into()]]);
        let mut song = Song::default();
        for (k, t) in read[0].iter().enumerate() {
            song.notes.push(Note::new(k as i32 * 4, 2, 0, t));
        }
        assert_eq!(lyrics_from_notes(&song, 0).trim(), "que_el tiem-po_a-trás");
        assert_eq!(hyphenate_text("que_el tiempo_atrás", SyllableLang::Spanish), "que_el tiem-po_a-trás");
    }

    #[test]
    fn blank_lines_between_verses_are_kept() {
        let text = "La no-che\nnos cu-bri-rá\n\n\nNo mi-res\n \nCo-mo un\n\n";
        let b = stanza_breaks(text);
        assert_eq!(b, vec![1, 2]);
        let plain = "La no-che\nnos cu-bri-rá\nNo mi-res\nCo-mo un\n";
        assert_eq!(with_stanza_breaks(plain, &b), "La no-che\nnos cu-bri-rá\n\nNo mi-res\n\nCo-mo un\n");
        assert_eq!(with_stanza_breaks(plain, &[]), plain);
    }

    #[test]
    fn notation_follows_the_language_or_the_choice() {
        // automatic: Spanish, Portuguese, French, Italian → Latin; English → C D E; German → H
        for (lang, want) in [(0, NOTATION_LATIN), (1, NOTATION_ENGLISH), (2, NOTATION_LATIN), (3, NOTATION_LATIN), (4, NOTATION_GERMAN), (5, NOTATION_LATIN)] {
            assert_eq!(notation_for(NOTATION_AUTO, lang), want);
        }
        // a choice wins over the language
        assert_eq!(notation_for(NOTATION_GERMAN, 0), NOTATION_GERMAN);
        assert_eq!(notation_for(NOTATION_LATIN, 1), NOTATION_LATIN);
        // German B is A# (B♭), H is B
        assert_eq!((NOTE_NAMES_DE[10], NOTE_NAMES_DE[11]), ("B", "H"));
        assert_eq!(NOTATION_KEYS.len(), NOTATION_GERMAN + 1);
    }

    #[test]
    fn words_glued_after_a_hold_are_found() {
        let txt = "#TITLE:a\n#ARTIST:b\n#BPM:300\n#GAP:0\n: 0 2 0 Where\n: 2 2 0  be\n: 4 2 0 come\n: 6 2 0  so\n: 8 2 0 ~\n: 10 2 0 numb\n: 12 2 0 ~\n- 14\n: 16 2 0 On\n: 18 2 0 ~\n: 20 2 0 ly\n: 22 2 0  you\n: 24 2 0 ~\n: 26 2 0  know\nE\n";
        let s = Song::from_txt(txt).unwrap();
        let g = glued_after_hold(&s, 0);
        let pairs: Vec<(&str, &str)> = g.iter().map(|(_, a, b)| (a.as_str(), b.as_str())).collect();
        // «you ~ know» already has its space; «be-come» has no «~» in between
        assert_eq!(pairs, vec![("so", "numb"), ("On", "ly")]);
        assert_eq!(s.notes[g[0].0].text, "numb");
    }
    #[test]
    fn start_and_end_roundtrip() {
        let txt = "#TITLE:a\n#ARTIST:b\n#MP3:x.mp3\n#START:12,5\n#END:95000\n#BPM:300\n#GAP:15000\n: 0 4 5 la\nE\n";
        let s = Song::from_txt(txt).unwrap();
        assert_eq!(s.start, 12.5);
        assert_eq!(s.end, 95000.0);
        assert!(s.extra_tags.is_empty());
        let out = s.to_txt(FormatVersion::Classic);
        assert!(out.contains("#START:12,5\n") && out.contains("#END:95000\n"), "{out}");
        assert_eq!(out.matches("#START").count(), 1);
    }
    #[test]
    fn spanish() {
        assert_eq!(split_word("canción", SyllableLang::Spanish), vec!["can", "ción"]);
        assert_eq!(split_word("guitarra", SyllableLang::Spanish), vec!["gui", "ta", "rra"]);
        assert_eq!(split_word("poesía", SyllableLang::Spanish), vec!["po", "e", "sí", "a"]);
        assert_eq!(split_word("hombre", SyllableLang::Spanish), vec!["hom", "bre"]);
        assert_eq!(split_word("instrumento", SyllableLang::Spanish), vec!["ins", "tru", "men", "to"]);
    }
    #[test]
    fn roundtrip() {
        let mut s = Song::default();
        s.title = "T".into();
        s.notes.push(Note::new(0, 2, 3, "Ho"));
        s.notes.push(Note::new(3, 2, 5, "la "));
        s.notes[1].line_break_after = true;
        s.notes.push(Note::new(8, 2, 5, "mun"));
        let t = s.to_txt(FormatVersion::Classic);
        let s2 = Song::from_txt(&t).unwrap();
        assert_eq!(s2.notes.len(), 3);
        assert_eq!(s2.notes[1].text, "la ");
        assert!(s2.notes[1].line_break_after);
    }
}
