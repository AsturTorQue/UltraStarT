//! Piano-roll editor: waveform, beat grid, detected pitch curve and editable notes.

use crate::i18n::{t, tf};

use super::*;
use egui::{Align2, FontId, Rect, RichText, Sense, Stroke, StrokeKind};

/// Furthest zoom-out: a whole song fits even with #BPM ×8.
pub(super) const MIN_PX_PER_BEAT: f32 = 0.2;

impl App {
    /// Make the notes from `lo` to `hi` (MIDI) fill the height of the roll, with one row to spare.
    fn fit_pitch_rows(&mut self, lo: f32, hi: f32, height: f32) {
        let range = (hi - lo + 3.0).max(8.0);
        self.view.px_per_semi = (height / range).clamp(4.0, 60.0);
        let rows = height / self.view.px_per_semi;
        self.view.pitch_top = (hi + lo) / 2.0 + rows / 2.0;
    }

    /// Buttons and slider for the height of the note map.
    /// Mark how a note matches the voice: a coloured line under it, an arrow with the
    /// semitones to move, and for the selected note a dashed box where the voice really is.
    fn draw_match(&self, rp: &egui::Painter, r: Rect, mt: pitchcheck::Match, sel: bool, pitch: i32, my: &dyn Fn(f32) -> f32) {
        let c = mt.color();
        rp.rect_filled(Rect::from_min_max(Pos2::new(r.min.x, r.max.y + 1.0), Pos2::new(r.max.x, r.max.y + 3.5)), 1.0, c);
        let d = mt.diff();
        if d != 0 && r.width() > 6.0 {
            let label = if d > 0 { format!("+{d}") } else { format!("−{}", -d) };
            let pos = Pos2::new(r.max.x + 2.0, r.center().y);
            let g = rp.layout_no_wrap(label, FontId::proportional(11.0), Color32::BLACK);
            let br = Rect::from_min_size(Pos2::new(pos.x, pos.y - g.size().y / 2.0 - 1.0), g.size() + Vec2::new(4.0, 2.0));
            rp.rect_filled(br, 3.0, c);
            rp.galley(Pos2::new(br.min.x + 2.0, br.min.y + 1.0), g, Color32::BLACK);
        }
        if sel && d != 0 {
            let m = (pitch + 60 + d) as f32;
            let g = Rect::from_min_max(Pos2::new(r.min.x, my(m + 0.45)), Pos2::new(r.max.x, my(m - 0.45)));
            let pts = vec![g.left_top(), g.right_top(), g.right_bottom(), g.left_bottom(), g.left_top()];
            rp.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, c), 5.0, 3.0));
            if g.width() > 30.0 {
                rp.text(g.left_center() + Vec2::new(3.0, 0.0), Align2::LEFT_CENTER, t("voz"), FontId::proportional(10.0), c);
            }
        }
    }

    pub(super) fn pitch_zoom_bar(&mut self, ui: &mut egui::Ui) {
        ui.label(t("Alto"));
        let before = self.view.px_per_semi;
        let mut h = before;
        ui.add(egui::Slider::new(&mut h, 4.0..=60.0).logarithmic(true).show_value(false))
            .on_hover_text(t("Altura de cada nota en el mapa (también Ctrl + Mayús + rueda del ratón)"));
        if (h - before).abs() > 0.01 {
            // keep the middle row where it is
            let mid = self.view.pitch_top - self.roll_h / before / 2.0;
            self.view.px_per_semi = h;
            self.view.pitch_top = mid + self.roll_h / h / 2.0;
        }
        if ui.button(t("↕ Notas usadas")).on_hover_text(t("Agranda el mapa para que ocupe solo los tonos que usa la canción")).clicked() {
            self.vfit = Some(true);
        }
        if ui.button(t("↕ Todo el mapa")).on_hover_text(t("Muestra todos los tonos, de Do2 a Do7")).clicked() {
            self.vfit = Some(false);
        }
        let (icon, tip) = if self.split_view { ("▭", t("Volver a una sola vista del mapa")) } else { ("⊟", t("Dividir el mapa en dos vistas (arriba y abajo), cada una con su sitio y su zoom: para ver a la vez dos partes de la canción")) };
        if ui.selectable_label(self.split_view, icon).on_hover_text(tip).clicked() {
            self.toggle_split_view();
        }
        if self.split_view {
            let k = self.drawing_pane.min(1) as usize;
            let tip = if self.view_pins[k] { t("Vista fija: no sigue la reproducción ni salta a otras partes. Pulsa para soltarla") } else { t("Fijar esta vista: se queda quieta aunque reproduzcas o saltes a otra parte (los saltos van a la otra vista)") };
            if ui.selectable_label(self.view_pins[k], "📌").on_hover_text(tip).clicked() {
                self.view_pins[k] = !self.view_pins[k];
                if !self.view_pins[k] {
                    self.follow_hold = false;
                }
            }
        }
    }

    /// Show two places of the song at once: `a` in the top view and `b` in the bottom one (the
    /// map is split if it wasn't). Used after a clone, to compare the original and the copy.
    pub(super) fn show_two_places(&mut self, a: i32, b: i32) {
        if !self.split_view {
            self.split_view = true;
            self.view2 = self.view;
        }
        self.view.scroll_beat = a as f64 - 6.0;
        self.view2.scroll_beat = b as f64 - 6.0;
        self.view2.px_per_beat = self.view.px_per_beat;
        self.view2.px_per_semi = self.view.px_per_semi;
        self.view2.pitch_top = self.view.pitch_top;
        // the original stays; jumps (a line of the box…) and the playback move the copy
        self.view_pins = [true, false];
        self.last_view1 = Some(self.view);
    }

    /// Take the map to beat `b` (a little before it): with the map split, the view last clicked
    /// goes there, even if it is pinned (you chose it).
    pub(super) fn map_go_to(&mut self, b: i32) {
        if self.split_view && self.last_pane == 1 {
            self.view2.scroll_beat = b as f64 - 60.0 / self.view2.px_per_beat.max(0.01) as f64;
        } else {
            self.view.scroll_beat = b as f64 - 60.0 / self.view.px_per_beat.max(0.01) as f64;
            if self.split_view {
                // chosen by hand: a pinned top view goes too
                self.last_view1 = Some(self.view);
            }
        }
    }

    /// Turn the two views of the map on or off. The bottom one starts where the top one is.
    pub(super) fn toggle_split_view(&mut self) {
        self.split_view = !self.split_view;
        if self.split_view {
            self.view2 = self.view;
            self.last_view1 = None;
            self.status = t("Mapa en dos vistas: cada una se mueve y se amplía por su cuenta. Con 📌 una vista se queda quieta: ni sigue la reproducción ni salta (los saltos van a la otra). Arrastra la raya del medio para cambiar su tamaño.").into();
        }
    }

    /// The map, or the map in two views (top and bottom): the same song, each view with its own
    /// place and zoom, to look at two parts at once (a chorus and its repeat…). Only the top one
    /// follows the playback.
    pub(super) fn editor_panes(&mut self, ui: &mut egui::Ui) {
        self.map_hover_beat = None;
        if !self.split_view {
            self.drawing_pane = 0;
            self.last_view1 = None;
            self.editor(ui);
            return;
        }
        let r = ui.available_rect_before_wrap();
        let gap = 7.0;
        let usable = (r.height() - gap).max(10.0);
        let h = (usable * self.split_frac).clamp(60.0_f32.min(usable / 2.0), (usable - 60.0).max(usable / 2.0));
        let top = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.min.y + h));
        let bottom = Rect::from_min_max(Pos2::new(r.min.x, top.max.y + gap), r.max);
        let divider = Rect::from_min_max(Pos2::new(r.min.x, top.max.y), Pos2::new(r.max.x, bottom.min.y));
        let fit = self.fit_pending;
        // something outside the map moved it (a jump to a note, a line of the box…): a pinned
        // top view stays, and the jump goes to the bottom one if that one is free
        if let Some(last) = self.last_view1 {
            if self.view != last && self.view_pins[0] {
                let moved = self.view;
                self.view = last;
                if !self.view_pins[1] {
                    self.view2.scroll_beat = moved.scroll_beat;
                    if (moved.pitch_top - last.pitch_top).abs() > 0.01 {
                        self.view2.pitch_top = moved.pitch_top;
                    }
                }
            }
        }
        let follow = self.follow;
        if self.view_pins[0] {
            self.follow = 0;
        }
        self.drawing_pane = 0;
        ui.scope_builder(egui::UiBuilder::new().max_rect(top), |ui| self.editor(ui));
        self.follow = follow;
        self.last_view1 = Some(self.view);
        // the bottom view: its own place, zoom and «fit» buttons; it doesn't follow the playback
        std::mem::swap(&mut self.view, &mut self.view2);
        std::mem::swap(&mut self.vfit, &mut self.vfit2);
        self.fit_pending = fit || self.fit_pending;
        if self.view_pins[1] {
            self.follow = 0;
        }
        let roll_h = self.roll_h;
        self.drawing_pane = 1;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bottom), |ui| self.editor(ui));
        self.drawing_pane = 0;
        self.follow = follow;
        self.roll_h = roll_h;
        std::mem::swap(&mut self.vfit, &mut self.vfit2);
        std::mem::swap(&mut self.view, &mut self.view2);
        // the line between them: drag it to give one view more room
        let d = ui.interact(divider, ui.id().with("split_divider"), Sense::drag());
        if d.dragged() {
            self.split_frac = ((self.split_frac * usable + d.drag_delta().y) / usable).clamp(0.2, 0.8);
        }
        if d.hovered() || d.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        // the view last clicked (where a line of the lyrics box takes you): a thin line on its edge
        let active = if self.last_pane == 1 { bottom } else { top };
        ui.painter().rect_stroke(active.shrink(1.0), 0.0, Stroke::new(1.5_f32, self.th.accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
        let c = if d.hovered() || d.dragged() { self.th.accent } else { self.th.dim.gamma_multiply(0.6) };
        ui.painter().rect_filled(divider, 0.0, self.th.panel);
        ui.painter().rect_filled(Rect::from_center_size(divider.center(), Vec2::new(60.0, 3.0)), 1.5, c);
        ui.allocate_rect(r, Sense::hover());
    }

    pub(super) fn editor(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let full = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(full, Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
            self.last_pane = self.drawing_pane;
        }
        let painter = ui.painter_at(full);
        let keys_w = 46.0;
        let ruler_h = 20.0;
        let wave_h = 64.0;
        let ruler = Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + ruler_h));
        let wave = Rect::from_min_max(Pos2::new(full.min.x, ruler.max.y), Pos2::new(full.max.x, ruler.max.y + wave_h));
        let roll = Rect::from_min_max(Pos2::new(full.min.x, wave.max.y), full.max);
        let x0 = full.min.x + keys_w;
        self.roll_h = roll.height();

        if self.fit_pending && roll.height() > 50.0 {
            self.fit_pending = false;
            if !self.song.notes.is_empty() {
                let lo = self.song.notes.iter().map(|n| n.pitch + 60).min().unwrap() as f32;
                let hi = self.song.notes.iter().map(|n| n.pitch + 60).max().unwrap() as f32;
                let first = self.song.notes.iter().map(|n| n.start).min().unwrap() as f64;
                let last = self.song.notes.iter().map(super::super::song::Note::end).max().unwrap() as f64;
                self.fit_pitch_rows(lo, hi, roll.height());
                let w = (full.max.x - x0) as f64;
                let span = (last - first + 8.0).max(32.0);
                // fine grids (#BPM ×4, ×8) have many more beats: let the whole song fit anyway
                self.view.px_per_beat = ((w / span) as f32).clamp(MIN_PX_PER_BEAT, 30.0);
                self.view.scroll_beat = first - 4.0;
            }
        }

        if let Some(used) = self.vfit.take() {
            if roll.height() > 50.0 {
                if used {
                    match (self.song.notes.iter().map(|n| n.pitch + 60).min(), self.song.notes.iter().map(|n| n.pitch + 60).max()) {
                        (Some(lo), Some(hi)) => self.fit_pitch_rows(lo as f32, hi as f32, roll.height()),
                        _ => self.status = t("No hay notas a las que ajustar").into(),
                    }
                } else {
                    // the whole map: C2 to C7, every note a voice can sing
                    self.view.px_per_semi = roll.height() / 61.0;
                    self.view.pitch_top = 96.5;
                }
            }
        }

        let v = self.view;
        let bx = |b: f64| x0 + ((b - v.scroll_beat) as f32) * v.px_per_beat;
        let xb = |x: f32| v.scroll_beat + ((x - x0) / v.px_per_beat) as f64;
        let my = |m: f32| roll.min.y + (v.pitch_top - m) * v.px_per_semi;
        let ym = |y: f32| v.pitch_top - (y - roll.min.y) / v.px_per_semi;
        let vis_b0 = xb(x0);
        let vis_b1 = xb(full.max.x);

        // ---- rows and piano keys
        painter.rect_filled(full, 0.0, th.bg);
        let m_lo = ym(roll.max.y).floor() as i32 - 1;
        let m_hi = ym(roll.min.y).ceil() as i32 + 1;
        for m in m_lo..=m_hi {
            let y0 = my(m as f32 + 0.5);
            let y1 = my(m as f32 - 0.5);
            let r = Rect::from_min_max(Pos2::new(x0, y0.max(roll.min.y)), Pos2::new(full.max.x, y1.min(roll.max.y)));
            if r.height() <= 0.0 {
                continue;
            }
            let black = matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            painter.rect_filled(r, 0.0, if black { th.roll_black } else { th.roll_white });
            if m.rem_euclid(12) == 0 {
                painter.line_segment([Pos2::new(x0, y1), Pos2::new(full.max.x, y1)], Stroke::new(1.0_f32, th.grid[2]));
            }
            let kr = Rect::from_min_max(Pos2::new(full.min.x, y0.max(roll.min.y)), Pos2::new(x0 - 1.0, y1.min(roll.max.y)));
            painter.rect_filled(kr, 0.0, if black { th.key_black } else { th.key_white });
            if v.px_per_semi >= 6.0 && (m.rem_euclid(12) == 0 || v.px_per_semi >= 14.0) {
                painter.text(
                    Pos2::new(full.min.x + 3.0, (y0 + y1) / 2.0),
                    Align2::LEFT_CENTER,
                    song::midi_name(m),
                    FontId::proportional((v.px_per_semi * 0.7).min(11.0)),
                    if black { Color32::from_gray(200) } else { Color32::from_gray(40) },
                );
            }
        }

        // ---- beat grid
        let step: i64 = if v.px_per_beat >= 8.0 {
            1
        } else if v.px_per_beat >= 2.5 {
            4
        } else if v.px_per_beat >= 0.6 {
            16
        } else {
            64
        };
        let label_every: i64 = if v.px_per_beat >= 6.0 {
            16
        } else if v.px_per_beat >= 2.0 {
            64
        } else if v.px_per_beat >= 0.8 {
            128
        } else {
            512
        };
        let mut b = (vis_b0.floor() as i64).div_euclid(step) * step;
        while (b as f64) <= vis_b1 {
            let x = bx(b as f64);
            if x >= x0 {
                let c = if b % 16 == 0 {
                    th.grid[2]
                } else if b % 4 == 0 {
                    th.grid[1]
                } else {
                    th.grid[0]
                };
                painter.line_segment([Pos2::new(x, ruler.max.y), Pos2::new(x, full.max.y)], Stroke::new(1.0_f32, c));
                if b % label_every == 0 {
                    painter.text(Pos2::new(x + 2.0, ruler.center().y), Align2::LEFT_CENTER, format!("{b}"), FontId::monospace(10.0), th.dim);
                }
            }
            b += step;
        }
        painter.rect_filled(Rect::from_min_max(full.min, Pos2::new(x0, wave.max.y)), 0.0, th.header_bg);
        painter.text(Pos2::new(full.min.x + 4.0, ruler.center().y), Align2::LEFT_CENTER, t("pulso"), FontId::proportional(10.0), th.dim);
        painter.text(Pos2::new(full.min.x + 4.0, wave.center().y), Align2::LEFT_CENTER, t("onda"), FontId::proportional(10.0), th.dim);

        // ---- waveform
        painter.rect_filled(Rect::from_min_max(Pos2::new(x0, wave.min.y), wave.max), 0.0, th.wave_bg);
        let wave_src = if self.listen_vocal { self.vocal.as_ref().or(self.audio.as_ref()) } else { self.audio.as_ref() };
        if let Some(a) = wave_src {
            let cy = wave.center().y;
            let hh = wave.height() * 0.45;
            let mut shapes = vec![];
            let mut x = x0;
            while x < full.max.x {
                let t0 = self.song.beat_to_sec(xb(x));
                let t1 = self.song.beat_to_sec(xb(x + 1.0));
                if t1 > 0.0 && t0 < a.duration() {
                    let p0 = ((t0.max(0.0) * a.sr as f64) as usize) / a.peak_block;
                    let p1 = ((((t1.max(0.0) * a.sr as f64) as usize) / a.peak_block).max(p0 + 1)).min(a.peaks.len());
                    let mut lo = 0.0f32;
                    let mut hi = 0.0f32;
                    for &(pl, ph) in a.peaks.get(p0..p1).unwrap_or(&[]) {
                        lo = lo.min(pl);
                        hi = hi.max(ph);
                    }
                    shapes.push(egui::Shape::line_segment(
                        [Pos2::new(x, cy - hi * hh), Pos2::new(x, cy - lo * hh + 0.5)],
                        Stroke::new(1.0_f32, th.wave),
                    ));
                }
                x += 1.0;
            }
            painter.extend(shapes);
        } else {
            painter.text(wave.center(), Align2::CENTER_CENTER, t("Sin audio — abre un archivo para ver la onda"), FontId::proportional(12.0), th.dim);
        }
        let gx = bx(0.0);
        if gx >= x0 {
            let green = Color32::from_rgb(90, 220, 120);
            painter.line_segment([Pos2::new(gx, ruler.min.y), Pos2::new(gx, full.max.y)], Stroke::new(1.5_f32, green));
            painter.text(Pos2::new(gx + 3.0, wave.min.y + 8.0), Align2::LEFT_CENTER, "GAP", FontId::proportional(10.0), green);
        }

        {
            let song = &self.song;
            let area = Rect::from_min_max(Pos2::new(x0, ruler.min.y), full.max);
            self.draw_start_end(&ui.painter_at(area), area, |s| bx(song.sec_to_beat(s)));
            self.draw_loop(&ui.painter_at(area), area, |s| bx(song.sec_to_beat(s)));
            let wave_area = Rect::from_min_max(Pos2::new(x0, wave.min.y), wave.max);
            self.draw_whisper_words(&ui.painter_at(wave_area), wave_area, |s| bx(song.sec_to_beat(s)));
        }
        let roll_clip = Rect::from_min_max(Pos2::new(x0, roll.min.y), roll.max);
        let rp = ui.painter_at(roll_clip);

        // ---- detected pitch curve
        if let Some(track) = self.pitch_track() {
            let t0 = self.song.beat_to_sec(vis_b0);
            let t1 = self.song.beat_to_sec(vis_b1);
            let f0 = (((t0 - analysis::FRAME_OFFSET_S) / analysis::HOP_S).max(0.0)) as usize;
            let f1 = ((((t1 - analysis::FRAME_OFFSET_S) / analysis::HOP_S).max(0.0)) as usize + 1).min(track.midi.len());
            let px_per_frame = analysis::HOP_S as f32 / self.song.beat_secs() as f32 * v.px_per_beat;
            let stride = ((1.0 / px_per_frame.max(1e-3)) as usize).max(1);
            let mut prev: Option<Pos2> = None;
            let mut shapes = vec![];
            let mut f = f0;
            while f < f1 {
                let m = track.midi[f];
                if m.is_nan() {
                    prev = None;
                } else {
                    let t = analysis::frame_time(f);
                    let p = Pos2::new(bx(self.song.sec_to_beat(t)), my(m));
                    if let Some(q) = prev {
                        if (q.y - p.y).abs() < v.px_per_semi * 3.0 {
                            shapes.push(egui::Shape::line_segment([q, p], Stroke::new(2.0_f32, PITCH_CURVE.linear_multiply(0.8))));
                        }
                    }
                    prev = Some(p);
                }
                f += stride;
            }
            rp.extend(shapes);
        }

        // ---- instruments («fantasma»): the tone of each separated instrument, faint
        if let Some(g) = self.inst_ghosts_here().filter(|g| g.show) {
            let t0 = self.song.beat_to_sec(vis_b0);
            let t1 = self.song.beat_to_sec(vis_b1);
            let px_per_frame = analysis::HOP_S as f32 / self.song.beat_secs() as f32 * v.px_per_beat;
            let stride = ((1.0 / px_per_frame.max(1e-3)) as usize).max(1);
            let mut shapes = vec![];
            for tr in g.tracks.iter().filter(|t| t.visible) {
                let track = &tr.track;
                let col = insttracks::color_of(&tr.name).gamma_multiply(g.opacity);
                let f0 = (((t0 - analysis::FRAME_OFFSET_S) / analysis::HOP_S).max(0.0)) as usize;
                let f1 = ((((t1 - analysis::FRAME_OFFSET_S) / analysis::HOP_S).max(0.0)) as usize + 1).min(track.midi.len());
                let mut prev: Option<Pos2> = None;
                let mut f = f0;
                while f < f1 {
                    let m = track.midi[f];
                    if m.is_nan() {
                        prev = None;
                    } else {
                        let p = Pos2::new(bx(self.song.sec_to_beat(analysis::frame_time(f))), my(m));
                        if let Some(q) = prev {
                            if (q.y - p.y).abs() < v.px_per_semi * 3.0 {
                                shapes.push(egui::Shape::line_segment([q, p], Stroke::new(1.5_f32, col)));
                            }
                        }
                        prev = Some(p);
                    }
                    f += stride;
                }
            }
            rp.extend(shapes);
        }

        // ---- ghost: another .txt to compare with, under the real notes
        if let Some(g) = self.ghost.as_ref().filter(|g| g.visible) {
            let a = g.opacity;
            let fill = ghost::GHOST.gamma_multiply(0.22 * a);
            let stroke = Stroke::new(1.5_f32, ghost::GHOST.gamma_multiply(a));
            let font = FontId::proportional((self.map_text_size * 0.9).max(8.0));
            for (s0, s1, m, text) in g.notes_secs() {
                let b0 = self.song.sec_to_beat(s0);
                let b1 = self.song.sec_to_beat(s1);
                if b1 < vis_b0 || b0 > vis_b1 {
                    continue;
                }
                let mf = m as f32;
                let r = Rect::from_min_max(Pos2::new(bx(b0) + 0.5, my(mf + 0.4)), Pos2::new((bx(b1) - 0.5).max(bx(b0) + 2.0), my(mf - 0.4)));
                rp.rect(r, 4.0, fill, stroke, StrokeKind::Inside);
                let tx = text.trim();
                if g.show_text && !tx.is_empty() && r.width() > 8.0 {
                    rp.text(Pos2::new(r.min.x + 1.0, r.max.y + 1.0), Align2::LEFT_TOP, tx, font.clone(), ghost::GHOST.gamma_multiply(a * 0.9));
                }
            }
        }

        // ---- notes
        let mut note_rects: Vec<(usize, Rect)> = vec![];
        // the syllable written above each note: it can be dragged to another note
        let mut label_rects: Vec<(usize, Rect)> = vec![];
        let silent = self.silent_set();
        let doubts: std::collections::HashSet<usize> = self.doubtful_notes().into_iter().map(|d| d.0).collect();
        let to_clean = if self.cleanup.show { self.cleanup_plan().touched() } else { Default::default() };
        for (i, n) in self.song.notes.iter().enumerate() {
            if (n.end() as f64) < vis_b0 || (n.start as f64) > vis_b1 {
                continue;
            }
            let other = self.song.duet && n.player != self.active_player;
            let m = (n.pitch + 60) as f32;
            let r = Rect::from_min_max(
                Pos2::new(bx(n.start as f64) + 0.5, my(m + 0.45)),
                Pos2::new((bx(n.end() as f64) - 0.5).max(bx(n.start as f64) + 2.0), my(m - 0.45)),
            );
            let mut c = note_color(n);
            if other {
                c = c.linear_multiply(0.3);
            }
            let sel = self.selected.contains(&i);
            let stroke = if sel { Stroke::new(2.0_f32, th.text) } else { Stroke::new(1.0_f32, c.linear_multiply(0.5)) };
            rp.rect(r, 4.0, c, stroke, StrokeKind::Inside);
            // how much of the note each player hit: a thin bar per player along the bottom
            if self.has_sung() {
                let n_s = self.players();
                for k in 0..n_s {
                    if let Some(h) = self.note_hit_by(k, i) {
                        let y1 = r.max.y - 3.0 * (n_s - 1 - k) as f32;
                        let hr = Rect::from_min_max(Pos2::new(r.min.x, y1 - 3.0), Pos2::new(r.min.x + r.width() * h, y1));
                        rp.rect_filled(hr, 1.0, self.sung_color(k, true));
                    }
                }
            }
            if self.pitch_colors && !other {
                if let Some(mt) = self.note_match(i) {
                    self.draw_match(&rp, r, mt, sel, n.pitch, &my);
                }
            }
            if silent.contains(&i) && !other {
                // the voice doesn't sing here: probably a false note
                rp.rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(225, 35, 35, 200));
                rp.rect_stroke(r.expand(1.5), 5.0, Stroke::new(2.0_f32, Color32::from_rgb(235, 50, 50)), StrokeKind::Outside);
            }
            if to_clean.contains(&i) {
                rp.rect_stroke(r.expand(3.0), 5.0, Stroke::new(2.5_f32, Color32::from_rgb(200, 90, 255)), StrokeKind::Outside);
            }
            if doubts.contains(&i) && !sel {
                rp.rect_stroke(r.expand(1.5), 5.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 150, 40)), StrokeKind::Outside);
            }
            let t = n.text.trim();
            if !t.is_empty() && r.width() > 8.0 {
                let (txt, col) = if t == "~" { ("~", th.dim) } else { (t, if other { th.dim } else { th.note_text }) };
                let tr = rp.text(Pos2::new(r.min.x + 1.0, r.min.y - 1.0), Align2::LEFT_BOTTOM, txt, FontId::proportional(self.map_text_size), col);
                if !other && t != "~" {
                    label_rects.push((i, tr.expand(1.0)));
                }
                if self.spell.underline && t != "~" && self.spell.flagged.contains(&i) {
                    self.spell_underline(&rp, tr.min.x, tr.max.y - 1.0, tr.width());
                }
            }
            if n.line_break_after {
                let lx = bx(n.end() as f64) + 2.0;
                let mut y = roll.min.y;
                while y < roll.max.y {
                    rp.line_segment([Pos2::new(lx, y), Pos2::new(lx, (y + 6.0).min(roll.max.y))], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 90, 90, 130)));
                    y += 11.0;
                }
            }
            if !other {
                note_rects.push((i, r));
            }
        }

        // ---- what each player sang with their microphone, in their colour
        let t0 = self.song.beat_to_sec(vis_b0);
        let t1 = self.song.beat_to_sec(vis_b1);
        for (k, singer) in self.singers.iter().enumerate().take(self.players()) {
            if singer.sing.is_empty() {
                continue;
            }
            let a = singer.sing.partition_point(|x| x.0 < t0);
            let b = singer.sing.partition_point(|x| x.0 < t1);
            // in tune: thick line in the player's colour; off key: thin and paler; where there is no
            // note of theirs: dotted. With one player: green / red / grey as always.
            let many = self.players() > 1;
            let mut prev: Option<(Pos2, f32)> = None;
            let mut last: Option<Pos2> = None;
            let mut shapes = vec![];
            for &(t, m) in &singer.sing[a..b] {
                let beat = self.song.sec_to_beat(t);
                let near = self.song.notes.iter().find(|n| self.sings_note(k, n) && (n.start as f64) <= beat && (n.end() as f64) > beat);
                let (y, col, w) = match near {
                    Some(n) => {
                        let shown = Self::sung_display(m, n.pitch + 60);
                        let ok = (shown - (n.pitch + 60) as f32).abs() <= self.sing_tol();
                        (my(shown), self.sung_color(k, ok), if ok { 3.5 } else { 1.5 })
                    }
                    None => (my(m), if many { singer.col().gamma_multiply(0.5) } else { th.dim }, 0.0),
                };
                let p = Pos2::new(bx(beat), y);
                if w == 0.0 {
                    // dotted: one dot every few readings
                    if prev.map(|(q, _)| (p.x - q.x).abs() >= 4.0 || (p.y - q.y).abs() > 3.0).unwrap_or(true) {
                        shapes.push(egui::Shape::circle_filled(p, 1.5, col));
                        prev = Some((p, 0.0));
                    }
                } else {
                    match prev {
                        Some((q, qw)) if qw > 0.0 && (q.y - p.y).abs() < v.px_per_semi * 2.5 && (p.x - q.x).abs() < 12.0 => {
                            shapes.push(egui::Shape::line_segment([q, p], Stroke::new(w, col)));
                        }
                        _ => shapes.push(egui::Shape::circle_filled(p, w * 0.6, col)),
                    }
                    prev = Some((p, w));
                }
                last = Some(p);
            }
            rp.extend(shapes);
            // with several players: their name at the end of their line, so each one knows theirs
            if many {
                if let Some(p) = last {
                    rp.text(p + Vec2::new(6.0, -2.0), Align2::LEFT_BOTTOM, &singer.name, FontId::proportional(11.0), singer.col());
                }
            }
        }

        // ---- playhead
        let pos = self.player.position();
        let pb = self.song.sec_to_beat(pos);
        let px = bx(pb);
        if px >= x0 && px <= full.max.x {
            painter.line_segment([Pos2::new(px, ruler.min.y), Pos2::new(px, full.max.y)], Stroke::new(2.0_f32, th.accent));
            // live comparison: the note under the cursor against what the voice sings right now
            if let Some((text, c)) = self.live_compare(pos) {
                let g = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::BLACK);
                let mut at = Pos2::new(px + 6.0, roll.max.y - g.size().y - 10.0);
                if at.x + g.size().x + 8.0 > full.max.x {
                    at.x = px - g.size().x - 14.0;
                }
                let br = Rect::from_min_size(at, g.size() + Vec2::new(8.0, 4.0));
                painter.rect_filled(br, 4.0, c);
                painter.galley(at + Vec2::new(4.0, 2.0), g, Color32::BLACK);
            }
        }
        if self.player.playing && self.follow > 0 && !self.follow_hold {
            let w = ((full.max.x - x0) / v.px_per_beat) as f64;
            if self.follow == 2 {
                // continuous: the cursor stays at 20 % and the map slides, so you see what's coming
                self.view.scroll_beat = pb - w * 0.2;
            } else if px > full.max.x - 60.0 || px < x0 {
                self.view.scroll_beat = pb - w * 0.15;
            }
        }
        if let Some(t0) = self.tap_start {
            let r = Rect::from_min_max(Pos2::new(bx(self.song.sec_to_beat(t0)), roll.min.y), Pos2::new(px, roll.max.y));
            rp.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 200, 40, 40));
        }

        if self.song.notes.is_empty() {
            painter.text(
                roll.center(),
                Align2::CENTER_CENTER,
                if self.busy() { t("Analizando…") } else { t("Abre un audio y pulsa «Analizar audio» para generar las notas") },
                FontId::proportional(16.0),
                th.dim,
            );
        }

        // ---- notes on top of each other (of the same singer): a red band where they meet, and
        // a note to go to them or fix them all
        let overlaps = self.overlapping_pairs();
        for &(a, b) in &overlaps {
            let (na, nb) = (&self.song.notes[a], &self.song.notes[b]);
            let (s0, s1) = (nb.start as f64, na.end().min(nb.end()) as f64);
            if s1 < vis_b0 || s0 > vis_b1 {
                continue;
            }
            let r = Rect::from_min_max(Pos2::new(bx(s0), roll.min.y), Pos2::new(bx(s1).max(bx(s0) + 3.0), roll.max.y));
            rp.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(235, 50, 50, 45));
            rp.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.max.x, r.min.y + 5.0)), 0.0, Color32::from_rgb(235, 50, 50));
        }
        let mut go_overlap = false;
        let mut fix_all = false;
        if !overlaps.is_empty() {
            let at = Pos2::new(x0 + 8.0, roll.min.y + 10.0);
            let b1 = egui::Button::new(egui::RichText::new(tf("⚠ Notas montadas: {} · ir a la siguiente", &[overlaps.len().to_string()])).color(Color32::WHITE)).fill(Color32::from_rgb(190, 40, 40));
            let r1 = ui.put(Rect::from_min_size(at, Vec2::new(250.0, 22.0)), b1).on_hover_text(t("Dos notas del mismo cantante suenan a la vez (zona roja). En el juego no tiene sentido: selecciona las dos y arrastra el borde entre ellas para repartir el tiempo, o arréglalas todas."));
            go_overlap = r1.clicked();
            fix_all = ui.put(Rect::from_min_size(Pos2::new(r1.rect.max.x + 6.0, at.y), Vec2::new(110.0, 22.0)), egui::Button::new(t("Arreglar todas"))).on_hover_text(t("La primera nota acaba donde empieza la siguiente (Ctrl+Z lo deshace)")).clicked();
        }

        // ---- interaction
        let hover = resp.hover_pos();
        if let Some(h) = hover.filter(|h| h.x >= x0 && h.y >= ruler.min.y) {
            self.map_hover_beat = Some(xb(h.x));
        }
        let hit = |p: Pos2| -> Option<(usize, DragMode)> {
            if p.y < roll.min.y || p.x < x0 {
                return None;
            }
            for (i, r) in note_rects.iter().rev() {
                if r.expand2(Vec2::new(4.0, 1.0)).contains(p) {
                    // the outer quarter of the note (4 to 12 px, at most a third) grabs its edge
                    let edge = (r.width() / 4.0).clamp(4.0, 12.0).min(r.width() / 3.0);
                    let mode = if p.x >= r.max.x - edge {
                        DragMode::ResizeR
                    } else if p.x <= r.min.x + edge {
                        DragMode::ResizeL
                    } else {
                        DragMode::Move
                    };
                    return Some((*i, mode));
                }
            }
            None
        };
        if let Some(h) = hover {
            if let Some((i, mode)) = hit(h) {
                // a red note: why, and what to do
                if silent.contains(&i) && self.drag.is_none() {
                    if let Some(why) = self.silent_reason(i) {
                        resp.clone().on_hover_ui_at_pointer(|ui| {
                            ui.set_max_width(340.0);
                            ui.label(RichText::new(t("🔴 Nota sin voz")).strong().color(Color32::from_rgb(235, 80, 80)));
                            ui.label(why);
                        });
                    }
                }
                ui.ctx().set_cursor_icon(match mode {
                    DragMode::ResizeL | DragMode::ResizeR => egui::CursorIcon::ResizeHorizontal,
                    _ => egui::CursorIcon::Grab,
                });
                // the edge under the pointer lights up: dragging it makes the note longer or shorter
                if self.drag.is_none() && matches!(mode, DragMode::ResizeL | DragMode::ResizeR) {
                    if let Some((_, r)) = note_rects.iter().find(|x| x.0 == i) {
                        let x = if mode == DragMode::ResizeR { r.max.x - 1.5 } else { r.min.x + 1.5 };
                        painter.line_segment([Pos2::new(x, r.min.y - 3.0), Pos2::new(x, r.max.y + 3.0)], Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(255, 214, 10, 200)));
                    }
                }
            } else if h.y < wave.max.y {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if h.y >= roll.min.y && h.x >= x0 {
                let m = ym(h.y).round() as i32;
                let b = xb(h.x).floor();
                painter.text(
                    Pos2::new(full.max.x - 6.0, roll.min.y + 4.0),
                    Align2::RIGHT_TOP,
                    tf("{} · pulso {}", &[(song::midi_name(m)), (b).to_string()]),
                    FontId::monospace(11.0),
                    th.dim,
                );
            }
            let (scroll, zoom, alt) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.alt));
            let shift = ui.input(|i| i.modifiers.shift);
            if zoom != 1.0 && shift {
                // vertical zoom around the pointer
                let anchor = ym(h.y);
                self.view.px_per_semi = (self.view.px_per_semi * zoom).clamp(4.0, 60.0);
                self.view.pitch_top = anchor + (h.y - roll.min.y) / self.view.px_per_semi;
            } else if zoom != 1.0 {
                if self.player.playing {
                    self.follow_hold = true;
                }
                let anchor = xb(h.x);
                self.view.px_per_beat = (self.view.px_per_beat * zoom).clamp(MIN_PX_PER_BEAT, 120.0);
                self.view.scroll_beat = anchor - ((h.x - x0) / self.view.px_per_beat) as f64;
            } else if alt {
                self.view.pitch_top += (scroll.y + scroll.x) / self.view.px_per_semi;
            } else if scroll != Vec2::ZERO {
                // scrolling by hand while it plays: leave the view where the person put it
                if self.player.playing {
                    self.follow_hold = true;
                }
                self.view.scroll_beat -= ((scroll.y + scroll.x) / self.view.px_per_beat) as f64;
            }
        }
        // ghost in «move» mode: dragging on the map moves the ghost, not the notes
        let mut ghost_grab = false;
        if self.ghost.as_ref().is_some_and(|g| g.move_mode && g.visible) {
            let on_roll = |p: &Pos2| p.y >= roll.min.y && p.x >= x0;
            if hover.is_some_and(|h| on_roll(&h)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            }
            let bs = self.song.beat_secs();
            let start = if resp.drag_started() { resp.interact_pointer_pos().filter(on_roll) } else { None };
            let pointer = resp.interact_pointer_pos();
            if let Some(g) = &mut self.ghost {
                if let Some(p) = start {
                    g.drag = Some((xb(p.x), ym(p.y), g.shift_s, g.shift_semi));
                }
                if let (Some((ob, om, s0, k0)), Some(p)) = (g.drag, pointer) {
                    g.shift_s = ((s0 + (xb(p.x) - ob) * bs) * 1000.0).round() / 1000.0;
                    g.shift_semi = k0 + (ym(p.y) - om).round() as i32;
                    ghost_grab = true;
                }
                if resp.drag_stopped() && g.drag.take().is_some() {
                    ghost_grab = true;
                }
            }
        }
        // brush eraser: notes under the pointer disappear while the mouse button is held
        if self.brush {
            if let Some(h) = hover.filter(|h| h.y >= roll.min.y && h.x >= x0) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                self.brush_cursor(&painter, h);
            }
            let held = resp.dragged() || resp.drag_started() || resp.clicked();
            if let Some(p) = resp.interact_pointer_pos().filter(|p| p.y >= roll.min.y && p.x >= x0) {
                if held {
                    self.brush_erase(p, &note_rects);
                }
                return;
            }
        }
        // Shift or Ctrl (Cmd on Mac): add notes to the selection / take them out
        let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command || i.modifiers.ctrl);
        let alt_held = ui.input(|i| i.modifiers.alt);
        let label_hit = |p: Pos2| -> Option<usize> { label_rects.iter().rev().find(|(_, r)| r.contains(p)).map(|x| x.0) };
        if resp.drag_started() && !ghost_grab {
            // where the button was pressed (the pointer has already moved a little by now)
            if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                let lyric_from = if alt_held { hit(p).map(|x| x.0) } else { None }.or_else(|| if hit(p).is_none() { label_hit(p) } else { None });
                if let Some(i) = lyric_from.filter(|&i| !self.song.notes[i].text.trim().is_empty() && !self.song.notes[i].is_hold()) {
                    self.selected = [i].into_iter().collect();
                    self.drag = Some(Drag { mode: DragMode::Lyric, origin: p, origin_beat: 0.0, origin_midi: 0.0, orig: vec![(i, self.song.notes[i].clone())], limits: vec![] });
                } else if alt_held && hit(p).is_none() && p.y >= wave.max.y && p.x >= x0 && !self.song.notes.is_empty() {
                    // Alt + drag on an empty place: push the notes from here on (Alt + Shift: the whole song)
                    self.push_undo();
                    let all = ui.input(|i| i.modifiers.shift);
                    let orig: Vec<(usize, Note)> = self.song.notes.iter().cloned().enumerate().collect();
                    let mode = if all { DragMode::RippleAll } else { DragMode::Ripple };
                    self.drag = Some(Drag { mode, origin: p, origin_beat: xb(p.x).floor(), origin_midi: self.song.gap as f32, orig, limits: vec![] });
                } else if p.y < wave.max.y {
                    self.drag = Some(Drag { mode: DragMode::Seek, origin: p, origin_beat: 0.0, origin_midi: 0.0, orig: vec![], limits: vec![] });
                } else if let Some((i, mode)) = hit(p) {
                    if !self.selected.contains(&i) {
                        if !shift {
                            self.selected.clear();
                        }
                        self.selected.insert(i);
                    }
                    self.push_undo();
                    let orig: Vec<(usize, Note)> = self.sel_vec().into_iter().map(|k| (k, self.song.notes[k].clone())).collect();
                    let limits = if matches!(mode, DragMode::ResizeL | DragMode::ResizeR) { orig.iter().map(|(k, _)| self.room_for(*k)).collect() } else { vec![] };
                    self.set_arrow_edge(match mode {
                        DragMode::ResizeR => Some(true),
                        DragMode::ResizeL => Some(false),
                        _ => None,
                    });
                    self.drag = Some(Drag { mode, origin: p, origin_beat: xb(p.x), origin_midi: ym(p.y), orig, limits });
                } else {
                    if !shift {
                        self.selected.clear();
                    }
                    self.drag = Some(Drag { mode: DragMode::Box, origin: p, origin_beat: xb(p.x), origin_midi: ym(p.y), orig: vec![], limits: vec![] });
                }
            }
        }
        if let (Some(d), Some(p)) = (&self.drag, resp.interact_pointer_pos()) {
            match d.mode {
                DragMode::Seek => {
                    let t = self.song.beat_to_sec(xb(p.x));
                    if !self.player.playing {
                        self.player.seek_paused(t.max(0.0));
                    }
                }
                DragMode::Box => {
                    // the corner it started at is held in the song (beat and tone), so the box
                    // keeps growing while the map moves
                    let r = Rect::from_two_pos(Pos2::new(bx(d.origin_beat), my(d.origin_midi)), p);
                    painter.rect(r.intersect(Rect::from_min_max(Pos2::new(x0, roll.min.y), roll.max)), 0.0, Color32::from_rgba_unmultiplied(255, 92, 141, 30), Stroke::new(1.0_f32, th.accent), StrokeKind::Inside);
                    // near an edge, the map moves by itself to reach notes out of sight
                    let edge = 36.0;
                    let speed = |inside: f32| ((edge - inside) / edge).clamp(0.0, 1.0) * 14.0;
                    let (mut dx, mut dy) = (0.0_f32, 0.0_f32);
                    if p.x < x0 + edge {
                        dx = -speed(p.x - x0);
                    } else if p.x > full.max.x - edge {
                        dx = speed(full.max.x - p.x);
                    }
                    if p.y < roll.min.y + edge {
                        dy = speed(p.y - roll.min.y);
                    } else if p.y > roll.max.y - edge {
                        dy = -speed(roll.max.y - p.y);
                    }
                    if dx != 0.0 || dy != 0.0 {
                        self.view.scroll_beat += (dx / self.view.px_per_beat) as f64;
                        self.view.pitch_top += dy / self.view.px_per_semi;
                        self.follow_hold = true;
                        ui.ctx().request_repaint();
                    }
                }
                DragMode::Ripple | DragMode::RippleAll => {
                    let all = matches!(d.mode, DragMode::RippleAll);
                    let from = d.origin_beat as i32;
                    let want = (xb(p.x) - d.origin_beat).round() as i32;
                    let text = if all {
                        // the whole song: the GAP moves, the notes keep their beats
                        let secs = self.song.beat_secs() * want as f64;
                        self.song.gap = (d.origin_midi as f64 + secs * 1000.0).round();
                        tf("⇔ Toda la canción: {} s", &[format!("{secs:+.2}")])
                    } else {
                        let before: Vec<Note> = d.orig.iter().map(|(_, n)| n.clone()).collect();
                        let db = ripple_limit(&before, from, want);
                        for (k, o) in &d.orig {
                            if let Some(n) = self.song.notes.get_mut(*k) {
                                n.start = if o.start >= from { o.start + db } else { o.start };
                            }
                        }
                        tf("⇔ Desde aquí hasta el final: {} pulsos", &[format!("{db:+}")])
                    };
                    // where it is pushed from, and how much
                    let x = if all { x0 } else { bx(d.origin_beat) };
                    let pts = [Pos2::new(x, roll.min.y), Pos2::new(x, full.max.y)];
                    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(2.0_f32, th.accent), 8.0, 5.0));
                    let g = painter.layout_no_wrap(text, FontId::proportional(13.0), Color32::BLACK);
                    let r = Rect::from_min_size(p + Vec2::new(14.0, 12.0), g.size() + Vec2::new(10.0, 6.0));
                    painter.rect_filled(r, 4.0, th.accent);
                    painter.galley(r.min + Vec2::new(5.0, 3.0), g, Color32::BLACK);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                DragMode::Lyric => {
                    // the syllable follows the pointer; the note it would land on is outlined
                    if let Some((_, o)) = d.orig.first() {
                        let target = hit(p).map(|x| x.0).or_else(|| label_hit(p));
                        if let Some(r) = target.and_then(|j| note_rects.iter().find(|x| x.0 == j)).map(|x| x.1) {
                            painter.rect_stroke(r.expand(3.0), 5.0, Stroke::new(2.5_f32, th.accent), StrokeKind::Outside);
                        }
                        let g = painter.layout_no_wrap(o.text.trim().to_string(), FontId::proportional(self.map_text_size + 3.0), Color32::BLACK);
                        let br = Rect::from_min_size(p + Vec2::new(10.0, -g.size().y - 8.0), g.size() + Vec2::new(8.0, 4.0));
                        painter.rect_filled(br, 4.0, th.accent);
                        painter.galley(br.min + Vec2::new(4.0, 2.0), g, Color32::BLACK);
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                }
                mode @ (DragMode::ResizeL | DragMode::ResizeR) if border_drag(&d.orig, mode, d.origin_beat).is_some() => {
                    // two notes together, grabbed by the edge between them: one grows, the other shrinks
                    let db = (xb(p.x) - d.origin_beat).round() as i32;
                    if let Some(((a, oa), (b, ob))) = border_drag(&d.orig, mode, d.origin_beat) {
                        let border = (oa.end().min(ob.start.max(oa.start + 1)) + db).clamp(oa.start + 1, ob.end() - 1);
                        let (a, b, oa_start, ob_end) = (a, b, oa.start, ob.end());
                        self.song.notes[a].len = border - oa_start;
                        self.song.notes[b].start = border;
                        self.song.notes[b].len = ob_end - border;
                    }
                }
                mode => {
                    let mut db = (xb(p.x) - d.origin_beat).round() as i32;
                    let mut dp = (ym(p.y) - d.origin_midi).round() as i32;
                    if matches!(mode, DragMode::Move) {
                        // Shift held while moving: straight along the stronger direction, with a guide line
                        let dv = p - d.origin;
                        let tip = |painter: &egui::Painter, text: &str, c: Color32| {
                            let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(12.0), Color32::BLACK);
                            let r = Rect::from_min_size(p + Vec2::new(14.0, 12.0), g.size() + Vec2::new(10.0, 6.0));
                            painter.rect_filled(r, 4.0, c);
                            painter.galley(r.min + Vec2::new(5.0, 3.0), g, Color32::BLACK);
                        };
                        if ui.input(|i| i.modifiers.shift) {
                            let guide = Stroke::new(1.5_f32, th.accent);
                            if dv.x.abs() >= dv.y.abs() {
                                dp = 0;
                                let pts = [Pos2::new(x0, d.origin.y), Pos2::new(full.max.x, d.origin.y)];
                                painter.extend(egui::Shape::dashed_line(&pts, guide, 8.0, 5.0));
                                tip(&painter, t("🔒 Solo en el tiempo (sin cambiar el tono)"), th.accent);
                            } else {
                                db = 0;
                                let pts = [Pos2::new(d.origin.x, roll.min.y), Pos2::new(d.origin.x, full.max.y)];
                                painter.extend(egui::Shape::dashed_line(&pts, guide, 8.0, 5.0));
                                tip(&painter, t("🔒 Solo el tono (sin moverlas en el tiempo)"), th.accent);
                            }
                        } else if dv.length() > 6.0 {
                            tip(&painter, t("Mantén Mayús para moverlas en línea recta"), Color32::from_gray(210));
                        }
                    }
                    for (j, (k, o)) in d.orig.iter().enumerate() {
                        // making it longer stops at the note beside it
                        let (lo, hi) = d.limits.get(j).copied().unwrap_or((i32::MIN, i32::MAX));
                        if let Some(n) = self.song.notes.get_mut(*k) {
                            match mode {
                                DragMode::Move => {
                                    n.start = o.start + db;
                                    n.pitch = o.pitch + dp;
                                }
                                DragMode::ResizeR => n.len = (o.len + db).max(1).min(hi.saturating_sub(o.start)),
                                DragMode::ResizeL => {
                                    let ns = (o.start + db).min(o.end() - 1).max(lo);
                                    n.start = ns;
                                    n.len = o.end() - ns;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        if go_overlap {
            self.go_to_next_overlap(&overlaps);
        }
        if fix_all {
            self.fix_overlaps();
        }
        if resp.drag_stopped() {
            if let Some(d) = self.drag.take() {
                match d.mode {
                    DragMode::Seek => {
                        if let Some(p) = resp.interact_pointer_pos().or(hover) {
                            let t = self.song.beat_to_sec(xb(p.x));
                            self.seek(t.max(0.0));
                        }
                    }
                    DragMode::Lyric => {
                        let to = resp.interact_pointer_pos().or(hover).and_then(|p| hit(p).map(|x| x.0).or_else(|| label_hit(p)));
                        if let (Some((from, _)), Some(to)) = (d.orig.first(), to) {
                            self.drop_syllable(*from, to);
                        }
                    }
                    DragMode::Ripple => {
                        let moved = d.orig.iter().any(|(k, o)| self.song.notes.get(*k).is_some_and(|n| n.start != o.start));
                        if moved {
                            self.resort_keep_selection();
                            self.dirty = true;
                            let db = d.orig.iter().find_map(|(k, o)| self.song.notes.get(*k).map(|n| n.start - o.start).filter(|x| *x != 0)).unwrap_or(0);
                            let n = d.orig.iter().filter(|(_, o)| o.start >= d.origin_beat as i32).count();
                            self.status = tf("{} notas movidas {} pulsos (desde aquí hasta el final)", &[n.to_string(), format!("{db:+}")]);
                        }
                    }
                    DragMode::RippleAll => {
                        if (self.song.gap - d.origin_midi as f64).abs() >= 1.0 {
                            self.dirty = true;
                            self.status = tf("Toda la canción movida: GAP {} ms", &[format!("{:.0}", self.song.gap)]);
                        }
                    }
                    DragMode::Box => {
                        if let Some(p) = resp.interact_pointer_pos().or(hover) {
                            // every note inside, also the ones that went out of sight
                            let (b0, b1) = (d.origin_beat.min(xb(p.x)), d.origin_beat.max(xb(p.x)));
                            let (m0, m1) = (d.origin_midi.min(ym(p.y)), d.origin_midi.max(ym(p.y)));
                            let pl = self.active_player;
                            let duet = self.song.duet;
                            for (i, n) in self.song.notes.iter().enumerate() {
                                let m = (n.pitch + 60) as f32;
                                if (!duet || n.player == pl) && (n.start as f64) < b1 && (n.end() as f64) > b0 && m + 0.45 > m0 && m - 0.45 < m1 {
                                    self.selected.insert(i);
                                }
                            }
                        }
                    }
                    _ => {
                        let changed = d.orig.iter().any(|(k, o)| self.song.notes.get(*k) != Some(o));
                        let repitched = d.orig.iter().any(|(k, o)| self.song.notes.get(*k).map(|n| n.pitch != o.pitch).unwrap_or(false));
                        if changed {
                            self.resort_keep_selection();
                            // sorting may renumber the notes: the edge chosen stays on them
                            if let Some((side, _)) = self.arrow_edge.clone() {
                                self.arrow_edge = Some((side, self.sel_vec()));
                            }
                            if repitched {
                                self.after_pitch_change();
                            }
                        }
                    }
                }
            }
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if p.y < wave.max.y {
                    let t = self.song.beat_to_sec(xb(p.x));
                    self.seek(t.max(0.0));
                } else if p.x < x0 {
                    // piano key: hear that pitch
                    self.play_reference(ym(p.y).round() as i32);
                } else if let Some((i, _)) = hit(p) {
                    if shift {
                        if !self.selected.remove(&i) {
                            self.selected.insert(i);
                        }
                    } else {
                        self.selected = [i].into_iter().collect();
                    }
                    // which side was clicked: the outer quarter (up to 12 px) is an edge
                    let side = note_rects.iter().find(|x| x.0 == i).and_then(|(_, r)| {
                        let edge = (r.width() / 4.0).clamp(3.0, 12.0);
                        if p.x >= r.max.x - edge {
                            Some(true)
                        } else if p.x <= r.min.x + edge {
                            Some(false)
                        } else {
                            None
                        }
                    });
                    self.set_arrow_edge(side);
                    if !self.player.playing {
                        let n = &self.song.notes[i];
                        self.player.seek_paused(self.song.beat_to_sec(n.start as f64).max(0.0));
                    }
                } else if !shift {
                    self.selected.clear();
                    // an empty place: the copied notes go here with Ctrl+V
                    self.paste_mark = Some(xb(p.x).floor().max(0.0) as i32);
                }
            }
        }
        // where Ctrl+V will put the copied notes
        if let Some(m) = self.paste_mark {
            let x = bx(m as f64);
            if x >= x0 && x <= full.max.x {
                let c = Color32::from_rgb(80, 220, 140);
                let mut y = roll.min.y;
                while y < roll.max.y {
                    painter.line_segment([Pos2::new(x, y), Pos2::new(x, (y + 6.0).min(roll.max.y))], Stroke::new(2.0_f32, c));
                    y += 11.0;
                }
                painter.text(Pos2::new(x + 4.0, roll.max.y - 4.0), Align2::LEFT_BOTTOM, t("📋 Pegar aquí (Ctrl+V)"), FontId::proportional(12.0), c);
            }
        }
        // the edge the arrows change: a bright bar on it
        // the stretch pinned for listening: a band on the wave and its two edges over the map
        if let Some((a, b, _)) = self.listen_span {
            let (xa, xb2) = (bx(a as f64).max(x0), bx(b as f64).min(full.max.x));
            if xb2 > xa {
                let c = th.accent;
                painter.rect_filled(Rect::from_min_max(Pos2::new(xa, wave.min.y), Pos2::new(xb2, wave.max.y)), 0.0, c.linear_multiply(0.09));
                for x in [bx(a as f64), bx(b as f64)] {
                    if x >= x0 && x <= full.max.x {
                        painter.line_segment([Pos2::new(x, wave.min.y), Pos2::new(x, roll.max.y)], Stroke::new(1.5_f32, c.linear_multiply(0.6)));
                    }
                }
                painter.text(Pos2::new(xa + 4.0, wave.min.y + 2.0), Align2::LEFT_TOP, "📌", FontId::proportional(12.0), c);
            }
        }
        if let Some(side) = self.arrow_edge_now() {
            for (i, r) in &note_rects {
                if self.selected.contains(i) {
                    let x = if side { r.max.x - 1.5 } else { r.min.x + 1.5 };
                    painter.line_segment([Pos2::new(x, r.min.y - 3.0), Pos2::new(x, r.max.y + 3.0)], egui::Stroke::new(4.0_f32, Color32::from_rgb(255, 214, 10)));
                }
            }
        }
        if resp.double_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if p.y > roll.min.y && p.x > x0 && hit(p).is_none() {
                    self.add_note_at(xb(p.x).floor() as i32, ym(p.y).round() as i32);
                    self.snap_new_note_to_voice();
                }
            }
        }
        if resp.secondary_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if let Some((i, _)) = hit(p) {
                    if !self.selected.contains(&i) {
                        self.selected = [i].into_iter().collect();
                    }
                    self.ctx_note = Some(i);
                } else {
                    self.ctx_note = None;
                    if p.x > x0 {
                        let t = self.song.beat_to_sec(xb(p.x));
                        self.player.seek_paused(t.max(0.0));
                    }
                }
            }
        }
        resp.context_menu(|ui| {
            if self.ctx_note.is_some() && !self.selected.is_empty() {
                for k in NoteKind::ALL {
                    if ui.button(k.label()).clicked() {
                        self.set_kind(k);
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button(t("Fin de frase")).clicked() {
                    self.toggle_break();
                    ui.close_menu();
                }
                if ui.button(t("Dividir")).clicked() {
                    self.split_selected();
                    ui.close_menu();
                }
                if ui.button(t("Unir seleccionadas")).clicked() {
                    self.merge_selected();
                    ui.close_menu();
                }
                if ui.button(t("Tono desde el audio")).clicked() {
                    self.repitch(true);
                    ui.close_menu();
                }
                if ui.button(t("🔁 Clonar este bloque en otro sitio…")).on_hover_text(t("Las frases de las notas marcadas, con su letra, se copian encima de otro sitio donde se repiten")).clicked() {
                    self.open_clone();
                    ui.close_menu();
                }
                if self.selected.iter().any(|i| doubts.contains(i)) && ui.button(t("✔ Está bien así")).on_hover_text(t("Quita la marca naranja de esta nota (se guarda con la canción)")).clicked() {
                    for i in self.sel_vec() {
                        self.reviewed.insert(fixes::review_key(&self.song.notes[i]));
                    }
                    self.dirty = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("🎤 Escuchar solo esta parte del audio")).clicked() {
                    self.audition_selected(Listen::AudioOnly);
                    ui.close_menu();
                }
                if ui.button(t("A/B: audio, nota y los dos")).clicked() {
                    self.audition_selected(Listen::Alternate);
                    ui.close_menu();
                }
                self.ripple_row(ui, t("Esta nota y las siguientes:"), false);
                if self.song.duet && ui.button(t("Pasar al otro cantante")).clicked() {
                    self.push_undo();
                    for i in self.sel_vec() {
                        self.song.notes[i].player = 1 - self.song.notes[i].player;
                    }
                    self.song.sort_notes();
                    self.selected.clear();
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(t("Borrar")).clicked() {
                    self.delete_selected();
                    ui.close_menu();
                }
                if ui
                    .button(t("Borrar y pasar su sílaba a la siguiente"))
                    .on_hover_text(t("Para un falso positivo: la nota se va y su sílaba pasa a la nota siguiente; el resto de la frase se corre una nota (Mayús+Supr)"))
                    .clicked()
                {
                    self.delete_selected_keep_lyrics();
                    ui.close_menu();
                }
            } else {
                if ui.button(t("Ajustar vista a la canción")).clicked() {
                    self.fit_pending = true;
                    ui.close_menu();
                }
                if ui.button(t("Reproducir desde aquí")).clicked() {
                    ui.close_menu();
                    if !self.player.playing {
                        self.toggle_play();
                    }
                }
                self.ripple_row(ui, t("Todas las notas desde aquí:"), true);
                ui.separator();
                if ui.button(t("↕ Notas usadas")).clicked() {
                    self.vfit = Some(true);
                    ui.close_menu();
                }
                if ui.button(t("↕ Todo el mapa")).clicked() {
                    self.vfit = Some(false);
                    ui.close_menu();
                }
            }
        });

        // height of the note map: floating buttons in the top right corner of the roll
        // (in the simple mode the map keeps the height it has: one thing less to understand)
        let bar = Rect::from_min_size(Pos2::new(roll.max.x - 440.0, roll.min.y + 4.0), Vec2::new(434.0, 24.0));
        if bar.min.x > x0 + 40.0 && !self.simple {
            painter.rect_filled(bar.expand(2.0), 6.0, th.panel.gamma_multiply(0.92));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 4.0;
            child.spacing_mut().slider_width = 70.0;
            self.pitch_zoom_bar(&mut child);
        }
        // does each note match the voice? legend / button just below
        let bar2 = Rect::from_min_size(Pos2::new(roll.max.x - 372.0, roll.min.y + if self.simple { 4.0 } else { 34.0 }), Vec2::new(366.0, 22.0));
        if bar2.min.x > x0 + 40.0 && self.audio.is_some() && !self.song.notes.is_empty() {
            painter.rect_filled(bar2.expand(2.0), 6.0, th.panel.gamma_multiply(0.92));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar2).layout(egui::Layout::left_to_right(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 3.0;
            self.pitch_check_bar(&mut child);
        }
        // one note selected: small bar above it to hear only that piece of audio and compare
        if self.selected.len() == 1 && !resp.dragged() {
            let i = *self.selected.iter().next().unwrap();
            if let Some((_, r)) = note_rects.iter().find(|x| x.0 == i) {
                let w = 318.0;
                let mut x = (r.center().x - w / 2.0).clamp(x0 + 2.0, (full.max.x - w - 4.0).max(x0 + 2.0));
                if !x.is_finite() {
                    x = x0 + 2.0;
                }
                let mut y = r.min.y - 46.0;
                if y < roll.min.y + 2.0 {
                    y = r.max.y + 8.0;
                }
                let bar3 = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 24.0));
                if roll.contains(bar3.center()) {
                    painter.rect_filled(bar3.expand(3.0), 6.0, th.panel.gamma_multiply(0.95));
                    painter.rect_stroke(bar3.expand(3.0), 6.0, Stroke::new(1.0_f32, th.dim.linear_multiply(0.6)), StrokeKind::Outside);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar3).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    child.spacing_mut().item_spacing.x = 3.0;
                    self.note_listen_bar(&mut child, i);
                }
            }
        }
    }

    /// Hear only this note's piece of the song, its tone, or both, right on the map.
    /// «⏪ 4 · ⏪ 1 · 1 ⏩ · 4 ⏩»: move these notes and every one after them, like cutting or
    /// stretching a film strip (the menu stays open to press again). `at_play`: from the play
    /// position instead of the selected notes.
    fn ripple_row(&mut self, ui: &mut egui::Ui, label: &str, at_play: bool) {
        ui.separator();
        ui.label(RichText::new(label).small().color(self.th.dim))
            .on_hover_text(t("Como cortar o estirar una cinta: se mueven todas las notas que vienen detrás (de los dos cantantes) y la pausa de antes se acorta o se alarga. También con Ctrl + ⏴ / ⏵ (con Mayús, de 4 en 4)."));
        ui.horizontal(|ui| {
            for (txt, d, tip) in [
                ("⏪ 4", -4, t("4 pulsos antes")),
                ("⏪ 1", -1, t("1 pulso antes")),
                ("1 ⏩", 1, t("1 pulso después")),
                ("4 ⏩", 4, t("4 pulsos después")),
            ] {
                if ui.button(txt).on_hover_text(tip).clicked() {
                    let from = if at_play { self.song.sec_to_beat(self.player.position()).floor() as i32 } else { self.ripple_point() };
                    let moved = self.ripple_from(from, d);
                    if at_play && moved != 0 {
                        // the play position goes along with the notes, ready for the next press
                        let tt = self.song.beat_to_sec((from + moved) as f64);
                        self.player.seek_paused(tt.max(0.0));
                    }
                }
            }
        });
    }

    fn note_listen_bar(&mut self, ui: &mut egui::Ui, i: usize) {
        let mut mode = None;
        if ui.small_button(t("🎤 Audio")).on_hover_text(t("Solo lo que suena en la canción durante esta nota")).clicked() {
            mode = Some(Listen::AudioOnly);
        }
        if ui.small_button(t("🎹 Nota")).on_hover_text(t("Solo el tono en el que está la nota en el mapa")).clicked() {
            mode = Some(Listen::ToneOnly);
        }
        if ui.small_button("A/B").on_hover_text(t("Primero el audio, después el tono y luego los dos juntos (tecla B)")).clicked() {
            mode = Some(Listen::Alternate);
        }
        if ui.small_button(t("▶ Juntos")).on_hover_text(t("La nota suena sobre la canción (tecla E)")).clicked() {
            mode = Some(Listen::Both);
        }
        if let Some(m) = mode {
            self.audition_selected(m);
        }
        // verdict from the voice, if it has been listened to
        let (text, c) = match self.note_match(i) {
            Some(pitchcheck::Match::Good) => (t("✔ casa").to_string(), pitchcheck::MATCH_GOOD),
            Some(pitchcheck::Match::NoVoice) => (t("sin voz").to_string(), pitchcheck::MATCH_NONE),
            Some(m) => {
                let d = m.diff();
                (if d > 0 { format!("+{d}") } else { format!("\u{2212}{}", -d) }, m.color())
            }
            None => (String::new(), self.th.dim),
        };
        if !text.is_empty() {
            ui.label(RichText::new(text).strong().color(c)).on_hover_text(t("Comparación con la voz: «+2» = la voz canta 2 semitonos más agudo que la nota"));
        }
    }
}

/// A note and where it is in the song's list.
pub(super) type NoteRef<'a> = (usize, &'a Note);

/// Two notes of the same singer, together (touching, a beat apart or on top of each other), in
/// order of time; else None.
pub(super) fn note_pair<'a>(a: NoteRef<'a>, b: NoteRef<'a>) -> Option<(NoteRef<'a>, NoteRef<'a>)> {
    let (a, b) = if a.1.start <= b.1.start { (a, b) } else { (b, a) };
    (a.1.player == b.1.player && a.1.start < b.1.start && b.1.start <= a.1.end() + 1 && b.1.end() > a.1.end()).then_some((a, b))
}

/// The two selected notes when the edge being dragged is the one between them.
fn border_drag(orig: &[(usize, Note)], mode: DragMode, origin_beat: f64) -> Option<(NoteRef<'_>, NoteRef<'_>)> {
    let [(i, x), (j, y)] = orig else { return None };
    let ((a, na), (b, nb)) = note_pair((*i, x), (*j, y))?;
    // the edge grabbed: the inner one (end of the first, start of the second) or an outer one
    let (inner, outer) = match mode {
        DragMode::ResizeR => (na.end() as f64, nb.end() as f64),
        _ => (nb.start as f64, na.start as f64),
    };
    ((origin_beat - inner).abs() <= (origin_beat - outer).abs()).then_some(((a, na), (b, nb)))
}
