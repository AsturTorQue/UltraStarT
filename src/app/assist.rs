//! Helpers for people who have never made a karaoke song:
//! lead voice vs. backing vocals, the one-click automatic mode, the list of notes
//! worth checking, and the user manual.

use super::*;
use egui::RichText;

/// Steps of the automatic mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AutoStage {
    Isolate,
    Lead,
    Analyze,
    Transcribe,
    Place,
}

#[derive(Clone, Debug)]
pub(crate) struct AutoRun {
    pub stage: AutoStage,
    pub remove_choirs: bool,
    pub transcribe: bool,
}

/// Why a note may need a look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Doubt {
    Pitch(i32),
    NoVoice,
    NoLyric,
    Overlap,
    Long,
}

impl Doubt {
    pub fn text(self) -> String {
        match self {
            Doubt::Pitch(d) => tf("el audio suena {} semitonos distinto", &[format!("{d:+}")]),
            Doubt::NoVoice => t("no se oye voz en ese momento").to_string(),
            Doubt::NoLyric => t("no tiene sílaba").to_string(),
            Doubt::Overlap => t("se solapa con la siguiente").to_string(),
            Doubt::Long => t("es muy larga (¿son varias notas?)").to_string(),
        }
    }
}

impl App {
    // ------------------------------------------------------------ lead voice / backing vocals

    pub(super) fn start_lead_split(&mut self) {
        let Some(mix) = self.audio.clone() else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        // work from the full voice even if the choirs were already split once
        let voice = self.voice_full.clone().or_else(|| self.vocal.clone());
        if self.lead_ai {
            let src = voice.clone().unwrap_or(mix);
            let had_voice = voice.is_some();
            let path = {
                let p = std::env::temp_dir().join(format!("ultrastar_creador_voz_completa_{}.wav", std::process::id()));
                // the model works best at 44.1 kHz stereo; our tracks are written as they are
                match audio::write_wav(&p, &src.mono, src.sr) {
                    Ok(()) => p,
                    Err(e) => {
                        self.status = tf("Error: {}", &[e.to_string()]);
                        return;
                    }
                }
            };
            let model = self.karaoke_model.clone();
            let log = self.tool_log.clone();
            self.spawn_job(t("Separando voz principal y coros (IA)"), move |p| {
                let r = tools::karaoke(&path, &model, &log, p).and_then(|(lead, rest)| {
                    let l = audio::load_audio(&lead)?;
                    // from an isolated voice the "rest" is the choir; from the full mix it's music + choir
                    let b = if had_voice { rest.and_then(|r| audio::load_audio(&r).ok()) } else { None };
                    Ok((l, b))
                });
                JobMsg::Lead(r)
            });
        } else {
            let Some(v) = voice else {
                self.status = t("Primero aísla la voz (paso de arriba)").into();
                return;
            };
            let strength = self.lead_strength;
            self.spawn_job(t("Separando voz principal y coros"), move |p| {
                let (lead, back) = crate::separate::split_lead(&v.channels, v.sr, strength, p);
                let sr = crate::separate::SEP_SR;
                JobMsg::Lead(Ok((AudioData::from_channels(sr, vec![lead], None), Some(AudioData::from_channels(sr, vec![back], None)))))
            });
        }
    }

    pub(super) fn lead_done(&mut self, lead: AudioData, backing: Option<AudioData>) {
        if self.voice_full.is_none() {
            self.voice_full = self.vocal.clone();
        }
        self.vocal = Some(Arc::new(lead));
        self.backing = backing.map(Arc::new);
        self.use_vocal = true;
        self.status = t("Coros separados: se usará solo la voz principal para las notas y la letra").into();
    }

    /// Put back the full voice (lead + choirs).
    pub(super) fn restore_full_voice(&mut self) {
        if let Some(v) = self.voice_full.take() {
            self.vocal = Some(v);
        }
        self.backing = None;
        self.status = t("Se usa de nuevo la voz completa (con coros)").into();
    }

    pub(super) fn section_choirs(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        super::ui::card(
            ui,
            t("👥 Coros y voces de fondo"),
            Some(t("Si hay coros, armonías o una segunda voz, sepáralos: las notas y la letra saldrán solo de la voz principal.")),
            dim,
            |ui| {
                egui::Grid::new("choir_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Método"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.lead_ai, false, t("Rápido (integrado)"));
                        ui.selectable_value(&mut self.lead_ai, true, t("IA (modelo karaoke)"));
                    });
                    ui.end_row();
                    if self.lead_ai && self.has_karaoke {
                        ui.label(t("Modelo"));
                        let cur = tools::KARAOKE_MODELS.iter().find(|m| m.0 == self.karaoke_model).map(|m| t(m.1)).unwrap_or(t("Rápido"));
                        egui::ComboBox::from_id_salt("kara").selected_text(cur).show_ui(ui, |ui| {
                            for (m, d) in tools::KARAOKE_MODELS {
                                ui.selectable_value(&mut self.karaoke_model, m.to_string(), t(d)).on_hover_text(m);
                            }
                        });
                        ui.end_row();
                    } else if !self.lead_ai {
                        ui.label(t("Intensidad"));
                        ui.add(egui::Slider::new(&mut self.lead_strength, 0.0..=1.0))
                            .on_hover_text(t("Más intensidad quita más coros, pero la voz principal puede sonar más metálica"));
                        ui.end_row();
                    }
                });
                if self.lead_ai && !self.has_karaoke {
                    ui.label(RichText::new(t("El separador de coros con IA no está instalado (unos 300 MB si ya tienes Demucs).")).color(crate::theme::warn()));
                    if ui.add_enabled(!self.installing("karaoke"), egui::Button::new(t("Instalar separador de coros"))).clicked() {
                        self.start_install_extra("karaoke");
                    }
                }
                let have_voice = self.vocal.is_some() || self.voice_full.is_some();
                let can = !self.busy() && self.audio.is_some() && (if self.lead_ai { self.has_karaoke } else { have_voice });
                let r = ui.add_enabled(can, egui::Button::new(RichText::new(t("👥 Separar voz principal y coros")).strong()).fill(self.th.accent.linear_multiply(0.45)));
                let r = if !self.lead_ai && !have_voice { r.on_disabled_hover_text(t("Primero aísla la voz (paso de arriba)")) } else { r };
                if r.clicked() {
                    self.save_config();
                    self.start_lead_split();
                }
                if self.voice_full.is_some() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(RAP, t("✔ Usando solo la voz principal"));
                        if ui.small_button(t("Volver a la voz completa")).clicked() {
                            self.restore_full_voice();
                        }
                    });
                    if self.backing.is_some() {
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button(t("▶ Escuchar los coros")).clicked() {
                                self.listen_backing();
                            }
                            if ui.small_button(t("Guardar coros…")).clicked() {
                                self.save_backing();
                            }
                        });
                    }
                }
            },
        );
    }

    fn listen_backing(&mut self) {
        let Some(b) = self.backing.clone() else { return };
        let pos = self.player.position();
        let from = pos.min(b.duration());
        self.audition = Some(Audition { notes: vec![], mode: Listen::AudioOnly, return_to: pos, span: None });
        self.player.play_buf(b.mono.clone(), b.sr, 1, from, 0.0);
    }

    fn save_backing(&mut self) {
        let Some(b) = self.backing.clone() else { return };
        let name = format!("{} [BV].wav", self.default_name());
        let dialog = rfd::FileDialog::new().set_file_name(name).add_filter("WAV", &["wav"]);
        let dialog = match &self.project_dir {
            Some(d) => dialog.set_directory(d),
            None => dialog,
        };
        if let Some(p) = dialog.save_file() {
            match audio::write_wav(&p, &b.mono, b.sr) {
                Ok(_) => self.status = tf("Guardado: {}", &[p.display().to_string()]),
                Err(e) => self.status = tf("Error: {}", &[e.to_string()]),
            }
        }
    }

    // ------------------------------------------------------------ automatic mode

    pub(super) fn start_auto(&mut self) {
        if self.audio.is_none() {
            self.status = t("Primero abre un audio").into();
            return;
        }
        self.auto = Some(AutoRun { stage: AutoStage::Isolate, remove_choirs: self.auto_choirs, transcribe: self.auto_lyrics });
        self.save_config();
        self.auto_next();
    }

    /// Run the next step of the automatic mode (called when a step finishes).
    pub(super) fn auto_next(&mut self) {
        loop {
            let Some(run) = self.auto.clone() else { return };
            match run.stage {
                AutoStage::Isolate => {
                    self.set_auto_stage(AutoStage::Lead);
                    if self.vocal.is_none() && self.voice_full.is_none() {
                        self.sep_ai = self.ai_isolation_ready();
                        self.start_isolation();
                        return;
                    }
                }
                AutoStage::Lead => {
                    self.set_auto_stage(AutoStage::Analyze);
                    if run.remove_choirs && self.voice_full.is_none() {
                        self.lead_ai = self.has_karaoke;
                        self.start_lead_split();
                        return;
                    }
                }
                AutoStage::Analyze => {
                    self.set_auto_stage(AutoStage::Transcribe);
                    self.use_vocal = self.vocal.is_some();
                    self.start_analysis();
                    return;
                }
                AutoStage::Transcribe => {
                    self.set_auto_stage(AutoStage::Place);
                    if run.transcribe && self.can_transcribe() && self.lyrics.trim().is_empty() {
                        self.start_whisper();
                        return;
                    }
                }
                AutoStage::Place => {
                    self.auto = None;
                    let mut msg = String::new();
                    if !self.whisper_words.is_empty() {
                        self.assign_by_time();
                        msg = self.status.clone();
                    } else if !self.lyrics.trim().is_empty() {
                        self.assign_lyrics(true);
                        msg = self.status.clone();
                    }
                    if self.project_dir.is_some() {
                        self.save_txt(false);
                    }
                    let doubts = self.doubtful_notes().len();
                    self.step = if self.lyrics.trim().is_empty() { 2 } else { 1 };
                    self.status = tf("✨ Listo. {} notas para revisar. {}", &[doubts.to_string(), msg]);
                    return;
                }
            }
        }
    }

    fn set_auto_stage(&mut self, s: AutoStage) {
        if let Some(r) = &mut self.auto {
            r.stage = s;
        }
    }

    /// A step of the automatic mode failed: stop it.
    pub(super) fn auto_failed(&mut self) {
        if self.auto.take().is_some() {
            self.show_log = true;
        }
    }

    pub(super) fn auto_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new().fill(self.th.accent.linear_multiply(0.12)).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
            ui.label(RichText::new(t("✨ Hacerlo todo automáticamente")).strong().size(16.0));
            ui.label(
                RichText::new(t("Aísla la voz, quita los coros, saca las notas y el ritmo, reconoce la letra y la coloca. Después solo revisas lo marcado."))
                    .color(self.th.dim),
            );
            ui.checkbox(&mut self.auto_choirs, t("Quitar coros y voces de fondo"));
            let whisper_tip = if self.can_transcribe() { t("Usa Whisper si no has escrito la letra") } else { t("Necesita Whisper (Herramientas → Instalar IA); si no, pega tú la letra") };
            ui.add_enabled(self.can_transcribe(), egui::Checkbox::new(&mut self.auto_lyrics, t("Reconocer la letra"))).on_hover_text(whisper_tip).on_disabled_hover_text(whisper_tip);
            self.auto_summary(ui);
            let label = match self.auto.as_ref().map(|a| a.stage) {
                Some(_) => t("Trabajando…"),
                None => t("✨ Empezar"),
            };
            if ui
                .add_enabled(!self.busy() && self.audio.is_some(), egui::Button::new(RichText::new(label).strong()).fill(self.th.accent.linear_multiply(0.6)))
                .clicked()
            {
                self.start_auto();
            }
            if !self.has_demucs || !self.has_whisper {
                ui.label(RichText::new(t("Consejo: instala las herramientas de IA (menú Herramientas) para obtener mejores resultados.")).small().color(self.th.dim));
            }
        });
        ui.add_space(6.0);
    }

    /// Whether the chosen AI model to isolate the voice can run (Demucs, or audio-separator for RoFormer).
    pub(super) fn ai_isolation_ready(&self) -> bool {
        if tools::is_roformer(&self.demucs_model) {
            self.has_karaoke
        } else {
            self.has_demucs
        }
    }

    /// «Qué va a usar»: the settings the automatic mode takes from each step, with a way to change them.
    fn auto_summary(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        egui::CollapsingHeader::new(RichText::new(t("Qué va a usar")).small()).id_salt("auto_summary").default_open(true).show(ui, |ui| {
            let mut go = None;
            {
                // one row per setting: name on the left, value wrapping in the middle, «cambiar» at the right
                let mut row = |ui: &mut egui::Ui, what: &str, value: String, step: Option<usize>| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let name_w = (ui.available_width() * 0.36).clamp(80.0, 150.0);
                        ui.allocate_ui_with_layout(Vec2::new(name_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_min_width(name_w);
                            ui.add(egui::Label::new(RichText::new(what).small().color(dim)).wrap());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            match step {
                                Some(s) => {
                                    if ui.add(egui::Button::new(RichText::new(t("cambiar")).small()).small()).clicked() {
                                        go = Some(s);
                                    }
                                }
                                None => {
                                    ui.label(RichText::new("⏷").small().color(dim)).on_hover_text(t("Se cambia aquí abajo, en este mismo paso"));
                                }
                            }
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.add(egui::Label::new(RichText::new(value).small()).wrap());
                            });
                        });
                    });
                };
                let isolate = if self.ai_isolation_ready() { tools::vocal_model_name(&self.demucs_model).to_string() } else { t("Integrado (rápido); con Demucs saldría mejor").to_string() };
                row(ui, t("Aislar la voz"), isolate, None);
                if self.auto_choirs {
                    let choirs = if self.has_karaoke {
                        let m = tools::KARAOKE_MODELS.iter().find(|m| m.0 == self.karaoke_model).map(|m| t(m.1)).unwrap_or(t("Rápido"));
                        tf("IA (modelo karaoke): {}", &[m.to_string()])
                    } else {
                        t("Integrado (rápido)").to_string()
                    };
                    row(ui, t("Quitar coros"), choirs, None);
                }
                let engine = match self.pitch_engine.as_str() {
                    "tiny" if self.has_crepe => t("IA rápida (CREPE tiny)"),
                    "full" if self.has_crepe => t("IA precisa (CREPE full)"),
                    "rmvpe" if self.has_rmvpe => t("IA para canto (RMVPE)"),
                    _ => t("Integrada (rápida)"),
                };
                let res = super::ui::resolution_label(self.settings.bpm_multiplier);
                let v = self.settings.strictness;
                let filter = if v <= 0.01 { t("Apagado") } else if v < 0.3 { t("Suave") } else if v < 0.65 { t("Normal") } else { t("Estricto") };
                row(ui, t("Detección de tono"), engine.to_string(), Some(1));
                row(ui, t("Resolución"), res.to_string(), Some(1));
                row(ui, t("Filtro de notas falsas"), filter.to_string(), Some(1));
                if self.auto_lyrics && self.can_transcribe() {
                    let x = self.has_whisperx && (self.use_whisperx || !self.has_whisper);
                    let lang = if self.song.language.trim().is_empty() { t("detectar solo").to_string() } else { self.song.language.clone() };
                    let what = tf("{}, modelo {}, idioma: {}", &[if x { "WhisperX".to_string() } else { "Whisper".to_string() }, self.whisper_model.clone(), lang]);
                    row(ui, t("Reconocer la letra"), what, Some(2));
                }
            }
            if let Some(s) = go {
                self.step = s;
            }
        });
    }

    // ------------------------------------------------------------ notes worth checking

    pub(super) fn doubtful_notes(&self) -> Vec<(usize, Doubt)> {
        let mut out = vec![];
        let idx = self.player_note_indices();
        let trusted = self.pitch_track().map(|tr| pitchcheck::trusted_runs(&self.song, tr, &idx)).unwrap_or_default();
        for (k, &i) in idx.iter().enumerate() {
            let n = &self.song.notes[i];
            if self.reviewed.contains(&fixes::review_key(n)) {
                continue;
            }
            let t0 = self.song.beat_to_sec(n.start as f64);
            let t1 = self.song.beat_to_sec(n.end() as f64);
            if n.kind != NoteKind::Freestyle && !matches!(n.kind, NoteKind::Rap | NoteKind::RapGolden) && !trusted.contains(&i) {
                if let Some(tr) = self.pitch_track() {
                    let (voiced, agree) = pitchcheck::note_agreement(&self.song, tr, n);
                    if voiced < 0.1 {
                        // short syllables with consonants often have almost no clear voice: only long ones count
                        if t1 - t0 > 0.3 {
                            out.push((i, Doubt::NoVoice));
                            continue;
                        }
                    } else if agree < 0.35 {
                        if let Some(m) = pitchcheck::note_voice(&self.song, tr, n) {
                            let d = pitchcheck::fold_near(m, (n.pitch + 60) as f32).round() as i32 - 60 - n.pitch;
                            if d.abs() >= 2 {
                                out.push((i, Doubt::Pitch(d)));
                                continue;
                            }
                        }
                    }
                }
            }
            if n.text.trim().is_empty() {
                out.push((i, Doubt::NoLyric));
                continue;
            }
            if let Some(&j) = idx.get(k + 1) {
                if self.song.notes[j].start < n.end() {
                    out.push((i, Doubt::Overlap));
                    continue;
                }
            }
            if t1 - t0 > 6.0 {
                out.push((i, Doubt::Long));
            }
        }
        out
    }

    /// Select the next note worth checking after the current selection, and listen to it.
    pub(super) fn next_doubt(&mut self, list: &[(usize, Doubt)]) {
        if list.is_empty() {
            return;
        }
        let cur = self.sel_vec().first().map(|&i| self.song.notes[i].start).unwrap_or(i32::MIN);
        let pick = list.iter().find(|(i, _)| self.song.notes[*i].start > cur).or(list.first()).cloned();
        if let Some((i, why)) = pick {
            self.selected = [i].into_iter().collect();
            let n = &self.song.notes[i];
            let b = n.start as f64;
            if b < self.view.scroll_beat + 4.0 || b > self.view.scroll_beat + 60.0 {
                self.view.scroll_beat = b - 12.0;
            }
            self.view.pitch_top = n.pitch as f32 + 60.0 + 8.0;
            self.status = tf("Nota «{}»: {}", &[n.text.trim().to_string(), why.text()]);
            if self.audition_on_change {
                self.audition_selected(Listen::Both);
            }
        }
    }

    pub(super) fn review_panel(&mut self, ui: &mut egui::Ui) {
        if self.song.notes.is_empty() {
            return;
        }
        let list = self.doubtful_notes();
        ui.add_space(6.0);
        ui.separator();
        ui.heading(t("Revisión"));
        if list.is_empty() {
            ui.colored_label(RAP, t("✔ No hay notas sospechosas"));
            self.reviewed_reset_button(ui);
            return;
        }
        ui.horizontal(|ui| {
            ui.colored_label(crate::theme::warn(), tf("⚠ {} notas para revisar", &[list.len().to_string()]));
            if ui.button(t("Siguiente »")).on_hover_text(t("Salta a la siguiente nota marcada y la reproduce")).clicked() {
                self.next_doubt(&list);
            }
        });
        ui.label(RichText::new(t("Marcadas en naranja en el editor. Son avisos, no errores seguros: escúchala con «A/B» y, si está bien, pulsa «✔ Está bien así».")).small().color(self.th.dim));
        // the selected note is one of them: why, and a way to say it's fine
        let sel = self.sel_vec();
        if sel.len() == 1 {
            if let Some((i, why)) = list.iter().find(|x| x.0 == sel[0]).cloned() {
                ui.label(RichText::new(tf("Esta nota: {}", &[why.text()])).color(crate::theme::warn()));
                if ui.button(t("✔ Está bien así")).on_hover_text(t("Quita la marca naranja de esta nota (se guarda con la canción)")).clicked() {
                    self.reviewed.insert(fixes::review_key(&self.song.notes[i]));
                    self.dirty = true;
                }
            }
        }
        self.reviewed_reset_button(ui);
    }

    fn reviewed_reset_button(&mut self, ui: &mut egui::Ui) {
        if !self.reviewed.is_empty() && ui.small_button(tf("Volver a marcar las {} revisadas", &[self.reviewed.len().to_string()])).clicked() {
            self.reviewed.clear();
            self.dirty = true;
        }
    }

    // ------------------------------------------------------------ manual

    pub(super) fn manual_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_manual;
        let chapters = manual_chapters(crate::manual::text(crate::i18n::lang()));
        if chapters.is_empty() {
            return;
        }
        self.manual_chapter = self.manual_chapter.min(chapters.len() - 1);
        let query: Vec<char> = self.manual_query.trim().chars().map(fold).collect();
        let searching = query.len() >= 2;
        let hits: Vec<usize> = chapters.iter().map(|c| if searching { c.lines.iter().filter(|l| !find_all(&strip_marks(l).chars().map(fold).collect::<Vec<_>>(), &query).is_empty()).count() } else { 0 }).collect();
        let total: usize = hits.iter().sum();
        let colors = ManualColors { text: self.th.text, dim: self.th.dim, accent: self.th.accent };
        Win::new(t("📖 Manual de uso"))
            .open(&mut open)
            .default_size([900.0, 660.0])
            .resizable(true)
            .show(ctx, |ui| {
                // panels share out the window exactly (search on top, ◀ ▶ at the bottom, chapters
                // on the left): measuring by hand made the window grow a little on every click
                let k = self.manual_chapter;
                let mut go_to: Option<usize> = None;
                // the search, over every chapter
                egui::TopBottomPanel::top("manual_search").frame(egui::Frame::default()).show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.manual_query).hint_text(t("🔍 Buscar en el manual (por ejemplo: GAP, dúo, micrófono)")).desired_width(380.0));
                    if r.changed() {
                        ui.ctx().request_repaint();
                    }
                    if !self.manual_query.is_empty() && ui.small_button("✖").on_hover_text(t("Borrar la búsqueda")).clicked() {
                        self.manual_query.clear();
                    }
                    if searching {
                        let found = if total == 0 { t("Nada encontrado").to_string() } else { tf("{} resultados", &[total.to_string()]) };
                        ui.label(RichText::new(found).color(if total == 0 { crate::theme::warn() } else { colors.dim }));
                    }
                });
                ui.add_space(4.0);
                });
                if !searching {
                    egui::TopBottomPanel::bottom("manual_nav").frame(egui::Frame::default()).show_inside(ui, |ui| {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if k > 0 && ui.button(format!("◀ {}", chapters[k - 1].title)).clicked() {
                                go_to = Some(k - 1);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if k + 1 < chapters.len() && ui.button(format!("{} ▶", chapters[k + 1].title)).clicked() {
                                    go_to = Some(k + 1);
                                }
                                ui.label(RichText::new(tf("Capítulo {} de {}", &[(k + 1).to_string(), chapters.len().to_string()])).small().color(colors.dim));
                            });
                        });
                    });
                }
                {
                    // the chapters (with how many results each has while searching)
                    egui::SidePanel::left("manual_index").frame(egui::Frame::default()).resizable(false).exact_width(220.0).show_inside(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("manual_index").auto_shrink([false, false]).show(ui, |ui| {
                            for (k, c) in chapters.iter().enumerate() {
                                if searching && hits[k] == 0 {
                                    continue;
                                }
                                let label = if searching { format!("{}  ({})", c.title, hits[k]) } else { c.title.to_string() };
                                if ui.selectable_label(!searching && self.manual_chapter == k, label).clicked() {
                                    go_to = Some(k);
                                }
                            }
                        });
                    });
                    egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin { left: 10, ..Default::default() })).show_inside(ui, |ui| {
                        if searching {
                            egui::ScrollArea::vertical().id_salt("manual_found").auto_shrink([false, false]).show(ui, |ui| {
                                ui.set_max_width(640.0);
                                for (k, c) in chapters.iter().enumerate().filter(|(k, _)| hits[*k] > 0) {
                                    ui.add_space(8.0);
                                    if ui.link(RichText::new(c.title).size(19.0).strong().color(colors.accent)).on_hover_text(t("Abrir el capítulo")).clicked() {
                                        go_to = Some(k);
                                    }
                                    let mut section = "";
                                    for l in &c.lines {
                                        if let Some(s) = l.strip_prefix("## ") {
                                            section = s;
                                        }
                                        if find_all(&strip_marks(l).chars().map(fold).collect::<Vec<_>>(), &query).is_empty() {
                                            continue;
                                        }
                                        if !section.is_empty() && !l.starts_with("## ") {
                                            ui.label(RichText::new(format!("› {section}")).small().color(colors.dim));
                                        }
                                        manual_line(ui, l, &query, &colors);
                                        ui.add_space(4.0);
                                    }
                                }
                            });
                        } else {
                            // a new scroll for each chapter, so each one opens at its top
                            egui::ScrollArea::vertical().id_salt(("manual_ch", k)).auto_shrink([false, false]).show(ui, |ui| {
                                ui.set_max_width(640.0);
                                ui.label(RichText::new(chapters[k].title).size(26.0).strong().color(colors.accent));
                                ui.add_space(6.0);
                                for l in &chapters[k].lines {
                                    manual_line(ui, l, &[], &colors);
                                }
                                ui.add_space(10.0);
                            });
                        }
                    });
                }
                if let Some(k) = go_to {
                    self.manual_chapter = k;
                    self.manual_query.clear();
                }
            });
        self.show_manual = open;
    }
}

impl App {
    /// «🐞 Informe para depurar»: what the app sees of the computer, ready to copy, the debug
    /// log switch and the last crash.
    pub(super) fn debug_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_debug;
        if !self.debug_asked {
            self.debug_asked = true;
            if let Ok(mut s) = self.debug_text.lock() {
                *s = None;
            }
            let extra = vec![("Dibujo".to_string(), self.renderer_info.clone()), ("Tamaño de la interfaz".to_string(), format!("{:.0} %", self.ui_zoom * 100.0))];
            let (slot, ctx2) = (self.debug_text.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = crate::debug::report(&extra);
                if let Ok(mut s) = slot.lock() {
                    *s = Some(r);
                }
                ctx2.request_repaint();
            });
        }
        let text = self.debug_text.lock().ok().and_then(|s| s.clone());
        Win::new(t("🐞 Informe para depurar")).open(&mut open).default_width(660.0).show(ctx, |ui| {
            ui.label(t("Si algo falla, copia este informe y pégalo al avisar del problema (en GitHub, en «Issues»), junto a qué estabas haciendo."));
            ui.label(RichText::new(t("Lleva las rutas de tus carpetas y el nombre de tus micrófonos: revísalo antes de publicarlo.")).small().color(self.th.dim));
            ui.add_space(4.0);
            match &text {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(t("Preparando el informe…"));
                    });
                }
                Some(txt) => {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut txt.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                    });
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(text.is_some(), egui::Button::new(t("📋 Copiar el informe"))).clicked() {
                    if let Some(txt) = &text {
                        ui.ctx().copy_text(txt.clone());
                        self.status = t("Informe copiado: pégalo donde avises del problema").into();
                    }
                }
                if ui.button(t("↻ Actualizar")).clicked() {
                    self.debug_asked = false;
                }
                if ui.button(t("📂 Carpeta de datos")).clicked() {
                    tools::open_folder(&crate::config::data_dir());
                }
            });
            ui.separator();
            let mut on = crate::debug::enabled();
            if ui
                .checkbox(&mut on, t("Guardar un registro de depuración"))
                .on_hover_text(t("Apunta en un archivo lo que hace la app (tareas, errores, cómo dibuja la ventana) con la hora. Útil cuando un fallo no se repite fácilmente."))
                .changed()
            {
                crate::debug::set_logging(on);
                self.config.set("registro_depuracion", if on { "1" } else { "0" });
                self.config.save();
                self.debug_asked = false;
            }
            let log = crate::debug::log_path();
            if log.is_file() && ui.button(t("Abrir el registro")).on_hover_text(log.display().to_string()).clicked() {
                crate::net::open_url(&log.display().to_string());
            }
            let crash = crate::debug::crash_path();
            if crash.is_file() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("⚠ Hay un informe de un fallo anterior de la app.")).color(crate::theme::warn()));
                    if ui.button(t("Abrir el informe del fallo")).on_hover_text(crash.display().to_string()).clicked() {
                        crate::net::open_url(&crash.display().to_string());
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(RichText::new(t("Para scripts y pruebas hay utilidades sin ventana: abre una terminal y escribe «UltraStarT --help».")).small().color(self.th.dim));
        });
        if !open {
            self.debug_asked = false;
        }
        self.show_debug = open;
    }
}

/// One chapter of the manual: its title and its lines.
struct Chapter<'a> {
    title: &'a str,
    lines: Vec<&'a str>,
}

fn manual_chapters(text: &str) -> Vec<Chapter<'_>> {
    let mut out: Vec<Chapter> = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("# ") {
            out.push(Chapter { title: h.trim(), lines: Vec::new() });
        } else if let Some(c) = out.last_mut() {
            c.lines.push(line);
        }
    }
    for c in &mut out {
        while c.lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
            c.lines.pop();
        }
    }
    out
}

struct ManualColors {
    text: Color32,
    dim: Color32,
    accent: Color32,
}

/// For searching: lower case and without accents, so «dúo» finds «duo».
fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ß' => 's',
        x => x,
    }
}

/// Where `q` appears in `text` (both already folded), as char positions.
fn find_all(text: &[char], q: &[char]) -> Vec<usize> {
    if q.is_empty() || q.len() > text.len() {
        return Vec::new();
    }
    (0..=text.len() - q.len()).filter(|&i| text[i..i + q.len()] == *q).collect()
}

/// A line without its «# », «## », «- » or «> » mark.
fn strip_marks(l: &str) -> &str {
    l.strip_prefix("## ").or_else(|| l.strip_prefix("- ")).or_else(|| l.strip_prefix("> ")).unwrap_or(l)
}

/// The text of a line: names of buttons and menus «like this» stand out, and what is being
/// searched is marked.
fn manual_job(s: &str, size: f32, base: Color32, colors: &ManualColors, query: &[char]) -> egui::text::LayoutJob {
    let chars: Vec<char> = s.chars().collect();
    let folded: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
    let mut marked = vec![false; chars.len()];
    for i in find_all(&folded, query) {
        for m in marked.iter_mut().skip(i).take(query.len()) {
            *m = true;
        }
    }
    let mut job = egui::text::LayoutJob::default();
    let mut quoted = false;
    let mut run = String::new();
    let mut style: Option<(bool, bool)> = None;
    let push = |job: &mut egui::text::LayoutJob, run: &mut String, (q, m): (bool, bool)| {
        if run.is_empty() {
            return;
        }
        let mut f = egui::TextFormat { font_id: egui::FontId::proportional(size), color: if q { colors.accent } else { base }, line_height: Some(size * 1.45), ..Default::default() };
        if m {
            f.background = GOLD.gamma_multiply(0.55);
            f.color = Color32::BLACK;
        }
        job.append(run, 0.0, f);
        run.clear();
    };
    for (i, &c) in chars.iter().enumerate() {
        if c == '«' {
            quoted = true;
        }
        let st = (quoted, marked[i]);
        if style != Some(st) {
            if let Some(prev) = style {
                push(&mut job, &mut run, prev);
            }
            style = Some(st);
        }
        run.push(c);
        if c == '»' {
            quoted = false;
        }
    }
    if let Some(prev) = style {
        push(&mut job, &mut run, prev);
    }
    job
}

/// Draw one line of the manual: a section title, a point of a list or a paragraph.
fn manual_line(ui: &mut egui::Ui, l: &str, query: &[char], colors: &ManualColors) {
    const SIZE: f32 = 15.5;
    if let Some(h) = l.strip_prefix("## ") {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(4.0, 20.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 2.0, colors.accent);
            ui.add(egui::Label::new(manual_job(h, 18.0, colors.text, colors, query)).wrap());
        });
        ui.add_space(2.0);
    } else if let Some(b) = l.strip_prefix("- ") {
        // «- 1. Text»: a numbered step; «- Text»: a point
        let (mark, rest) = match b.split_once(". ") {
            Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => (format!("{n}."), rest),
            _ => ("•".to_string(), b),
        };
        ui.horizontal_top(|ui| {
            ui.add_space(10.0);
            ui.add_sized([18.0, SIZE * 1.45], egui::Label::new(RichText::new(mark).size(SIZE).strong().color(colors.accent)));
            ui.add(egui::Label::new(manual_job(rest, SIZE, colors.text, colors, query)).wrap());
        });
        ui.add_space(3.0);
    } else if let Some(c) = l.strip_prefix("> ") {
        // a line of a file, as it is written in it (several in a row make one box)
        egui::Frame::new().fill(ui.visuals().extreme_bg_color).inner_margin(egui::Margin::symmetric(14, 3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(c).monospace().size(14.0).color(colors.text)).wrap());
        });
        ui.add_space(-ui.spacing().item_spacing.y);
    } else if l.trim().is_empty() {
        ui.add_space(6.0);
    } else {
        ui.add(egui::Label::new(manual_job(l, SIZE, colors.text, colors, query)).wrap());
        ui.add_space(5.0);
    }
}

#[cfg(test)]
mod manual_tests {
    use super::*;

    #[test]
    fn the_manual_search_ignores_accents_and_capitals() {
        let q: Vec<char> = "duo".chars().map(fold).collect();
        let line: Vec<char> = "Un DÚO y otro dúo".chars().map(fold).collect();
        assert_eq!(find_all(&line, &q), vec![3, 14]);
        assert!(find_all(&line, &[]).is_empty());
        let ch = manual_chapters("# Uno\nhola\n\n# Dos\n- a\n## b\n\n");
        assert_eq!(ch.len(), 2);
        assert_eq!((ch[0].title, ch[0].lines.clone()), ("Uno", vec!["hola"]));
        assert_eq!(ch[1].lines, vec!["- a", "## b"]);
        // every language's manual has chapters to show
        for lang in 0..crate::i18n::LANGS.len() {
            assert!(manual_chapters(crate::manual::text(lang)).len() > 5);
        }
    }
}
