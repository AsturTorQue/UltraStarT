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
    let _ = std::fs::write(words_path(txt), serde_json::to_string(&v).unwrap_or_default());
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
    let _ = std::fs::write(reviewed_path(txt), serde_json::to_string(&v).unwrap_or_default());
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
        self.analysis.as_ref().map(|a| a.track.clone())
    }

    fn need_analysis(&mut self) -> Option<analysis::PitchTrack> {
        let track = self.track();
        if track.is_none() {
            self.status = t("Primero analiza el audio (paso 2) para saber qué canta la voz").into();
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
        let Some(track) = self.need_analysis() else { return };
        self.push_undo();
        let mut fitted = 0;
        for i in sel {
            if self.fit_one(&track, i) {
                fitted += 1;
            }
        }
        self.song.sort_notes();
        self.status = tf("Ajustadas a la voz: {} notas", &[fitted.to_string()]);
    }

    fn fit_one(&mut self, track: &analysis::PitchTrack, i: usize) -> bool {
        let n = self.song.notes[i].clone();
        let order: Vec<usize> = (0..self.song.notes.len()).filter(|&k| self.song.notes[k].player == n.player).collect();
        let prev_end = order.iter().filter(|&&k| k != i && self.song.notes[k].start < n.start).map(|&k| self.song.notes[k].end()).max();
        let next_start = order.iter().filter(|&&k| k != i && self.song.notes[k].start > n.start).map(|&k| self.song.notes[k].start).min();
        // search area: between the neighbours, at most 8 beats around the note
        let lo = prev_end.unwrap_or(n.start - 8).max(n.start - 8);
        let hi = next_start.unwrap_or(n.end() + 8).min(n.end() + 8);
        if hi <= lo {
            return false;
        }
        let frame = |b: f64| (((self.song.beat_to_sec(b) - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round().max(0.0) as usize).min(track.midi.len());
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
        let Some(&(ra, rb)) = best else { return false };
        let to_beat = |f: usize| self.song.sec_to_beat(f as f64 * analysis::HOP_S + analysis::FRAME_OFFSET_S);
        let mut s = to_beat(ra).round() as i32;
        let mut e = to_beat(rb).round() as i32;
        s = s.max(lo);
        e = e.min(hi);
        if e <= s {
            e = s + 1;
        }
        if e > hi {
            return false;
        }
        let note = &mut self.song.notes[i];
        let changed = note.start != s || note.len != e - s;
        note.start = s;
        note.len = e - s;
        changed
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
            if in_scope && same_singer && !a.line_break_after && gap <= 1 && gap >= 0 && no_syllable && close_pitch && (a.len <= 4 || b.len <= 4) {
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
        let Some(track) = self.need_analysis() else { return };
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
}

#[cfg(test)]
mod tests {
    use super::*;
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
