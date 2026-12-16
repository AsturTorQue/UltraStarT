//! MIDI import/export, singing along with the microphone, sending the song to UltraStar,
//! the full-screen karaoke preview and the guided tour.

use super::*;
use egui::{Align2, FontId, Rect, RichText, Stroke, StrokeKind};
use std::path::Path;

/// The text a note shows in the karaoke lyrics ("~" holds show nothing).
fn lyric_text(n: &crate::song::Note) -> String {
    if n.text.trim() == "~" {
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
        egui::Window::new(t("🎹 Importar MIDI")).open(&mut open).default_width(560.0).show(ctx, |ui| {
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
                if let Some(a) = &self.analysis {
                    // the first sung moment in the audio vs. the first MIDI note
                    let first_voice = a.track.midi.iter().position(|m| !m.is_nan()).map(|i| i as f64 * analysis::HOP_S + analysis::FRAME_OFFSET_S);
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
                let mut text = if n.text.trim() == "~" { String::new() } else { n.text.clone() };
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

    // ================================================================ singing

    pub(super) fn toggle_mic(&mut self) {
        if self.mic.take().is_some() {
            self.status = t("Micrófono apagado").into();
            return;
        }
        match crate::mic::Mic::start(&self.mic_device) {
            Ok(m) => {
                self.status = tf("Micrófono encendido ({}). Pulsa reproducir y canta.", &[m.source.clone()]);
                self.mic = Some(m);
                self.sing.clear();
            }
            Err(e) => self.status = tf("Error: {}", &[e]),
        }
    }

    /// Collect what the microphone heard and place it on the song's timeline.
    pub(super) fn mic_tick(&mut self) {
        let Some(m) = &self.mic else { return };
        let now = std::time::Instant::now();
        let pos = self.player.position();
        let lat = self.mic_latency_ms as f64 / 1000.0;
        let mut got = vec![];
        while let Ok(r) = m.rx.try_recv() {
            got.push(r);
        }
        for r in got {
            self.mic_level = r.db;
            self.mic_now = r.midi;
            if !self.player.playing || self.audition.is_some() {
                continue;
            }
            let t = pos - now.duration_since(r.at).as_secs_f64() - lat;
            if let Some(&(last, _)) = self.sing.last() {
                if t < last - 0.3 {
                    // sang over again from an earlier point: forget what came after
                    self.sing.retain(|&(x, _)| x < t);
                }
            }
            if let Some(midi) = r.midi {
                self.sing.push((t, midi));
            }
        }
    }

    /// Distance in semitones between a sung pitch and a note, ignoring octaves.
    fn sung_diff(sung: f32, note_midi: i32) -> f32 {
        let d = (sung - note_midi as f32).rem_euclid(12.0);
        if d > 6.0 {
            d - 12.0
        } else {
            d
        }
    }

    /// Show a sung pitch in the octave closest to the note.
    pub(super) fn sung_display(sung: f32, note_midi: i32) -> f32 {
        note_midi as f32 + Self::sung_diff(sung, note_midi)
    }

    /// Share of a note that was sung in tune (None if nothing was sung there).
    pub(super) fn note_hit(&self, i: usize) -> Option<f32> {
        let n = self.song.notes.get(i)?;
        let t0 = self.song.beat_to_sec(n.start as f64);
        let t1 = self.song.beat_to_sec(n.end() as f64);
        let a = self.sing.partition_point(|x| x.0 < t0);
        let b = self.sing.partition_point(|x| x.0 < t1);
        if b <= a {
            return None;
        }
        let ok = self.sing[a..b].iter().filter(|x| Self::sung_diff(x.1, n.pitch + 60).abs() <= self.sing_tolerance).count();
        // frames are every 10 ms: compare with the note's length
        let expected = ((t1 - t0) / 0.01).max(1.0);
        Some((ok as f64 / expected).min(1.0) as f32)
    }

    /// UltraStar-style score out of 10000 for what has been sung so far.
    pub(super) fn sing_score(&self) -> Option<u32> {
        if self.sing.is_empty() {
            return None;
        }
        let mut total = 0.0;
        let mut got = 0.0;
        for i in self.player_note_indices() {
            let n = &self.song.notes[i];
            let w = match n.kind {
                NoteKind::Freestyle => continue,
                NoteKind::Golden | NoteKind::RapGolden => 2.0,
                _ => 1.0,
            } * n.len as f64;
            total += w;
            if let Some(h) = self.note_hit(i) {
                got += w * h as f64;
            }
        }
        (total > 0.0).then(|| (10000.0 * got / total).round() as u32)
    }

    /// Microphone button + level for the transport bar.
    pub(super) fn mic_bar(&mut self, ui: &mut egui::Ui) {
        let on = self.mic.is_some();
        let label = if on { t("🎤 Cantando") } else { t("🎤 Cantar") };
        let b = egui::Button::new(RichText::new(label).color(if on { Color32::WHITE } else { self.th.text })).fill(if on { RAP.linear_multiply(0.7) } else { self.th.panel });
        if ui.add(b).on_hover_text(t("Canta con el micrófono mientras suena la canción: verás tu tono sobre las notas y una puntuación")).clicked() {
            self.toggle_mic();
        }
        // which audio input to use
        let mut pick: Option<String> = None;
        let menu = ui.menu_button("⏷", |ui| {
            ui.label(RichText::new(t("Entrada de audio")).strong());
            if self.mic_inputs.is_empty() {
                self.mic_inputs = crate::mic::list_inputs();
            }
            if ui.selectable_label(self.mic_device.is_empty(), t("Predeterminada del sistema")).clicked() {
                pick = Some(String::new());
                ui.close_menu();
            }
            for d in self.mic_inputs.clone() {
                if ui.selectable_label(self.mic_device == d.id, &d.name).on_hover_text(&d.id).clicked() {
                    pick = Some(d.id.clone());
                    ui.close_menu();
                }
            }
            if self.mic_inputs.is_empty() {
                ui.label(RichText::new(t("No se pudo ver la lista: se usa la entrada predeterminada (cámbiala en los ajustes de sonido del sistema).")).small().color(self.th.dim));
            }
            ui.separator();
            if ui.button(t("↻ Buscar entradas otra vez")).on_hover_text(t("Por si acabas de conectar un micrófono")).clicked() {
                self.mic_inputs = crate::mic::list_inputs();
            }
        });
        let current = if self.mic_device.is_empty() {
            t("Predeterminada del sistema").to_string()
        } else {
            self.mic_inputs.iter().find(|d| d.id == self.mic_device).map(|d| d.name.clone()).unwrap_or_else(|| self.mic_device.clone())
        };
        menu.response.on_hover_text(tf("Entrada de audio: {}", &[current]));
        if let Some(id) = pick {
            if id != self.mic_device {
                self.mic_device = id;
                self.save_config();
                // switch right away if it was on
                if self.mic.is_some() {
                    self.mic = None;
                    self.toggle_mic();
                }
            }
        }
        if on {
            let lvl = ((self.mic_level + 60.0) / 50.0).clamp(0.0, 1.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(40.0, 10.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 3.0, self.th.extreme);
            ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * lvl, r.height())), 3.0, RAP);
            if let Some(s) = self.sing_score() {
                ui.label(RichText::new(tf("{} puntos", &[s.to_string()])).strong().color(GOLD));
            }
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
        let src = self.background_src.clone().or_else(|| self.cover_src.clone())?;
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
                    p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_gray(90));
                }
                None => {
                    let top = self.th.accent.linear_multiply(0.25);
                    let n = 24;
                    for k in 0..n {
                        let f = k as f32 / n as f32;
                        let c = Color32::from_rgb(
                            (top.r() as f32 * (1.0 - f) + 10.0 * f) as u8,
                            (top.g() as f32 * (1.0 - f) + 8.0 * f) as u8,
                            (top.b() as f32 * (1.0 - f) + 30.0 * f) as u8,
                        );
                        let y0 = full.min.y + full.height() * f;
                        p.rect_filled(Rect::from_min_max(Pos2::new(full.min.x, y0), Pos2::new(full.max.x, y0 + full.height() / n as f32 + 1.0)), 0.0, c);
                    }
                }
            }
            let pos = self.player.position();
            let beat = self.song.sec_to_beat(pos);
            let lines = self.song.lines(self.active_player);
            let cur = lines
                .iter()
                .position(|l| l.last().map(|&i| self.song.notes[i].end() as f64 > beat).unwrap_or(false))
                .unwrap_or(lines.len().saturating_sub(1));
            let white = Color32::WHITE;
            let dim = Color32::from_gray(150);
            // header
            let title = format!("{} — {}", self.song.artist, self.song.title);
            p.text(full.min + Vec2::new(30.0, 24.0), Align2::LEFT_TOP, title, FontId::proportional(22.0), white);
            let dur = self.duration().max(1.0);
            let bar = Rect::from_min_size(Pos2::new(full.min.x + 30.0, full.min.y + 60.0), Vec2::new(full.width() * 0.35, 6.0));
            p.rect_filled(bar, 3.0, Color32::from_white_alpha(40));
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * (pos / dur).clamp(0.0, 1.0) as f32, 6.0)), 3.0, self.th.accent);
            if let Some(s) = self.sing_score() {
                p.text(Pos2::new(full.max.x - 30.0, full.min.y + 24.0), Align2::RIGHT_TOP, format!("{s}"), FontId::proportional(40.0), GOLD);
            }
            // notes of the current phrase
            if let Some(line) = lines.get(cur) {
                let b0 = self.song.notes[line[0]].start as f64;
                let b1 = line.iter().map(|&i| self.song.notes[i].end()).max().unwrap_or(1) as f64;
                let lo = line.iter().map(|&i| self.song.notes[i].pitch).min().unwrap_or(0);
                let hi = line.iter().map(|&i| self.song.notes[i].pitch).max().unwrap_or(0);
                let mid = (lo + hi) as f32 / 2.0;
                let range = ((hi - lo) as f32 + 4.0).max(12.0);
                let lane = Rect::from_min_max(Pos2::new(full.min.x + full.width() * 0.08, full.min.y + full.height() * 0.22), Pos2::new(full.max.x - full.width() * 0.08, full.min.y + full.height() * 0.62));
                let x = |b: f64| lane.min.x + ((b - b0) / (b1 - b0).max(1.0)) as f32 * lane.width();
                let y = |m: f32| lane.center().y - (m - mid) / range * lane.height();
                let h = (lane.height() / range * 0.9).clamp(14.0, 34.0);
                for &i in line {
                    let n = &self.song.notes[i];
                    let r = Rect::from_min_max(Pos2::new(x(n.start as f64), y(n.pitch as f32) - h / 2.0), Pos2::new(x(n.end() as f64) - 2.0, y(n.pitch as f32) + h / 2.0));
                    let col = match n.kind {
                        NoteKind::Golden | NoteKind::RapGolden => GOLD,
                        NoteKind::Rap => RAP,
                        _ => NOTE_BLUE,
                    };
                    if n.kind == NoteKind::Freestyle {
                        p.rect_stroke(r, h / 2.0, Stroke::new(2.0_f32, Color32::from_white_alpha(120)), StrokeKind::Inside);
                    } else {
                        p.rect(r, h / 2.0, col.linear_multiply(0.55), Stroke::new(2.0_f32, col), StrokeKind::Inside);
                    }
                    if let Some(hit) = self.note_hit(i) {
                        let hr = Rect::from_min_size(r.min, Vec2::new(r.width() * hit, r.height()));
                        p.rect_filled(hr, h / 2.0, RAP.linear_multiply(0.85));
                    }
                }
                // what the microphone heard
                let t0 = self.song.beat_to_sec(b0);
                let a = self.sing.partition_point(|s| s.0 < t0);
                for &(ts, m) in &self.sing[a..] {
                    let bt = self.song.sec_to_beat(ts);
                    if bt > b1 {
                        break;
                    }
                    let near = line.iter().map(|&i| &self.song.notes[i]).find(|n| (n.start as f64) <= bt && bt < n.end() as f64);
                    let Some(n) = near else { continue };
                    let dm = Self::sung_display(m, n.pitch + 60) - 60.0;
                    let ok = Self::sung_diff(m, n.pitch + 60).abs() <= self.sing_tolerance;
                    p.circle_filled(Pos2::new(x(bt), y(dm)), 3.0, if ok { RAP } else { Color32::from_rgb(255, 90, 90) });
                }
                if beat >= b0 - 4.0 && beat <= b1 {
                    let px = x(beat.max(b0));
                    p.line_segment([Pos2::new(px, lane.min.y), Pos2::new(px, lane.max.y)], Stroke::new(2.0_f32, Color32::from_white_alpha(140)));
                }
            }
            // lyrics: current line with the sung part coloured, then the next line
            for (k, li) in [cur, cur + 1].iter().enumerate() {
                let Some(line) = lines.get(*li) else { continue };
                let size = if k == 0 { 46.0 } else { 30.0 };
                let total = self.lyric_line_width(ui, line, size);
                let yy = full.min.y + full.height() * if k == 0 { 0.72 } else { 0.82 };
                let colors = if k == 0 { [self.th.accent, self.th.accent, white] } else { [dim, dim, dim] };
                let b = if k == 0 { beat } else { f64::MIN };
                self.paint_lyric_line(ui, &p, line, b, size, full.center().x - total / 2.0, yy, colors, true);
            }
            p.text(
                Pos2::new(full.center().x, full.max.y - 24.0),
                Align2::CENTER_CENTER,
                t("Espacio: reproducir / pausa · Flechas: ±5 s · M: micrófono · Esc: salir"),
                FontId::proportional(14.0),
                Color32::from_white_alpha(120),
            );
            self.preview_video_bar(ui, full);
        });
    }

    /// Keys while the preview is open. Returns true when they were handled.
    /// Width of a karaoke line drawn with `paint_lyric_line` at its normal size.
    pub(super) fn lyric_line_width(&self, ui: &egui::Ui, line: &[usize], size: f32) -> f32 {
        let font = FontId::proportional(size);
        line.iter().map(|&i| ui.fonts(|f| f.layout_no_wrap(lyric_text(&self.song.notes[i]), font.clone(), Color32::WHITE).size().x)).sum()
    }

    /// Draw one karaoke line starting at `left`, centred on `y`. Sung syllables use `colors[0]`, the one
    /// being sung fills from left to right with `colors[1]` (and grows and shrinks back if «Letra que
    /// crece al cantar» is on), the rest use `colors[2]`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_lyric_line(&self, ui: &egui::Ui, p: &egui::Painter, line: &[usize], beat: f64, size: f32, left: f32, y: f32, colors: [Color32; 3], shadow: bool) {
        let font = FontId::proportional(size);
        let mut x = left;
        // syllables drawn on top: the one shrinking back after its note, then the one being sung
        let mut big_ones: Vec<(crate::song::Note, f32, f32, String, bool)> = vec![];
        let shadow_col = Color32::from_black_alpha(180);
        let off = Vec2::splat((size / 20.0).max(1.0));
        let is_hold = |i: usize| self.song.notes[i].text.trim() == "~";
        for (k, &i) in line.iter().enumerate() {
            let n = &self.song.notes[i];
            let txt = lyric_text(n);
            let w = ui.fonts(|f| f.layout_no_wrap(txt.clone(), font.clone(), Color32::WHITE).size().x);
            if is_hold(i) {
                // «~» continues the syllable before it: it is drawn together with that syllable
                continue;
            }
            // a melisma: the syllable lasts until the end of the «~» notes that follow it
            let mut span = n.clone();
            for &j in line[k + 1..].iter().take_while(|&&j| is_hold(j)) {
                span.len = self.song.notes[j].end() - span.start;
            }
            let (s, e) = (span.start as f64, span.end() as f64);
            let active = s <= beat && beat < e;
            let shrinking = !active && e <= beat && self.lyric_zoom && syllable_zoom(&self.song, &span, beat).1 > 1.001;
            if active || shrinking {
                big_ones.push((span, x, w, txt.clone(), active));
            } else {
                let c = if e <= beat { colors[0] } else { colors[2] };
                if shadow {
                    p.text(Pos2::new(x, y) + off, Align2::LEFT_CENTER, &txt, font.clone(), shadow_col);
                }
                p.text(Pos2::new(x, y), Align2::LEFT_CENTER, &txt, font.clone(), c);
            }
            if matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden) && !txt.trim().is_empty() {
                p.line_segment([Pos2::new(x, y + size * 0.62), Pos2::new(x + w, y + size * 0.62)], Stroke::new(2.0_f32, GOLD));
            }
            x += w;
        }
        // the syllable being sung goes last so it sits on top of its neighbours when it grows
        big_ones.sort_by_key(|b| b.4);
        for (span, x, w, txt, active) in big_ones {
            let (prog, scale) = syllable_zoom(&self.song, &span, beat);
            // a syllable that already ended keeps the «sung» colour while it shrinks
            let colors = if active { colors } else { [colors[0], colors[0], colors[0]] };
            let scale = if self.lyric_zoom { scale } else { 1.0 };
            let big = FontId::proportional(size * scale);
            let ws = ui.fonts(|f| f.layout_no_wrap(txt.clone(), big.clone(), Color32::WHITE).size().x);
            let xl = x + w / 2.0 - ws / 2.0;
            if shadow || scale > 1.01 {
                p.text(Pos2::new(xl, y) + off * scale, Align2::LEFT_CENTER, &txt, big.clone(), shadow_col);
            }
            p.text(Pos2::new(xl, y), Align2::LEFT_CENTER, &txt, big.clone(), colors[2]);
            let clip = Rect::from_min_max(Pos2::new(xl - 2.0, y - size * scale), Pos2::new(xl + ws * prog, y + size * scale));
            p.with_clip_rect(clip.intersect(p.clip_rect())).text(Pos2::new(xl, y), Align2::LEFT_CENTER, &txt, big, colors[1]);
        }
    }

    pub(super) fn preview_keys(&mut self, ctx: &egui::Context) {
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if pressed(Key::Escape) {
            self.exit_preview(ctx);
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
        if pressed(Key::M) {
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
                let x = (r.center().x - card_w / 2.0).clamp(screen.min.x + 10.0, screen.max.x - card_w - 10.0);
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
        match std::fs::write(&txt, song.to_txt(self.format)) {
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
pub(super) const HOME_STEPS: usize = 6;
pub(super) const TOUR: [(&str, &str, &str); 14] = [
    ("", "¡Bienvenido a UltraStarT!", "En un minuto te enseño cómo convertir cualquier canción en un karaoke para UltraStar. Puedes saltarte el recorrido cuando quieras y volver a verlo desde Ayuda."),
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
    ("", "¡Listo!", "Ya sabes lo básico. Crea tu primer proyecto y, si te atascas, pulsa F1 para abrir el manual."),
];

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
