//! Tools to fix what the automatic mode got wrong:
//! fit a note to the voice, brush eraser, joining vibrato notes, phrase-by-phrase review
//! (redo one phrase with another sensitivity), Whisper words over the waveform and
//! moving a whole phrase up or down an octave.

use super::*;
use egui::{Align2, FontId, Rect, RichText, Stroke};
use std::path::Path;

/// Where the words Whisper heard are kept, next to the song: «Song.palabras.json».
pub(crate) fn words_path(txt: &Path) -> PathBuf {
    let stem = txt.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    txt.with_file_name(format!("{stem}.palabras.json"))
}

/// Keep the words with the song, so they're still over the waveform next time it's opened.
pub(crate) fn save_words(txt: &Path, words: &[Word]) {
    if words.is_empty() {
        return;
    }
    let v: Vec<serde_json::Value> = words.iter().map(|w| serde_json::json!({ "palabra": w.text, "inicio": w.start, "fin": w.end, "fin_de_linea": w.line_end })).collect();
    let _ = crate::files::write_whole(&words_path(txt), serde_json::to_string(&v).unwrap_or_default());
}

/// The helper files kept next to a .txt: its copy, the words heard and the notes checked.
pub(crate) fn sidecars(txt: &Path) -> [PathBuf; 3] {
    [txt.with_extension("txt.bak"), words_path(txt), reviewed_path(txt)]
}

/// The .txt `old` is now called `new`: what is kept about it goes with it (its helper files, its
/// verses and the lyrics being written). Nothing already there is replaced.
pub(crate) fn song_renamed(old: &Path, new: &Path) {
    for (a, b) in sidecars(old).iter().zip(&sidecars(new)) {
        if a.exists() && !b.exists() {
            let _ = std::fs::rename(a, b);
        }
    }
    move_keys(&[(old.to_path_buf(), new.to_path_buf())], false);
}

/// The folder `old` is now `new`: the same for the songs inside it.
pub(crate) fn folder_renamed(old: &Path, new: &Path) {
    move_keys(&[(old.to_path_buf(), new.to_path_buf())], true);
}

fn move_keys(list: &[(PathBuf, PathBuf)], folders: bool) {
    for file in [stanzas_file(), lyricsdraft::drafts_file()] {
        let mut map = files::read_json_map(&file);
        if move_keys_in(&mut map, list, folders) {
            let _ = files::write_json_map(&file, map);
        }
    }
}

/// In a map whose keys are «path of a .txt # singer», change the paths. Returns whether any did.
fn move_keys_in(map: &mut files::JsonMap, list: &[(PathBuf, PathBuf)], folders: bool) -> bool {
    let mut changed = false;
    for (old, new) in list {
        let keys: Vec<String> = map.keys().cloned().collect();
        for k in keys {
            let Some((path, player)) = k.rsplit_once('#') else { continue };
            let to = if folders {
                Path::new(path).strip_prefix(old).ok().map(|rest| new.join(rest))
            } else {
                (Path::new(path) == old).then(|| new.clone())
            };
            let Some(to) = to else { continue };
            let to = format!("{}#{player}", to.to_string_lossy());
            if to != k && !map.contains_key(&to) {
                if let Some(v) = map.remove(&k) {
                    map.insert(to, v);
                    changed = true;
                }
            }
        }
    }
    changed
}

/// Notes the person checked and said are fine: (singer, start, pitch, length).
pub(crate) type ReviewKey = (u8, i32, i32, i32);

pub(crate) fn review_key(n: &Note) -> ReviewKey {
    (n.player, n.start, n.pitch, n.len)
}

pub(crate) fn reviewed_path(txt: &Path) -> PathBuf {
    let stem = txt.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    txt.with_file_name(format!("{stem}.revisadas.json"))
}

pub(crate) fn save_reviewed(txt: &Path, set: &std::collections::HashSet<ReviewKey>) {
    if set.is_empty() {
        return;
    }
    let mut v: Vec<&ReviewKey> = set.iter().collect();
    v.sort();
    let _ = crate::files::write_whole(&reviewed_path(txt), serde_json::to_string(&v).unwrap_or_default());
}

pub(crate) fn load_reviewed(txt: &Path) -> std::collections::HashSet<ReviewKey> {
    std::fs::read_to_string(reviewed_path(txt))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<ReviewKey>>(&s).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

pub(crate) fn load_words(txt: &Path) -> Vec<Word> {
    let Ok(s) = std::fs::read_to_string(words_path(txt)) else { return vec![] };
    let Ok(serde_json::Value::Array(a)) = serde_json::from_str::<serde_json::Value>(&s) else { return vec![] };
    a.iter()
        .filter_map(|w| {
            Some(Word {
                text: w["palabra"].as_str()?.to_string(),
                start: w["inicio"].as_f64()?,
                end: w["fin"].as_f64()?,
                line_end: w["fin_de_linea"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

pub(crate) struct PhraseReview {
    pub on: bool,
    pub index: usize,
    pub strictness: f32,
}

impl Default for PhraseReview {
    fn default() -> Self {
        PhraseReview { on: false, index: 0, strictness: 0.4 }
    }
}

/// Pitch distance ignoring the octave (0..=6 semitones).
fn class_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(12.0);
    d.min(12.0 - d)
}

impl App {
    fn track(&self) -> Option<analysis::PitchTrack> {
        // from the analysis, or the voice heard for «¿Casa con la voz?» (an opened .txt has no analysis)
        self.pitch_track().cloned()
    }

    /// The voice's pitch; if it hasn't been heard yet, start listening and come back with `then`.
    fn need_analysis(&mut self, then: pitchcheck::PitchThen) -> Option<analysis::PitchTrack> {
        let track = self.track();
        if track.is_none() {
            if self.audio.is_some() && !self.busy() {
                self.listen_voice(then, true);
                self.status = t("Primero escucho la voz de la canción (unos segundos); luego sigue solo").into();
            } else if self.audio.is_none() {
                self.status = t("Primero abre el audio de la canción para saber qué canta la voz").into();
            } else {
                self.status = t("Espera a que termine la tarea en curso").into();
            }
        }
        track
    }

    // ------------------------------------------------------------------ fit to the voice

    /// Move/stretch the selected notes so they cover exactly where the voice sings that note.
    pub(super) fn fit_selected_to_voice(&mut self) {
        let sel = self.sel_vec();
        if sel.is_empty() {
            self.status = t("Selecciona una o varias notas").into();
            return;
        }
        let Some(track) = self.need_analysis(pitchcheck::PitchThen::Fit) else { return };
        self.push_undo();
        let (mut fitted, mut same, mut lost) = (0, 0, 0);
        let mut one = String::new();
        let single = sel.len() == 1;
        for i in sel {
            let before = self.song.notes[i].clone();
            match self.fit_one(&track, i) {
                None => lost += 1,
                Some(false) => same += 1,
                Some(true) => {
                    fitted += 1;
                    if single {
                        let n = &self.song.notes[i];
                        let ms = |a: i32, b: i32| ((self.song.beat_to_sec(b as f64) - self.song.beat_to_sec(a as f64)) * 1000.0).round() as i64;
                        let say = |d: i64| if d == 0 { t("igual").to_string() } else if d < 0 { tf("{} ms antes", &[(-d).to_string()]) } else { tf("{} ms después", &[d.to_string()]) };
                        one = tf("«{}»: empieza {} y acaba {}", &[
                            n.text.trim().to_string(),
                            say(ms(before.start, n.start)),
                            say(ms(before.end(), n.end())),
                        ]);
                    }
                }
            }
        }
        // several notes fitted one after another: none ends up on top of the next one
        let touched: std::collections::HashSet<usize> = self.sel_vec().into_iter().collect();
        let notes = &mut self.song.notes;
        let mut order: Vec<usize> = (0..notes.len()).collect();
        order.sort_by_key(|&k| (notes[k].player, notes[k].start));
        for w in order.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (touched.contains(&a) || touched.contains(&b)) && notes[a].player == notes[b].player && notes[a].end() > notes[b].start && notes[b].start > notes[a].start {
                notes[a].len = notes[b].start - notes[a].start;
            }
        }
        self.song.sort_notes();
        self.status = if !one.is_empty() {
            one
        } else if single && same == 1 {
            t("La nota ya empieza y acaba donde canta la voz: no hay nada que mover").into()
        } else if single {
            t("No encuentro la voz cantando ese tono cerca de la nota (prueba a corregir antes el tono, o ajústala a mano)").into()
        } else {
            tf("Ajustadas a la voz: {} · ya estaban bien: {} · sin voz clara en su tono: {}", &[fitted.to_string(), same.to_string(), lost.to_string()])
        };
    }

    /// Some(true): moved; Some(false): it was already right; None: the voice isn't singing its
    /// pitch near it.
    fn fit_one(&mut self, track: &analysis::PitchTrack, i: usize) -> Option<bool> {
        let n = self.song.notes[i].clone();
        let order: Vec<usize> = (0..self.song.notes.len()).filter(|&k| self.song.notes[k].player == n.player).collect();
        let prev_end = order.iter().filter(|&&k| k != i && self.song.notes[k].start < n.start).map(|&k| self.song.notes[k].end()).max();
        let next_start = order.iter().filter(|&&k| k != i && self.song.notes[k].start > n.start).map(|&k| self.song.notes[k].start).min();
        // search area: between the neighbours, at most 8 beats around the note
        let lo = prev_end.unwrap_or(n.start - 8).max(n.start - 8);
        let hi = next_start.unwrap_or(n.end() + 8).min(n.end() + 8);
        if hi <= lo {
            return None;
        }
        let frame = |b: f64| analysis::frame_at(self.song.beat_to_sec(b), track.midi.len());
        let (fa, fb) = (frame(lo as f64), frame(hi as f64));
        let target = (n.pitch + 60) as f32;
        let ok: Vec<bool> = (fa..fb).map(|f| !track.midi[f].is_nan() && class_dist(track.midi[f], target) <= 1.5).collect();
        // runs of matching frames (short gaps allowed)
        let mut runs: Vec<(usize, usize)> = vec![];
        let mut k = 0;
        while k < ok.len() {
            if !ok[k] {
                k += 1;
                continue;
            }
            let s = k;
            let mut e = k;
            let mut miss = 0;
            while e < ok.len() && miss <= 3 {
                if ok[e] {
                    miss = 0;
                } else {
                    miss += 1;
                }
                e += 1;
            }
            let e = e - miss;
            if e - s >= 4 {
                runs.push((fa + s, fa + e));
            }
            k = e.max(s + 1);
        }
        let (na, nb) = (frame(n.start as f64), frame(n.end() as f64));
        let overlap = |r: &(usize, usize)| (r.1.min(nb) as i64 - r.0.max(na) as i64).max(0);
        let best = runs.iter().max_by_key(|r| (overlap(r), -((r.0 as i64 - na as i64).abs())));
        let &(ra, rb) = best?;
        // a syllable starts with its consonant, before the voice has a clear pitch: where the
        // voice gets louder just before (up to 150 ms) is its real start
        let ra = onset_before(&track.db, ra, frame(lo as f64));
        let to_beat = |f: usize| self.song.sec_to_beat(analysis::frame_time(f));
        let mut s = to_beat(ra).round() as i32;
        let mut e = to_beat(rb).round() as i32;
        s = s.max(lo);
        e = e.min(hi);
        if e <= s {
            e = s + 1;
        }
        if e > hi {
            return None;
        }
        let note = &mut self.song.notes[i];
        let changed = note.start != s || note.len != e - s;
        note.start = s;
        note.len = e - s;
        Some(changed)
    }

    // ------------------------------------------------------------------ brush eraser

    /// Called by the editor while the brush is on: delete the notes under the pointer.
    pub(super) fn brush_erase(&mut self, p: egui::Pos2, note_rects: &[(usize, Rect)]) {
        let mut hit: Vec<usize> = note_rects.iter().filter(|(_, r)| r.expand(6.0).contains(p)).map(|(i, _)| *i).collect();
        if hit.is_empty() {
            return;
        }
        hit.sort_unstable();
        hit.dedup();
        // no push_undo here: the whole stroke becomes one undo step when the mouse is released
        for &i in hit.iter().rev() {
            if i < self.song.notes.len() {
                let gone = self.song.notes.remove(i);
                // keep the end of the phrase on the note before
                if gone.line_break_after && i > 0 && self.song.notes[i - 1].player == gone.player {
                    self.song.notes[i - 1].line_break_after = true;
                }
            }
        }
        self.selected.clear();
        self.dirty = true;
    }

    pub(super) fn brush_cursor(&self, painter: &egui::Painter, p: egui::Pos2) {
        painter.circle_stroke(p, 9.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 110, 90)));
        painter.text(p + egui::vec2(12.0, -12.0), Align2::LEFT_BOTTOM, "✖", FontId::proportional(12.0), Color32::from_rgb(255, 110, 90));
    }

    // ------------------------------------------------------------------ vibrato

    /// Join runs of short notes on the same pitch (what a vibrato often turns into).
    /// Only notes without their own syllable ("~" or empty) are joined to the one before.
    pub(super) fn join_vibrato(&mut self) {
        let only_sel = self.selected.len() > 1;
        let sel = self.selected.clone();
        self.push_undo();
        self.song.sort_notes();
        let mut joined = 0;
        let mut k = 0;
        while k + 1 < self.song.notes.len() {
            let (a, b) = (self.song.notes[k].clone(), self.song.notes[k + 1].clone());
            let in_scope = !only_sel || (sel.contains(&k) && sel.contains(&(k + 1)));
            let same_singer = a.player == b.player;
            let gap = b.start - a.end();
            let no_syllable = b.text.trim().is_empty() || b.text.trim() == "~";
            let close_pitch = a.pitch == b.pitch || ((a.pitch - b.pitch).abs() == 1 && a.len <= 2 && b.len <= 2);
            if in_scope && same_singer && !a.line_break_after && (0..=1).contains(&gap) && no_syllable && close_pitch && (a.len <= 4 || b.len <= 4) {
                let pitch = if b.len > a.len { b.pitch } else { a.pitch };
                let n = &mut self.song.notes[k];
                n.len = b.end() - n.start;
                n.pitch = pitch;
                n.line_break_after = b.line_break_after;
                if b.text.ends_with(' ') && !n.text.ends_with(' ') {
                    n.text.push(' ');
                }
                self.song.notes.remove(k + 1);
                joined += 1;
                continue; // the joined note may join the next one too
            }
            k += 1;
        }
        self.selected.clear();
        self.status = if joined == 0 { t("No había notas de vibrato que juntar").into() } else { tf("Juntadas {} notas de vibrato", &[joined.to_string()]) };
    }

    // ------------------------------------------------------------------ phrase octave

    /// Move the whole phrase(s) of the selected notes up or down one octave.
    pub(super) fn phrase_octave(&mut self, dir: i32) {
        let lines = self.song.lines(self.active_player);
        let sel = self.sel_vec();
        let targets: Vec<usize> = lines.iter().filter(|l| l.iter().any(|i| sel.contains(i))).flatten().cloned().collect();
        if targets.is_empty() {
            self.status = t("Selecciona una nota de la frase").into();
            return;
        }
        self.push_undo();
        for i in targets {
            self.song.notes[i].pitch += 12 * dir;
        }
        self.status = if dir > 0 { t("Frase subida una octava").into() } else { t("Frase bajada una octava").into() };
    }

    // ------------------------------------------------------------------ phrase by phrase

    fn phrase_span(&self, line: &[usize]) -> Option<(f64, f64)> {
        let a = self.song.notes.get(*line.first()?)?.start as f64;
        let b = self.song.notes.get(*line.last()?)?.end() as f64;
        Some((self.song.beat_to_sec(a), self.song.beat_to_sec(b)))
    }

    fn go_to_phrase(&mut self, k: usize) {
        let lines = self.song.lines(self.active_player);
        if lines.is_empty() {
            return;
        }
        let k = k.min(lines.len() - 1);
        self.phrase_review.index = k;
        let line = &lines[k];
        self.selected = line.iter().cloned().collect();
        if let Some(&first) = line.first() {
            let n = &self.song.notes[first];
            self.view.scroll_beat = n.start as f64 - 6.0;
            let pitches: Vec<i32> = line.iter().map(|&i| self.song.notes[i].pitch).collect();
            let mid = (pitches.iter().max().unwrap() + pitches.iter().min().unwrap()) / 2;
            self.view.pitch_top = mid as f32 + 60.0 + 10.0;
        }
        if let Some((a, _)) = self.phrase_span(line) {
            if !self.player.playing {
                self.player.seek_paused((a - 0.4).max(0.0));
            }
        }
    }

    /// Detect the notes of the current phrase again with another sensitivity. The syllables stay.
    fn redo_phrase(&mut self) {
        let Some(track) = self.need_analysis(pitchcheck::PitchThen::Nothing) else { return };
        let lines = self.song.lines(self.active_player);
        let Some(line) = lines.get(self.phrase_review.index).cloned() else { return };
        let Some((t0, t1)) = self.phrase_span(&line) else { return };
        // a little margin so notes that started early/late are found too
        let (a, b) = (t0 - 0.25, t1 + 0.25);
        let mut s = self.settings.clone();
        s.strictness = self.phrase_review.strictness;
        let segs: Vec<analysis::Segment> = analysis::segment_notes(&track, &s).into_iter().filter(|g| g.t1 > a && g.t0 < b).collect();
        let mut fresh = analysis::quantize(&segs, self.song.bpm, self.song.gap, &s);
        // don't step on the phrases before and after
        let prev_end = lines.get(self.phrase_review.index.wrapping_sub(1)).and_then(|l| l.last()).map(|&i| self.song.notes[i].end());
        let next_start = lines.get(self.phrase_review.index + 1).and_then(|l| l.first()).map(|&i| self.song.notes[i].start);
        fresh.retain(|n| prev_end.map(|p| n.start >= p).unwrap_or(true) && next_start.map(|q| n.end() <= q).unwrap_or(true));
        if fresh.is_empty() {
            self.status = t("Con esa sensibilidad no sale ninguna nota en esta frase").into();
            return;
        }
        // keep the syllables in order
        let texts: Vec<String> = line.iter().map(|&i| self.song.notes[i].text.clone()).filter(|t| t.trim() != "~" && !t.trim().is_empty()).collect();
        for (k, n) in fresh.iter_mut().enumerate() {
            n.player = self.active_player;
            n.line_break_after = false;
            n.text = texts.get(k).cloned().unwrap_or_else(|| "~".into());
        }
        if texts.len() > fresh.len() {
            let rest: String = texts[fresh.len()..].concat();
            if let Some(last) = fresh.last_mut() {
                last.text = format!("{}{}", last.text, rest);
            }
        }
        if let Some(last) = fresh.last_mut() {
            last.line_break_after = self.song.notes[*line.last().unwrap()].line_break_after;
        }
        self.push_undo();
        let gone: std::collections::BTreeSet<usize> = line.iter().cloned().collect();
        let mut k = 0;
        self.song.notes.retain(|_| {
            let keep = !gone.contains(&k);
            k += 1;
            keep
        });
        let count = fresh.len();
        self.song.notes.extend(fresh);
        self.song.sort_notes();
        let idx = self.phrase_review.index;
        self.go_to_phrase(idx);
        self.status = tf("Frase rehecha: {} notas (antes {})", &[count.to_string(), line.len().to_string()]);
    }

    /// Block in the right-hand bar: walk through the phrases one by one.
    pub(super) fn phrase_review_panel(&mut self, ui: &mut egui::Ui) {
        let lines = self.song.lines(self.active_player);
        if lines.is_empty() {
            return;
        }
        ui.add_space(6.0);
        let head = format!("{}  {}", if self.phrase_review.on { "⏷" } else { "⏵" }, t("🔍 Revisar frase a frase"));
        if ui.add(egui::Button::new(RichText::new(head).strong()).frame(false)).on_hover_text(t("Recorre las frases una a una: escúchalas, acéptalas o rehazlas con otra sensibilidad")).clicked() {
            self.phrase_review.on = !self.phrase_review.on;
            if self.phrase_review.on {
                let k = self.phrase_review.index;
                self.go_to_phrase(k);
            }
        }
        if !self.phrase_review.on {
            return;
        }
        let k = self.phrase_review.index.min(lines.len() - 1);
        let text: String = lines[k].iter().map(|&i| self.song.notes[i].text.as_str()).collect::<String>().replace('~', "");
        ui.label(RichText::new(tf("Frase {} de {}", &[(k + 1).to_string(), lines.len().to_string()])).color(self.th.dim));
        ui.label(RichText::new(format!("«{}»", text.trim())).strong());
        let mut go: Option<usize> = None;
        let mut redo = false;
        let mut listen = false;
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(k > 0, egui::Button::new(t("« Anterior"))).clicked() {
                go = Some(k - 1);
            }
            if ui.button(t("▶ Escuchar")).on_hover_text(t("Repite esta frase en bucle")).clicked() {
                listen = true;
            }
            if ui.add_enabled(k + 1 < lines.len(), egui::Button::new(RichText::new(t("✔ Aceptar y seguir")).strong())).clicked() {
                go = Some(k + 1);
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("Sensibilidad"));
            ui.add(egui::Slider::new(&mut self.phrase_review.strictness, 0.0..=1.0).show_value(false))
                .on_hover_text(t("A la derecha, más estricta (menos notas); a la izquierda, detecta más"));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("↻ Rehacer esta frase")).on_hover_text(t("Vuelve a sacar las notas de esta frase con la sensibilidad elegida; las sílabas se conservan")).clicked() {
                redo = true;
            }
            if ui.button(t("🎯 Ajustar a la voz")).on_hover_text(t("Ajusta el inicio y el final de cada nota de la frase a lo que canta la voz")).clicked() {
                self.fit_selected_to_voice();
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t("Octava +1")).clicked() {
                self.phrase_octave(1);
            }
            if ui.button(t("Octava −1")).clicked() {
                self.phrase_octave(-1);
            }
        });
        if let Some(n) = go {
            self.safety.loop_range = None;
            self.go_to_phrase(n);
        }
        if redo {
            self.redo_phrase();
        }
        if listen {
            let k = self.phrase_review.index;
            self.go_to_phrase(k);
            self.safety.loop_range = None;
            self.toggle_loop();
        }
    }

    // ------------------------------------------------------------------ Whisper words

    /// Words Whisper heard, written over the waveform where they were sung.
    pub(super) fn draw_whisper_words(&self, painter: &egui::Painter, wave: Rect, x_of_sec: impl Fn(f64) -> f32) {
        if !self.show_words || self.whisper_words.is_empty() {
            return;
        }
        let col = Color32::from_rgb(120, 230, 255);
        let mut last_x = f32::MIN;
        for w in &self.whisper_words {
            let x = x_of_sec(w.start);
            let x1 = x_of_sec(w.end);
            if x1 < wave.min.x || x > wave.max.x {
                continue;
            }
            painter.line_segment([egui::pos2(x, wave.min.y), egui::pos2(x, wave.max.y)], Stroke::new(1.0_f32, col.linear_multiply(0.5)));
            painter.line_segment([egui::pos2(x, wave.max.y - 3.0), egui::pos2(x1, wave.max.y - 3.0)], Stroke::new(2.0_f32, col.linear_multiply(0.7)));
            // skip labels that would sit on top of the previous one
            if x < last_x + 4.0 {
                continue;
            }
            let g = painter.layout_no_wrap(w.text.trim().to_string(), FontId::proportional(11.0), col);
            let r = Rect::from_min_size(egui::pos2(x + 2.0, wave.min.y + 2.0), g.size()).expand(1.0);
            painter.rect_filled(r, 2.0, Color32::from_black_alpha(170));
            last_x = r.max.x;
            painter.galley(egui::pos2(x + 2.0, wave.min.y + 2.0), g, col);
        }
    }

    /// «🎯 Ajustar las palabras a la voz»: move each transcribed phrase to where the voice is
    /// really singing (the voice heard in the audio, and the notes of the song).
    pub(super) fn fit_words_to_voice(&mut self) {
        if self.whisper_words.is_empty() {
            return;
        }
        let dur = self.duration().max(self.whisper_words.last().map(|w| w.end).unwrap_or(0.0)) + 15.0;
        let mut grid = vec![false; (dur / WORD_GRID_S) as usize + 1];
        let mut have = false;
        if let Some(tr) = self.pitch_track() {
            for (k, m) in tr.midi.iter().enumerate() {
                if !m.is_nan() {
                    let t = analysis::FRAME_OFFSET_S + k as f64 * analysis::HOP_S;
                    if let Some(g) = grid.get_mut((t / WORD_GRID_S) as usize) {
                        *g = true;
                        have = true;
                    }
                }
            }
        }
        for n in self.song.notes.iter().filter(|n| n.player == self.active_player && n.kind != NoteKind::Freestyle) {
            let (a, b) = (self.song.beat_to_sec(n.start as f64), self.song.beat_to_sec(n.end() as f64));
            let (i0, i1) = ((a.max(0.0) / WORD_GRID_S) as usize, ((b.max(0.0) / WORD_GRID_S) as usize).min(grid.len()));
            for g in grid.iter_mut().take(i1).skip(i0) {
                *g = true;
                have = true;
            }
        }
        if !have {
            // nothing to compare with yet: listen to the voice first
            self.listen_voice(pitchcheck::PitchThen::Nothing, true);
            self.status = t("Primero escucho la voz; cuando termine, pulsa otra vez «Ajustar las palabras a la voz».").into();
            return;
        }
        let (words, moved) = align_words(&self.whisper_words, &grid);
        self.words_before_fit = Some(std::mem::replace(&mut self.whisper_words, words));
        if let Some(p) = &self.txt_path {
            save_words(p, &self.whisper_words);
        }
        self.status = if moved == 0 { t("Las palabras ya estaban donde se canta: no hacía falta moverlas").into() } else { tf("Palabras ajustadas a la voz: {} frases movidas", &[moved.to_string()]) };
    }

    /// Put back the words as they were before «Ajustar las palabras a la voz».
    pub(super) fn undo_fit_words(&mut self) {
        if let Some(w) = self.words_before_fit.take() {
            self.whisper_words = w;
            if let Some(p) = &self.txt_path {
                save_words(p, &self.whisper_words);
            }
            self.status = t("Palabras como estaban antes del ajuste").into();
        }
    }
}

/// Time step of the «is someone singing here?» grid used to fit the words.
const WORD_GRID_S: f64 = 0.02;

/// Move each phrase of `words` (split at line ends, pauses over 1.2 s and words stretched over
/// more than 1.5 s) as a block, up to 12 s either way and stretched or squeezed a little, to where
/// `voiced` (one value per WORD_GRID_S) says someone is singing; then nudge each word up to 0.6 s
/// inside its phrase. Phrases keep their order. Returns the new words and how many phrases moved.
pub(super) fn align_words(words: &[Word], voiced: &[bool]) -> (Vec<Word>, usize) {
    let mut acc = vec![0u32; voiced.len() + 1];
    for (i, v) in voiced.iter().enumerate() {
        acc[i + 1] = acc[i] + *v as u32;
    }
    let cover = |t0: f64, t1: f64| -> f64 {
        let a = ((t0 / WORD_GRID_S).max(0.0) as usize).min(voiced.len());
        let b = ((t1 / WORD_GRID_S).max(0.0) as usize).min(voiced.len());
        if b <= a {
            return 0.0;
        }
        (acc[b] - acc[a]) as f64 / (b - a) as f64
    };
    // a word counts for its length, but long ones (Whisper often stretches a word over a pause)
    // only for their first second
    let span = |w: &Word| (w.end - w.start).clamp(0.05, 1.0);
    let mut phrases: Vec<std::ops::Range<usize>> = vec![];
    let mut start = 0;
    for i in 0..words.len() {
        let last = i + 1 == words.len();
        if last || words[i].line_end || words[i + 1].start - words[i].end > 1.2 || words[i].end - words[i].start > 1.5 {
            phrases.push(start..i + 1);
            start = i + 1;
        }
    }
    let mut out = words.to_vec();
    let mut moved = 0;
    let mut prev_end = f64::MIN;
    const STRETCH: [f64; 13] = [0.7, 0.8, 0.9, 1.0, 1.15, 1.3, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0];
    for r in &phrases {
        let ph = &words[r.clone()];
        let p0 = ph[0].start;
        // where each word goes with shift `s` and stretch `k`
        let place = |w: &Word, s: f64, k: f64| p0 + s + (w.start - p0) * k;
        let total: f64 = ph.iter().map(span).sum();
        let score = |s: f64, k: f64| {
            let fit = ph.iter().map(|w| span(w) * cover(place(w, s, k), place(w, s, k) + span(w))).sum::<f64>();
            // singing just before the phrase that no word covers means the phrase starts too late
            let a = (p0 + s - 3.0).max(prev_end);
            let missed = if a < p0 + s { cover(a, p0 + s) * (p0 + s - a) } else { 0.0 };
            fit - 0.5 * missed
        };
        let base = score(0.0, 1.0);
        let (mut best_s, mut best_k, mut best) = (0.0, 1.0, base);
        for k in STRETCH {
            let penalty = 0.04 * k.ln().abs() * total;
            let mut s = -12.0;
            while s <= 12.0 {
                // keep the order: never over the phrase before
                if p0 + s >= prev_end + 0.05 && p0 + s >= 0.0 {
                    let v = score(s, k) - 0.002 * s.abs() - penalty;
                    if v > best {
                        best = v;
                        best_s = s;
                        best_k = k;
                    }
                }
                s += 0.05;
            }
        }
        // only move it when it clearly fits better
        if (best_s.abs() >= 0.1 || best_k != 1.0) && best - base > 0.15 * total {
            moved += 1;
        } else {
            best_s = 0.0;
            best_k = 1.0;
        }
        for i in r.clone() {
            let w = &words[i];
            let s0 = place(w, best_s, best_k);
            let len = if best_k == 1.0 { w.end - w.start } else { (w.end - w.start).min(1.5) * best_k.min(1.5) };
            out[i].start = s0;
            out[i].end = s0 + len.max(0.05);
        }
        // a small nudge for each word, staying between its neighbours
        for (k, i) in r.clone().enumerate() {
            let lo = if k == 0 { prev_end.max(0.0) } else { out[i - 1].end };
            let hi = if i + 1 < r.end { out[i + 1].start } else { f64::MAX };
            let w = out[i].clone();
            let ws = |d: f64| span(&w) * cover(w.start + d, w.start + d + span(&w));
            let (mut bs, mut bv) = (0.0, ws(0.0));
            let mut d = -0.6;
            while d <= 0.6 {
                if w.start + d >= lo && w.end + d <= hi {
                    let v = ws(d) - 0.01 * d.abs();
                    if v > bv + 0.02 {
                        bv = v;
                        bs = d;
                    }
                }
                d += 0.02;
            }
            out[i].start += bs;
            out[i].end += bs;
        }
        prev_end = out[r.end - 1].end;
    }
    (out, moved)
}

/// The verses (blank lines between phrases) of each song's lyrics box, kept in the program's own
/// folder, not with the song: «path of the .txt + singer» → after which phrases.
pub(super) fn stanzas_file() -> PathBuf {
    crate::config::data_dir().join("estrofas.json")
}

fn stanzas_key(txt: &Path, player: u8) -> String {
    format!("{}#{player}", txt.to_string_lossy())
}

pub(crate) fn save_stanzas(txt: &Path, player: u8, breaks: &[usize]) {
    let mut all = files::read_json_map(&stanzas_file());
    let key = stanzas_key(txt, player);
    if breaks.is_empty() {
        if all.remove(&key).is_none() {
            return;
        }
    } else {
        all.insert(key, serde_json::json!(breaks));
    }
    let _ = files::write_json_map(&stanzas_file(), all);
}

pub(crate) fn load_stanzas(txt: &Path, player: u8) -> Vec<usize> {
    files::read_json_map(&stanzas_file())
        .get(&stanzas_key(txt, player))
        .and_then(|v| v.as_array().cloned())
        .map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect())
        .unwrap_or_default()
}

/// The frame where a sung sound really starts: looking back from `pitched` (where the pitch is
/// clear) to `floor`, at most 15 frames (150 ms), the strongest rise in loudness, if there is a
/// clear one (6 dB or more over 30 ms); else `pitched` itself.
pub(super) fn onset_before(db: &[f32], pitched: usize, floor: usize) -> usize {
    if db.is_empty() || pitched >= db.len() {
        return pitched;
    }
    let from = pitched.saturating_sub(15).max(floor).max(3);
    let mut best = (6.0_f32, pitched);
    for f in from..=pitched.min(db.len() - 1) {
        let rise = db[f] - db[f - 3];
        if rise >= best.0 {
            best = (rise, f - 1);
        }
    }
    best.1.max(floor).min(pitched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_about_a_song_follows_its_name() {
        let p = PathBuf::from;
        let mut map = files::JsonMap::new();
        map.insert("/c/uno/a.txt#0".into(), serde_json::json!([1]));
        map.insert("/c/uno/a.txt#1".into(), serde_json::json!([2]));
        map.insert("/c/unos/a.txt#0".into(), serde_json::json!([3]));
        assert!(move_keys_in(&mut map, &[(p("/c/uno/a.txt"), p("/c/uno/b.txt"))], false));
        assert!(move_keys_in(&mut map, &[(p("/c/uno"), p("/c/dos"))], true));
        // (on Windows the new part is joined with «\»)
        let mut keys: Vec<String> = map.keys().map(|k| k.replace('\\', "/")).collect();
        keys.sort();
        assert_eq!(keys, ["/c/dos/b.txt#0", "/c/dos/b.txt#1", "/c/unos/a.txt#0"]);
        assert!(!move_keys_in(&mut map, &[(p("/c/tres"), p("/c/x"))], true));
    }

    #[test]
    fn transcribed_phrases_move_to_where_the_voice_sings() {
        // the voice sings 13.8–19 s and 25–28 s; the transcription put the first phrase at 4.8 s
        let mut voiced = vec![false; (40.0 / WORD_GRID_S) as usize];
        for (a, b) in [(13.8, 19.0), (25.0, 28.0)] {
            for v in voiced.iter_mut().take((b / WORD_GRID_S) as usize).skip((a / WORD_GRID_S) as usize) {
                *v = true;
            }
        }
        let w = |text: &str, s: f64, e: f64, end: bool| Word { text: text.into(), start: s, end: e, line_end: end };
        let words = vec![w("Como", 4.8, 5.1, false), w("un", 5.2, 5.4, false), w("ángel", 5.5, 6.5, false), w("cruel", 6.6, 9.9, true), w("viento", 25.1, 25.8, false), w("pasar", 26.0, 27.0, true)];
        let (out, moved) = align_words(&words, &voiced);
        assert_eq!(moved, 1, "{out:?}");
        assert!(out[0].start > 13.0 && out[0].start < 15.0, "{out:?}");
        assert!(out[3].start < 19.0);
        // the phrase that was already right stays (almost) where it was
        assert!((out[4].start - 25.1).abs() < 0.7, "{out:?}");
        assert!(out.windows(2).all(|p| p[0].start <= p[1].start));
    }
    #[test]
    fn whisper_words_are_kept_with_the_song() {
        let dir = std::env::temp_dir().join(format!("ust-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let txt = dir.join("Ana - Prueba.txt");
        let words = vec![Word { text: "hola".into(), start: 1.5, end: 2.0, line_end: true }];
        save_words(&txt, &words);
        assert!(dir.join("Ana - Prueba.palabras.json").is_file());
        let back = load_words(&txt);
        assert_eq!(back.len(), 1);
        assert_eq!((back[0].text.as_str(), back[0].start, back[0].end, back[0].line_end), ("hola", 1.5, 2.0, true));
        assert!(load_words(&dir.join("otra.txt")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn octave_does_not_matter_for_the_distance() {
        assert_eq!(class_dist(60.0, 72.0), 0.0);
        assert_eq!(class_dist(60.0, 71.0), 1.0);
        assert_eq!(class_dist(60.0, 66.0), 6.0);
    }
}
