//! «Fantasma»: another UltraStar .txt shown faintly over the map to compare with, which can be
//! moved in time and pitch on its own without touching the song being edited.

use crate::i18n::{t, tf};

use super::*;
use egui::RichText;

/// The other song, and how far it has been moved.
pub(super) struct Ghost {
    pub song: Song,
    pub name: String,
    /// seconds added to every ghost note
    pub shift_s: f64,
    /// semitones added to every ghost note
    pub shift_semi: i32,
    pub visible: bool,
    pub show_text: bool,
    /// 0.1..1: how visible the ghost notes are
    pub opacity: f32,
    /// dragging on the map moves the ghost instead of the notes
    pub move_mode: bool,
    pub show_window: bool,
    /// while dragging the ghost: where it started (pointer beat, pointer pitch, shift_s, shift_semi)
    pub drag: Option<(f64, f32, f64, i32)>,
}

pub(super) const GHOST: Color32 = Color32::from_rgb(235, 232, 255);

impl Ghost {
    /// The ghost's notes as (start second, end second, MIDI pitch, text), already moved.
    pub fn notes_secs(&self) -> impl Iterator<Item = (f64, f64, i32, &str)> + '_ {
        let p1 = self.song.duet;
        self.song.notes.iter().filter(move |n| !p1 || n.player == 0).map(move |n| {
            (
                self.song.beat_to_sec(n.start as f64) + self.shift_s,
                self.song.beat_to_sec(n.end() as f64) + self.shift_s,
                n.pitch + 60 + self.shift_semi,
                n.text.as_str(),
            )
        })
    }

    fn first_sec(&self) -> Option<f64> {
        self.song.notes.iter().map(|n| n.start).min().map(|b| self.song.beat_to_sec(b as f64))
    }
}

impl App {
    pub(super) fn open_ghost_dialog(&mut self) {
        let dialog = rfd::FileDialog::new().set_title(t("Comparar con otro .txt")).add_filter("UltraStar", &["txt"]);
        let dialog = match &self.project_dir {
            Some(d) => dialog.set_directory(d),
            None => dialog,
        };
        let Some(p) = dialog.pick_file() else { return };
        let text = match crate::textenc::read(&p) {
            Ok((text, _)) => text,
            Err(e) => {
                self.status = tf("No se pudo leer: {}", &[e.to_string()]);
                return;
            }
        };
        match Song::from_txt(&text) {
            Ok(s) if !s.notes.is_empty() => {
                let name = if s.artist.is_empty() && s.title.is_empty() {
                    p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()
                } else {
                    format!("{} - {}", s.artist, s.title)
                };
                let n = s.notes.len();
                self.ghost = Some(Ghost {
                    song: s,
                    name,
                    shift_s: 0.0,
                    shift_semi: 0,
                    visible: true,
                    show_text: true,
                    opacity: 0.6,
                    move_mode: false,
                    show_window: true,
                    drag: None,
                });
                self.status = tf("👻 Fantasma cargado: {} notas. Muévelo en la ventana «Fantasma».", &[n.to_string()]);
            }
            Ok(_) => self.status = t("Ese .txt no tiene notas").into(),
            Err(e) => self.status = tf("No se pudo leer: {}", &[e]),
        }
    }

    /// Put the ghost's first note where the song's first note is.
    fn ghost_match_start(&mut self) {
        let main = self.song.notes.iter().filter(|n| !self.song.duet || n.player == self.active_player).map(|n| n.start).min();
        let Some(g) = &mut self.ghost else { return };
        if let (Some(b), Some(gs)) = (main, g.first_sec()) {
            g.shift_s = ((self.song.beat_to_sec(b as f64) - gs) * 1000.0).round() / 1000.0;
        }
    }

    /// Put the ghost's first note at the playback cursor.
    fn ghost_to_cursor(&mut self) {
        let pos = self.player.position();
        let Some(g) = &mut self.ghost else { return };
        if let Some(gs) = g.first_sec() {
            g.shift_s = ((pos - gs) * 1000.0).round() / 1000.0;
        }
    }

    pub(super) fn ghost_window(&mut self, ctx: &egui::Context) {
        let Some(g) = &mut self.ghost else { return };
        let mut open = g.show_window;
        let mut action = 0u8;
        let dim = self.th.dim;
        egui::Window::new(t("👻 Fantasma"))
            .open(&mut open)
            .default_width(320.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(RichText::new(&g.name).strong().color(GHOST));
                ui.label(RichText::new(t("Otra canción dibujada en el mapa para comparar. Moverla no cambia tu canción.")).small().color(dim));
                ui.add_space(4.0);
                egui::Grid::new("ghost_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Tiempo"));
                    ui.horizontal(|ui| {
                        for (txt, d) in [("−1 s", -1.0), ("−0,1", -0.1)] {
                            if ui.small_button(txt).clicked() {
                                g.shift_s += d;
                            }
                        }
                        ui.add(egui::DragValue::new(&mut g.shift_s).speed(0.01).max_decimals(3).suffix(" s"));
                        for (txt, d) in [("+0,1", 0.1), ("+1 s", 1.0)] {
                            if ui.small_button(txt).clicked() {
                                g.shift_s += d;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(t("Tono"));
                    ui.horizontal(|ui| {
                        if ui.small_button(t("−8ª")).clicked() {
                            g.shift_semi -= 12;
                        }
                        if ui.small_button("−1").clicked() {
                            g.shift_semi -= 1;
                        }
                        ui.add(egui::DragValue::new(&mut g.shift_semi).range(-36..=36).suffix(t(" semitonos")));
                        if ui.small_button("+1").clicked() {
                            g.shift_semi += 1;
                        }
                        if ui.small_button(t("+8ª")).clicked() {
                            g.shift_semi += 12;
                        }
                    });
                    ui.end_row();
                    ui.label(t("Se ve"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut g.visible, t("Mostrar"));
                        ui.checkbox(&mut g.show_text, t("Letra"));
                        ui.add(egui::Slider::new(&mut g.opacity, 0.15..=1.0).show_value(false)).on_hover_text(t("Cuánto se ve"));
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.toggle_value(&mut g.move_mode, t("✋ Mover con el ratón"))
                        .on_hover_text(t("Mientras está encendido, arrastrar en el mapa mueve el fantasma (en el tiempo y de tono) en vez de tus notas"));
                    if ui.button(t("Igualar el inicio")).on_hover_text(t("Pone la primera nota del fantasma donde empieza tu canción")).clicked() {
                        action = 1;
                    }
                    if ui.button(t("📍 Al cursor")).on_hover_text(t("Pone la primera nota del fantasma en el cursor de reproducción")).clicked() {
                        action = 2;
                    }
                    if ui.button(t("Volver a 0")).clicked() {
                        g.shift_s = 0.0;
                        g.shift_semi = 0;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Cambiar de .txt…")).clicked() {
                        action = 3;
                    }
                    if ui.button(t("🗑 Quitar el fantasma")).clicked() {
                        action = 4;
                    }
                });
            });
        g.show_window = open;
        match action {
            1 => self.ghost_match_start(),
            2 => self.ghost_to_cursor(),
            3 => self.open_ghost_dialog(),
            4 => {
                self.ghost = None;
                self.status = t("Fantasma quitado").into();
            }
            _ => {}
        }
    }
}
