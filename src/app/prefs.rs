//! «⚙ Preferencias»: language, look, interface size and how the app behaves, in one window,
//! so the top bar and the menus stay light on small screens.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

impl App {
    pub(super) fn prefs_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_prefs;
        Win::new(t("⚙ Preferencias")).open(&mut open).default_width(460.0).vscroll(true).show(ctx, |ui| {
            let mut save = false;
            let accent = self.th.accent;
            let section = move |ui: &mut egui::Ui, title: &str| {
                ui.add_space(6.0);
                ui.label(RichText::new(title).strong().size(16.0).color(accent));
            };

            section(ui, t("Aspecto"));
            egui::Grid::new("prefs_look").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(t("Idioma"));
                let cur = crate::i18n::lang();
                let mut new_lang = None;
                egui::ComboBox::from_id_salt("prefs_lang").selected_text(format!("🌐 {}", crate::i18n::LANGS[cur].1)).show_ui(ui, |ui| {
                    for (i, (_, name)) in crate::i18n::LANGS.iter().enumerate() {
                        if ui.selectable_label(i == cur, *name).clicked() {
                            new_lang = Some(i);
                        }
                    }
                });
                if let Some(l) = new_lang {
                    crate::i18n::set_lang(l);
                    save = true;
                }
                ui.end_row();

                ui.label(t("Notación de las notas"));
                let cur = crate::song::notation();
                let name = |n: usize| -> String {
                    use crate::song::*;
                    match n {
                        NOTATION_LATIN => t("Latina (Do, Re, Mi…)").to_string(),
                        NOTATION_ENGLISH => t("Anglosajona (C, D, E…)").to_string(),
                        NOTATION_GERMAN => t("Alemana (…A, B, H)").to_string(),
                        _ => {
                            // automatic: say which one the language gives
                            let used = notation_for(NOTATION_AUTO, crate::i18n::lang());
                            let short = match used {
                                NOTATION_ENGLISH => "C, D, E",
                                NOTATION_GERMAN => "A, B, H",
                                _ => "Do, Re, Mi",
                            };
                            tf("Automática según el idioma ({})", &[short.to_string()])
                        }
                    }
                };
                let mut pick = None;
                egui::ComboBox::from_id_salt("prefs_notation").selected_text(format!("🎵 {}", name(cur))).show_ui(ui, |ui| {
                    for n in 0..crate::song::NOTATION_KEYS.len() {
                        if ui.selectable_label(n == cur, name(n)).clicked() {
                            pick = Some(n);
                        }
                    }
                })
                .response
                .on_hover_text(t("Cómo se llaman las notas en el editor, al cantar y en la tonalidad. En la alemana, B es el Si bemol y H el Si."));
                if let Some(n) = pick {
                    crate::song::set_notation(n);
                    save = true;
                }
                ui.end_row();

                ui.label(t("Tema de colores"));
                let cur_theme = self.theme_id;
                let mut new_theme = None;
                egui::ComboBox::from_id_salt("prefs_theme").selected_text(format!("🎨 {}", cur_theme.name())).show_ui(ui, |ui| {
                    for th in ThemeId::ALL {
                        if ui.selectable_label(th == cur_theme, th.name()).clicked() {
                            new_theme = Some(th);
                        }
                    }
                });
                if let Some(th) = new_theme {
                    self.set_theme(ui.ctx(), th);
                }
                ui.end_row();

                ui.label(t("Tamaño de la interfaz"));
                ui.horizontal(|ui| {
                    let mut pick = None;
                    if ui.button("−").on_hover_text(t("− Más pequeña")).clicked() {
                        pick = Some(self.ui_zoom - 0.1);
                    }
                    egui::ComboBox::from_id_salt("prefs_zoom").selected_text(format!("{:.0} %", self.ui_zoom * 100.0)).show_ui(ui, |ui| {
                        for z in [0.8_f32, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0] {
                            let name = if (z - 1.0).abs() < 1e-3 { tf("{} % (normal)", &[format!("{:.0}", z * 100.0)]) } else { format!("{:.0} %", z * 100.0) };
                            if ui.selectable_label((self.ui_zoom - z).abs() < 0.01, name).clicked() {
                                pick = Some(z);
                            }
                        }
                    });
                    if ui.button("+").on_hover_text(t("+ Más grande")).clicked() {
                        pick = Some(self.ui_zoom + 0.1);
                    }
                    if let Some(z) = pick {
                        let z = ((z * 100.0).round() / 100.0).clamp(0.6, 2.5);
                        self.ui_zoom = z;
                        ui.ctx().set_zoom_factor(z);
                        save = true;
                    }
                });
                ui.end_row();
                ui.label("");
                ui.label(RichText::new(t("También con Ctrl + y Ctrl − (Ctrl 0 vuelve al tamaño normal).")).small().color(self.th.dim));
                ui.end_row();

                ui.label(t("Modo de la interfaz"));
                ui.horizontal(|ui| {
                    let mut simple = self.simple;
                    ui.selectable_value(&mut simple, true, t("Sencillo")).on_hover_text(t("Solo lo imprescindible para crear una canción: menos botones y opciones"));
                    ui.selectable_value(&mut simple, false, t("Avanzado")).on_hover_text(t("Todas las herramientas y ajustes"));
                    if simple != self.simple {
                        self.simple = simple;
                        save = true;
                    }
                });
                ui.end_row();

                ui.label(t("Ventanas"));
                if ui
                    .checkbox(&mut self.windows_apart, t("Abrir las herramientas en ventanas aparte"))
                    .on_hover_text(t("Cada herramienta (Preferencias, Separar instrumentos, Revisión final…) se abre en una ventana propia que puedes mover fuera de la principal y hacer tan grande como quieras. Sin marcar, flotan dentro de la ventana principal."))
                    .changed()
                {
                    save = true;
                }
                ui.end_row();
            });

            ui.separator();
            section(ui, t("Reproducción y letra"));
            egui::Grid::new("prefs_play").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(t("Seguir la reproducción"));
                ui.horizontal_wrapped(|ui| {
                    for (m, name) in [(1u8, t("Seguir: por páginas")), (2, t("Seguir: continuo")), (0, t("No seguir"))] {
                        if ui.radio_value(&mut self.follow, m, name).changed() {
                            self.follow_hold = false;
                            save = true;
                        }
                    }
                });
                ui.end_row();
                ui.label(t("Letra del karaoke"));
                if ui
                    .checkbox(&mut self.lyric_zoom, t("Letra que crece al cantar"))
                    .on_hover_text(t("La sílaba que suena va creciendo durante toda la nota mientras se rellena de color, y al terminar vuelve enseguida a su tamaño."))
                    .changed()
                {
                    save = true;
                }
                ui.end_row();
            });
            egui::CollapsingHeader::new(t("🎨 Pantalla de canto (vista previa y Modo Juego)")).id_salt("prefs_look").show(ui, |ui| self.look_ui(ui));

            ui.separator();
            section(ui, t("Editor y análisis"));
            ui.horizontal(|ui| {
                ui.label(t("Tamaño de la letra sobre las notas"));
                if ui.add(egui::Slider::new(&mut self.map_text_size, 8.0..=28.0).step_by(1.0).suffix(" pt")).changed() {
                    save = true;
                }
                if (self.map_text_size - 12.0).abs() > 0.1 && ui.small_button(t("Normal")).clicked() {
                    self.map_text_size = 12.0;
                    save = true;
                }
            });
            if ui.checkbox(&mut self.show_words, t("Mostrar las palabras de Whisper sobre la onda")).changed() {
                save = true;
            }
            if ui
                .checkbox(&mut self.keep_grid, t("Al volver a analizar una canción, mantener su BPM y su GAP"))
                .on_hover_text(t("Al analizar, las notas nuevas se colocan en la rejilla de la canción que ya tienes, con la misma resolución, en vez de cambiar el BPM por el que detecte el análisis. Si solo quieres corregir tonos sin tocar los tiempos, usa «Recalcular solo los tonos»."))
                .changed()
            {
                save = true;
            }
            if ui
                .checkbox(&mut self.pitch_colors, t("Colorear las notas según casen con la voz"))
                .changed()
            {
                save = true;
            }

            ui.separator();
            section(ui, t("Perfil"));
            if ui.button(t("👤 Exportar o importar el perfil…")).on_hover_text(t("Tus ajustes, estadísticas y proyectos recientes en un solo archivo, para hacer una copia o pasarlos a otro ordenador")).clicked() {
                self.open_profile();
            }

            ui.add_space(8.0);
            ui.label(RichText::new(t("Los cambios se guardan solos. El micrófono se elige con «⏷» junto a «Cantar», y el sonido de los tonos en «Mezcla».")).small().color(self.th.dim));
            if save {
                self.save_config();
            }
        });
        self.show_prefs = open;
    }
}
