//! «⬇ Preparar el programa»: on a new installation, before the guided tour, say what extra
//! programs are worth downloading: ffmpeg for everybody (Game Mode videos and formats), and
//! for the editor, if wanted, the local AI tools and yt-dlp for downloads. Each one with its
//! button; everything can be done later from the menus.

use super::*;
use crate::i18n::t;
use egui::RichText;

impl App {
    /// Shown by itself only on a brand new installation.
    pub(super) fn setup_wanted(config: &crate::config::Config) -> bool {
        config.get("preparar_visto") != Some("1") && config.get("recorrido_visto") != Some("1")
    }

    fn finish_setup(&mut self) {
        self.show_setup = false;
        self.config.set("preparar_visto", "1");
        self.config.save();
    }

    pub(super) fn setup_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        // everything in sight at once, whatever the size of the main window
        let size = (ctx.screen_rect().size() - Vec2::new(40.0, 90.0)).min(Vec2::new(940.0, 580.0));
        Win::new(t("⬇ Preparar el programa"))
            .id(egui::Id::new("setup_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(size.x)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                win::roomy_ui(ui);
                ui.allocate_ui(size, |ui| {
                    ui.set_min_size(size);
                    egui::ScrollArea::vertical().id_salt("setup_all").max_height(size.y).auto_shrink([false, false]).show(ui, |ui| self.in_two_columns(ui, ("setup_page", 0), Self::setup_choice, Self::setup_page));
                });
            });
        if !open {
            self.finish_setup();
        }
    }

    /// On the left: how much of the program to show, and the button to go on.
    fn setup_choice(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let note = |ui: &mut egui::Ui, text: &str| kit::note(ui, text, th.dim);
        ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| ui.add(egui::Label::new(RichText::new(t("⚙ ¿Cómo prefieres el programa?")).strong().size(15.0)).wrap()));
        ui.add_space(4.0);
        let mut simple = self.simple;
        kit::tab(ui, &mut simple, true, t("Sencillo"));
        kit::tab(ui, &mut simple, false, t("Avanzado"));
        if simple != self.simple {
            self.simple = simple;
            self.save_config();
        }
        ui.add_space(4.0);
        note(
            ui,
            if self.simple {
                t("Sencillo: solo lo imprescindible para crear y cantar. Ideal para empezar.")
            } else {
                t("Avanzado: todas las herramientas, el tempo, el GAP y los ajustes de detección.")
            },
        );
        note(ui, t("Puedes cambiarlo cuando quieras con «Sencillo / Avanzado» en la barra de arriba o en ⚙ Preferencias."));
        kit::tabs_end(ui);
        let all = self.has_ffmpeg && self.has_ytdlp && self.has_demucs && self.has_whisper && self.has_rmvpe;
        let label = if all { t("¡Listo!") } else { t("Seguir sin instalar más") };
        if kit::go(ui, &th, true, label) {
            self.finish_setup();
        }
        ui.add_space(4.0);
        note(ui, t("Todo se puede instalar más tarde: Ayuda → «Preparar el programa», o desde Herramientas."));
        if self.installs.active() {
            ui.add_space(4.0);
            let text = t("Instalando en segundo plano: el progreso se ve abajo. Puedes pulsar más cosas (se ponen en cola) o seguir ya con el programa.");
            kit::note(ui, text, crate::theme::warn());
        }
    }

    /// On the right: each program, what it is for and its button.
    fn setup_page(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        kit::head(ui, &th, t("📦 Programas gratuitos"), t("¡Bienvenido! UltraStarT funciona solo, pero con estos programas gratuitos puede hacer mucho más. Se descargan dentro de la carpeta del programa y no cambian nada más en el ordenador."));
        let group = |ui: &mut egui::Ui, text: &str| ui.label(RichText::new(text).strong());
        group(ui, t("🎮 Para todos (también solo para cantar)"));
        self.setup_card(ui, "ffmpeg", "ffmpeg", self.has_ffmpeg, t("Vídeos de fondo en el Modo Juego y todos los formatos de audio y vídeo. Muy recomendado."));
        group(ui, t("✏ Para crear canciones (si quieres)"));
        self.setup_card(ui, "demucs", t("IA en tu ordenador"), self.has_demucs && self.has_whisper, t("Demucs separa la voz de la música y Whisper escribe la letra sola. Ocupa varios GB y tarda un rato en instalarse."));
        self.setup_card(ui, "rmvpe", t("Tono con IA (RMVPE)"), self.has_rmvpe, t("Saca el tono de la voz mucho mejor en canciones con mucha música."));
        self.setup_card(ui, "yt-dlp", "yt-dlp", self.has_ytdlp, t("Crea proyectos a partir de un enlace de YouTube (audio, vídeo y portada)."));
    }

    fn setup_card(&mut self, ui: &mut egui::Ui, key: &'static str, name: &str, there: bool, help: &str) {
        let th = self.th;
        kit::block(ui, &th, "", "", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(17.0).strong());
                kit::installed_pill(ui, there);
                if there {
                    return;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // the AIs go together: the one that separates and the one that writes the lyrics
                    let waiting = key == "demucs" && !self.installing("demucs") && self.installing("whisper");
                    if key != "demucs" {
                        self.install_button(ui, key, false);
                    } else if waiting || self.installing("demucs") {
                        self.install_button(ui, if waiting { "whisper" } else { "demucs" }, false);
                    } else if ui.add(egui::Button::new(RichText::new(t("Instalar")).strong()).fill(th.accent.linear_multiply(0.45)).min_size(Vec2::new(140.0, 0.0))).clicked() {
                        self.start_install_recommended();
                    }
                });
            });
            ui.label(RichText::new(help).color(th.dim));
        });
    }
}
