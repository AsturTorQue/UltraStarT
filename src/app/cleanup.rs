//! Clean what the automatic detection got wrong: ghost notes, notes that jump an
//! octave away from their neighbours, and long sung notes split into several.

use super::pitchcheck::{classify, voice_between};
use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

#[derive(Clone, Debug)]
pub(super) struct CleanupOpts {
    pub ghosts: bool,
    /// notes shorter than this (seconds) are ghosts
    pub min_len: f64,
    pub octaves: bool,
    pub joins: bool,
}

impl Default for CleanupOpts {
    fn default() -> Self {
        CleanupOpts { ghosts: true, min_len: 0.12, octaves: true, joins: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct CleanupPlan {
    pub ghosts: Vec<usize>,
    /// (note, semitones to move)
    pub octaves: Vec<(usize, i32)>,
    /// (note that grows, note absorbed into it)
    pub joins: Vec<(usize, usize)>,
}

impl CleanupPlan {
    pub fn is_empty(&self) -> bool {
        self.ghosts.is_empty() && self.octaves.is_empty() && self.joins.is_empty()
    }
    pub fn touched(&self) -> std::collections::HashSet<usize> {
        self.ghosts.iter().cloned().chain(self.octaves.iter().map(|x| x.0)).chain(self.joins.iter().flat_map(|x| [x.0, x.1])).collect()
    }
}

#[derive(Default)]
pub(super) struct CleanupState {
    pub show: bool,
    pub opts: CleanupOpts,
}

fn has_words(n: &Note) -> bool {
    let t = n.text.trim();
    !t.is_empty() && t != "~"
}

fn pitched(n: &Note) -> bool {
    matches!(n.kind, NoteKind::Normal | NoteKind::Golden)
}

pub(super) fn voiced_part(track: &analysis::PitchTrack, t0: f64, t1: f64) -> f32 {
    let f = |t: f64| (((t - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round().max(0.0) as usize).min(track.midi.len());
    let (a, b) = (f(t0), f(t1));
    if a >= b {
        return 0.0;
    }
    track.midi[a..b].iter().filter(|m| !m.is_nan()).count() as f32 / (b - a) as f32
}

/// Loudness dip (dB) at `t` compared with the two sides: a new syllable usually has one.
pub(super) fn dip_at(track: &analysis::PitchTrack, t: f64) -> f32 {
    let f = |t: f64| (((t - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round().max(0.0) as usize).min(track.db.len().saturating_sub(1));
    let mean = |a: usize, b: usize| {
        let v = &track.db[a.min(b)..b.max(a + 1).min(track.db.len())];
        v.iter().sum::<f32>() / v.len().max(1) as f32
    };
    let c = f(t);
    let lo = track.db[c.saturating_sub(4)..(c + 5).min(track.db.len())].iter().cloned().fold(f32::INFINITY, f32::min);
    let left = mean(c.saturating_sub(15), c.saturating_sub(5));
    let right = mean((c + 5).min(track.db.len()), (c + 15).min(track.db.len()));
    left.min(right) - lo
}

/// What would change for one singer. `track` (the voice) makes the decisions safer; without it
/// only the plain rules are used.
pub(super) fn plan(song: &Song, track: Option<&analysis::PitchTrack>, player: u8, o: &CleanupOpts) -> CleanupPlan {
    let mut idx: Vec<usize> = (0..song.notes.len()).filter(|&i| song.notes[i].player == player).collect();
    idx.sort_by_key(|&i| song.notes[i].start);
    let sec = |b: i32| song.beat_to_sec(b as f64);
    let mut p = CleanupPlan::default();

    // 1. ghosts: very short, or short and alone, or where nobody sings
    if o.ghosts {
        for (k, &i) in idx.iter().enumerate() {
            let n = &song.notes[i];
            if n.kind == NoteKind::Freestyle {
                continue;
            }
            let dur = sec(n.end()) - sec(n.start);
            let gap_before = if k > 0 { sec(n.start) - sec(song.notes[idx[k - 1]].end()) } else { 9.0 };
            let gap_after = if k + 1 < idx.len() { sec(song.notes[idx[k + 1]].start) - sec(n.end()) } else { 9.0 };
            let alone = gap_before > 1.0 && gap_after > 1.0;
            let voiced = track.map(|tr| voiced_part(tr, sec(n.start), sec(n.end()))).unwrap_or(1.0);
            let silent = voiced < 0.15 || (voiced < 0.35 && dur < 0.3);
            // a short note far from what the voice sings there (a tone that "popped up")
            let stray = pitched(n)
                && dur < 0.3
                && track
                    .and_then(|tr| voice_between(tr, sec(n.start), sec(n.end()), 0.3))
                    .map(|m| classify(Some(m), n.pitch + 60).diff().abs() >= 3)
                    .unwrap_or(false);
            // a short note on top of a longer one
            let overlaps = dur < 0.3
                && [k.checked_sub(1), Some(k + 1)].into_iter().flatten().filter_map(|j| idx.get(j)).any(|&j| {
                    let m = &song.notes[j];
                    m.len > n.len && m.start < n.end() && n.start < m.end()
                });
            let stray = stray || overlaps;
            if dur < o.min_len || (alone && dur < o.min_len * 2.5) || (silent && dur < 0.5) || stray {
                p.ghosts.push(i);
            }
        }
    }
    let alive: Vec<usize> = idx.iter().cloned().filter(|i| !p.ghosts.contains(i)).collect();

    // 2. notes an octave (or so) away from the melody around them
    if o.octaves {
        for (k, &i) in alive.iter().enumerate() {
            let n = &song.notes[i];
            if !pitched(n) {
                continue;
            }
            let mut around: Vec<i32> = alive[k.saturating_sub(3)..(k + 4).min(alive.len())]
                .iter()
                .filter(|&&j| j != i && pitched(&song.notes[j]) && (sec(song.notes[j].start) - sec(n.start)).abs() < 5.0)
                .map(|&j| song.notes[j].pitch)
                .collect();
            if around.len() < 2 {
                continue;
            }
            around.sort();
            let r = around[around.len() / 2];
            let d = n.pitch - r;
            if d.abs() < 10 {
                continue;
            }
            let shift = -12 * ((d as f32) / 12.0).round() as i32;
            // if the voice clearly sings it in that octave, it's a real leap of the melody
            let voice_agrees = track
                .map(|tr| {
                    let f = |t: f64| (((t - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round().max(0.0) as usize).min(tr.midi.len());
                    let (a, b) = (f(sec(n.start)), f(sec(n.end())));
                    let near = tr.midi[a..b.max(a)].iter().filter(|m| (*m - (n.pitch + 60) as f32).abs() <= 1.5).count();
                    b > a && near as f32 >= 0.6 * (b - a) as f32
                })
                .unwrap_or(false);
            if shift != 0 && !voice_agrees && (n.pitch + shift - r).abs() + 5 <= d.abs() {
                p.octaves.push((i, shift));
            }
        }
    }

    // 3. one long sung note cut in pieces: same pitch (±1), touching, voice goes on without a new syllable
    if o.joins {
        let pitch_of = |i: usize| song.notes[i].pitch + p.octaves.iter().find(|x| x.0 == i).map(|x| x.1).unwrap_or(0);
        for w in alive.windows(2) {
            let (a, b) = (&song.notes[w[0]], &song.notes[w[1]]);
            if !pitched(a) || !pitched(b) || a.line_break_after {
                continue;
            }
            if b.start - a.end() > 1 || (pitch_of(w[0]) - pitch_of(w[1])).abs() > 1 {
                continue;
            }
            let ok = match track {
                Some(tr) => {
                    let (t0, t1) = (sec(a.end()) - 0.05, sec(b.start) + 0.05);
                    let held = voiced_part(tr, t0, t1) >= 0.8;
                    let steady = voice_between(tr, t0, t1, 0.5).map(|m| matches!(classify(Some(m), pitch_of(w[0]) + 60), pitchcheck::Match::Good | pitchcheck::Match::Near(_))).unwrap_or(false);
                    held && steady && dip_at(tr, (sec(a.end()) + sec(b.start)) / 2.0) < 6.0 && !(has_words(a) && has_words(b) && b.text.trim_start() != b.text)
                }
                None => !has_words(b),
            };
            if ok {
                p.joins.push((w[0], w[1]));
            }
        }
    }
    p
}

/// Apply the plan; returns the new note list.
pub(super) fn apply(song: &Song, p: &CleanupPlan) -> Vec<Note> {
    let mut notes = song.notes.clone();
    for &(i, s) in &p.octaves {
        notes[i].pitch += s;
    }
    let mut gone: std::collections::HashSet<usize> = p.ghosts.iter().cloned().collect();
    // chains a←b←c: everything goes into the first note of the chain
    let mut head: std::collections::HashMap<usize, usize> = Default::default();
    for &(a, b) in &p.joins {
        let h = *head.get(&a).unwrap_or(&a);
        head.insert(b, h);
        let nb = notes[b].clone();
        let nh = &mut notes[h];
        // keep the pitch of the longer part
        if nb.len > nh.len {
            nh.pitch = nb.pitch;
        }
        nh.len = nb.end() - nh.start;
        if has_words(&nb) {
            let joined = format!("{}{}", nh.text.trim_end_matches('~'), nb.text);
            nh.text = joined;
        } else if nb.text.ends_with(' ') && !nh.text.ends_with(' ') {
            nh.text.push(' ');
        }
        nh.line_break_after = nb.line_break_after;
        // already inside the first note: it goes without moving any lyrics
        notes[b].text = String::new();
        notes[b].line_break_after = false;
        gone.insert(b);
    }
    // the ghosts' syllables go on to the next notes of their phrase (nothing is lost)
    super::phraselyrics::remove_keep_lyrics(&notes, &gone)
}

impl App {
    pub(super) fn cleanup_plan(&self) -> CleanupPlan {
        plan(&self.song, self.pitch_track(), self.active_player, &self.cleanup.opts)
    }

    pub(super) fn cleanup_window(&mut self, ctx: &egui::Context) {
        let mut open = self.cleanup.show;
        let plan = self.cleanup_plan();
        let mut do_apply = false;
        let mut listen = false;
        let mut go = None;
        let dim = self.th.dim;
        let has_track = self.pitch_track().is_some();
        let words = plan.ghosts.iter().filter(|&&i| has_words(&self.song.notes[i])).count();
        egui::Window::new(t("🔧 Limpiar notas")).open(&mut open).default_width(470.0).show(ctx, |ui| {
            ui.label(RichText::new(t("La detección automática no es infalible: a veces salen notas fantasma, notas que se van una octava arriba o abajo, o un canto alargado partido en varias notas. Aquí se corrigen de una vez (se puede deshacer).")).color(dim));
            if !has_track {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Con la voz escuchada se decide mejor:")).color(crate::theme::warn()));
                    if ui.button(t("🎤 Escuchar la voz")).clicked() {
                        listen = true;
                    }
                });
            }
            ui.separator();
            let o = &mut self.cleanup.opts;
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.ghosts, t("Quitar notas fantasma"));
                ui.label(RichText::new(tf("{} notas", &[plan.ghosts.len().to_string()])).strong());
            });
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(t("Más cortas de"));
                ui.add(egui::Slider::new(&mut o.min_len, 0.05..=0.4).suffix(" s").max_decimals(2));
            });
            ui.label(RichText::new(t("Muy cortas, sueltas lejos de las demás, donde no se oye la voz o cortas y muy lejos del tono que canta la voz.")).small().color(dim));
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.octaves, t("Corregir saltos de octava"));
                ui.label(RichText::new(tf("{} notas", &[plan.octaves.len().to_string()])).strong());
            });
            ui.label(RichText::new(t("Notas que se van muy arriba o muy abajo respecto a la melodía de alrededor: se mueven una octava.")).small().color(dim));
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.joins, t("Unir cantos alargados partidos"));
                ui.label(RichText::new(tf("{} uniones", &[plan.joins.len().to_string()])).strong());
            });
            ui.label(RichText::new(t("Notas seguidas en el mismo tono donde la voz sigue sin empezar sílaba nueva.")).small().color(dim));
            if words > 0 {
                ui.label(RichText::new(tf("{} de las notas fantasma tienen sílaba: pasará a la nota siguiente de su frase (y el resto de la frase se corre una nota).", &[words.to_string()])).color(crate::theme::warn()));
            }
            ui.separator();
            let mut list: Vec<(usize, String)> = plan.ghosts.iter().map(|&i| (i, t("fantasma").to_string())).collect();
            list.extend(plan.octaves.iter().map(|&(i, s)| (i, if s > 0 { t("+1 octava").to_string() } else { t("−1 octava").to_string() })));
            list.extend(plan.joins.iter().map(|&(a, _)| (a, t("unir").to_string())));
            list.sort_by_key(|x| self.song.notes[x.0].start);
            if !list.is_empty() {
                ui.label(RichText::new(t("En el mapa se marcan con un borde morado. Clic para ir a cada una:")).color(dim));
                egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, what) in list.iter().take(150) {
                            let n = &self.song.notes[*i];
                            let txt = n.text.trim();
                            let label = format!("{} · {}", if txt.is_empty() { song::midi_name(n.pitch + 60) } else { txt.to_string() }, what);
                            if ui.small_button(label).clicked() {
                                go = Some(*i);
                            }
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!plan.is_empty(), egui::Button::new(RichText::new(t("Aplicar")).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                    do_apply = true;
                }
                if plan.is_empty() {
                    ui.label(RichText::new(t("No hay nada que corregir.")).color(MATCH_GOOD_C));
                }
            });
        });
        self.cleanup.show = open;
        if let Some(i) = go {
            self.focus_note(i);
        }
        if listen {
            self.listen_voice(pitchcheck::PitchThen::Nothing, true);
        }
        if do_apply {
            self.push_undo();
            let (g, o, j) = (plan.ghosts.len(), plan.octaves.len(), plan.joins.len());
            self.song.notes = apply(&self.song, &plan);
            self.song.sort_notes();
            self.selected.clear();
            self.dirty = true;
            self.status = tf("Notas limpiadas: {} fantasma quitadas, {} octavas corregidas, {} cantos unidos", &[g.to_string(), o.to_string(), j.to_string()]);
        }
    }
}

const MATCH_GOOD_C: Color32 = pitchcheck::MATCH_GOOD;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_ghosts_fixes_octaves_and_joins_split_notes() {
        let mut song = Song::default();
        song.bpm = 240.0; // a beat = 1/16 s
        song.gap = 0.0;
        song.notes = vec![
            Note::new(0, 8, 0, "la "),
            Note::new(8, 8, 2, "lo "),
            Note::new(16, 8, 14, "li "), // an octave too high
            Note::new(24, 8, 4, "le"),
            Note::new(32, 8, 4, "~"), // the same long note, cut
            Note::new(40, 1, 9, ""),  // a ghost, 1/16 s
            Note::new(48, 8, 2, "lu "),
            Note::new(200, 2, 0, ""), // alone, far away
        ];
        let p = plan(&song, None, 0, &CleanupOpts::default());
        assert_eq!(p.ghosts, vec![5, 7]);
        assert_eq!(p.octaves, vec![(2, -12)]);
        assert_eq!(p.joins, vec![(3, 4)]);
        let out = apply(&song, &p);
        assert_eq!(out.len(), 5);
        assert_eq!(out[2].pitch, 2);
        assert_eq!((out[3].start, out[3].len, out[3].text.as_str()), (24, 16, "le"));
    }
}
