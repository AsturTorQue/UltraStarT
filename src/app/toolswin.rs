//! «Herramientas de IA local y dependencias»: the AIs with their models and the memory each one
//! needs, the graphics card, and ffmpeg and yt-dlp. The sections go in a column on the left, like
//! in the preferences.

use super::aiabout;
use super::installs::Install;
use super::*;
use crate::aimodels::{self, Fit, Memory};
use crate::i18n::{t, tf};
use egui::RichText;

/// The sections of the window.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum ToolsTab {
    /// first: nearly everything needs them, and the AIs are optional
    #[default]
    Deps,
    Voice,
    Pitch,
    Lyrics,
    Card,
}

impl ToolsTab {
    const ALL: [ToolsTab; 5] = [ToolsTab::Deps, ToolsTab::Voice, ToolsTab::Pitch, ToolsTab::Lyrics, ToolsTab::Card];

    fn title(self) -> &'static str {
        match self {
            ToolsTab::Voice => t("🎤 Separar la voz"),
            ToolsTab::Pitch => t("🎵 Detectar el tono"),
            ToolsTab::Lyrics => t("📝 Reconocer la letra"),
            ToolsTab::Card => t("🖥 Procesado"),
            ToolsTab::Deps => t("📦 Dependencias"),
        }
    }

    fn hint(self) -> &'static str {
        match self {
            ToolsTab::Voice | ToolsTab::Pitch | ToolsTab::Lyrics => t("Cada IA tiene dos partes: el programa, que se instala y se actualiza con el botón de su ficha, y sus modelos, los archivos con lo que ha aprendido. Los modelos se descargan solos la primera vez que se usan; aquí puedes adelantarlo."),
            ToolsTab::Card => t("Dónde trabajan las IAs: con una GPU compatible van mucho más rápido que con el procesador."),
            ToolsTab::Deps => t("ffmpeg solo hace falta actualizarlo si un formato no se convierte. YouTube cambia a menudo: si una descarga falla, actualiza yt-dlp."),
        }
    }
}

/// The day a development ffmpeg was built («N-118896-g9f0970ee35-20250317» → «17/03/2025»).
fn dev_build_date(version: &str) -> Option<String> {
    let d = version.rsplit('-').next()?;
    (d.len() == 8 && d.chars().all(|c| c.is_ascii_digit())).then(|| format!("{}/{}/{}", &d[6..8], &d[4..6], &d[0..4]))
}

fn fit_color(f: Fit) -> Color32 {
    match f {
        Fit::Yes => crate::theme::good(),
        Fit::Tight => crate::theme::warn(),
        Fit::No => Color32::from_rgb(230, 80, 80),
    }
}

fn dot(ui: &mut egui::Ui, col: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, col);
}

/// «1,5 GB» (with the comma of the language).
fn gb(v: f32) -> String {
    let n = if (v - v.round()).abs() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}") };
    let n = if crate::i18n::LANGS[crate::i18n::lang()].0 == "en" { n } else { n.replace('.', ",") };
    tf("{} GB", &[n])
}

fn megabytes(mb: u32) -> String {
    if mb >= 1000 {
        gb(mb as f32 / 1000.0)
    } else {
        tf("{} MB", &[mb.to_string()])
    }
}

/// One cell of the table of models: always as wide as its column.
fn cell(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(w, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(Vec2::new(w, 30.0));
        ui.set_max_width(w);
        ui.spacing_mut().item_spacing.x = 4.0;
        add(ui);
    });
}

/// The widths of the columns: memory of the card, of the computer, download, what can be done.
struct Cols {
    name: f32,
    mem: f32,
    size: f32,
    action: f32,
}

impl Cols {
    fn new(total: f32) -> Cols {
        let (mem, size, action) = if total < 620.0 { (92.0, 74.0, 116.0) } else { (124.0, 88.0, 130.0) };
        Cols { name: (total - 2.0 * mem - size - action).max(120.0), mem, size, action }
    }
}

impl App {
    /// Open the window at one of its sections.
    pub(super) fn open_tools(&mut self, tab: ToolsTab) {
        self.tools_tab = tab;
        self.show_tools = true;
        win::raise(t("Herramientas de IA local y dependencias"));
    }

    pub(super) fn tools_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_tools;
        Win::new(t("Herramientas de IA local y dependencias")).open(&mut open).default_size([1000.0, 690.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            let tab = self.tools_tab as u8;
            self.in_two_columns(ui, ("tools_page", tab), Self::tools_sections, Self::tools_page);
        });
        if !open {
            // look again the next time the window opens
            self.deps_asked = false;
            self.forget_models();
        }
        self.show_tools = open;
    }

    /// The names of the sections, and under them what goes for all of them.
    fn tools_sections(&mut self, ui: &mut egui::Ui) {
        for s in ToolsTab::ALL {
            if ui.selectable_label(self.tools_tab == s, RichText::new(s.title()).size(15.0)).clicked() {
                self.tools_tab = s;
            }
        }
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
        let all = self.has_demucs && self.has_whisper;
        let label = if all { t("Actualizar lo recomendado") } else { t("Instalar lo recomendado") };
        let free = !(self.installing("demucs") && self.installing("whisper"));
        let b = egui::Button::new(RichText::new(label).strong());
        let b = if all { b } else { b.fill(self.th.accent.linear_multiply(0.45)) };
        if ui.add_enabled(free, b).on_hover_text(t("Demucs, Whisper y RoFormer, uno detrás de otro")).clicked() {
            self.start_install_recommended();
        }
        if ui.button(t("Volver a comprobar")).on_hover_text(t("Mira otra vez qué programas y modelos hay en el ordenador")).clicked() {
            self.refresh_ai_tools();
            self.has_ytdlp = tools::find_ytdlp().is_some();
            self.has_ffmpeg = tools::has_ffmpeg();
            self.deps_asked = false;
            self.deps_latest_asked = false;
        }
        if ui.button(t("Ver registro")).clicked() {
            self.open_log();
        }
    }

    fn tools_page(&mut self, ui: &mut egui::Ui) {
        let (tab, dim) = (self.tools_tab, self.th.dim);
        ui.label(RichText::new(tab.title()).size(20.0).strong().color(self.th.accent));
        ui.label(RichText::new(tab.hint()).color(dim));
        ui.add_space(8.0);
        kit::notice(ui, self.th.accent, |ui| {
            ui.label(RichText::new(t("¿Qué elijo?")).strong());
            ui.label(aiabout::which(tab));
        });
        ui.add_space(10.0);
        match tab {
            ToolsTab::Voice => {
                self.tool_card(ui, "demucs", self.has_demucs);
                self.tool_card(ui, "karaoke", self.has_karaoke);
            }
            ToolsTab::Pitch => {
                self.tool_card(ui, "rmvpe", self.has_rmvpe);
                self.tool_card(ui, "crepe", self.has_crepe);
            }
            ToolsTab::Lyrics => {
                self.tool_card(ui, "whisper", self.has_whisper);
                self.tool_card(ui, "whisperx", self.has_whisperx);
            }
            ToolsTab::Card => return self.card_page(ui),
            ToolsTab::Deps => return self.deps_page(ui),
        }
        self.memory_legend(ui);
    }

    /// One AI: its program above, its models under it.
    fn tool_card(&mut self, ui: &mut egui::Ui, tool: &'static str, there: bool) {
        kit::frame(&self.th).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(installs::tool_name(tool)).size(18.0).strong());
                kit::installed_pill(ui, there);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.install_button(ui, tool, there));
            });
            about_tool(ui, tool, self.th.dim);
            ui.add_space(6.0);
            self.models_table(ui, tool, there);
        });
        ui.add_space(10.0);
    }

    fn models_table(&mut self, ui: &mut egui::Ui, tool: &'static str, there: bool) {
        let (dim, line) = (self.th.dim, egui::Stroke::new(1.0_f32, self.th.dim.gamma_multiply(0.18)));
        let cols = Cols::new(ui.available_width());
        let mem = aimodels::memory();
        let card_ok = aimodels::can_use_card(tool);
        // the memory that counts now is the one of what it will run on
        let on_card = card_ok && tools::ai_device() != tools::AiDevice::Cpu;
        let ours = there && (tool == "karaoke" || tools::is_ours(tool));
        ui.spacing_mut().item_spacing.y = 0.0;
        let head = |ui: &mut egui::Ui, w: f32, text: &str, tip: &str| {
            cell(ui, w, |ui| {
                let r = ui.add(egui::Label::new(RichText::new(text).size(12.0).color(dim)).truncate());
                if !tip.is_empty() {
                    r.on_hover_text(tip);
                }
            });
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            head(ui, cols.name, t("Modelo"), "");
            head(ui, cols.mem, t("GPU (VRAM)"), t("Memoria de la GPU que necesita si va con ella"));
            head(ui, cols.mem, t("Procesador (RAM)"), t("Memoria del ordenador que necesita si va con el procesador"));
            head(ui, cols.size, t("Descarga"), t("Lo que ocupa el modelo"));
        });
        let mut add = None;
        for m in installs::models_of(tool) {
            let Some(n) = aimodels::needs(tool, m) else { continue };
            let what = Install::Model(tool, m);
            let y = ui.cursor().top();
            ui.painter().hline(ui.max_rect().x_range(), y, line);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                cell(ui, cols.name, |ui| {
                    // (the card already says whose it is)
                    let name = installs::model_name(tool, m);
                    let short = name.strip_prefix(installs::tool_name(tool)).and_then(|n| n.strip_prefix(" — ")).unwrap_or(&name);
                    ui.add(egui::Label::new(short).truncate());
                });
                cell(ui, cols.mem, |ui| match n.vram {
                    Some(v) if card_ok => memory_cell(ui, v, aimodels::fits_card(v, mem), on_card, dim, true),
                    Some(v) => {
                        ui.add_space(18.0);
                        ui.label(RichText::new(gb(v)).color(dim)).on_hover_text(t("Esta IA no puede usar tu GPU: va con el procesador"));
                    }
                    None => {
                        ui.add_space(18.0);
                        ui.label(RichText::new("—").color(dim)).on_hover_text(t("Siempre va con el procesador"));
                    }
                });
                cell(ui, cols.mem, |ui| memory_cell(ui, n.ram, aimodels::fits_computer(n.ram, mem), !on_card || n.vram.is_none(), dim, false));
                cell(ui, cols.size, |ui| {
                    ui.label(RichText::new(n.download.map(megabytes).unwrap_or_else(|| "—".into())).color(dim));
                });
                cell(ui, cols.action, |ui| {
                    if n.download.is_none() {
                        ui.label(RichText::new(t("incluido")).color(dim)).on_hover_text(t("Viene con el programa"));
                    } else if let Some(p) = self.model_progress(what) {
                        match p {
                            Some(p) => {
                                ui.add(egui::ProgressBar::new(p).desired_width(cols.action - 12.0).show_percentage());
                            }
                            None => {
                                ui.label(RichText::new(t("⏳ En cola")).color(dim));
                            }
                        }
                    } else if self.has_model(tool, m) {
                        ui.label(RichText::new(t("✔ descargado")).color(crate::theme::good()));
                    } else if ours {
                        if ui.add(egui::Button::new(t("⬇ Descargar")).min_size(Vec2::new(cols.action - 12.0, 24.0))).clicked() {
                            add = Some(what);
                        }
                    } else if there {
                        ui.label(RichText::new(t("al usarlo")).color(dim)).on_hover_text(t("Se descarga solo la primera vez que se usa"));
                    }
                });
            });
            // when to use it and what to expect, across the whole table
            ui.add(egui::Label::new(RichText::new(aiabout::model(tool, m)).color(dim)).wrap());
            ui.add_space(8.0);
        }
        if let Some(w) = add {
            self.queue_install(w);
        }
    }

    /// What the colours mean, and how much memory there is here.
    fn memory_legend(&self, ui: &mut egui::Ui) {
        let (dim, m) = (self.th.dim, aimodels::memory());
        ui.horizontal_wrapped(|ui| {
            for (f, text) in [(Fit::Yes, t("cabe de sobra")), (Fit::Tight, t("muy justo")), (Fit::No, t("no cabe"))] {
                dot(ui, fit_color(f));
                ui.label(RichText::new(text).color(dim));
                ui.add_space(6.0);
            }
            let here = match m {
                Memory { vram: Some(v), ram: Some(r) } => tf("Tu equipo: {} de VRAM y {} de RAM", &[gb(v), gb(r.round())]),
                Memory { vram: None, ram: Some(r) } => tf("Tu equipo: {} de RAM", &[gb(r.round())]),
                _ => String::new(),
            };
            ui.label(RichText::new(here).strong());
        });
        ui.label(RichText::new(t("Las cifras son aproximadas, para una canción de unos 4 minutos, y solo se ocupa esa memoria mientras la IA trabaja. En negrita, la que cuenta ahora en tu equipo.")).size(12.0).color(dim));
    }

    // ---- the GPU or the processor

    fn card_page(&mut self, ui: &mut egui::Ui) {
        let (g, dim) = (tools::gpu(), self.th.dim);
        kit::frame(&self.th).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let name = if g.name.is_empty() { t("no se ha encontrado") } else { g.name.as_str() };
                ui.label(RichText::new(name).size(18.0).strong());
                if let Some(v) = aimodels::memory().vram {
                    ui.label(RichText::new(tf("{} de VRAM", &[gb(v)])).color(dim));
                }
                if g.usable() {
                    kit::pill(ui, t("✔ las IAs pueden usarla"), crate::theme::good());
                } else if !g.name.is_empty() {
                    kit::pill(ui, t("las IAs no pueden usarla: irán con el procesador"), crate::theme::warn());
                }
            });
            if (self.has_demucs || self.has_whisper || self.has_crepe) && tools::torch_needs_card() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::theme::warn(), t("El PyTorch instalado no es el de tu GPU."));
                    if ui
                        .add_enabled(!self.installing("torch"), egui::Button::new(t("Preparar PyTorch para tu GPU")))
                        .on_hover_text(t("Cambia el PyTorch de Demucs, Whisper y CREPE por el de tu GPU. Son varios GB."))
                        .clicked()
                    {
                        self.start_install_extra("torch");
                    }
                });
            }
        });
        ui.add_space(10.0);
        kit::frame(&self.th).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("Las IAs usan")).size(16.0).strong());
            let before = tools::ai_device();
            let mut d = before;
            let options = [
                (tools::AiDevice::Auto, t("Automático"), t("La GPU si hay una compatible y tiene memoria libre; si no, el procesador. Lo mejor para casi todos.")),
                (tools::AiDevice::Gpu, t("GPU"), t("Siempre la GPU: lo más rápido, pero los modelos grandes piden mucha memoria. Si se queda sin ella, se repite con el procesador.")),
                (tools::AiDevice::Cpu, t("Procesador (CPU)"), t("Siempre el procesador: funciona en cualquier ordenador y deja la GPU libre, pero los modelos grandes pueden tardar mucho.")),
            ];
            for (v, name, what) in options {
                ui.add_enabled_ui(v != tools::AiDevice::Gpu || g.usable(), |ui| {
                    ui.radio_value(&mut d, v, RichText::new(name).strong());
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        ui.add(egui::Label::new(RichText::new(what).color(dim)).wrap());
                    });
                });
            }
            if d != before {
                tools::set_ai_device(d);
                self.save_config();
            }
        });
        ui.add_space(10.0);
        kit::frame(&self.th).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("Qué puede usar cada GPU")).size(16.0).strong());
            let rows = [
                ("NVIDIA", t("Todas las IAs que usan GPU, en Windows y en Linux. Es la que da menos problemas.")),
                ("AMD", t("Solo en Linux y con modelos recientes (Radeon RX 6000 o más nuevos). WhisperX va con el procesador. En Windows, todo va con el procesador.")),
                (t("Intel y Mac"), t("Todo va con el procesador.")),
                (t("Siempre con el procesador"), t("RMVPE y el modelo rápido de coros, tengas la GPU que tengas. Son ligeros y no lo notarás.")),
            ];
            for (name, what) in rows {
                ui.add_space(4.0);
                ui.label(RichText::new(name).strong());
                ui.add(egui::Label::new(RichText::new(what).color(dim)).wrap());
            }
            ui.add_space(6.0);
            ui.label(RichText::new(t("Al instalar una IA se pone la versión de PyTorch que va con tu GPU. Vulkan y VA-API no sirven para estas IAs.")).size(12.0).color(dim));
        });
    }

    // ---- ffmpeg and yt-dlp (always in that order)

    /// Their versions and places, looked up in the background.
    fn look_up_deps(&mut self, ctx: &egui::Context) {
        // (each one is run once)
        if !self.deps_asked && !self.busy() {
            self.deps_asked = true;
            let (slot, ctx) = (self.deps.clone(), ctx.clone());
            std::thread::spawn(move || {
                let found = [tools::dep_info("ffmpeg"), tools::dep_info("yt-dlp")];
                if let Ok(mut s) = slot.lock() {
                    *s = Some(found);
                }
                ctx.request_repaint();
            });
        }
        // and the newest ones published, once per session (it asks GitHub)
        if !self.deps_latest_asked {
            self.deps_latest_asked = true;
            let (slot, ctx) = (self.deps_latest.clone(), ctx.clone());
            std::thread::spawn(move || {
                let found = [crate::net::latest_ffmpeg(), crate::net::latest_ytdlp()];
                if let Ok(mut s) = slot.lock() {
                    *s = Some(found);
                }
                ctx.request_repaint();
            });
        }
    }

    fn deps_page(&mut self, ui: &mut egui::Ui) {
        self.look_up_deps(ui.ctx());
        let dim = self.th.dim;
        let deps = self.deps.lock().ok().and_then(|d| d.clone());
        let latest = self.deps_latest.lock().ok().and_then(|d| d.clone());
        for (i, (name, ok)) in [("ffmpeg", self.has_ffmpeg), ("yt-dlp", self.has_ytdlp)].into_iter().enumerate() {
            let info = deps.as_ref().and_then(|d| d[i].clone());
            kit::frame(&self.th).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).size(18.0).strong());
                    kit::installed_pill(ui, ok);
                    if let Some(d) = &info {
                        let v = if d.version.is_empty() { "?".to_string() } else { d.version.clone() };
                        ui.label(tf("versión {}", &[v]));
                    } else if ok && deps.is_none() {
                        ui.add(egui::Spinner::new().size(12.0));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.install_button(ui, name, ok));
                });
                about_tool(ui, name, dim);
                ui.add_space(4.0);
                // the newest one published, and whether the installed one is behind
                ui.horizontal_wrapped(|ui| match latest.as_ref().map(|l| l[i].clone()) {
                    None => {
                        ui.add(egui::Spinner::new().size(11.0));
                        ui.label(RichText::new(t("Buscando la última versión…")).color(dim));
                    }
                    Some(None) => {
                        ui.label(RichText::new(t("No se pudo consultar la última versión (¿sin internet?)")).color(dim));
                    }
                    Some(Some(last)) => {
                        let what = if name == "yt-dlp" { t("Última disponible: {}") } else { t("Última estable: {}") };
                        ui.label(tf(what, std::slice::from_ref(&last)));
                        if let Some(d) = info.as_ref().filter(|_| ok) {
                            match crate::net::is_outdated(&d.version, &last) {
                                Some(false) => {
                                    ui.label(RichText::new(t("✔ tienes la última")).color(crate::theme::good()));
                                }
                                Some(true) => {
                                    ui.label(RichText::new(t("⬆ hay una más nueva: pulsa «Actualizar»")).color(crate::theme::warn()));
                                }
                                None => {
                                    let when = dev_build_date(&d.version).map(|d| tf("la tuya es una versión de desarrollo del {}", &[d])).unwrap_or_else(|| t("la tuya es una versión de desarrollo").to_string());
                                    ui.label(RichText::new(format!("({when})")).color(dim));
                                }
                            }
                        }
                    }
                });
                if let Some(d) = &info {
                    ui.horizontal_wrapped(|ui| {
                        let from = if d.own { t("Descargado por la app, en:") } else { t("Del sistema (PATH), en:") };
                        ui.label(RichText::new(from).size(12.0).color(dim));
                        let place = d.real.as_ref().unwrap_or(&d.found);
                        ui.add(egui::Label::new(RichText::new(place.display().to_string()).size(12.0).monospace()).selectable(true));
                        if ui.small_button("📂").on_hover_text(t("Abrir la carpeta")).clicked() {
                            if let Some(dir) = place.parent() {
                                tools::open_folder(dir);
                            }
                        }
                    });
                    if d.real.is_some() {
                        ui.label(RichText::new(tf("(se llama desde {}, que es un enlace a ese archivo)", &[d.found.display().to_string()])).size(12.0).color(dim));
                    }
                }
            });
            ui.add_space(10.0);
        }
        ui.label(RichText::new(t("Todo se instala dentro de la carpeta de la aplicación, sin tocar el resto del sistema.")).size(12.0).color(dim));
        ui.label(RichText::new(tf("Carpeta: {}", &[tools::venv_dir().display().to_string()])).size(12.0).color(dim));
    }
}

/// What a program does, what it is good for and its limits.
fn about_tool(ui: &mut egui::Ui, tool: &str, dim: Color32) {
    let a = aiabout::tool(tool);
    ui.label(a.what);
    for (col, title, text) in [(crate::theme::good(), t("✔ Bueno para:"), a.good), (crate::theme::warn(), t("⚠ Limitaciones:"), a.limits)] {
        let mut job = egui::text::LayoutJob::default();
        let font = egui::TextStyle::Body.resolve(ui.style());
        job.append(title, 0.0, egui::TextFormat::simple(font.clone(), col));
        job.append(" ", 0.0, egui::TextFormat::simple(font.clone(), dim));
        job.append(text, 0.0, egui::TextFormat::simple(font, dim));
        ui.add(egui::Label::new(job).wrap());
    }
}

/// A figure of memory with its colour: bold when it is the one that counts here.
fn memory_cell(ui: &mut egui::Ui, need: f32, fit: Option<Fit>, counts: bool, dim: Color32, is_card: bool) {
    let col = fit.map(|f| if counts { fit_color(f) } else { fit_color(f).gamma_multiply(0.45) });
    dot(ui, col.unwrap_or(Color32::TRANSPARENT));
    let text = RichText::new(gb(need));
    let r = ui.label(if counts { text.strong() } else { text.color(dim) });
    let tip = match (fit, is_card) {
        (Some(Fit::No), true) => t("No cabe en tu GPU: elige un modelo más pequeño o usa el procesador"),
        (Some(Fit::No), false) => t("Tu ordenador no tiene tanta memoria: elige un modelo más pequeño"),
        (Some(Fit::Tight), _) => t("Cabe muy justo: cierra antes otros programas"),
        _ => return,
    };
    r.on_hover_text(tip);
}
