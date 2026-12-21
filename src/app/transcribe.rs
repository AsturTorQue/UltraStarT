//! Stand-alone tool: turn any audio or video into text (isolate the voice with Demucs,
//! then Whisper / WhisperX), without making an UltraStar song.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

#[derive(Default)]
pub(super) struct TranscribeState {
    pub show: bool,
    pub file: Option<PathBuf>,
    pub isolate: bool,
    /// "" = detect automatically
    pub lang: String,
    pub timed: bool,
    pub text: String,
    pub lines: Vec<String>,
    pub words: Vec<Word>,
    pub done: bool,
}

const LANGS: [&str; 9] = ["Spanish", "English", "Portuguese", "French", "German", "Italian", "Catalan", "Japanese", "Korean"];

/// Lines with their start and end times, built from the timed words.
pub(super) fn timed_lines(words: &[Word]) -> Vec<(f64, f64, String)> {
    let mut out = vec![];
    let mut cur: Vec<&Word> = vec![];
    for (k, w) in words.iter().enumerate() {
        cur.push(w);
        // a new line where Whisper ended one, or after a long pause
        let pause = words.get(k + 1).map(|n| n.start - w.end > 1.5).unwrap_or(true);
        if w.line_end || pause || cur.len() >= 14 {
            let text = cur.iter().map(|w| w.text.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
            if !text.is_empty() {
                out.push((cur[0].start, cur.last().unwrap().end, text));
            }
            cur.clear();
        }
    }
    out
}

fn clock(s: f64) -> String {
    let s = s.max(0.0);
    format!("{:02}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32)
}

pub(super) fn to_srt(lines: &[(f64, f64, String)]) -> String {
    let ts = |s: f64| {
        let ms = (s.max(0.0) * 1000.0).round() as u64;
        format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
    };
    lines.iter().enumerate().map(|(i, (a, b, t))| format!("{}\n{} --> {}\n{}\n", i + 1, ts(*a), ts(b.max(a + 0.3)), t)).collect::<Vec<_>>().join("\n")
}

pub(super) fn to_lrc(lines: &[(f64, f64, String)]) -> String {
    lines
        .iter()
        .map(|(a, _, t)| {
            let cs = (a.max(0.0) * 100.0).round() as u64;
            format!("[{:02}:{:02}.{:02}]{}", cs / 6000, cs / 100 % 60, cs % 100, t)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl App {
    pub(super) fn open_transcribe(&mut self) {
        let st = &mut self.transcribe;
        st.show = true;
        if st.file.is_none() {
            st.file = self.audio.as_ref().and_then(|a| a.path.clone());
        }
        if !st.done && st.lang.is_empty() {
            st.isolate = self.has_demucs;
        }
    }

    fn start_transcribe_file(&mut self) {
        let Some(file) = self.transcribe.file.clone() else { return };
        let isolate = self.transcribe.isolate && self.has_demucs;
        let model = self.whisper_model.clone();
        let demucs_model = self.demucs_model.clone();
        let lang = self.transcribe.lang.clone();
        let x = self.has_whisperx && (self.use_whisperx || !self.has_whisper);
        let log = self.tool_log.clone();
        let label = if isolate { t("Aislando la voz y transcribiendo") } else { t("Transcribiendo el audio") };
        self.spawn_job(label, move |p| {
            let r = (|| {
                let src = if isolate {
                    // Demucs reads WAV best: decode first (this also accepts videos)
                    let a = audio::load_audio(&file)?;
                    let wav = std::env::temp_dir().join("ultrastart_transcribir.wav");
                    let ch = a.channels.len().clamp(1, 2);
                    let n = a.channels.iter().map(|c| c.len()).min().unwrap_or(0);
                    let inter: Vec<f32> = (0..n).flat_map(|i| (0..ch).map(move |c| (i, c))).map(|(i, c)| a.channels[c][i]).collect();
                    audio::write_wav_ch(&wav, &inter, a.sr, ch as u16).map_err(|e| e.to_string())?;
                    tools::demucs(&wav, &demucs_model, &log, p)?.0
                } else {
                    file.clone()
                };
                p.set(0.0);
                tools::whisper(&src, &model, &lang, x, &log, p)
            })();
            JobMsg::Transcript(r)
        });
    }

    pub(super) fn transcript_done(&mut self, r: Result<(Vec<String>, Vec<Word>), String>) {
        match r {
            Ok((lines, words)) => {
                let st = &mut self.transcribe;
                st.lines = lines;
                st.words = words;
                st.done = true;
                st.show = true;
                self.refresh_transcript_text();
                self.status = t("Transcripción terminada").into();
            }
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
                self.show_log = true;
            }
        }
    }

    pub(super) fn refresh_transcript_text(&mut self) {
        let st = &mut self.transcribe;
        let timed = timed_lines(&st.words);
        st.text = if st.timed && !timed.is_empty() {
            timed.iter().map(|(a, _, l)| format!("[{}] {}", clock(*a), l)).collect::<Vec<_>>().join("\n")
        } else if !st.lines.is_empty() {
            st.lines.join("\n")
        } else {
            timed.iter().map(|x| x.2.clone()).collect::<Vec<_>>().join("\n")
        };
    }

    fn save_transcript(&mut self, ext: &str) {
        let st = &self.transcribe;
        let content = match ext {
            "srt" => to_srt(&timed_lines(&st.words)),
            "lrc" => to_lrc(&timed_lines(&st.words)),
            _ => st.text.clone(),
        };
        let stem = st.file.as_ref().and_then(|f| f.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| t("transcripción").to_string());
        let mut dlg = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{stem}.{ext}"));
        if let Some(d) = st.file.as_ref().and_then(|f| f.parent()) {
            dlg = dlg.set_directory(d);
        }
        if let Some(p) = dlg.save_file() {
            match std::fs::write(&p, content) {
                Ok(()) => self.status = tf("Guardado: {}", &[p.display().to_string()]),
                Err(e) => self.status = tf("Error: {}", &[e.to_string()]),
            }
        }
    }

    pub(super) fn transcribe_window(&mut self, ctx: &egui::Context) {
        let mut open = self.transcribe.show;
        let busy = self.busy();
        let dim = self.th.dim;
        let mut start = false;
        let mut save: Option<&str> = None;
        let mut refresh = false;
        let mut use_lyrics = false;
        let mut copy = false;
        egui::Window::new(t("📝 Transcribir audio a texto")).open(&mut open).default_width(560.0).default_height(520.0).show(ctx, |ui| {
            ui.label(RichText::new(t("Saca la letra o lo que se dice en cualquier audio o vídeo, sin crear una canción. Primero aísla la voz (si tienes Demucs) y luego la reconoce con Whisper.")).color(dim));
            ui.add_space(4.0);
            egui::Grid::new("tr_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(t("Archivo"));
                ui.horizontal(|ui| {
                    let name = self.transcribe.file.as_ref().and_then(|f| f.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| t("ninguno").to_string());
                    ui.label(RichText::new(name).strong());
                    if ui.add_enabled(!busy, egui::Button::new(t("Elegir audio o vídeo…"))).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter(t("Audio y vídeo"), &["mp3", "wav", "ogg", "opus", "m4a", "aac", "flac", "webm", "mp4", "mkv", "mov", "avi"])
                            .pick_file()
                        {
                            self.transcribe.file = Some(p);
                        }
                    }
                });
                ui.end_row();
                ui.label(t("Voz"));
                ui.add_enabled_ui(self.has_demucs, |ui| {
                    ui.checkbox(&mut self.transcribe.isolate, t("Aislar la voz antes (Demucs)"))
                        .on_hover_text(t("Quita la música antes de reconocer el texto: mucho mejor con canciones. Para voz hablada sin música no hace falta."));
                });
                ui.end_row();
                if !self.has_demucs {
                    ui.label("");
                    ui.label(RichText::new(t("Sin Demucs se transcribe con la música (instálalo en Herramientas de IA para mejores resultados).")).small().color(crate::theme::warn()));
                    ui.end_row();
                }
                ui.label(t("Modelo"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("tr_model").selected_text(self.whisper_model.clone()).show_ui(ui, |ui| {
                        for m in ["tiny", "base", "small", "medium", "large-v3", "turbo"] {
                            ui.selectable_value(&mut self.whisper_model, m.to_string(), m);
                        }
                    });
                    if self.has_whisperx {
                        ui.checkbox(&mut self.use_whisperx, "WhisperX");
                    }
                });
                ui.end_row();
                ui.label(t("Idioma"));
                let lname = |l: &str| {
                    t(match l {
                        "" => "Detectar automáticamente",
                        "Spanish" => "Español",
                        "English" => "Inglés",
                        "Portuguese" => "Portugués",
                        "French" => "Francés",
                        "German" => "Alemán",
                        "Italian" => "Italiano",
                        "Catalan" => "Catalán",
                        "Japanese" => "Japonés",
                        _ => "Coreano",
                    })
                    .to_string()
                };
                egui::ComboBox::from_id_salt("tr_lang").selected_text(lname(&self.transcribe.lang)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.transcribe.lang, String::new(), lname(""));
                    for l in LANGS {
                        ui.selectable_value(&mut self.transcribe.lang, l.to_string(), lname(l));
                    }
                });
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let can = self.transcribe.file.is_some() && self.can_transcribe() && !busy;
                if ui.add_enabled(can, egui::Button::new(RichText::new(t("Transcribir")).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                    start = true;
                }
                if !self.can_transcribe() {
                    ui.label(RichText::new(t("Necesita Whisper o WhisperX (menú Herramientas → Herramientas de IA).")).color(crate::theme::warn()));
                } else if busy {
                    ui.label(RichText::new(t("Trabajando… (mira la barra de abajo)")).color(dim));
                }
            });
            if !self.transcribe.done {
                return;
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("Resultado")).strong());
                if !self.transcribe.words.is_empty() && ui.checkbox(&mut self.transcribe.timed, t("Con tiempos")).changed() {
                    refresh = true;
                }
            });
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.transcribe.text).desired_width(f32::INFINITY).desired_rows(12));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(t("Copiar")).clicked() {
                    copy = true;
                }
                if ui.button(t("Guardar .txt…")).clicked() {
                    save = Some("txt");
                }
                let has_times = !self.transcribe.words.is_empty();
                if ui.add_enabled(has_times, egui::Button::new(t("Guardar subtítulos .srt…"))).clicked() {
                    save = Some("srt");
                }
                if ui.add_enabled(has_times, egui::Button::new(t("Guardar letra sincronizada .lrc…"))).clicked() {
                    save = Some("lrc");
                }
                if ui.button(t("Usar como letra de la canción")).on_hover_text(t("Pone este texto en el paso 3 (Letra) de la canción abierta")).clicked() {
                    use_lyrics = true;
                }
            });
        });
        self.transcribe.show = open;
        if refresh {
            self.refresh_transcript_text();
        }
        if copy {
            ctx.copy_text(self.transcribe.text.clone());
            self.status = t("Texto copiado").into();
        }
        if let Some(ext) = save {
            self.save_transcript(ext);
        }
        if use_lyrics {
            // without the [00:00] times
            let plain: Vec<String> = self
                .transcribe
                .text
                .lines()
                .map(|l| if l.starts_with('[') { l.split_once("] ").map(|x| x.1).unwrap_or(l).to_string() } else { l.to_string() })
                .collect();
            self.lyrics = plain.join("\n");
            self.status = t("Texto puesto como letra (paso 3)").into();
        }
        if start {
            self.save_config();
            self.start_transcribe_file();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_lines_subtitles_and_lrc_from_words() {
        let w = |text: &str, start: f64, end: f64, line_end: bool| Word { text: text.into(), start, end, line_end };
        let words = vec![w("Hola", 1.0, 1.4, false), w("mundo", 1.5, 2.0, true), w("otra", 5.0, 5.3, false), w("vez", 5.4, 6.0, false)];
        let l = timed_lines(&words);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].2, "Hola mundo");
        assert_eq!(l[1].2, "otra vez");
        let srt = to_srt(&l);
        assert!(srt.starts_with("1\n00:00:01,000 --> 00:00:02,000\nHola mundo\n"));
        assert_eq!(to_lrc(&l), "[00:01.00]Hola mundo\n[00:05.00]otra vez");
    }
}
