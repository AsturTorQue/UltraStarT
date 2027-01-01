//! Song checks before saving, automatic GAP from the voice, duets from two voice tracks
//! and checking/fixing many songs of the library at once.

use super::*;
use crate::check::{self, Issue, Kind};
use egui::RichText;
use std::path::Path;

// ------------------------------------------------------------------ state

#[derive(Default)]
pub(crate) struct CheckState {
    pub show: bool,
    /// Some(save_as) when the window was opened by a save
    pub pending_save: Option<bool>,
    /// the person chose "save anyway": don't ask again for this song
    pub quiet: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum DuetSrc {
    Voice,
    FullVoice,
    Backing,
    Mix,
    File,
}

pub(crate) struct DuetSetup {
    pub show: bool,
    pub src: [DuetSrc; 2],
    pub file: [Option<PathBuf>; 2],
}

impl Default for DuetSetup {
    fn default() -> Self {
        DuetSetup { show: false, src: [DuetSrc::Voice, DuetSrc::Backing], file: [None, None] }
    }
}

#[derive(Clone)]
pub(crate) struct LibRow {
    pub txt: PathBuf,
    pub name: String,
    pub issues: Vec<Issue>,
    pub selected: bool,
    pub fixed: bool,
    pub error: Option<String>,
}

/// The sections of «Revisar la biblioteca»: which songs are shown, and what gets fixed.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum LibTab {
    #[default]
    Problems,
    Fine,
    All,
    Fixes,
}

impl LibTab {
    const ALL: [LibTab; 4] = [LibTab::Problems, LibTab::Fine, LibTab::All, LibTab::Fixes];

    fn title(self) -> &'static str {
        match self {
            LibTab::Problems => t("⚠ Con algo que revisar"),
            LibTab::Fine => t("✔ Sin problemas"),
            LibTab::All => t("🎵 Todas las canciones"),
            LibTab::Fixes => t("⚙ Qué se arregla"),
        }
    }

    fn shows(self, r: &LibRow) -> bool {
        let bad = !r.issues.is_empty() || r.error.is_some();
        match self {
            LibTab::Problems => bad,
            LibTab::Fine => !bad,
            _ => true,
        }
    }
}

pub(crate) struct LibCheck {
    pub show: bool,
    /// the folder chosen here, and the one the results are of
    pub root: Option<PathBuf>,
    pub rows_of: PathBuf,
    pub scanning: bool,
    pub rows: Vec<LibRow>,
    pub fix_overlap: bool,
    pub fix_empty: bool,
    pub fix_long: bool,
    pub tab: LibTab,
    pub report: String,
}

impl Default for LibCheck {
    fn default() -> Self {
        LibCheck { show: false, root: None, rows_of: PathBuf::new(), scanning: false, rows: vec![], fix_overlap: true, fix_empty: true, fix_long: true, tab: LibTab::Problems, report: String::new() }
    }
}

fn read_song(p: &Path) -> Result<(Song, bool), String> {
    let (text, _) = crate::textenc::read(p).map_err(|e| e.to_string())?;
    let v110 = text.lines().any(|l| l.trim_start().to_uppercase().starts_with("#VERSION:1"));
    Song::from_txt(&text).map(|s| (s, v110))
}

/// Scan every song of a folder (runs in the background).
pub(crate) fn scan_library_issues(root: &Path, progress: &Progress) -> Vec<LibRow> {
    let list = crate::project::scan_library(root);
    let n = list.len().max(1);
    let mut rows = vec![];
    for (k, e) in list.iter().enumerate() {
        progress.set(k as f32 / n as f32);
        let name = format!("{} — {}", e.artist, e.title);
        match read_song(&e.txt) {
            Ok((s, _)) => {
                let mut issues = check::check(&s);
                if let Some(dir) = e.txt.parent() {
                    issues.extend(check::check_files(&s, dir));
                }
                rows.push(LibRow { txt: e.txt.clone(), name, issues, selected: false, fixed: false, error: None });
            }
            Err(err) => rows.push(LibRow { txt: e.txt.clone(), name, issues: vec![], selected: false, fixed: false, error: Some(err) }),
        }
    }
    rows.sort_by(|a, b| b.issues.len().cmp(&a.issues.len()).then(a.name.cmp(&b.name)));
    rows
}

/// Fix one file in place, keeping a copy of the original next to it (.txt.bak) the first time.
pub(crate) fn fix_file(p: &Path, kinds: &[Kind]) -> Result<(usize, Vec<Issue>), String> {
    let (mut s, v110) = read_song(p)?;
    let changed = check::fix(&mut s, kinds);
    if changed > 0 {
        let bak = p.with_extension("txt.bak");
        if !bak.exists() {
            std::fs::copy(p, &bak).map_err(|e| e.to_string())?;
        }
        let fmt = if v110 { FormatVersion::V110 } else { FormatVersion::Classic };
        files::write_song(p, s.to_txt(fmt)).map_err(|e| e.to_string())?;
    }
    let mut left = check::check(&s);
    if let Some(dir) = p.parent() {
        left.extend(check::check_files(&s, dir));
    }
    Ok((changed, left))
}

impl App {
    // ------------------------------------------------------------------ checks

    fn song_issues(&self) -> Vec<Issue> {
        let mut v = check::check(&self.song);
        let dir = self.txt_path.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf)).or(self.project_dir.clone());
        if let Some(d) = dir {
            // files the app copies itself when saving aren't missing
            v.extend(check::check_files(&self.song, &d).into_iter().filter(|i| {
                let f = &i.detail;
                !(f == &self.song.audio_file && self.audio.is_some())
                    && !(f == &self.song.cover && self.cover_src.is_some())
                    && !(f == &self.song.background && self.background_src.is_some())
                    && !(f == &self.song.video && self.video_src.is_some())
                    && !(f == &self.song.vocals_file || f == &self.song.instrumental_file)
            }));
        }
        v
    }

    /// Before saving: if something looks wrong, show it first. Returns true to go on saving.
    pub(super) fn check_before_save(&mut self, save_as: bool) -> bool {
        if self.checks.quiet {
            return true;
        }
        if self.song_issues().is_empty() {
            return true;
        }
        self.checks.show = true;
        self.checks.pending_save = Some(save_as);
        false
    }

    pub(super) fn open_checks(&mut self) {
        self.checks.show = true;
        win::raise(t("🔎 Comprobar la canción"));
        self.checks.pending_save = None;
    }

    pub(super) fn focus_note(&mut self, i: usize) {
        let Some(n) = self.song.notes.get(i) else { return };
        if self.song.duet {
            self.active_player = n.player;
        }
        self.selected = [i].into_iter().collect();
        self.view.scroll_beat = n.start as f64 - 12.0;
        self.view.pitch_top = n.pitch as f32 + 60.0 + 8.0;
        self.screen = Screen::Editor;
    }

    pub(super) fn breaks_at_pauses(&mut self) {
        if self.song.notes.is_empty() {
            return;
        }
        self.history_commit();
        let n = check::breaks_at_pauses(&mut self.song, 0.6);
        self.selected.clear();
        self.dirty = true;
        self.status = tf("Frases colocadas en las pausas de la voz: {}", &[n.to_string()]);
    }

    pub(super) fn auto_golden(&mut self) {
        self.history_commit();
        let n = check::auto_golden(&mut self.song, 0.08);
        self.dirty = n > 0 || self.dirty;
        self.status = if n == 0 { t("La canción ya tiene notas doradas (o no hay notas largas)").into() } else { tf("Marcadas {} notas doradas", &[n.to_string()]) };
    }

    fn apply_fixes(&mut self, kinds: &[Kind]) {
        self.history_commit();
        let n = check::fix(&mut self.song, kinds);
        self.selected.clear();
        self.status = tf("Arreglados {} problemas", &[n.to_string()]);
    }

    pub(super) fn checks_window(&mut self, ctx: &egui::Context) {
        let issues = self.song_issues();
        let mut open = self.checks.show;
        let mut focus = None;
        let mut fix: Option<Vec<Kind>> = None;
        let mut save_now = false;
        let mut cancel = false;
        Win::new(t("🔎 Comprobar la canción")).open(&mut open).default_width(430.0).resizable(true).show(ctx, |ui| {
            if self.checks.pending_save.is_some() {
                ui.label(RichText::new(t("Antes de guardar, he encontrado esto:")).strong());
            }
            if let Some(d) = crate::check::difficulty(&self.song) {
                let col = [RAP, Color32::from_rgb(120, 200, 255), crate::theme::warn(), Color32::from_rgb(255, 110, 90)][d.level.min(3)];
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tf("Dificultad: {}", &[d.label().to_string()])).strong().color(col));
                    ui.label(
                        RichText::new(tf("{} sílabas/s de media, la frase más rápida {} · {} semitonos de registro · {} saltos grandes", &[
                            format!("{:.1}", d.syllables_per_sec),
                            format!("{:.1}", d.fastest),
                            d.range.to_string(),
                            d.big_jumps.to_string(),
                        ]))
                        .small()
                        .color(self.th.dim),
                    );
                });
                ui.separator();
            }
            if issues.is_empty() {
                ui.colored_label(RAP, t("✔ Todo correcto: la canción está lista para UltraStar."));
            } else {
                let mut kinds: Vec<Kind> = issues.iter().map(|i| i.kind).collect();
                kinds.sort();
                kinds.dedup();
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    ui.vertical(|ui| {
                        for k in &kinds {
                            let list: Vec<&Issue> = issues.iter().filter(|i| i.kind == *k).collect();
                            ui.horizontal(|ui| {
                                let col = if k.serious() { Color32::from_rgb(255, 110, 90) } else { crate::theme::warn() };
                                ui.label(RichText::new(format!("{} {} ({})", if k.serious() { "⛔" } else { "⚠" }, k.label(), list.len())).strong().color(col));
                                if k.fixable() && ui.small_button(t("🔧 Arreglar")).clicked() {
                                    fix = Some(vec![*k]);
                                }
                            });
                            ui.label(RichText::new(kind_help(*k)).small().color(self.th.dim));
                            for i in list.iter().take(12) {
                                let txt = if i.detail.is_empty() { "·".to_string() } else { format!("· {}", i.detail) };
                                if let Some(n) = i.note {
                                    if ui.link(txt).on_hover_text(t("Ir a la nota")).clicked() {
                                        focus = Some(n);
                                    }
                                } else {
                                    ui.label(txt);
                                }
                            }
                            if list.len() > 12 {
                                ui.label(RichText::new(tf("… y {} más", &[(list.len() - 12).to_string()])).color(self.th.dim));
                            }
                            ui.add_space(4.0);
                        }
                    });
                });
                ui.separator();
                let fixable: Vec<Kind> = kinds.iter().copied().filter(|k| k.fixable()).collect();
                if !fixable.is_empty() && ui.button(RichText::new(t("🔧 Arreglar todo lo que se puede arreglar solo")).strong()).clicked() {
                    fix = Some(fixable);
                }
            }
            if self.checks.pending_save.is_some() {
                ui.separator();
                ui.horizontal(|ui| {
                    let label = if issues.is_empty() { t("💾 Guardar") } else { t("💾 Guardar igual") };
                    if ui.button(label).clicked() {
                        save_now = true;
                    }
                    if ui.button(t("Cancelar")).clicked() {
                        cancel = true;
                    }
                });
                if !issues.is_empty() {
                    ui.checkbox(&mut self.checks.quiet, t("No volver a avisar al guardar esta canción"));
                }
            }
        });
        if let Some(i) = focus {
            self.focus_note(i);
        }
        if let Some(k) = fix {
            self.apply_fixes(&k);
        }
        if cancel {
            open = false;
            self.checks.pending_save = None;
        }
        if save_now {
            let save_as = self.checks.pending_save.take().unwrap_or(false);
            open = false;
            let quiet = self.checks.quiet;
            self.checks.quiet = true;
            self.save_txt(save_as);
            self.checks.quiet = quiet;
        }
        if !open {
            self.checks.pending_save = None;
        }
        self.checks.show = open;
    }

    /// One line for the save step: "✔ ready" or what's wrong.
    pub(super) fn checks_line(&mut self, ui: &mut egui::Ui) {
        let issues = self.song_issues();
        ui.horizontal_wrapped(|ui| {
            if issues.is_empty() {
                ui.colored_label(RAP, t("✔ Sin problemas"));
            } else {
                let serious = issues.iter().any(|i| i.kind.serious());
                ui.colored_label(if serious { Color32::from_rgb(255, 110, 90) } else { crate::theme::warn() }, tf("⚠ {} cosas que revisar", &[issues.len().to_string()]))
                    .on_hover_text(check::summary(&issues));
            }
            if ui.button(t("🔎 Comprobar")).on_hover_text(t("Busca notas que se pisan, sílabas vacías, frases demasiado largas y datos que faltan")).clicked() {
                self.open_checks();
            }
        });
    }

    // ------------------------------------------------------------------ GAP from the voice

    fn note_times(&self) -> Vec<(f64, f64, f32)> {
        self.song
            .notes
            .iter()
            .filter(|n| (!self.song.duet || n.player == self.active_player) && n.kind != NoteKind::Freestyle)
            .map(|n| (self.song.beat_to_sec(n.start as f64), self.song.beat_to_sec(n.end() as f64), (n.pitch + 60) as f32))
            .collect()
    }

    /// 🎯 Move the GAP so the notes fall where the voice really sings.
    pub(super) fn auto_gap(&mut self) {
        if let Some(a) = &self.analysis {
            let track = a.track.clone();
            self.gap_from_track(&track);
            return;
        }
        let src = self.vocal.clone().or(self.audio.clone());
        let Some(src) = src else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        let s = self.settings.clone();
        let is_voice = self.vocal.is_some();
        self.spawn_job(t("Escuchando dónde canta la voz"), move |p| {
            let mut s = s;
            if is_voice {
                s.vocal_focus = false;
            }
            JobMsg::GapTrack(analysis::voice_track(&src.channels, src.sr, &s, p))
        });
    }

    pub(super) fn gap_from_track(&mut self, track: &analysis::PitchTrack) {
        let notes = self.note_times();
        if notes.is_empty() {
            // no notes yet: beat 0 goes where the voice starts
            let mut run = 0;
            for (f, m) in track.midi.iter().enumerate() {
                run = if m.is_nan() { 0 } else { run + 1 };
                if run >= 15 {
                    let t0 = analysis::frame_time(f + 1 - run);
                    self.history_commit();
                    self.song.gap = (t0 * 1000.0).round();
                    self.status = tf("La voz empieza a los {} s: GAP puesto ahí.", &[format!("{t0:.2}")]);
                    return;
                }
            }
            self.status = t("No se ha encontrado voz en el audio").into();
            return;
        }
        match analysis::best_shift(track, &notes, 3.0) {
            Some((shift, before, after)) if after > before + 0.02 && shift.abs() >= 0.005 => {
                self.history_commit();
                let ms = (shift * 1000.0).round();
                self.song.gap += ms;
                self.status = tf(
                    "GAP ajustado {} ms: las notas coinciden con la voz un {} % (antes {} %).",
                    &[format!("{ms:+}"), format!("{:.0}", after * 100.0), format!("{:.0}", before * 100.0)],
                );
            }
            Some((_, before, _)) => {
                self.status = tf("El GAP ya coincide con la voz ({} %).", &[format!("{:.0}", before * 100.0)]);
            }
            None => self.status = t("No se ha encontrado voz en el audio").into(),
        }
    }

    // ------------------------------------------------------------------ duets

    fn duet_src_label(s: DuetSrc) -> &'static str {
        match s {
            DuetSrc::Voice => t("Voz aislada (o principal)"),
            DuetSrc::FullVoice => t("Voz completa (antes de quitar coros)"),
            DuetSrc::Backing => t("Coros separados"),
            DuetSrc::Mix => t("Audio original"),
            DuetSrc::File => t("Otro archivo…"),
        }
    }

    fn duet_src_available(&self, s: DuetSrc) -> bool {
        match s {
            DuetSrc::Voice => self.vocal.is_some(),
            DuetSrc::FullVoice => self.voice_full.is_some(),
            DuetSrc::Backing => self.backing.is_some(),
            DuetSrc::Mix => self.audio.is_some(),
            DuetSrc::File => true,
        }
    }

    pub(super) fn duet_window(&mut self, ctx: &egui::Context) {
        // if a chosen track doesn't exist, start from something that does
        if !self.duet_src_available(self.duet.src[0]) {
            self.duet.src[0] = if self.vocal.is_some() { DuetSrc::Voice } else if self.audio.is_some() { DuetSrc::Mix } else { DuetSrc::File };
        }
        if !self.duet_src_available(self.duet.src[1]) {
            self.duet.src[1] = if self.backing.is_some() { DuetSrc::Backing } else { DuetSrc::File };
        }
        let mut open = self.duet.show;
        let mut start = false;
        Win::new(t("👥 Dueto desde dos pistas de voz")).open(&mut open).default_width(430.0).resizable(false).show(ctx, |ui| {
            ui.label(
                RichText::new(t("Cada cantante sale de su propia pista de voz: por ejemplo, la voz principal y los coros separados, o dos archivos con cada voz. Las notas se colocan con el BPM y GAP actuales."))
                    .color(self.th.dim),
            );
            ui.add_space(6.0);
            for k in 0..2 {
                ui.horizontal(|ui| {
                    let name = if k == 0 { self.song.p1_name.clone() } else { self.song.p2_name.clone() };
                    ui.label(RichText::new(name).strong().color(if k == 0 { NOTE_BLUE } else { NOTE_P2 }));
                    let all = [DuetSrc::Voice, DuetSrc::FullVoice, DuetSrc::Backing, DuetSrc::Mix, DuetSrc::File].map(Self::duet_src_label);
                    kit::choice(ui, ("duet_src", k), 230.0, Self::duet_src_label(self.duet.src[k]), all, |ui| {
                        for s in [DuetSrc::Voice, DuetSrc::FullVoice, DuetSrc::Backing, DuetSrc::Mix, DuetSrc::File] {
                            let ok = self.duet_src_available(s);
                            ui.add_enabled_ui(ok, |ui| {
                                ui.selectable_value(&mut self.duet.src[k], s, Self::duet_src_label(s));
                            });
                        }
                    });
                });
                if self.duet.src[k] == DuetSrc::File {
                    ui.horizontal(|ui| {
                        if ui.button(t("Elegir archivo…")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Audio", &["wav", "mp3", "ogg", "flac", "m4a", "opus", "aac", "webm", "mkv", "mp4"]).pick_file() {
                                self.duet.file[k] = Some(p);
                            }
                        }
                        let f = self.duet.file[k].as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| t("sin elegir").to_string());
                        ui.label(RichText::new(f).color(self.th.dim));
                    });
                } else if !self.duet_src_available(self.duet.src[k]) {
                    ui.colored_label(crate::theme::warn(), t("Esta pista todavía no existe: sepárala en el paso 1 o elige un archivo."));
                }
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                ui.label(t("Nombres"));
                ui.add(egui::TextEdit::singleline(&mut self.song.p1_name).desired_width(120.0));
                ui.add(egui::TextEdit::singleline(&mut self.song.p2_name).desired_width(120.0));
            });
            ui.label(RichText::new(tf("Se usarán #BPM {} y GAP {} ms. Las notas actuales se reemplazan (puedes deshacerlo).", &[format!("{:.2}", self.song.bpm), format!("{:.0}", self.song.gap)])).small().color(self.th.dim));
            let ready = (0..2).all(|k| if self.duet.src[k] == DuetSrc::File { self.duet.file[k].is_some() } else { self.duet_src_available(self.duet.src[k]) });
            if ui.add_enabled(ready && !self.busy(), egui::Button::new(RichText::new(t("👥 Crear el dueto")).strong())).clicked() {
                start = true;
            }
        });
        self.duet.show = open;
        if start {
            self.start_duet();
        }
    }

    fn start_duet(&mut self) {
        let pick = |s: DuetSrc, f: &Option<PathBuf>, app: &App| -> Result<Option<Arc<AudioData>>, PathBuf> {
            match s {
                DuetSrc::Voice => Ok(app.vocal.clone()),
                DuetSrc::FullVoice => Ok(app.voice_full.clone()),
                DuetSrc::Backing => Ok(app.backing.clone()),
                DuetSrc::Mix => Ok(app.audio.clone()),
                DuetSrc::File => Err(f.clone().unwrap_or_default()),
            }
        };
        let a = pick(self.duet.src[0], &self.duet.file[0], self);
        let b = pick(self.duet.src[1], &self.duet.file[1], self);
        let settings = self.settings.clone();
        let (bpm, gap) = (self.song.bpm, self.song.gap);
        let mix_focus = [self.duet.src[0] == DuetSrc::Mix, self.duet.src[1] == DuetSrc::Mix];
        self.spawn_job(t("Creando el dueto"), move |p| {
            let mut out = vec![];
            for (k, src) in [a, b].into_iter().enumerate() {
                let data: Arc<AudioData> = match src {
                    Ok(Some(d)) => d,
                    Ok(None) => return JobMsg::Duet(Err(t("Falta una de las pistas").into())),
                    Err(path) => match crate::audio::load_audio(&path) {
                        Ok(d) => Arc::new(d),
                        Err(e) => return JobMsg::Duet(Err(e)),
                    },
                };
                let sub = Progress::new();
                let mut s = settings.clone();
                s.vocal_focus = mix_focus[k];
                let (_, notes) = analysis::notes_on_grid(&data.channels, data.sr, bpm, gap, &s, &sub);
                p.set(0.5 * (k + 1) as f32);
                out.push(notes);
            }
            let b = out.pop().unwrap_or_default();
            let a = out.pop().unwrap_or_default();
            JobMsg::Duet(Ok((a, b)))
        });
    }

    pub(super) fn duet_done(&mut self, r: Result<(Vec<song::Note>, Vec<song::Note>), String>) {
        match r {
            Ok((a, b)) => {
                self.history_commit();
                self.song.notes.clear();
                for (p, list) in [(0u8, a), (1u8, b)] {
                    for mut n in list {
                        n.player = p;
                        self.song.notes.push(n);
                    }
                }
                self.song.duet = true;
                self.song.sort_notes();
                self.selected.clear();
                self.active_player = 0;
                let c1 = self.song.notes.iter().filter(|n| n.player == 0).count();
                let c2 = self.song.notes.len() - c1;
                self.status = tf("Dueto creado: {} notas para {} y {} para {}.", &[c1.to_string(), self.song.p1_name.clone(), c2.to_string(), self.song.p2_name.clone()]);
                self.duet.show = false;
                self.fit_pending = true;
            }
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
            }
        }
    }

    // ------------------------------------------------------------------ library

    /// The folder that is checked: the one chosen here or, if none was, the same one the game
    /// and the song manager use.
    pub(super) fn libcheck_root(&self) -> PathBuf {
        let lc = &self.libcheck;
        if lc.scanning || !lc.rows.is_empty() {
            return lc.rows_of.clone();
        }
        lc.root.clone().unwrap_or_else(|| self.songs_root())
    }

    fn libcheck_folder_ui(&mut self, ui: &mut egui::Ui) {
        let cur = self.libcheck_root();
        let shown = cur.display().to_string();
        let mut chosen = None;
        ui.add_enabled_ui(!self.libcheck.scanning, |ui| {
            kit::row(ui, |ui| {
                ui.label(t("Canciones de:"));
                let w = (ui.available_width() - 170.0).clamp(180.0, 460.0);
                kit::combo(ui, "libcheck_root", w, shown.as_str(), |ui| {
                    for d in self.game_sources() {
                        if ui.selectable_label(d == cur, d.display().to_string()).clicked() {
                            chosen = Some(d);
                        }
                    }
                })
                .on_hover_text(&shown);
                if ui.button(t("📁 Otra carpeta…")).clicked() {
                    chosen = rfd::FileDialog::new().set_title(t("Carpeta de canciones")).set_directory(&cur).pick_folder();
                }
            });
        });
        if let Some(d) = chosen.filter(|d| *d != cur) {
            self.libcheck.root = Some(d);
            self.libcheck.rows.clear();
            self.libcheck.report.clear();
        }
        ui.add_space(6.0);
    }

    pub(super) fn start_library_scan(&mut self) {
        let root = self.libcheck_root();
        self.libcheck.rows_of = root.clone();
        self.libcheck.scanning = true;
        self.libcheck.report.clear();
        self.spawn_free_job(t("Revisando la biblioteca"), move |p| JobMsg::LibScan(scan_library_issues(&root, p)));
    }

    pub(super) fn lib_scan_done(&mut self, rows: Vec<LibRow>) {
        self.libcheck.scanning = false;
        let bad = rows.iter().filter(|r| !r.issues.is_empty() || r.error.is_some()).count();
        self.status = tf("Biblioteca revisada: {} canciones, {} con algo que revisar", &[rows.len().to_string(), bad.to_string()]);
        self.libcheck.rows = rows;
        self.libcheck.tab = LibTab::Problems;
    }

    pub(super) fn library_window(&mut self, ctx: &egui::Context) {
        let mut open = self.libcheck.show;
        Win::new(t("🔧 Revisar la biblioteca")).open(&mut open).default_size([940.0, 620.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            let tab = self.libcheck.tab as u8;
            self.in_two_columns(ui, ("libcheck_page", tab), Self::library_sections, Self::library_page);
        });
        self.libcheck.show = open;
    }

    /// Which songs to see, and under them what can be done.
    fn library_sections(&mut self, ui: &mut egui::Ui) {
        let (th, busy) = (self.th, self.busy());
        for s in LibTab::ALL {
            let n = self.libcheck.rows.iter().filter(|r| s.shows(r)).count();
            let title = if self.libcheck.rows.is_empty() || s == LibTab::Fixes { s.title().to_string() } else { format!("{} ({n})", s.title()) };
            kit::tab(ui, &mut self.libcheck.tab, s, &title);
        }
        kit::tabs_end(ui);
        let sel = self.libcheck.rows.iter().filter(|r| r.selected).count();
        let fixed = self.libcheck.rows.iter().filter(|r| r.fixed).count();
        if self.libcheck.rows.is_empty() {
            if kit::go(ui, &th, !busy, t("🔎 Revisar todas")) {
                self.start_library_scan();
            }
        } else {
            if kit::go(ui, &th, sel > 0, &tf("🔧 Arreglar las {} marcadas", &[sel.to_string()])) {
                self.fix_library_selected();
            }
            if fixed > 0 && ui.button(tf("Restaurar los originales ({})", &[fixed.to_string()])).clicked() {
                self.restore_library_backups();
            }
            if ui.add_enabled(!busy, egui::Button::new(t("🔎 Revisar todas"))).clicked() {
                self.start_library_scan();
            }
        }
        if !self.libcheck.report.is_empty() {
            ui.add_space(4.0);
            kit::note(ui, &self.libcheck.report, th.dim);
        }
        self.job_ui(ui);
    }

    fn library_page(&mut self, ui: &mut egui::Ui) {
        let (th, tab) = (self.th, self.libcheck.tab);
        kit::head(ui, &th, tab.title(), "");
        self.libcheck_folder_ui(ui);
        if tab == LibTab::Fixes {
            let lc = &mut self.libcheck;
            kit::block(ui, &th, t("Arreglar:"), t("Antes de cambiar un archivo se guarda una copia del original al lado (.txt.bak), y puedes restaurarla."), |ui| {
                ui.checkbox(&mut lc.fix_overlap, Kind::Overlap.label());
                ui.checkbox(&mut lc.fix_empty, Kind::Empty.label());
                ui.checkbox(&mut lc.fix_long, Kind::LongPhrase.label());
            });
            return;
        }
        if self.libcheck.rows.is_empty() {
            let text = if self.libcheck.scanning { t("Revisando…") } else { t("Pulsa «Revisar todas» para buscar problemas en todas las canciones de la carpeta.") };
            kit::block(ui, &th, "", "", |ui| ui.label(RichText::new(text).color(th.dim)));
            return;
        }
        let mut open_song: Option<PathBuf> = None;
        let lc = &mut self.libcheck;
        if tab != LibTab::Fine {
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Marcar las que se pueden arreglar")).clicked() {
                    for r in lc.rows.iter_mut() {
                        r.selected = r.issues.iter().any(|i| i.kind.fixable());
                    }
                }
                if ui.button(t("Desmarcar todas")).clicked() {
                    for r in lc.rows.iter_mut() {
                        r.selected = false;
                    }
                }
            });
        }
        let shown: Vec<usize> = (0..lc.rows.len()).filter(|i| tab.shows(&lc.rows[*i])).collect();
        kit::frame(&th).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if shown.is_empty() {
                ui.label(RichText::new(t("No hay ninguna.")).color(th.dim));
            }
            ui.spacing_mut().item_spacing.y = 6.0;
            let h = (ui.available_height() - 24.0).max(140.0);
            // however many songs there are, only the rows on screen are drawn
            egui::ScrollArea::vertical().id_salt(("libcheck", tab as u8)).max_height(h).auto_shrink([false, true]).show_rows(ui, 42.0, shown.len(), |ui, range| {
                for i in &shown[range] {
                    let r = &mut lc.rows[*i];
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), egui::Sense::hover());
                    ui.painter().hline(rect.x_range(), rect.max.y + 3.0, egui::Stroke::new(1.0_f32, th.dim.gamma_multiply(0.18)));
                    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(*i).max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
                    ui.add_space(8.0);
                    if ui.button(t("Abrir")).clicked() {
                        open_song = Some(r.txt.clone());
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let can_fix = r.issues.iter().any(|i| i.kind.fixable());
                        ui.add_enabled(can_fix, egui::Checkbox::without_text(&mut r.selected)).on_disabled_hover_text(t("Esto hay que arreglarlo a mano: pulsa «Abrir»"));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = if r.fixed { format!("✔ {}", r.name) } else { r.name.clone() };
                            ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
                            let (text, col) = match &r.error {
                                Some(e) => (e.clone(), Color32::from_rgb(255, 110, 90)),
                                None if r.issues.is_empty() => (t("✔ Sin problemas").to_string(), crate::theme::good()),
                                None => (check::summary(&r.issues), crate::theme::warn()),
                            };
                            ui.add(egui::Label::new(RichText::new(&text).size(12.0).color(col)).truncate()).on_hover_text(&text);
                        });
                    });
                }
            });
        });
        if let Some(p) = open_song {
            self.leave_song(safety::Leave::Open(p));
        }
    }

    fn fix_library_selected(&mut self) {
        let mut kinds = vec![];
        if self.libcheck.fix_overlap {
            kinds.push(Kind::Overlap);
        }
        if self.libcheck.fix_empty {
            kinds.push(Kind::Empty);
        }
        if self.libcheck.fix_long {
            kinds.push(Kind::LongPhrase);
        }
        let (mut ok, mut changes, mut errors) = (0, 0, 0);
        for r in self.libcheck.rows.iter_mut().filter(|r| r.selected) {
            match fix_file(&r.txt, &kinds) {
                Ok((n, left)) => {
                    if n > 0 {
                        ok += 1;
                        changes += n;
                        r.fixed = true;
                    }
                    r.issues = left;
                    r.selected = false;
                }
                Err(e) => {
                    errors += 1;
                    r.error = Some(e);
                }
            }
        }
        self.libcheck.report = tf("Arregladas {} canciones ({} cambios). Errores: {}.", &[ok.to_string(), changes.to_string(), errors.to_string()]);
        self.status = self.libcheck.report.clone();
        self.library_list = None;
    }

    fn restore_library_backups(&mut self) {
        let mut n = 0;
        for r in self.libcheck.rows.iter_mut().filter(|r| r.fixed) {
            let bak = r.txt.with_extension("txt.bak");
            if bak.exists() && std::fs::copy(&bak, &r.txt).is_ok() {
                n += 1;
                r.fixed = false;
                if let Ok((s, _)) = read_song(&r.txt) {
                    r.issues = check::check(&s);
                    if let Some(dir) = r.txt.parent() {
                        r.issues.extend(check::check_files(&s, dir));
                    }
                }
            }
        }
        self.libcheck.report = tf("Restaurados {} archivos originales.", &[n.to_string()]);
        self.library_list = None;
    }
}

fn kind_help(k: Kind) -> &'static str {
    match k {
        Kind::Overlap => t("Dos notas del mismo cantante suenan a la vez; UltraStar puede mostrarlas mal. Se acorta la primera."),
        Kind::Empty => t("Notas sin texto: se les pone «~» (continúa la sílaba anterior)."),
        Kind::LongPhrase => t("No caben en una línea de la pantalla. Se cortan en la pausa más natural."),
        Kind::BeforeStart => t("Quedan antes del inicio (#START) y no se cantarán."),
        Kind::AfterEnd => t("Quedan después del fin (#END) y no se cantarán."),
        Kind::BeforeAudio => t("Empiezan antes que el audio: sube el GAP."),
        Kind::NoTitle | Kind::NoArtist => t("UltraStar lo necesita para mostrar la canción en la lista (paso 4)."),
        Kind::NoAudio => t("Sin #MP3 la canción no suena (paso 4)."),
        Kind::MissingFile => t("El .txt nombra un archivo que no está en la carpeta."),
        Kind::BadBpm => t("Un BPM tan raro suele ser un error: revisa el paso 2."),
        Kind::NoNotes => t("Analiza el audio o añade notas en el editor."),
        Kind::FastPhrase => t("Más de 8 sílabas por segundo: casi nadie puede cantarlo. Revisa si sobran notas o si el BPM está bien."),
        Kind::Spacing => t("Espacios dobles, al principio de una frase o junto a «~». Se deja un solo espacio al final de cada palabra."),
        Kind::PauseInPhrase => t("La voz calla mucho rato dentro de una frase. Se pone el salto de frase en ese silencio."),
        Kind::TooMuchGolden => t("Con tantas notas doradas dejan de ser especiales. Se quitan las más cortas."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_fix_keeps_a_backup_and_can_be_restored() {
        let dir = std::env::temp_dir().join(format!("ust-libfix-{}", std::process::id()));
        let song_dir = dir.join("Ana - Prueba");
        std::fs::create_dir_all(&song_dir).unwrap();
        std::fs::write(song_dir.join("a.mp3"), b"x").unwrap();
        let txt = song_dir.join("Ana - Prueba.txt");
        let original = "#TITLE:Prueba\n#ARTIST:Ana\n#MP3:a.mp3\n#BPM:300\n#GAP:1000\n: 0 6 0 Ho\n: 4 4 2 \n: 8 2 4 la\nE\n";
        std::fs::write(&txt, original).unwrap();
        let rows = scan_library_issues(&dir, &Progress::new());
        assert_eq!(rows.len(), 1);
        assert!(rows[0].issues.iter().any(|i| i.kind == Kind::Overlap));
        let (n, left) = fix_file(&txt, &[Kind::Overlap, Kind::Empty, Kind::LongPhrase]).unwrap();
        assert!(n >= 2, "{n}");
        assert!(left.is_empty(), "{left:?}");
        let bak = txt.with_extension("txt.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), original);
        let fixed = std::fs::read_to_string(&txt).unwrap();
        assert!(fixed.contains(": 0 4 0 Ho") && fixed.contains(": 4 4 2 ~"), "{fixed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
