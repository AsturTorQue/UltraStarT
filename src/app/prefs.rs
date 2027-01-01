//! «⚙ Preferencias»: language, look, interface size and how the app behaves, in one window,
//! so the top bar and the menus stay light on small screens. The sections are in a column on the
//! left and the options of the chosen one on the right.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;

/// The sections of the preferences.
#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum PrefsTab {
    #[default]
    Look,
    Windows,
    Play,
    Singing,
    Editor,
    Profile,
}

impl PrefsTab {
    const ALL: [PrefsTab; 6] = [PrefsTab::Look, PrefsTab::Windows, PrefsTab::Play, PrefsTab::Singing, PrefsTab::Editor, PrefsTab::Profile];

    fn title(self) -> &'static str {
        match self {
            PrefsTab::Look => t("🌐 Idioma y aspecto"),
            PrefsTab::Windows => t("🖥 Interfaz y ventanas"),
            PrefsTab::Play => t("▶ Reproducción y letra"),
            PrefsTab::Singing => t("🎨 Pantalla de canto"),
            PrefsTab::Editor => t("✏ Editor y análisis"),
            PrefsTab::Profile => t("👤 Perfil"),
        }
    }

    fn hint(self) -> Option<&'static str> {
        match self {
            PrefsTab::Singing => Some(t("Cómo se ven la vista previa y el Modo Juego mientras se canta.")),
            PrefsTab::Profile => Some(t("Tus ajustes, estadísticas y proyectos recientes en un solo archivo, para hacer una copia o pasarlos a otro ordenador")),
            _ => None,
        }
    }
}

/// Every section with the same two columns: what it is, and its value.
fn grid(id: &'static str) -> egui::Grid {
    egui::Grid::new(id).num_columns(2).min_col_width(190.0).spacing([24.0, 14.0])
}

impl App {
    pub(super) fn prefs_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_prefs;
        Win::new(t("⚙ Preferencias")).open(&mut open).default_size([860.0, 520.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            let tab = self.prefs_tab as u8;
            self.in_two_columns(ui, ("prefs_page", tab), Self::prefs_sections, Self::prefs_page);
        });
        self.show_prefs = open;
    }

    /// The names of the sections, to go into each one.
    fn prefs_sections(&mut self, ui: &mut egui::Ui) {
        for s in PrefsTab::ALL {
            if ui.selectable_label(self.prefs_tab == s, RichText::new(s.title()).size(15.0)).clicked() {
                self.prefs_tab = s;
            }
        }
    }

    /// The options of the chosen section.
    fn prefs_page(&mut self, ui: &mut egui::Ui) {
        let (tab, dim) = (self.prefs_tab, self.th.dim);
        ui.label(RichText::new(tab.title()).size(20.0).strong().color(self.th.accent));
        if let Some(h) = tab.hint() {
            ui.label(RichText::new(h).color(dim));
        }
        ui.add_space(8.0);
        let save = match tab {
            PrefsTab::Look => self.prefs_look(ui),
            PrefsTab::Windows => self.prefs_windows(ui),
            PrefsTab::Play => self.prefs_play(ui),
            PrefsTab::Singing => {
                self.look_ui(ui);
                false
            }
            PrefsTab::Editor => self.prefs_editor(ui),
            PrefsTab::Profile => {
                if ui.button(t("👤 Exportar o importar el perfil…")).clicked() {
                    self.open_profile();
                }
                false
            }
        };
        if save {
            self.save_config();
        }
        ui.add_space(14.0);
        let note = match tab {
            PrefsTab::Play | PrefsTab::Singing => t("Los cambios se guardan solos. El micrófono se elige con «⏷» junto a «Cantar», y el sonido de los tonos en «Mezcla»."),
            _ => t("Los cambios se guardan solos."),
        };
        ui.label(RichText::new(note).small().color(dim));
    }

    // ---- each section: true when something has to be saved

    fn prefs_look(&mut self, ui: &mut egui::Ui) -> bool {
        let mut save = false;
        grid("prefs_look").show(ui, |ui| {
            ui.label(t("Idioma"));
            let cur = crate::i18n::lang();
            let mut new_lang = None;
            kit::choice(ui, "prefs_lang", 220.0, format!("🌐 {}", crate::i18n::LANGS[cur].1), crate::i18n::LANGS.iter().map(|l| format!("🌐 {}", l.1)), |ui| {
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
            kit::choice(ui, "prefs_notation", 220.0, format!("🎵 {}", name(cur)), (0..crate::song::NOTATION_KEYS.len()).map(|n| format!("🎵 {}", name(n))), |ui| {
                for n in 0..crate::song::NOTATION_KEYS.len() {
                    if ui.selectable_label(n == cur, name(n)).clicked() {
                        pick = Some(n);
                    }
                }
            })
            .on_hover_text(t("Cómo se llaman las notas en el editor, al cantar y en la tonalidad. En la alemana, B es el Si bemol y H el Si."));
            if let Some(n) = pick {
                crate::song::set_notation(n);
                save = true;
            }
            ui.end_row();

            ui.label(t("Tema de colores"));
            let cur_theme = self.theme_id;
            let mut new_theme = None;
            kit::choice(ui, "prefs_theme", 220.0, format!("🎨 {}", cur_theme.name()), ThemeId::ALL.map(|x| format!("🎨 {}", x.name())), |ui| {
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
                kit::choice(ui, "prefs_zoom", 100.0, format!("{:.0} %", self.ui_zoom * 100.0), ["200 %"], |ui| {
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
        });
        save
    }

    fn prefs_windows(&mut self, ui: &mut egui::Ui) -> bool {
        let mut save = false;
        grid("prefs_ui").show(ui, |ui| {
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
        save
    }

    fn prefs_play(&mut self, ui: &mut egui::Ui) -> bool {
        let mut save = false;
        grid("prefs_play").show(ui, |ui| {
            ui.label(t("Seguir la reproducción"));
            ui.vertical(|ui| {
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
        save
    }

    fn prefs_editor(&mut self, ui: &mut egui::Ui) -> bool {
        let mut save = false;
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
        save
    }
}
