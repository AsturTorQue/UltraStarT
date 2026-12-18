//! «Modo Juego»: just play karaoke. Pick songs (from the library or any .txt), choose the
//! players, and every song plays full screen with the microphones on; scores at the end.

use crate::i18n::{t, tf};

use super::*;
use crate::project::SongEntry;
use std::path::Path;
use egui::RichText;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Phase {
    /// choosing songs and players
    #[default]
    Setup,
    /// the song's audio is loading
    Loading,
    /// singing (full-screen preview)
    Playing,
    /// scores of the song just sung
    Results,
}

/// Scores of one song: the players' names and colours as they were, and their points.
pub(super) struct Round {
    pub title: String,
    pub scores: Vec<(String, Color32, u32)>,
}

/// How strict the game is: how far from the note still counts, and how much of each note
/// has to be sung for full points.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn from_index(i: usize) -> Self {
        *Self::ALL.get(i).unwrap_or(&Difficulty::Normal)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|d| *d == self).unwrap_or(1)
    }

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => t("Fácil"),
            Difficulty::Normal => t("Normal"),
            Difficulty::Hard => t("Difícil"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Difficulty::Easy => t("Vale hasta 2 semitonos de la nota y basta con cantar el 60 % de cada nota para llevarse sus puntos."),
            Difficulty::Normal => t("Vale hasta 1 semitono de la nota y hay que cantar el 80 % de cada nota."),
            Difficulty::Hard => t("Solo vale medio semitono alrededor de la nota y hay que cantar casi toda la nota (95 %)."),
        }
    }

    /// (semitones that still count, share of the note needed for full points)
    pub fn rules(self) -> (f32, f32) {
        match self {
            Difficulty::Easy => (2.0, 0.6),
            Difficulty::Normal => (1.0, 0.8),
            Difficulty::Hard => (0.5, 0.95),
        }
    }
}

/// Points for one pitch reading: full when right on the note, half at the edge of the
/// tolerance, nothing beyond it.
pub(super) fn reading_credit(diff: f32, tol: f32) -> f32 {
    let d = diff.abs();
    if d > tol {
        0.0
    } else {
        1.0 - 0.5 * (d / tol)
    }
}

#[derive(Default)]
pub(super) struct GameState {
    pub difficulty: Difficulty,
    /// the «Aspecto de la pantalla» window is open
    pub show_look: bool,
    /// hear the note tones while singing
    pub tones: bool,
    /// start each song from the beginning of the audio instead of just before the singing
    pub from_start: bool,
    /// where the songs to choose from come from (None = the app's own library)
    pub source: Option<PathBuf>,
    /// songs found in `source`
    pub source_list: Option<Vec<SongEntry>>,
    /// UltraStar song folders found on this computer
    pub found_dirs: Option<Vec<PathBuf>>,
    pub playlist: Vec<SongEntry>,
    pub filter: String,
    pub phase: Phase,
    /// index in the playlist of the song being sung
    pub current: usize,
    pub rounds: Vec<Round>,
    /// listening to a bit of a song from the list
    pub clip: Clip,
    /// full-screen song grid («modo kiosko»)
    pub kiosk: bool,
    pub kv: super::kiosk::KioskView,
}

/// How long the little listen of a song lasts.
const CLIP_S: f64 = 10.0;

/// A piece of a song ready to play.
pub(super) struct ClipData {
    /// mono samples
    pub buf: Vec<f32>,
    pub sr: u32,
    /// where in the song the piece starts (seconds)
    pub start: f64,
    /// the song's video and its #VIDEOGAP, if it has one
    pub video: Option<(PathBuf, f64)>,
}

/// The piece of audio ready to play, or why it couldn't be read.
type ClipResult = Result<ClipData, String>;

/// A few seconds of a song from the list, to recognise it before choosing it.
#[derive(Default)]
pub(super) struct Clip {
    player: crate::player::Player,
    /// the song being prepared or heard
    txt: Option<PathBuf>,
    rx: Option<std::sync::mpsc::Receiver<ClipResult>>,
    /// where in the song the piece sounding starts, and its video
    pub start: f64,
    pub video: Option<(PathBuf, f64)>,
}

impl Clip {
    pub fn stop(&mut self) {
        self.player.stop();
        self.txt = None;
        self.rx = None;
        self.video = None;
    }

    /// The song being prepared or heard.
    pub fn current(&self) -> Option<&Path> {
        self.txt.as_deref()
    }

    /// Seconds into the song that are sounding now, while the piece plays.
    pub fn song_time(&self) -> Option<f64> {
        (self.rx.is_none() && self.player.playing).then(|| self.start + self.player.position())
    }

    /// Listen to `txt` (if it isn't the one already sounding).
    pub fn play(&mut self, txt: &Path) {
        if self.txt.as_deref() != Some(txt) {
            self.toggle(txt);
        }
    }

    pub(super) fn loading(&self, txt: &Path) -> bool {
        self.rx.is_some() && self.txt.as_deref() == Some(txt)
    }

    pub(super) fn playing(&self, txt: &Path) -> bool {
        self.rx.is_none() && self.player.playing && self.txt.as_deref() == Some(txt)
    }

    /// Start (or stop, if it's the one sounding) the listen of a song.
    fn toggle(&mut self, txt: &Path) {
        if self.txt.as_deref() == Some(txt) {
            return self.stop();
        }
        self.stop();
        self.txt = Some(txt.to_path_buf());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        let txt = txt.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(clip_of(&txt));
        });
    }

    /// Called every frame: play the piece when it's ready, stop it at the end.
    fn tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok(c)) => {
                    self.rx = None;
                    self.start = c.start;
                    self.video = c.video;
                    self.player.play(c.buf, c.sr, 0.0);
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.stop(),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if self.player.playing {
            self.player.poll(CLIP_S);
            if !self.player.playing {
                self.txt = None;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}

/// Where a song's listen starts: its #PREVIEWSTART, else its medley (usually the chorus),
/// else the first phrase after a third of the song.
fn clip_start(song: &crate::song::Song, dur: f64) -> f64 {
    if song.preview_start > 0.0 && song.preview_start < dur {
        return song.preview_start;
    }
    if let Some(b) = song.medley_start {
        let s = song.beat_to_sec(b as f64);
        if s > 0.0 && s < dur {
            return s;
        }
    }
    let target = dur * 0.33;
    let line_starts = song.notes.iter().enumerate().filter(|(i, _)| *i == 0 || song.notes[i - 1].line_break_after);
    line_starts.map(|(_, n)| song.beat_to_sec(n.start as f64)).find(|&s| s >= target).filter(|&s| s < dur - 2.0).map(|s| (s - 0.5).max(0.0)).unwrap_or(target)
}

/// Read the song and cut `CLIP_S` seconds of its audio, with short fades.
fn clip_of(txt: &Path) -> ClipResult {
    let (text, _) = crate::textenc::read(txt).map_err(|e| e.to_string())?;
    let song = crate::song::Song::from_txt(&text)?;
    let audio = txt.parent().map(|d| d.join(&song.audio_file)).ok_or("sin carpeta")?;
    let a = crate::audio::load_audio(&audio)?;
    let sr = a.sr;
    let dur = a.mono.len() as f64 / sr as f64;
    let start = clip_start(&song, dur);
    let s0 = (start * sr as f64) as usize;
    let s1 = (s0 + (CLIP_S * sr as f64) as usize).min(a.mono.len());
    let mut buf = a.mono.get(s0..s1).ok_or("fuera de la canción")?.to_vec();
    let fade = (sr as usize / 2).min(buf.len() / 2);
    let n = buf.len();
    for i in 0..fade {
        let g = i as f32 / fade as f32;
        buf[i] *= g;
        buf[n - 1 - i] *= g;
    }
    let video = Some(song.video.trim()).filter(|v| !v.is_empty()).and_then(|v| txt.parent().map(|d| d.join(v))).filter(|p| p.is_file()).map(|p| (p, song.video_gap));
    Ok(ClipData { buf, sr, start, video })
}

impl App {
    pub(super) fn in_game(&self) -> bool {
        self.screen == Screen::Game && self.game.phase != Phase::Setup
    }

    pub(super) fn open_game(&mut self) {
        self.screen = Screen::Game;
        self.game.phase = Phase::Setup;
        if self.library_list.is_none() {
            self.library_list = Some(crate::project::scan_library(&self.library));
        }
        if self.game.found_dirs.is_none() {
            self.game.found_dirs = Some(crate::project::detect_song_dirs());
        }
        if self.game.source.is_some() && self.game.source_list.is_none() {
            self.game.source_list = self.game.source.as_deref().map(crate::project::scan_library);
        }
    }

    /// Choose the folder the songs come from (None = the app's own library).
    fn game_set_source(&mut self, dir: Option<PathBuf>) {
        if dir.as_ref() == Some(&self.library) {
            return self.game_set_source(None);
        }
        self.game.source_list = dir.as_deref().map(crate::project::scan_library);
        self.game.source = dir;
        self.game.filter.clear();
        self.save_config();
    }

    /// The folders offered in the «Canciones de» list: the library, UltraStar's song folders
    /// found on this computer, the one set for «Cantarla en UltraStar» and the one chosen.
    fn game_sources(&self) -> Vec<PathBuf> {
        let mut v = vec![self.library.clone()];
        let extra = self.game.found_dirs.iter().flatten().cloned().chain(self.ultrastar_dir.clone()).chain(self.game.source.clone());
        for d in extra {
            if !v.contains(&d) {
                v.push(d);
            }
        }
        v
    }

    pub(super) fn game_add_files(&mut self) {
        let Some(files) = rfd::FileDialog::new().set_title(t("Añadir canciones (.txt)")).add_filter("UltraStar", &["txt"]).pick_files() else { return };
        let mut bad = 0;
        for f in files {
            match crate::project::read_entry(&f) {
                Some(e) if e.has_audio && e.notes > 0 => {
                    if !self.game.playlist.iter().any(|x| x.txt == e.txt) {
                        self.game.playlist.push(e);
                    }
                }
                _ => bad += 1,
            }
        }
        if bad > 0 {
            self.status = tf("{} archivos no se pueden cantar (sin audio o sin notas)", &[bad.to_string()]);
        }
    }

    /// Load song number `i` of the playlist; it starts when its audio is ready.
    pub(super) fn game_load(&mut self, i: usize) {
        let Some(e) = self.game.playlist.get(i).cloned() else {
            self.game.phase = Phase::Setup;
            return;
        };
        self.game.clip.stop();
        self.game.current = i;
        self.game.phase = Phase::Loading;
        self.preview = false;
        self.open_txt_path(e.txt.clone());
        self.screen = Screen::Game;
    }

    /// Called every frame: start the song when it's loaded, notice when it has finished.
    pub(super) fn game_tick(&mut self, ctx: &egui::Context) {
        if self.screen != Screen::Game {
            // left the game screen: the song being listened to stops
            if self.game.clip.txt.is_some() {
                self.game.clip.stop();
            }
            return;
        }
        match self.game.phase {
            Phase::Loading => {
                if self.job.is_some() {
                    return;
                }
                if self.audio.is_none() {
                    // no audio after all: skip it
                    self.status = tf("No se pudo cargar el audio de «{}»: se salta", std::slice::from_ref(&self.song.title));
                    let next = self.game.current + 1;
                    if next < self.game.playlist.len() {
                        self.game_load(next);
                    } else {
                        self.game.phase = Phase::Results;
                    }
                    return;
                }
                if !self.singing() {
                    self.toggle_mic();
                }
                for s in &mut self.singers {
                    s.sing.clear();
                }
                self.player.seek_paused(self.song.start.max(0.0));
                self.game.phase = Phase::Playing;
                if self.game.from_start {
                    // from the very beginning of the audio (or its #START): play first, so the
                    // full-screen view doesn't jump to the first phrase
                    self.toggle_play();
                }
                self.enter_preview(ctx);
            }
            Phase::Playing => {
                let end = if self.song.end > 0.0 { self.song.end / 1000.0 } else { self.duration() };
                let finished = !self.player.playing && self.player.position() >= end - 0.3;
                if finished && self.preview {
                    self.exit_preview(ctx);
                }
                if !self.preview {
                    // the song ended, or Esc was pressed
                    self.player.stop();
                    let scores = self.singers.iter().enumerate().map(|(k, s)| (s.name.clone(), s.col(), self.score_of(k).unwrap_or(0))).collect();
                    let title = format!("{} — {}", self.song.artist, self.song.title);
                    self.game.rounds.push(Round { title, scores });
                    self.game.phase = Phase::Results;
                }
            }
            _ => {}
        }
    }

    pub(super) fn game_screen(&mut self, ctx: &egui::Context) {
        self.game.clip.tick(ctx);
        if self.game.kiosk {
            self.kiosk_keep_fullscreen(ctx);
            if self.game.phase == Phase::Setup {
                self.kiosk_screen(ctx);
                return;
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.th.bg).inner_margin(24.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("🎮 Modo Juego")).size(28.0).strong().color(self.th.accent));
                ui.add_space(12.0);
                ui.label(RichText::new(t("Elige canciones y jugadores, y a cantar. Cada canción se canta a pantalla completa con los micrófonos encendidos.")).color(self.th.dim));
            });
            ui.add_space(10.0);
            match self.game.phase {
                Phase::Results => self.game_results(ui),
                Phase::Loading | Phase::Playing => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(tf("Preparando «{}»…", std::slice::from_ref(&self.song.title))).size(18.0));
                    });
                    if ui.button(t("Cancelar")).clicked() {
                        self.player.stop();
                        self.game.phase = Phase::Setup;
                    }
                }
                Phase::Setup => self.game_setup(ui),
            }
        });
        if self.game.show_look && self.game.phase == Phase::Setup {
            let mut open = true;
            egui::Window::new(t("🎨 Aspecto de la pantalla"))
                .open(&mut open)
                .default_width(620.0)
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 160.0).show(ui, |ui| self.look_ui(ui));
                });
            self.game.show_look = open;
        }
    }

    /// The songs that can be sung from the chosen folder (with audio and notes, not hidden).
    pub(super) fn game_songs(&self) -> Vec<SongEntry> {
        let all = if self.game.source.is_some() { self.game.source_list.clone() } else { self.library_list.clone() };
        all.unwrap_or_default().into_iter().filter(|e| e.has_audio && e.notes > 0 && !self.libview.hidden.contains(&e.txt)).collect()
    }

    /// `list` filtered by the search text.
    pub(super) fn game_filtered<'a>(&self, list: &'a [SongEntry]) -> Vec<&'a SongEntry> {
        let f = self.game.filter.to_lowercase();
        list.iter().filter(|e| f.is_empty() || format!("{} {}", e.artist, e.title).to_lowercase().contains(&f)).collect()
    }

    /// Choice of the folder the songs come from.
    pub(super) fn game_source_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Canciones de"));
            let name = |p: &std::path::Path, lib: &std::path::Path| -> String {
                if p == lib {
                    tf("Mi biblioteca ({})", &[p.display().to_string()])
                } else {
                    p.display().to_string()
                }
            };
            let cur = self.game.source.clone().unwrap_or_else(|| self.library.clone());
            let mut pick = None;
            egui::ComboBox::from_id_salt("game_source").width(360.0).selected_text(name(&cur, &self.library)).show_ui(ui, |ui| {
                for d in self.game_sources() {
                    if ui.selectable_label(d == cur, name(&d, &self.library)).clicked() && d != cur {
                        pick = Some(d);
                    }
                }
            });
            if ui.button(t("📂 Otra carpeta…")).on_hover_text(t("Por ejemplo, la carpeta «songs» de UltraStar con tus canciones")).clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title(t("Carpeta de canciones")).set_directory(&cur).pick_folder() {
                    pick = Some(d);
                }
            }
            if let Some(d) = pick {
                self.game_set_source(Some(d));
            }
        });
    }

    /// Add three songs of `list` at random.
    pub(super) fn game_random3(&mut self, list: &[SongEntry]) {
        if list.is_empty() {
            return;
        }
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        for _ in 0..3 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let e = &list[(seed % list.len() as u64) as usize];
            if !self.game.playlist.iter().any(|x| x.txt == e.txt) {
                self.game.playlist.push(e.clone());
            }
        }
    }

    /// The list of songs to sing: reorder, remove, shuffle, clear.
    pub(super) fn game_playlist_ui(&mut self, ui: &mut egui::Ui, max_h: f32) {
        let dim = self.th.dim;
        if self.game.playlist.is_empty() {
            ui.label(RichText::new(t("Todavía no hay canciones: añádelas desde la izquierda.")).color(dim));
        }
        let mut action: Option<(usize, i32)> = None;
        egui::ScrollArea::vertical().id_salt("game_list").max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
            for (k, e) in self.game.playlist.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}.", k + 1)).color(dim));
                    ui.label(format!("{} — {}", e.artist, e.title));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").clicked() {
                            action = Some((k, 0));
                        }
                        if k + 1 < self.game.playlist.len() && ui.small_button("⏷").clicked() {
                            action = Some((k, 1));
                        }
                        if k > 0 && ui.small_button("⏶").clicked() {
                            action = Some((k, -1));
                        }
                    });
                });
            }
        });
        match action {
            Some((k, 0)) => {
                self.game.playlist.remove(k);
            }
            Some((k, d)) => self.game.playlist.swap(k, (k as i32 + d) as usize),
            None => {}
        }
        if self.game.playlist.len() > 1 {
            ui.horizontal(|ui| {
                if ui.small_button(t("🔀 Mezclar")).clicked() {
                    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
                    for i in (1..self.game.playlist.len()).rev() {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        let j = (seed % (i as u64 + 1)) as usize;
                        self.game.playlist.swap(i, j);
                    }
                }
                if ui.small_button(t("Vaciar")).clicked() {
                    self.game.playlist.clear();
                }
            });
        }
    }

    /// How many players, their names and colours, shared notes or one lane each.
    pub(super) fn game_players_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Número de jugadores"));
            for n in 1..=singers::MAX_SINGERS {
                if ui.selectable_label(self.singers.len() == n, n.to_string()).clicked() && self.singers.len() != n {
                    while self.singers.len() < n {
                        let s = singers::next_singer(&self.singers, "");
                        self.singers.push(s);
                    }
                    self.singers.truncate(n);
                    if self.singing() {
                        self.toggle_mic();
                    }
                    self.save_config();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for s in &self.singers {
                dot(ui, s.col(), 6.0);
                ui.label(RichText::new(&s.name).color(s.col()).strong());
                ui.add_space(6.0);
            }
        });
        if self.singers.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Notas con varios jugadores"));
                let a = ui.selectable_value(&mut self.look.split, false, t("Compartidas")).on_hover_text(t("Todos cantan sobre las mismas notas, cada uno con su color"));
                let b = ui
                    .selectable_value(&mut self.look.split, true, t("Una fila por jugador"))
                    .on_hover_text(t("Como en UltraStar: cada jugador tiene sus propias notas y en los duetos ve las de su cantante"));
                if a.changed() || b.changed() {
                    self.save_config();
                }
            });
        }
        if ui.button(t("🎤 Nombres y micrófonos…")).clicked() {
            self.show_singers = true;
        }
    }

    /// Difficulty, note beeps and where the songs start.
    pub(super) fn game_rules_ui(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.horizontal(|ui| {
            for d in Difficulty::ALL {
                if ui.selectable_label(self.game.difficulty == d, RichText::new(d.label()).size(16.0)).on_hover_text(d.hint()).clicked() && self.game.difficulty != d {
                    self.game.difficulty = d;
                    self.save_config();
                }
            }
        });
        ui.label(RichText::new(self.game.difficulty.hint()).small().color(dim));
        ui.add_space(4.0);
        if ui.checkbox(&mut self.game.tones, t("🎹 Que suene el pitido de las notas")).on_hover_text(t("Un tono que marca la nota que toca cantar, como guía. Apágalo para jugar solo con la canción.")).changed() {
            self.save_config();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Empezar"));
            let a = ui.selectable_value(&mut self.game.from_start, false, t("Justo antes de cantar")).on_hover_text(t("Se salta la introducción: arranca dos segundos antes de la primera frase"));
            let b = ui.selectable_value(&mut self.game.from_start, true, t("Desde el principio")).on_hover_text(t("Suena la canción entera, con su introducción"));
            if a.changed() || b.changed() {
                self.save_config();
            }
        });
    }

    /// The song open in the editor has unsaved changes: save or drop them before playing.
    pub(super) fn game_dirty_ui(&mut self, ui: &mut egui::Ui) {
        if !self.dirty {
            return;
        }
        ui.label(RichText::new(t("La canción abierta en el editor tiene cambios sin guardar.")).color(GOLD));
        ui.horizontal(|ui| {
            if ui.button(t("💾 Guardarla")).clicked() {
                self.save_txt(false);
            }
            if ui.button(t("Descartar los cambios")).clicked() {
                self.dirty = false;
            }
        });
    }

    /// Something can be sung now.
    pub(super) fn game_can_start(&self) -> bool {
        !self.game.playlist.is_empty() && !self.busy() && !self.dirty
    }

    /// Start singing the list from its first song.
    pub(super) fn game_start(&mut self) {
        self.game.rounds.clear();
        self.game_load(0);
    }

    fn game_setup(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        let list = self.game_songs();
        let h = (ui.available_height() - 90.0).max(220.0);
        ui.columns(2, |cols| {
            let [left, right] = cols else { return };
            // --- the songs to choose from
            {
                let ui = left;
                super::ui::card(ui, t("🎵 Canciones para elegir"), Some(t("Pulsa «+» para añadirla a la lista.")), dim, |ui| {
                    self.game_source_ui(ui);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tf("{} canciones", &[list.len().to_string()])).color(dim));
                        ui.add(egui::TextEdit::singleline(&mut self.game.filter).hint_text(t("🔍 Buscar por artista o título")).desired_width(220.0));
                        if ui.button(t("📂 Añadir .txt sueltos…")).on_hover_text(t("Canciones que no están en la biblioteca")).clicked() {
                            self.game_add_files();
                        }
                        if ui.button(t("🎲 3 al azar")).on_hover_text(t("Añade tres canciones de la biblioteca al azar")).clicked() {
                            self.game_random3(&list);
                        }
                        if ui.button(t("🖼 Modo kiosko")).on_hover_text(t("Pantalla completa con las canciones en una rejilla de portadas, como una máquina de karaoke")).clicked() {
                            self.set_kiosk(ui.ctx(), true);
                        }
                    });
                    let shown = self.game_filtered(&list);
                    if list.is_empty() {
                        ui.label(RichText::new(t("No hay canciones con audio en esta carpeta. Elige otra arriba o añade .txt sueltos.")).color(dim));
                    }
                    // every song, however many: only the rows on screen are drawn
                    let row_h = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body)) + 2.0;
                    egui::ScrollArea::vertical().id_salt("game_lib").max_height(h - 110.0).auto_shrink([false, true]).show_rows(ui, row_h, shown.len(), |ui, rows| {
                        for e in &shown[rows] {
                            let added = self.game.playlist.iter().any(|x| x.txt == e.txt);
                            ui.horizontal(|ui| {
                                if ui.add_enabled(!added, egui::Button::new(if added { "✔" } else { "+" }).small()).clicked() {
                                    self.game.playlist.push((*e).clone());
                                }
                                // listen to a few seconds of it
                                if self.game.clip.loading(&e.txt) {
                                    ui.add(egui::Spinner::new().size(14.0));
                                } else {
                                    let on = self.game.clip.playing(&e.txt);
                                    let b = egui::Button::new(RichText::new("▶").color(if on { Color32::WHITE } else { self.th.text })).small().fill(if on { self.th.accent } else { self.th.panel });
                                    let tip = if on { t("Parar") } else { t("Escuchar unos segundos (el estribillo o la parte elegida en la canción)") };
                                    if ui.add(b).on_hover_text(tip).clicked() {
                                        self.game.clip.toggle(&e.txt);
                                    }
                                }
                                ui.label(RichText::new(format!("{} — {}", e.artist, e.title)).strong());
                                let info: Vec<&str> = [e.language.as_str(), e.year.as_str()].into_iter().filter(|s| !s.trim().is_empty()).collect();
                                ui.label(RichText::new(info.join(" · ")).small().color(dim));
                                if e.has_video {
                                    ui.label(RichText::new("🎬").small());
                                }
                            });
                        }
                    });
                });
            }
            // --- the playlist, the players and the rules
            {
                let ui = right;
                super::ui::card(ui, &tf("🎤 Lista para cantar ({})", &[self.game.playlist.len().to_string()]), None, dim, |ui| {
                    self.game_playlist_ui(ui, (h * 0.45).max(120.0));
                });
                super::ui::card(ui, &tf("👥 Jugadores ({})", &[self.singers.len().to_string()]), Some(t("Cada uno con su micrófono y su color. En los duetos, elige qué cantante hace cada uno.")), dim, |ui| {
                    self.game_players_ui(ui);
                });
                super::ui::card(ui, t("🎯 Dificultad y sonido"), Some(t("Cuanto más cerca de la nota cantes, más puntos; la dificultad decide cuánto fallo se perdona.")), dim, |ui| {
                    self.game_rules_ui(ui);
                });
                self.game_dirty_ui(ui);
                // the look settings open in their own window, so nothing here moves
                ui.horizontal(|ui| {
                    if ui.button(t("🎨 Aspecto de la pantalla…")).clicked() {
                        self.game.show_look = !self.game.show_look;
                    }
                    ui.label(RichText::new(t("Oscurecer el vídeo, notas, letra y qué se ve")).small().color(dim));
                });
                ui.add_space(8.0);
                if ui
                    .add_enabled(self.game_can_start(), egui::Button::new(RichText::new(t("▶ ¡A cantar!")).size(22.0).strong()).fill(self.th.accent.linear_multiply(0.7)).min_size(Vec2::new(220.0, 44.0)))
                    .clicked()
                {
                    self.game_start();
                }
                ui.label(RichText::new(t("Durante la canción: Espacio pausa, Esc termina la canción y enseña la puntuación.")).small().color(dim));
            }
        });
    }

    fn game_results(&mut self, ui: &mut egui::Ui) {
        // Esc: back to choosing songs
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.game.phase = Phase::Setup;
            return;
        }
        let dim = self.th.dim;
        let next = self.game.current + 1;
        if let Some(r) = self.game.rounds.last() {
            ui.label(RichText::new(&r.title).size(22.0).strong());
            ui.label(RichText::new(tf("Dificultad: {}", &[self.game.difficulty.label().to_string()])).color(dim));
            ui.add_space(6.0);
            let mut sc = r.scores.clone();
            sc.sort_by_key(|x| std::cmp::Reverse(x.2));
            for (pos, (name, col, s)) in sc.iter().enumerate() {
                let size = if pos == 0 { 30.0 } else { 22.0 };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}.", pos + 1)).size(size).color(if pos == 0 { GOLD } else { dim }).strong());
                    dot(ui, *col, size * 0.3);
                    ui.label(RichText::new(format!("{name}  {s}")).size(size).color(*col).strong());
                });
            }
        }
        // totals over all the songs sung
        if self.game.rounds.len() > 1 {
            ui.add_space(10.0);
            ui.label(RichText::new(tf("Total tras {} canciones", &[self.game.rounds.len().to_string()])).strong());
            let mut totals: Vec<(String, Color32, u32)> = vec![];
            for r in &self.game.rounds {
                for (n, c, s) in &r.scores {
                    match totals.iter_mut().find(|x| &x.0 == n) {
                        Some(x) => x.2 += s,
                        None => totals.push((n.clone(), *c, *s)),
                    }
                }
            }
            totals.sort_by_key(|x| std::cmp::Reverse(x.2));
            for (n, c, s) in totals {
                ui.label(RichText::new(format!("{n}  {s}")).color(c));
            }
        }
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(e) = self.game.playlist.get(next).cloned() {
                if ui
                    .add(egui::Button::new(RichText::new(tf("▶ Siguiente: {} — {}", &[e.artist, e.title])).size(18.0).strong()).fill(self.th.accent.linear_multiply(0.7)))
                    .clicked()
                {
                    self.game_load(next);
                }
            } else {
                ui.label(RichText::new(t("✔ ¡Fin de la lista!")).size(18.0).color(GOLD));
            }
            if ui.button(t("↻ Repetir esta canción")).clicked() {
                let cur = self.game.current;
                self.game_load(cur);
            }
            if ui.button(t("Volver a elegir canciones")).on_hover_text(t("También con la tecla Esc")).clicked() {
                self.game.phase = Phase::Setup;
            }
        });
        ui.label(RichText::new(t("La puntuación sigue el estilo de UltraStar: hasta 10000 puntos por canción; las notas doradas valen el doble y afinar más da más puntos.")).small().color(dim));
    }
}

/// A small coloured circle (the player's colour).
fn dot(ui: &mut egui::Ui, col: Color32, r: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(r * 2.0 + 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), r, col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_listen_starts_where_the_song_says() {
        let dir = std::env::temp_dir().join(format!("ust_clip_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 60 s of audio where each second has its own level, to see where the piece comes from
        let sr = 8000;
        let buf: Vec<f32> = (0..60 * sr).map(|i| (i / sr) as f32 / 100.0).collect();
        crate::audio::write_wav(&dir.join("a.wav"), &buf, sr as u32).unwrap();
        let txt = dir.join("s.txt");
        std::fs::write(&txt, "#TITLE:T\n#ARTIST:A\n#MP3:a.wav\n#BPM:120\n#GAP:0\n#PREVIEWSTART:30\n: 0 4 0 la\nE\n").unwrap();
        let c = clip_of(&txt).unwrap();
        let (clip, got_sr) = (c.buf, c.sr);
        assert!((c.start - 30.0).abs() < 0.01);
        assert_eq!(got_sr, sr as u32);
        assert_eq!(clip.len(), (CLIP_S as usize) * sr);
        // the middle of the piece is from second 35
        assert!((clip[clip.len() / 2] - 0.35).abs() < 0.011);
        // without #PREVIEWSTART: from about a third of the song
        let song = crate::song::Song::from_txt("#TITLE:T\n#ARTIST:A\n#MP3:a.wav\n#BPM:120\n#GAP:0\n: 0 4 0 la\nE\n").unwrap();
        assert!((clip_start(&song, 60.0) - 19.8).abs() < 0.01);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
