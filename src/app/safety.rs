//! Not losing work, and practising one phrase:
//! - a recovery copy of the song is written every minute while there are unsaved changes,
//!   and offered back on the next start if the app was closed without saving (or crashed);
//! - closing the window with unsaved changes asks first;
//! - 🔁 repeats the current phrase over and over.

use super::*;
use egui::{Align2, FontId, Rect, RichText};
use std::time::Duration;

const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

fn recovery_txt() -> PathBuf {
    crate::config::data_dir().join("recuperacion.txt")
}
fn recovery_info() -> PathBuf {
    crate::config::data_dir().join("recuperacion.info")
}

/// What the start screen offers to bring back.
#[derive(Clone)]
pub(crate) struct Recovery {
    pub label: String,
    pub when: String,
}

#[derive(Default)]
pub(crate) struct Safety {
    pub last_autosave: Option<Instant>,
    pub recovery: Option<Recovery>,
    pub ask_close: bool,
    pub allow_close: bool,
    pub close_after_save: bool,
    /// «Cerrar la canción» waiting for an answer (stay in the editor?)
    pub ask_close_song: Option<bool>,
    pub close_song_after_save: Option<bool>,
    /// (from, to) seconds of the phrase being repeated
    pub loop_range: Option<(f64, f64)>,
}

/// Look for a recovery copy left by the last run.
pub(crate) fn find_recovery() -> Option<Recovery> {
    let p = recovery_txt();
    let text = std::fs::read_to_string(&p).ok()?;
    let song = Song::from_txt(&text).ok()?;
    if song.notes.is_empty() {
        return None;
    }
    let age = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().ok()?.as_secs();
    let when = if age < 3600 {
        tf("hace {} min", &[(age / 60).max(1).to_string()])
    } else if age < 86400 {
        tf("hace {} h", &[(age / 3600).to_string()])
    } else {
        tf("hace {} días", &[(age / 86400).to_string()])
    };
    let name = match (song.artist.trim(), song.title.trim()) {
        ("", "") => t("Canción sin título").to_string(),
        (a, ti) => format!("{a} — {ti}"),
    };
    Some(Recovery { label: tf("{} ({} notas)", &[name, song.notes.len().to_string()]), when })
}

fn remove_recovery() {
    let _ = std::fs::remove_file(recovery_txt());
    let _ = std::fs::remove_file(recovery_info());
}

impl App {
    // ------------------------------------------------------------------ autosave

    pub(super) fn autosave_tick(&mut self) {
        if self.screenshot.is_some() {
            return;
        }
        if !self.dirty || self.song.notes.is_empty() {
            return;
        }
        let due = self.safety.last_autosave.map(|t| t.elapsed() >= AUTOSAVE_EVERY).unwrap_or(true);
        if !due {
            return;
        }
        self.safety.last_autosave = Some(Instant::now());
        let dir = crate::config::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let info = format!(
            "{}\n{}\n",
            self.txt_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            self.project_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default()
        );
        let ok = std::fs::write(recovery_txt(), self.song.to_txt(FormatVersion::V110)).is_ok() && std::fs::write(recovery_info(), info).is_ok();
        if !ok {
            self.status = t("No se pudo guardar la copia de seguridad").into();
        }
    }

    /// The song was saved (or deliberately thrown away): the recovery copy isn't needed.
    pub(super) fn clear_recovery(&mut self) {
        remove_recovery();
        self.safety.last_autosave = None;
    }

    pub(super) fn recovery_banner(&mut self, ui: &mut egui::Ui) {
        let Some(r) = self.safety.recovery.clone() else { return };
        let mut restore = false;
        let mut discard = false;
        egui::Frame::new().fill(crate::theme::warn().linear_multiply(0.15)).stroke(egui::Stroke::new(1.0_f32, crate::theme::warn())).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("💾 Hay una canción sin guardar de la última vez:")).strong());
                ui.label(format!("{} · {}", r.label, r.when));
                if ui.button(RichText::new(t("Recuperarla")).strong()).clicked() {
                    restore = true;
                }
                if ui.button(t("Descartar")).clicked() {
                    discard = true;
                }
            });
        });
        ui.add_space(10.0);
        if restore {
            self.restore_recovery();
        }
        if discard {
            remove_recovery();
            self.safety.recovery = None;
        }
    }

    fn restore_recovery(&mut self) {
        self.safety.recovery = None;
        let Ok(text) = std::fs::read_to_string(recovery_txt()) else { return };
        let Ok(song) = Song::from_txt(&text) else { return };
        let info = std::fs::read_to_string(recovery_info()).unwrap_or_default();
        let mut lines = info.lines();
        let txt_path = lines.next().filter(|s| !s.is_empty()).map(PathBuf::from);
        let project_dir = lines.next().filter(|s| !s.is_empty()).map(PathBuf::from);
        self.player.stop();
        self.song = song;
        self.reset_history();
        self.bpm_edit = self.song.bpm;
        self.lyrics = song::lyrics_from_notes(&self.song, 0);
        self.lyrics_synced = None;
        self.lyrics_player = 0;
        self.draft_written = None;
        self.txt_path = txt_path.clone();
        self.load_draft_into_box();
        self.project_dir = project_dir.or_else(|| txt_path.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf)));
        self.analysis = None;
        self.audio = None;
        self.vocal = None;
        self.selected.clear();
        self.screen = Screen::Editor;
        self.step = 1;
        self.fit_pending = true;
        self.dirty = true;
        self.status = t("Canción recuperada. Guárdala para no perderla.").into();
        if let Some(dir) = self.project_dir.clone() {
            let ap = dir.join(&self.song.audio_file);
            if !self.song.audio_file.is_empty() && ap.exists() && !self.busy() {
                self.skip_analyze_once = true;
                self.start_load_audio(ap);
            }
        }
    }

    // ------------------------------------------------------------------ closing

    /// Ask before closing the window if there are unsaved changes.
    pub(super) fn close_guard(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.safety.allow_close || !self.dirty || self.song.notes.is_empty() {
                if !self.dirty {
                    remove_recovery();
                }
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.safety.ask_close = true;
        }
        // "save and quit" but the save was cancelled (check window closed): stay open
        if self.safety.close_after_save && self.dirty && !self.checks.show {
            self.safety.close_after_save = false;
        }
        // saved from the question: now close
        if self.safety.close_after_save && !self.dirty {
            self.safety.close_after_save = false;
            self.safety.allow_close = true;
            remove_recovery();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if !self.safety.ask_close {
            return;
        }
        let mut save = false;
        let mut quit = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("ask_close")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(t("¿Guardar los cambios antes de salir?")).size(17.0).strong());
            ui.label(RichText::new(t("Si sales sin guardar, la copia de seguridad se borra y se pierden los cambios.")).color(self.th.dim));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(t("💾 Guardar y salir")).strong()).clicked() {
                    save = true;
                }
                if ui.button(t("Salir sin guardar")).clicked() {
                    quit = true;
                }
                if ui.button(t("Cancelar")).clicked() {
                    cancel = true;
                }
            });
        });
        if save {
            self.safety.ask_close = false;
            self.safety.close_after_save = true;
            self.save_txt(false);
            // if saving needed a dialog that was cancelled, stay open
            if self.dirty && !self.checks.show {
                self.safety.close_after_save = false;
            }
        }
        if quit {
            self.safety.ask_close = false;
            self.safety.allow_close = true;
            remove_recovery();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if cancel {
            self.safety.ask_close = false;
        }
    }

    // ------------------------------------------------------------------ close the song

    /// «✖ Cerrar la canción» / «Nueva canción vacía»: asks first if there are unsaved changes.
    /// `stay`: stay in the editor with an empty song (instead of going to the start screen).
    pub(super) fn ask_close_song(&mut self, stay: bool) {
        if self.unsaved() {
            self.safety.ask_close_song = Some(stay);
        } else {
            self.close_song(stay);
        }
    }

    /// Take the song out of the editor (its files are not touched).
    pub(super) fn close_song(&mut self, stay: bool) {
        self.flush_draft();
        self.player.stop();
        self.song = Song::default();
        self.reset_history();
        self.bpm_edit = self.song.bpm;
        self.lyrics.clear();
        self.lyrics_synced = None;
        self.lyrics_player = 0;
        self.draft_written = None;
        self.audio = None;
        self.vocal = None;
        self.voice_full = None;
        self.backing = None;
        self.instrumental = None;
        self.analysis = None;
        self.voice_pitch = None;
        self.txt_path = None;
        self.project_dir = None;
        self.whisper_words.clear();
        self.words_before_fit = None;
        self.reviewed.clear();
        self.final_check = Default::default();
        self.replace = None;
        self.ghost = None;
        self.cover_src = None;
        self.background_src = None;
        self.video_src = None;
        self.selected.clear();
        self.audition = None;
        self.listen_span = None;
        self.active_player = 0;
        self.dirty = false;
        self.saved_as = None;
        self.clear_recovery();
        self.step = 0;
        if stay {
            self.screen = Screen::Editor;
            self.status = t("Canción vacía: abre un audio o crea notas con doble clic").into();
        } else {
            self.screen = Screen::Home;
            self.status = t("Canción cerrada").into();
        }
    }

    /// The question «¿Guardar antes de cerrar?».
    pub(super) fn close_song_modal(&mut self, ctx: &egui::Context) {
        // saved from the question: now close
        if let Some(stay) = self.safety.close_song_after_save {
            if !self.dirty {
                self.safety.close_song_after_save = None;
                self.close_song(stay);
            } else if !self.checks.show {
                // the save was cancelled
                self.safety.close_song_after_save = None;
            }
        }
        let Some(stay) = self.safety.ask_close_song else { return };
        let (mut save, mut discard, mut cancel) = (false, false, false);
        egui::Modal::new(egui::Id::new("ask_close_song")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(t("¿Guardar los cambios antes de cerrar la canción?")).size(17.0).strong());
            ui.label(RichText::new(t("Si la cierras sin guardar, se pierden los cambios desde la última vez que guardaste.")).color(self.th.dim));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(t("💾 Guardar y cerrar")).strong()).clicked() {
                    save = true;
                }
                if ui.button(t("Cerrar sin guardar")).clicked() {
                    discard = true;
                }
                if ui.button(t("Cancelar")).clicked() {
                    cancel = true;
                }
            });
        });
        if save {
            self.safety.ask_close_song = None;
            self.safety.close_song_after_save = Some(stay);
            self.save_txt(false);
        }
        if discard {
            self.safety.ask_close_song = None;
            self.close_song(stay);
        }
        if cancel {
            self.safety.ask_close_song = None;
        }
    }

    // ------------------------------------------------------------------ repeat a phrase

    /// Time span of the phrase around the selected note (or around the playback position).
    pub(super) fn current_phrase_span(&self) -> Option<(f64, f64)> {
        let lines = self.song.lines(self.active_player);
        let sel = self.sel_vec();
        let line = if let Some(&i) = sel.first() {
            lines.iter().find(|l| l.contains(&i))
        } else {
            let beat = self.song.sec_to_beat(self.player.position());
            lines
                .iter()
                .find(|l| l.last().map(|&i| self.song.notes[i].end() as f64 >= beat).unwrap_or(false))
                .or(lines.last())
        }?;
        let a = self.song.notes[*line.first()?].start as f64;
        let b = self.song.notes[*line.last()?].end() as f64;
        Some(((self.song.beat_to_sec(a) - 0.4).max(0.0), self.song.beat_to_sec(b) + 0.4))
    }

    pub(super) fn toggle_loop(&mut self) {
        if self.safety.loop_range.take().is_some() {
            self.status = t("Repetición desactivada").into();
            return;
        }
        match self.current_phrase_span() {
            Some((a, b)) => {
                self.safety.loop_range = Some((a, b));
                self.seek(a);
                if !self.player.playing {
                    self.toggle_play();
                }
                self.status = tf("Repitiendo la frase ({} – {})", &[fmt_time(a), fmt_time(b)]);
            }
            None => self.status = t("No hay ninguna frase que repetir").into(),
        }
    }

    pub(super) fn loop_tick(&mut self) {
        if let Some((a, b)) = self.safety.loop_range {
            if self.player.playing && self.audition.is_none() && self.player.position() >= b {
                self.seek(a);
            }
        }
    }

    pub(super) fn loop_button(&mut self, ui: &mut egui::Ui) {
        let on = self.safety.loop_range.is_some();
        let b = egui::Button::new(t("🔁 Repetir frase")).fill(if on { self.th.accent.linear_multiply(0.5) } else { self.th.panel });
        if ui.add(b).on_hover_text(t("Repite una y otra vez la frase de la nota seleccionada (o la que está sonando). Ideal para ajustar o ensayar (tecla O)")).clicked() {
            self.toggle_loop();
        }
    }

    /// Light band over the phrase being repeated.
    pub(super) fn draw_loop(&self, painter: &egui::Painter, area: Rect, x_of_sec: impl Fn(f64) -> f32) {
        if let Some((a, b)) = self.safety.loop_range {
            let (xa, xb) = (x_of_sec(a).max(area.min.x), x_of_sec(b).min(area.max.x));
            if xb > xa {
                let band = Rect::from_min_max(egui::pos2(xa, area.min.y), egui::pos2(xb, area.min.y + 14.0));
                painter.rect_filled(band, 3.0, self.th.accent.linear_multiply(0.35));
                painter.text(band.left_center() + egui::vec2(4.0, 0.0), Align2::LEFT_CENTER, "🔁", FontId::proportional(10.0), Color32::WHITE);
            }
        }
    }
}
