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
        let dim = self.th.dim;
        let busy = self.busy();
        let mut open = true;
        let (mut close, mut ff, mut yt, mut ai, mut rmvpe) = (false, false, false, false, false);
        let ok = |ui: &mut egui::Ui| {
            ui.label(RichText::new(t("✔ Instalado")).color(pitchcheck::MATCH_GOOD).strong());
        };
        Win::new(t("⬇ Preparar el programa"))
            .id(egui::Id::new("setup_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new(t("¡Bienvenido! UltraStarT funciona solo, pero con estos programas gratuitos puede hacer mucho más. Se descargan dentro de la carpeta del programa y no cambian nada más en el ordenador.")).color(dim));
                ui.add_space(6.0);

                // how much of the program to show: the simple mode hides the advanced tools
                ui.label(RichText::new(t("⚙ ¿Cómo prefieres el programa?")).strong().size(16.0));
                ui.horizontal_wrapped(|ui| {
                    let mut simple = self.simple;
                    ui.selectable_value(&mut simple, true, RichText::new(t("Sencillo")).strong())
                        .on_hover_text(t("Solo lo imprescindible para crear una canción: menos botones y opciones"));
                    ui.selectable_value(&mut simple, false, RichText::new(t("Avanzado")).strong()).on_hover_text(t("Todas las herramientas y ajustes"));
                    if simple != self.simple {
                        self.simple = simple;
                        self.save_config();
                    }
                });
                ui.label(
                    RichText::new(if self.simple {
                        t("Sencillo: solo lo imprescindible para crear y cantar. Ideal para empezar.")
                    } else {
                        t("Avanzado: todas las herramientas, el tempo, el GAP y los ajustes de detección.")
                    })
                    .small()
                    .color(dim),
                );
                ui.label(RichText::new(t("Puedes cambiarlo cuando quieras con «Sencillo / Avanzado» en la barra de arriba o en ⚙ Preferencias.")).small().color(dim));
                ui.add_space(6.0);
                ui.separator();

                ui.label(RichText::new(t("🎮 Para todos (también solo para cantar)")).strong().size(16.0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("ffmpeg").strong());
                    ui.label(t("Vídeos de fondo en el Modo Juego y todos los formatos de audio y vídeo. Muy recomendado."));
                });
                ui.horizontal(|ui| {
                    if self.has_ffmpeg {
                        ok(ui);
                    } else if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("Instalar ffmpeg (unos 80 MB)")).strong()).fill(self.th.accent.linear_multiply(0.6))).clicked() {
                        ff = true;
                    }
                });
                ui.add_space(8.0);
                ui.separator();

                ui.label(RichText::new(t("✏ Para crear canciones (si quieres)")).strong().size(16.0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("IA en tu ordenador")).strong());
                    ui.label(t("Demucs separa la voz de la música y Whisper escribe la letra sola. Ocupa varios GB y tarda un rato en instalarse."));
                });
                ui.horizontal(|ui| {
                    if self.has_demucs && self.has_whisper {
                        ok(ui);
                    } else if ui.add_enabled(!busy, egui::Button::new(t("Instalar lo recomendado (Demucs + Whisper)"))).clicked() {
                        ai = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t("Tono con IA (RMVPE)")).strong());
                    ui.label(t("Saca el tono de la voz mucho mejor en canciones con mucha música."));
                });
                ui.horizontal(|ui| {
                    if self.has_rmvpe {
                        ok(ui);
                    } else if ui.add_enabled(!busy, egui::Button::new(t("Instalar RMVPE…"))).clicked() {
                        rmvpe = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(t("🌐 Para descargar")).strong().size(16.0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("yt-dlp").strong());
                    ui.label(t("Crea proyectos a partir de un enlace de YouTube (audio, vídeo y portada)."));
                });
                ui.horizontal(|ui| {
                    if self.has_ytdlp {
                        ok(ui);
                    } else if ui.add_enabled(!busy, egui::Button::new(t("Instalar yt-dlp"))).clicked() {
                        yt = true;
                    }
                });
                ui.add_space(8.0);
                ui.separator();
                if busy {
                    ui.label(RichText::new(t("Instalando… se ve el progreso abajo. Se instala una cosa cada vez: cuando termine, pulsa la siguiente.")).color(crate::theme::warn()));
                }
                ui.label(RichText::new(t("Todo se puede instalar más tarde: Ayuda → «Preparar el programa», o desde Herramientas.")).small().color(dim));
                ui.horizontal(|ui| {
                    let all = self.has_ffmpeg && self.has_ytdlp && self.has_demucs && self.has_whisper && self.has_rmvpe;
                    let label = if all { t("¡Listo!") } else { t("Seguir sin instalar más") };
                    if ui.button(RichText::new(label).strong()).clicked() {
                        close = true;
                    }
                });
            });
        if !open || close {
            self.finish_setup();
        }
        if ff {
            self.start_install_ffmpeg();
        }
        if yt {
            self.start_install_ytdlp();
        }
        if ai {
            self.start_install();
        }
        if rmvpe {
            self.start_install_extra("rmvpe");
        }
    }
}
