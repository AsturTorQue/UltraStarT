//! «Instrumentos fantasma»: the song split into its instruments (Demucs, 6 tracks) and the tone
//! of each one drawn faintly over the map, each in its own colour. If part of the voice was taken
//! for an instrument (a choir in «other», a voice doubled by a guitar…), it shows up there, and
//! that track can be used as the voice. Nothing in the song changes.

use super::*;
use egui::{Rect, RichText, Sense};

/// The tracks Demucs gives that have a tone: (name it gives, label, colour, lowest and highest MIDI).
pub(super) const STEMS: [(&str, &str, [u8; 3], f32, f32); 5] = [
    ("vocals", "Voz (según el separador)", [235, 235, 235], 40.0, 90.0),
    ("other", "Otros (coros, cuerdas, sintes…)", [245, 120, 205], 36.0, 96.0),
    ("guitar", "Guitarra", [110, 215, 120], 36.0, 92.0),
    ("piano", "Piano", [90, 205, 235], 30.0, 96.0),
    ("bass", "Bajo", [170, 130, 255], 24.0, 62.0),
];

pub(super) struct InstTrack {
    pub name: String,
    pub track: analysis::PitchTrack,
    pub visible: bool,
    pub file: PathBuf,
}

/// The instruments of one audio and how they are shown.
pub(super) struct InstGhosts {
    /// which audio they come from (its pointer, like the voice pitch)
    pub key: usize,
    pub tracks: Vec<InstTrack>,
    pub show: bool,
    /// 0.1..1
    pub opacity: f32,
}

pub(super) fn color_of(name: &str) -> Color32 {
    let c = STEMS.iter().find(|s| s.0 == name).map(|s| s.2).unwrap_or([200, 200, 200]);
    Color32::from_rgb(c[0], c[1], c[2])
}

fn label_of(name: &str) -> &'static str {
    STEMS.iter().find(|s| s.0 == name).map(|s| s.1).unwrap_or("Otros (coros, cuerdas, sintes…)")
}

/// Frames too quiet in their own track are left out: what is left in a track from the others
/// (or the hiss) would draw lines where that instrument doesn't play.
fn drop_quiet(track: &mut analysis::PitchTrack) {
    let loud = track.db.iter().copied().fold(f32::MIN, f32::max);
    for (m, &d) in track.midi.iter_mut().zip(&track.db) {
        if d < -50.0 || d < loud - 30.0 {
            *m = f32::NAN;
        }
    }
}

/// The audio split by Demucs (6 tracks), and the tone of each track that has one:
/// (track, tone, file).
pub(super) fn separate_tracks(a: &AudioData, s: &analysis::AnalysisSettings, log: &tools::Log, p: &analysis::Progress) -> Result<Vec<(String, analysis::PitchTrack, PathBuf)>, String> {
    let path = match a.path.clone() {
        Some(p) => p,
        None => {
            let p = std::env::temp_dir().join("ultrastart_instrumentos_mezcla.wav");
            audio::write_wav(&p, &a.mono, a.sr).map_err(|e| e.to_string())?;
            p
        }
    };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let out = std::env::temp_dir().join(format!("ultrastart_instrumentos_{}_{stamp}", std::process::id()));
    let opts = tools::DemucsOpts { two_stems: None, shifts: 1, overlap: 0.25, device: String::new(), jobs: 1, clip: "rescale".into() };
    let stems = tools::demucs_stems(&path, "htdemucs_6s", &opts, &out, log, Some((p, 0.02, 0.75)))?;
    let mut v = vec![];
    for (k, (name, _, _, lo, hi)) in STEMS.iter().enumerate() {
        let Some((_, file)) = stems.iter().find(|(n, _)| n == name) else { continue };
        p.set(0.75 + 0.24 * k as f32 / STEMS.len() as f32);
        tools::push_log(log, &tf("Escuchando el tono de: {}", &[t(label_of(name)).to_string()]));
        let au = audio::load_audio(file)?;
        let mut s2 = s.clone();
        s2.vocal_focus = false;
        s2.min_midi = *lo;
        s2.max_midi = *hi;
        let mut track = analysis::voice_track(&au.channels, au.sr, &s2, &analysis::Progress::new());
        drop_quiet(&mut track);
        v.push((name.to_string(), track, file.clone()));
    }
    if v.is_empty() {
        return Err(t("Demucs no dio ninguna pista de instrumentos").to_string());
    }
    Ok(v)
}

impl App {
    fn inst_key(&self) -> usize {
        self.audio.as_ref().map(|a| Arc::as_ptr(a) as usize).unwrap_or(0)
    }

    /// The instruments of the audio open now, if they have been separated.
    pub(super) fn inst_ghosts_here(&self) -> Option<&InstGhosts> {
        self.inst_ghosts.as_ref().filter(|g| g.key != 0 && g.key == self.inst_key())
    }

    pub(super) fn start_inst_ghosts(&mut self) {
        if self.busy() {
            self.status = t("Espera a que termine la tarea en curso").into();
            return;
        }
        let Some(a) = self.audio.clone() else {
            self.status = t("Primero abre un audio").into();
            return;
        };
        let key = self.inst_key();
        let log = self.tool_log.clone();
        let s = self.settings.clone();
        self.spawn_job(t("Separando los instrumentos (Demucs, 6 pistas)"), move |p| {
            let r = separate_tracks(&a, &s, &log, p);
            JobMsg::InstGhosts(key, r)
        });
    }

    pub(super) fn inst_ghosts_done(&mut self, key: usize, r: Result<Vec<(String, analysis::PitchTrack, PathBuf)>, String>) {
        match r {
            Ok(v) => {
                let n = v.len();
                self.inst_ghosts = Some(InstGhosts {
                    key,
                    // the voice is already drawn (orange): its copy from the separator starts hidden
                    tracks: v.into_iter().map(|(name, track, file)| InstTrack { visible: name != "vocals", name, track, file }).collect(),
                    show: true,
                    opacity: 0.6,
                });
                self.status = tf("{} pistas separadas: su tono se ve en el mapa como líneas de colores tenues", &[n.to_string()]);
            }
            Err(e) => self.status = tf("No se pudieron separar los instrumentos: {}", &[e]),
        }
    }

    /// In «Aislar la voz»: separate the instruments and choose which ones are seen.
    pub(super) fn inst_ghosts_ui(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.separator();
        ui.label(RichText::new(t("👻 Instrumentos fantasma")).strong());
        ui.add(egui::Label::new(RichText::new(t("Separa la canción en voz, bajo, guitarra, piano, batería y resto, y pinta el tono de cada uno en el mapa con líneas tenues. Sirve para ver si parte de la voz (coros, una segunda voz…) se fue a un instrumento. No cambia nada de la canción.")).small().color(dim)).wrap());
        if !self.has_demucs {
            ui.label(RichText::new(t("Necesita Demucs (herramientas de IA).")).small().color(crate::theme::warn()));
        }
        let can = self.audio.is_some() && !self.busy() && self.has_demucs;
        let have = self.inst_ghosts_here().is_some();
        let label = if have { t("↻ Separar los instrumentos otra vez") } else { t("👻 Separar instrumentos y verlos en el mapa") };
        if ui.add_enabled(can, egui::Button::new(label)).on_hover_text(t("Usa el modelo de Demucs de 6 pistas; la primera vez lo descarga y tarda unos minutos")).clicked() {
            self.start_inst_ghosts();
        }
        if !have {
            return;
        }
        let mut use_as_voice: Option<PathBuf> = None;
        let mut remove = false;
        if let Some(g) = self.inst_ghosts.as_mut() {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut g.show, t("Verlos en el mapa"));
                ui.add(egui::Slider::new(&mut g.opacity, 0.1..=1.0).show_value(false).text(t("Intensidad")));
                if ui.small_button(t("Quitar")).clicked() {
                    remove = true;
                }
            });
            for tr in &mut g.tracks {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 4.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, color_of(&tr.name));
                    ui.checkbox(&mut tr.visible, t(label_of(&tr.name)));
                    if ui.small_button(t("🎤 Usar como voz")).on_hover_text(t("Esta pista pasa a ser la voz aislada: se usa al analizar, para colorear las notas y para escucharla sola")).clicked() {
                        use_as_voice = Some(tr.file.clone());
                    }
                });
            }
        }
        if remove {
            self.inst_ghosts = None;
        }
        if let Some(f) = use_as_voice {
            if !self.busy() {
                self.spawn_job(t("Cargando pista de voz"), move |_| JobMsg::Vocal(audio::load_audio(&f)));
            }
        }
    }

    /// The legend of the map: the instruments being shown.
    pub(super) fn inst_ghosts_legend(&self, ui: &mut egui::Ui) {
        let Some(g) = self.inst_ghosts_here().filter(|g| g.show) else { return };
        for tr in g.tracks.iter().filter(|t| t.visible) {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 10.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::new(18.0, 3.0)), 1.0, color_of(&tr.name));
                ui.label(tf("Fantasma: {}", &[t(label_of(&tr.name)).to_string()]));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_frames_are_left_out() {
        let mut tr = analysis::PitchTrack { midi: vec![60.0, 61.0, 62.0, 63.0], conf: vec![1.0; 4], db: vec![-10.0, -55.0, -45.0, -20.0] };
        drop_quiet(&mut tr);
        assert!(!tr.midi[0].is_nan() && tr.midi[1].is_nan() && tr.midi[2].is_nan() && !tr.midi[3].is_nan());
        // every stem has a label and a colour
        for s in STEMS {
            assert_eq!(label_of(s.0), s.1);
        }
    }
}
