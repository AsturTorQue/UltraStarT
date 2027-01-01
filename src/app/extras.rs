//! MIDI import/export, singing along with the microphone, sending the song to UltraStar,
//! the full-screen karaoke preview and the guided tour.

use super::*;
use egui::{Align2, FontId, Rect, RichText, Stroke, StrokeKind};
use std::path::Path;

/// The text a note shows in the karaoke lyrics ("~" holds show nothing).
/// A big message over the singing screen («¡Le toca a Marta!», «¡Pasa el micro a Ana!»): on a
/// dark rounded box with a shadow, fading out with `fade` (1 = solid).
pub(super) fn paint_banner(p: &egui::Painter, at: Pos2, txt: &str, size: f32, col: Color32, fade: f32) {
    let font = FontId::proportional(size);
    let r = p.text(at, Align2::CENTER_CENTER, txt, font.clone(), Color32::TRANSPARENT);
    p.rect_filled(r.expand2(Vec2::new(30.0, 14.0)), 20.0, Color32::from_black_alpha((190.0 * fade) as u8));
    p.text(at + Vec2::new(3.0, 3.0), Align2::CENTER_CENTER, txt, font.clone(), Color32::from_black_alpha((220.0 * fade) as u8));
    p.text(at, Align2::CENTER_CENTER, txt, font, col.gamma_multiply(fade));
}

fn lyric_text(n: &crate::song::Note) -> String {
    if n.is_hold() {
        String::new()
    } else {
        n.text.replace(' ', "\u{00a0}")
    }
}

/// How much of a syllable has been sung (0..1) and how big to draw it: it grows quickly when the note
/// starts and shrinks back little by little until the note ends. Longer notes grow a bit more.
pub(super) fn syllable_zoom(song: &crate::song::Song, n: &crate::song::Note, beat: f64) -> (f32, f32) {
    let (s, e) = (n.start as f64, n.end() as f64);
    if beat < s {
        return (0.0, 1.0);
    }
    let secs = (song.beat_to_sec(e) - song.beat_to_sec(s)) as f32;
    let amount = 0.32 * (secs / 0.6).clamp(0.35, 1.0);
    if beat >= e {
        // after the note: shrink back quickly to the normal size
        let after = (song.beat_to_sec(beat) - song.beat_to_sec(e)) as f32;
        if after >= ZOOM_RELEASE_S {
            return (1.0, 1.0);
        }
        let x = 1.0 - after / ZOOM_RELEASE_S;
        return (1.0, 1.0 + amount * x * x);
    }
    // during the note: grows slowly for as long as the note lasts
    let p = ((beat - s) / (e - s).max(1e-6)) as f32;
    let env = 1.0 - (1.0 - p) * (1.0 - p);
    (p, 1.0 + amount * env)
}

/// How long a syllable takes to go back to its normal size once its note has ended.
const ZOOM_RELEASE_S: f32 = 0.18;
/// how long «¡Le toca a…!» stays on the screen when a requested song starts (seconds)
const TURN_S: f32 = 6.0;
/// a pause this long (seconds) before a phrase gets a warning that the lyrics are coming
const COUNTDOWN_PAUSE: f64 = 4.0;
/// the last seconds of that pause show a 3-2-1 countdown
const COUNTDOWN_S: f64 = 3.0;
/// with «va llegando», how long before a phrase the singing line starts coming in (seconds)
const LEAD_IN_S: f64 = 1.5;
/// How long a spark flies (seconds).
const SPARK_S: f64 = 0.6;
/// How long the flash of a note sung well lasts, and how much of it has to be in tune.
const BURST_S: f32 = 0.55;
const BURST_HIT: f32 = 0.7;
/// How long «¡Genial!» stays after a phrase.
const RATING_S: f32 = 1.8;
/// A streak shows from this many notes in a row.
const STREAK_MIN: usize = 5;

/// A number in 0..1 that is always the same for the same seed (where each spark flies).
fn rnd(seed: u64) -> f32 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

/// The word for how well a phrase was sung (share of its notes in tune), and its colour.
fn rating_of(share: f32) -> Option<(&'static str, Color32)> {
    if share >= 0.9 {
        Some((t("¡Perfecto!"), GOLD))
    } else if share >= 0.7 {
        Some((t("¡Genial!"), Color32::from_rgb(110, 235, 140)))
    } else if share >= 0.45 {
        Some((t("¡Bien!"), Color32::from_rgb(120, 190, 255)))
    } else if share >= 0.2 {
        Some((t("Regular"), Color32::from_gray(200)))
    } else {
        None
    }
}

// ================================================================ MIDI

pub(crate) struct MidiImport {
    pub path: PathBuf,
    pub midi: crate::midi::Midi,
    pub track: usize,
    pub use_tempo: bool,
    pub offset_ms: f32,
    pub transpose: i32,
    pub replace: bool,
    pub use_lyrics: bool,
}

impl App {
    pub(super) fn open_midi_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().set_title(t("Importar MIDI")).add_filter("MIDI", &["mid", "midi", "kar"]).pick_file() {
            self.open_midi(p);
        }
    }

    pub(super) fn open_midi(&mut self, p: PathBuf) {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| crate::midi::parse(&b)) {
            Ok(m) => {
                let track = m.guess_melody().unwrap_or(0);
                // no song timing yet (no audio analysed): take the MIDI's tempo
                let use_tempo = self.analysis.is_none();
                let has_lyrics = m.tracks.get(track).map(|t| !t.lyrics.is_empty()).unwrap_or(false);
                self.midi_import = Some(MidiImport { path: p, midi: m, track, use_tempo, offset_ms: 0.0, transpose: 0, replace: true, use_lyrics: has_lyrics });
            }
            Err(e) => self.status = tf("No se pudo leer el MIDI: {}", &[e]),
        }
    }

    pub(super) fn midi_window(&mut self, ctx: &egui::Context) {
        let Some(mut mi) = self.midi_import.take() else { return };
        let mut open = true;
        let mut apply = false;
        Win::new(t("🎹 Importar MIDI")).open(&mut open).default_width(560.0).show(ctx, |ui| {
            ui.label(RichText::new(mi.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).strong());
            ui.label(RichText::new(t("Elige la pista con la melodía que se canta. Después podrás editar las notas como siempre.")).color(self.th.dim));
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                egui::Grid::new("midi_tracks").striped(true).num_columns(5).show(ui, |ui| {
                    ui.label(RichText::new(t("Pista")).strong());
                    ui.label(RichText::new(t("Notas")).strong());
                    ui.label(RichText::new(t("Rango")).strong());
                    ui.label(RichText::new(t("Letra")).strong());
                    ui.label(RichText::new(t("Acordes")).strong());
                    ui.end_row();
                    for (i, tr) in mi.midi.tracks.iter().enumerate() {
                        if tr.notes == 0 {
                            continue;
                        }
                        let name = if tr.name.is_empty() { tf("Pista {}", &[(i + 1).to_string()]) } else { tr.name.clone() };
                        let drums = tr.channels.contains(&9);
                        let label = if drums { format!("{name} 🥁") } else { name };
                        if ui.radio(mi.track == i, label).clicked() {
                            mi.track = i;
                            mi.use_lyrics = !tr.lyrics.is_empty();
                        }
                        ui.label(tr.notes.to_string());
                        ui.label(format!("{} – {}", song::midi_name(tr.lo as i32), song::midi_name(tr.hi as i32)));
                        ui.label(if tr.lyrics.is_empty() { "—".to_string() } else { "✔".to_string() });
                        ui.label(format!("{:.0} %", tr.polyphony * 100.0));
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.checkbox(&mut mi.use_tempo, tf("Usar el tempo del MIDI ({} ppm) y empezar en 0", &[format!("{:.1}", mi.midi.bpm())]))
                .on_hover_text(t("Si no, las notas se colocan con el BPM y GAP actuales (los del audio analizado)"));
            ui.horizontal(|ui| {
                ui.label(t("Desfase"));
                ui.add(egui::DragValue::new(&mut mi.offset_ms).speed(5.0).suffix(" ms"));
                if let Some(tr) = self.pitch_track() {
                    // the first sung moment in the audio vs. the first MIDI note
                    let first_voice = tr.midi.iter().position(|m| !m.is_nan()).map(analysis::frame_time);
                    let mel = mi.midi.melody(mi.track);
                    if let (Some(v), Some(n)) = (first_voice, mel.first()) {
                        if ui.button(t("Alinear con la voz del audio")).clicked() {
                            mi.offset_ms = ((v - mi.midi.sec(n.start)) * 1000.0) as f32;
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("Transportar"));
                ui.add(egui::DragValue::new(&mut mi.transpose).range(-24..=24).suffix(t(" semitonos")));
                if ui.small_button(t("−1 octava")).clicked() {
                    mi.transpose -= 12;
                }
                if ui.small_button(t("+1 octava")).clicked() {
                    mi.transpose += 12;
                }
            });
            let has_lyrics = !mi.midi.tracks[mi.track].lyrics.is_empty();
            ui.add_enabled(has_lyrics, egui::Checkbox::new(&mut mi.use_lyrics, t("Usar la letra del MIDI (archivos .kar)")));
            ui.checkbox(&mut mi.replace, t("Reemplazar las notas actuales del cantante"));
            let mel = mi.midi.melody(mi.track);
            ui.label(RichText::new(tf("Se importarán {} notas", &[mel.len().to_string()])).color(self.th.dim));
            if ui.add_enabled(!mel.is_empty(), egui::Button::new(RichText::new(t("Importar")).strong()).fill(self.th.accent.linear_multiply(0.5))).clicked() {
                apply = true;
            }
        });
        if apply {
            self.apply_midi(&mi);
        } else if open {
            self.midi_import = Some(mi);
        }
    }

    fn apply_midi(&mut self, mi: &MidiImport) {
        let mel = mi.midi.melody(mi.track);
        let lyrics = if mi.use_lyrics { mi.midi.lyric_for(mi.track, &mel) } else { vec![None; mel.len()] };
        self.push_undo();
        if mi.use_tempo {
            self.song.bpm = (mi.midi.bpm() * self.settings.bpm_multiplier * 100.0).round() / 100.0;
            self.bpm_edit = self.song.bpm;
            self.song.gap = 0.0;
        }
        let off = mi.offset_ms as f64 / 1000.0;
        let p = self.active_player;
        if mi.replace {
            self.song.notes.retain(|n| n.player != p);
        }
        let mut new = vec![];
        for (k, n) in mel.iter().enumerate() {
            let s0 = mi.midi.sec(n.start) + off;
            let s1 = mi.midi.sec(n.end) + off;
            let b0 = self.song.sec_to_beat(s0).round() as i32;
            let b1 = (self.song.sec_to_beat(s1).round() as i32).max(b0 + 1);
            let (mut text, mut nl) = (String::new(), false);
            if let Some(Some((s, line))) = lyrics.get(k) {
                text = s.clone();
                nl = *line;
            }
            let ends_line = text.ends_with('\n');
            let text = text.trim_end_matches('\n').to_string();
            // syllables written as "can-" continue in the next note
            let text = if let Some(s) = text.strip_suffix('-') { s.to_string() } else { text };
            let mut note = Note::new(b0, b1 - b0, n.key as i32 + mi.transpose - 60, if text.is_empty() { "~" } else { &text });
            note.player = p;
            new.push((note, nl, ends_line));
        }
        // phrases: from the lyrics, or from pauses
        let pause_beats = (self.settings.phrase_gap_s as f64 / self.song.beat_to_sec(1.0).max(1e-6)).max(2.0) as i32;
        let n = new.len();
        let lyric_lines = new.iter().any(|x| x.1 || x.2);
        let mut count = 0;
        for k in 0..n {
            count += 1;
            let brk = if lyric_lines {
                new[k].2 || new.get(k + 1).map(|x| x.1).unwrap_or(false)
            } else {
                let gap = new.get(k + 1).map(|x| x.0.start - new[k].0.end()).unwrap_or(0);
                gap >= pause_beats || count >= self.settings.max_line_notes
            };
            if brk && k + 1 < n {
                new[k].0.line_break_after = true;
                count = 0;
            }
        }
        let had_lyrics = new.iter().any(|x| x.0.text != "~");
        for (note, _, _) in new {
            self.song.notes.push(note);
        }
        self.song.sort_notes();
        if had_lyrics {
            self.lyrics = song::lyrics_from_notes(&self.song, p);
        }
        self.selected.clear();
        self.fit_pending = true;
        self.dirty = true;
        self.screen = Screen::Editor;
        if self.step == 0 {
            self.step = 1;
        }
        self.status = tf("MIDI importado: {} notas", &[n.to_string()]);
    }

    pub(super) fn export_midi(&mut self) {
        let base = self.default_name();
        let dialog = rfd::FileDialog::new().set_file_name(format!("{base}.mid")).add_filter("MIDI", &["mid"]);
        let dialog = match &self.project_dir {
            Some(d) => dialog.set_directory(d),
            None => dialog,
        };
        let Some(p) = dialog.save_file() else { return };
        let mut idx = self.player_note_indices();
        idx.sort_by_key(|&i| self.song.notes[i].start);
        let notes: Vec<(f64, f64, u8, String)> = idx
            .iter()
            .map(|&i| {
                let n = &self.song.notes[i];
                let mut text = if n.is_hold() { String::new() } else { n.text.clone() };
                if n.line_break_after {
                    text.push('\n');
                }
                (
                    self.song.beat_to_sec(n.start as f64),
                    self.song.beat_to_sec(n.end() as f64),
                    (n.pitch + 60).clamp(0, 127) as u8,
                    text,
                )
            })
            .collect();
        let quarter = (self.song.bpm / self.settings.bpm_multiplier.max(1.0)).max(1.0);
        match std::fs::write(&p, crate::midi::write(quarter, &notes)) {
            Ok(_) => self.status = tf("Guardado: {}", &[p.display().to_string()]),
            Err(e) => self.status = tf("Error: {}", &[e.to_string()]),
        }
    }

    // ================================================================ send to UltraStar

    pub(super) fn ultrastar_dir_label(&self) -> String {
        match &self.ultrastar_dir {
            Some(d) => d.display().to_string(),
            None => t("sin elegir").to_string(),
        }
    }

    pub(super) fn choose_ultrastar_dir(&mut self) -> bool {
        let mut dialog = rfd::FileDialog::new().set_title(t("Carpeta de canciones de UltraStar"));
        if let Some(d) = self.ultrastar_dir.clone().or_else(|| crate::project::detect_song_dirs().into_iter().next()) {
            dialog = dialog.set_directory(d);
        }
        match dialog.pick_folder() {
            Some(d) => {
                self.ultrastar_dir = Some(d);
                self.save_config();
                true
            }
            None => false,
        }
    }

    /// Copy the song (txt, audio, video, images) into UltraStar's songs folder.
    pub(super) fn send_to_ultrastar(&mut self) {
        if self.ultrastar_dir.is_none() {
            let found = crate::project::detect_song_dirs();
            if let Some(d) = found.first() {
                self.ultrastar_dir = Some(d.clone());
                self.save_config();
            } else if !self.choose_ultrastar_dir() {
                return;
            }
        }
        let Some(base) = self.ultrastar_dir.clone() else { return };
        // keep the project itself up to date too
        if self.project_dir.is_some() {
            self.save_txt(false);
        }
        if let Some(dir) = self.export_to(&base, false) {
            self.status = tf("✔ Copiada a {}. Abre UltraStar y actualiza la lista de canciones.", &[dir.display().to_string()]);
        }
    }

    // ================================================================ full-screen preview

    pub(super) fn enter_preview(&mut self, ctx: &egui::Context) {
        self.preview = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        if !self.player.playing {
            // start from the beginning of the current phrase
            let beat = self.song.sec_to_beat(self.player.position());
            let lines = self.song.lines(self.active_player);
            let start = lines
                .iter()
                .find(|l| l.last().map(|&i| self.song.notes[i].end() as f64 > beat).unwrap_or(false))
                .and_then(|l| l.first())
                .map(|&i| self.song.beat_to_sec(self.song.notes[i].start as f64) - 2.0)
                .unwrap_or(0.0);
            self.player.seek_paused(start.max(0.0));
            self.toggle_play();
        }
    }

    pub(super) fn exit_preview(&mut self, ctx: &egui::Context) {
        self.preview = false;
        self.pv.stream = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    fn preview_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let cover = if self.look.cover_bg { self.cover_src.clone() } else { None };
        let src = self.background_src.clone().or(cover)?;
        if let Some((p, tex)) = &self.preview_tex {
            if *p == src {
                return Some(tex.clone());
            }
        }
        let img = image::open(&src).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        let tex = ctx.load_texture("preview_bg", ci, egui::TextureOptions::LINEAR);
        self.preview_tex = Some((src, tex.clone()));
        Some(tex)
    }

    pub(super) fn preview_ui(&mut self, ctx: &egui::Context) {
        let bg_tex = self.preview_texture(ctx);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::BLACK)).show(ctx, |ui| {
            let full = ui.max_rect();
            let p = ui.painter_at(full);
            // background: the video when there is one, else the picture
            let video = self.preview_video(ui.ctx(), &p, full);
            match &bg_tex {
                _ if video => {}
                Some(tex) => {
                    let sz = tex.size_vec2();
                    let scale = (full.width() / sz.x).max(full.height() / sz.y);
                    let r = Rect::from_center_size(full.center(), sz * scale);
                    p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), self.look.shade());
                }
                None => {
                    // drawn by the program: a few shapes, about 30 times a second
                    let seed = super::scenes::song_seed(&self.song.artist, &self.song.title);
                    let clock = ui.input(|i| i.time) as f32;
                    let crotchet = (self.song.sec_to_beat(self.player.position()) / 4.0) as f32;
                    super::scenes::paint(&p, full, self.look.scene, seed, clock, crotchet);
                    if self.look.scene != super::scenes::PLAIN {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    }
                }
            }
            let pos = self.player.position();
            let beat = self.song.sec_to_beat(pos);
            let lines = self.song.lines(self.active_player);
            let cur = self.song.line_at(&lines, beat);
            let white = Color32::WHITE;
            let dim = Color32::from_gray(150);
            let mut look = self.look.clone();
            if self.kiosk_on() {
                look.lyrics = look.lyrics_kiosk;
            }
            // header
            if look.header {
                let title = format!("{} — {}", self.song.artist, self.song.title);
                p.text(full.min + Vec2::new(30.0, 24.0), Align2::LEFT_TOP, title, FontId::proportional(22.0), white);
                let dur = self.duration().max(1.0);
                let bar = Rect::from_min_size(Pos2::new(full.min.x + 30.0, full.min.y + 60.0), Vec2::new(full.width() * 0.35, 6.0));
                p.rect_filled(bar, 3.0, Color32::from_white_alpha(40));
                p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * (pos / dur).clamp(0.0, 1.0) as f32, 6.0)), 3.0, self.th.accent);
            }
            // a request: «¡Le toca a Marta!» for the first seconds of the song
            if self.in_game() {
                let since = self.game.turn_at.map(|a| a.elapsed().as_secs_f32()).unwrap_or(99.0);
                if let Some(who) = self.requested_by(self.game.current).filter(|_| since < TURN_S) {
                    let fade = ((TURN_S - since) / 0.8).clamp(0.0, 1.0);
                    let txt = tf("🎤 ¡Le toca a {}!", &[who.to_string()]);
                    paint_banner(&p, Pos2::new(full.center().x, full.min.y + full.height() * 0.3), &txt, 64.0, GOLD, fade);
                    ui.ctx().request_repaint();
                }
            }
            // a duel: a live scoreboard at the top that leans towards whoever is winning
            let duel = self.duel_on();
            if duel {
                self.paint_duel(&p, full);
            }
            // every player's score, top right, in their colour
            let many = self.players() > 1;
            let mut sy = full.min.y + 24.0;
            // big, to be read from the sofa: and bigger still on big screens
            let grow = (full.height() / 900.0).clamp(1.0, 1.8);
            // with many players, smaller: the column stays in about the top quarter of the
            // screen so it doesn't cover the notes (a box is about 1.56 × its letter size high)
            let n_scores = self.players().max(1) as f32;
            let fit = ((full.height() * 0.26 / n_scores - 10.0) / 1.56).max(22.0);
            // where the column of scores starts: the notes end before it, never under it
            let mut score_left = f32::INFINITY;
            for k in 0..if duel { 0 } else { self.players() } {
                if let Some(s) = self.score_of(k) {
                    let (txt, col, size) = if many { (format!("{}  {s}", self.singers[k].name), self.singers[k].col(), (40.0 * grow).min(fit)) } else { (format!("{s}"), GOLD, 56.0 * grow) };
                    let r = paint_score_box(&p, Pos2::new(full.max.x - 30.0, sy), Align2::RIGHT_TOP, &txt, size * look.score_size, col);
                    sy = r.max.y + 10.0 * look.score_size;
                    if many && look.score_room {
                        score_left = score_left.min(r.min.x);
                    }
                }
            }
            // the notes of the current phrase: shared by everybody, or one lane per player
            let down = look.lane_low * 0.06;
            let margin = (1.0 - look.box_w) / 2.0;
            let (left, right) = (full.min.x + full.width() * margin, (full.max.x - full.width() * margin).min(score_left - 24.0));
            let n_s = self.players();
            // the notes' area, taller or shorter around its middle
            let span = |a: f32, b: f32| {
                let (mid, half) = ((a + b) / 2.0 + down, (b - a) / 2.0 * look.box_h);
                (full.min.y + full.height() * (mid - half).max(0.09), full.min.y + full.height() * (mid + half).min(0.80))
            };
            let box_fill = match look.box_bg {
                0 => Color32::TRANSPARENT,
                1 => Color32::from_black_alpha(70),
                _ => Color32::from_black_alpha(150),
            };
            // «Solo escuchar»: just the lyrics and the video, no notes
            let listening = self.screen == Screen::Game && self.game.listen;
            if listening {
            } else if (look.split || duel) && n_s > 1 && !self.pass_on() {
                let (top, bottom) = span(0.15, 0.64);
                let gap = 8.0;
                let band_h = ((bottom - top) - gap * (n_s - 1) as f32) / n_s as f32;
                for k in 0..n_s {
                    let y0 = top + k as f32 * (band_h + gap);
                    let band = Rect::from_min_max(Pos2::new(left - 14.0, y0), Pos2::new(right + 14.0, y0 + band_h));
                    let col = self.singers[k].col();
                    p.rect_filled(band, 8.0, box_fill);
                    if look.box_border {
                        p.rect_stroke(band, 8.0, Stroke::new(1.5_f32, col.linear_multiply(0.7)), StrokeKind::Inside);
                    }
                    p.rect_filled(Rect::from_min_size(band.min, Vec2::new(4.0, band.height())), 2.0, col);
                    p.text(band.min + Vec2::new(10.0, 4.0), Align2::LEFT_TOP, &self.singers[k].name, FontId::proportional(14.0), col);
                    // in a duet each player sees the notes of the singer they do
                    let part = if self.song.duet { self.singers[k].part } else { self.active_player };
                    let my_lines = if part == self.active_player { lines.clone() } else { self.song.lines(part) };
                    let my_cur = self.song.line_at(&my_lines, beat);
                    if let Some(line) = my_lines.get(my_cur) {
                        let lane = Rect::from_min_max(Pos2::new(left, y0 + band_h * 0.12), Pos2::new(right, y0 + band_h * 0.92));
                        self.paint_phrase(&p, lane, line, beat, &[k], &look);
                    }
                    if let (true, Some(prev)) = (look.rating, my_cur.checked_sub(1).and_then(|c| my_lines.get(c))) {
                        self.paint_rating(&p, band.shrink2(Vec2::new(14.0, 6.0)), prev, beat, &[k], true);
                    }
                }
            } else if let Some(line) = lines.get(cur) {
                let (top, bottom) = span(0.22, 0.62);
                let lane = Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom));
                let frame = lane.expand2(Vec2::new(14.0, 12.0));
                p.rect_filled(frame, 10.0, box_fill);
                if look.box_border {
                    p.rect_stroke(frame, 10.0, Stroke::new(1.5_f32, Color32::from_white_alpha(90)), StrokeKind::Inside);
                }
                // «Pasa el micro»: the notes of the phrase are of whoever's turn it is
                let all: Vec<usize> = match line.first().filter(|_| self.pass_on()).and_then(|&i| self.turn_at_beat(self.song.notes[i].start)) {
                    Some(k) => vec![k],
                    None => (0..n_s).collect(),
                };
                self.paint_phrase(&p, lane, line, beat, &all, &look);
                if let (true, Some(prev)) = (look.rating, cur.checked_sub(1).and_then(|c| lines.get(c))) {
                    self.paint_rating(&p, frame, prev, beat, &all, false);
                }
            }
            // lyrics: current line with the sung part coloured, then the next line
            // a new line fades and slides in for a moment after the one before it ends
            let appear = if look.fade && cur > 0 {
                let prev_end = self.song.line_end(&lines[cur - 1]) as f64;
                ((pos - self.song.beat_to_sec(prev_end)) / 0.35).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            let base_y = 0.72 + look.lyric_y * 0.17;
            // where each of the two lines goes and how big: a long line at a big size shrinks to
            // fit the width, and big lyrics move up so they never leave the screen
            let mut rows: Vec<(usize, f32, f32, f32)> = vec![];
            // the same share of the screen on any screen (a laptop, a TV…): sizes are for one
            // about 900 points high
            let screen_k = (full.height() / 900.0).clamp(0.6, 2.4);
            for (k, li) in [cur, cur + 1].iter().enumerate() {
                let Some(line) = lines.get(*li) else { continue };
                if k == 1 && !look.next_line {
                    continue;
                }
                let mut size = if k == 0 { 46.0 } else { 30.0 } * look.lyrics * screen_k;
                let txt: String = line.iter().map(|&i| lyric_text(&self.song.notes[i])).collect();
                let txt = if look.upper { txt.to_uppercase() } else { txt };
                let mut w = ui.fonts(|f| f.layout_no_wrap(txt, FontId::proportional(size), Color32::WHITE).size().x);
                let room = full.width() * 0.92;
                if w > room {
                    size *= room / w;
                    w = room;
                }
                let gap = (0.10 * look.lyrics).clamp(0.07, 0.14);
                let yy = full.min.y + full.height() * if k == 0 { base_y } else { (base_y + gap).min(0.965) };
                rows.push((*li, size, yy, w));
            }
            // the next line must clear the current one, then the whole block stays on screen
            if rows.len() == 2 {
                let need = rows[0].2 + rows[0].1 * 0.62 + rows[1].1 * 0.62;
                if rows[1].2 < need {
                    rows[1].2 = need;
                }
            }
            let bottom = rows.iter().map(|r| r.2 + r.1 * 0.62).fold(f32::MIN, f32::max);
            let lift = (bottom - (full.max.y - 10.0)).max(0.0);
            for r in rows.iter_mut() {
                r.2 -= lift;
            }
            if look.band > 0 && !rows.is_empty() {
                let top = rows[0].2 - rows[0].1 * 0.75;
                let low = rows.iter().map(|r| r.2 + r.1 * 0.72).fold(f32::MIN, f32::max).min(full.max.y);
                let band = Rect::from_min_max(Pos2::new(full.min.x, top), Pos2::new(full.max.x, low));
                let a = if look.band == 1 { 110.0 } else { 175.0 };
                p.rect_filled(band, 0.0, Color32::from_black_alpha(a as u8));
                let edge = Color32::from_white_alpha(if look.band == 1 { 25 } else { 40 });
                p.line_segment([band.left_top(), band.right_top()], Stroke::new(1.0_f32, edge));
                p.line_segment([band.left_bottom(), band.right_bottom()], Stroke::new(1.0_f32, edge));
            }
            let lyr_top = rows.first().map(|r| r.2).unwrap_or(full.min.y + full.height() * base_y);
            for (k, &(li, size, yy, w)) in rows.iter().enumerate() {
                let line = &lines[li];
                let slide = (1.0 - appear) * 18.0;
                let yy = yy + slide;
                let sung = look.sung_color(self.th.accent);
                let colors = if k == 0 { [sung, sung, white] } else { [dim, dim, dim] };
                let colors = colors.map(|c| c.gamma_multiply(appear.max(0.05)));
                let b = if k == 0 { beat } else { f64::MIN };
                // «Letra a ciegas»: this phrase is sung from memory
                if self.blind_on() && line.first().is_some_and(|&i| self.hidden_at_beat(self.song.notes[i].start)) {
                    let txt = if k == 0 { t("🙈 ¡De memoria!") } else { t("🙈 (la siguiente, de memoria)") };
                    let font = FontId::proportional(size * if k == 0 { 0.8 } else { 0.7 });
                    let col = if k == 0 { GOLD } else { dim };
                    p.text(Pos2::new(full.center().x + 2.0, yy + 2.0), Align2::CENTER_CENTER, txt, font.clone(), Color32::from_black_alpha(210));
                    p.text(Pos2::new(full.center().x, yy), Align2::CENTER_CENTER, txt, font, col.gamma_multiply(appear.max(0.05)));
                    continue;
                }
                if k == 0 && look.lyric_lead {
                    self.paint_lyric_lead(&p, full, line, beat, full.center().x - w / 2.0, yy, size);
                }
                self.paint_lyric_line(ui, &p, line, b, size, full.center().x, yy, true, colors, true);
            }
            self.paint_turns(&p, full, pos, &lines, cur);
            self.paint_practice(&p, full, beat, &lines, cur);
            if look.countdown {
                self.paint_countdown(&p, full, &lines, cur, pos, lyr_top - 52.0 * look.lyrics * (full.height() / 900.0).clamp(0.6, 2.4));
            }
            if look.keys {
                p.text(
                    Pos2::new(full.center().x, full.min.y + 28.0),
                    Align2::CENTER_CENTER,
                    if self.players() == 0 { t("Espacio: reproducir / pausa · Flechas: ±5 s · Esc: salir") } else { t("Espacio: reproducir / pausa · Flechas: ±5 s · M: micrófono · Esc: salir") },
                    FontId::proportional(14.0),
                    Color32::from_white_alpha(120),
                );
            }
            self.preview_video_bar(ui, full);
        });
    }

    /// «En la letra, una línea va llegando»: before phrase `line` starts, a line slides along the
    /// lyrics row from the left edge and reaches its first syllable (at `x0`) just on time.
    #[allow(clippy::too_many_arguments)]
    fn paint_lyric_lead(&self, p: &egui::Painter, full: Rect, line: &[usize], beat: f64, x0: f32, y: f32, size: f32) {
        let Some(&first) = line.first() else { return };
        let b0 = self.song.notes[first].start as f64;
        let spb = (self.song.beat_to_sec(b0) - self.song.beat_to_sec(b0 - 1.0)).max(1e-3);
        let lead_b = (LEAD_IN_S / spb).max(1.0);
        if beat >= b0 || beat < b0 - lead_b {
            return;
        }
        let k = (1.0 - (b0 - beat) / lead_b) as f32;
        let from = full.min.x + 24.0;
        let to = (x0 - size * 0.25).max(from);
        let x = from + (to - from) * k;
        let h = size * 0.5;
        let col = self.look.sung_color(self.th.accent);
        let a = 0.35 + 0.65 * k;
        // a soft trail behind it and the line itself, brighter as it arrives
        let t = (size / 46.0).clamp(0.8, 2.5);
        p.line_segment([Pos2::new(from, y), Pos2::new(x, y)], Stroke::new(5.0 * t, col.gamma_multiply(0.3 * a)));
        p.line_segment([Pos2::new(x, y - h), Pos2::new(x, y + h)], Stroke::new(20.0 * t, col.gamma_multiply(0.3 * a)));
        p.line_segment([Pos2::new(x, y - h), Pos2::new(x, y + h)], Stroke::new(7.0 * t, Color32::WHITE.gamma_multiply(a)));
    }

    /// Warn that the lyrics are about to start (at the beginning or after a long pause): how many
    /// seconds are left, then a big 3-2-1 over a bar that empties just as the first syllable comes.
    fn paint_countdown(&self, p: &egui::Painter, full: Rect, lines: &[Vec<usize>], cur: usize, pos: f64, y: f32) {
        let Some(&first) = lines.get(cur).and_then(|l| l.first()) else { return };
        let start = self.song.beat_to_sec(self.song.notes[first].start as f64);
        let prev_end = match cur.checked_sub(1).and_then(|c| lines.get(c)) {
            Some(l) => self.song.beat_to_sec(self.song.line_end(l) as f64),
            None => f64::MIN,
        };
        let wait = start - pos;
        // only after a real pause: between close phrases a warning would just get in the way
        if wait <= 0.0 || start - prev_end < COUNTDOWN_PAUSE || pos < prev_end {
            return;
        }
        let shadow = Color32::from_black_alpha(200);
        let cx = full.center().x;
        if wait > COUNTDOWN_S {
            let txt = tf("🎵 La letra empieza en {} s", &[(wait.ceil() as u32).to_string()]);
            let font = FontId::proportional(22.0);
            p.text(Pos2::new(cx + 1.5, y + 1.5), Align2::CENTER_CENTER, &txt, font.clone(), shadow);
            p.text(Pos2::new(cx, y), Align2::CENTER_CENTER, &txt, font, Color32::from_white_alpha(200));
            return;
        }
        let share = (wait / COUNTDOWN_S).clamp(0.0, 1.0) as f32;
        let col = self.look.sung_color(self.th.accent);
        // the bar shrinks towards its middle
        let w = 420.0 * share;
        let bar = Rect::from_center_size(Pos2::new(cx, y + 8.0), Vec2::new(w.max(6.0), 8.0));
        p.rect_filled(bar.expand(2.0), 5.0, shadow);
        p.rect_filled(bar, 4.0, col);
        // and the number of seconds left, popping a little on each new second
        let n = wait.ceil() as u32;
        let pop = 1.0 + 0.35 * (wait.fract() as f32).powi(3);
        let font = FontId::proportional(44.0 * pop);
        // left of the bar, so it does not cover the notes above
        let at = Pos2::new(cx - 210.0 - 44.0, y + 6.0);
        p.text(at + Vec2::new(2.0, 3.0), Align2::CENTER_CENTER, n.to_string(), font.clone(), shadow);
        p.text(at, Align2::CENTER_CENTER, n.to_string(), font, Color32::WHITE);
    }

    }

/// A score on a dark, rounded box edged in the player's colour, so it reads over any video.
/// `at` is the box's corner (or edge) given by `align`; returns the box.
fn paint_score_box(p: &egui::Painter, at: Pos2, align: Align2, txt: &str, size: f32, col: Color32) -> Rect {
    let font = FontId::proportional(size);
    let g = p.layout_no_wrap(txt.to_string(), font.clone(), col);
    let pad = Vec2::new(size * 0.45, size * 0.18);
    let boxr = align.anchor_size(at, g.size() + pad * 2.0);
    p.rect_filled(boxr.translate(Vec2::new(0.0, 3.0)), size * 0.35, Color32::from_black_alpha(90));
    p.rect_filled(boxr, size * 0.35, Color32::from_black_alpha(185));
    p.rect_stroke(boxr, size * 0.35, Stroke::new(2.0_f32, col.gamma_multiply(0.8)), egui::StrokeKind::Inside);
    let tp = boxr.min + pad;
    // drawn twice, a pixel apart, so it reads as bold
    p.text(tp + Vec2::new(2.0, 2.0), Align2::LEFT_TOP, txt, font.clone(), Color32::from_black_alpha(220));
    p.text(tp + Vec2::new(1.0, 0.0), Align2::LEFT_TOP, txt, font.clone(), col);
    p.text(tp, Align2::LEFT_TOP, txt, font, col);
    boxr
}

impl App {
    /// The duel's scoreboard: both names and scores, and a bar split by who is ahead.
    fn paint_duel(&self, p: &egui::Painter, full: Rect) {
        let (s0, s1) = (self.score_of(0).unwrap_or(0) as f32, self.score_of(1).unwrap_or(0) as f32);
        let (c0, c1) = (self.singers[0].col(), self.singers[1].col());
        let share = if s0 + s1 > 0.0 { s0 / (s0 + s1) } else { 0.5 };
        let w = (full.width() * 0.5).clamp(360.0, 900.0);
        let bar = Rect::from_center_size(Pos2::new(full.center().x, full.min.y + 106.0), Vec2::new(w, 18.0));
        let shadow = Color32::from_black_alpha(200);
        p.rect_filled(bar.expand(3.0), 10.0, shadow);
        let mid = bar.min.x + bar.width() * share;
        p.rect_filled(Rect::from_min_max(bar.min, Pos2::new(mid, bar.max.y)), 8.0, c0);
        p.rect_filled(Rect::from_min_max(Pos2::new(mid, bar.min.y), bar.max), 8.0, c1);
        p.line_segment([Pos2::new(mid, bar.min.y - 6.0), Pos2::new(mid, bar.max.y + 6.0)], Stroke::new(3.0_f32, Color32::WHITE));
        let name = |k: usize, s: f32| format!("{}  {}", self.singers[k].name, s as u32);
        for (txt, at, align, col) in [
            (name(0, s0), Pos2::new(bar.min.x, bar.min.y - 14.0), Align2::LEFT_BOTTOM, c0),
            (name(1, s1), Pos2::new(bar.max.x, bar.min.y - 14.0), Align2::RIGHT_BOTTOM, c1),
        ] {
            paint_score_box(p, at, align, &txt, 36.0 * (full.height() / 900.0).clamp(1.0, 1.8) * self.look.score_size, col);
        }
        p.text(Pos2::new(bar.center().x, bar.min.y - 8.0), Align2::CENTER_BOTTOM, "🔥", FontId::proportional(24.0), GOLD);
    }

    /// Share of phrase `line` that player `k` sang in tune (None if none of it is theirs).
    pub(super) fn phrase_share(&self, k: usize, line: &[usize]) -> Option<f32> {
        let (mut got, mut all) = (0.0_f32, 0.0_f32);
        for &i in line {
            let n = &self.song.notes[i];
            if n.kind == NoteKind::Freestyle || !self.sings_note(k, n) {
                continue;
            }
            let len = n.len.max(1) as f32;
            all += len;
            got += self.note_hit_by(k, i).unwrap_or(0.0) * len;
        }
        (all > 0.0).then(|| got / all)
    }

    /// Notes in a row player `k` has sung well, up to `beat`.
    fn streak_of(&self, k: usize, beat: f64) -> usize {
        let mut run = 0;
        for (i, n) in self.song.notes.iter().enumerate().rev() {
            if (n.end() as f64) > beat || n.kind == NoteKind::Freestyle || !self.sings_note(k, n) {
                continue;
            }
            if self.note_hit_by(k, i).unwrap_or(0.0) < BURST_HIT {
                break;
            }
            run += 1;
        }
        run
    }

    /// After a phrase ends: «¡Genial!» (and the streak) for each player in `who`, over `lane`.
    /// `inside` puts it in the top right corner of a player's own row.
    fn paint_rating(&self, p: &egui::Painter, lane: Rect, prev: &[usize], beat: f64, who: &[usize], inside: bool) {
        if prev.is_empty() || who.is_empty() {
            return;
        }
        let end = self.song.line_end(prev) as f64;
        let age = (self.song.beat_to_sec(beat) - self.song.beat_to_sec(end)) as f32;
        if !(0.0..RATING_S).contains(&age) {
            return;
        }
        let pop = 1.0 + 0.45 * (1.0 - (age / 0.22).min(1.0)).powi(2);
        let fade = ((RATING_S - age) / 0.5).clamp(0.0, 1.0);
        let shadow = Color32::from_black_alpha((210.0 * fade) as u8);
        let many = who.len() > 1;
        for (j, &k) in who.iter().enumerate() {
            let Some(share) = self.phrase_share(k, prev) else { continue };
            let Some((word, col)) = rating_of(share) else { continue };
            let streak = self.streak_of(k, beat);
            let mut txt = if many { format!("{}: {word}", self.singers[k].name) } else { word.to_string() };
            if streak >= STREAK_MIN {
                txt = format!("{txt}  🔥 {streak}");
            }
            let col = if many { self.singers[k].col() } else { col };
            let (at, align, size) = if inside {
                (Pos2::new(lane.max.x, lane.min.y + 2.0 - age * 8.0), Align2::RIGHT_TOP, (lane.height() * 0.32).clamp(18.0, 34.0))
            } else {
                let cx = lane.min.x + lane.width() * (j as f32 + 1.0) / (who.len() as f32 + 1.0);
                (Pos2::new(cx, lane.min.y - 22.0 - age * 10.0), Align2::CENTER_BOTTOM, if many { 28.0 } else { 40.0 })
            };
            let font = FontId::proportional(size * pop);
            p.text(at + Vec2::new(2.0, 3.0), align, &txt, font.clone(), shadow);
            p.text(at + Vec2::new(1.0, 0.0), align, &txt, font.clone(), col.gamma_multiply(fade));
            p.text(at, align, &txt, font, col.gamma_multiply(fade));
        }
    }

    /// Draw the notes of one phrase in `lane`, with how much of each note the players in `who`
    /// hit and what their microphones heard.
    fn paint_phrase(&self, p: &egui::Painter, lane: Rect, line: &[usize], beat: f64, who: &[usize], look: &super::look::Look) {
        let b0 = self.song.notes[line[0]].start as f64;
        let b1 = self.song.line_end_or(line, 1) as f64;
        let lo = line.iter().map(|&i| self.song.notes[i].pitch).min().unwrap_or(0);
        let hi = line.iter().map(|&i| self.song.notes[i].pitch).max().unwrap_or(0);
        let mid = (lo + hi) as f32 / 2.0;
        let range = ((hi - lo) as f32 + 4.0).max(12.0);
        // «va llegando»: a strip on the left where the singing line comes in before the phrase
        let zone = if look.lead_in { (lane.width() * 0.1).min(140.0) } else { 0.0 };
        let lead_b = {
            let spb = (self.song.beat_to_sec(b0) - self.song.beat_to_sec(b0 - 1.0)).max(1e-3);
            (LEAD_IN_S / spb).max(1.0)
        };
        let x = |b: f64| lane.min.x + zone + ((b - b0) / (b1 - b0).max(1.0)) as f32 * (lane.width() - zone);
        let y = |m: f32| lane.center().y - (m - mid) / range * lane.height();
        let h = (lane.height() / range * 0.9 * look.note_size).clamp(5.0, 44.0);
        // guide lines every two semitones, like a stave
        if look.guides {
            let mut m = (mid - range / 2.0).ceil();
            while m <= mid + range / 2.0 {
                if (m as i32).rem_euclid(2) == 0 {
                    p.line_segment([Pos2::new(lane.min.x, y(m)), Pos2::new(lane.max.x, y(m))], Stroke::new(1.0_f32, Color32::from_white_alpha(22)));
                }
                m += 1.0;
            }
        }
        let many = self.players() > 1;
        // the notes are one player's (their own lane, or a single player): use their colour
        let own = if who.len() == 1 { self.singers.get(who[0]).map(super::singers::Singer::col) } else { None };
        let note_rect = |n: &song::Note| Rect::from_min_max(Pos2::new(x(n.start as f64), y(n.pitch as f32) - h / 2.0), Pos2::new(x(n.end() as f64) - 2.0, y(n.pitch as f32) + h / 2.0));
        for &i in line {
            let n = &self.song.notes[i];
            let r = note_rect(n);
            // a lane of one player: the normal notes take that player's colour (golden and rap
            // notes keep theirs, so they still stand out)
            let col = match n.kind {
                NoteKind::Golden | NoteKind::RapGolden => GOLD,
                NoteKind::Rap => RAP,
                _ => own.unwrap_or(NOTE_BLUE),
            };
            if n.kind == NoteKind::Freestyle {
                p.rect_stroke(r, h / 2.0, Stroke::new(2.0_f32, Color32::from_white_alpha((220.0 * look.notes) as u8)), StrokeKind::Inside);
            } else if look.pale {
                // switched off: whitish with only a hint of its colour
                let off = lighten(col, 0.78);
                p.rect(r, h / 2.0, off.linear_multiply(look.notes * 0.75), Stroke::new(2.0_f32, lighten(col, 0.55).linear_multiply((look.notes * 1.4).min(1.0))), StrokeKind::Inside);
            } else {
                p.rect(r, h / 2.0, col.linear_multiply(look.notes), Stroke::new(2.0_f32, col.linear_multiply((look.notes * 1.6).min(1.0))), StrokeKind::Inside);
            }
            // how much of the note each player hit: one band per player
            let band = r.height() / who.len().max(1) as f32;
            for (row, &k) in who.iter().enumerate() {
                if let Some(hit) = self.note_hit_by(k, i) {
                    // on notes already in the player's colour the sung part is a lighter shade
                    let col = if look.pale {
                        // switched on: the note's own strong colour (the player's when several share it)
                        match n.kind {
                            NoteKind::Golden | NoteKind::RapGolden => GOLD,
                            NoteKind::Rap => RAP,
                            _ if own.is_none() && many => self.singers[k].col(),
                            _ => own.unwrap_or(NOTE_BLUE),
                        }
                    } else {
                        match own {
                            Some(c) => lighten(c, 0.55),
                            None if many => self.singers[k].col(),
                            None => RAP,
                        }
                    };
                    let hr = Rect::from_min_size(Pos2::new(r.min.x, r.min.y + band * row as f32), Vec2::new(r.width() * hit, band));
                    let a = if look.pale { 1.0 } else { 0.85 };
                    p.rect_filled(hr, if who.len() > 1 { 2.0 } else { h / 2.0 }, col.linear_multiply(a));
                }
            }
        }
        // what the microphones heard
        if look.voice {
            let t0 = self.song.beat_to_sec(b0);
            for &k in who {
                let Some(singer) = self.singers.get(k) else { continue };
                let a = singer.sing.partition_point(|s| s.0 < t0);
                for &(ts, m) in &singer.sing[a..] {
                    let bt = self.song.sec_to_beat(ts);
                    if bt > b1 {
                        break;
                    }
                    let near = line.iter().map(|&i| &self.song.notes[i]).find(|n| (n.start as f64) <= bt && bt < n.end() as f64);
                    let Some(n) = near else { continue };
                    let dm = self.sung_at(m, n) - 60.0;
                    let ok = self.sung_ok(m, n);
                    // (in «Estricto» an octave away: at the edge, not over the lyrics)
                    let py = if self.strict() { y(dm).clamp(lane.min.y, lane.max.y) } else { y(dm) };
                    p.circle_filled(Pos2::new(x(bt), py), 3.0, self.sung_color(k, ok));
                }
            }
        }
        // «Estricto»: the right note in the wrong octave, said beside what is being sung
        for (row, &k) in who.iter().enumerate() {
            let Some(o) = self.octave_off(k, self.song.beat_to_sec(beat)).filter(|_| (b0..=b1).contains(&beat)) else { continue };
            let what = if o < 0 { t("⬆ Una octava más arriba") } else { t("⬇ Una octava más abajo") };
            let txt = if who.len() > 1 { format!("{}: {what}", self.singers[k].name) } else { what.to_string() };
            let font = FontId::proportional((lane.height() * 0.16).clamp(16.0, 30.0));
            let g = p.layout_no_wrap(txt, font, Color32::from_rgb(255, 190, 90));
            // towards where the voice has to go
            let step = (g.size().y + 6.0) * row as f32;
            let top = if o < 0 { lane.min.y + step } else { lane.max.y - g.size().y - step };
            // after the line, or before it near the end: the scores are on the right
            let limit = lane.min.x + lane.width() * 0.78;
            let after = x(beat) + 16.0;
            let left = if after + g.size().x <= limit { after } else { (x(beat) - 16.0).min(limit) - g.size().x };
            let at = Pos2::new(left.max(lane.min.x), top);
            p.rect_filled(Rect::from_min_size(at, g.size()).expand2(Vec2::new(8.0, 3.0)), 6.0, Color32::from_black_alpha(190));
            p.galley(at, g, Color32::WHITE);
        }
        // effects: everything comes from what the microphones recorded and the clock, so they
        // stay right after a pause or a jump
        let now = self.song.beat_to_sec(beat);
        if look.bursts {
            for &i in line {
                let n = &self.song.notes[i];
                let age = (now - self.song.beat_to_sec(n.end() as f64)) as f32;
                if n.kind == NoteKind::Freestyle || !(0.0..BURST_S).contains(&age) {
                    continue;
                }
                let best = who.iter().filter_map(|&k| self.note_hit_by(k, i).map(|hit| (hit, k))).max_by(|a, b| a.0.total_cmp(&b.0));
                let Some((hit, k)) = best.filter(|b| b.0 >= BURST_HIT) else { continue };
                let life = age / BURST_S;
                let fade = (1.0 - life).powf(1.4);
                let golden = matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden);
                let col = if golden { GOLD } else { lighten(self.singers[k].col(), 0.45) };
                let r = note_rect(n);
                p.rect_filled(r, h / 2.0, Color32::from_white_alpha((105.0 * fade * hit) as u8));
                let grow = 4.0 + life * 26.0;
                p.rect_stroke(r.expand(grow), h / 2.0 + grow, Stroke::new(3.5 * fade, col.gamma_multiply(fade)), StrokeKind::Outside);
                if golden {
                    for j in 0..12 {
                        let a = j as f32 / 12.0 * std::f32::consts::TAU + 0.3;
                        let d = Vec2::new(a.cos(), a.sin());
                        let (r0, r1) = (h * 0.6 + life * 30.0, h * 0.6 + 12.0 + life * 60.0);
                        p.line_segment([r.center() + d * r0, r.center() + d * r1], Stroke::new(2.5 * fade, GOLD.gamma_multiply(fade)));
                    }
                }
            }
        }
        if look.sparks {
            for &k in who {
                let Some(singer) = self.singers.get(k) else { continue };
                let a = singer.sing.partition_point(|s| s.0 < now - SPARK_S);
                let b = singer.sing.partition_point(|s| s.0 <= now);
                for &(ts, m) in &singer.sing[a..b] {
                    let bt = self.song.sec_to_beat(ts);
                    let near = line.iter().map(|&i| &self.song.notes[i]).find(|n| (n.start as f64) <= bt && bt < n.end() as f64);
                    let Some(n) = near.filter(|n| n.kind != NoteKind::Freestyle && self.sung_ok(m, n)) else { continue };
                    // a few of the heard moments throw a spark, always the same ones
                    let seed = ts.to_bits() ^ ((k as u64 + 1) << 56);
                    if rnd(seed) > 0.45 {
                        continue;
                    }
                    let age = (now - ts) as f32;
                    let life = age / SPARK_S as f32;
                    let from = Pos2::new(x(bt), y(self.sung_at(m, n) - 60.0));
                    let v = Vec2::new((rnd(seed ^ 1) - 0.5) * 110.0, -(60.0 + rnd(seed ^ 2) * 110.0));
                    let at = from + v * age + Vec2::new(0.0, 160.0 * age * age);
                    let golden = matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden);
                    let base = if golden { GOLD } else { lighten(singer.col(), 0.5) };
                    let c = base.gamma_multiply((1.0 - life).max(0.0).powf(1.3));
                    let rad = (1.0 - life) * if golden { 3.5 } else { 2.6 } + 0.7;
                    p.circle_filled(at, rad, c);
                    if golden {
                        let s = Stroke::new(1.3_f32, c);
                        p.line_segment([at - Vec2::new(rad * 2.4, 0.0), at + Vec2::new(rad * 2.4, 0.0)], s);
                        p.line_segment([at - Vec2::new(0.0, rad * 2.4), at + Vec2::new(0.0, rad * 2.4)], s);
                    }
                }
            }
        }
        if look.lead_in {
            if beat >= b0 - lead_b && beat <= b1 {
                // before the phrase it slides across the strip and lands on the first note
                let (px, a) = if beat < b0 {
                    let k = (1.0 - (b0 - beat) / lead_b) as f32;
                    (lane.min.x + zone * k, (60.0 + 140.0 * k) as u8)
                } else {
                    (x(beat), 200)
                };
                let col = look.sung_color(self.th.accent);
                p.line_segment([Pos2::new(px, lane.min.y), Pos2::new(px, lane.max.y)], Stroke::new(12.0_f32, col.gamma_multiply(0.3 * a as f32 / 200.0)));
                p.line_segment([Pos2::new(px, lane.min.y), Pos2::new(px, lane.max.y)], Stroke::new(4.0_f32, Color32::from_white_alpha(a)));
            }
        } else if beat >= b0 - 4.0 && beat <= b1 {
            let px = x(beat.max(b0));
            p.line_segment([Pos2::new(px, lane.min.y), Pos2::new(px, lane.max.y)], Stroke::new(2.0_f32, Color32::from_white_alpha(140)));
        }
    }

    /// Draw one karaoke line centred on `y`, starting at `x` (or centred on `x` when `centered`).
    /// Sung syllables use `colors[0]`, the one being sung fills from left to right with `colors[1]`
    /// (and grows if «Letra que crece al cantar» is on), the rest use `colors[2]`. A syllable that
    /// grows takes more room and moves its neighbours aside, so it never covers another word.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_lyric_line(&self, ui: &egui::Ui, p: &egui::Painter, line: &[usize], beat: f64, size: f32, x: f32, y: f32, centered: bool, colors: [Color32; 3], shadow: bool) {
        struct Item {
            txt: String,
            font: FontId,
            w: f32,
            scale: f32,
            prog: f32,
            active: bool,
            sung: bool,
            golden: bool,
        }
        let is_hold = |i: usize| self.song.notes[i].is_hold();
        let mut items: Vec<Item> = vec![];
        for (k, &i) in line.iter().enumerate() {
            // «~» continues the syllable before it: it is drawn together with that syllable
            if is_hold(i) {
                continue;
            }
            let n = &self.song.notes[i];
            let mut txt = if shadow && self.look.upper { lyric_text(n).to_uppercase() } else { lyric_text(n) };
            // a melisma: the syllable lasts until the end of the «~» notes that follow it, and
            // shows them as UltraStar does («ca~~da»), keeping any space the file has after them
            let mut span = n.clone();
            for &j in line[k + 1..].iter().take_while(|&&j| is_hold(j)) {
                span.len = self.song.notes[j].end() - span.start;
                txt.push_str(&self.song.notes[j].text.replace(' ', "\u{00a0}"));
            }
            let (s, e) = (span.start as f64, span.end() as f64);
            let (prog, zoom) = syllable_zoom(&self.song, &span, beat);
            let scale = if self.lyric_zoom { zoom } else { 1.0 };
            let font = FontId::proportional(size * scale);
            let w = ui.fonts(|f| f.layout_no_wrap(txt.clone(), font.clone(), Color32::WHITE).size().x);
            items.push(Item { txt, font, w, scale, prog, active: s <= beat && beat < e, sung: e <= beat, golden: matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden) && !(self.screen == Screen::Game && self.game.listen) });
        }
        let total: f32 = items.iter().map(|it| it.w).sum();
        let mut x = if centered { x - total / 2.0 } else { x };
        let shadow_col = Color32::from_black_alpha(180);
        // in the full-screen view (`shadow`), what goes behind the lyrics and the effects
        let (backdrop, bounce, glow) = if shadow { (self.look.backdrop, self.look.bounce, self.look.glow) } else { (0, false, false) };
        let fade = colors[2].a() as f32 / 255.0;
        if backdrop == 3 && total > 0.0 {
            let band = Rect::from_center_size(Pos2::new(x + total / 2.0, y), Vec2::new(total + size * 1.2, size * 1.45));
            p.rect_filled(band, size * 0.3, Color32::from_black_alpha((150.0 * fade) as u8));
        }
        for it in items {
            // «rebota»: the syllable being sung jumps up and lands again
            let y = if bounce && it.active { y - size * 0.16 * (it.prog * std::f32::consts::PI).sin() } else { y };
            let off = Vec2::splat((size * it.scale / 20.0).max(1.0));
            if shadow {
                match backdrop {
                    0 => {}
                    2 => {
                        let o = (size * it.scale / 26.0).max(1.5);
                        let c = Color32::from_black_alpha((230.0 * fade) as u8);
                        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
                            p.text(Pos2::new(x + dx * o, y + dy * o), Align2::LEFT_CENTER, &it.txt, it.font.clone(), c);
                        }
                    }
                    _ => {
                        p.text(Pos2::new(x, y) + off, Align2::LEFT_CENTER, &it.txt, it.font.clone(), shadow_col.gamma_multiply(fade));
                    }
                }
            } else if it.scale > 1.01 {
                p.text(Pos2::new(x, y) + off, Align2::LEFT_CENTER, &it.txt, it.font.clone(), shadow_col);
            }
            if glow && it.active {
                // «brilla»: a soft halo in the sung colour around the syllable
                let g = colors[1].gamma_multiply(0.22);
                let r = (size * it.scale / 14.0).max(2.0);
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    p.text(Pos2::new(x + a.cos() * r, y + a.sin() * r), Align2::LEFT_CENTER, &it.txt, it.font.clone(), g);
                }
            }
            if it.active {
                p.text(Pos2::new(x, y), Align2::LEFT_CENTER, &it.txt, it.font.clone(), colors[2]);
                let h = size * it.scale;
                let clip = Rect::from_min_max(Pos2::new(x - 2.0, y - h), Pos2::new(x + it.w * it.prog, y + h));
                p.with_clip_rect(clip.intersect(p.clip_rect())).text(Pos2::new(x, y), Align2::LEFT_CENTER, &it.txt, it.font.clone(), colors[1]);
            } else {
                p.text(Pos2::new(x, y), Align2::LEFT_CENTER, &it.txt, it.font.clone(), if it.sung { colors[0] } else { colors[2] });
            }
            if it.golden && !it.txt.trim().is_empty() {
                let uy = y + size * it.scale * 0.62;
                p.line_segment([Pos2::new(x, uy), Pos2::new(x + it.w, uy)], Stroke::new(2.0_f32, GOLD));
            }
            x += it.w;
        }
    }

    pub(super) fn preview_keys(&mut self, ctx: &egui::Context) {
        self.practice_keys(ctx);
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if pressed(Key::Escape) {
            self.exit_preview(ctx);
            // used up here: the screen behind (the kiosk, the results) mustn't take it too and
            // ask «¿Salir del kiosko?» or skip the results
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        }
        if pressed(Key::Space) {
            self.toggle_play();
        }
        if pressed(Key::ArrowLeft) {
            let p = self.player.position();
            self.seek((p - 5.0).max(0.0));
        }
        if pressed(Key::ArrowRight) {
            let p = self.player.position();
            self.seek(p + 5.0);
        }
        if pressed(Key::M) && self.players() > 0 {
            self.toggle_mic();
        }
        if self.video_src.is_some() {
            for (k, d) in [(Key::Comma, -0.05), (Key::Period, 0.05)] {
                if pressed(k) {
                    self.song.video_gap = ((self.song.video_gap + d) * 1000.0).round() / 1000.0;
                    self.dirty = true;
                }
            }
        }
    }

    // ================================================================ guided tour

    pub(super) fn anchor(&mut self, key: &'static str, r: Rect) {
        self.anchors.insert(key, r);
    }

    pub(super) fn start_tour(&mut self) {
        self.show_manual = false;
        self.tour = Some(if self.screen == Screen::Home { 0 } else { HOME_STEPS });
    }

    pub(super) fn tour_overlay(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tour else { return };
        let Some(&(key, title, body)) = TOUR.get(step) else {
            self.finish_tour();
            return;
        };
        // the editor part needs the editor: open the sample song if nothing is loaded
        if step >= HOME_STEPS && self.screen == Screen::Home {
            if self.audio.is_none() && self.song.notes.is_empty() {
                self.load_demo();
            }
            self.screen = Screen::Editor;
        }
        let screen = ctx.screen_rect();
        let target = if key.is_empty() { None } else { self.anchors.get(key).copied() };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tour_dim")));
        let shade = Color32::from_black_alpha(150);
        match target {
            Some(r) => {
                let r = r.expand(4.0).intersect(screen);
                painter.rect_filled(Rect::from_min_max(screen.min, Pos2::new(screen.max.x, r.min.y)), 0.0, shade);
                painter.rect_filled(Rect::from_min_max(Pos2::new(screen.min.x, r.max.y), screen.max), 0.0, shade);
                painter.rect_filled(Rect::from_min_max(Pos2::new(screen.min.x, r.min.y), Pos2::new(r.min.x, r.max.y)), 0.0, shade);
                painter.rect_filled(Rect::from_min_max(Pos2::new(r.max.x, r.min.y), Pos2::new(screen.max.x, r.max.y)), 0.0, shade);
                painter.rect_stroke(r, 8.0, Stroke::new(3.0_f32, self.th.accent), StrokeKind::Outside);
            }
            None => {
                painter.rect_filled(screen, 0.0, shade);
            }
        }
        let card_w = 380.0;
        let pos = match target {
            Some(r) => {
                let below = r.max.y + 14.0;
                let x = (r.center().x - card_w / 2.0).clamp(screen.min.x + 10.0, (screen.max.x - card_w - 10.0).max(screen.min.x + 10.0));
                if below + 220.0 < screen.max.y {
                    Pos2::new(x, below)
                } else if r.min.y - 230.0 > screen.min.y {
                    Pos2::new(x, r.min.y - 230.0)
                } else if r.max.x + card_w + 20.0 < screen.max.x {
                    Pos2::new(r.max.x + 14.0, (r.center().y - 100.0).max(screen.min.y + 10.0))
                } else {
                    Pos2::new((r.min.x - card_w - 14.0).max(screen.min.x + 10.0), (r.center().y - 100.0).max(screen.min.y + 10.0))
                }
            }
            None => screen.center() - Vec2::new(card_w / 2.0, 110.0),
        };
        let total = TOUR.len();
        let mut next = None;
        egui::Area::new(egui::Id::new("tour_card")).order(egui::Order::Tooltip).fixed_pos(pos).show(ctx, |ui| {
            egui::Frame::new().fill(self.th.window).stroke(Stroke::new(2.0_f32, self.th.accent)).corner_radius(10.0).inner_margin(14.0).show(ui, |ui| {
                ui.set_width(card_w - 28.0);
                ui.label(RichText::new(tf("{} de {}", &[(step + 1).to_string(), total.to_string()])).small().color(self.th.dim));
                ui.label(RichText::new(t(title)).size(18.0).strong().color(self.th.accent));
                ui.add_space(4.0);
                ui.label(t(body));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if step > 0 && ui.button(t("« Anterior")).clicked() {
                        next = Some(Some(step - 1));
                    }
                    let last = step + 1 >= total;
                    let label = if last { t("¡A crear!") } else { t("Siguiente »") };
                    if ui.add(egui::Button::new(RichText::new(label).strong()).fill(self.th.accent.linear_multiply(0.6))).clicked() {
                        next = Some(if last { None } else { Some(step + 1) });
                    }
                    if !last && ui.button(t("Saltar el recorrido")).clicked() {
                        next = Some(None);
                    }
                });
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            next = Some(None);
        }
        match next {
            Some(Some(s)) => {
                if s < HOME_STEPS && self.screen != Screen::Home {
                    self.screen = Screen::Home;
                }
                self.tour = Some(s);
            }
            Some(None) => self.finish_tour(),
            None => {}
        }
    }

    fn finish_tour(&mut self) {
        self.tour = None;
        self.config.set("recorrido_visto", "1");
        self.config.save();
    }

    // ================================================================ files

    /// Copy everything the song needs into `<base>/<Artist - Title>/`. With `adopt` the
    /// exported txt becomes the file being edited.
    pub(super) fn export_to(&mut self, base: &Path, adopt: bool) -> Option<PathBuf> {
        let dir = base.join(self.default_name());
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = tf("No se pudo crear la carpeta: {}", &[(e).to_string()]);
            return None;
        }
        let mut song = self.song.clone();
        let mut copied: Vec<String> = vec![];
        if let Some(a) = self.audio.clone() {
            match &a.path {
                Some(p) => {
                    let name = if song.audio_file.is_empty() { p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() } else { song.audio_file.clone() };
                    let dst = dir.join(&name);
                    if dst == *p || std::fs::copy(p, &dst).is_ok() {
                        song.audio_file = name;
                        copied.push(t("audio").into());
                    }
                }
                None => {
                    let name = format!("{}.wav", self.default_name());
                    if audio::write_wav(&dir.join(&name), &a.mono, a.sr).is_ok() {
                        song.audio_file = name;
                        copied.push(t("audio").into());
                    }
                }
            }
        }
        for (track, is_vocal) in [(self.vocal.clone(), true), (self.instrumental.clone(), false)] {
            if let Some(tr) = track {
                let name = format!("{} {}.wav", self.default_name(), if is_vocal { "[VOC]" } else { "[INSTR]" });
                if audio::write_wav(&dir.join(&name), &tr.mono, tr.sr).is_ok() {
                    if is_vocal {
                        song.vocals_file = name;
                        copied.push(t("voz").into());
                    } else {
                        song.instrumental_file = name;
                        copied.push(t("instrumental").into());
                    }
                }
            }
        }
        for (src, name, label) in [
            (self.cover_src.clone(), song.cover.clone(), t("portada")),
            (self.background_src.clone(), song.background.clone(), t("fondo")),
            (self.video_src.clone(), song.video.clone(), t("vídeo")),
        ] {
            if let Some(s) = src {
                let dst = dir.join(&name);
                if !name.is_empty() && (dst == s || std::fs::copy(&s, &dst).is_ok()) {
                    copied.push(label.into());
                }
            }
        }
        let txt = dir.join(format!("{}.txt", self.default_name()));
        match files::write_song(&txt, song.to_txt(self.format)) {
            Ok(_) => {
                self.status = tf("Carpeta lista para UltraStar: {} (copiado: {})", &[dir.display().to_string(), if copied.is_empty() { t("solo el txt").to_string() } else { copied.join(", ") }]);
                if adopt {
                    self.song = song;
                    self.txt_path = Some(txt);
                    self.dirty = false;
                }
                Some(dir)
            }
            Err(e) => {
                self.status = tf("No se pudo guardar: {}", &[(e).to_string()]);
                None
            }
        }
    }
}

/// Steps of the guided tour: (place to highlight, title, text). The first ones are on the
/// start screen, the rest in the editor.
pub(super) const HOME_STEPS: usize = 7;
pub(super) const TOUR: [(&str, &str, &str); 16] = [
    ("", "¡Bienvenido a UltraStarT!", "En un minuto te enseño cómo convertir cualquier canción en un karaoke para UltraStar. Puedes saltarte el recorrido cuando quieras y volver a verlo desde Ayuda."),
    ("", "También es un karaoke", "Aunque está pensada para crear y editar canciones, UltraStarT es también un juego de karaoke: pulsa «Cantar», hasta 6 jugadores con su micrófono, y compite por la puntuación en la vista previa a pantalla completa."),
    ("home_file", "Empieza con una canción", "Elige un audio o un vídeo de tu equipo. Se crea un proyecto: una carpeta con todo lo de esa canción."),
    ("home_yt", "O desde YouTube", "Pega un enlace y se descargan el audio, el vídeo y la portada, en los formatos que elijas."),
    ("home_open", "Canciones que ya tienes", "Abre un .txt de UltraStar para corregirlo, o prueba con el ejemplo. Desde el menú Archivo también puedes importar un MIDI."),
    ("home_auto", "Que lo haga la app", "Con esta casilla marcada, al crear un proyecto se aísla la voz, se quitan los coros y se sacan las notas y la letra solas. El manual está aquí al lado."),
    ("home_library", "Tu biblioteca", "Aquí aparecen todas tus canciones. Si eliges la carpeta de canciones de UltraStar, verás también las que ya tienes."),
    ("steps", "Cinco pasos", "Arriba ves los pasos: audio y voz, análisis, letra, datos y guardar. Cada uno se marca con ✔ cuando está hecho."),
    ("left", "El paso actual", "A la izquierda están los botones del paso en el que estás, con una explicación. Abajo, «Siguiente» te lleva al próximo."),
    ("editor", "El editor de notas", "Cada barra es una nota: su altura es el tono y su largo, la duración. La línea naranja es lo que canta la voz de verdad. Arrastra para mover, doble clic para crear."),
    ("right", "Elegir la nota correcta", "Al seleccionar una nota puedes escucharla junto al audio, probar otros tonos con un clic y saltar a las notas marcadas para revisar."),
    ("transport", "Escuchar y cantar", "Reproduce, ajusta el volumen de la canción y de los tonos, abre la mezcla y pulsa «Cantar» para probar con tu micrófono y ver tu puntuación."),
    ("menu", "Más herramientas", "En los menús tienes la vista previa a pantalla completa, importar o exportar MIDI, enviar la canción a UltraStar y el manual (F1)."),
    ("save", "Guardar y cantar", "En el último paso guardas el .txt y, con «Enviar a UltraStar», la canción se copia directamente a tu carpeta de canciones."),
    ("", "La IA ayuda, pero no es infalible", "La IA ahorra muchísimo trabajo, pero está lejos de acertar siempre: notas, ritmo y letra pueden tener fallos. Prueba cada canción cantándola y ajústala antes de subirla a cualquier web para compartir canciones."),
    ("", "¡Listo!", "Ya sabes lo básico. Crea tu primer proyecto y, si te atascas, pulsa F1 para abrir el manual."),
];

/// `c` moved towards white by `f` (0 = as it is, 1 = white).
fn lighten(c: Color32, f: f32) -> Color32 {
    let m = |v: u8| (v as f32 + (255.0 - v as f32) * f).round() as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sung_syllable_grows_then_shrinks_back() {
        let song = crate::song::Song::default();
        let n = crate::song::Note::new(0, 16, 0, "la");
        assert_eq!(syllable_zoom(&song, &n, -1.0), (0.0, 1.0));
        // grows for the whole note
        let early = syllable_zoom(&song, &n, 2.4);
        let mid = syllable_zoom(&song, &n, 8.0);
        let late = syllable_zoom(&song, &n, 15.9);
        assert!(early.1 > 1.0 && early.1 < mid.1 && mid.1 < late.1 && late.1 > 1.3, "{early:?} {mid:?} {late:?}");
        assert!(early.0 < mid.0 && mid.0 < late.0);
        // then shrinks back quickly (300 BPM: a beat is 0.05 s)
        let just_after = syllable_zoom(&song, &n, 17.0);
        assert!(just_after.1 > 1.0 && just_after.1 < late.1, "{just_after:?}");
        assert_eq!(syllable_zoom(&song, &n, 20.0), (1.0, 1.0));
    }
}
