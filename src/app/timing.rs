//! Song timing: where the audio starts and ends (#START / #END), where the notes begin (#GAP),
//! the preview and medley parts — each one can be taken from the playback position.

use super::*;
use egui::{Align2, FontId, Rect, RichText, Stroke};

impl App {
    /// ⏮ / Home: go to the song's start (#START), or to 0 if there is none.
    pub(super) fn go_to_start(&mut self) {
        let s = self.song.start.clamp(0.0, self.duration().max(0.0));
        self.seek(s);
        self.view.scroll_beat = self.song.sec_to_beat(s) - 8.0;
    }

    /// Stop playback at #END, like UltraStar does.
    pub(super) fn timing_tick(&mut self) {
        if self.player.playing && self.audition.is_none() && self.song.end > 0.0 && self.player.position() >= self.song.end / 1000.0 {
            self.player.pause();
        }
    }

    fn first_note_beat(&self) -> Option<i32> {
        self.song.notes.iter().map(|n| n.start).min()
    }

    pub(super) fn timing_block(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(t("⏱ Tiempos de la canción")).strong());
        ui.label(
            RichText::new(t("Pon la reproducción donde quieras (clic en la onda o en la regla) y pulsa «📍 Aquí» para usar ese momento."))
                .small()
                .color(self.th.dim),
        );
        let here = self.player.position();
        let dur = self.duration().max(1.0);
        let here_txt = format!("{:.2} s", here);
        let mut changed = false;
        let mut seek_to: Option<f64> = None;
        egui::Grid::new("timing").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            // --- #START
            ui.label(t("Inicio del audio")).on_hover_text(t("#START: UltraStar se salta todo lo anterior. Útil para intros largas o silencios al principio."));
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut self.song.start).speed(0.05).range(0.0..=dur).max_decimals(2).suffix(" s"))
                    .changed();
                if ui.small_button(t("📍 Aquí")).on_hover_text(here_txt.clone()).clicked() {
                    self.song.start = (here * 100.0).round() / 100.0;
                    changed = true;
                }
                if self.song.start > 0.0 {
                    if ui.small_button("▶").on_hover_text(t("Ir a este momento")).clicked() {
                        seek_to = Some(self.song.start);
                    }
                    if ui.small_button(t("Quitar")).clicked() {
                        self.song.start = 0.0;
                        changed = true;
                    }
                }
            });
            ui.end_row();

            // --- #END (stored in ms, shown in seconds)
            ui.label(t("Fin de la canción")).on_hover_text(t("#END: la canción termina aquí aunque el audio siga (por ejemplo, para cortar un final largo)."));
            ui.horizontal(|ui| {
                let mut secs = self.song.end / 1000.0;
                let r = ui.add(
                    egui::DragValue::new(&mut secs)
                        .speed(0.05)
                        .range(0.0..=dur)
                        .max_decimals(2)
                        .custom_formatter(|v, _| if v <= 0.0 { t("hasta el final").to_string() } else { format!("{v:.2} s") }),
                );
                if r.changed() {
                    self.song.end = (secs * 1000.0).round();
                    changed = true;
                }
                if ui.small_button(t("📍 Aquí")).on_hover_text(here_txt.clone()).clicked() {
                    self.song.end = (here * 1000.0).round();
                    changed = true;
                }
                if self.song.end > 0.0 {
                    if ui.small_button("▶").on_hover_text(t("Escuchar los 5 segundos antes del final")).clicked() {
                        seek_to = Some((self.song.end / 1000.0 - 5.0).max(0.0));
                    }
                    if ui.small_button(t("Quitar")).clicked() {
                        self.song.end = 0.0;
                        changed = true;
                    }
                }
            });
            ui.end_row();

            // --- #GAP
            ui.label(t("Comienzo de las notas")).on_hover_text(t("#GAP: momento del audio donde cae el pulso 0. Cambiarlo mueve todas las notas a la vez."));
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut self.song.gap).speed(5.0).range(-10000.0..=600000.0).max_decimals(0).suffix(" ms"))
                    .changed();
                let first = self.first_note_beat();
                if ui
                    .add_enabled(first.is_some(), egui::Button::new(t("📍 Primera nota aquí")).small())
                    .on_hover_text(t("Mueve todas las notas para que la primera empiece en la posición actual"))
                    .clicked()
                {
                    if let Some(b) = first {
                        let now = self.song.beat_to_sec(b as f64);
                        self.song.gap = (self.song.gap + (here - now) * 1000.0).round();
                        changed = true;
                    }
                }
                if ui
                    .add_enabled(!self.busy(), egui::Button::new(t("🎯 Con la voz")).small())
                    .on_hover_text(t("Escucha dónde canta la voz y mueve el GAP para que las notas caigan justo ahí"))
                    .clicked()
                {
                    self.auto_gap();
                }
            });
            ui.end_row();

            ui.label(t("Mover todas las notas")).on_hover_text(t("Si todo suena adelantado o retrasado respecto a la voz, corrígelo aquí (cambia el GAP)"));
            ui.horizontal(|ui| {
                for (ms, l) in [(-100.0, "−100"), (-10.0, "−10"), (10.0, "+10"), (100.0, "+100")] {
                    if ui.small_button(l).clicked() {
                        self.song.gap += ms;
                        changed = true;
                    }
                }
                ui.label(RichText::new("ms").color(self.th.dim));
            });
            ui.end_row();

            // --- #PREVIEWSTART
            ui.label(t("Vista previa desde")).on_hover_text(t("#PREVIEWSTART: lo que suena en la lista de canciones de UltraStar al elegirla"));
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut self.song.preview_start).speed(0.5).range(0.0..=dur).max_decimals(1).suffix(" s"))
                    .changed();
                if ui.small_button(t("📍 Aquí")).on_hover_text(here_txt.clone()).clicked() {
                    self.song.preview_start = (here * 10.0).round() / 10.0;
                    changed = true;
                }
                if self.song.preview_start > 0.0 && ui.small_button("▶").on_hover_text(t("Ir a este momento")).clicked() {
                    seek_to = Some(self.song.preview_start);
                }
            });
            ui.end_row();

            // --- medley
            ui.label(t("Medley")).on_hover_text(t("#MEDLEYSTARTBEAT / #MEDLEYENDBEAT: la parte más conocida, para el modo medley de UltraStar"));
            ui.horizontal(|ui| {
                let mut on = self.song.medley_start.is_some();
                if ui.checkbox(&mut on, "").changed() {
                    if on {
                        let b = self.first_note_beat().unwrap_or(0);
                        self.song.medley_start = Some(b);
                        self.song.medley_end = Some(b + 64);
                    } else {
                        self.song.medley_start = None;
                        self.song.medley_end = None;
                    }
                    changed = true;
                }
                let here_beat = self.song.sec_to_beat(here).round() as i32;
                let sel: Option<(i32, i32)> = {
                    let v: Vec<&song::Note> = self.selected.iter().filter_map(|&i| self.song.notes.get(i)).collect();
                    if v.is_empty() {
                        None
                    } else {
                        Some((v.iter().map(|n| n.start).min().unwrap(), v.iter().map(|n| n.end()).max().unwrap()))
                    }
                };
                if let (Some(a), Some(b)) = (self.song.medley_start.as_mut(), self.song.medley_end.as_mut()) {
                    ui.label(t("pulso"));
                    changed |= ui.add(egui::DragValue::new(a)).changed();
                    if ui.small_button("📍").on_hover_text(t("Empieza aquí")).clicked() {
                        *a = here_beat;
                        changed = true;
                    }
                    ui.label(t("a"));
                    changed |= ui.add(egui::DragValue::new(b)).changed();
                    if ui.small_button("📍").on_hover_text(t("Termina aquí")).clicked() {
                        *b = here_beat;
                        changed = true;
                    }
                    if let Some((s, e)) = sel {
                        if ui.small_button(t("= selección")).on_hover_text(t("Usar las notas seleccionadas")).clicked() {
                            *a = s;
                            *b = e;
                            changed = true;
                        }
                    }
                }
            });
            ui.end_row();
        });

        // sanity checks in plain words
        if let Some(b) = self.first_note_beat() {
            let first_s = self.song.beat_to_sec(b as f64);
            if self.song.start > 0.0 && self.song.start > first_s {
                ui.colored_label(GOLD, tf("⚠ El inicio ({} s) está después de la primera nota ({} s): esa parte no se cantaría.", &[format!("{:.2}", self.song.start), format!("{:.2}", first_s)]));
            }
            let last = self.song.notes.iter().map(|n| n.end()).max().unwrap_or(b);
            let last_s = self.song.beat_to_sec(last as f64);
            if self.song.end > 0.0 && self.song.end / 1000.0 < last_s {
                ui.colored_label(GOLD, tf("⚠ El fin ({} s) está antes de la última nota ({} s).", &[format!("{:.2}", self.song.end / 1000.0), format!("{:.2}", last_s)]));
            }
            if first_s < 0.0 {
                ui.colored_label(GOLD, t("⚠ Hay notas antes del comienzo del audio: sube el GAP."));
            }
        }
        if let (Some(a), Some(b)) = (self.song.medley_start, self.song.medley_end) {
            if b <= a {
                ui.colored_label(GOLD, t("⚠ El medley debe terminar después de empezar."));
            }
        }
        if changed {
            self.dirty = true;
        }
        if let Some(s) = seek_to {
            self.seek(s);
            self.view.scroll_beat = self.song.sec_to_beat(s) - 8.0;
        }
    }

    /// Shade the parts of the audio that UltraStar won't play (before #START, after #END).
    pub(super) fn draw_start_end(&self, painter: &egui::Painter, area: Rect, x_of_sec: impl Fn(f64) -> f32) {
        let shade = Color32::from_black_alpha(110);
        let mark = Color32::from_rgb(255, 170, 60);
        if self.song.start > 0.0 {
            let x = x_of_sec(self.song.start).clamp(area.min.x, area.max.x);
            if x > area.min.x {
                painter.rect_filled(Rect::from_min_max(area.min, Pos2::new(x, area.max.y)), 0.0, shade);
            }
            if x > area.min.x && x < area.max.x {
                painter.line_segment([Pos2::new(x, area.min.y), Pos2::new(x, area.max.y)], Stroke::new(1.5_f32, mark));
                painter.text(Pos2::new(x + 3.0, area.min.y + 20.0), Align2::LEFT_CENTER, "START", FontId::proportional(10.0), mark);
            }
        }
        if self.song.end > 0.0 {
            let x = x_of_sec(self.song.end / 1000.0).clamp(area.min.x, area.max.x);
            if x < area.max.x {
                painter.rect_filled(Rect::from_min_max(Pos2::new(x, area.min.y), area.max), 0.0, shade);
            }
            if x > area.min.x && x < area.max.x {
                painter.line_segment([Pos2::new(x, area.min.y), Pos2::new(x, area.max.y)], Stroke::new(1.5_f32, mark));
                painter.text(Pos2::new(x - 3.0, area.min.y + 20.0), Align2::RIGHT_CENTER, "END", FontId::proportional(10.0), mark);
            }
        }
    }
}
