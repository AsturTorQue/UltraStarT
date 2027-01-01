//! Listening tools to pick the right note: mixer (song / voice / note tones / click),
//! tone sound and octave, stereo split, and note-by-note comparison with the audio.

use super::*;
use egui::RichText;

/// Sound used to play the notes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Timbre {
    Soft,
    Piano,
    Organ,
    Bright,
    VoiceA,
    VoiceO,
    VoiceU,
    Flute,
    Clarinet,
    Guitar,
    Strings,
    Synth,
    Vibes,
}

/// Vowel formants (frequency Hz, bandwidth Hz, gain): what makes a tone sound like a sung vowel.
const VOWEL_A: [(f64, f64, f64); 4] = [(780.0, 110.0, 1.0), (1180.0, 120.0, 0.6), (2600.0, 160.0, 0.3), (3300.0, 200.0, 0.15)];
const VOWEL_O: [(f64, f64, f64); 4] = [(470.0, 90.0, 1.0), (820.0, 110.0, 0.55), (2700.0, 160.0, 0.12), (3300.0, 200.0, 0.06)];
const VOWEL_U: [(f64, f64, f64); 4] = [(330.0, 80.0, 1.0), (720.0, 100.0, 0.3), (2500.0, 150.0, 0.05), (3300.0, 200.0, 0.03)];

fn vowel(ph: f64, f0: f64, tt: f64, formants: &[(f64, f64, f64); 4]) -> f64 {
    // gentle vibrato that starts after a moment, like a singer holding a note
    let vib = 0.35 * ((tt - 0.25) / 0.3).clamp(0.0, 1.0) * (2.0 * std::f64::consts::PI * 5.5 * tt).sin();
    let n = ((4500.0 / f0.max(40.0)) as usize).clamp(1, 40);
    let mut v = 0.0;
    let mut norm = 0.0;
    for k in 1..=n {
        let h = k as f64 * f0;
        let g: f64 = formants.iter().map(|&(f, bw, a)| a / (1.0 + ((h - f) / bw).powi(2))).sum::<f64>() + 0.04 / k as f64;
        v += g * (k as f64 * (ph + vib)).sin();
        norm += g;
    }
    v / norm.max(1e-6) * 1.6
}

impl Timbre {
    pub const ALL: [Timbre; 13] = [
        Timbre::Soft,
        Timbre::Piano,
        Timbre::Organ,
        Timbre::Bright,
        Timbre::VoiceA,
        Timbre::VoiceO,
        Timbre::VoiceU,
        Timbre::Flute,
        Timbre::Clarinet,
        Timbre::Guitar,
        Timbre::Strings,
        Timbre::Synth,
        Timbre::Vibes,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Timbre::Soft => "suave",
            Timbre::Piano => "piano",
            Timbre::Organ => "organo",
            Timbre::Bright => "brillante",
            Timbre::VoiceA => "voz_a",
            Timbre::VoiceO => "voz_o",
            Timbre::VoiceU => "voz_u",
            Timbre::Flute => "flauta",
            Timbre::Clarinet => "clarinete",
            Timbre::Guitar => "guitarra",
            Timbre::Strings => "cuerdas",
            Timbre::Synth => "sintetizador",
            Timbre::Vibes => "vibrafono",
        }
    }
    pub fn from_key(s: &str) -> Timbre {
        Timbre::ALL.into_iter().find(|v| v.key() == s).unwrap_or(Timbre::Organ)
    }
    pub fn label(self) -> &'static str {
        match self {
            Timbre::Soft => t("Suave (sinusoidal)"),
            Timbre::Piano => t("Piano"),
            Timbre::Organ => t("Órgano"),
            Timbre::Bright => t("Brillante (se oye sobre la música)"),
            Timbre::VoiceA => t("Voz humana «aaa»"),
            Timbre::VoiceO => t("Voz humana «ooo»"),
            Timbre::VoiceU => t("Voz humana «uuu» (tarareo)"),
            Timbre::Flute => t("Flauta"),
            Timbre::Clarinet => t("Clarinete"),
            Timbre::Guitar => t("Guitarra"),
            Timbre::Strings => t("Cuerdas (violín)"),
            Timbre::Synth => t("Sintetizador"),
            Timbre::Vibes => t("Vibráfono"),
        }
    }
    /// One sample at phase `ph` (radians), `tt` seconds after the note starts, for a tone of `f0` Hz.
    pub(super) fn sample(self, ph: f64, tt: f64, f0: f64) -> f64 {
        let s = |k: f64| (ph * k).sin();
        match self {
            Timbre::Soft => s(1.0),
            Timbre::Piano => (s(1.0) + 0.5 * s(2.0) + 0.3 * s(3.0) + 0.15 * s(4.0)) * 0.65 * (0.35 + 0.65 * (-tt * 3.0).exp()),
            Timbre::Organ => (s(1.0) + 0.6 * s(2.0) + 0.4 * s(3.0) + 0.25 * s(4.0) + 0.15 * s(6.0)) * 0.5,
            Timbre::Bright => (1..=10).map(|k| s(k as f64) / k as f64).sum::<f64>() * 0.55,
            Timbre::VoiceA => vowel(ph, f0, tt, &VOWEL_A),
            Timbre::VoiceO => vowel(ph, f0, tt, &VOWEL_O),
            Timbre::VoiceU => vowel(ph, f0, tt, &VOWEL_U),
            Timbre::Flute => {
                let vib = 0.15 * ((tt - 0.2) / 0.3).clamp(0.0, 1.0) * (2.0 * std::f64::consts::PI * 5.0 * tt).sin();
                (ph + vib).sin() * 0.9 + 0.12 * (2.0 * (ph + vib)).sin() + 0.05 * (3.0 * (ph + vib)).sin()
            }
            // only odd harmonics: the hollow sound of a clarinet
            Timbre::Clarinet => (s(1.0) + 0.45 * s(3.0) + 0.3 * s(5.0) + 0.18 * s(7.0) + 0.1 * s(9.0)) * 0.6,
            // plucked: bright at first, then softer and quieter
            Timbre::Guitar => {
                let d = (-tt * 2.5).exp();
                (1..=8).map(|k| s(k as f64) / k as f64 * (-(k as f64 - 1.0) * tt * 4.0).exp()).sum::<f64>() * 0.7 * (0.15 + 0.85 * d)
            }
            Timbre::Strings => {
                let vib = 0.25 * ((tt - 0.15) / 0.3).clamp(0.0, 1.0) * (2.0 * std::f64::consts::PI * 6.0 * tt).sin();
                let att = (tt / 0.12).min(1.0);
                (1..=12).map(|k| (k as f64 * (ph + vib)).sin() / k as f64).sum::<f64>() * 0.5 * att
            }
            // square-ish wave
            Timbre::Synth => (0..6).map(|i| s((2 * i + 1) as f64) / (2 * i + 1) as f64).sum::<f64>() * 0.75,
            Timbre::Vibes => (s(1.0) + 0.25 * s(4.0) * (-tt * 6.0).exp()) * (0.25 + 0.75 * (-tt * 1.5).exp()) * (1.0 + 0.25 * (2.0 * std::f64::consts::PI * 4.5 * tt).sin()) * 0.8,
        }
    }
}

/// Playing a song little by little: the first block, the next ones, and how far ahead of the
/// cursor they are kept ready.
/// The first block is short so the sound starts at once (preparing a whole 5-minute song first
/// took a noticeable moment); the next ones are one second each, prepared on their own thread
/// (see Player::play_stream).
const STREAM_FIRST_S: f64 = 1.0;
const STREAM_BLOCK_S: f64 = 1.0;

/// Many UltraStar files use a #BPM that is 2, 4 or 8 times the real tempo, so the notes can be
/// placed more finely. The metronome brings it back to a tempo people can follow (up to 200 per
/// minute): returns how many UltraStar beats go between clicks and the clicks per minute.
pub(crate) fn metronome_step(bpm: f64) -> (f64, f64) {
    let mut step = 4.0;
    let mut tempo = bpm.max(1.0);
    while tempo > 200.0 && step < 256.0 {
        tempo /= 2.0;
        step *= 2.0;
    }
    while tempo < 50.0 && step > 1.0 {
        tempo *= 2.0;
        step /= 2.0;
    }
    (step, tempo)
}

/// What to hear when comparing a note.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Listen {
    /// Song (with the current mix) and the note tones together.
    Both,
    ToneOnly,
    AudioOnly,
    /// Audio, then the tone alone, then both together.
    Alternate,
}

#[derive(Clone, Debug)]
pub(crate) struct Audition {
    pub notes: Vec<usize>,
    pub mode: Listen,
    /// Where the playhead goes back to when it ends.
    pub return_to: f64,
    /// a pinned stretch (start beat, end beat, singer): its notes are taken again each time it
    /// sounds, so a note moved or changed inside it is heard as it is now
    pub span: Option<(i32, i32, u8)>,
}

/// Which layers to render.
#[derive(Clone, Copy)]
struct Layers {
    song: bool,
    tones: bool,
    click: bool,
}

const ALL_LAYERS: Layers = Layers { song: true, tones: true, click: true };

/// A copy of everything needed to mix the song (audio, notes and volumes), so playback can be
/// prepared on its own thread while the screen keeps drawing.
pub(crate) struct Mix {
    sr: u32,
    ch: usize,
    stereo_split: bool,
    tracks: Vec<(Arc<AudioData>, f32)>,
    notes: Vec<Note>,
    bpm: f64,
    gap_ms: f64,
    vol_notes: f32,
    tone_octave: i32,
    timbre: Timbre,
    vol_click: f32,
}

impl Mix {
    fn beat_to_sec(&self, beat: f64) -> f64 {
        self.gap_ms / 1000.0 + beat * 15.0 / self.bpm.max(1.0)
    }

    fn sec_to_beat(&self, sec: f64) -> f64 {
        (sec - self.gap_ms / 1000.0) / (15.0 / self.bpm.max(1.0))
    }

    /// Exactly `n` frames starting at frame `f0`, so consecutive blocks join without gaps.
    pub(crate) fn render_frames(&self, f0: usize, n: usize) -> Vec<f32> {
        let sr = self.sr as f64;
        let mut b = self.render(f0 as f64 / sr, (f0 + n) as f64 / sr);
        b.resize(n * self.ch, 0.0);
        b
    }

    /// Mix `t0..t1` seconds.
    fn render(&self, t0: f64, t1: f64) -> Vec<f32> {
        let sr = self.sr;
        let ch = self.ch;
        let frames = ((t1 - t0).max(0.0) * sr as f64) as usize;
        let mut out = vec![0.0f32; frames * ch];
        // layer → channel: the song on the left and the tones on the right when split
        let add = |out: &mut Vec<f32>, f: usize, side: usize, v: f32| {
            if ch == 1 {
                out[f] += v;
            } else {
                out[f * 2 + side] += v;
            }
        };
        {
            for (a, g) in &self.tracks {
                let (a, g) = (a.as_ref(), *g);
                let ratio = a.sr as f64 / sr as f64;
                let base = t0 * a.sr as f64;
                for f in 0..frames {
                    let j = (base + f as f64 * ratio) as isize;
                    if j >= 0 && (j as usize) < a.mono.len() {
                        let v = a.mono[j as usize] * g;
                        if ch == 1 {
                            out[f] += v;
                        } else {
                            out[f * 2] += v;
                            if !self.stereo_split {
                                out[f * 2 + 1] += v;
                            }
                        }
                    }
                }
            }
        }
        if self.vol_notes > 0.0 {
            for note in &self.notes {
                let a = self.beat_to_sec(note.start as f64);
                let b = self.beat_to_sec(note.end() as f64);
                if b <= t0 || a >= t1 {
                    continue;
                }
                let f = audio::midi_to_hz(note.pitch as f64 + 60.0 + 12.0 * self.tone_octave as f64);
                let rap = matches!(note.kind, NoteKind::Rap | NoteKind::RapGolden);
                let len = ((b - a) * sr as f64) as usize;
                let s0 = ((a - t0) * sr as f64).round() as isize;
                let mut ph = 0.0f64;
                for k in 0..len {
                    let fi = s0 + k as isize;
                    if fi < 0 {
                        ph += 2.0 * std::f64::consts::PI * f / sr as f64;
                        continue;
                    }
                    if fi as usize >= frames {
                        break;
                    }
                    let tt = k as f64 / sr as f64;
                    let env = (tt / 0.01).min(1.0) * (((len - k) as f64 / sr as f64) / 0.03).min(1.0);
                    ph += 2.0 * std::f64::consts::PI * f / sr as f64;
                    let v = if rap { (ph * 0.5).sin().signum() * 0.3 * (-tt * 20.0).exp() } else { self.timbre.sample(ph, tt, f) };
                    add(&mut out, fi as usize, 1, (v * env) as f32 * self.vol_notes * 0.45);
                }
            }
        }
        if self.vol_click > 0.0 {
            let (step, _) = metronome_step(self.bpm);
            let mut b = (self.sec_to_beat(t0) / step).floor() * step;
            loop {
                let tb = self.beat_to_sec(b);
                if tb > t1 {
                    break;
                }
                // a click that began just before t0 is finished here (playback goes in pieces)
                if tb >= t0 - 0.03 {
                    let s0 = ((tb - t0) * sr as f64).round() as isize;
                    let f = if (b / step).round() as i64 % 4 == 0 { 1500.0 } else { 1000.0 };
                    for k in 0..(0.03 * sr as f64) as usize {
                        let fi = s0 + k as isize;
                        if fi < 0 {
                            continue;
                        }
                        let fi = fi as usize;
                        if fi >= frames {
                            break;
                        }
                        let tt = k as f64 / sr as f64;
                        let v = ((2.0 * std::f64::consts::PI * f * tt).sin() * (-tt * 150.0).exp()) as f32 * self.vol_click * 0.6;
                        add(&mut out, fi, 0, v);
                        if ch == 2 {
                            add(&mut out, fi, 1, v);
                        }
                    }
                }
                b += step;
            }
        }
        out
    }

}

impl App {
    fn mix_sr(&self) -> u32 {
        self.audio.as_ref().map(|a| a.sr).unwrap_or(22050)
    }

    fn mix_channels(&self) -> u16 {
        if self.stereo_split {
            2
        } else {
            1
        }
    }

    /// Everything needed to mix the song, copied so it can be mixed on another thread.
    fn mix_snapshot(&self, layers: Layers, only: Option<&[usize]>) -> Mix {
        let mut tracks: Vec<(Arc<AudioData>, f32)> = vec![];
        if layers.song {
            if let Some(a) = &self.audio {
                // (only the voice, if this song has it apart)
                if (!self.listen_vocal || self.vocal.is_none()) && self.vol_audio > 0.0 {
                    tracks.push((a.clone(), self.vol_audio));
                }
            }
            if let Some(v) = &self.vocal {
                let g = if self.listen_vocal && self.vol_voice <= 0.0 { self.vol_audio } else { self.vol_voice };
                if g > 0.0 {
                    tracks.push((v.clone(), g));
                }
            }
            if let Some(b) = &self.backing {
                if self.vol_backing > 0.0 {
                    tracks.push((b.clone(), self.vol_backing));
                }
            }
            // karaoke: only the music, the voice taken out
            if self.karaoke {
                if let Some(i) = &self.instrumental {
                    tracks = vec![(i.clone(), self.vol_audio.max(0.05))];
                }
            }
        }
        // in the game the note tones are optional and there is never a click
        let (vol_notes, vol_click) = if self.in_game() {
            (if self.game.tones && !self.game.listen { self.vol_notes.max(0.25) } else { 0.0 }, 0.0)
        } else {
            (self.vol_notes, self.vol_click)
        };
        let mut notes = vec![];
        if layers.tones && vol_notes > 0.0 {
            let list: Vec<usize> = match only {
                Some(v) => v.to_vec(),
                None => (0..self.song.notes.len()).collect(),
            };
            for i in list {
                let Some(note) = self.song.notes.get(i) else { continue };
                if note.kind == NoteKind::Freestyle && only.is_none() {
                    continue;
                }
                notes.push(note.clone());
            }
        }
        Mix {
            sr: self.mix_sr(),
            ch: self.mix_channels() as usize,
            stereo_split: self.stereo_split,
            tracks,
            notes,
            bpm: self.song.bpm,
            gap_ms: self.song.gap,
            vol_notes,
            // in the game the beeps sound where the voice sings, however the notes are written
            tone_octave: self.tone_octave + if self.in_game() { self.game.octave } else { 0 },
            timbre: self.timbre,
            vol_click: if layers.click { vol_click } else { 0.0 },
        }
    }

    /// Render `t0..t1` seconds of the chosen layers. `only` limits the tones to some notes.
    fn render(&self, t0: f64, t1: f64, layers: Layers, only: Option<&[usize]>) -> Vec<f32> {
        self.mix_snapshot(layers, only).render(t0, t1)
    }

    /// Normal playback of the whole song from the playhead.
    pub(super) fn play_song(&mut self, from: f64) {
        self.audition = None;
        let dur = self.duration().max(1.0);
        let sr = self.mix_sr();
        if (self.player.speed - 1.0).abs() > 0.01 {
            // other speeds stretch a piece of the song from here (see Player::play_buf)
            let secs = (360.0 * self.player.speed).min(90.0 * self.player.speed.max(1.0));
            let buf = self.render(from, (from + secs).min(dur), ALL_LAYERS, None);
            self.player.play_buf(buf, sr, self.mix_channels(), 0.0, from);
        } else {
            // a short first block, so it sounds at once; the rest is prepared on another thread
            // while it plays
            let f0 = (from.max(0.0) * sr as f64) as usize;
            let end = (dur * sr as f64) as usize + sr as usize / 2;
            let first = end.saturating_sub(f0).min((STREAM_FIRST_S * sr as f64) as usize);
            let mix = self.mix_snapshot(ALL_LAYERS, None);
            let block = mix.render_frames(f0, first);
            let mut next = f0 + first;
            let n = (STREAM_BLOCK_S * sr as f64) as usize;
            let more = Box::new(move || {
                if next >= end {
                    return None;
                }
                let b = mix.render_frames(next, n);
                next += n;
                Some(b)
            });
            self.player.play_stream(block, sr, self.mix_channels(), f0 as f64 / sr as f64, more);
        }
        if let Some(e) = &self.player.last_error {
            self.status = e.clone();
        }
    }

    /// Playback speed: slower to hear the pitch better, faster to go through the song.
    pub(super) fn speed_box(&mut self, ui: &mut egui::Ui) {
        const SPEEDS: [f64; 14] = [0.125, 0.25, 0.5, 0.6, 0.75, 0.9, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
        let cur = self.player.speed;
        let label = |v: f64| format!("{}×", format!("{:.3}", v).trim_end_matches('0').trim_end_matches('.').replace('.', ","));
        let mut chosen = cur;
        let shown = RichText::new(label(cur)).color(if (cur - 1.0).abs() > 0.01 { crate::theme::warn() } else { self.th.text });
        kit::choice(ui, "play_speed", 72.0, shown, SPEEDS.map(label), |ui| {
                for v in SPEEDS {
                    ui.selectable_value(&mut chosen, v, label(v));
                }
            })
            .on_hover_text(t("Velocidad de reproducción. Más lenta para oír mejor el tono de cada nota; más rápida para repasar. El tono no cambia."));
        if (chosen - cur).abs() > 0.001 {
            self.set_speed(chosen);
        }
    }

    pub(super) fn set_speed(&mut self, v: f64) {
        self.player.speed = v.clamp(0.125, 8.0);
        self.status = tf("Velocidad: {}", &[format!("{}%", (self.player.speed * 1000.0).round() / 10.0)]);
        if self.player.playing {
            if self.audition.is_some() {
                self.play_audition();
            } else {
                let pos = self.player.position();
                self.play_song(pos);
            }
        }
    }

    /// Metronome on/off for the transport bar: a click on every beat, stronger at the start of each bar.
    pub(super) fn metronome_button(&mut self, ui: &mut egui::Ui) {
        let on = self.vol_click > 0.0;
        let b = egui::Button::new(RichText::new(t("Metrónomo")).color(if on { Color32::WHITE } else { self.th.dim })).fill(if on { GOLD.linear_multiply(0.55) } else { self.th.panel });
        if ui
            .add(b)
            .on_hover_text(tf("Suena un clic en cada tiempo según el BPM de la canción ({}), más fuerte al empezar cada compás. El volumen se cambia en «Mezcla».", &[format!("{:.0}", self.song.bpm / 4.0)]))
            .clicked()
        {
            self.vol_click = if on { 0.0 } else { 0.6 };
            self.mix_changed();
        }
    }

    /// Whether the map moves with the playback cursor.
    pub(super) fn follow_button(&mut self, ui: &mut egui::Ui) {
        let active = self.follow > 0 && !self.follow_hold;
        let name = |m: u8| match m {
            0 => t("No seguir"),
            2 => t("Seguir: continuo"),
            _ => t("Seguir: por páginas"),
        };
        let label = if self.follow > 0 && self.follow_hold { t("Seguir cursor (en pausa)").to_string() } else { name(self.follow).to_string() };
        let tip = if self.follow_hold {
            t("Has movido el mapa a mano: no te lleva al cursor hasta que pulses reproducir otra vez o este botón")
        } else {
            t("Cómo sigue el mapa a la reproducción. «Por páginas»: salta cuando el cursor llega al borde. «Continuo»: el cursor se queda al 20 % y el mapa se desplaza, para ver lo que viene. Si mueves el mapa con la rueda mientras suena, deja de seguir hasta que vuelvas a pulsar reproducir.")
        };
        let mut pick = None;
        let all = [name(0), name(1), name(2), t("Seguir cursor (en pausa)")];
        let b = egui::Button::new(RichText::new(format!("{label} ⏷")).color(if active { self.th.accent } else { self.th.dim })).min_size(kit::fit(ui, all.map(|x| format!("{x} ⏷"))));
        let r = egui::menu::menu_custom_button(ui, b, |ui| {
            if self.follow_hold && ui.button(t("Volver a seguir ahora")).clicked() {
                pick = Some(self.follow);
                ui.close_menu();
            }
            for m in [1u8, 2, 0] {
                if ui.selectable_label(self.follow == m, name(m)).clicked() {
                    pick = Some(m);
                    ui.close_menu();
                }
            }
        });
        r.response.on_hover_text(tip);
        if let Some(m) = pick {
            self.follow = m;
            self.follow_hold = false;
            self.save_config();
        }
    }

    /// After changing a volume or sound: keep playing from the same place with the new mix.
    pub(super) fn mix_changed(&mut self) {
        self.save_config();
        if self.player.playing && self.audition.is_none() {
            let pos = self.player.position();
            self.play_song(pos);
        }
    }

    /// Time span of some notes.
    fn notes_span(&self, notes: &[usize]) -> Option<(f64, f64)> {
        let a = notes.iter().filter_map(|&i| self.song.notes.get(i)).map(|n| n.start).min()?;
        let b = notes.iter().filter_map(|&i| self.song.notes.get(i)).map(super::super::song::Note::end).max()?;
        Some((self.song.beat_to_sec(a as f64), self.song.beat_to_sec(b as f64)))
    }

    /// The notes of a pinned stretch, as they are now.
    pub(super) fn notes_in_span(&self, (a, b, p): (i32, i32, u8)) -> Vec<usize> {
        (0..self.song.notes.len()).filter(|&i| {
            let n = &self.song.notes[i];
            n.player == p && n.end() > a && n.start < b
        }).collect()
    }

    /// Listen to the selected notes against the audio. Several notes pin their stretch: later,
    /// listening to one note inside it plays the whole stretch again (with the changes made).
    pub(super) fn audition_selected(&mut self, mode: Listen) {
        let sel = self.sel_vec();
        if sel.is_empty() {
            self.status = t("Selecciona una nota para escucharla").into();
            return;
        }
        if sel.len() > 1 {
            let a = sel.iter().map(|&i| self.song.notes[i].start).min().unwrap_or(0);
            let b = sel.iter().map(|&i| self.song.notes[i].end()).max().unwrap_or(0);
            self.listen_span = Some((a, b, self.song.notes[sel[0]].player));
        }
        let span = if sel.len() > 1 {
            self.listen_span
        } else {
            let n = &self.song.notes[sel[0]];
            self.listen_span.filter(|&(a, b, p)| n.player == p && n.end() > a && n.start < b)
        };
        let notes = match span {
            Some(s) => self.notes_in_span(s),
            None => sel,
        };
        let return_to = match &self.audition {
            Some(a) => a.return_to,
            None => self.player.position(),
        };
        self.audition = Some(Audition { notes, mode, return_to, span });
        self.last_listen = mode;
        self.play_audition();
    }

    fn play_audition(&mut self) {
        // a pinned stretch: its notes as they are now (one may have been moved or changed)
        if let Some(s) = self.audition.as_ref().and_then(|a| a.span) {
            let now = self.notes_in_span(s);
            if let Some(a) = &mut self.audition {
                a.notes = now;
            }
        }
        let Some(a) = self.audition.clone() else { return };
        let Some((n0, n1)) = self.notes_span(&a.notes) else {
            self.audition = None;
            return;
        };
        let pre = self.pre_roll as f64;
        let (t0, t1) = ((n0 - pre).max(0.0), n1 + 0.15);
        let sr = self.mix_sr();
        let ch = self.mix_channels();
        let only = Some(a.notes.as_slice());
        let song = Layers { song: true, tones: false, click: false };
        let tone = Layers { song: false, tones: true, click: false };
        let both = Layers { song: true, tones: true, click: false };
        let buf = match a.mode {
            Listen::Both => self.render(t0, t1, both, only),
            Listen::ToneOnly => self.render(n0, t1, tone, only),
            Listen::AudioOnly => self.render(t0, t1, song, None),
            Listen::Alternate => {
                let gap = vec![0.0f32; (0.35 * sr as f64) as usize * ch as usize];
                let mut v = self.render(t0, t1, song, None);
                v.extend_from_slice(&gap);
                v.extend(self.render(n0, t1, tone, only));
                v.extend_from_slice(&gap);
                v.extend(self.render(t0, t1, both, only));
                v
            }
        };
        let offset = if a.mode == Listen::ToneOnly { n0 } else { t0 };
        self.player.play_buf(buf, sr, ch, 0.0, offset);
        if let Some(e) = &self.player.last_error {
            self.status = e.clone();
            self.audition = None;
        }
    }

    /// Called every frame: loop the comparison or put the playhead back when it ends.
    pub(super) fn audition_tick(&mut self, was_playing: bool) {
        if !was_playing || self.player.playing {
            return;
        }
        let Some(a) = self.audition.clone() else { return };
        if self.audition_loop && !a.notes.is_empty() && self.player.last_error.is_none() {
            self.play_audition();
        } else {
            self.audition = None;
            self.player.seek_paused(a.return_to);
        }
    }

    /// Play a reference tone (piano key) for a moment.
    pub(super) fn play_reference(&mut self, midi: i32) {
        if self.player.playing && self.audition.is_none() {
            return; // don't interrupt the song
        }
        let sr = self.mix_sr();
        let dur = 0.9;
        let f = audio::midi_to_hz(midi as f64 + 12.0 * self.tone_octave as f64);
        let n = (dur * sr as f64) as usize;
        let ch = self.mix_channels() as usize;
        let mut buf = vec![0.0f32; n * ch];
        let mut ph = 0.0f64;
        let g = self.vol_notes.max(0.4) * 0.45;
        for k in 0..n {
            let tt = k as f64 / sr as f64;
            ph += 2.0 * std::f64::consts::PI * f / sr as f64;
            let env = (tt / 0.01).min(1.0) * ((dur - tt) / 0.08).min(1.0);
            let v = (self.timbre.sample(ph, tt, f) * env) as f32 * g;
            for c in 0..ch {
                buf[k * ch + c] = v;
            }
        }
        let return_to = match &self.audition {
            Some(a) => a.return_to,
            None => self.player.position(),
        };
        // an empty "audition" so the playhead returns where it was
        self.audition = Some(Audition { notes: vec![], mode: Listen::ToneOnly, return_to, span: None });
        let pos = self.player.position();
        let speed = std::mem::replace(&mut self.player.speed, 1.0);
        self.player.play_buf(buf, sr, ch as u16, 0.0, pos);
        self.player.speed = speed;
        self.status = tf("Tono de referencia: {}", &[song::midi_name(midi)]);
    }

    /// Set the pitch of the selected note(s) and, if wanted, listen again.
    pub(super) fn set_selected_pitch(&mut self, pitch: i32) {
        let sel = self.sel_vec();
        if sel.is_empty() {
            return;
        }
        let first = self.song.notes[sel[0]].pitch;
        if first == pitch {
            return;
        }
        self.push_undo();
        let d = pitch - first;
        for i in sel {
            self.song.notes[i].pitch += d;
        }
        self.dirty = true;
        self.after_pitch_change();
    }

    pub(super) fn after_pitch_change(&mut self) {
        if self.audition_on_change {
            let mode = self.last_listen;
            self.audition_selected(mode);
        }
    }

    // ------------------------------------------------------------ UI

    /// Compact mix controls for the transport bar.
    pub(super) fn mix_bar(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let mut slider = |ui: &mut egui::Ui, v: &mut f32, label: &str, tip: &str| {
            // the name and its slider stay on the same row when the bar wraps
            super::ui::keep_together(ui, ui.spacing().slider_width + 90.0);
            ui.label(label).on_hover_text(tip);
            let r = ui.add(egui::Slider::new(v, 0.0..=1.0).show_value(false)).on_hover_text(tip);
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                changed = true;
            }
        };
        slider(ui, &mut self.vol_audio, t("🎵 Canción"), t("Volumen de la canción original"));
        if self.vocal.is_some() {
            slider(ui, &mut self.vol_voice, t("🎤 Voz"), t("Volumen de la voz aislada (súbela y baja la canción para oír solo al cantante)"));
        }
        slider(ui, &mut self.vol_notes, t("🎹 Tonos"), t("Volumen del tono de las notas: súbelo o bájalo para compararlo con lo que canta la voz"));
        let b = egui::Button::new(t("🔊 Mezcla")).fill(if self.show_mixer { self.th.accent.linear_multiply(0.5) } else { self.th.panel });
        if !self.simple && ui.add(b).on_hover_text(t("Muestra u oculta la mezcla en la barra de la derecha")).clicked() {
            self.show_mixer = !self.show_mixer;
            self.save_config();
        }
        if changed {
            self.mix_changed();
        }
    }

    /// Every listening control, shown as a foldable block at the top of the right-hand bar.
    pub(super) fn mixer_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let head = egui::Button::new(RichText::new(format!("{}  {}", if self.show_mixer { "⏷" } else { "⏵" }, t("🔊 Mezcla y comparación de tono"))).strong()).frame(false);
        if ui.add(head).on_hover_text(t("Ajusta qué se oye para comparar el tono de cada nota con la voz.")).clicked() {
            self.show_mixer = !self.show_mixer;
            self.save_config();
        }
        if !self.show_mixer {
            ui.separator();
            return;
        }
        let mut karaoke_changed = false;
        {
            ui.spacing_mut().slider_width = (ui.available_width() - 120.0).clamp(70.0, 200.0);
            egui::Grid::new("mixer").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                let mut row = |ui: &mut egui::Ui, label: &str, v: &mut f32, enabled: bool| {
                    ui.label(label);
                    let r = ui.add_enabled(enabled, egui::Slider::new(v, 0.0..=1.0).custom_formatter(|x, _| format!("{:.0} %", x * 100.0)));
                    if r.drag_stopped() || (r.changed() && !r.dragged()) {
                        changed = true;
                    }
                    ui.end_row();
                };
                row(ui, t("🎵 Canción"), &mut self.vol_audio, true);
                ui.label(t("Karaoke"));
                ui.horizontal(|ui| {
                    let has_music = self.instrumental.is_some();
                    let tip = t("Quita la voz y deja sonar solo la música, para cantar encima. Usa la música que sale al aislar la voz (paso 1).");
                    if ui.add_enabled(has_music, egui::Checkbox::new(&mut self.karaoke, t("Solo música (sin voz)"))).on_hover_text(tip).on_disabled_hover_text(tip).changed() {
                        karaoke_changed = true;
                    }
                    if !has_music && self.audio.is_some() && ui.add_enabled(!self.busy(), egui::Button::new(t("🎤 Aislar voz")).small()).on_hover_text(tip).clicked() {
                        self.start_isolation();
                    }
                });
                ui.end_row();
                let has_voice = self.vocal.is_some();
                row(ui, t("🎤 Voz aislada"), &mut self.vol_voice, has_voice);
                if self.backing.is_some() {
                    row(ui, t("👥 Coros"), &mut self.vol_backing, true);
                }
                row(ui, t("🎹 Tonos de las notas"), &mut self.vol_notes, true);
                row(ui, t("Metrónomo"), &mut self.vol_click, true);

                ui.label(t("Sonido de los tonos"));
                kit::choice(ui, "timbre", 100.0, self.timbre.label(), Timbre::ALL.map(|x| x.label()), |ui| {
                    for tb in Timbre::ALL {
                        if ui.selectable_value(&mut self.timbre, tb, tb.label()).changed() {
                            changed = true;
                        }
                    }
                });
                ui.end_row();

                ui.label(t("Octava de los tonos"));
                ui.horizontal(|ui| {
                    for o in -2..=2 {
                        let txt = if o > 0 { format!("+{o}") } else { o.to_string() };
                        if ui.selectable_value(&mut self.tone_octave, o, txt).changed() {
                            changed = true;
                        }
                    }
                })
                .response
                .on_hover_text(t("Solo cambia cómo suenan los tonos (no las notas): útil para comparar con voces graves o agudas"));
                ui.end_row();

                ui.label(t("Antes de la nota"));
                ui.add(egui::Slider::new(&mut self.pre_roll, 0.0..=2.0).custom_formatter(|x, _| format!("{x:.1} s")))
                    .on_hover_text(t("Cuánto audio suena antes de la nota al escucharla, para tener contexto"));
                ui.end_row();

                ui.label(t("🎤 Retardo del micrófono"));
                if ui
                    .add(egui::Slider::new(&mut self.mic_latency_ms, 0.0..=500.0).custom_formatter(|x, _| format!("{x:.0} ms")))
                    .on_hover_text(t("Si tu tono aparece siempre un poco tarde respecto a las notas, sube este valor"))
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();

                ui.label(t("Margen al cantar"));
                ui.horizontal(|ui| {
                    for (v, l) in [(0.5f32, t("Estricto")), (1.0, t("Normal")), (2.0, t("Fácil"))] {
                        if ui.selectable_value(&mut self.sing_tolerance, v, l).changed() {
                            changed = true;
                        }
                    }
                })
                .response
                .on_hover_text(t("Cuántos semitonos puedes desviarte para que la nota cuente como acertada"));
                ui.end_row();
            });
            ui.add_space(4.0);
            if ui
                .checkbox(&mut self.stereo_split, t("Separar en estéreo: canción a la izquierda, tonos a la derecha"))
                .on_hover_text(t("Con auriculares oyes cada cosa por un oído y es más fácil notar si el tono coincide"))
                .changed()
            {
                changed = true;
            }
            if self.vocal.is_some() && ui.checkbox(&mut self.listen_vocal, t("Silenciar la canción y oír solo la voz")).changed() {
                changed = true;
            }
            ui.label(RichText::new(t("E: escuchar la nota con el audio · B: audio, tono y juntos · flechas arriba y abajo: subir o bajar un semitono · clic en el teclado: tono de referencia")).small().color(self.th.dim));
            ui.separator();
        }
        if changed || karaoke_changed {
            if karaoke_changed {
                self.status = if self.karaoke { t("Karaoke: suena solo la música, sin la voz").into() } else { t("Karaoke apagado: vuelve a sonar la canción completa").into() };
            }
            self.mix_changed();
        }
    }

    /// "Compare with the audio" block in the note inspector.
    pub(super) fn compare_panel(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel_vec();
        if sel.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(t("Comparar con el audio")).strong());
        ui.horizontal_wrapped(|ui| {
            let active = |m: Listen, s: &Self| s.audition.as_ref().map(|a| a.mode == m && !a.notes.is_empty()).unwrap_or(false);
            for (m, label, tip) in [
                (Listen::Both, t("▶ Nota + audio"), t("La nota suena sobre la canción (tecla E)")),
                (Listen::ToneOnly, t("🎹 Solo tono"), t("Solo el tono de la nota")),
                (Listen::AudioOnly, t("🎤 Solo audio"), t("Solo la canción en ese momento")),
                (Listen::Alternate, t("A/B Comparar"), t("Primero el audio, después el tono y luego los dos juntos (tecla B)")),
            ] {
                let mut b = egui::Button::new(label);
                if active(m, self) {
                    b = b.fill(self.th.accent.linear_multiply(0.5));
                }
                if ui.add(b).on_hover_text(tip).clicked() {
                    self.audition_selected(m);
                }
            }
        });
        // the pinned stretch
        let dim = self.th.dim;
        if let Some(span) = self.listen_span {
            let n = self.notes_in_span(span).len();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tf("📌 Tramo fijado: {} notas. Escuchar cualquier nota de dentro hace sonar el tramo entero.", &[n.to_string()])).small().color(self.th.accent));
                if ui.small_button(t("✖ Soltar")).on_hover_text(t("Vuelve a escuchar solo las notas seleccionadas")).clicked() {
                    self.listen_span = None;
                }
            });
        } else if sel.len() > 1 {
            ui.label(RichText::new(t("Al escucharlas, este tramo queda fijado: luego puedes seleccionar y mover una sola nota y volver a oír el tramo entero.")).small().color(dim));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.checkbox(&mut self.audition_loop, t("Repetir")).on_hover_text(t("Escucha en bucle mientras cambias el tono")).changed() && !self.audition_loop {
                self.audition = None;
            }
            ui.checkbox(&mut self.audition_on_change, t("Sonar al cambiar el tono"));
        });
        let i = sel[0];
        let pitch = self.song.notes[i].pitch;
        // what the voice really sings there (in the octave of the note)
        let detected = self.note_voice_at(i).map(|m| pitchcheck::fold_near(m, (pitch + 60) as f32));
        ui.horizontal(|ui| {
            ui.label(t("Nota"));
            ui.label(RichText::new(song::midi_name(pitch + 60)).strong());
            if let Some(m) = detected {
                let near = m.round() as i32;
                let cents = ((m - near as f32) * 100.0).round() as i32;
                ui.label(RichText::new(tf("· la voz: {} ({} ct)", &[song::midi_name(near), format!("{cents:+}")])).color(self.th.dim));
            }
        });
        self.tuner(ui, i);
        ui.label(RichText::new(t("Prueba otros tonos (clic para elegir):")).color(self.th.dim));
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for d in -4..=4 {
                let p = pitch + d;
                let mut text = RichText::new(song::midi_name(p + 60));
                if d == 0 {
                    text = text.strong();
                }
                let is_detected = detected.map(|m| m.round() as i32 - 60 == p).unwrap_or(false);
                let mut b = egui::Button::new(text).min_size(Vec2::new(40.0, 22.0));
                if d == 0 {
                    b = b.fill(self.th.accent.linear_multiply(0.5));
                } else if is_detected {
                    b = b.stroke(egui::Stroke::new(1.5_f32, RAP));
                }
                let tip = if is_detected { t("Este es el tono detectado en el audio") } else { t("Poner la nota en este tono y escucharla") };
                if ui.add(b).on_hover_text(tip).clicked() {
                    pick = Some(p);
                }
            }
        });
        if let Some(p) = pick {
            if p == pitch {
                let mode = self.last_listen;
                self.audition_selected(mode);
            } else {
                self.set_selected_pitch(p);
            }
        }
        ui.horizontal(|ui| {
            if ui.button(t("−1 semitono")).clicked() {
                self.set_selected_pitch(pitch - 1);
            }
            if ui.button(t("+1 semitono")).clicked() {
                self.set_selected_pitch(pitch + 1);
            }
            if ui.button(t("−1 octava")).clicked() {
                self.set_selected_pitch(pitch - 12);
            }
            if ui.button(t("+1 octava")).clicked() {
                self.set_selected_pitch(pitch + 12);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_in_pieces_sounds_the_same_as_whole() {
        let sr = 8000u32;
        let mono: Vec<f32> = (0..sr as usize * 6).map(|i| ((i as f32) * 0.01).sin() * 0.5).collect();
        let audio = Arc::new(AudioData::from_channels(sr, vec![mono], None));
        let mix = Mix {
            sr,
            ch: 1,
            stereo_split: false,
            tracks: vec![(audio, 0.8)],
            notes: vec![Note::new(3, 30, 2, "la"), Note::new(40, 7, -3, "lo")],
            bpm: 120.0,
            gap_ms: 250.0,
            vol_notes: 0.7,
            tone_octave: 0,
            timbre: Timbre::Organ,
            vol_click: 0.6,
        };
        let total = sr as usize * 5;
        let whole = mix.render_frames(0, total);
        let mut pieces = mix.render_frames(0, 1234);
        let mut next = 1234;
        while next < total {
            pieces.extend(mix.render_frames(next, sr as usize));
            next += sr as usize;
        }
        pieces.truncate(total);
        assert_eq!(whole.len(), pieces.len());
        let worst = whole.iter().zip(&pieces).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "pieces differ by {worst}");
    }

    #[test]
    fn metronome_keeps_a_normal_tempo_with_doubled_bpm() {
        assert_eq!(metronome_step(120.0), (4.0, 120.0));
        assert_eq!(metronome_step(300.0), (8.0, 150.0));
        let (step, bpm) = metronome_step(656.4);
        assert_eq!(step, 16.0);
        assert!((bpm - 164.1).abs() < 1e-9);
        assert_eq!(metronome_step(40.0), (2.0, 80.0));
    }

    #[test]
    fn every_tone_sound_plays_the_right_note() {
        let sr = 22050u32;
        for tb in Timbre::ALL {
            for midi in [52.0f64, 60.0, 69.0] {
                let f = audio::midi_to_hz(midi);
                let mut ph = 0.0;
                let x: Vec<f32> = (0..sr as usize)
                    .map(|k| {
                        ph += 2.0 * std::f64::consts::PI * f / sr as f64;
                        tb.sample(ph, k as f64 / sr as f64, f) as f32 * 0.5
                    })
                    .collect();
                let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.05 && peak < 1.0, "{:?} {midi}: peak {peak}", tb.key());
                let p = Progress::new();
                let mut s = AnalysisSettings::default();
                s.vocal_focus = false;
                let tr = analysis::voice_track(&[x], sr, &s, &p);
                let mut v: Vec<f32> = tr.midi.iter().cloned().filter(|m| !m.is_nan()).collect();
                assert!(v.len() > 20, "{:?} {midi}: no pitch heard", tb.key());
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let m = v[v.len() / 2];
                assert!((m - midi as f32).abs() < 0.5, "{:?} {midi}: heard {m}", tb.key());
            }
        }
    }
}
