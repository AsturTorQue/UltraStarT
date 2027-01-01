//! Not losing work, and practising one phrase:
//! - a recovery copy of the song is written every minute while there are unsaved changes,
//!   and offered back on the next start if the app was closed without saving (or crashed);
//! - closing the window with unsaved changes asks first;
//! - 🔁 repeats the current phrase over and over.

use super::*;
use egui::{Align2, FontId, Rect, RichText};
use std::time::Duration;

const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

/// The copy being kept now of the song in the editor: its text, and where its files are.
fn live_copy() -> [PathBuf; 2] {
    ["recuperacion.txt", "recuperacion.info"].map(|n| crate::config::data_dir().join(n))
}

/// The copy the start screen offers (from the last run, or of a song that was replaced). It is
/// kept apart, so working on another song doesn't write over it.
fn offered_copy() -> [PathBuf; 2] {
    ["recuperacion_anterior.txt", "recuperacion_anterior.info"].map(|n| crate::config::data_dir().join(n))
}

/// What to do once the person has decided about the unsaved changes of the song in the editor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Leave {
    /// take it out (true: stay in the editor with an empty song)
    Close(bool),
    Open(PathBuf),
    Demo,
    Recover,
    /// a new project from this audio or video
    NewFrom(PathBuf),
    NewFromYoutube,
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
    /// there are unsaved changes: what to do after the answer
    pub ask_leave: Option<Leave>,
    pub leave_after_save: Option<Leave>,
    /// (from, to) seconds of the phrase being repeated
    pub loop_range: Option<(f64, f64)>,
}

fn song_in(copy: &std::path::Path) -> Option<Song> {
    let song = Song::from_txt(&std::fs::read_to_string(copy).ok()?).ok()?;
    (!song.notes.is_empty()).then_some(song)
}

/// Put the copy being kept in the place of the one offered (unless there is nothing in it).
fn offer_live_copy() {
    if song_in(&live_copy()[0]).is_some() {
        for (a, b) in live_copy().iter().zip(&offered_copy()) {
            let _ = std::fs::rename(a, b);
        }
    }
}

/// When the program starts: look for a copy left by the last run.
pub(crate) fn find_recovery() -> Option<Recovery> {
    offer_live_copy();
    offered_recovery()
}

fn offered_recovery() -> Option<Recovery> {
    let [p, _] = offered_copy();
    let song = song_in(&p)?;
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

fn remove_copy(files: [PathBuf; 2]) {
    for f in files {
        let _ = std::fs::remove_file(f);
    }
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
        if !self.write_recovery() {
            self.status = t("No se pudo guardar la copia de seguridad").into();
        }
    }

    fn write_recovery(&mut self) -> bool {
        self.safety.last_autosave = Some(Instant::now());
        let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let info = format!("{}\n{}\n", path(&self.txt_path), path(&self.project_dir));
        let [txt, about] = live_copy();
        files::write_whole(&txt, self.song.to_txt(FormatVersion::V110)).is_ok() && files::write_whole(&about, info).is_ok()
    }

    /// The song is about to be replaced without asking (a party starts, a download ends): what
    /// wasn't saved is kept and offered on the start screen.
    fn stash_unsaved(&mut self) {
        if self.screenshot.is_none() && self.unsaved() && !self.song.notes.is_empty() && self.write_recovery() {
            offer_live_copy();
            self.safety.recovery = offered_recovery();
        }
    }

    /// The song was saved (or deliberately thrown away): the recovery copy isn't needed.
    pub(super) fn clear_recovery(&mut self) {
        remove_copy(live_copy());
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
            self.leave_song(Leave::Recover);
        }
        if discard {
            remove_copy(offered_copy());
            self.safety.recovery = None;
        }
    }

    fn restore_recovery(&mut self) {
        self.safety.recovery = None;
        let [copy, about] = offered_copy();
        let Some(song) = song_in(&copy) else { return };
        let info = std::fs::read_to_string(about).unwrap_or_default();
        let mut lines = info.lines().map(|l| (!l.is_empty()).then(|| PathBuf::from(l)));
        let (txt, dir) = (lines.next().flatten(), lines.next().flatten());
        self.put_song(song, txt, dir);
        self.load_draft_into_box();
        self.dirty = true;
        // (only forgotten once the same song is kept as the one in the editor)
        if self.write_recovery() {
            remove_copy(offered_copy());
        }
        self.status = t("Canción recuperada. Guárdala para no perderla.").into();
    }

    // ------------------------------------------------------------------ closing

    /// Ask before closing the window if there are unsaved changes.
    pub(super) fn close_guard(&mut self, ctx: &egui::Context) {
        if self.screenshot.is_some() {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            let unsaved = self.unsaved();
            if self.safety.allow_close || !unsaved || self.song.notes.is_empty() {
                if !unsaved {
                    self.clear_recovery();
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
            self.clear_recovery();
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
            self.clear_recovery();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if cancel {
            self.safety.ask_close = false;
        }
    }

    // ------------------------------------------------------------------ close the song

    /// Something is going to take the place of the song in the editor («✖ Cerrar la canción»,
    /// opening another one, a new project…): asks first if there are unsaved changes.
    pub(super) fn leave_song(&mut self, next: Leave) {
        // (a song still loading its audio can be left at any time)
        if self.job.as_ref().is_some_and(|j| j.label != LOADING) {
            self.status = t("Espera a que termine la tarea en curso").into();
        } else if self.unsaved() {
            self.safety.ask_leave = Some(next);
        } else {
            self.do_leave(next);
        }
    }

    fn do_leave(&mut self, next: Leave) {
        match next {
            Leave::Close(stay) => self.close_song(stay),
            Leave::Open(p) => self.open_txt_path(p),
            Leave::Demo => {
                self.load_demo();
                self.screen = Screen::Editor;
                self.step = 1;
            }
            Leave::Recover => self.restore_recovery(),
            Leave::NewFrom(p) => self.new_project_from_path(p),
            Leave::NewFromYoutube => self.new_project_from_youtube(),
        }
    }

    /// Everything that belongs to the song in the editor goes: notes, audio, voice, lyrics, what
    /// was found in it, and the task working on it. Every way of changing song starts here.
    pub(super) fn reset_song(&mut self) {
        self.flush_draft();
        self.stash_unsaved();
        self.song_id += 1;
        if self.job.as_ref().is_some_and(|j| j.song.is_some()) {
            // its result would land on the next song
            self.job = None;
        }
        (self.audio_waiting, self.auto, self.analysis_grid) = (None, None, None);
        (self.pending_auto, self.skip_analyze_once) = (false, false);
        self.player.stop();
        self.song = Song::default();
        self.reset_history();
        self.bpm_edit = self.song.bpm;
        // lyrics
        self.lyrics.clear();
        (self.lyrics_synced, self.lyrics_sig, self.lyrics_live_line) = (None, None, None);
        self.lyrics_player = 0;
        (self.draft_written, self.phrase_text) = (None, None);
        self.whisper_words.clear();
        self.words_before_fit = None;
        self.glue_ticks.clear();
        // sound, and what was heard in it
        (self.audio, self.vocal, self.voice_full, self.backing, self.instrumental) = (None, None, None, None, None);
        (self.analysis, self.voice_pitch, self.inst_ghosts, self.audition) = (None, None, None, None);
        (self.listen_span, self.safety.loop_range) = (None, None);
        // files
        (self.txt_path, self.project_dir, self.cover_src, self.background_src, self.video_src) = (None, None, None, None, None);
        // what was being done with it
        self.selected.clear();
        (self.drag, self.paste_mark, self.arrow_edge, self.ctx_note, self.tap_start) = (None, None, None, None, None);
        self.tap_index = 0;
        self.active_player = 0;
        self.reviewed.clear();
        (self.replace, self.ghost, self.yt_offer) = (None, None, None);
        self.final_check = Default::default();
        self.clone_st = Default::default();
        self.lyrics_check.show = false;
        self.lyrics_check.report = Default::default();
        self.lrc.forget_song();
        self.dirty = false;
        self.saved_as = None;
        self.clear_recovery();
    }

    /// Put a song in the editor in place of the one there, with everything kept next to its .txt,
    /// and load its audio.
    pub(super) fn put_song(&mut self, song: Song, txt: Option<PathBuf>, dir: Option<PathBuf>) {
        self.reset_song();
        self.song = song;
        self.bpm_edit = self.song.bpm;
        self.lyrics = song::lyrics_from_notes(&self.song, 0);
        if let Some(p) = &txt {
            self.lyrics = song::with_stanza_breaks(&self.lyrics, &fixes::load_stanzas(p, 0));
            // the words Whisper heard, if they were kept with the song
            self.whisper_words = fixes::load_words(p);
            self.reviewed = fixes::load_reviewed(p);
        }
        self.project_dir = dir.or_else(|| txt.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf)));
        self.txt_path = txt;
        self.screen = Screen::Editor;
        self.step = 1;
        self.fit_pending = true;
        let Some(dir) = self.project_dir.clone() else { return };
        let there = |name: &str| Some(dir.join(name)).filter(|p| !name.is_empty() && p.exists());
        self.cover_src = there(&self.song.cover);
        self.background_src = there(&self.song.background);
        self.video_src = there(&self.song.video);
        if let Some(audio) = there(&self.song.audio_file) {
            if self.job.is_some() {
                self.audio_waiting = Some(audio);
            } else {
                self.load_song_audio(audio);
            }
        }
    }

    /// Load the audio of a song that already has its notes.
    pub(super) fn load_song_audio(&mut self, audio: PathBuf) {
        self.skip_analyze_once = true;
        self.start_load_audio(audio);
    }

    /// Take the song out of the editor (its files are not touched).
    pub(super) fn close_song(&mut self, stay: bool) {
        // (the changes, if there were any, have been thrown away on purpose)
        self.dirty = false;
        self.reset_song();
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
    pub(super) fn leave_song_modal(&mut self, ctx: &egui::Context) {
        // saved from the question: now go on
        if self.safety.leave_after_save.is_some() {
            if !self.dirty {
                if let Some(next) = self.safety.leave_after_save.take() {
                    self.do_leave(next);
                }
            } else if !self.checks.show {
                // the save was cancelled
                self.safety.leave_after_save = None;
            }
        }
        if self.safety.ask_leave.is_none() {
            return;
        }
        let (mut save, mut discard, mut cancel) = (false, false, false);
        egui::Modal::new(egui::Id::new("ask_leave_song")).show(ctx, |ui| {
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
            self.safety.leave_after_save = self.safety.ask_leave.take();
            self.save_txt(false);
        } else if discard {
            if let Some(next) = self.safety.ask_leave.take() {
                // thrown away on purpose: it isn't kept nor asked about again
                self.close_song(self.screen == Screen::Editor);
                self.do_leave(next);
            }
        } else if cancel {
            self.safety.ask_leave = None;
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
