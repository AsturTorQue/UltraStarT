//! «Mapa de la canción»: a thin strip over the editor with the whole song. Each phrase is a block
//! (green, yellow or red by how well it matches the voice once the voice has been listened to),
//! the part on screen is framed and the play line moves along it. Clicking or dragging on it
//! jumps there.

use super::finalcheck::{phrase_checks, Verdict};
use super::pitchcheck as pc;
use super::*;
use crate::i18n::{t, tf};
use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::hash::{Hash, Hasher};

#[derive(Clone)]
struct Block {
    t0: f64,
    t1: f64,
    start: i32,
    verdict: Option<Verdict>,
    text: String,
}

#[derive(Default)]
pub(super) struct Overview {
    key: u64,
    blocks: Vec<Block>,
}

/// The phrases of `player` as groups of note indices, in order.
fn phrases(song: &Song, player: u8) -> Vec<Vec<usize>> {
    let mut idx: Vec<usize> = (0..song.notes.len()).filter(|&i| song.notes[i].player == player).collect();
    idx.sort_by_key(|&i| song.notes[i].start);
    let mut groups = vec![];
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
}

impl App {
    fn overview_key(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for n in &self.song.notes {
            (n.start, n.len, n.pitch, n.player, n.line_break_after, pc::pitched(n.kind), n.text.len()).hash(&mut h);
        }
        self.song.gap.to_bits().hash(&mut h);
        self.song.bpm.to_bits().hash(&mut h);
        self.active_player.hash(&mut h);
        self.voice_pitch.as_ref().map(|v| v.0).hash(&mut h);
        h.finish()
    }

    fn overview_blocks(&mut self) {
        let key = self.overview_key();
        if key == self.overview.key && !self.overview.blocks.is_empty() {
            return;
        }
        let song = &self.song;
        let span = |notes: &[usize]| -> (f64, f64, i32) {
            let s = notes.iter().map(|&i| song.notes[i].start).min().unwrap_or(0);
            let e = notes.iter().map(|&i| song.notes[i].end()).max().unwrap_or(s);
            (song.beat_to_sec(s as f64), song.beat_to_sec(e as f64), s)
        };
        let blocks: Vec<Block> = match &self.voice_pitch {
            Some((_, track)) => phrase_checks(song, track, self.active_player)
                .into_iter()
                .map(|p| {
                    let (t0, t1, start) = span(&p.notes);
                    Block { t0, t1, start, verdict: Some(p.verdict()), text: p.text.clone() }
                })
                .collect(),
            None => phrases(song, self.active_player)
                .into_iter()
                .map(|g| {
                    let (t0, t1, start) = span(&g);
                    let text: String = g.iter().map(|&i| song.notes[i].text.as_str()).collect::<String>().replace('~', "");
                    Block { t0, t1, start, verdict: None, text: text.trim().to_string() }
                })
                .collect(),
        };
        self.overview = Overview { key, blocks };
    }

    /// The strip with the whole song, over the editor.
    pub(super) fn overview_strip(&mut self, ui: &mut egui::Ui) {
        if self.song.notes.is_empty() && self.audio.is_none() {
            return;
        }
        self.overview_blocks();
        let th = self.th;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, th.panel);
        let dur = self.duration().max(1.0);
        let label_w = 230.0_f32.min(rect.width() * 0.3);
        let bar = Rect::from_min_max(Pos2::new(rect.min.x + 52.0, rect.min.y + 3.0), Pos2::new(rect.max.x - label_w, rect.max.y - 3.0));
        if bar.width() < 40.0 {
            return;
        }
        let tx = |t: f64| bar.min.x + ((t / dur).clamp(0.0, 1.0) as f32) * bar.width();
        let xt = |x: f32| (((x - bar.min.x) / bar.width()).clamp(0.0, 1.0) as f64) * dur;
        p.text(Pos2::new(rect.min.x + 6.0, rect.center().y), Align2::LEFT_CENTER, t("Mapa"), FontId::proportional(11.0), th.dim);
        p.rect_filled(bar, 3.0, th.bg);

        // the phrases
        let done = &self.final_check.done;
        for b in &self.overview.blocks {
            let x0 = tx(b.t0);
            let x1 = tx(b.t1).max(x0 + 2.0);
            let r = Rect::from_min_max(Pos2::new(x0, bar.min.y + 2.0), Pos2::new(x1, bar.max.y - 2.0));
            let c = match b.verdict {
                Some(v) => v.color(),
                None => th.accent.gamma_multiply(0.75),
            };
            p.rect_filled(r, 2.0, if b.text.is_empty() { c.gamma_multiply(0.45) } else { c });
            if done.contains(&b.start) {
                p.line_segment([Pos2::new(x0, bar.max.y - 1.0), Pos2::new(x1, bar.max.y - 1.0)], Stroke::new(2.0_f32, th.text));
            }
        }

        // the part of the song on screen
        let beats_on_screen = ((rect.width() - 46.0).max(10.0) / self.view.px_per_beat) as f64;
        let (v0, v1) = (self.song.beat_to_sec(self.view.scroll_beat), self.song.beat_to_sec(self.view.scroll_beat + beats_on_screen));
        let w = Rect::from_min_max(Pos2::new(tx(v0), bar.min.y), Pos2::new(tx(v1).max(tx(v0) + 3.0), bar.max.y));
        p.rect_filled(w, 2.0, th.text.gamma_multiply(0.12));
        p.rect_stroke(w, 2.0, Stroke::new(1.5_f32, th.text.gamma_multiply(0.8)), StrokeKind::Inside);

        // where it plays
        let x = tx(self.player.position());
        p.line_segment([Pos2::new(x, rect.min.y + 1.0), Pos2::new(x, rect.max.y - 1.0)], Stroke::new(2.0_f32, Color32::from_rgb(255, 80, 80)));

        // a summary on the right
        let total = self.overview.blocks.len();
        let summary = if self.voice_pitch.is_some() {
            let good = self.overview.blocks.iter().filter(|b| b.verdict == Some(Verdict::Good)).count();
            tf("{} de {} frases casan con la voz", &[good.to_string(), total.to_string()])
        } else {
            tf("{} frases · {}", &[total.to_string(), fmt_time(dur)])
        };
        p.text(Pos2::new(rect.max.x - 8.0, rect.center().y), Align2::RIGHT_CENTER, summary, FontId::proportional(11.0), th.dim);

        // hover: which phrase and when; click or drag: go there
        if let Some(h) = resp.hover_pos().filter(|h| h.x >= bar.min.x && h.x <= bar.max.x) {
            let tt = xt(h.x);
            let mut tip = fmt_time(tt);
            if let Some(b) = self.overview.blocks.iter().find(|b| tt >= b.t0 - 0.3 && tt <= b.t1 + 0.3) {
                let words: String = b.text.chars().take(60).collect();
                if !words.is_empty() {
                    tip = format!("{tip} · {words}");
                }
                if let Some(v) = b.verdict {
                    tip = format!("{tip}\n{}", v.text());
                }
            }
            resp.clone().on_hover_text(tip);
        }
        if let Some(pp) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged() || resp.drag_stopped()) {
            let tt = xt(pp.x);
            let beat = self.song.sec_to_beat(tt);
            self.view.scroll_beat = beat - beats_on_screen / 2.0;
            if self.player.playing {
                self.follow_hold = true;
                if resp.clicked() || resp.drag_stopped() {
                    self.seek(tt);
                }
            } else {
                self.player.seek_paused(tt.max(0.0));
            }
        }
    }
}
