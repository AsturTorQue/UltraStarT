//! «🔁 Reemplazar el audio…»: put another recording of the same song in the project (better
//! quality, another source…) and keep the notes. The new audio is compared with the old one to find
//! how many seconds earlier or later the song starts, so the notes can move with it instead of
//! redoing everything.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::path::Path;

/// What was found when comparing the new audio with the old one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SyncFound {
    /// seconds to add to every time of the old audio to land on the new one
    pub offset: f64,
    /// how sure (0..1)
    pub confidence: f32,
    /// the start and the end of the song need different offsets: another speed or arrangement
    pub drift: bool,
}

pub(crate) struct ReplaceState {
    pub found: Option<SyncFound>,
    pub file: String,
    /// «Encajar las notas con la voz» done
    pub aligned: Option<AlignFound>,
}

/// 10 ms frames: how much the sound rises (onsets), normalised. Comparing these works even when
/// the two files have different volume, quality or sample rate.
fn onset_envelope(a: &AudioData) -> Vec<f32> {
    // exact 10 ms frames (22050 / 100 isn't a whole number: rounding the frame size would make
    // the two files run at slightly different speeds)
    let at = |i: usize| ((i as f64 * a.sr as f64 / 100.0).round() as usize).min(a.mono.len());
    let n = (a.mono.len() as f64 / (a.sr as f64 / 100.0)) as usize;
    let e: Vec<f32> = (0..n)
        .map(|i| {
            let s = &a.mono[at(i)..at(i + 1).max(at(i) + 1).min(a.mono.len())];
            (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt().max(1e-4).ln()
        })
        .collect();
    // how loud each moment is compared with the half second around it: the rhythm of the song,
    // whatever the overall volume or quality of the file
    let w = 25usize;
    let mut acc = vec![0.0f64; e.len() + 1];
    for (i, v) in e.iter().enumerate() {
        acc[i + 1] = acc[i] + *v as f64;
    }
    let e: Vec<f32> = (0..e.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w + 1).min(e.len()));
            let local = (acc[b] - acc[a]) / (b - a) as f64;
            let near = if i + 2 < e.len() && i >= 1 { (e[i - 1] + e[i] + e[i + 1]) / 3.0 } else { e[i] };
            near - local as f32
        })
        .collect();
    let mean = e.iter().sum::<f32>() / e.len().max(1) as f32;
    let sd = (e.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / e.len().max(1) as f32).sqrt().max(1e-6);
    e.iter().map(|v| (v - mean) / sd).collect()
}

/// Best lag (in frames, `new` = `old` shifted by lag) within ±`max_lag`, with its correlation
/// (−1..1) and the best one at least half a second away.
fn best_lag(old: &[f32], new: &[f32], max_lag: usize) -> Option<(i64, f32, f32)> {
    use rustfft::num_complex::Complex;
    if old.len() < 100 || new.len() < 100 {
        return None;
    }
    let n = (old.len() + new.len()).next_power_of_two();
    let mut planner = rustfft::FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(n);
    let inv = planner.plan_fft_inverse(n);
    let mut a: Vec<Complex<f32>> = old.iter().map(|&v| Complex::new(v, 0.0)).chain(std::iter::repeat(Complex::new(0.0, 0.0))).take(n).collect();
    let mut b: Vec<Complex<f32>> = new.iter().map(|&v| Complex::new(v, 0.0)).chain(std::iter::repeat(Complex::new(0.0, 0.0))).take(n).collect();
    fwd.process(&mut a);
    fwd.process(&mut b);
    // correlation: c[lag] = Σ old[t] · new[t + lag]
    let mut c: Vec<Complex<f32>> = a.iter().zip(&b).map(|(x, y)| x.conj() * y).collect();
    inv.process(&mut c);
    let at = |lag: i64| -> f32 {
        let i = if lag >= 0 { lag as usize } else { n - (-lag) as usize };
        c[i].re / n as f32
    };
    let norm = (old.iter().map(|v| v * v).sum::<f32>() * new.iter().map(|v| v * v).sum::<f32>()).sqrt().max(1e-6);
    let max_lag = max_lag.min(n / 2 - 1) as i64;
    let mut best = (0i64, f32::MIN);
    for lag in -max_lag..=max_lag {
        let v = at(lag);
        if v > best.1 {
            best = (lag, v);
        }
    }
    let mut second = f32::MIN;
    for lag in -max_lag..=max_lag {
        if (lag - best.0).abs() > 50 {
            second = second.max(at(lag));
        }
    }
    Some((best.0, best.1 / norm, second / norm))
}

/// How the new audio lines up with the old one. None when they don't look like the same song.
pub(crate) fn find_sync(old: &AudioData, new: &AudioData) -> Option<SyncFound> {
    let (eo, en) = (onset_envelope(old), onset_envelope(new));
    let (lag, corr, second) = best_lag(&eo, &en, 120 * 100)?;
    let clear = corr > 0.12 && corr > second * 1.25;
    if !clear {
        return None;
    }
    let offset = lag as f64 / 100.0;
    // check the first and the last third separately: another speed or arrangement drifts
    let third = eo.len() / 3;
    let part = |r: std::ops::Range<usize>| -> Option<f64> {
        // the piece starts r.start frames into the old audio
        let (l, c, s) = best_lag(&eo[r.clone()], &en, r.start + 120 * 100)?;
        (c > 0.08 && c > s * 1.1).then_some((l - r.start as i64) as f64 / 100.0)
    };
    let drift = match (part(0..third), part(eo.len() - third..eo.len())) {
        (Some(a), Some(b)) => (a - b).abs() > 0.25 || (a - offset).abs() > 0.25,
        _ => false,
    };
    // how clearly the best match stands out from any other
    let confidence = ((corr / second.max(1e-6) - 1.25) / 1.0).clamp(0.0, 1.0);
    Some(SyncFound { offset, confidence, drift })
}

/// A name in `dir` that no file uses yet (whatever its extension): «name», «name (2)»…
fn free_stem(dir: &Path, stem: &str) -> String {
    let used: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect())
        .unwrap_or_default();
    let mut name = stem.to_string();
    let mut k = 2;
    while used.contains(&name) {
        name = format!("{stem} ({k})");
        k += 1;
    }
    name
}

impl App {
    pub(super) fn replace_audio_dialog(&mut self) {
        if self.busy() {
            return;
        }
        let Some(old) = self.audio.clone() else {
            self.open_audio_dialog();
            return;
        };
        let Some(src) = rfd::FileDialog::new()
            .set_title(t("Reemplazar el audio"))
            .add_filter(t("Audio y vídeo"), &["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "aiff", "aif"])
            .add_filter(t("Todos los archivos"), &["*"])
            .pick_file()
        else {
            return;
        };
        let dir = self.project_dir.clone();
        let stem = self
            .txt_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        let log = self.tool_log.clone();
        let acodec = self.media.acodec;
        let abitrate = self.media.abitrate;
        self.spawn_job(t("Cambiando el audio"), move |p| {
            let r = (|| -> Result<(AudioData, Option<SyncFound>), String> {
                p.set(0.05);
                let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let is_video = ["mp4", "webm", "mkv", "mov", "avi"].contains(&ext.as_str());
                // keep the new audio inside the project folder (the old one stays there too)
                let path = match &dir {
                    Some(d) if is_video && tools::has_ffmpeg() => {
                        let base = d.join(free_stem(d, &stem));
                        tools::extract_audio(&src, acodec, abitrate, &base, &log, Some((p, 0.05, 0.4)))?
                    }
                    Some(d) if !src.starts_with(d) => {
                        let to = d.join(format!("{}.{ext}", free_stem(d, &stem)));
                        std::fs::copy(&src, &to).map_err(|e| e.to_string())?;
                        to
                    }
                    _ => src.clone(),
                };
                p.set(0.45);
                let new = audio::load_audio(&path)?;
                p.set(0.8);
                let found = find_sync(&old, &new);
                Ok((new, found))
            })();
            JobMsg::Replaced(r)
        });
    }

    pub(super) fn replace_done(&mut self, r: Result<(AudioData, Option<SyncFound>), String>) {
        match r {
            Ok((a, found)) => {
                let name = a.file_name();
                self.song.audio_file = name.clone();
                self.audio = Some(Arc::new(a));
                // the isolated voice and the rest belonged to the old audio
                self.vocal = None;
                self.voice_full = None;
                self.backing = None;
                self.instrumental = None;
                self.analysis = None;
                self.voice_pitch = None;
                self.player.stop();
                self.dirty = true;
                self.status = tf("Audio cambiado por «{}»", std::slice::from_ref(&name));
                self.replace = Some(ReplaceState { found, file: name, aligned: None });
            }
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
                self.show_log = true;
            }
        }
    }

    /// Move the notes (through the GAP) and the transcribed words by `offset` seconds.
    fn shift_song_time(&mut self, offset: f64) {
        self.push_undo();
        self.song.gap = (self.song.gap + offset * 1000.0).round();
        for w in self.whisper_words.iter_mut() {
            w.start += offset;
            w.end += offset;
        }
        if let Some(p) = &self.txt_path {
            fixes::save_words(p, &self.whisper_words);
        }
        self.status = tf("Notas movidas {} s para casar con el audio nuevo (GAP {} ms)", &[format!("{offset:+.2}"), format!("{}", self.song.gap)]);
    }

    pub(super) fn replace_window(&mut self, ctx: &egui::Context) {
        let Some(st) = &self.replace else { return };
        let found = st.found.clone();
        let file = st.file.clone();
        let aligned = st.aligned.clone();
        let (mut close, mut align, mut transpose) = (false, false, 0);
        let mut open = true;
        let busy = self.busy();
        let title = if file.is_empty() { t("🎤 Encajar las notas con la voz") } else { t("🔁 Audio reemplazado") };
        Win::new(title).id(egui::Id::new("replace_window")).open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
            if let Some(a) = &aligned {
                let applied = (a.gap - self.song.gap).abs() < 1.0 && (a.bpm - self.song.bpm).abs() < 0.01;
                if applied && a.after > a.before + 0.05 {
                    ui.label(RichText::new(t("✔ Notas encajadas con la voz")).strong().color(pitchcheck::MATCH_GOOD));
                    ui.label(tf("GAP {} ms · BPM {}", &[format!("{}", self.song.gap), format!("{}", self.song.bpm)]));
                } else {
                    ui.colored_label(crate::theme::warn(), t("No he encontrado un sitio donde las notas casen claramente mejor con la voz: no he cambiado nada."));
                }
                ui.label(tf("Casan con la voz: {} % antes, {} % ahora", &[format!("{:.0}", a.before * 100.0), format!("{:.0}", a.after.max(a.before) * 100.0)]));
                if applied && a.after < 0.5 {
                    ui.label(RichText::new(t("Es poco: puede que esta versión tenga partes distintas o cambios de ritmo. Escúchala y revisa con «🎯 Revisión final».")).small().color(crate::theme::warn()));
                }
                if applied && a.transpose != 0 {
                    let what = if a.transpose > 0 {
                        tf("La voz canta {} semitono(s) más aguda que las notas (otra tonalidad).", &[a.transpose.to_string()])
                    } else {
                        tf("La voz canta {} semitono(s) más grave que las notas (otra tonalidad).", &[(-a.transpose).to_string()])
                    };
                    ui.label(what);
                    if ui.button(tf("🎵 Mover todas las notas {} semitonos", &[format!("{:+}", a.transpose)])).clicked() {
                        transpose = a.transpose;
                    }
                }
                ui.label(RichText::new(t("Todo se puede deshacer con Ctrl+Z.")).small().color(self.th.dim));
                ui.horizontal(|ui| {
                    if ui.button(t("🎯 Revisión final")).clicked() {
                        self.open_final_check();
                        close = true;
                    }
                    if ui.button(t("Cerrar")).clicked() {
                        close = true;
                    }
                });
                return;
            }
            if !file.is_empty() {
                ui.label(tf("Ahora el proyecto usa «{}». Las notas, la letra y el BPM se conservan.", &[file]));
                ui.add_space(4.0);
            }
            let align_button = |ui: &mut egui::Ui| {
                ui.add_enabled(!busy, egui::Button::new(RichText::new(t("🎤 Encajar las notas con la voz")).strong()))
                    .on_hover_text(t("Escucha la voz del audio y busca el GAP y el BPM con los que tus notas casan con lo que canta. Sirve aunque sea otra versión (un cover, otra velocidad u otra tonalidad)."))
                    .clicked()
            };
            match &found {
                Some(f) => {
                    let when = if f.offset.abs() < 0.03 {
                        t("La canción empieza en el mismo momento que en el audio anterior: las notas ya casan.").to_string()
                    } else if f.offset > 0.0 {
                        tf("En el audio nuevo la canción empieza {} s más tarde.", &[format!("{:.2}", f.offset)])
                    } else {
                        tf("En el audio nuevo la canción empieza {} s antes.", &[format!("{:.2}", -f.offset)])
                    };
                    ui.label(RichText::new(when).strong());
                    let sure = if f.confidence > 0.6 { t("alta") } else if f.confidence > 0.25 { t("media") } else { t("baja (escucha y comprueba)") };
                    ui.label(RichText::new(tf("Seguridad: {}", &[sure.to_string()])).small().color(self.th.dim));
                    if f.drift {
                        ui.colored_label(crate::theme::warn(), t("Ojo: el principio y el final no se desplazan igual. Parece otra versión (otra velocidad o con partes distintas): prueba «🎤 Encajar las notas con la voz»."));
                        if align_button(ui) {
                            align = true;
                        }
                    }
                    ui.add_space(6.0);
                    if f.offset.abs() >= 0.03
                        && ui.button(RichText::new(tf("✔ Mover las notas {} s para que casen", &[format!("{:+.2}", f.offset)])).strong()).clicked() {
                            let o = f.offset;
                            self.shift_song_time(o);
                            close = true;
                        }
                }
                None => {
                    ui.colored_label(crate::theme::warn(), t("No he podido encontrar en qué momento casa con el audio anterior (quizá es otra versión, o un audio muy distinto)."));
                    ui.label(t("Si es otra versión de la misma canción (un cover o el original), prueba a encajar tus notas con la voz del audio nuevo:"));
                    if align_button(ui) {
                        align = true;
                    }
                    if self.vocal.is_none() && self.pitch_ai_engine().is_none() {
                        ui.label(RichText::new(t("Con mucha música (guitarras, batería…) va mucho mejor si antes aíslas la voz o usas la detección de tono con IA (paso 2, «Cómo se detectan las notas»).")).small().color(self.th.dim));
                    }
                    ui.add_space(6.0);
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Dejar las notas donde están")).clicked() {
                    close = true;
                }
                if ui
                    .button(t("🔍 Volver a analizar"))
                    .on_hover_text(t("Saca las notas de nuevo del audio nuevo. Si «Mantener el BPM y el GAP» está marcado en el paso 2, se respeta la rejilla de la canción."))
                    .clicked()
                {
                    self.start_analysis();
                    close = true;
                }
            });
            ui.label(RichText::new(t("La voz aislada era del audio anterior: si la usas, vuelve a «Aislar voz».")).small().color(self.th.dim));
        });
        if align {
            self.align_notes_to_voice();
        }
        if transpose != 0 {
            self.push_undo();
            for n in self.song.notes.iter_mut() {
                n.pitch += transpose;
            }
            self.dirty = true;
            if let Some(st) = &mut self.replace {
                if let Some(a) = &mut st.aligned {
                    a.transpose = 0;
                }
            }
            self.status = tf("Todas las notas movidas {} semitonos", &[format!("{transpose:+}")]);
        }
        if close || !open {
            self.replace = None;
        }
    }
}

// ------------------------------------------------------------------ fit the notes to the voice

/// Where the notes fit the voice of an audio: another GAP and BPM (another start and speed)
/// and, if the voice sings in another key, how many semitones.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AlignFound {
    pub gap: f64,
    pub bpm: f64,
    /// part of the notes that sit on the voice (any octave, ±1 semitone), before and after
    pub before: f32,
    pub after: f32,
    /// semitones the voice sings above the notes (−6…+5)
    pub transpose: i32,
}

/// A few points of every sung note: (beat, MIDI of the note).
fn note_points(song: &Song) -> Vec<(f64, f32)> {
    let mut v = vec![];
    for n in &song.notes {
        if !matches!(n.kind, NoteKind::Normal | NoteKind::Golden) || n.len <= 0 {
            continue;
        }
        for f in [0.2, 0.4, 0.6, 0.8] {
            v.push((n.start as f64 + n.len as f64 * f, (n.pitch + 60) as f32));
        }
    }
    v
}

/// How well the points fit the voice with the song starting at `gap` s and `spb` s per beat:
/// (part that fits, semitones the voice is above the notes). The key is free: it's worked out.
fn fit_score(points: &[(f64, f32)], midi: &[f32], gap: f64, spb: f64) -> (f32, i32) {
    let mut hist = [0u32; 12];
    for &(b, m) in points {
        let f = ((gap + b * spb - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round();
        if f < 0.0 || f as usize >= midi.len() {
            continue;
        }
        let v = midi[f as usize];
        if v.is_nan() {
            continue;
        }
        hist[((v - m).round() as i32).rem_euclid(12) as usize] += 1;
    }
    let near = |d: usize| hist[(d + 11) % 12] + hist[d] + hist[(d + 1) % 12];
    // best key: the exact semitone counts double, the neighbours once
    let d = (0..12).max_by_key(|&d| 2 * hist[d] + near(d)).unwrap_or(0);
    let fit = near(d) as f32 / points.len().max(1) as f32;
    (fit, if d >= 6 { d as i32 - 12 } else { d as i32 })
}

/// Look for the start (±40 s) and speed (±12 %) where the notes of the song fit the voice best.
pub(crate) fn align_to_voice(song: &Song, track: &analysis::PitchTrack, p: Option<&Progress>) -> Option<AlignFound> {
    let points = note_points(song);
    if points.len() < 40 || track.midi.is_empty() {
        return None;
    }
    let midi = &track.midi;
    let (gap0, spb0) = (song.gap / 1000.0, song.beat_secs());
    let before = fit_score(&points, midi, gap0, spb0).0;
    // the points are many: a quarter of them (one per note) is enough for the first, rough search
    let rough: Vec<(f64, f32)> = points.iter().step_by(4).cloned().collect();
    let mut best = (f32::MIN, gap0, spb0);
    let scales: Vec<f64> = (0..=60).map(|k| 0.88 + k as f64 * 0.004).collect();
    for (si, &s) in scales.iter().enumerate() {
        if let Some(p) = p {
            p.set(0.1 + 0.7 * si as f32 / scales.len() as f32);
        }
        let spb = spb0 * s;
        let mut g = gap0 - 40.0;
        while g <= gap0 + 40.0 {
            let (f, _) = fit_score(&rough, midi, g, spb);
            if f > best.0 {
                best = (f, g, spb);
            }
            g += 0.05;
        }
    }
    // finer around the best one, with all the points
    let (_, g1, spb1) = best;
    let mut fine = (f32::MIN, g1, spb1);
    for ks in -12..=12 {
        let spb = spb1 * (1.0 + ks as f64 * 0.0004);
        for kg in -30..=30 {
            let g = g1 + kg as f64 * 0.005;
            let (f, _) = fit_score(&points, midi, g, spb);
            if f > fine.0 {
                fine = (f, g, spb);
            }
        }
    }
    // and finer still (over a whole song, a speed off by 0.04 % is already a tenth of a second)
    let (_, g2, spb2) = fine;
    for ks in -8..=8 {
        let spb = spb2 * (1.0 + ks as f64 * 0.0001);
        for kg in -10..=10 {
            let g = g2 + kg as f64 * 0.002;
            let (f, _) = fit_score(&points, midi, g, spb);
            if f > fine.0 {
                fine = (f, g, spb);
            }
        }
    }
    let bpm = ((15.0 / fine.2) * 100.0).round() / 100.0;
    let gap = (fine.1 * 1000.0).round();
    let (after, transpose) = fit_score(&points, midi, gap / 1000.0, 15.0 / bpm);
    Some(AlignFound { gap, bpm, before, after, transpose })
}

impl App {
    /// «🎤 Encajar las notas con la voz»: listen to the voice of the current audio and move the
    /// GAP and the BPM so the notes sit on what it sings.
    pub(super) fn align_notes_to_voice(&mut self) {
        if self.song.notes.len() < 10 {
            self.status = t("No hay notas").into();
            return;
        }
        let Some(track) = self.pitch_track().cloned() else {
            self.listen_voice(pitchcheck::PitchThen::Align, true);
            return;
        };
        let song = self.song.clone();
        self.spawn_job(t("Buscando dónde casan las notas con la voz"), move |p| JobMsg::Aligned(align_to_voice(&song, &track, Some(p))));
    }

    pub(super) fn align_done(&mut self, r: Option<AlignFound>) {
        let Some(a) = r else {
            self.status = t("No hay suficientes notas o voz para encajarlas").into();
            return;
        };
        let changed = (a.gap - self.song.gap).abs() >= 1.0 || (a.bpm - self.song.bpm).abs() >= 0.01;
        if a.after >= 0.3 && a.after > a.before + 0.05 && changed {
            self.push_undo();
            let (g0, k0) = (self.song.gap / 1000.0, self.song.beat_secs());
            self.song.gap = a.gap;
            self.song.bpm = a.bpm;
            self.bpm_edit = a.bpm;
            let (g1, k1) = (self.song.gap / 1000.0, self.song.beat_secs());
            let map = |t: f64| g1 + (t - g0) / k0 * k1;
            for w in self.whisper_words.iter_mut() {
                w.start = map(w.start);
                w.end = map(w.end);
            }
            self.dirty = true;
        }
        self.status = tf("Casan con la voz: {} % antes, {} % ahora", &[format!("{:.0}", a.before * 100.0), format!("{:.0}", a.after.max(a.before) * 100.0)]);
        let st = self.replace.get_or_insert_with(|| ReplaceState { found: None, file: String::new(), aligned: None });
        st.aligned = Some(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a «song»: clicks at irregular times, so there is only one way to line it up
    fn song(sr: u32, secs: f64, start: f64, gain: f32) -> AudioData {
        let n = (secs * sr as f64) as usize;
        let mut v = vec![0.0f32; n];
        let mut t = start;
        let mut k = 0u32;
        while t < secs - 0.3 {
            let i0 = (t * sr as f64) as usize;
            for j in 0..(0.12 * sr as f64) as usize {
                if i0 + j < n {
                    v[i0 + j] += (j as f32 * 0.05).sin() * gain * (-(j as f32) / (0.04 * sr as f32)).exp();
                }
            }
            k = k.wrapping_mul(1103515245).wrapping_add(12345);
            t += 0.25 + (k >> 16) as f64 % 7.0 * 0.07;
        }
        AudioData::from_channels(sr, vec![v], None)
    }

    #[test]
    fn finds_how_much_later_the_new_audio_starts() {
        let old = song(22050, 40.0, 2.0, 0.5);
        // another file: other sample rate, quieter, with 3.4 s more of intro
        let new = song(44100, 44.0, 5.4, 0.2);
        let f = find_sync(&old, &new).expect("same song");
        assert!((f.offset - 3.4).abs() < 0.03, "{f:?}");
        assert!(!f.drift, "{f:?}");
        // a different song doesn't line up
        let mut other = song(22050, 40.0, 2.0, 0.5);
        let n = other.mono.len();
        other.mono.reverse();
        other.mono.truncate(n);
        let o = find_sync(&old, &AudioData::from_channels(22050, vec![other.mono.clone()], None));
        assert!(o.map(|f| (f.offset - 3.4).abs() > 0.5).unwrap_or(true));
    }

    #[test]
    fn notes_of_a_cover_fit_the_voice_of_the_original() {
        // a melody of 120 notes, made up with an irregular pattern
        let mut song = Song::default();
        song.bpm = 300.0; // 0.05 s a beat
        song.gap = 5000.0;
        let mut b = 0;
        for k in 0..120i32 {
            let len = 3 + (k * 7 % 5);
            song.notes.push(Note::new(b, len, [0, 2, 4, 5, 7, 9, 4, 2, 11, 7][(k % 10) as usize] + (k * 5 % 3), "la "));
            b += len + 1 + (k * 3 % 4);
        }
        // the original: starts 7.3 s later, 4 % slower and 2 semitones higher
        let (gap, spb) = (12.3, 0.05 * 1.04);
        let secs = gap + b as f64 * spb + 5.0;
        let n = (secs / analysis::HOP_S) as usize;
        let mut midi = vec![f32::NAN; n];
        for nt in &song.notes {
            let a = analysis::frame_at(gap + nt.start as f64 * spb, n);
            let e = analysis::frame_at(gap + nt.end() as f64 * spb, n);
            for m in midi.iter_mut().take(e).skip(a) {
                *m = (nt.pitch + 60 + 2) as f32 + 12.0;
            }
        }
        let track = analysis::PitchTrack { conf: vec![1.0; n], db: vec![-10.0; n], midi };
        let a = align_to_voice(&song, &track, None).unwrap();
        assert!(a.before < 0.5, "{a:?}");
        assert!(a.after > 0.9, "{a:?}");
        assert!((a.gap - 12300.0).abs() < 30.0, "{a:?}");
        assert!((15.0 / a.bpm - spb).abs() < 0.0002, "{a:?}");
        assert_eq!(a.transpose, 2);
    }
}
