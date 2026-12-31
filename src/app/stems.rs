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

pub(super) struct StemsState {
    pub show: bool,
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
        let log = self.tool_log.clone();
        self.spawn_job(t("Separando instrumentos"), move |p| JobMsg::Stems(run(&job, &log, p)));
    }

    pub(super) fn stems_done(&mut self, r: StemsResult) {
        let ok = r.iter().filter(|x| x.1.is_ok()).count();
        self.status = tf("Instrumentos separados: {} de {} canciones", &[ok.to_string(), r.len().to_string()]);
        if ok < r.len() {
            self.show_log = true;
        }
        self.stems.results = Some(r);
        self.stems.show = true;
    }

    pub(super) fn stems_window(&mut self, ctx: &egui::Context) {
        let dim = self.th.dim;
        let busy = self.busy();
        let mut open = true;
        let (mut add, mut add_project, mut pick_dir, mut go, mut install) = (false, false, false, false, None::<&'static str>);
        let mut remove = None;
        let project_audio = self.audio.as_ref().and_then(|a| a.path.clone());
        let (has_demucs, has_sep, has_ff) = (self.has_demucs, self.has_karaoke, tools::has_ffmpeg());
        Win::new(t("🎸 Separar instrumentos"))
            .id(egui::Id::new("stems_window"))
            .open(&mut open)
            .default_width(520.0)
            .vscroll(true)
            .show(ctx, |ui| {
                let st = &mut self.stems;
                ui.label(RichText::new(t("Separa canciones en pistas (voz, batería, bajo, guitarra…) con IA y las guarda como archivos. No toca el proyecto abierto.")).small().color(dim));
                ui.add_space(4.0);
                // ---- the songs
                ui.label(RichText::new(t("Canciones")).strong());
                if st.files.is_empty() {
                    ui.label(RichText::new(t("Añade uno o varios audios o vídeos.")).color(dim));
                }
                for (i, f) in st.files.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button("✖").on_hover_text(t("Quitar de la lista")).clicked() {
                            remove = Some(i);
                        }
                        ui.label(f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new(t("➕ Añadir archivos…"))).clicked() {
                        add = true;
                    }
                    if let Some(p) = &project_audio {
                        if !st.files.contains(p) && ui.add_enabled(!busy, egui::Button::new(t("Añadir el audio del proyecto"))).clicked() {
                            add_project = true;
                        }
                    }
                });
                ui.separator();
                // ---- the model and the tracks
                ui.horizontal(|ui| {
                    ui.label(t("Modelo"));
                    let cur = model(&st.model);
                    egui::ComboBox::from_id_salt("stems_model").selected_text(t(cur.1)).width(360.0).show_ui(ui, |ui| {
                        for m in MODELS {
                            if ui.selectable_label(st.model == m.0, t(m.1)).clicked() && st.model != m.0 {
                                st.model = m.0.to_string();
                                st.wanted = m.3.iter().map(std::string::ToString::to_string).collect();
                                st.mix_without.clear();
                                st.two_stems = None;
                            }
                        }
                    });
                });
                let (_, _, demucs, stems) = model(&st.model);
                if demucs && !has_demucs {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(crate::theme::warn(), t("Demucs no está instalado."));
                        if ui.add_enabled(!busy, egui::Button::new(t("Instalar Demucs"))).clicked() {
                            install = Some("demucs");
                        }
                    });
                }
                if (!demucs || st.backing) && !has_sep {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(crate::theme::warn(), t("El separador con IA (audio-separator) no está instalado"));
                        if ui.add_enabled(!busy, egui::Button::new(t("Instalar el separador"))).clicked() {
                            install = Some("karaoke");
                        }
                    });
                }
                if st.two_stems.is_some() && demucs {
                    let s = st.two_stems.clone().unwrap_or_default();
                    ui.label(tf("Se guardan «{}» y «{}».", &[stem_label(&s), stem_label(&format!("no_{s}"))]));
                } else {
                    ui.label(t("Pistas que se guardan:"));
                    ui.horizontal_wrapped(|ui| {
                        for s in stems {
                            let mut on = st.wanted.contains(*s);
                            if ui.checkbox(&mut on, stem_label(s)).changed() {
                                if on {
                                    st.wanted.insert(s.to_string());
                                } else {
                                    st.wanted.remove(*s);
                                }
                            }
                        }
                    });
                }
                // ---- format and folder
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Formato"));
                    for (k, name) in FORMATS {
                        ui.radio_value(&mut st.format, k.to_string(), name);
                    }
                });
                if st.format == "mp3" {
                    ui.horizontal(|ui| {
                        ui.label(t("Calidad del MP3"));
                        for k in [128u32, 192, 256, 320] {
                            ui.radio_value(&mut st.kbps, k, format!("{k} kbps"));
                        }
                    });
                }
                if !has_ff && st.format != "wav32" {
                    ui.label(RichText::new(t("Sin ffmpeg las pistas se guardan en WAV. Instálalo en Herramientas para los demás formatos.")).small().color(crate::theme::warn()));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Guardar en"));
                    match &st.out_dir {
                        None => {
                            ui.label(RichText::new(t("una carpeta «… - Pistas» junto a cada canción")).color(dim));
                        }
                        Some(d) => {
                            ui.label(RichText::new(d.display().to_string()).color(dim));
                        }
                    }
                    if ui.small_button(t("Elegir carpeta…")).clicked() {
                        pick_dir = true;
                    }
                    if st.out_dir.is_some() && ui.small_button(t("Junto a cada canción")).clicked() {
                        st.out_dir = None;
                    }
                });
                // ---- advanced
                egui::CollapsingHeader::new(t("⚙ Opciones avanzadas")).id_salt("stems_adv").show(ui, |ui| {
                    if demucs {
                        ui.horizontal_wrapped(|ui| {
                            let mut two = st.two_stems.is_some();
                            if ui.checkbox(&mut two, t("Solo una pista y el resto juntos")).on_hover_text(t("Más rápido: saca una sola pista (por ejemplo la voz) y todo lo demás en otra")).changed() {
                                st.two_stems = two.then(|| "vocals".to_string());
                            }
                            if let Some(s) = &mut st.two_stems {
                                egui::ComboBox::from_id_salt("stems_two").selected_text(stem_label(s)).show_ui(ui, |ui| {
                                    for x in stems {
                                        ui.selectable_value(s, x.to_string(), stem_label(x));
                                    }
                                });
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(t("Pasadas"));
                            ui.add(egui::Slider::new(&mut st.shifts, 1..=10)).on_hover_text(t("Separa varias veces con pequeños desplazamientos y hace la media: algo más limpio, pero cada pasada multiplica el tiempo"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(t("Solapamiento"));
                            ui.add(egui::Slider::new(&mut st.overlap, 0.1..=0.75).fixed_decimals(2)).on_hover_text(t("Cuánto se solapan los trozos en que se corta la canción: más suaviza las uniones, pero tarda más"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(t("Hilos"));
                            ui.add(egui::Slider::new(&mut st.jobs, 1..=8)).on_hover_text(t("Más hilos va más rápido con varios núcleos, pero usa más memoria"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(t("Si satura"));
                            ui.radio_value(&mut st.clip, "rescale".to_string(), t("Bajar el volumen")).on_hover_text(t("Baja el volumen de toda la pista si algún momento se pasa"));
                            ui.radio_value(&mut st.clip, "clamp".to_string(), t("Recortar los picos"));
                        });
                        ui.add_space(4.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(t("Procesador"));
                        ui.radio_value(&mut st.device, String::new(), t("Automático")).on_hover_text(t("La tarjeta gráfica si hay una compatible y tiene memoria libre; si no, el procesador"));
                        ui.radio_value(&mut st.device, "cpu".to_string(), "CPU");
                        if demucs {
                            ui.radio_value(&mut st.device, "cuda".to_string(), t("Tarjeta gráfica (NVIDIA)"));
                        }
                    });
                    if !demucs && st.device == "cuda" {
                        st.device.clear();
                    }
                    if stems.contains(&"vocals") {
                        ui.checkbox(&mut st.backing, t("Separar también la voz principal de los coros"));
                        if st.backing {
                            ui.horizontal(|ui| {
                                ui.label(t("Modelo de coros"));
                                for (k, name) in tools::KARAOKE_MODELS {
                                    ui.radio_value(&mut st.backing_model, k.to_string(), t(name));
                                }
                            });
                        }
                    }
                    if !(demucs && st.two_stems.is_some()) {
                        ui.add_space(4.0);
                        ui.label(t("Crear también una mezcla sin:"));
                        ui.horizontal_wrapped(|ui| {
                            for s in stems {
                                let mut on = st.mix_without.contains(*s);
                                if ui.checkbox(&mut on, stem_label(s)).changed() {
                                    if on {
                                        st.mix_without.insert(s.to_string());
                                    } else {
                                        st.mix_without.remove(*s);
                                    }
                                }
                            }
                        });
                        ui.label(RichText::new(t("Por ejemplo, sin batería para tocarla tú encima, o sin voz para un karaoke.")).small().color(dim));
                    }
                });
                ui.separator();
                let ready = !st.files.is_empty() && (if demucs { has_demucs } else { has_sep }) && (!st.backing || has_sep);
                let nothing = st.two_stems.is_none() && st.wanted.iter().all(|s| !stems.contains(&s.as_str())) && st.mix_without.is_empty() && !st.backing;
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(ready && !busy && !nothing, egui::Button::new(RichText::new(t("▶ Separar")).strong())).clicked() {
                        go = true;
                    }
                    ui.label(RichText::new(t("Puede tardar varios minutos por canción (más con el modelo afinado o con varias pasadas).")).small().color(dim));
                });
                if busy {
                    ui.label(RichText::new(t("Trabajando… el progreso se ve abajo.")).color(dim));
                }
                if let Some(rs) = &st.results {
                    ui.separator();
                    for (f, r) in rs {
                        let name = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        match r {
                            Ok((dir, files)) => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("✔ {name}")).color(pitchcheck::MATCH_GOOD));
                                    ui.label(RichText::new(tf("{} archivos", &[files.len().to_string()])).color(dim));
                                    if ui.small_button(t("Abrir carpeta")).clicked() {
                                        tools::open_folder(dir);
                                    }
                                });
                            }
                            Err(e) => {
                                ui.label(RichText::new(format!("✖ {name}: {e}")).color(pitchcheck::MATCH_OFF));
                            }
                        }
                    }
                }
            });
        if !open {
            self.stems.show = false;
        }
        if let Some(i) = remove {
            self.stems.files.remove(i);
        }
        if add {
            let mut dlg = rfd::FileDialog::new()
                .set_title(t("Canciones para separar"))
                .add_filter("Audio / vídeo", &["mp3", "ogg", "wav", "flac", "m4a", "aac", "opus", "mp4", "webm", "mkv", "mov", "aiff", "aif"])
                .add_filter("Todos", &["*"]);
            if let Some(d) = &self.project_dir {
                dlg = dlg.set_directory(d);
            }
            if let Some(fs) = dlg.pick_files() {
                for f in fs {
                    if !self.stems.files.contains(&f) {
                        self.stems.files.push(f);
                    }
                }
            }
        }
        if add_project {
            if let Some(p) = project_audio {
                self.stems.files.push(p);
            }
        }
        if pick_dir {
            if let Some(d) = rfd::FileDialog::new().set_title(t("Carpeta para las pistas")).pick_folder() {
                self.stems.out_dir = Some(d);
            }
        }
        if let Some(w) = install {
            self.start_install_extra(w);
        }
        if go {
            self.start_stems();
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
        for l in log.lock().unwrap().iter().rev().take(15) {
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
