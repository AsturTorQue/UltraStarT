//! Does each note match what the voice sings?
//! Listening to the voice without a full analysis, re-pitching a finished song,
//! the per-note "tuner", a test score and a picture of the pitch.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

/// What to do once the voice has been listened to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PitchThen {
    Nothing,
    Repitch(bool),
    Score,
    Plot,
    /// «Ajustar a la voz» on the selected notes
    Fit,
    /// open the «Revisión final»
    Final,
    /// «Encajar las notas con la voz»
    Align,
}

/// How a note compares with the voice (octave ignored, like UltraStar does).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Match {
    Good,
    /// one semitone away (+ = the voice is higher)
    Near(i32),
    /// two or more semitones away
    Off(i32),
    NoVoice,
}

pub(super) const MATCH_GOOD: Color32 = Color32::from_rgb(70, 215, 110);
pub(super) const MATCH_NEAR: Color32 = Color32::from_rgb(250, 200, 50);
pub(super) const MATCH_OFF: Color32 = Color32::from_rgb(245, 85, 75);
pub(super) const MATCH_NONE: Color32 = Color32::from_rgb(150, 150, 160);

impl Match {
    pub(super) fn color(self) -> Color32 {
        match self {
            Match::Good => MATCH_GOOD,
            Match::Near(_) => MATCH_NEAR,
            Match::Off(_) => MATCH_OFF,
            Match::NoVoice => MATCH_NONE,
        }
    }
    /// semitones the note should move to sit on the voice
    pub(super) fn diff(self) -> i32 {
        match self {
            Match::Near(d) | Match::Off(d) => d,
            _ => 0,
        }
    }
}

/// Move a voice pitch to the octave closest to `target` (both MIDI).
pub(super) fn fold_near(m: f32, target: f32) -> f32 {
    m + 12.0 * ((target - m) / 12.0).round()
}

pub(super) fn classify(voice: Option<f32>, note_midi: i32) -> Match {
    match voice {
        None => Match::NoVoice,
        Some(m) => {
            let d = (fold_near(m, note_midi as f32) - note_midi as f32).round() as i32;
            match d.abs() {
                0 => Match::Good,
                1 => Match::Near(d),
                _ => Match::Off(d),
            }
        }
    }
}

fn frame_of(t: f64) -> f64 {
    (t - analysis::FRAME_OFFSET_S) / analysis::HOP_S
}

/// Median voice pitch (MIDI) between two times; None when the voice is not clear enough.
pub(super) fn voice_between(track: &analysis::PitchTrack, t0: f64, t1: f64, min_voiced: f32) -> Option<f32> {
    let a = frame_of(t0).round().max(0.0) as usize;
    let b = (frame_of(t1).round().max(0.0) as usize).min(track.midi.len());
    if a >= b {
        return None;
    }
    let mut v: Vec<f32> = track.midi[a..b].iter().cloned().filter(|m| !m.is_nan()).collect();
    if v.is_empty() || (v.len() as f32) < min_voiced * (b - a) as f32 {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}

/// Voice pitch for a note: the middle 80 % of it, at least 30 % voiced.
pub(super) fn note_voice(song: &Song, track: &analysis::PitchTrack, n: &Note) -> Option<f32> {
    let t0 = song.beat_to_sec(n.start as f64);
    let t1 = song.beat_to_sec(n.end() as f64);
    let m = (t1 - t0) * 0.1;
    voice_between(track, t0 + m, t1 - m, 0.3)
}

/// For the middle 80 % of a note: which part has a clear voice, and which part of that
/// voice sings the note (±1 semitone, any octave). A note can be right even if its median
/// is off: consonants, breaths or the music can pull the median away.
pub(super) fn note_agreement(song: &Song, track: &analysis::PitchTrack, n: &Note) -> (f32, f32) {
    let t0 = song.beat_to_sec(n.start as f64);
    let t1 = song.beat_to_sec(n.end() as f64);
    let m = (t1 - t0) * 0.1;
    let f = |t: f64| (frame_of(t).round().max(0.0) as usize).min(track.midi.len());
    let (a, b) = (f(t0 + m), f(t1 - m));
    if a >= b {
        return (0.0, 0.0);
    }
    let target = (n.pitch + 60) as f32;
    let voiced: Vec<f32> = track.midi[a..b].iter().cloned().filter(|x| !x.is_nan()).collect();
    if voiced.is_empty() {
        return (0.0, 0.0);
    }
    let agree = voiced.iter().filter(|&&x| (fold_near(x, target) - target).abs() <= 1.0).count();
    (voiced.len() as f32 / (b - a) as f32, agree as f32 / voiced.len() as f32)
}

/// Notes inside a block of 3 or more notes on the same pitch where most of the block
/// matches the voice: the block is trusted as a whole (a repeated note in the melody).
pub(super) fn trusted_runs(song: &Song, track: &analysis::PitchTrack, idx: &[usize]) -> std::collections::HashSet<usize> {
    let mut out = std::collections::HashSet::new();
    let mut k = 0;
    while k < idx.len() {
        let first = &song.notes[idx[k]];
        let mut e = k + 1;
        while e < idx.len() {
            let (prev, cur) = (&song.notes[idx[e - 1]], &song.notes[idx[e]]);
            if cur.pitch != first.pitch || cur.start - prev.end() > 2 || !pitched(cur.kind) {
                break;
            }
            e += 1;
        }
        if e - k >= 3 && pitched(first.kind) {
            let good = idx[k..e]
                .iter()
                .filter(|&&i| {
                    let (v, a) = note_agreement(song, track, &song.notes[i]);
                    v >= 0.1 && a >= 0.35
                })
                .count();
            if good * 2 >= e - k {
                out.extend(idx[k..e].iter().cloned());
            }
        }
        k = e;
    }
    out
}

pub(super) fn pitched(k: NoteKind) -> bool {
    matches!(k, NoteKind::Normal | NoteKind::Golden)
}

// ------------------------------------------------------------------ test score

#[derive(Clone, Debug, Default)]
pub(super) struct LineScore {
    pub first: usize,
    pub text: String,
    pub ratio: f32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Score {
    pub notes: f32,
    pub lines: f32,
    pub beats: usize,
    pub hit: usize,
    pub silent: usize,
    pub per_line: Vec<LineScore>,
}

impl Score {
    pub fn total(&self) -> i32 {
        (((self.notes + self.lines) / 10.0).round() * 10.0) as i32
    }
}

/// Score that someone singing exactly like the voice in the audio would get,
/// counted like UltraStar: 9000 points for the notes (golden notes count double)
/// and 1000 for finishing the lines well. `tol` = semitones allowed (2 easy, 1 normal, 0 hard).
pub(super) fn score(song: &Song, track: &analysis::PitchTrack, player: u8, tol: i32) -> Score {
    let mut idx: Vec<usize> = (0..song.notes.len()).filter(|&i| song.notes[i].player == player).collect();
    idx.sort_by_key(|&i| song.notes[i].start);
    let mut sc = Score::default();
    let (mut all_w, mut all_hit) = (0.0f32, 0.0f32);
    let mut line = LineScore { first: usize::MAX, ..Default::default() };
    let (mut lw, mut lh) = (0.0f32, 0.0f32);
    let mut line_ratios: Vec<f32> = vec![];
    for (k, &i) in idx.iter().enumerate() {
        let n = &song.notes[i];
        if line.first == usize::MAX {
            line.first = i;
        }
        line.text.push_str(&n.text.replace('~', ""));
        if n.kind != NoteKind::Freestyle {
            let w = if matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden) { 2.0 } else { 1.0 };
            for b in n.start..n.end() {
                let v = voice_between(track, song.beat_to_sec(b as f64), song.beat_to_sec(b as f64 + 1.0), 0.01);
                sc.beats += 1;
                let ok = match v {
                    None => {
                        sc.silent += 1;
                        false
                    }
                    Some(m) => !pitched(n.kind) || (fold_near(m, (n.pitch + 60) as f32) - (n.pitch + 60) as f32).round().abs() as i32 <= tol,
                };
                all_w += w;
                lw += w;
                if ok {
                    sc.hit += 1;
                    all_hit += w;
                    lh += w;
                }
            }
        }
        if n.line_break_after || k + 1 == idx.len() {
            if lw > 0.0 {
                line.ratio = lh / lw;
                line_ratios.push(line.ratio);
                line.text = line.text.trim().to_string();
                sc.per_line.push(std::mem::take(&mut line));
            }
            line = LineScore { first: usize::MAX, ..Default::default() };
            lw = 0.0;
            lh = 0.0;
        }
    }
    if all_w > 0.0 {
        sc.notes = 9000.0 * all_hit / all_w;
    }
    if !line_ratios.is_empty() {
        sc.lines = 1000.0 * line_ratios.iter().sum::<f32>() / line_ratios.len() as f32;
    }
    sc
}

#[derive(Default)]
pub(super) struct ScoreState {
    pub show: bool,
    /// 0 easy, 1 normal, 2 hard
    pub level: u8,
}

// ------------------------------------------------------------------ the picture

/// Tiny 3x5 font for the labels of the picture.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'o' => [0b000, 0b000, 0b111, 0b101, 0b111],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => return None,
    })
}

struct Canvas {
    img: image::RgbImage,
}

impl Canvas {
    fn put(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as u32) < self.img.width() && (y as u32) < self.img.height() {
            self.img.put_pixel(x as u32, y as u32, image::Rgb(c));
        }
    }
    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, c);
            }
        }
    }
    fn outline(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]) {
        for x in x0..x1 {
            self.put(x, y0, c);
            self.put(x, y1 - 1, c);
        }
        for y in y0..y1 {
            self.put(x0, y, c);
            self.put(x1 - 1, y, c);
        }
    }
    fn line(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), c: [u8; 3]) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as i32).max(1);
        for s in 0..=steps {
            let k = s as f32 / steps as f32;
            let (x, y) = ((x0 + (x1 - x0) * k).round() as i32, (y0 + (y1 - y0) * k).round() as i32);
            self.put(x, y, c);
            self.put(x, y + 1, c);
            self.put(x + 1, y, c);
        }
    }
    fn text(&mut self, x: i32, y: i32, s: &str, c: [u8; 3]) {
        let mut cx = x;
        for ch in s.chars() {
            if let Some(g) = glyph(ch) {
                for (r, bits) in g.iter().enumerate() {
                    for col in 0..3 {
                        if bits & (0b100 >> col) != 0 {
                            self.rect(cx + col * 2, y + r as i32 * 2, cx + col * 2 + 2, y + r as i32 * 2 + 2, c);
                        }
                    }
                }
            }
            cx += 8;
        }
    }
}

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// Picture with the voice curve over the notes, 15 seconds per row.
pub(super) fn pitch_picture(song: &Song, track: &analysis::PitchTrack, player: u8) -> Option<image::RgbImage> {
    let mut notes: Vec<&Note> = song.notes.iter().filter(|n| n.player == player).collect();
    notes.sort_by_key(|n| n.start);
    if notes.is_empty() {
        return None;
    }
    const ROW_S: f64 = 15.0;
    const LEFT: i32 = 44;
    const W: i32 = 1800;
    let pps = (W - LEFT - 10) as f64 / ROW_S;
    let lo = notes.iter().map(|n| n.pitch + 60).min().unwrap() - 4;
    let hi = notes.iter().map(|n| n.pitch + 60).max().unwrap() + 4;
    let semi = (360 / (hi - lo).max(1)).clamp(6, 14);
    let plot_h = (hi - lo) * semi;
    let row_h = plot_h + 30;
    let t_start = (song.beat_to_sec(notes[0].start as f64) - 1.0).max(0.0);
    let t_end = notes.iter().map(|n| song.beat_to_sec(n.end() as f64)).fold(0.0, f64::max) + 1.0;
    let rows = (((t_end - t_start) / ROW_S).ceil() as i32).clamp(1, 60);
    let mut cv = Canvas { img: image::RgbImage::from_pixel(W as u32, (rows * row_h + 10) as u32, image::Rgb([255, 255, 255])) };
    let y_of = |row: i32, m: f32| row * row_h + 8 + ((hi as f32 - m) * semi as f32) as i32;
    let center = |n: &Note| (n.pitch + 60) as f32;
    let c_name = song::note_name(0);
    for row in 0..rows {
        let r0 = t_start + row as f64 * ROW_S;
        // background rows: black keys a bit darker, C lines with their name
        for m in lo..hi {
            let y = y_of(row, m as f32 + 0.5);
            if [1, 3, 6, 8, 10].contains(&m.rem_euclid(12)) {
                cv.rect(LEFT, y, W - 10, y + semi, [243, 244, 248]);
            }
            if m.rem_euclid(12) == 0 {
                cv.rect(LEFT, y + semi - 1, W - 10, y + semi, [200, 200, 215]);
                cv.text(4, y + semi / 2 - 5, &format!("{}{}", c_name, m / 12 - 1), [90, 90, 110]);
            }
        }
        cv.outline(LEFT, y_of(row, hi as f32), W - 10, y_of(row, lo as f32), [180, 180, 195]);
        // seconds
        let mut s = (r0 / 5.0).ceil() * 5.0;
        while s <= r0 + ROW_S {
            let x = LEFT + ((s - r0) * pps) as i32;
            let yb = y_of(row, lo as f32);
            cv.rect(x, y_of(row, hi as f32), x + 1, yb, [225, 225, 235]);
            cv.text(x + 3, yb + 6, &format!("{}:{:02}", s as i32 / 60, s as i32 % 60), [90, 90, 110]);
            s += 5.0;
        }
        let x_of = |t: f64| LEFT as f32 + ((t - r0) * pps) as f32;
        // notes, coloured by how well they match the voice
        for n in &notes {
            let (a, b) = (song.beat_to_sec(n.start as f64), song.beat_to_sec(n.end() as f64));
            if b < r0 || a > r0 + ROW_S {
                continue;
            }
            let (x0, x1) = (x_of(a.max(r0)) as i32, (x_of(b.min(r0 + ROW_S)) as i32).max(x_of(a.max(r0)) as i32 + 2));
            let y = y_of(row, center(n) + 0.45);
            let y1 = y_of(row, center(n) - 0.45);
            if pitched(n.kind) {
                let c = classify(note_voice(song, track, n), n.pitch + 60).color();
                let mix = |v: u8| ((v as u16 * 2 + 255) / 3) as u8;
                let soft = [mix(c.r()), mix(c.g()), mix(c.b())];
                cv.rect(x0, y, x1, y1, soft);
                cv.outline(x0, y, x1, y1, rgb(c.linear_multiply(0.8)));
            } else {
                cv.outline(x0, y, x1, y1, [160, 160, 170]);
            }
        }
        // the voice, folded to the octave of the note it sings over
        let f0 = frame_of(r0).max(0.0) as usize;
        let f1 = (frame_of(r0 + ROW_S).max(0.0) as usize + 1).min(track.midi.len());
        let mut prev: Option<(f32, f32)> = None;
        let mut last_ref = (lo + hi) as f32 / 2.0;
        for (f, &m) in track.midi.iter().enumerate().take(f1).skip(f0) {
            if m.is_nan() {
                prev = None;
                continue;
            }
            let t = analysis::frame_time(f);
            let beat = song.sec_to_beat(t);
            if let Some(n) = notes.iter().find(|n| (n.start as f64) <= beat && (n.end() as f64) > beat) {
                last_ref = center(n);
            }
            let shown = fold_near(m, last_ref);
            if shown < lo as f32 || shown > hi as f32 {
                prev = None;
                continue;
            }
            let p = (x_of(t), y_of(row, shown) as f32);
            match prev {
                Some(q) if (q.1 - p.1).abs() < semi as f32 * 3.0 => cv.line(q, p, [35, 70, 200]),
                _ => cv.put(p.0 as i32, p.1 as i32, [35, 70, 200]),
            }
            prev = Some(p);
        }
    }
    Some(cv.img)
}

// ------------------------------------------------------------------ App side

impl App {
    pub(super) fn pitch_src_key(&self) -> usize {
        self.vocal.as_ref().or(self.audio.as_ref()).map(|a| Arc::as_ptr(a) as usize).unwrap_or(0)
    }

    /// The voice pitch of the current audio: from the analysis, or from «Escuchar la voz».
    pub(super) fn pitch_track(&self) -> Option<&analysis::PitchTrack> {
        if let Some(a) = &self.analysis {
            return Some(&a.track);
        }
        match &self.voice_pitch {
            Some((k, tr)) if *k != 0 && *k == self.pitch_src_key() => Some(tr),
            _ => None,
        }
    }

    /// Listen to the voice of the audio (or the isolated voice) to know its pitch, without making notes.
    pub(super) fn listen_voice(&mut self, then: PitchThen, allow_crepe: bool) {
        if self.busy() {
            self.status = t("Espera a que termine la tarea en curso").into();
            return;
        }
        let is_voice = self.vocal.is_some();
        let Some(src) = self.vocal.clone().or(self.audio.clone()) else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        let key = self.pitch_src_key();
        let mut s = self.settings.clone();
        if is_voice {
            s.vocal_focus = false;
        }
        let crepe = if allow_crepe { self.pitch_ai_engine() } else { None };
        let log = self.tool_log.clone();
        self.spawn_job(t("Escuchando el tono de la voz"), move |p| {
            let mut track = analysis::voice_track(&src.channels, src.sr, &s, p);
            if let Some(model) = crepe {
                match tools::pitch_ai(&src.mono, src.sr, &model, &log, p) {
                    Ok(e) => analysis::use_external_pitch(&mut track, &e, &s),
                    Err(e) => tools::push_log(&log, &tf("La IA de tono no funcionó, se usa la detección integrada: {}", &[e])),
                }
            }
            JobMsg::VoicePitch(key, track, then)
        });
    }

    pub(super) fn voice_pitch_done(&mut self, key: usize, track: analysis::PitchTrack, then: PitchThen) {
        self.voice_pitch = Some((key, track));
        self.status = t("Voz escuchada: cada nota se colorea según case con lo que canta (verde casa, amarillo a un semitono, rojo no casa)").into();
        match then {
            PitchThen::Nothing => {}
            PitchThen::Repitch(only_sel) => self.repitch(only_sel),
            PitchThen::Score => self.score_state.show = true,
            PitchThen::Plot => self.save_pitch_picture(),
            PitchThen::Fit => self.fit_selected_to_voice(),
            PitchThen::Final => self.open_final_check(),
            PitchThen::Align => self.align_notes_to_voice(),
        }
    }

    /// The voice track, or start listening to the voice and come back with `then`.
    fn track_or_listen(&mut self, then: PitchThen) -> Option<analysis::PitchTrack> {
        if let Some(tr) = self.pitch_track() {
            return Some(tr.clone());
        }
        self.listen_voice(then, true);
        None
    }

    pub(super) fn note_voice_at(&self, i: usize) -> Option<f32> {
        let tr = self.pitch_track()?;
        note_voice(&self.song, tr, self.song.notes.get(i)?)
    }

    /// How note `i` matches the voice; None when there is nothing to compare.
    pub(super) fn note_match(&self, i: usize) -> Option<Match> {
        let tr = self.pitch_track()?;
        let n = self.song.notes.get(i)?;
        if !pitched(n.kind) {
            return None;
        }
        Some(classify(note_voice(&self.song, tr, n), n.pitch + 60))
    }

    /// Keep lyrics and times; give every note the pitch the voice sings there
    /// (in the octave closest to the one it had, as UltraStar ignores octaves).
    pub(super) fn repitch(&mut self, only_selected: bool) {
        if self.song.notes.is_empty() {
            self.status = t("No hay notas").into();
            return;
        }
        let Some(track) = self.track_or_listen(PitchThen::Repitch(only_selected)) else { return };
        let idx: Vec<usize> = if only_selected && !self.selected.is_empty() {
            self.sel_vec()
        } else {
            (0..self.song.notes.len()).filter(|&i| !self.song.duet || self.song.notes[i].player == self.active_player).collect()
        };
        let mut new = vec![];
        let (mut same, mut silent) = (0, 0);
        for i in idx {
            let n = &self.song.notes[i];
            if !pitched(n.kind) {
                continue;
            }
            match note_voice(&self.song, &track, n) {
                Some(m) => {
                    let p = fold_near(m, (n.pitch + 60) as f32).round() as i32 - 60;
                    if p == n.pitch {
                        same += 1;
                    } else {
                        new.push((i, p));
                    }
                }
                None => silent += 1,
            }
        }
        if !new.is_empty() {
            self.push_undo();
            for &(i, p) in &new {
                self.song.notes[i].pitch = p;
            }
            self.dirty = true;
        }
        self.status = tf(
            "Tonos recalculados (letra y tiempos intactos): {} cambiadas, {} ya estaban bien, {} sin voz clara (sin tocar)",
            &[new.len().to_string(), same.to_string(), silent.to_string()],
        );
    }

    pub(super) fn open_score(&mut self) {
        if self.song.notes.is_empty() {
            self.status = t("No hay notas").into();
            return;
        }
        if self.track_or_listen(PitchThen::Score).is_some() {
            self.score_state.show = true;
            win::raise(t("🎤 Puntuación de prueba"));
        }
    }

    pub(super) fn save_pitch_picture(&mut self) {
        let Some(track) = self.track_or_listen(PitchThen::Plot) else { return };
        let Some(img) = pitch_picture(&self.song, &track, self.active_player) else {
            self.status = t("No hay notas").into();
            return;
        };
        let name = if self.song.title.is_empty() { t("tono").to_string() } else { format!("{} - {}", self.song.title, t("tono")) };
        let mut dlg = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(format!("{name}.png"));
        if let Some(d) = &self.project_dir {
            dlg = dlg.set_directory(d);
        }
        let Some(path) = dlg.save_file() else { return };
        self.write_pitch_picture(img, &path);
    }

    pub(super) fn write_pitch_picture(&mut self, img: image::RgbImage, path: &std::path::Path) {
        match img.save(path) {
            Ok(()) => {
                self.status = tf("Gráfico del tono guardado: {}", &[path.display().to_string()]);
                crate::net::open_url(&path.display().to_string());
            }
            Err(e) => self.status = tf("Error: {}", &[e.to_string()]),
        }
    }

    /// New note made by double click: if the voice sings there, use its pitch.
    pub(super) fn snap_new_note_to_voice(&mut self) {
        if !self.pitch_colors {
            return;
        }
        let Some(&i) = self.selected.iter().next() else { return };
        if let Some(m) = self.note_voice_at(i) {
            let n = &mut self.song.notes[i];
            n.pitch = fold_near(m, (n.pitch + 60) as f32).round() as i32 - 60;
            self.status = tf("Nota puesta en el tono que canta la voz: {}", &[song::midi_name(n.pitch + 60)]);
        }
    }

    // ------------------------------------------------------------------ the tuner in the note panel

    pub(super) fn tuner(&mut self, ui: &mut egui::Ui, i: usize) {
        let pitch = self.song.notes[i].pitch;
        if self.pitch_track().is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Para saber si la nota casa con la voz:")).color(self.th.dim));
                if ui.add_enabled(!self.busy() && self.audio.is_some(), egui::Button::new(t("🎤 Escuchar la voz"))).clicked() {
                    self.listen_voice(PitchThen::Nothing, true);
                }
            });
            return;
        }
        let voice = self.note_voice_at(i);
        let target = (pitch + 60) as f32;
        // gauge: -6 … +6 semitones around the note
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(300.0), 34.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        let bar = egui::Rect::from_min_max(egui::pos2(rect.min.x + 4.0, rect.min.y + 8.0), egui::pos2(rect.max.x - 4.0, rect.min.y + 22.0));
        let x_of = |d: f32| bar.center().x + d.clamp(-6.0, 6.0) / 6.0 * bar.width() / 2.0;
        p.rect_filled(bar, 4.0, MATCH_OFF.linear_multiply(0.35));
        p.rect_filled(egui::Rect::from_x_y_ranges(x_of(-1.5)..=x_of(1.5), bar.y_range()), 0.0, MATCH_NEAR.linear_multiply(0.45));
        p.rect_filled(egui::Rect::from_x_y_ranges(x_of(-0.5)..=x_of(0.5), bar.y_range()), 0.0, MATCH_GOOD.linear_multiply(0.7));
        for d in -6..=6 {
            let x = x_of(d as f32);
            let h = if d == 0 { 7.0 } else { 3.0 };
            p.line_segment([egui::pos2(x, bar.min.y - h), egui::pos2(x, bar.min.y)], egui::Stroke::new(1.0_f32, self.th.dim));
        }
        p.text(egui::pos2(bar.min.x, bar.max.y + 1.0), egui::Align2::LEFT_TOP, t("más grave"), egui::FontId::proportional(10.0), self.th.dim);
        p.text(egui::pos2(bar.max.x, bar.max.y + 1.0), egui::Align2::RIGHT_TOP, t("más aguda"), egui::FontId::proportional(10.0), self.th.dim);
        let m = classify(voice, pitch + 60);
        if let Some(v) = voice {
            let d = fold_near(v, target) - target;
            let x = x_of(d);
            p.line_segment([egui::pos2(x, bar.min.y - 6.0), egui::pos2(x, bar.max.y + 4.0)], egui::Stroke::new(3.0_f32, m.color()));
            p.circle_filled(egui::pos2(x, bar.min.y - 6.0), 4.0, m.color());
        }
        let msg = match m {
            Match::Good => t("✔ Casa: la voz canta esta nota").to_string(),
            Match::NoVoice => t("Aquí no se oye la voz con claridad").to_string(),
            Match::Near(d) | Match::Off(d) if d > 0 => tf("La voz canta {} semitono(s) más aguda: sube la nota", &[d.to_string()]),
            Match::Near(d) | Match::Off(d) => tf("La voz canta {} semitono(s) más grave: baja la nota", &[(-d).to_string()]),
        };
        ui.label(RichText::new(msg).color(m.color()).strong());
        if m.diff() != 0 {
            let want = pitch + m.diff();
            if ui
                .button(tf("✔ Poner el tono de la voz ({})", &[song::midi_name(want + 60)]))
                .on_hover_text(t("Mueve la nota al tono que canta la voz, en la misma octava"))
                .clicked()
            {
                self.set_selected_pitch(want);
            }
        }
    }

    // ------------------------------------------------------------------ score window

    pub(super) fn score_window(&mut self, ctx: &egui::Context) {
        let mut open = self.score_state.show;
        let mut go = None;
        let mut repitch = false;
        let dim = self.th.dim;
        let Some(track) = self.pitch_track().cloned() else {
            self.score_state.show = false;
            return;
        };
        let player = self.active_player;
        let tol = 2 - self.score_state.level as i32;
        let sc = score(&self.song, &track, player, tol);
        let has_vocal = self.vocal.is_some();
        // notes two or more semitones away from the voice
        let mut off: Vec<(usize, String, i32)> = vec![];
        let mut order: Vec<usize> = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == player).collect();
        order.sort_by_key(|&i| self.song.notes[i].start);
        for i in order {
            let n = &self.song.notes[i];
            if pitched(n.kind) {
                if let Match::Off(d) = classify(note_voice(&self.song, &track, n), n.pitch + 60) {
                    let text = n.text.trim().replace('~', "…");
                    off.push((i, if text.is_empty() { "~".into() } else { text }, d));
                }
            }
        }
        Win::new(t("🎤 Puntuación de prueba")).open(&mut open).default_width(460.0).default_height(460.0).show(ctx, |ui| {
            ui.label(RichText::new(t("Lo que sacaría alguien que cantase exactamente como la voz de la canción, contado como en UltraStar.")).color(dim));
            ui.horizontal(|ui| {
                ui.label(t("Dificultad"));
                for (k, name) in [(0u8, t("Fácil")), (1, t("Normal")), (2, t("Difícil"))] {
                    ui.selectable_value(&mut self.score_state.level, k, name);
                }
            });
            if self.song.duet {
                ui.label(tf("Cantante {}", &[(player + 1).to_string()]));
            }
            let total = sc.total();
            let col = if total >= 8500 { MATCH_GOOD } else if total >= 6500 { MATCH_NEAR } else { MATCH_OFF };
            ui.label(RichText::new(format!("{total} / 10000")).size(30.0).strong().color(col));
            ui.add(egui::ProgressBar::new(total as f32 / 10000.0).fill(col));
            ui.label(tf("Notas: {} · Frases: {}", &[format!("{:.0}", sc.notes), format!("{:.0}", sc.lines)]));
            let voiced = sc.beats - sc.silent;
            ui.label(tf("{} de {} pulsos con voz casan con su nota", &[sc.hit.to_string(), voiced.to_string()]));
            if sc.silent > 0 {
                ui.label(RichText::new(tf("{} pulsos sin voz clara (cuentan como fallo)", &[sc.silent.to_string()])).color(dim));
            }
            let msg = if total >= 8500 {
                t("Las notas casan bien con la voz.")
            } else if total >= 6500 {
                t("Bastante bien, pero hay frases que revisar.")
            } else {
                t("Muchas notas no casan con la voz: revisa las frases de abajo o recalcula los tonos.")
            };
            ui.label(RichText::new(msg).color(col).strong());
            if !has_vocal {
                ui.label(RichText::new(t("Consejo: con la voz aislada (Demucs) la comparación es más fiable.")).color(dim));
            }
            ui.horizontal(|ui| {
                if ui.button(t("Recalcular solo los tonos")).on_hover_text(t("Mantiene la letra y los tiempos y pone a cada nota el tono que canta la voz")).clicked() {
                    repitch = true;
                }
            });
            ui.separator();
            if !off.is_empty() {
                ui.label(RichText::new(tf("Notas que no casan con la voz: {}", &[off.len().to_string()])).strong().color(MATCH_OFF));
                ui.horizontal_wrapped(|ui| {
                    for &(i, ref text, d) in off.iter().take(40) {
                        let arrow = if d > 0 { format!("+{d}") } else { format!("−{}", -d) };
                        if ui.small_button(format!("{text} {arrow}")).on_hover_text(t("Ir a esta nota")).clicked() {
                            go = Some(i);
                        }
                    }
                });
                ui.separator();
            }
            let weak: Vec<&LineScore> = sc.per_line.iter().filter(|l| l.ratio < 0.75).collect();
            if weak.is_empty() {
                ui.label(RichText::new(t("Todas las frases salen bien.")).color(MATCH_GOOD));
            } else {
                ui.label(RichText::new(tf("Frases flojas: {}", &[weak.len().to_string()])).strong());
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for l in weak {
                        ui.horizontal(|ui| {
                            let c = if l.ratio >= 0.5 { MATCH_NEAR } else { MATCH_OFF };
                            ui.label(RichText::new(format!("{:>3.0} %", l.ratio * 100.0)).monospace().color(c));
                            if ui.small_button("▶").on_hover_text(t("Ir a esta frase")).clicked() {
                                go = Some(l.first);
                            }
                            let text: String = l.text.chars().take(48).collect();
                            ui.label(text);
                        });
                    }
                });
            }
        });
        self.score_state.show = open;
        if let Some(i) = go {
            self.focus_note(i);
        }
        if repitch {
            self.repitch(false);
        }
    }

    /// «Nota Do5 · Voz Re5 (+2)» for the note under the playback cursor.
    pub(super) fn live_compare(&self, pos: f64) -> Option<(String, Color32)> {
        if !self.pitch_colors {
            return None;
        }
        let tr = self.pitch_track()?;
        let beat = self.song.sec_to_beat(pos);
        let n = self.song.notes.iter().find(|n| (!self.song.duet || n.player == self.active_player) && pitched(n.kind) && (n.start as f64) <= beat && (n.end() as f64) > beat)?;
        let target = n.pitch + 60;
        let v = voice_between(tr, pos - 0.06, pos + 0.06, 0.3);
        let m = classify(v, target);
        let voice = match v {
            Some(x) => {
                // the real octave the voice sings, so octave jumps can be seen too
                let f = x.round() as i32;
                let d = m.diff();
                if d == 0 { tf("voz {} ✔", &[song::midi_name(f)]) } else { tf("voz {} ({})", &[song::midi_name(f), if d > 0 { format!("+{d}") } else { format!("\u{2212}{}", -d) }]) }
            }
            None => t("sin voz").to_string(),
        };
        Some((format!("{} {} · {}", t("Nota"), song::midi_name(target), voice), m.color()))
    }

    /// Floating legend on the note map.
    pub(super) fn pitch_check_bar(&mut self, ui: &mut egui::Ui) {
        if self.pitch_track().is_none() {
            if ui
                .add_enabled(!self.busy() && self.audio.is_some(), egui::Button::new(t("🎤 Escuchar la voz")))
                .on_hover_text(t("Escucha la voz de la canción para colorear cada nota según case con lo que canta"))
                .clicked()
            {
                self.listen_voice(PitchThen::Nothing, true);
            }
            ui.label(RichText::new(t("para ver si las notas casan")).small().color(self.th.dim));
            return;
        }
        if ui.checkbox(&mut self.pitch_colors, t("¿Casa con la voz?")).on_hover_text(t("Marca cada nota según el tono que canta la voz. Las notas nuevas (doble clic) se ponen en ese tono.")).changed() {
            self.save_config();
        }
        if self.pitch_colors {
            for (c, name) in [(MATCH_GOOD, t("casa")), (MATCH_NEAR, t("±1")), (MATCH_OFF, t("no")), (MATCH_NONE, t("sin voz"))] {
                let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 2.0, c);
                ui.label(RichText::new(name).small());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_of(notes: &[(f64, f64, f32)], secs: f64) -> analysis::PitchTrack {
        let n = (secs / analysis::HOP_S) as usize;
        let mut midi = vec![f32::NAN; n];
        for (f, m) in midi.iter_mut().enumerate() {
            let t = analysis::frame_time(f);
            if let Some(x) = notes.iter().find(|x| t >= x.0 && t < x.1) {
                *m = x.2;
            }
        }
        analysis::PitchTrack { conf: vec![1.0; n], db: vec![-10.0; n], midi }
    }

    #[test]
    fn trusts_a_block_of_the_same_note_that_mostly_matches() {
        let mut song = Song::default();
        song.bpm = 240.0; // a beat = 1/16 s
        song.gap = 0.0;
        // six notes on A3 (pitch -3); the voice sings A3 but on the 1st and 5th the detector heard something else
        song.notes = (0..6).map(|k| Note::new(k * 8, 7, -3, "la ")).collect();
        let s = |k: i32| k as f64 * 0.5;
        let tr = track_of(&[(s(0), s(0) + 0.44, 52.0), (s(1), s(4), 57.0), (s(4), s(4) + 0.44, 50.0), (s(5), s(6), 57.0)], 4.0);
        let idx: Vec<usize> = (0..6).collect();
        assert!(note_agreement(&song, &tr, &song.notes[0]).1 < 0.35);
        assert!(note_agreement(&song, &tr, &song.notes[1]).1 > 0.9);
        let trusted = trusted_runs(&song, &tr, &idx);
        assert_eq!(trusted.len(), 6);
        // but not when most of the block disagrees
        let bad = track_of(&[(0.0, 2.2, 52.0), (s(5), s(6), 57.0)], 4.0);
        assert!(trusted_runs(&song, &bad, &idx).is_empty());
    }

    #[test]
    fn reviewed_notes_are_kept_with_the_song() {
        let dir = std::env::temp_dir().join(format!("ust-rev-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let txt = dir.join("Canción.txt");
        let mut set = std::collections::HashSet::new();
        set.insert(fixes::review_key(&Note::new(8, 4, -3, "la")));
        fixes::save_reviewed(&txt, &set);
        assert_eq!(fixes::load_reviewed(&txt), set);
        assert!(fixes::reviewed_path(&txt).ends_with("Canción.revisadas.json"));
    }

    #[test]
    fn colours_scores_and_repitches_by_the_voice() {
        let mut song = Song::default();
        song.bpm = 240.0; // a beat = 1/16 s
        song.gap = 0.0;
        // voice: C4 for 1 s, E4 (sung an octave up: E5) for 1 s, then silence
        let tr = track_of(&[(0.0, 1.0, 60.0), (1.0, 2.0, 76.0)], 4.0);
        let mut a = Note::new(0, 16, 0, "la ");
        a.line_break_after = true;
        let b = Note::new(16, 16, 3, "lo "); // D#4: one below E
        let c = Note::new(40, 8, 7, "lu"); // nothing sung there
        song.notes = vec![a, b, c];
        assert_eq!(classify(note_voice(&song, &tr, &song.notes[0]), 60), Match::Good);
        assert_eq!(classify(note_voice(&song, &tr, &song.notes[1]), 63), Match::Near(1));
        assert_eq!(classify(note_voice(&song, &tr, &song.notes[2]), 67), Match::NoVoice);
        assert_eq!(classify(Some(70.0), 60), Match::Off(-2));
        // normal difficulty: the near note counts, the silent one does not
        let normal = score(&song, &tr, 0, 1);
        let hard = score(&song, &tr, 0, 0);
        assert!(normal.total() > hard.total());
        assert_eq!(normal.per_line.len(), 2);
        assert_eq!(normal.per_line[0].ratio, 1.0);
        assert!(normal.total() < 10000 && normal.total() > 6000, "{}", normal.total());
        // the picture is made
        let img = pitch_picture(&song, &tr, 0).unwrap();
        assert!(img.width() > 1000 && img.height() > 50);
    }
}
