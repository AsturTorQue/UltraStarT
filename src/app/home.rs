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
                    if b.clicked() {
                        self.step = i;
                        self.fold_panel(foldpanels::Side::Left, false);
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
        let (back, on) = (self.step > 0, self.step + 1 < STEPS.len());
        ui.horizontal(|ui| {
            // both in the same place in every step
            let w = if back && on { ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor() } else { ui.available_width() };
            let size = Vec2::new(w, 30.0);
            let step = self.step;
            if back && ui.add_sized(size, egui::Button::new(t("« Paso anterior")).truncate()).clicked() {
                self.step = step - 1;
            }
            if on {
                let next = tf("Siguiente: {} »", &[t(STEPS[step + 1]).to_string()]);
                if ui.add_sized(size, egui::Button::new(RichText::new(next).strong()).fill(self.th.accent.gamma_multiply(0.22)).stroke(egui::Stroke::new(1.0_f32, self.th.accent.gamma_multiply(0.7))).truncate()).clicked() {
                    self.step = step + 1;
                }
            }
        });
    }

    // ------------------------------------------------------------ start screen

    pub(super) fn home(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(self.th.bg).inner_margin(28.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // --- header: name and what it does, and the karaoke game on the right
                // (below it, in a window where both don't fit side by side)
                let about = t("Crea canciones de karaoke UltraStar a partir de cualquier audio: tonos, ritmo, letra y vídeo.");
                let about_w = ui.fonts(|f| f.layout_no_wrap(about.to_string(), egui::FontId::proportional(16.0), self.th.dim).size().x);
                let beside = ui.available_width() > about_w + 460.0;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("⭐ UltraStarT").size(32.0).strong().color(self.th.accent));
                        ui.label(RichText::new(about).size(16.0).color(self.th.dim));
                    });
                    if beside {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.game_banner_lit(ui));
                    }
                });
                if !beside {
                    ui.add_space(8.0);
                    self.game_banner_lit(ui);
                }
                ui.add_space(10.0);
                self.recovery_banner(ui);
                self.update_banner(ui);
                ui.add_space(14.0);

                // --- create a song
                ui.label(RichText::new(t("Crear una canción")).size(20.0).strong());
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let mut all = ui.label(RichText::new(t("Al abrir un audio:")).color(self.th.dim)).rect;
                    // 0 = nothing, 1 = only detect the notes, 2 = everything automatically
                    let cur = if self.auto_on_create { 2 } else if self.auto_analyze { 1 } else { 0 };
                    let mut pick = cur;
                    for (v, label, tip) in [
                        (0, t("✋ Nada, lo hago yo"), t("Se abre el editor y tú decides cuándo aislar la voz, analizar o poner la letra")),
                        (1, t("🔍 Solo sacar las notas"), t("Analiza el audio para sacar las notas y el ritmo; lo demás lo haces tú")),
                        (2, t("✨ Todo automático"), t("Aísla la voz, quita coros, saca notas y letra y la coloca. Después solo revisas")),
                    ] {
                        let r = ui.selectable_label(cur == v, label).on_hover_text(tip);
                        all = all.union(r.rect);
                        if r.clicked() {
                            pick = v;
                        }
                    }
                    self.anchor_in_view(ui, "home_auto", all);
                    if pick != cur {
                        self.auto_on_create = pick == 2;
                        self.auto_analyze = pick >= 1;
                        self.save_config();
                    }
                    ui.add_space(16.0);
                    if ui.button(t("📖 Manual de uso")).clicked() {
                        self.open_manual();
                    }
                });
                ui.add_space(10.0);
                let busy = self.busy();
                let card_w = ((ui.available_width() - 3.0 * 32.0 - 2.0 * 12.0) / 3.0).clamp(220.0, 420.0);
                ui.horizontal_top(|ui| {
                    // --- from a file
                    let r = self.card(ui, card_w, "+", t("Nuevo desde un archivo"), t("Elige un MP3, OGG, OPUS, WAV, FLAC, M4A o un vídeo de tu equipo."), |app, ui| {
                        if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("Elegir archivo…")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                            app.new_project_from_file();
                        }
                    });
                    self.anchor_in_view(ui, "home_file", r);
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
                                .show(ui, |ui| app.media_formats(ui));
                            app.yt_advanced(ui, busy);
                        }
                        if app.has_ytdlp {
                            let ok = app.yt_url.trim().starts_with("http");
                            if ui.add_enabled(!busy && ok, egui::Button::new(RichText::new(t("Descargar y crear proyecto")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                                app.leave_song(safety::Leave::NewFromYoutube);
                            }
                        } else {
                            ui.label(RichText::new(t("Necesita el programa yt-dlp (unos 35 MB).")).color(crate::theme::warn()));
                            if ui.add_enabled(!app.installing("yt-dlp"), egui::Button::new(t("Instalar yt-dlp"))).clicked() {
                                app.start_install_extra("yt-dlp");
                            }
                        }
                    });
                    self.anchor_in_view(ui, "home_yt", r);
                    // --- existing
                    let r = self.card(ui, card_w, "📝", t("Abrir canción existente"), t("Edita un .txt de UltraStar que ya tengas (con su audio y vídeo)."), |app, ui| {
                        if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("Abrir .txt…")).strong()).fill(app.th.accent.linear_multiply(0.5))).clicked() {
                            app.open_txt_dialog();
                        }
                        if ui.add_enabled(!busy, egui::Button::new(t("Probar con el ejemplo"))).clicked() {
                            app.leave_song(safety::Leave::Demo);
                        }
                        if ui.button(t("📝 Transcribir audio a texto…")).on_hover_text(t("Saca el texto de cualquier audio o vídeo (aislando la voz y con Whisper), sin crear una canción")).clicked() {
                            app.open_transcribe();
                        }
                        if ui.add_enabled(!busy, egui::Button::new(t("🎹 Importar MIDI…"))).on_hover_text(t("Empieza desde la melodía de un archivo MIDI o karaoke .kar")).clicked() {
                            app.open_midi_dialog();
                        }
                    });
                    self.anchor_in_view(ui, "home_open", r);
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(t("💡 La IA ayuda muchísimo, pero no es infalible: prueba y ajusta cada canción antes de compartirla en webs de canciones."))
                        .small()
                        .color(crate::theme::warn()),
                );
                let mut see_log = false;
                if let Some(j) = &self.job {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(j.label).strong());
                        ui.add(egui::ProgressBar::new(j.progress.get()).desired_width(300.0).show_percentage());
                        if ui.small_button(t("Ver registro")).clicked() {
                            see_log = true;
                        }
                    });
                } else if self.status.starts_with("Error") {
                    ui.add_space(10.0);
                    ui.colored_label(crate::theme::warn(), &self.status);
                }
                if see_log {
                    self.open_log();
                }
                ui.add_space(22.0);

                // --- recent projects
                if !self.recents.is_empty() {
                    self.recents_ui(ui, busy);
                    ui.add_space(20.0);
                }

                // --- library
                if self.library_list.is_none() {
                    self.library_list = Some(crate::project::scan_library(&self.library));
                }
                let lib = ui.horizontal(|ui| self.library_header(ui));
                ui.add_space(4.0);
                self.panel(ui, |app, ui| app.library_browser(ui, busy));
                // (its first songs are enough for the tour)
                let mut r = lib.response.rect.union(ui.min_rect().with_min_y(lib.response.rect.min.y));
                r.max.y = r.max.y.min(r.min.y + 260.0);
                self.anchor_in_view(ui, "home_library", r);
            });
        });
    }

    /// «Proyectos recientes»: one tile per project, in two rows at most until they are all asked for.
    fn recents_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        const GAP: f32 = 10.0;
        let recents = self.recents.clone();
        let full = ui.available_width();
        let cols = (((full + GAP) / (250.0 + GAP)) as usize).clamp(1, 4);
        let fit = cols * 2;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Proyectos recientes")).size(20.0).strong());
            if recents.len() > fit {
                let label = if self.libview.all_recents { t("Ver menos").to_string() } else { tf("Ver todos ({})", &[recents.len().to_string()]) };
                if ui.add(egui::Button::new(RichText::new(label).color(self.th.accent)).frame(false)).clicked() {
                    self.libview.all_recents = !self.libview.all_recents;
                }
            }
        });
        ui.add_space(4.0);
        let n = if self.libview.all_recents { recents.len() } else { recents.len().min(fit) };
        let size = Vec2::new(((full - GAP * (cols - 1) as f32) / cols as f32).floor(), 50.0);
        let (mut open, mut remove) = (None, None);
        for row in recents[..n].chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for p in row {
                    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
                    let over = ui.rect_contains_pointer(r);
                    let fill = if over && !busy { self.th.accent.linear_multiply(0.18) } else { self.th.panel };
                    let edge = if resp.has_focus() || (over && !busy) { self.th.accent } else { self.th.grid[1] };
                    ui.painter().rect(r, 10.0, fill, egui::Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
                    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let (artist, title) = name.split_once(" - ").unwrap_or(("", &name));
                    let w = size.x - 24.0 - if over { 24.0 } else { 0.0 };
                    let line = |txt: RichText| egui::WidgetText::from(txt).into_galley(ui, Some(egui::TextWrapMode::Truncate), w, egui::TextStyle::Body);
                    let big = line(RichText::new(title.trim()).size(15.0).strong().color(self.th.text));
                    if artist.trim().is_empty() {
                        ui.painter().galley(egui::pos2(r.min.x + 12.0, r.center().y - big.size().y / 2.0), big, self.th.text);
                    } else {
                        let small = line(RichText::new(artist.trim()).size(12.5).color(self.th.dim));
                        ui.painter().galley(r.min + Vec2::new(12.0, 6.0), big, self.th.text);
                        ui.painter().galley(r.min + Vec2::new(12.0, 28.0), small, self.th.dim);
                    }
                    // the ✖ only shows on the one being pointed at
                    if over && !busy {
                        let x = egui::Rect::from_center_size(egui::pos2(r.max.x - 18.0, r.center().y), Vec2::splat(22.0));
                        if ui.put(x, egui::Button::new("✖").small().frame(false)).on_hover_text(t("Quitar de la lista o borrar…")).clicked() {
                            remove = Some(p.clone());
                        }
                    }
                    let tip = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    if resp.on_hover_text(tip).clicked() && !busy && remove.is_none() {
                        open = Some(p.clone());
                    }
                }
            });
            ui.add_space(GAP - ui.spacing().item_spacing.y);
        }
        if let Some(p) = remove {
            self.libview.ask_remove = Some(library::RemoveAsk { txts: vec![p], from_library: false });
        } else if let Some(p) = open {
            self.leave_song(safety::Leave::Open(p));
        }
    }

    /// The library's title, how many songs there are and, in a menu, what is seldom used.
    fn library_header(&mut self, ui: &mut egui::Ui) {
        let hidden_here = self.library_list.as_ref().map(|l| l.iter().filter(|e| self.libview.hidden.contains(&e.txt)).count()).unwrap_or(0);
        let n = self.library_list.as_ref().map(Vec::len).unwrap_or(0) - hidden_here;
        ui.label(RichText::new(t("Biblioteca de canciones")).size(20.0).strong());
        ui.label(RichText::new(tf("{} canciones", &[n.to_string()])).color(self.th.dim)).on_hover_text(self.library.display().to_string());
        ui.add_space(6.0);
        ui.menu_button(t("⋯ Opciones"), |ui| {
            win::roomy_menu(ui);
            ui.label(RichText::new(self.library.display().to_string()).small().color(self.th.dim));
            ui.separator();
            if ui.button(t("Cambiar carpeta…")).on_hover_text(t("Puedes elegir tu carpeta de canciones de UltraStar para editar las que ya tienes")).clicked() {
                ui.close_menu();
                self.change_library();
            }
            if ui.button(t("Abrir carpeta")).clicked() {
                ui.close_menu();
                let _ = std::fs::create_dir_all(&self.library);
                tools::open_folder(&self.library);
            }
            if ui.button(t("↻ Actualizar")).clicked() {
                ui.close_menu();
                self.library_list = None;
            }
            ui.separator();
            if ui
                .add_enabled(n > 0, egui::Button::new(t("📄 Cancionero PDF…")))
                .on_hover_text(t("Guarda la lista de canciones que se ven (con los filtros) en un PDF para imprimir o compartir"))
                .clicked()
            {
                ui.close_menu();
                self.export_songbook();
            }
            if hidden_here > 0
                && ui
                    .button(tf("Volver a mostrar las {} quitadas", &[hidden_here.to_string()]))
                    .on_hover_text(t("Las canciones quitadas de la lista siguen en su carpeta; esto las vuelve a mostrar"))
                    .clicked()
            {
                ui.close_menu();
                self.libview.hidden.clear();
                self.save_config();
            }
        });
    }

    pub(super) fn change_library(&mut self) {
        if let Some(d) = rfd::FileDialog::new().set_directory(&self.library).pick_folder() {
            self.library = d;
            self.library_list = None;
            self.save_config();
        }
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
                let all: Vec<String> = std::iter::once("").chain(tools::YT_BROWSERS).map(name).collect();
                kit::choice(ui, "yt_browser", 190.0, name(&self.yt_auth.browser), all, |ui| {
                        ui.selectable_value(&mut self.yt_auth.browser, String::new(), name(""));
                        for b in tools::YT_BROWSERS {
                            ui.selectable_value(&mut self.yt_auth.browser, b.to_string(), name(b));
                        }
                    })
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

    fn media_formats(&mut self, ui: &mut egui::Ui) {
        let before = (self.media.vcodec, self.media.container, self.media.acodec, self.media.max_height, self.media.abitrate, self.media.vbitrate);
        egui::Grid::new("media_formats").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(t("Formato de vídeo"));
            ui.horizontal(|ui| {
                ui.add_enabled_ui(self.yt_video, |ui| {
                    kit::choice(ui, "vcodec", 170.0, self.media.vcodec.label(), tools::VCodec::ALL.map(|v| v.label()), |ui| {
                        for v in tools::VCodec::ALL {
                            let missing = self.has_ffmpeg && self.ff_missing.contains(&v);
                            let text = if missing { format!("{}  ⚠", v.label()) } else { v.label().to_string() };
                            ui.selectable_value(&mut self.media.vcodec, v, text).on_hover_text(v.hint());
                        }
                    });
                    kit::choice(ui, "vheight", 70.0, format!("{}p", self.media.max_height), tools::HEIGHTS.map(|h| format!("{h}p")), |ui| {
                        for h in tools::HEIGHTS {
                            ui.selectable_value(&mut self.media.max_height, h, format!("{h}p"));
                        }
                    });
                    // the video bitrate (only when it is converted)
                    ui.add_enabled_ui(self.media.vcodec != tools::VCodec::Original, |ui| {
                        kit::choice(ui, "vbitrate", 90.0, video_kbps_name(self.media.vbitrate), tools::VIDEO_KBPS.map(video_kbps_name), |ui| {
                            for k in tools::VIDEO_KBPS {
                                let r = ui.selectable_value(&mut self.media.vbitrate, k, video_kbps_name(k));
                                if k == 0 {
                                    r.on_hover_text(t("Calidad constante: cada escena recibe lo que necesita (recomendado)"));
                                }
                            }
                        })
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
                kit::choice(ui, "vcont", 170.0, name(self.media.container), tools::Container::ALL.map(name), |ui| {
                    for c in tools::Container::ALL {
                        ui.selectable_value(&mut self.media.container, c, name(c)).on_hover_text(c.hint());
                    }
                });
            });
            ui.end_row();
            ui.label(t("Formato de audio"));
            ui.horizontal(|ui| {
                kit::choice(ui, "acodec", 170.0, self.media.acodec.label(), tools::ACodec::ALL.map(|a| a.label()), |ui| {
                    for a in tools::ACodec::ALL {
                        ui.selectable_value(&mut self.media.acodec, a, a.label()).on_hover_text(a.hint());
                    }
                });
                // the audio bitrate: automatic keeps the best quality for the format
                let name = |k: u32| if k == 0 { t("Auto").to_string() } else { format!("{k} kbps") };
                kit::choice(ui, "abitrate", 90.0, name(self.media.abitrate), tools::AUDIO_KBPS.map(name), |ui| {
                    for k in tools::AUDIO_KBPS {
                        let r = ui.selectable_value(&mut self.media.abitrate, k, name(k));
                        if k == 0 {
                            r.on_hover_text(t("La mejor calidad para el formato; si YouTube ya lo da en ese formato, se guarda sin recomprimir"));
                        }
                    }
                })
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
            if ui.add_enabled(!self.installing("ffmpeg"), egui::Button::new(t("Instalar ffmpeg"))).clicked() {
                self.start_install_extra("ffmpeg");
            }
        } else if self.yt_video && self.ff_missing.contains(&self.media.vcodec) {
            ui.label(RichText::new(tf("Tu ffmpeg no puede crear vídeo {}. Pulsa «Instalar ffmpeg completo».", &[self.media.vcodec.label().to_string()])).color(crate::theme::warn()));
            if ui.add_enabled(!self.installing("ffmpeg"), egui::Button::new(t("Instalar ffmpeg completo"))).clicked() {
                self.start_install_extra("ffmpeg");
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
    fn game_banner_lit(&mut self, ui: &mut egui::Ui) {
        let r = ui.scope(|ui| self.game_banner(ui)).response.rect;
        self.anchor_in_view(ui, "home_game", r);
    }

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
