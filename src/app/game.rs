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
    /// in a party: the points of each team (team, points)
    pub teams: Vec<(usize, u32)>,
    /// who beat the song's record, if someone did
    pub record: Option<String>,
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
    /// «Canciones cortas»: only the chorus (the medley, or about SHORT_S seconds) of each song
    pub short: bool,
    /// who asked for each song of the list (its .txt → name), for «Le toca a Marta»
    pub requests: std::collections::HashMap<PathBuf, String>,
    /// the name typed in the kiosk for the next songs added to the list
    pub requester: String,
    /// when the song being sung started: «Le toca a…» shows for a few seconds
    pub turn_at: Option<std::time::Instant>,
    /// «Duelo»: two players face to face, one lane each and a live scoreboard
    pub duel: bool,
    /// while singing a short song: the beats it goes from and to
    pub window: Option<(i32, i32)>,
    /// how loud the songs sound in the game (0 … 1)
    pub volume: f32,
    /// where the songs to choose from come from (None = the app's own library)
    pub source: Option<PathBuf>,
    /// songs found in `source`
    pub source_list: Option<Vec<SongEntry>>,
    /// folders being read on their own thread (None = the library), and where the list arrives
    pub scans: Vec<(Option<PathBuf>, std::sync::mpsc::Receiver<Vec<SongEntry>>)>,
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
    /// «Solo escuchar»: the list plays like a music player, with lyrics and video but no
    /// microphones, beeps or scores, one song after the other
    pub listen: bool,
    pub kv: super::kiosk::KioskView,
    /// times sung and records
    pub stats: super::stats::Stats,
    /// teams and rounds
    pub party: super::party::Party,
    /// game controllers
    pub pad: super::kiosk::PadState,
    /// where the last song stopped (seconds): the «where it went wrong» report only looks before it
    pub ended_at: f64,
    /// that report, worked out once per song (None: not asked for yet)
    pub misses: Option<Vec<super::misses::MissReport>>,
    /// «Pasa el micro», «Modo ensayo», «Letra a ciegas», medals and «Seguir sin parar»
    pub modes: super::gamemodes::Modes,
}

/// A seed for `Rng` from the clock (never 0).
pub(super) fn clock_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7) | 1
}

/// A small random-number generator (xorshift): enough to pick and shuffle songs.
pub(super) struct Rng(u64);

impl Rng {
    pub fn from_clock() -> Rng {
        Rng(clock_seed())
    }

    /// A number from 0 to `n - 1`.
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }

    /// Put `v` in a random order.
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

/// How long the little listen of a song lasts.
const CLIP_S: f64 = 30.0;

/// The kiosk button's pink (the same in every theme, so it always stands out).
const KIOSK_PINK: Color32 = Color32::from_rgb(232, 62, 140);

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

/// How long a short song lasts, more or less (it ends with its phrase).
const SHORT_S: f64 = 40.0;
/// «Justo antes de cantar»: how many seconds before the first phrase the song starts
const GAME_LEAD_SEC: f64 = 6.0;

/// The part of a song sung in «Canciones cortas» (in beats, from the first note to the end of
/// the last): its medley if it has one, else whole phrases for about SHORT_S seconds from where
/// its listen starts (usually the chorus).
pub(super) fn short_window(song: &crate::song::Song, dur: f64) -> Option<(i32, i32)> {
    if let (Some(a), Some(b)) = (song.medley_start, song.medley_end) {
        if b > a {
            return Some((a, b));
        }
    }
    let lines = song.lines(0);
    let from = clip_start(song, dur) - 0.6;
    let first = lines.iter().position(|l| song.beat_to_sec(song.notes[l[0]].start as f64) >= from).unwrap_or(0);
    let start = song.notes[*lines.get(first)?.first()?].start;
    let mut end = start;
    for l in &lines[first..] {
        end = song.line_end_or(l, end);
        if song.beat_to_sec(end as f64) - song.beat_to_sec(start as f64) >= SHORT_S {
            break;
        }
    }
    Some((start, end))
}

/// In a short song (`window`, in beats), only the notes starting inside it count.
pub(super) fn in_window(window: Option<(i32, i32)>, start: i32) -> bool {
    window.map(|(a, b)| start >= a && start < b).unwrap_or(true)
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
        if self.game.found_dirs.is_none() {
            self.game.found_dirs = Some(crate::project::detect_song_dirs());
        }
        // the lists are read on their own thread: the screen shows at once
        self.game_scans_needed();
    }

    /// Start reading a folder of songs on its own thread (None = the library), once.
    fn game_scan(&mut self, target: Option<PathBuf>) {
        if self.game.scans.iter().any(|(t, _)| *t == target) {
            return;
        }
        let dir = target.clone().unwrap_or_else(|| self.library.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::project::scan_library(&dir));
        });
        self.game.scans.push((target, rx));
    }

    /// Read the lists the game screen needs and doesn't have.
    fn game_scans_needed(&mut self) {
        if self.library_list.is_none() {
            self.game_scan(None);
        }
        if let (Some(src), None) = (self.game.source.clone(), &self.game.source_list) {
            self.game_scan(Some(src));
        }
    }

    /// Lists that have arrived from their thread.
    fn game_scans_poll(&mut self, ctx: &egui::Context) {
        if self.screen == Screen::Game {
            self.game_scans_needed();
        }
        let mut i = 0;
        while i < self.game.scans.len() {
            match self.game.scans[i].1.try_recv() {
                Ok(list) => {
                    let (target, _) = self.game.scans.remove(i);
                    match target {
                        None => self.library_list = Some(list),
                        Some(t) if self.game.source.as_ref() == Some(&t) => self.game.source_list = Some(list),
                        Some(_) => {}
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    i += 1;
                }
                Err(_) => {
                    self.game.scans.remove(i);
                }
            }
        }
        if !self.game.scans.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// The songs of the folder chosen are still being read.
    pub(super) fn game_loading(&self) -> bool {
        let target = self.game.source.clone();
        self.game.scans.iter().any(|(t, _)| *t == target)
    }

    /// Choose the folder the songs come from (None = the app's own library).
    fn game_set_source(&mut self, dir: Option<PathBuf>) {
        if dir.as_ref() == Some(&self.library) {
            return self.game_set_source(None);
        }
        self.game.source_list = None;
        self.game.source = dir;
        self.game.filter.clear();
        self.save_config();
        self.game_scans_needed();
    }

    /// The folders offered in the «Canciones de» list: the library, UltraStar's song folders
    /// found on this computer, the one set for «Cantarla en UltraStar» and the one chosen.
    pub(super) fn game_sources(&self) -> Vec<PathBuf> {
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
        if self.game.party.active {
            self.party_set_turn(i);
        }
        self.game.current = i;
        self.game.phase = Phase::Loading;
        self.preview = false;
        self.open_txt_path(e.txt);
        self.screen = Screen::Game;
    }

    /// Called every frame: start the song when it's loaded, notice when it has finished.
    pub(super) fn game_tick(&mut self, ctx: &egui::Context) {
        self.game_scans_poll(ctx);
        // the game's volume only applies on the game's screens; the editor sounds as it is
        crate::player::set_volume(if self.screen == Screen::Game { self.game.volume } else { 1.0 });
        if self.screen != Screen::Game {
            // left the game screen: the song being listened to stops
            if self.game.clip.txt.is_some() || self.game.clip.player.playing {
                self.game.clip.stop();
            }
            return;
        }
        if self.game.phase == Phase::Setup && self.game.party.active {
            self.party_end();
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
                self.modes_song_start();
                // listening only: no microphones; singing: switch them on
                if self.singing() == self.game.listen {
                    self.toggle_mic();
                }
                for s in &mut self.singers {
                    s.sing.clear();
                }
                self.player.seek_paused(self.song.start.max(0.0));
                self.game.phase = Phase::Playing;
                self.game.turn_at = Some(std::time::Instant::now());
                // a short song: from a little before its chorus
                self.game.window = if self.game.short { short_window(&self.song, self.duration()) } else { None };
                if let Some((a, _)) = self.game.window {
                    self.player.seek_paused((self.song.beat_to_sec(a as f64) - 3.0).max(0.0));
                    self.toggle_play();
                } else if self.game.from_start || self.game.listen {
                    // from the very beginning of the audio (or its #START): play first, so the
                    // full-screen view doesn't jump to the first phrase
                    self.toggle_play();
                } else {
                    // just before the singing, with some seconds of margin to get ready
                    let beat = self.song.sec_to_beat(self.player.position());
                    if let Some(first) = self.song.notes.iter().filter(|n| n.end() as f64 > beat).map(|n| n.start).min() {
                        let at = (self.song.beat_to_sec(first as f64) - GAME_LEAD_SEC).max(self.song.start.max(0.0));
                        self.player.seek_paused(at);
                    }
                    self.toggle_play();
                }
                self.enter_preview(ctx);
            }
            Phase::Playing => {
                let mut end = if self.song.end > 0.0 { self.song.end / 1000.0 } else { self.duration() };
                if let Some((_, b)) = self.game.window {
                    // a short song stops a moment after its last phrase
                    end = end.min(self.song.beat_to_sec(b as f64) + 1.5);
                    if self.player.playing && self.player.position() >= end {
                        self.player.pause();
                    }
                }
                // «Modo ensayo»: a slowed song goes on piece by piece, and a phrase can repeat
                if self.practice_tick(end) {
                    return;
                }
                // when the audio runs out by itself the player goes back to 0, so use where it ended
                let pos_now = if self.player.playing { self.player.position() } else { self.player.ended_at.unwrap_or(self.player.position()) };
                let finished = !self.player.playing && (pos_now >= end - 0.3 || self.player.ended_at.is_some());
                if finished && self.preview {
                    self.exit_preview(ctx);
                }
                if !self.preview && self.game.listen {
                    // listening: on to the next song; Esc (or the end of the list) goes back
                    self.player.stop();
                    let next = self.game.current + 1;
                    if finished && next < self.game.playlist.len() {
                        self.game_load(next);
                    } else {
                        self.game.listen = false;
                        self.game.phase = Phase::Setup;
                    }
                    return;
                }
                if !self.preview {
                    // the song ended, or Esc was pressed
                    let pos = pos_now;
                    self.player.stop();
                    let scores: Vec<(String, Color32, u32)> = self.singers.iter().enumerate().map(|(k, s)| (s.name.clone(), s.col(), self.score_of(k).unwrap_or(0))).collect();
                    let title = format!("{} — {}", self.song.artist, self.song.title);
                    // it counts as sung from half the song on
                    let mut record = None;
                    let practice = self.practice_on();
                    self.award_medals(pos, end);
                    if pos >= end * 0.5 && !practice {
                        let named: Vec<(String, u32)> = scores.iter().map(|(n, _, p)| (n.clone(), *p)).collect();
                        if self.game.stats.record(&self.song.artist, &self.song.title, &named, self.game.difficulty.index()) {
                            record = named.iter().max_by_key(|x| x.1).map(|x| x.0.clone());
                        }
                    }
                    let teams = if self.game.party.active { self.party_round_points(&scores) } else { vec![] };
                    let title = if practice { format!("{title} · {}", t("🎓 ensayo")) } else { title };
                    self.modes_song_end();
                    self.game.rounds.push(Round { title, scores, teams, record });
                    self.game.ended_at = pos;
                    self.game.misses = None;
                    self.game.phase = Phase::Results;
                }
            }
            _ => {}
        }
    }

    pub(super) fn game_screen(&mut self, ctx: &egui::Context) {
        self.game.clip.tick(ctx);
        let mut old_style = None;
        if self.game.kiosk {
            self.kiosk_keep_fullscreen(ctx);
            if self.game.phase == Phase::Setup {
                self.kiosk_drop_one_off();
                self.kiosk_screen(ctx);
                return;
            }
            // the results look like the kiosk too: dark and big
            old_style = Some(ctx.style());
            self.kiosk_style(ctx);
        }
        let bg = if old_style.is_some() { Color32::from_rgb(13, 11, 22) } else { self.th.bg };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(24.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let room = if self.game.phase == Phase::Setup && !self.game.kiosk { 290.0 } else { 0.0 };
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - room);
                    ui.label(RichText::new(t("🎮 Modo Juego")).size(28.0).strong().color(self.th.accent));
                    ui.label(RichText::new(t("Elige canciones y jugadores, y a cantar. Cada canción se canta a pantalla completa con los micrófonos encendidos.")).color(self.th.dim));
                });
                // the kiosk, big and pink so nobody misses it
                if self.game.phase == Phase::Setup && !self.game.kiosk {
                    // the button with its line under it, so it never runs over the title
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                      // centred in a block of its own: the text stays in the middle of the button
                      ui.allocate_ui_with_layout(Vec2::new(270.0, 0.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                        let b = egui::Button::new(RichText::new(t("🖼 Modo kiosko")).size(24.0).strong().color(Color32::WHITE))
                            .fill(KIOSK_PINK)
                            .stroke(egui::Stroke::new(2.0_f32, Color32::from_rgb(255, 170, 205)))
                            .corner_radius(16.0)
                            .min_size(Vec2::new(250.0, 62.0));
                        if ui.add(b).on_hover_text(t("Pantalla completa con las canciones en una rejilla de portadas, como una máquina de karaoke")).clicked() {
                            self.set_kiosk(ui.ctx(), true);
                        }
                        ui.add(egui::Label::new(RichText::new(t("Pantalla completa con portadas, ideal para fiestas")).small().color(self.th.dim)).truncate());
                      });
                    });
                }
            });
            ui.add_space(10.0);
            match self.game.phase {
                Phase::Results => self.game_results(ui),
                Phase::Loading | Phase::Playing => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(tf("Preparando «{}»…", std::slice::from_ref(&self.song.title))).size(18.0));
                    });
                    if let Some(who) = self.requested_by(self.game.current).map(str::to_string) {
                        ui.add_space(20.0);
                        ui.label(RichText::new(tf("🎤 ¡Le toca a {}!", &[who])).size(44.0).strong().color(GOLD));
                    }
                    if ui.button(t("Cancelar")).clicked() {
                        self.player.stop();
                        self.modes_song_end();
                        self.game.phase = Phase::Setup;
                    }
                }
                Phase::Setup => self.game_setup(ui),
            }
        });
        if let Some(s) = old_style {
            ctx.set_style(s);
            return;
        }
        if self.game.show_look && self.game.phase == Phase::Setup {
            let mut open = true;
            Win::new(t("🎨 Aspecto de la pantalla"))
                .open(&mut open)
                .default_size([680.0, 760.0])
                .collapsible(false)
                // the window scrolls by itself (a second scroll inside made it shrink to a strip)
                .show(ctx, |ui| self.look_ui(ui));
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
            if self.game_loading() {
                ui.spinner();
                ui.label(RichText::new(t("Leyendo las canciones…")).color(self.th.dim));
            }
        });
    }

    /// Add three songs of `list` at random.
    pub(super) fn game_random3(&mut self, list: &[SongEntry]) {
        if list.is_empty() {
            return;
        }
        let mut rng = Rng::from_clock();
        for _ in 0..3 {
            let e = &list[rng.below(list.len())];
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
                    if let Some(who) = self.game.requests.get(&e.txt).filter(|s| !s.trim().is_empty()) {
                        ui.label(RichText::new(tf("pide {}", std::slice::from_ref(who))).color(GOLD));
                    }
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
                let e = self.game.playlist.remove(k);
                self.game.requests.remove(&e.txt);
            }
            Some((k, d)) => self.game.playlist.swap(k, (k as i32 + d) as usize),
            None => {}
        }
        if self.game.playlist.len() > 1 {
            ui.horizontal(|ui| {
                if ui.small_button(t("🔀 Mezclar")).clicked() {
                    Rng::from_clock().shuffle(&mut self.game.playlist);
                }
                if ui.small_button(t("Vaciar")).clicked() {
                    self.game.playlist.clear();
                    self.game.requests.clear();
                }
            });
        }
    }

    /// Who asked for song number `i` of the list, if somebody did.
    pub(super) fn requested_by(&self, i: usize) -> Option<&str> {
        let e = self.game.playlist.get(i)?;
        self.game.requests.get(&e.txt).map(std::string::String::as_str).filter(|s| !s.trim().is_empty())
    }

    /// A duel is on: two players singing in the game.
    pub(super) fn duel_on(&self) -> bool {
        self.game.duel && self.in_game() && self.players() == 2
    }

    /// How many players, their names and colours, shared notes or one lane each.
    pub(super) fn game_players_ui(&mut self, ui: &mut egui::Ui) {
        if ui
            .checkbox(&mut self.game.duel, t("🔥 Duelo: dos jugadores cara a cara"))
            .on_hover_text(t("Cada uno en su fila de notas y un marcador en directo arriba que se inclina hacia el que va ganando"))
            .changed()
        {
            if self.game.duel && self.singers.len() != 2 {
                while self.singers.len() < 2 {
                    let s = singers::next_singer(&self.singers, "");
                    self.singers.push(s);
                }
                self.singers.truncate(2);
                if self.singing() {
                    self.toggle_mic();
                }
            }
            self.save_config();
        }
        if self.game.duel && self.singers.len() != 2 {
            ui.label(RichText::new(t("El duelo es para dos jugadores: elige 2.")).small().color(GOLD));
        }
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
        let size = if self.game.kiosk { 22.0 } else { 16.0 };
        ui.horizontal(|ui| {
            for d in Difficulty::ALL {
                if ui.selectable_label(self.game.difficulty == d, RichText::new(d.label()).size(size)).on_hover_text(d.hint()).clicked() && self.game.difficulty != d {
                    self.game.difficulty = d;
                    self.save_config();
                }
            }
        });
        ui.label(RichText::new(self.game.difficulty.hint()).small().color(dim));
        ui.add_space(4.0);
        if ui
            .checkbox(&mut self.game.short, t("⚡ Canciones cortas: solo el estribillo"))
            .on_hover_text(t("Cada canción dura unos 40 segundos: su medley si lo tiene, o las frases desde el estribillo. Para rondas rápidas en fiestas."))
            .changed()
        {
            self.save_config();
        }
        if ui.checkbox(&mut self.game.tones, t("🎹 Que suene el pitido de las notas")).on_hover_text(t("Un tono que marca la nota que toca cantar, como guía. Apágalo para jugar solo con la canción.")).changed() {
            self.save_config();
        }
        self.game_volume_ui(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Empezar"));
            let a = ui.selectable_value(&mut self.game.from_start, false, t("Justo antes de cantar")).on_hover_text(t("Se salta la introducción: arranca unos segundos antes de la primera frase, con tiempo para prepararse"));
            let b = ui.selectable_value(&mut self.game.from_start, true, t("Desde el principio")).on_hover_text(t("Suena la canción entera, con su introducción"));
            if a.changed() || b.changed() {
                self.save_config();
            }
        });
        self.game_modes_ui(ui);
    }

    /// Videos need ffmpeg: when it is missing, say so and offer to install it right here.
    pub(super) fn ffmpeg_missing_ui(&mut self, ui: &mut egui::Ui, size: f32) {
        if self.has_ffmpeg {
            return;
        }
        let installing = self.job.as_ref().filter(|j| j.label == t("Instalando ffmpeg")).map(|j| j.progress.get());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("🎬 Los vídeos no se verán: falta ffmpeg")).size(size).color(GOLD));
            match installing {
                Some(p) => {
                    ui.add(egui::Spinner::new());
                    ui.label(RichText::new(tf("Instalando… {} %", &[format!("{:.0}", p * 100.0)])).size(size));
                }
                None => {
                    let where_ = tools::ffmpeg_local_dir().display().to_string();
                    let b = egui::Button::new(RichText::new(t("Instalar ffmpeg (unos 80 MB)")).size(size));
                    if ui.add_enabled(!self.busy(), b).on_hover_text(tf("Se guarda en la carpeta de la app, sin tocar el sistema:\n{}", &[where_])).clicked() {
                        self.start_install_ffmpeg();
                    }
                }
            }
        });
    }

    /// «🔊 Volumen»: a slider and quick − / + buttons for how loud the songs sound.
    pub(super) fn game_volume_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mut changed = false;
            ui.label(t("🔊 Volumen"));
            if ui.button("−").on_hover_text(t("Más bajo")).clicked() {
                self.game.volume = (self.game.volume - 0.1).max(0.0);
                changed = true;
            }
            let mut pct = (self.game.volume * 100.0).round();
            // in the kiosk the number is only shown (− and + and the bar change it)
            let kiosk = self.kiosk_on();
            if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").step_by(5.0).show_value(!kiosk)).changed() {
                self.game.volume = pct / 100.0;
                changed = true;
            }
            if kiosk {
                ui.label(RichText::new(format!("{pct:.0} %")).strong());
            }
            if ui.button("+").on_hover_text(t("Más alto")).clicked() {
                self.game.volume = (self.game.volume + 0.1).min(1.0);
                changed = true;
            }
            if changed {
                self.game.volume = (self.game.volume * 20.0).round() / 20.0;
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
        self.game.listen = false;
        self.game.rounds.clear();
        self.game_load(0);
    }

    /// Play the list just to listen: lyrics and video, no microphones and no scores.
    pub(super) fn game_listen(&mut self) {
        self.game.listen = true;
        self.game.rounds.clear();
        self.game_load(0);
    }

    fn game_setup(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        let list = self.game_songs();
        let h = (ui.available_height() - 90.0).max(220.0);
        // a clear gap between the two columns, so the boxes don't touch
        let gap = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 18.0;
        ui.columns(2, |cols| {
            let [left, right] = cols else { return };
            left.spacing_mut().item_spacing.x = gap;
            right.spacing_mut().item_spacing.x = gap;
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
                    });
                    let shown = self.game_filtered(&list);
                    if list.iter().any(|e| e.has_video) {
                        self.ffmpeg_missing_ui(ui, 14.0);
                    }
                    if list.is_empty() {
                        ui.label(RichText::new(t("No hay canciones con audio en esta carpeta. Elige otra arriba o añade .txt sueltos.")).color(dim));
                    }
                    // every song, however many: only the rows on screen are drawn
                    let row_h = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body)) + 2.0;
                    // the list starts under a line, never under the buttons
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("game_lib").max_height((ui.available_height() - 24.0).min(h - 110.0).max(110.0)).auto_shrink([false, true]).show_rows(ui, row_h, shown.len(), |ui, rows| {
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
            // on a short window this column scrolls instead of being cut off at the bottom
            egui::ScrollArea::vertical().id_salt("game_right").auto_shrink([false, false]).show(right, |ui| {
                super::ui::card(ui, &tf("🎤 Lista para cantar ({})", &[self.game.playlist.len().to_string()]), None, dim, |ui| {
                    self.game_playlist_ui(ui, (h * 0.45).max(120.0));
                });
                super::ui::card(ui, &tf("👥 Jugadores ({})", &[self.singers.len().to_string()]), Some(t("Cada uno con su micrófono y su color. En los duetos, elige qué cantante hace cada uno.")), dim, |ui| {
                    self.game_players_ui(ui);
                });
                super::ui::card(ui, t("🎯 Dificultad y sonido"), Some(t("Cuanto más cerca de la nota cantes, más puntos; la dificultad decide cuánto fallo se perdona.")), dim, |ui| {
                    self.game_rules_ui(ui);
                });
                egui::CollapsingHeader::new(RichText::new(t("🏅 Medallas")).strong()).id_salt("game_medals").show(ui, |ui| self.medals_ui(ui));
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
                if ui
                    .add_enabled(self.game_can_start(), egui::Button::new(RichText::new(t("🎵 Solo escuchar")).size(18.0)).min_size(Vec2::new(220.0, 36.0)))
                    .on_hover_text(t("Modo reproducción: suena la lista entera con su letra y su vídeo, una canción tras otra, sin micrófonos ni puntos. Esc para parar."))
                    .clicked()
                {
                    self.game_listen();
                }
                ui.label(RichText::new(t("Durante la canción: Espacio pausa, Esc termina la canción y enseña la puntuación.")).small().color(dim));
            });
        });
        ui.spacing_mut().item_spacing.x = gap;
    }

    fn game_results(&mut self, ui: &mut egui::Ui) {
        // Esc: back to choosing songs
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.game.phase = Phase::Setup;
            return;
        }
        let dim = if self.game.kiosk { Color32::from_gray(160) } else { self.th.dim };
        let next = self.game.current + 1;
        // Enter (or A on a game controller): the next song, or back to choosing at the end
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.busy() {
            if next < self.game.playlist.len() {
                self.game_load(next);
            } else {
                self.game.phase = Phase::Setup;
            }
            return;
        }
        if self.game.party.active {
            self.party_results(ui);
        }
        if let Some(r) = self.game.rounds.last() {
            ui.label(RichText::new(&r.title).size(22.0).strong());
            // a duel: who won
            if self.game.duel && r.scores.len() == 2 {
                let (a, b) = (&r.scores[0], &r.scores[1]);
                let (txt, col) = match a.2.cmp(&b.2) {
                    std::cmp::Ordering::Greater => (tf("👑 ¡Gana el duelo {}!", std::slice::from_ref(&a.0)), a.1),
                    std::cmp::Ordering::Less => (tf("👑 ¡Gana el duelo {}!", std::slice::from_ref(&b.0)), b.1),
                    std::cmp::Ordering::Equal => (t("¡Empate en el duelo!").to_string(), GOLD),
                };
                ui.label(RichText::new(txt).size(30.0).strong().color(col));
            }
            if let Some(who) = &r.record {
                ui.label(RichText::new(tf("🏆 ¡Nuevo récord de esta canción: {}!", std::slice::from_ref(who))).size(22.0).strong().color(GOLD));
            }
            self.new_medals_ui(ui);
            if self.game.modes.blind {
                ui.label(RichText::new(t("🙈 Letra a ciegas: los puntos incluyen hasta 1000 extra por las frases de memoria.")).small().color(dim));
            }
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
        // optional: where each player went wrong in this song
        if !self.game.rounds.is_empty() {
            ui.add_space(8.0);
            self.misses_ui(ui, dim);
        }
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(e) = self.game.playlist.get(next).cloned() {
                let label = match self.requested_by(next) {
                    Some(who) => tf("▶ Siguiente: {} — {} (le toca a {})", &[e.artist, e.title, who.to_string()]),
                    None => tf("▶ Siguiente: {} — {}", &[e.artist, e.title]),
                };
                if ui
                    .add(egui::Button::new(RichText::new(label).size(18.0).strong()).fill(self.th.accent.linear_multiply(0.7)))
                    .clicked()
                {
                    self.game_load(next);
                }
            } else {
                ui.label(RichText::new(t("✔ ¡Fin de la lista!")).size(18.0).color(GOLD)).on_hover_text(t("Enter: volver a elegir canciones"));
            }
            if ui.button(t("↻ Repetir esta canción")).clicked() {
                let cur = self.game.current;
                self.game_load(cur);
            }
            if ui.button(t("Volver a elegir canciones")).on_hover_text(t("También con la tecla Esc (o B en el mando)")).clicked() {
                self.game.phase = Phase::Setup;
            }
        });
        self.queue_ui(ui);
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
    fn a_short_song_is_its_medley_or_some_phrases_from_the_chorus() {
        // 30 phrases of 4 s each (BPM 120: a beat is 1/8 s), 2 s apart
        let mut txt = String::from("#TITLE:T\n#ARTIST:A\n#MP3:a.mp3\n#BPM:120\n#GAP:0\n");
        for k in 0..30 {
            txt.push_str(&format!(": {} 32 0 la\n- {}\n", k * 48, k * 48 + 40));
        }
        txt.push_str("E\n");
        let mut song = crate::song::Song::from_txt(&txt).unwrap();
        let dur = 30.0 * 6.0;
        let (a, b) = short_window(&song, dur).unwrap();
        // from the first phrase after a third of the song, whole phrases for about 40 s
        assert_eq!(a, 10 * 48);
        let secs = song.beat_to_sec(b as f64) - song.beat_to_sec(a as f64);
        assert!((SHORT_S..SHORT_S + 6.0).contains(&secs), "{secs}");
        assert!(song.notes.iter().any(|n| n.end() == b));
        // with a medley, the medley
        song.medley_start = Some(96);
        song.medley_end = Some(300);
        assert_eq!(short_window(&song, dur), Some((96, 300)));
    }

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
        // a short song: whole phrases from the chorus, about SHORT_S seconds
        let (text, _) = crate::textenc::read(&txt).unwrap();
        let song = crate::song::Song::from_txt(&text).unwrap();
        let (a, b) = short_window(&song, 60.0).unwrap();
        assert!(a < b && song.notes.iter().any(|n| n.start == a) && song.notes.iter().any(|n| n.end() == b));
        let c = clip_of(&txt).unwrap();
        let (clip, got_sr) = (c.buf, c.sr);
        assert!((c.start - 30.0).abs() < 0.01);
        assert_eq!(got_sr, sr as u32);
        assert_eq!(clip.len(), (CLIP_S as usize) * sr);
        // the middle of the piece is from half a clip after second 30
        let mid = (30.0 + CLIP_S / 2.0) as f32 / 100.0;
        assert!((clip[clip.len() / 2] - mid).abs() < 0.011);
        // without #PREVIEWSTART: from about a third of the song
        let song = crate::song::Song::from_txt("#TITLE:T\n#ARTIST:A\n#MP3:a.wav\n#BPM:120\n#GAP:0\n: 0 4 0 la\nE\n").unwrap();
        assert!((clip_start(&song, 60.0) - 19.8).abs() < 0.01);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
