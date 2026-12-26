//! Start screen and the step-by-step guide.

use super::*;
use egui::{RichText, Sense};

pub const STEPS: [&str; 5] = ["Audio y voz", "Análisis", "Letra", "Datos", "Guardar"];

impl App {
    pub(super) fn step_done(&self, i: usize) -> bool {
        match i {
            0 => self.audio.is_some(),
            1 => !self.song.notes.is_empty(),
            2 => {
                let n = self.song.notes.len();
                n > 0 && self.song.notes.iter().filter(|x| x.text.trim() != "~" && !x.text.trim().is_empty()).count() * 2 > n
            }
            3 => !self.song.title.trim().is_empty() && !self.song.artist.trim().is_empty(),
            _ => self.txt_path.is_some() && !self.dirty,
        }
    }

    fn step_hint(&self) -> &'static str {
        match self.step {
            0 => t("Abre el audio. Si la canción tiene música, aísla la voz para que la detección sea mucho mejor."),
            1 => t("Pulsa «Analizar audio»: se detectan el ritmo, el comienzo y las notas. Luego revisa las notas en el editor."),
            2 => t("Pega o transcribe la letra, sepárala en sílabas y ponla en las notas."),
            3 => t("Rellena título, artista y, si quieres, portada, fondo y vídeo."),
            _ => t("Guarda el .txt en la carpeta del proyecto. Cópiala a la carpeta de canciones de UltraStar para cantarla."),
        }
    }

    pub(super) fn steps_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("steps").show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("steps", r);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (i, step) in STEPS.iter().enumerate() {
                    let done = self.step_done(i);
                    let active = self.step == i;
                    let mark = if done { "✔" } else { "○" };
                    let text = RichText::new(format!("{mark}  {}. {}", i + 1, t(step))).size(15.0).strong();
                    let text = if active {
                        text.color(egui::Color32::WHITE)
                    } else if done {
                        text.color(RAP)
                    } else {
                        text.color(self.th.dim)
                    };
                    let fill = if active { self.th.accent } else { self.th.extreme };
                    let b = ui.add(egui::Button::new(text).fill(fill).min_size(Vec2::new(150.0, 30.0)).corner_radius(15.0));
                    if i + 1 == STEPS.len() {
                        self.anchor("save", b.rect);
                    }
                    if b.clicked() {
                        self.step = i;
                    }
                    if i + 1 < STEPS.len() {
                        ui.label(RichText::new("›").size(18.0).color(self.th.dim));
                    }
                }
            });
            ui.label(RichText::new(format!("💡 {}", self.step_hint())).color(self.th.dim));
            ui.add_space(2.0);
        });
    }

    pub(super) fn step_nav(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            if self.step > 0 && ui.button(t("« Paso anterior")).clicked() {
                self.step -= 1;
            }
            if self.step + 1 < STEPS.len() {
                let next = tf("Siguiente: {} »", &[t(STEPS[self.step + 1]).to_string()]);
                if ui.add(egui::Button::new(RichText::new(next).strong()).fill(self.th.accent.linear_multiply(0.45))).clicked() {
                    self.step += 1;
                }
            }
        });
    }

    // ------------------------------------------------------------ start screen

    pub(super) fn home(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.th.bg).inner_margin(28.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // --- header: name and what it does, and the karaoke game on the right
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("⭐ UltraStarT").size(32.0).strong().color(self.th.accent));
                        ui.label(RichText::new(t("Crea canciones de karaoke UltraStar a partir de cualquier audio: tonos, ritmo, letra y vídeo.")).size(16.0).color(self.th.dim));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.game_banner(ui);
                    });
                });
                ui.add_space(10.0);
                self.recovery_banner(ui);
                self.update_banner(ui);
                ui.add_space(14.0);

                // --- create a song
                ui.label(RichText::new(t("Crear una canción")).size(20.0).strong());
                ui.add_space(4.0);
                let row = ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Al abrir un audio:")).color(self.th.dim));
                    // 0 = nothing, 1 = only detect the notes, 2 = everything automatically
                    let cur = if self.auto_on_create { 2 } else if self.auto_analyze { 1 } else { 0 };
                    let mut pick = cur;
                    for (v, label, tip) in [
                        (0, t("✋ Nada, lo hago yo"), t("Se abre el editor y tú decides cuándo aislar la voz, analizar o poner la letra")),
                        (1, t("🔍 Solo sacar las notas"), t("Analiza el audio para sacar las notas y el ritmo; lo demás lo haces tú")),
                        (2, t("✨ Todo automático"), t("Aísla la voz, quita coros, saca notas y letra y la coloca. Después solo revisas")),
                    ] {
                        if ui.selectable_label(cur == v, label).on_hover_text(tip).clicked() {
                            pick = v;
                        }
                    }
                    if pick != cur {
                        self.auto_on_create = pick == 2;
                        self.auto_analyze = pick >= 1;
                        self.save_config();
                    }
                    ui.add_space(16.0);
                    if ui.button(t("📖 Manual de uso")).clicked() {
                        self.show_manual = true;
                    }
                });
                self.anchor("home_auto", row.response.rect);
                ui.add_space(10.0);
                let busy = self.busy();
                let card_w = ((ui.available_width() - 3.0 * 32.0 - 2.0 * 12.0) / 3.0).clamp(220.0, 420.0);
                ui.horizontal_top(|ui| {
                    // --- from a file
                    let r = self.card(ui, card_w, "+", t("Nuevo desde un archivo"), t("Elige un MP3, OGG, WAV, FLAC, M4A o un vídeo de tu equipo."), |app, ui| {
                        if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("Elegir archivo…")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                            app.new_project_from_file();
                        }
                    });
                    self.anchor("home_file", r);
                    // --- from YouTube
                    let r = self.card(ui, card_w, "▶", t("Nuevo desde YouTube"), t("Pega el enlace: se descargan el audio y el vídeo por separado, más la portada."), |app, ui| {
                        ui.add(egui::TextEdit::singleline(&mut app.yt_url).hint_text("https://www.youtube.com/watch?v=…").desired_width(f32::INFINITY));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut app.yt_video, t("Vídeo"));
                            ui.checkbox(&mut app.yt_cover, t("Portada"));
                        });
                        if !app.simple {
                            // the formats folded away, with what is chosen in the title
                            let m = &app.media;
                            let mut what = vec![];
                            if app.yt_video {
                                what.push(if m.vbitrate > 0 && m.vcodec != tools::VCodec::Original { format!("{} {}p {}", m.vcodec.label(), m.max_height, video_kbps_name(m.vbitrate)) } else { format!("{} {}p", m.vcodec.label(), m.max_height) });
                            }
                            what.push(if m.abitrate > 0 { format!("{} {} kbps", m.acodec.label(), m.abitrate) } else { m.acodec.label().to_string() });
                            let warn = if app.has_ffmpeg { "" } else { "  ⚠" };
                            egui::CollapsingHeader::new(RichText::new(format!("{}{warn}", tf("Formatos: {}", &[what.join(" · ")]))).small())
                                .id_salt("yt_formats")
                                .default_open(false)
                                .show(ui, |ui| app.media_formats(ui, busy));
                            app.yt_advanced(ui, busy);
                        }
                        if app.has_ytdlp {
                            let ok = app.yt_url.trim().starts_with("http");
                            if ui.add_enabled(!busy && ok, egui::Button::new(RichText::new(t("Descargar y crear proyecto")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                                app.new_project_from_youtube();
                            }
                        } else {
                            ui.label(RichText::new(t("Necesita el programa yt-dlp (unos 35 MB).")).color(crate::theme::warn()));
                            if ui.add_enabled(!busy, egui::Button::new(t("Instalar yt-dlp"))).clicked() {
                                app.start_install_ytdlp();
                            }
                        }
                    });
                    self.anchor("home_yt", r);
                    // --- existing
                    let r = self.card(ui, card_w, "📝", t("Abrir canción existente"), t("Edita un .txt de UltraStar que ya tengas (con su audio y vídeo)."), |app, ui| {
                        if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("Abrir .txt…")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                            app.open_txt_dialog();
                        }
                        if ui.add_enabled(!busy, egui::Button::new(t("Probar con el ejemplo"))).clicked() {
                            app.load_demo();
                            app.screen = Screen::Editor;
                            app.step = 1;
                        }
                        if ui.button(t("📝 Transcribir audio a texto…")).on_hover_text(t("Saca el texto de cualquier audio o vídeo (aislando la voz y con Whisper), sin crear una canción")).clicked() {
                            app.open_transcribe();
                        }
                        if ui.add_enabled(!busy, egui::Button::new(t("🎹 Importar MIDI…"))).on_hover_text(t("Empieza desde la melodía de un archivo MIDI o karaoke .kar")).clicked() {
                            app.open_midi_dialog();
                        }
                    });
                    self.anchor("home_open", r);
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t("💡 La IA ayuda muchísimo, pero no es infalible: prueba y ajusta cada canción antes de compartirla en webs de canciones."))
                        .small()
                        .color(crate::theme::warn()),
                );
                if let Some(j) = &self.job {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(j.label).strong());
                        ui.add(egui::ProgressBar::new(j.progress.get()).desired_width(300.0).show_percentage());
                        if ui.small_button(t("Ver registro")).clicked() {
                            self.show_log = true;
                        }
                    });
                } else if self.status.starts_with("Error") {
                    ui.add_space(10.0);
                    ui.colored_label(crate::theme::warn(), &self.status);
                }
                ui.add_space(22.0);

                // --- recent projects
                if !self.recents.is_empty() {
                    ui.label(RichText::new(t("Proyectos recientes")).size(20.0).strong());
                    ui.add_space(4.0);
                    let mut open = None;
                    let mut remove = None;
                    let recents = self.recents.clone();
                    self.panel(ui, |app, ui| for p in recents {
                        let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!busy, egui::Button::new("✖").small()).on_hover_text(t("Quitar de la lista o borrar…")).clicked() {
                                remove = Some(p.clone());
                            }
                            if ui.add_enabled(!busy, egui::Button::new(RichText::new(format!("🎵 {name}")).size(15.0)).frame(false)).clicked() {
                                open = Some(p.clone());
                            }
                            ui.label(RichText::new(p.parent().map(|d| d.display().to_string()).unwrap_or_default()).small().color(app.th.dim));
                        });
                    });
                    if let Some(p) = open {
                        self.open_txt_path(p);
                    }
                    if let Some(p) = remove {
                        self.libview.ask_remove = Some(library::RemoveAsk { txts: vec![p], from_library: false });
                    }
                    ui.add_space(18.0);
                }

                // --- library
                let lib = ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Biblioteca de canciones")).size(20.0).strong());
                    ui.label(RichText::new(self.library.display().to_string()).color(self.th.dim));
                    ui.add_space(8.0);
                    if ui.button(t("Cambiar carpeta…")).on_hover_text(t("Puedes elegir tu carpeta de canciones de UltraStar para editar las que ya tienes")).clicked() {
                        if let Some(d) = rfd::FileDialog::new().set_directory(&self.library).pick_folder() {
                            self.library = d;
                            self.library_list = None;
                            self.save_config();
                        }
                    }
                    if ui.button(t("↻ Actualizar")).clicked() {
                        self.library_list = None;
                    }
                    if ui.button(t("Abrir carpeta")).clicked() {
                        let _ = std::fs::create_dir_all(&self.library);
                        tools::open_folder(&self.library);
                    }
                });
                self.anchor("home_library", lib.response.rect);
                if self.library_list.is_none() {
                    self.library_list = Some(crate::project::scan_library(&self.library));
                }
                ui.add_space(4.0);
                self.panel(ui, |app, ui| app.library_browser(ui, busy));
            });
        });
    }

    /// Choice of video/audio formats for downloads (converted with ffmpeg).
    /// Cookies (private / restricted videos) and PO Token (when downloads fail).
    fn yt_advanced(&mut self, ui: &mut egui::Ui, busy: bool) {
        let before = self.yt_auth.clone();
        let on = !before.browser.is_empty() || !before.cookies_file.is_empty() || !before.po_token.is_empty();
        let head = format!("{} {}{}", if self.yt_adv { "⏷" } else { "⏵" }, t("Opciones avanzadas (vídeos privados o que fallan)"), if on { " ✔" } else { "" });
        if ui.add(egui::Button::new(RichText::new(head).small()).frame(false)).clicked() {
            self.yt_adv = !self.yt_adv;
        }
        if !self.yt_adv {
            return;
        }
        ui.add_enabled_ui(!busy, |ui| {
            egui::Grid::new("yt_adv").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(t("Cookies"));
                let name = |b: &str| {
                    if b.is_empty() {
                        t("Sin cookies").to_string()
                    } else {
                        let nice = match b {
                            "chrome" => "Google Chrome".to_string(),
                            "edge" => "Microsoft Edge".to_string(),
                            _ => b[..1].to_uppercase() + &b[1..],
                        };
                        tf("Del navegador: {}", &[nice])
                    }
                };
                egui::ComboBox::from_id_salt("yt_browser")
                    .selected_text(name(&self.yt_auth.browser))
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.yt_auth.browser, String::new(), name(""));
                        for b in tools::YT_BROWSERS {
                            ui.selectable_value(&mut self.yt_auth.browser, b.to_string(), name(b));
                        }
                    })
                    .response
                    .on_hover_text(t("Para vídeos privados, con restricción de edad o solo para miembros: yt-dlp usa la sesión de YouTube abierta en ese navegador. Si falla (Chrome en Windows suele bloquearlas), cierra el navegador o usa un archivo cookies.txt."));
                ui.end_row();
                ui.label(t("Archivo cookies.txt"));
                ui.horizontal(|ui| {
                    let shown = if self.yt_auth.cookies_file.is_empty() {
                        t("ninguno").to_string()
                    } else {
                        std::path::Path::new(&self.yt_auth.cookies_file).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
                    };
                    ui.label(RichText::new(shown).color(self.th.dim));
                    if ui
                        .small_button(t("Elegir…"))
                        .on_hover_text(t("Un cookies.txt exportado del navegador (formato Netscape), por ejemplo con una extensión «Get cookies.txt». Si lo eliges, se usa en lugar del navegador."))
                        .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new().add_filter("cookies.txt", &["txt"]).pick_file() {
                            self.yt_auth.cookies_file = p.display().to_string();
                        }
                    }
                    if !self.yt_auth.cookies_file.is_empty() && ui.small_button("✖").on_hover_text(t("No usar este archivo")).clicked() {
                        self.yt_auth.cookies_file = String::new();
                    }
                });
                ui.end_row();
                ui.label("PO Token");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.yt_auth.po_token).password(true).hint_text(t("solo si las descargas fallan")).desired_width(170.0))
                        .on_hover_text(t("Si YouTube devuelve errores 403 o pide demostrar que no eres un robot, pega aquí un PO Token. Puedes pegar solo el código o la forma completa de yt-dlp (por ejemplo web.gvs+CÓDIGO)."));
                    if ui.small_button("?").on_hover_text(t("Cómo conseguir un PO Token (guía de yt-dlp, en inglés)")).clicked() {
                        crate::net::open_url("https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide");
                    }
                });
                ui.end_row();
            });
            ui.label(RichText::new(t("Se guardan solo en este equipo. Las cookies dan acceso a tu cuenta: no compartas el archivo.")).small().color(self.th.dim));
        });
        if self.yt_auth != before {
            self.save_config();
        }
    }

    fn media_formats(&mut self, ui: &mut egui::Ui, busy: bool) {
        let before = (self.media.vcodec, self.media.container, self.media.acodec, self.media.max_height, self.media.abitrate, self.media.vbitrate);
        egui::Grid::new("media_formats").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(t("Formato de vídeo"));
            ui.horizontal(|ui| {
                ui.add_enabled_ui(self.yt_video, |ui| {
                    egui::ComboBox::from_id_salt("vcodec").selected_text(self.media.vcodec.label()).width(170.0).show_ui(ui, |ui| {
                        for v in tools::VCodec::ALL {
                            let missing = self.has_ffmpeg && self.ff_missing.contains(&v);
                            let text = if missing { format!("{}  ⚠", v.label()) } else { v.label().to_string() };
                            ui.selectable_value(&mut self.media.vcodec, v, text).on_hover_text(v.hint());
                        }
                    });
                    egui::ComboBox::from_id_salt("vheight").selected_text(format!("{}p", self.media.max_height)).width(70.0).show_ui(ui, |ui| {
                        for h in tools::HEIGHTS {
                            ui.selectable_value(&mut self.media.max_height, h, format!("{h}p"));
                        }
                    });
                    // the video bitrate (only when it is converted)
                    ui.add_enabled_ui(self.media.vcodec != tools::VCodec::Original, |ui| {
                        egui::ComboBox::from_id_salt("vbitrate").selected_text(video_kbps_name(self.media.vbitrate)).width(90.0).show_ui(ui, |ui| {
                            for k in tools::VIDEO_KBPS {
                                let r = ui.selectable_value(&mut self.media.vbitrate, k, video_kbps_name(k));
                                if k == 0 {
                                    r.on_hover_text(t("Calidad constante: cada escena recibe lo que necesita (recomendado)"));
                                }
                            }
                        })
                        .response
                        .on_hover_text(t("Bitrate del vídeo: más alto = mejor imagen y archivo más grande. Como referencia: 1080p se ve bien con 5–8 Mbps en H.264 y la mitad en HEVC o AV1."));
                    });
                });
            });
            ui.end_row();
            ui.label(t("Contenedor"));
            ui.add_enabled_ui(self.yt_video, |ui| {
                let vc = self.media.vcodec;
                // "Automatic" says which file type it will end up as for the chosen video format
                let name = |c: tools::Container| -> String {
                    if c == tools::Container::Auto && vc != tools::VCodec::Original {
                        format!("{} (.{})", c.label(), vc.ext_in(c))
                    } else {
                        c.label().to_string()
                    }
                };
                egui::ComboBox::from_id_salt("vcont").selected_text(name(self.media.container)).width(170.0).show_ui(ui, |ui| {
                    for c in tools::Container::ALL {
                        ui.selectable_value(&mut self.media.container, c, name(c)).on_hover_text(c.hint());
                    }
                });
            });
            ui.end_row();
            ui.label(t("Formato de audio"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("acodec").selected_text(self.media.acodec.label()).width(170.0).show_ui(ui, |ui| {
                    for a in tools::ACodec::ALL {
                        ui.selectable_value(&mut self.media.acodec, a, a.label()).on_hover_text(a.hint());
                    }
                });
                // the audio bitrate: automatic keeps the best quality for the format
                let name = |k: u32| if k == 0 { t("Auto").to_string() } else { format!("{k} kbps") };
                egui::ComboBox::from_id_salt("abitrate").selected_text(name(self.media.abitrate)).width(90.0).show_ui(ui, |ui| {
                    for k in tools::AUDIO_KBPS {
                        let r = ui.selectable_value(&mut self.media.abitrate, k, name(k));
                        if k == 0 {
                            r.on_hover_text(t("La mejor calidad para el formato; si YouTube ya lo da en ese formato, se guarda sin recomprimir"));
                        }
                    }
                })
                .response
                .on_hover_text(t("Bitrate del audio: más alto = mejor calidad y archivo más grande"));
            });
            ui.end_row();
        });
        // what each chosen format means for UltraStar and for this program
        if self.yt_video {
            ui.label(RichText::new(format!("🎬 {}", self.media.vcodec.hint())).color(self.th.dim));
            if self.media.container != tools::Container::Auto {
                ui.label(RichText::new(format!("📦 {}", self.media.container.hint())).color(self.th.dim));
            }
        }
        ui.label(RichText::new(format!("🎵 {}", self.media.acodec.hint())).color(self.th.dim));
        if self.yt_video {
            ui.label(RichText::new(t("En este programa, los vídeos (vista previa y Modo Juego) siempre se ven con ffmpeg, sea cual sea el formato.")).small().color(self.th.dim));
        }
        if !self.has_ffmpeg {
            ui.label(RichText::new(t("Para convertir a estos formatos hace falta ffmpeg (unos 80 MB).")).color(crate::theme::warn()));
            if ui.add_enabled(!busy, egui::Button::new(t("Instalar ffmpeg"))).clicked() {
                self.start_install_ffmpeg();
            }
        } else if self.yt_video && self.ff_missing.contains(&self.media.vcodec) {
            ui.label(RichText::new(tf("Tu ffmpeg no puede crear vídeo {}. Pulsa «Instalar ffmpeg completo».", &[self.media.vcodec.label().to_string()])).color(crate::theme::warn()));
            if ui.add_enabled(!busy, egui::Button::new(t("Instalar ffmpeg completo"))).clicked() {
                self.start_install_ffmpeg();
            }
        }
        if self.yt_video && self.media.container == tools::Container::Webm && !matches!(self.media.vcodec, tools::VCodec::Vp9 | tools::VCodec::Av1 | tools::VCodec::Original) {
            ui.label(RichText::new(t("Solo admite VP9 y AV1; con otros formatos se usa MKV.")).color(crate::theme::warn()));
        }
        if before != (self.media.vcodec, self.media.container, self.media.acodec, self.media.max_height, self.media.abitrate, self.media.vbitrate) {
            self.save_config();
        }
    }

    /// The «Modo Juego» box at the top right of the start screen.
    fn game_banner(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(self.th.accent.linear_multiply(0.12))
            .stroke(egui::Stroke::new(1.0_f32, self.th.accent.linear_multiply(0.5)))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new(t("🎮 Modo Juego")).size(18.0).strong()).fill(self.th.accent.linear_multiply(0.6)).min_size(Vec2::new(150.0, 40.0)))
                        .on_hover_text(t("Solo cantar: elige canciones de tu biblioteca y jugadores, y a pantalla completa"))
                        .clicked()
                    {
                        self.open_game();
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t("¿Solo quieres cantar?")).strong());
                        ui.label(RichText::new(t("Karaoke con hasta 6 micrófonos y puntuación.")).small().color(self.th.dim));
                    });
                });
            });
    }

    /// A plain framed box for a section of the start screen.
    fn panel(&mut self, ui: &mut egui::Ui, body: impl FnOnce(&mut App, &mut egui::Ui)) {
        egui::Frame::new()
            .fill(self.th.panel)
            .stroke(egui::Stroke::new(1.0_f32, self.th.grid[1]))
            .corner_radius(12.0)
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(self, ui);
            });
    }

    fn card(&mut self, ui: &mut egui::Ui, w: f32, icon: &str, title: &str, desc: &str, body: impl FnOnce(&mut App, &mut egui::Ui)) -> egui::Rect {
        egui::Frame::new()
            .fill(self.th.panel)
            .stroke(egui::Stroke::new(1.0_f32, self.th.grid[1]))
            .corner_radius(12.0)
            .inner_margin(16.0)
            .show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(w);
                ui.set_min_height(210.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 20.0, self.th.accent.linear_multiply(0.35));
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(20.0), egui::Color32::WHITE);
                    ui.label(RichText::new(title).size(18.0).strong());
                });
                ui.add_space(4.0);
                ui.label(RichText::new(desc).color(self.th.dim));
                ui.add_space(8.0);
                body(self, ui);
            }))
            .response
            .rect
    }
}

/// «Auto» or «5 Mbps», «2.5 Mbps», «800 kbps».
fn video_kbps_name(k: u32) -> String {
    match k {
        0 => t("Auto").to_string(),
        k if k >= 1000 && k % 1000 == 0 => format!("{} Mbps", k / 1000),
        k if k >= 1000 => format!("{:.1} Mbps", k as f32 / 1000.0),
        k => format!("{k} kbps"),
    }
}
