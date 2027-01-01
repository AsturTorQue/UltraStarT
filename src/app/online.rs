//! Synced lyrics from LRCLIB, "new version" notice, drag and drop of files onto the window
//! and the song's video (with its delay) in the full-screen preview.

use super::*;
use crate::net::{self, LrcResult};
use egui::{Align2, FontId, Rect, RichText, Stroke};
use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct LrcState {
    pub show: bool,
    pub artist: String,
    pub title: String,
    pub results: Vec<LrcResult>,
    pub searched: bool,
    pub offset: f64,
    pub align_to_voice: bool,
}

#[derive(Default)]
pub(crate) struct UpdateState {
    pub found: Arc<Mutex<Option<(String, String)>>>,
    pub checked_now: Arc<Mutex<bool>>,
}

#[derive(Default)]
pub(crate) struct PreviewVideo {
    pub stream: Option<crate::video::VideoStream>,
    pub tex: Option<egui::TextureHandle>,
}


const AUDIO_VIDEO: [&str; 12] = ["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "avi"];

impl LrcState {
    /// Another song: what was searched for the one before is not for this one.
    pub fn forget_song(&mut self) {
        self.show = false;
        self.artist.clear();
        self.title.clear();
        self.results.clear();
        self.searched = false;
    }
}

impl App {
    // ================================================================ LRCLIB

    pub(super) fn open_lrc(&mut self) {
        self.lrc.show = true;
        win::raise(t("🌐 Letra sincronizada de internet"));
        if self.lrc.artist.is_empty() && self.lrc.title.is_empty() {
            self.lrc.artist = self.song.artist.clone();
            self.lrc.title = self.song.title.clone();
        }
        if !self.lrc.searched && !(self.lrc.artist.trim().is_empty() && self.lrc.title.trim().is_empty()) {
            self.search_lrc();
        }
    }

    fn search_lrc(&mut self) {
        if self.busy() {
            return;
        }
        let (artist, title) = (self.lrc.artist.clone(), self.lrc.title.clone());
        self.lrc.searched = true;
        self.lrc.results.clear();
        self.spawn_job(t("Buscando la letra en internet"), move |_| JobMsg::Lrc(net::lrclib_search(&artist, &title)));
    }

    pub(super) fn lrc_done(&mut self, r: Result<Vec<LrcResult>, String>) {
        match r {
            Ok(mut v) => {
                // synced first, then the closest in length to our audio
                let dur = self.duration();
                v.sort_by(|a, b| {
                    let ka = (a.synced.is_none(), ((a.duration - dur).abs() * 10.0) as i64);
                    let kb = (b.synced.is_none(), ((b.duration - dur).abs() * 10.0) as i64);
                    ka.cmp(&kb)
                });
                v.truncate(30);
                self.status = tf("Letras encontradas: {}", &[v.len().to_string()]);
                self.lrc.results = v;
            }
            Err(e) => {
                self.status = tf("No se pudo buscar la letra: {}", &[e]);
            }
        }
    }

    /// First moment the voice sings.
    fn first_voice_time(&self) -> Option<f64> {
        // from the analysis, or the voice heard for «¿Casa con la voz?» (an opened .txt has no analysis)
        let tr = self.pitch_track()?;
        // a few voiced frames in a row, so a stray blip doesn't count
        let mut run = 0;
        for (i, m) in tr.midi.iter().enumerate() {
            if m.is_nan() {
                run = 0;
                continue;
            }
            run += 1;
            if run >= 8 {
                return Some(analysis::frame_time(i + 1 - run));
            }
        }
        None
    }

    fn use_lrc(&mut self, i: usize) {
        let Some(r) = self.lrc.results.get(i).cloned() else { return };
        let dur = self.duration();
        match &r.synced {
            Some(s) => {
                let lines = net::parse_lrc(s);
                let mut offset = self.lrc.offset;
                if self.lrc.align_to_voice {
                    let first = lines.iter().find(|l| !l.1.trim().is_empty()).map(|l| l.0);
                    if let (Some(f), Some(v)) = (first, self.first_voice_time()) {
                        if (v - f).abs() < 20.0 {
                            offset = v - f;
                            self.lrc.offset = (offset * 100.0).round() / 100.0;
                        }
                    }
                }
                let text: Vec<String> = lines.iter().map(|l| l.1.trim().to_string()).filter(|l| !l.is_empty()).collect();
                self.lyrics = song::hyphenate_text(&text.join("\n"), self.syl_lang);
                self.whisper_words = net::lines_to_words(&lines, offset, dur);
                if self.player_note_indices().is_empty() {
                    self.status = tf("Letra sincronizada cargada: {} líneas. Analiza el audio y pulsa «Colocar la letra por tiempos»", &[text.len().to_string()]);
                } else {
                    self.place_lrc_lines(&lines, offset);
                    self.status = tf("Letra sincronizada colocada en las notas ({} líneas)", &[text.len().to_string()]);
                }
            }
            None => {
                let plain = r.plain.clone().unwrap_or_default();
                self.lyrics = song::hyphenate_text(plain.trim(), self.syl_lang);
                self.status = t("Esta letra no tiene tiempos: se ha puesto en el cuadro de letra").into();
            }
        }
        if self.song.artist.trim().is_empty() {
            self.song.artist = r.artist.clone();
        }
        if self.song.title.trim().is_empty() {
            self.song.title = r.title;
        }
        self.dirty = true;
        self.lrc.show = false;
    }

    /// Each LRC line goes onto the notes sung between its time and the next line's,
    /// syllable after syllable, and ends the phrase there.
    fn place_lrc_lines(&mut self, lines: &[(f64, String)], offset: f64) {
        self.push_undo();
        let idx = self.player_note_indices();
        for &i in &idx {
            self.song.notes[i].text = "~".into();
            self.song.notes[i].line_break_after = false;
        }
        let sung: Vec<&(f64, String)> = lines.iter().filter(|l| !l.1.trim().is_empty()).collect();
        let starts: Vec<f64> = lines.iter().map(|l| l.0 + offset).collect();
        let mut used = std::collections::BTreeSet::new();
        for (t0, text) in sung {
            let a = t0 + offset - 0.35;
            // the line ends where the next LRC line (sung or a break) starts
            let b = starts.iter().cloned().find(|&s| s > t0 + offset + 0.05).unwrap_or(f64::MAX) - 0.35;
            let mut notes: Vec<usize> = idx
                .iter()
                .cloned()
                .filter(|&i| {
                    let n = &self.song.notes[i];
                    let c = self.song.beat_to_sec(n.start as f64 + n.len as f64 / 2.0);
                    !used.contains(&i) && c >= a && c < b
                })
                .collect();
            notes.sort_by_key(|&i| self.song.notes[i].start);
            if notes.is_empty() {
                continue;
            }
            let mut syl: Vec<String> = vec![];
            for w in text.split_whitespace() {
                let mut parts = song::split_word(w, self.syl_lang);
                if parts.is_empty() {
                    continue;
                }
                if let Some(l) = parts.last_mut() {
                    l.push(' ');
                }
                syl.append(&mut parts);
            }
            if syl.len() > notes.len() {
                let rest = syl.split_off(notes.len() - 1).concat();
                syl.push(rest);
            }
            for (k, &ni) in notes.iter().enumerate() {
                self.song.notes[ni].text = syl.get(k).cloned().unwrap_or_else(|| "~".into());
                used.insert(ni);
            }
            if let Some(&last) = notes.last() {
                self.song.notes[last].line_break_after = true;
            }
        }
        if let Some(&l) = idx.iter().max_by_key(|&&i| self.song.notes[i].start) {
            self.song.notes[l].line_break_after = false;
        }
    }

    pub(super) fn lrc_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut pick = None;
        let mut search = false;
        Win::new(t("🌐 Letra sincronizada de internet"))
            .open(&mut open)
            .default_width(620.0)
            .default_height(460.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(t("Busca la letra en LRCLIB, una base de datos pública y gratuita. Muchas letras traen el momento de cada línea, así que se colocan solas en las notas.")).color(self.th.dim));
                ui.add_space(4.0);
                egui::Grid::new("lrc_q").num_columns(2).show(ui, |ui| {
                    ui.label(t("Artista"));
                    let a = ui.add(egui::TextEdit::singleline(&mut self.lrc.artist).desired_width(300.0));
                    ui.end_row();
                    ui.label(t("Título"));
                    let b = ui.add(egui::TextEdit::singleline(&mut self.lrc.title).desired_width(300.0));
                    ui.end_row();
                    if (a.lost_focus() || b.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                        search = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy(), egui::Button::new(t("🔍 Buscar"))).clicked() {
                        search = true;
                    }
                    ui.checkbox(&mut self.lrc.align_to_voice, t("Ajustar al inicio de la voz"))
                        .on_hover_text(t("Mueve todos los tiempos para que la primera línea empiece cuando empieza a cantar la voz (necesita el análisis)"));
                    ui.label(t("Desplazar"));
                    ui.add(egui::DragValue::new(&mut self.lrc.offset).speed(0.01).range(-30.0..=30.0).suffix(" s"))
                        .on_hover_text(t("Si la letra va adelantada o retrasada respecto a tu audio, corrige aquí los segundos"));
                });
                ui.separator();
                if self.lrc.results.is_empty() {
                    let msg = if self.busy() {
                        t("Buscando…")
                    } else if self.lrc.searched {
                        t("No se ha encontrado nada. Prueba a escribir solo el título o a quitar «(Live)», «feat.»…")
                    } else {
                        t("Escribe el artista y el título y pulsa «Buscar»")
                    };
                    ui.label(RichText::new(msg).color(self.th.dim));
                }
                let dur = self.duration();
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    egui::Grid::new("lrc_res").striped(true).num_columns(4).show(ui, |ui| {
                        for (i, r) in self.lrc.results.iter().enumerate() {
                            let name = if r.album.is_empty() { format!("{} – {}", r.artist, r.title) } else { format!("{} – {}  ({})", r.artist, r.title, r.album) };
                            ui.label(name);
                            let len = format!("{}:{:02}", (r.duration / 60.0) as u32, (r.duration % 60.0) as u32);
                            let close = dur > 0.0 && (r.duration - dur).abs() <= 3.0;
                            ui.label(RichText::new(len).color(if close { RAP } else { self.th.dim }))
                                .on_hover_text(t("En verde: dura lo mismo que tu audio, seguramente es la misma versión"));
                            if r.synced.is_some() {
                                ui.label(RichText::new(t("⏱ con tiempos")).color(RAP));
                            } else {
                                ui.label(RichText::new(t("solo texto")).color(self.th.dim));
                            }
                            if ui.button(t("Usar")).clicked() {
                                pick = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        if search {
            self.search_lrc();
        }
        if let Some(i) = pick {
            self.use_lrc(i);
        }
        if !open {
            self.lrc.show = false;
        }
    }

    // ================================================================ new version

    pub(super) fn start_update_check(&mut self, by_hand: bool) {
        if self.screenshot.is_some() {
            return;
        }
        if !by_hand && self.config.get("avisar_versiones") == Some("0") {
            return;
        }
        let found = self.update.found.clone();
        let checked = self.update.checked_now.clone();
        let ignored = if by_hand { String::new() } else { self.config.get("version_ignorada").unwrap_or("").to_string() };
        std::thread::spawn(move || {
            let r = net::newer_release().filter(|(tag, _)| *tag != ignored);
            *crate::files::lock(&found) = r;
            *crate::files::lock(&checked) = by_hand;
        });
    }

    pub(super) fn update_banner(&mut self, ui: &mut egui::Ui) {
        let checked = std::mem::take(&mut *crate::files::lock(&self.update.checked_now));
        let found = crate::files::lock(&self.update.found).clone();
        if checked && found.is_none() {
            self.status = tf("Tienes la última versión ({})", &[net::version_text()]);
        }
        let Some((tag, url)) = found else { return };
        egui::Frame::new().fill(self.th.accent.linear_multiply(0.18)).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tf("Hay una versión nueva de UltraStarT: {} (tienes la {})", &[tag.clone(), net::version_text()])).strong());
                if ui.button(t("⬇ Descargar")).clicked() {
                    net::open_url(&url);
                }
                if ui.button(t("Ahora no")).clicked() {
                    self.config.set("version_ignorada", &tag);
                    self.save_config();
                    *crate::files::lock(&self.update.found) = None;
                }
            });
        });
        ui.add_space(8.0);
    }

    pub(super) fn update_menu(&mut self, ui: &mut egui::Ui) {
        let mut on = self.config.get("avisar_versiones") != Some("0");
        if ui.checkbox(&mut on, t("Avisar de versiones nuevas")).changed() {
            self.config.set("avisar_versiones", if on { "1" } else { "0" });
            self.save_config();
        }
        if ui.button(t("Buscar versión nueva ahora")).clicked() {
            ui.close_menu();
            self.start_update_check(true);
            self.status = t("Buscando versión nueva…").into();
        }
    }

    // ================================================================ drag and drop

    pub(super) fn handle_drops(&mut self, ctx: &egui::Context) {
        let (hovering, dropped) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone()));
        if hovering {
            let screen = ctx.screen_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop")));
            p.rect_filled(screen, 0.0, Color32::from_black_alpha(170));
            p.rect_stroke(screen.shrink(18.0), 16.0, Stroke::new(3.0_f32, self.th.accent), egui::StrokeKind::Inside);
            p.text(screen.center() - Vec2::new(0.0, 16.0), Align2::CENTER_CENTER, t("Suelta aquí para abrir"), FontId::proportional(34.0), Color32::WHITE);
            p.text(screen.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, t("Audio o vídeo: proyecto nuevo · .txt: abrir canción · MIDI: importar"), FontId::proportional(17.0), Color32::from_gray(200));
        }
        let Some(path) = dropped.iter().find_map(|f| f.path.clone()) else { return };
        if self.busy() {
            self.status = t("Espera a que termine la tarea en marcha y vuelve a soltar el archivo").into();
            return;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "txt" => self.leave_song(safety::Leave::Open(path)),
            "mid" | "midi" | "kar" => self.open_midi(path),
            e if AUDIO_VIDEO.contains(&e) => self.leave_song(safety::Leave::NewFrom(path)),
            _ => self.status = tf("No sé abrir este tipo de archivo: .{}", &[ext]),
        }
    }

    // ================================================================ video in the preview

    /// Draws the video frame that matches the audio. Returns false when there is no video to show.
    pub(super) fn preview_video(&mut self, ctx: &egui::Context, p: &egui::Painter, full: Rect) -> bool {
        let Some(src) = self.video_src.clone().filter(|s| s.is_file() && self.look.video) else {
            self.pv.stream = None;
            return false;
        };
        let Some(ff) = tools::find_ffmpeg() else { return false };
        if self.pv.stream.as_ref().map(|s| s.path() != src.as_path()).unwrap_or(true) {
            self.pv.stream = Some(crate::video::VideoStream::new(&src));
            self.pv.tex = None;
        }
        let want = self.player.position() + self.song.video_gap;
        if want >= 0.0 {
            if let Some(f) = self.pv.stream.as_mut().and_then(|s| s.frame_at(&ff, want)) {
                let img = egui::ColorImage::from_rgba_unmultiplied([crate::video::W, crate::video::H], &f.rgba);
                match &mut self.pv.tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => self.pv.tex = Some(ctx.load_texture("preview_video", img, egui::TextureOptions::LINEAR)),
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
        let Some(tex) = &self.pv.tex else { return true };
        let sz = tex.size_vec2();
        let scale = (full.width() / sz.x).max(full.height() / sz.y);
        let r = Rect::from_center_size(full.center(), sz * scale);
        let shade = if want < 0.0 { Color32::from_gray(35) } else { self.look.shade() };
        p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), shade);
        true
    }

    /// Bar to fix the video delay while watching it.
    pub(super) fn preview_video_bar(&mut self, ui: &mut egui::Ui, full: Rect) {
        // an editing tool: not while playing the game
        if self.video_src.is_none() || self.in_game() || !self.look.video {
            return;
        }
        let r = Rect::from_center_size(Pos2::new(full.center().x, full.max.y - 62.0), Vec2::new(680.0, 34.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        egui::Frame::new().fill(Color32::from_black_alpha(160)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(10, 4)).show(&mut child, |ui| {
            if tools::find_ffmpeg().is_none() {
                ui.label(RichText::new(t("Instala ffmpeg (Herramientas) para ver aquí el vídeo")).color(Color32::WHITE));
                return;
            }
            ui.label(RichText::new(t("Retraso del vídeo")).color(Color32::WHITE));
            if ui.button("−0,1").clicked() {
                self.song.video_gap -= 0.1;
                self.dirty = true;
            }
            if ui.add(egui::DragValue::new(&mut self.song.video_gap).speed(0.01).fixed_decimals(2).suffix(" s")).on_hover_text(t("#VIDEOGAP: segundos que se adelanta o retrasa el vídeo respecto al audio")).changed() {
                self.dirty = true;
            }
            if ui.button("+0,1").clicked() {
                self.song.video_gap += 0.1;
                self.dirty = true;
            }
            ui.label(RichText::new(t("teclas , y .")).color(Color32::from_gray(170)));
            self.auto_video_gap_button(ui);
        });
        self.song.video_gap = (self.song.video_gap * 1000.0).round() / 1000.0;
    }
}
