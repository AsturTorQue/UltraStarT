//! «Revisión final»: when the song is done, go through it phrase by phrase, listening,
//! and check that the notes sit on what the voice sings. Each phrase gets a mark
//! (green: casa, yellow: revisar, red: no casa), the notes that don't match can be
//! clicked or put on the voice's tone, and the phrase is ticked as checked.

use super::pitchcheck::{self as pc, Match};
use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

#[derive(Default)]
pub(super) struct FinalCheck {
    pub show: bool,
    /// the phrase being checked: start beat of its first note
    pub cur: Option<i32>,
    /// phrases ticked as checked (start beat of their first note)
    pub done: std::collections::HashSet<i32>,
    /// only go through the phrases that don't match well
    pub only_bad: bool,
}

#[derive(Clone, Debug)]
pub(super) struct PhraseCheck {
    pub notes: Vec<usize>,
    pub start: i32,
    pub text: String,
    /// part of the sung beats that sit on their note (±1 semitone, any octave); None: no voice at all
    pub ratio: Option<f32>,
    /// notes two or more semitones away from the voice
    pub off: usize,
    /// notes one semitone away
    pub near: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Verdict {
    Good,
    Check,
    Bad,
    NoVoice,
}

impl PhraseCheck {
    pub(super) fn verdict(&self) -> Verdict {
        match self.ratio {
            None => Verdict::NoVoice,
            Some(r) if r >= 0.85 && self.off == 0 => Verdict::Good,
            Some(r) if r >= 0.6 => Verdict::Check,
            Some(_) => Verdict::Bad,
        }
    }
}

impl Verdict {
    pub(super) fn color(self) -> Color32 {
        match self {
            Verdict::Good => pc::MATCH_GOOD,
            Verdict::Check => pc::MATCH_NEAR,
            Verdict::Bad => pc::MATCH_OFF,
            Verdict::NoVoice => pc::MATCH_NONE,
        }
    }
    pub(super) fn text(self) -> &'static str {
        match self {
            Verdict::Good => t("✔ Casa con la voz"),
            Verdict::Check => t("Casi: revisa las notas marcadas"),
            Verdict::Bad => t("✖ No casa: hay notas fuera del tono de la voz"),
            Verdict::NoVoice => t("Aquí no se oye la voz con claridad"),
        }
    }
}

/// Every phrase of `player`, compared with the voice.
pub(crate) fn phrase_checks(song: &Song, track: &analysis::PitchTrack, player: u8) -> Vec<PhraseCheck> {
    let mut idx: Vec<usize> = (0..song.notes.len()).filter(|&i| song.notes[i].player == player).collect();
    idx.sort_by_key(|&i| song.notes[i].start);
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut cur = vec![];
    for i in idx {
        cur.push(i);
        if song.notes[i].line_break_after {
            groups.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    groups
        .into_iter()
        .map(|notes| {
            let (mut voiced, mut hit, mut off, mut near) = (0usize, 0usize, 0, 0);
            let mut text = String::new();
            for &i in &notes {
                let n = &song.notes[i];
                text.push_str(&n.text.replace('~', "").replace('_', " "));
                if !pc::pitched(n.kind) {
                    continue;
                }
                match pc::classify(pc::note_voice(song, track, n), n.pitch + 60) {
                    Match::Off(_) => off += 1,
                    Match::Near(_) => near += 1,
                    _ => {}
                }
                let target = (n.pitch + 60) as f32;
                for b in n.start..n.end() {
                    if let Some(m) = pc::voice_between(track, song.beat_to_sec(b as f64), song.beat_to_sec(b as f64 + 1.0), 0.01) {
                        voiced += 1;
                        if (pc::fold_near(m, target) - target).round().abs() <= 1.0 {
                            hit += 1;
                        }
                    }
                }
            }
            PhraseCheck {
                start: notes.first().map(|&i| song.notes[i].start).unwrap_or(0),
                notes,
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                ratio: (voiced > 0).then(|| hit as f32 / voiced as f32),
                off,
                near,
            }
        })
        .collect()
}

/// Part of the points of these notes that sit on the voice (±1 semitone, any octave),
/// with the notes moved `shift` beats.
fn fit_at(song: &Song, track: &analysis::PitchTrack, notes: &[usize], shift: i32) -> f32 {
    let (mut hit, mut tot) = (0, 0);
    for &i in notes {
        let n = &song.notes[i];
        if !pc::pitched(n.kind) {
            continue;
        }
        let target = (n.pitch + 60) as f32;
        for f in [0.2, 0.4, 0.6, 0.8] {
            tot += 1;
            let t = song.beat_to_sec((n.start + shift) as f64 + n.len as f64 * f);
            if let Some(v) = pc::voice_between(track, t - 0.005, t + 0.005, 0.01) {
                if (pc::fold_near(v, target) - target).abs() <= 1.0 {
                    hit += 1;
                }
            }
        }
    }
    if tot == 0 { 0.0 } else { hit as f32 / tot as f32 }
}

/// Where a whole phrase fits the voice clearly better (up to 2.5 s away, without going over
/// the phrases around it): (beats to move, fit now, fit there).
pub(crate) fn phrase_best_shift(song: &Song, track: &analysis::PitchTrack, notes: &[usize]) -> Option<(i32, f32, f32)> {
    let (&first, &last) = (notes.first()?, notes.last()?);
    let (a, b) = (song.notes[first].start, notes.iter().map(|&i| song.notes[i].end()).max()?);
    let player = song.notes[first].player;
    let others = (0..song.notes.len()).filter(|i| !notes.contains(i) && song.notes[*i].player == player);
    let prev_end = others.clone().map(|i| &song.notes[i]).filter(|n| n.start < a).map(super::super::song::Note::end).max();
    let next_start = others.map(|i| &song.notes[i]).filter(|n| n.start >= song.notes[last].start).map(|n| n.start).min();
    let reach = (2.5 / song.beat_secs()).round() as i32;
    let lo = prev_end.map(|e| (e - a).max(-reach)).unwrap_or(-reach).min(0);
    let hi = next_start.map(|s| (s - b).min(reach)).unwrap_or(reach).max(0);
    let now = fit_at(song, track, notes, 0);
    let mut best = (0i32, now);
    for d in lo..=hi {
        let f = fit_at(song, track, notes, d);
        // the same fit closer to where it is wins
        if f > best.1 + 0.001 || ((f - best.1).abs() <= 0.001 && d.abs() < best.0.abs()) {
            best = (d, f);
        }
    }
    (best.0 != 0 && best.1 >= 0.3 && best.1 >= now + 0.15).then_some((best.0, now, best.1))
}

impl App {
    /// Open the final check (listening to the voice first if needed).
    pub(super) fn open_final_check(&mut self) {
        if self.song.notes.is_empty() {
            self.status = t("No hay notas").into();
            return;
        }
        if self.pitch_track().is_none() {
            self.listen_voice(pc::PitchThen::Final, true);
            return;
        }
        self.final_check.show = true;
        win::raise("final_check");
        self.pitch_colors = true;
        self.screen = Screen::Editor;
        if self.final_check.cur.is_none() {
            self.final_go(0);
        }
    }

    fn final_list(&self) -> Vec<PhraseCheck> {
        let Some(tr) = self.pitch_track() else { return vec![] };
        phrase_checks(&self.song, tr, self.active_player)
    }

    /// The phrases to go through (all, or only the ones that don't match well).
    fn final_visible(&self, all: &[PhraseCheck]) -> Vec<usize> {
        (0..all.len()).filter(|&k| !self.final_check.only_bad || matches!(all[k].verdict(), Verdict::Check | Verdict::Bad)).collect()
    }

    /// Index (in `all`) of the phrase being checked.
    fn final_current(&self, all: &[PhraseCheck]) -> Option<usize> {
        let c = self.final_check.cur?;
        all.iter().position(|p| p.start == c).or_else(|| all.iter().position(|p| p.start > c))
    }

    /// Go `dir` phrases forward/back (0: the first one), select it and listen to it.
    pub(super) fn final_go(&mut self, dir: i32) {
        let all = self.final_list();
        let vis = self.final_visible(&all);
        if vis.is_empty() {
            self.final_check.cur = None;
            self.selected.clear();
            return;
        }
        let now = self.final_current(&all);
        let pos = match now {
            None => 0,
            Some(c) if dir == 0 => vis.iter().position(|&k| k >= c).unwrap_or(0),
            Some(c) if dir > 0 => vis.iter().position(|&k| k > c).unwrap_or(vis.len() - 1),
            Some(c) => vis.iter().rposition(|&k| k < c).unwrap_or(0),
        };
        self.final_show(&all[vis[pos]]);
    }

    fn final_show(&mut self, p: &PhraseCheck) {
        self.final_check.cur = Some(p.start);
        self.selected = p.notes.iter().cloned().collect();
        let Some(&first) = p.notes.first() else { return };
        let n = &self.song.notes[first];
        self.view.scroll_beat = n.start as f64 - 8.0;
        let top = p.notes.iter().map(|&i| self.song.notes[i].pitch).max().unwrap_or(n.pitch);
        self.view.pitch_top = top as f32 + 60.0 + 5.0;
        self.listen_span = None;
        if self.audition_on_change {
            self.audition_selected(Listen::Both);
        }
    }

    pub(super) fn final_check_window(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::Editor {
            return;
        }
        let Some(track) = self.pitch_track().cloned() else {
            self.final_check.show = false;
            return;
        };
        let all = phrase_checks(&self.song, &track, self.active_player);
        let vis = self.final_visible(&all);
        let cur = self.final_current(&all);
        let total = pc::score(&self.song, &track, self.active_player, 1).total();
        let done_n = all.iter().filter(|p| self.final_check.done.contains(&p.start)).count();
        let good_n = all.iter().filter(|p| p.verdict() == Verdict::Good).count();
        let dim = self.th.dim;
        let mut open = true;
        let (mut go, mut jump, mut focus, mut listen, mut tick, mut repitch, mut reset) = (None::<i32>, None::<usize>, None::<usize>, None::<Listen>, false, false, false);
        let mut shift_by = 0;
        let shift = cur.and_then(|c| phrase_best_shift(&self.song, &track, &all[c].notes));
        let only_before = self.final_check.only_bad;
        Win::new(t("🎯 Revisión final"))
            .id(egui::Id::new("final_check"))
            .open(&mut open)
            .default_width(440.0)
            .default_height(520.0)
            .default_pos(ctx.screen_rect().right_bottom() - Vec2::new(440.0 + 380.0, 560.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(t("Escucha la canción frase a frase y comprueba que cada nota está en el tono que canta la voz. Verde casa, amarillo a un semitono, rojo no casa.")).small().color(dim));
                ui.horizontal(|ui| {
                    let col = if total >= 8500 { pc::MATCH_GOOD } else if total >= 6500 { pc::MATCH_NEAR } else { pc::MATCH_OFF };
                    ui.label(RichText::new(format!("{total} / 10000")).strong().size(18.0).color(col))
                        .on_hover_text(t("Lo que sacaría alguien que cantase exactamente como la voz de la canción, contado como en UltraStar."));
                    ui.label(RichText::new(tf("{} de {} frases casan", &[good_n.to_string(), all.len().to_string()])).color(dim));
                });
                ui.add(egui::ProgressBar::new(done_n as f32 / all.len().max(1) as f32).text(tf("Revisadas: {} de {}", &[done_n.to_string(), all.len().to_string()])));
                ui.checkbox(&mut self.final_check.only_bad, t("Solo las frases que no casan bien"));
                ui.separator();
                match cur.filter(|c| vis.contains(c)) {
                    None if vis.is_empty() => {
                        ui.label(RichText::new(t("✔ Todas las frases casan con la voz")).color(pc::MATCH_GOOD).strong());
                    }
                    None => {
                        if ui.button(RichText::new(t("Empezar por la primera frase ▶")).strong()).clicked() {
                            jump = Some(vis[0]);
                        }
                    }
                    Some(c) => {
                        let p = &all[c];
                        let v = p.verdict();
                        let pos = vis.iter().position(|&k| k == c).unwrap_or(0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tf("Frase {} de {}", &[(pos + 1).to_string(), vis.len().to_string()])).strong());
                            if self.final_check.done.contains(&p.start) {
                                ui.label(RichText::new(t("✔ revisada")).color(pc::MATCH_GOOD));
                            }
                        });
                        ui.label(RichText::new(&p.text).size(16.0));
                        let pct = p.ratio.map(|r| format!(" · {:.0} %", r * 100.0)).unwrap_or_default();
                        ui.label(RichText::new(format!("{}{pct}", v.text())).color(v.color()).strong());
                        // the notes of the phrase, coloured by how they match
                        ui.horizontal_wrapped(|ui| {
                            for &i in &p.notes {
                                let n = &self.song.notes[i];
                                let m = if pc::pitched(n.kind) { pc::classify(pc::note_voice(&self.song, &track, n), n.pitch + 60) } else { Match::NoVoice };
                                let mut label = n.text.trim().to_string();
                                if label.is_empty() {
                                    label = "·".into();
                                }
                                if m.diff() != 0 {
                                    label = format!("{label} {:+}", m.diff());
                                }
                                let hover = match m {
                                    Match::Good => t("Casa").to_string(),
                                    Match::NoVoice => t("Aquí no se oye la voz con claridad").to_string(),
                                    Match::Near(d) | Match::Off(d) if d > 0 => tf("La voz canta {} semitono(s) más aguda: sube la nota", &[d.to_string()]),
                                    Match::Near(d) | Match::Off(d) => tf("La voz canta {} semitono(s) más grave: baja la nota", &[(-d).to_string()]),
                                };
                                let b = egui::Button::new(RichText::new(label).color(Color32::BLACK)).fill(m.color()).small();
                                if ui.add(b).on_hover_text(hover).clicked() {
                                    focus = Some(i);
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(t("◀ Anterior")).clicked() {
                                go = Some(-1);
                            }
                            if ui.button(RichText::new(t("🔊 Escuchar la frase")).strong()).clicked() {
                                listen = Some(Listen::Both);
                            }
                            if ui.button(t("A/B")).on_hover_text(t("Audio, nota y los dos, uno detrás de otro")).clicked() {
                                listen = Some(Listen::Alternate);
                            }
                            if ui.button(t("Siguiente ▶")).clicked() {
                                go = Some(1);
                            }
                        });
                        if let Some((d, now, there)) = shift {
                            let secs = d as f64 * self.song.beat_secs();
                            ui.label(
                                RichText::new(tf("La voz canta esta frase {} s {}: allí casa el {} % (aquí el {} %).", &[format!("{:.2}", secs.abs()), if d > 0 { t("más tarde").to_string() } else { t("antes").to_string() }, format!("{:.0}", there * 100.0), format!("{:.0}", now * 100.0)]))
                                    .color(pc::MATCH_NEAR),
                            );
                            if ui
                                .button(RichText::new(tf("↔ Mover la frase {} s", &[format!("{secs:+.2}")])).strong())
                                .on_hover_text(t("Mueve todas las notas de la frase a donde casan con la voz, sin pisar las frases de al lado. Se puede deshacer con Ctrl+Z."))
                                .clicked()
                            {
                                shift_by = d;
                            }
                        }
                        ui.horizontal_wrapped(|ui| {
                            if p.off + p.near > 0
                                && ui
                                    .button(tf("🎵 Poner el tono de la voz en esta frase ({})", &[(p.off + p.near).to_string()]))
                                    .on_hover_text(t("Mueve las notas de esta frase al tono que canta la voz; la letra y los tiempos no cambian. Se puede deshacer con Ctrl+Z."))
                                    .clicked()
                            {
                                repitch = true;
                            }
                            if ui.button(RichText::new(t("✔ Revisada, siguiente")).strong()).on_hover_text(t("La marcas como revisada y pasas a la siguiente")).clicked() {
                                tick = true;
                            }
                        });
                        ui.label(RichText::new(t("Haz clic en una sílaba para ir a su nota y corregirla a mano.")).small().color(dim));
                    }
                }
                ui.separator();
                egui::ScrollArea::vertical().max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                    for &k in &vis {
                        let p = &all[k];
                        let v = p.verdict();
                        ui.horizontal(|ui| {
                            let pct = p.ratio.map(|r| format!("{:>3.0} %", r * 100.0)).unwrap_or_else(|| "  — ".into());
                            ui.label(RichText::new(pct).monospace().color(v.color()));
                            let mark = if self.final_check.done.contains(&p.start) { "✔ " } else { "   " };
                            let text: String = p.text.chars().take(44).collect();
                            if ui.selectable_label(cur == Some(k), format!("{mark}{text}")).clicked() {
                                jump = Some(k);
                            }
                        });
                    }
                });
                if done_n > 0 && ui.small_button(t("Volver a empezar la revisión")).clicked() {
                    reset = true;
                }
            });
        if !open {
            self.final_check.show = false;
        }
        if reset {
            self.final_check.done.clear();
            self.final_check.cur = None;
            self.final_go(0);
        }
        if self.final_check.only_bad != only_before {
            self.final_go(0);
        }
        if let Some(k) = jump {
            self.final_show(&all[k]);
        }
        if let Some(d) = go {
            self.final_go(d);
        }
        if let Some(i) = focus {
            self.focus_note(i);
        }
        if let Some(l) = listen {
            if let Some(c) = cur {
                self.selected = all[c].notes.iter().cloned().collect();
                self.listen_span = None;
            }
            self.audition_selected(l);
        }
        if shift_by != 0 {
            if let Some(c) = cur {
                self.push_undo();
                for &i in &all[c].notes {
                    self.song.notes[i].start += shift_by;
                }
                self.dirty = true;
                self.final_check.cur = Some(all[c].start + shift_by);
                self.status = tf("Frase movida {} s", &[format!("{:+.2}", shift_by as f64 * self.song.beat_secs())]);
            }
        }
        if repitch {
            if let Some(c) = cur {
                self.selected = all[c].notes.iter().cloned().collect();
                self.repitch(true);
            }
        }
        if tick {
            if let Some(c) = cur {
                self.final_check.done.insert(all[c].start);
                let last = vis.last() == Some(&c);
                if last {
                    self.status = tf("Revisión final: {} de {} frases revisadas", &[(done_n + 1).to_string(), all.len().to_string()]);
                } else {
                    self.final_go(1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_phrase_says_if_it_matches_the_voice() {
        let mut song = Song::default();
        song.bpm = 240.0; // a beat = 1/16 s
        song.gap = 0.0;
        let n = (4.0 / analysis::HOP_S) as usize;
        let mut midi = vec![f32::NAN; n];
        for (f, m) in midi.iter_mut().enumerate() {
            let s = analysis::frame_time(f);
            // C4 for the first second, then G4 for the next one, then silence
            if s < 1.0 {
                *m = 60.0;
            } else if s < 2.0 {
                *m = 67.0;
            }
        }
        let tr = analysis::PitchTrack { conf: vec![1.0; n], db: vec![-10.0; n], midi };
        let mut a = Note::new(0, 16, 0, "Can");
        a.line_break_after = true;
        let b = Note::new(16, 16, 3, "ta"); // D#4, the voice sings G4: off
        let mut c = Note::new(40, 8, 0, "lu"); // nothing sung there
        c.line_break_after = true;
        let d = Note::new(48, 8, 0, "~");
        song.notes = vec![a, b, c, d];
        let all = phrase_checks(&song, &tr, 0);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].verdict(), Verdict::Good);
        assert_eq!(all[0].text, "Can");
        assert_eq!(all[1].off, 1);
        assert_eq!(all[1].verdict(), Verdict::Bad);
        assert_eq!(all[2].verdict(), Verdict::NoVoice);
    }

    #[test]
    fn a_phrase_sung_later_can_be_moved_to_the_voice() {
        let mut song = Song::default();
        song.bpm = 240.0; // a beat = 1/16 s
        song.gap = 0.0;
        let mut a = Note::new(0, 8, 0, "la");
        a.line_break_after = true;
        let b = Note::new(40, 8, 4, "lo");
        let mut c = Note::new(50, 8, 7, "lu");
        c.line_break_after = true;
        let d = Note::new(120, 8, 0, "le");
        song.notes = vec![a, b, c, d];
        // the second phrase is sung 10 beats later than written
        let n = (10.0 / analysis::HOP_S) as usize;
        let mut midi = vec![f32::NAN; n];
        for (f, m) in midi.iter_mut().enumerate() {
            let s = analysis::frame_time(f) * 16.0;
            if s < 8.0 || (120.0..128.0).contains(&s) {
                *m = 60.0;
            } else if (50.0..58.0).contains(&s) {
                *m = 64.0;
            } else if (60.0..68.0).contains(&s) {
                *m = 67.0;
            }
        }
        let tr = analysis::PitchTrack { conf: vec![1.0; n], db: vec![-10.0; n], midi };
        assert_eq!(phrase_best_shift(&song, &tr, &[0]), None);
        let (k, now, there) = phrase_best_shift(&song, &tr, &[1, 2]).unwrap();
        assert!((9..=10).contains(&k), "{k}");
        assert!(now < 0.1 && there > 0.9);
        // it can't go over the next phrase
        song.notes[3].start = 64;
        assert!(phrase_best_shift(&song, &tr, &[1, 2]).is_none_or(|x| x.0 <= 6));
    }
}
