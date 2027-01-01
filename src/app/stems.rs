//! «🎸 Separar instrumentos»: a tool apart from the song editor. Split one or more songs into
//! tracks (voice, drums, bass, guitar, piano, the rest…) with AI and save them as files.
//! Demucs (4 or 6 tracks) or RoFormer (voice / accompaniment); optionally the lead voice and the
//! backing vocals apart, and an extra mix without some tracks (e.g. without drums to play along).

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::path::{Path, PathBuf};

/// The models: (id, name, Demucs?, tracks).
pub(crate) const MODELS: [(&str, &str, bool, &[&str]); 5] = [
    ("htdemucs", "Demucs — 4 pistas: voz, batería, bajo y resto", true, &["vocals", "drums", "bass", "other"]),
    ("htdemucs_ft", "Demucs afinado — 4 pistas, mejor calidad (4× más lento)", true, &["vocals", "drums", "bass", "other"]),
    ("htdemucs_6s", "Demucs — 6 pistas: también guitarra y piano", true, &["vocals", "drums", "bass", "guitar", "piano", "other"]),
    ("mdx_extra", "Demucs MDX — 4 pistas (alternativo)", true, &["vocals", "drums", "bass", "other"]),
    ("vocals_mel_band_roformer.ckpt", "RoFormer — voz y acompañamiento (la voz más limpia)", false, &["vocals", "instrumental"]),
];

pub(crate) const FORMATS: [(&str, &str); 5] = [("wav16", "WAV 16 bits"), ("wav24", "WAV 24 bits"), ("wav32", "WAV 32 bits (float)"), ("flac", "FLAC"), ("mp3", "MP3")];

fn model(id: &str) -> (&'static str, &'static str, bool, &'static [&'static str]) {
    MODELS.iter().find(|m| m.0 == id).copied().unwrap_or(MODELS[0])
}

/// Friendly name of a track.
pub(crate) fn stem_label(s: &str) -> String {
    match s {
        "vocals" => t("Voz").into(),
        "drums" => t("Batería").into(),
        "bass" => t("Bajo").into(),
        "other" => t("Otros instrumentos").into(),
        "guitar" => t("Guitarra").into(),
        "piano" => t("Piano").into(),
        "instrumental" => t("Acompañamiento").into(),
        "lead" => t("Voz principal").into(),
        "backing" => t("Coros").into(),
        _ => match s.strip_prefix("no_") {
            Some(x) => tf("Sin {}", &[stem_label(x).to_lowercase()]),
            None => {
                let mut c = s.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        },
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StemsJob {
    pub files: Vec<PathBuf>,
    pub model: String,
    pub opts: tools::DemucsOpts,
    pub wanted: Vec<String>,
    /// also the lead voice and the backing vocals apart, with this model
    pub backing: Option<String>,
    /// an extra mix of all the tracks except these
    pub mix_without: Vec<String>,
    pub format: String,
    pub kbps: u32,
    /// None: a folder next to each song
    pub out_dir: Option<PathBuf>,
}

pub(crate) type StemsResult = Vec<(PathBuf, Result<(PathBuf, Vec<PathBuf>), String>)>;

/// Interleave and write a float WAV.
fn write_wav_f32(path: &Path, ch: &[Vec<f32>], sr: u32) -> std::io::Result<()> {
    use std::io::Write;
    let n = ch.iter().map(std::vec::Vec::len).min().unwrap_or(0);
    let k = ch.len().max(1) as u16;
    let data = (n * k as usize * 4) as u32;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&3u16.to_le_bytes())?;
    f.write_all(&k.to_le_bytes())?;
    f.write_all(&sr.to_le_bytes())?;
    f.write_all(&(sr * 4 * k as u32).to_le_bytes())?;
    f.write_all(&(4 * k).to_le_bytes())?;
    f.write_all(&32u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data.to_le_bytes())?;
    for i in 0..n {
        for c in ch {
            f.write_all(&c[i].to_le_bytes())?;
        }
    }
    f.flush()
}

/// Add up tracks (all made from the same song, so the same length and rate).
fn mix(files: &[PathBuf]) -> Result<(Vec<Vec<f32>>, u32), String> {
    let mut out: Vec<Vec<f32>> = vec![];
    let mut sr = 44100;
    for f in files {
        let a = audio::load_audio(f)?;
        sr = a.sr;
        if out.is_empty() {
            out = a.channels;
            continue;
        }
        for (o, c) in out.iter_mut().zip(a.channels.iter()) {
            let n = o.len().min(c.len());
            o.truncate(n);
            for (x, y) in o.iter_mut().zip(c.iter()) {
                *x += *y;
            }
        }
    }
    Ok((out, sr))
}

fn separate_one(job: &StemsJob, file: &Path, idx: usize, log: &tools::Log, p: &Progress, (a, b): (f32, f32)) -> Result<(PathBuf, Vec<PathBuf>), String> {
    let (id, _, demucs, stems) = model(&job.model);
    let work = tools::temp_work_dir(&format!("pistas{idx}"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let name = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "pista".into());
        tools::push_log(log, &tf("Separando «{}»", std::slice::from_ref(&name)));
        let input = work.join("entrada.wav");
        tools::to_wav_for_ai(file, &input)?;
        p.set(a + (b - a) * 0.05);
        let span = |x: f32, y: f32| Some((p, a + (b - a) * x, a + (b - a) * y));
        let mut found = if demucs {
            tools::demucs_stems(&input, id, &job.opts, &work.join("demucs"), log, span(0.05, if job.backing.is_some() { 0.6 } else { 0.85 }))?
        } else {
            tools::separator_stems(&input, id, job.opts.device == "cpu", &work.join("ia"), log, span(0.05, if job.backing.is_some() { 0.6 } else { 0.85 }))?
        };
        if !demucs {
            // the separators call the accompaniment «Instrumental» or «Other»
            for f in found.iter_mut() {
                if f.0 != "vocals" {
                    f.0 = "instrumental".into();
                }
            }
            tools::push_log(log, &tf("Pistas: {}", &[found.iter().map(|f| f.0.clone()).collect::<Vec<_>>().join(", ")]));
        }
        if let Some(km) = &job.backing {
            if let Some((_, voice)) = found.iter().find(|s| s.0 == "vocals").cloned() {
                let k = tools::separator_stems(&voice, km, job.opts.device == "cpu", &work.join("coros"), log, span(0.6, 0.85))?;
                for (s, f) in k {
                    match s.as_str() {
                        "vocals" => found.push(("lead".into(), f)),
                        "instrumental" | "other" => found.push(("backing".into(), f)),
                        _ => {}
                    }
                }
            }
        }
        let dest = job.out_dir.clone().unwrap_or_else(|| file.parent().map(std::path::Path::to_path_buf).unwrap_or_default()).join(format!("{name} - {}", t("Pistas")));
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let mut written = vec![];
        let two = job.opts.two_stems.is_some() && demucs;
        for (s, f) in &found {
            let keep = two || job.wanted.contains(s) || (job.backing.is_some() && (s == "lead" || s == "backing"));
            if keep {
                written.push(tools::encode_audio(f, &dest.join(format!("{name} ({})", stem_label(s))), &job.format, job.kbps)?);
            }
        }
        let mix_without: Vec<&String> = job.mix_without.iter().filter(|s| stems.contains(&s.as_str())).collect();
        if !mix_without.is_empty() && !two {
            let parts: Vec<PathBuf> = found.iter().filter(|(s, _)| stems.contains(&s.as_str()) && !job.mix_without.contains(s)).map(|x| x.1.clone()).collect();
            if !parts.is_empty() {
                let (ch, sr) = mix(&parts)?;
                let tmp = work.join("mezcla.wav");
                write_wav_f32(&tmp, &ch, sr).map_err(|e| e.to_string())?;
                let without: Vec<String> = mix_without.iter().map(|s| stem_label(s).to_lowercase()).collect();
                let label = tf("sin {}", &[without.join(", ")]);
                written.push(tools::encode_audio(&tmp, &dest.join(format!("{name} ({label})")), &job.format, job.kbps)?);
            }
        }
        p.set(b);
        Ok((dest, written))
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

pub(crate) fn run(job: &StemsJob, log: &tools::Log, p: &Progress) -> StemsResult {
    let n = job.files.len().max(1) as f32;
    job.files
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let r = separate_one(job, f, i, log, p, (i as f32 / n, (i + 1) as f32 / n));
            if let Err(e) = &r {
                tools::push_log(log, &tf("Error: {}", std::slice::from_ref(e)));
            }
            (f.clone(), r)
        })
        .collect()
}

// ------------------------------------------------------------------ the window

/// The sections of the window.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum StemsTab {
    #[default]
    Songs,
    Model,
    Output,
    Advanced,
    Results,
}

impl StemsTab {
    const ALL: [StemsTab; 5] = [StemsTab::Songs, StemsTab::Model, StemsTab::Output, StemsTab::Advanced, StemsTab::Results];

    fn title(self) -> &'static str {
        match self {
            StemsTab::Songs => t("🎵 Canciones"),
            StemsTab::Model => t("🎸 Modelo y pistas"),
            StemsTab::Output => t("💾 Formato y carpeta"),
            StemsTab::Advanced => t("⚙ Opciones avanzadas"),
            StemsTab::Results => t("✔ Resultado"),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            StemsTab::Songs => t("Separa canciones en pistas (voz, batería, bajo, guitarra…) con IA y las guarda como archivos. No toca el proyecto abierto."),
            StemsTab::Model => t("Qué IA hace el trabajo y qué pistas quieres."),
            StemsTab::Output => "",
            StemsTab::Advanced => t("No hace falta tocarlas: así como vienen dan buen resultado."),
            StemsTab::Results => "",
        }
    }
}

pub(super) struct StemsState {
    pub show: bool,
    pub tab: StemsTab,
    pub files: Vec<PathBuf>,
    pub model: String,
    pub wanted: std::collections::BTreeSet<String>,
    pub two_stems: Option<String>,
    pub shifts: u8,
    pub overlap: f32,
    pub device: String,
    pub jobs: u8,
    pub clip: String,
    pub backing: bool,
    pub backing_model: String,
    pub mix_without: std::collections::BTreeSet<String>,
    pub format: String,
    pub kbps: u32,
    pub out_dir: Option<PathBuf>,
    pub results: Option<StemsResult>,
}

impl Default for StemsState {
    fn default() -> Self {
        StemsState {
            show: false,
            tab: StemsTab::Songs,
            files: vec![],
            model: MODELS[0].0.into(),
            wanted: MODELS[0].3.iter().map(std::string::ToString::to_string).collect(),
            two_stems: None,
            shifts: 1,
            overlap: 0.25,
            device: String::new(),
            jobs: 1,
            clip: "rescale".into(),
            backing: false,
            backing_model: tools::KARAOKE_MODELS[0].0.into(),
            mix_without: Default::default(),
            format: "wav16".into(),
            kbps: 320,
            out_dir: None,
            results: None,
        }
    }
}

impl App {
    pub(super) fn open_stems(&mut self) {
        let st = &mut self.stems;
        st.show = true;
        win::raise("stems_window");
        if let Some(m) = self.config.get("pistas_modelo") {
            if MODELS.iter().any(|x| x.0 == m) && st.files.is_empty() {
                st.model = m.to_string();
                st.wanted = model(m).3.iter().map(std::string::ToString::to_string).collect();
            }
        }
        if let Some(f) = self.config.get("pistas_formato") {
            if FORMATS.iter().any(|x| x.0 == f) {
                st.format = f.to_string();
            }
        }
    }

    fn start_stems(&mut self) {
        if self.busy() {
            return;
        }
        let st = &self.stems;
        let (_, _, demucs, stems) = model(&st.model);
        let job = StemsJob {
            files: st.files.clone(),
            model: st.model.clone(),
            opts: tools::DemucsOpts { two_stems: st.two_stems.clone(), shifts: st.shifts, overlap: st.overlap, device: st.device.clone(), jobs: st.jobs, clip: st.clip.clone() },
            wanted: st.wanted.iter().filter(|s| stems.contains(&s.as_str())).cloned().collect(),
            backing: (st.backing && stems.contains(&"vocals") && (st.two_stems.is_none() || st.two_stems.as_deref() == Some("vocals") || !demucs)).then(|| st.backing_model.clone()),
            mix_without: st.mix_without.iter().filter(|s| stems.contains(&s.as_str())).cloned().collect(),
            format: st.format.clone(),
            kbps: st.kbps,
            out_dir: st.out_dir.clone(),
        };
        self.config.set("pistas_modelo", &st.model);
        self.config.set("pistas_formato", &st.format);
        self.config.save();
        self.stems.results = None;
        self.stems.tab = StemsTab::Songs;
        let log = self.tool_log.clone();
        self.spawn_free_job(t("Separando instrumentos"), move |p| JobMsg::Stems(run(&job, &log, p)));
    }

    pub(super) fn stems_done(&mut self, r: StemsResult) {
        let ok = r.iter().filter(|x| x.1.is_ok()).count();
        self.status = tf("Instrumentos separados: {} de {} canciones", &[ok.to_string(), r.len().to_string()]);
        if ok < r.len() {
            self.show_log = true;
        }
        self.stems.results = Some(r);
        self.stems.tab = StemsTab::Results;
        self.stems.show = true;
    }

    pub(super) fn stems_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        Win::new(t("🎸 Separar instrumentos")).id(egui::Id::new("stems_window")).open(&mut open).default_size([940.0, 620.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            let tab = self.stems.tab as u8;
            self.in_two_columns(ui, ("stems_page", tab), Self::stems_sections, Self::stems_page);
        });
        if !open {
            self.stems.show = false;
        }
    }

    fn stems_sections(&mut self, ui: &mut egui::Ui) {
        let (th, busy) = (self.th, self.busy());
        for s in StemsTab::ALL {
            let n = match s {
                StemsTab::Songs => self.stems.files.len(),
                StemsTab::Results => self.stems.results.as_ref().map_or(0, std::vec::Vec::len),
                _ => 0,
            };
            if s == StemsTab::Results && n == 0 {
                continue;
            }
            let title = if n > 0 { format!("{} ({n})", s.title()) } else { s.title().to_string() };
            kit::tab(ui, &mut self.stems.tab, s, &title);
        }
        kit::tabs_end(ui);
        let st = &self.stems;
        let (_, _, demucs, stems) = model(&st.model);
        let tools_ok = (if demucs { self.has_demucs } else { self.has_karaoke }) && (!st.backing || self.has_karaoke);
        let nothing = st.two_stems.is_none() && st.wanted.iter().all(|s| !stems.contains(&s.as_str())) && st.mix_without.is_empty() && !st.backing;
        let missing = if st.files.is_empty() {
            Some(t("Primero añade alguna canción."))
        } else if !tools_ok {
            Some(t("Falta instalar la IA del modelo elegido."))
        } else if nothing {
            Some(t("Elige al menos una pista."))
        } else {
            None
        };
        if kit::go(ui, &th, missing.is_none() && !busy, t("▶ Separar")) {
            self.start_stems();
        }
        ui.add_space(4.0);
        let text = missing.unwrap_or(t("Puede tardar varios minutos por canción (más con el modelo afinado o con varias pasadas)."));
        kit::note(ui, text, th.dim);
        self.job_ui(ui);
    }

    fn stems_page(&mut self, ui: &mut egui::Ui) {
        let (th, tab) = (self.th, self.stems.tab);
        kit::head(ui, &th, tab.title(), tab.hint());
        match tab {
            StemsTab::Songs => self.stems_songs_ui(ui),
            StemsTab::Model => self.stems_model_ui(ui),
            StemsTab::Output => self.stems_output_ui(ui),
            StemsTab::Advanced => self.stems_advanced_ui(ui),
            StemsTab::Results => self.stems_results_ui(ui),
        }
    }

    fn stems_add_files(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .set_title(t("Canciones para separar"))
            .add_filter(t("Audio y vídeo"), &["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "aiff", "aif"])
            .add_filter(t("Todos los archivos"), &["*"]);
        if let Some(d) = &self.project_dir {
            dlg = dlg.set_directory(d);
        }
        for f in dlg.pick_files().unwrap_or_default() {
            if !self.stems.files.contains(&f) {
                self.stems.files.push(f);
            }
        }
    }

    fn stems_songs_ui(&mut self, ui: &mut egui::Ui) {
        let (th, busy) = (self.th, self.busy());
        let project_audio = self.audio.as_ref().and_then(|a| a.path.clone()).filter(|p| !self.stems.files.contains(p));
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!busy, egui::Button::new(t("➕ Añadir archivos…"))).clicked() {
                self.stems_add_files();
            }
            if let Some(p) = project_audio {
                if ui.add_enabled(!busy, egui::Button::new(t("Añadir el audio del proyecto"))).clicked() {
                    self.stems.files.push(p);
                }
            }
        });
        ui.add_space(4.0);
        let mut remove = None;
        kit::block(ui, &th, "", "", |ui| {
            if self.stems.files.is_empty() {
                ui.label(RichText::new(t("Añade uno o varios audios o vídeos.")).color(th.dim));
            }
            for (i, f) in self.stems.files.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").on_hover_text(t("Quitar de la lista")).clicked() {
                            remove = Some(i);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(kit::file_name(f)).truncate()).on_hover_text(f.display().to_string());
                        });
                    });
                });
            }
        });
        if let Some(i) = remove {
            self.stems.files.remove(i);
        }
    }

    /// The programs the chosen options need and aren't installed.
    fn stems_missing_ui(&mut self, ui: &mut egui::Ui) {
        let demucs = model(&self.stems.model).2;
        if demucs && !self.has_demucs {
            self.missing_tool(ui, "demucs", t("Demucs no está instalado."));
        }
        if (!demucs || self.stems.backing) && !self.has_karaoke {
            self.missing_tool(ui, "karaoke", t("El separador con IA (audio-separator) no está instalado"));
        }
    }

    fn stems_model_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        self.stems_missing_ui(ui);
        let st = &mut self.stems;
        kit::block(ui, &th, t("Modelo"), "", |ui| {
            for m in MODELS {
                if ui.radio(st.model == m.0, t(m.1)).clicked() && st.model != m.0 {
                    st.model = m.0.to_string();
                    st.wanted = m.3.iter().map(std::string::ToString::to_string).collect();
                    st.mix_without.clear();
                    st.two_stems = None;
                }
            }
        });
        let (_, _, demucs, stems) = model(&st.model);
        if !demucs && st.device == "cuda" {
            st.device.clear();
        }
        let two = st.two_stems.clone().filter(|_| demucs);
        kit::block(ui, &th, t("Pistas que se guardan"), "", |ui| {
            if let Some(s) = &two {
                ui.label(tf("Se guardan «{}» y «{}».", &[stem_label(s), stem_label(&format!("no_{s}"))]));
            } else {
                ui.horizontal_wrapped(|ui| checks_of(ui, stems, &mut st.wanted));
            }
            if stems.contains(&"vocals") {
                ui.checkbox(&mut st.backing, t("Separar también la voz principal de los coros"));
                if st.backing {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(24.0);
                        ui.label(RichText::new(t("Modelo de coros")).color(th.dim));
                        for (k, name) in tools::KARAOKE_MODELS {
                            ui.radio_value(&mut st.backing_model, k.to_string(), t(name));
                        }
                    });
                }
            }
        });
        if two.is_none() {
            kit::block(ui, &th, t("Crear también una mezcla sin:"), t("Por ejemplo, sin batería para tocarla tú encima, o sin voz para un karaoke."), |ui| {
                ui.horizontal_wrapped(|ui| checks_of(ui, stems, &mut st.mix_without));
            });
        }
    }

    fn stems_output_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let st = &mut self.stems;
        kit::block(ui, &th, t("Formato"), "", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (k, name) in FORMATS {
                    ui.radio_value(&mut st.format, k.to_string(), name);
                }
            });
            if st.format == "mp3" {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Calidad del MP3")).color(th.dim));
                    for k in [128u32, 192, 256, 320] {
                        ui.radio_value(&mut st.kbps, k, format!("{k} kbps"));
                    }
                });
            }
        });
        kit::block(ui, &th, t("Guardar en"), "", |ui| kit::folder_choice(ui, &th, &mut st.out_dir, t("Una carpeta «… - Pistas» junto a cada canción")));
        if !self.has_ffmpeg && self.stems.format != "wav32" {
            self.missing_tool(ui, "ffmpeg", t("Sin ffmpeg las pistas se guardan en WAV."));
        }
    }

    fn stems_advanced_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let st = &mut self.stems;
        let (_, _, demucs, stems) = model(&st.model);
        if demucs {
            kit::block(ui, &th, "", "", |ui| {
                let mut two = st.two_stems.is_some();
                if ui.checkbox(&mut two, t("Solo una pista y el resto juntos")).changed() {
                    st.two_stems = two.then(|| "vocals".to_string());
                }
                ui.label(RichText::new(t("Más rápido: saca una sola pista (por ejemplo la voz) y todo lo demás en otra")).color(th.dim));
                if let Some(s) = &mut st.two_stems {
                    egui::ComboBox::from_id_salt("stems_two").width(200.0).selected_text(stem_label(s)).show_ui(ui, |ui| {
                        for x in stems {
                            ui.selectable_value(s, x.to_string(), stem_label(x));
                        }
                    });
                }
            });
            kit::block(ui, &th, t("Calidad y velocidad"), "", |ui| {
                kit::grid("stems_quality").show(ui, |ui| {
                    ui.label(t("Pasadas"));
                    ui.add(egui::Slider::new(&mut st.shifts, 1..=10)).on_hover_text(t("Separa varias veces con pequeños desplazamientos y hace la media: algo más limpio, pero cada pasada multiplica el tiempo"));
                    ui.end_row();
                    ui.label(t("Solapamiento"));
                    ui.add(egui::Slider::new(&mut st.overlap, 0.1..=0.75).fixed_decimals(2)).on_hover_text(t("Cuánto se solapan los trozos en que se corta la canción: más suaviza las uniones, pero tarda más"));
                    ui.end_row();
                    ui.label(t("Hilos"));
                    ui.add(egui::Slider::new(&mut st.jobs, 1..=8)).on_hover_text(t("Más hilos va más rápido con varios núcleos, pero usa más memoria"));
                    ui.end_row();
                    ui.label(t("Si satura"));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut st.clip, "rescale".to_string(), t("Bajar el volumen")).on_hover_text(t("Baja el volumen de toda la pista si algún momento se pasa"));
                        ui.radio_value(&mut st.clip, "clamp".to_string(), t("Recortar los picos"));
                    });
                    ui.end_row();
                });
            });
        }
        kit::block(ui, &th, t("Las IAs usan"), "", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut st.device, String::new(), t("Automático")).on_hover_text(t("La GPU si hay una compatible y tiene memoria libre; si no, el procesador"));
                ui.radio_value(&mut st.device, "cpu".to_string(), t("Procesador (CPU)"));
                if demucs {
                    ui.radio_value(&mut st.device, "cuda".to_string(), t("GPU"));
                }
            });
        });
    }

    fn stems_results_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        for (f, r) in self.stems.results.iter().flatten() {
            kit::block(ui, &th, "", "", |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match r {
                            Ok((dir, files)) => {
                                if ui.button(t("Abrir carpeta")).clicked() {
                                    tools::open_folder(dir);
                                }
                                kit::pill(ui, &format!("✔ {}", tf("{} archivos", &[files.len().to_string()])), crate::theme::good());
                            }
                            Err(_) => kit::pill(ui, t("✖ No se pudo"), pitchcheck::MATCH_OFF),
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(kit::file_name(f)).strong()).truncate()).on_hover_text(f.display().to_string());
                        });
                    });
                });
                if let Err(e) = r {
                    ui.add(egui::Label::new(RichText::new(e).color(th.dim)).wrap());
                }
            });
        }
    }
}

/// A box to tick for each track.
fn checks_of(ui: &mut egui::Ui, stems: &[&str], chosen: &mut std::collections::BTreeSet<String>) {
    for s in stems {
        let mut on = chosen.contains(*s);
        if ui.checkbox(&mut on, stem_label(s)).changed() {
            if on {
                chosen.insert(s.to_string());
            } else {
                chosen.remove(*s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_have_friendly_names_and_mix() {
        assert_eq!(stem_label("vocals"), "Voz");
        assert_eq!(stem_label("no_drums"), "Sin batería");
        assert_eq!(stem_label("cosa"), "Cosa");
        for m in MODELS {
            assert!(m.3.len() >= 2);
        }
        // two tracks add up into one
        let dir = std::env::temp_dir().join(format!("ust-pistas-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
        write_wav_f32(&a, &[vec![0.25; 100], vec![0.5; 100]], 44100).unwrap();
        write_wav_f32(&b, &[vec![0.25; 100], vec![-0.5; 100]], 44100).unwrap();
        let (ch, sr) = mix(&[a, b]).unwrap();
        assert_eq!(sr, 44100);
        assert_eq!(ch.len(), 2);
        assert!((ch[0][50] - 0.5).abs() < 1e-4 && ch[1][50].abs() < 1e-4, "{} {}", ch[0][50], ch[1][50]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A real separation: UST_STEMS_FILE=<song> cargo test real_stems -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_stems() {
        let Ok(f) = std::env::var("UST_STEMS_FILE") else { return };
        let model = std::env::var("UST_STEMS_MODEL").unwrap_or_else(|_| "htdemucs".into());
        let job = StemsJob {
            files: vec![PathBuf::from(&f)],
            wanted: model_of(&model).3.iter().map(|s| s.to_string()).collect(),
            model,
            opts: tools::DemucsOpts { two_stems: None, shifts: 1, overlap: 0.25, device: String::new(), jobs: 2, clip: "rescale".into() },
            backing: std::env::var("UST_STEMS_BACKING").ok(),
            mix_without: vec!["drums".into()],
            format: std::env::var("UST_STEMS_FORMAT").unwrap_or_else(|_| "flac".into()),
            kbps: 192,
            out_dir: None,
        };
        let log: tools::Log = Default::default();
        let r = run(&job, &log, &Progress::new());
        for l in crate::files::lock(&log).iter().rev().take(15) {
            println!("LOG {l}");
        }
        for (f, r) in &r {
            println!("{} → {:?}", f.display(), r);
        }
        assert!(r.iter().all(|x| x.1.is_ok()));
    }

    fn model_of(id: &str) -> (&'static str, &'static str, bool, &'static [&'static str]) {
        model(id)
    }
}
