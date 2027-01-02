//! The panel on the right of the editor: the chosen note, how it sounds, what can be done with
//! it, what is left to review and the figures of the song. Made of the same boxes as the one on
//! the left.

use super::kit::{self, Tile};
use super::ui::{card, open_card};
use super::*;
use egui::{RichText, Sense};

/// How wide the panel starts.
pub(super) const RIGHT_W: f32 = 300.0;

/// What a button does to the chosen notes.
#[derive(Clone, Copy)]
enum Do {
    Kind(NoteKind),
    Break,
    Split,
    Cut,
    Merge,
    Pitch,
    Octave(i32),
    Vibrato,
}

impl App {
    pub(super) fn right_panel(&mut self, ctx: &egui::Context) {
        if !self.panel_folded(foldpanels::Side::Right) {
            self.right_panel_open(ctx);
        }
        self.fold_strip(ctx, foldpanels::Side::Right);
    }

    fn right_panel_open(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("right").resizable(true).default_width(RIGHT_W).min_width(260.0).show(ctx, |ui| {
            let r = ui.max_rect();
            self.anchor("right", r);
            kit::panel_style(ui);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // room for the scroll bar
                ui.set_max_width(ui.available_width() - 8.0);
                ui.add_space(6.0);
                let dim = self.th.dim;
                let sel = self.sel_vec();
                if sel.len() != 1 || self.inspector_undo_for != sel.first().cloned() {
                    self.inspector_undo_for = None;
                }
                if !self.simple {
                    // (the button «Mezcla» of the bar below opens it too)
                    let mut open = self.show_mixer;
                    if open_card(ui, t("🔊 Mezcla y comparación de tono"), Some(t("Ajusta qué se oye para comparar el tono de cada nota con la voz.")), dim, &mut open, |ui| self.mixer_panel(ui)) {
                        self.show_mixer = open;
                        self.save_config();
                    }
                }
                card(ui, &format!("🎵 {}", t("Nota")), None, dim, |ui| self.note_card(ui, &sel));
                if !sel.is_empty() {
                    card(ui, &format!("🎧 {}", t("Comparar con el audio")), None, dim, |ui| self.compare_panel(ui));
                    card(ui, t("✏ Cambiar la nota"), None, dim, |ui| self.note_actions(ui, &sel));
                    card(ui, &format!("📝 {}", t("Letra en las notas")), None, dim, |ui| self.lyric_tools(ui));
                }
                if !self.song.notes.is_empty() {
                    card(ui, &format!("🔎 {}", t("Revisión")), None, dim, |ui| {
                        self.review_panel(ui);
                        self.tips_panel(ui);
                    });
                }
                if self.simple {
                    return;
                }
                self.phrase_review_panel(ui);
                card(ui, &format!("📋 {}", t("Resumen")), None, dim, |ui| self.song_figures(ui));
                card(ui, &format!("🎨 {}", t("Colores")), None, dim, |ui| self.colour_legend(ui));
            });
        });
    }

    /// The chosen note: its syllable, kind, pitch and times.
    fn note_card(&mut self, ui: &mut egui::Ui, sel: &[usize]) {
        let dim = self.th.dim;
        let &[i] = sel else {
            if sel.is_empty() {
                ui.label(RichText::new(t("Haz clic en una nota para editarla.\nDoble clic en un hueco crea una nota.\nArrastra en vacío para seleccionar varias.")).color(dim));
            } else {
                ui.label(RichText::new(tf("{} notas seleccionadas", &[sel.len().to_string()])).strong());
                self.fit_button(ui);
            }
            return;
        };
        let before = self.song.notes[i].clone();
        let mut n = before.clone();
        egui::Grid::new("note").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            let name = |ui: &mut egui::Ui, text: &str| {
                ui.label(RichText::new(text).color(dim));
            };
            name(ui, t("Sílaba"));
            ui.add(egui::TextEdit::singleline(&mut n.text).desired_width(f32::INFINITY));
            ui.end_row();
            name(ui, t("Tipo"));
            kit::choice(ui, "kind", 100.0, n.kind.label(), NoteKind::ALL.map(|k| k.label()), |ui| {
                for k in NoteKind::ALL {
                    ui.selectable_value(&mut n.kind, k, k.label());
                }
            });
            ui.end_row();
            name(ui, t("Tono"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut n.pitch).range(-48..=48));
                ui.label(RichText::new(song::midi_name(n.pitch + 60)).strong());
            });
            ui.end_row();
            name(ui, t("Inicio (pulso)"));
            ui.add(egui::DragValue::new(&mut n.start));
            ui.end_row();
            name(ui, t("Duración"));
            ui.add(egui::DragValue::new(&mut n.len).range(1..=10000));
            ui.end_row();
            name(ui, t("Tiempo"));
            ui.label(format!("{} – {}", fmt_time(self.song.beat_to_sec(n.start as f64)), fmt_time(self.song.beat_to_sec(n.end() as f64))));
            ui.end_row();
        });
        ui.checkbox(&mut n.line_break_after, t("Fin de frase"));
        if self.song.duet {
            kit::segmented(ui, &mut n.player, &[(0, t("Cantante 1")), (1, t("Cantante 2"))]);
        }
        let list = [Tile::new(true, t("fin de palabra"), t("Añade el espacio que separa palabras")), Tile::new(false, "~", t("Continúa la sílaba anterior"))];
        match kit::tiles(ui, &self.th, &list) {
            Some(true) if !n.text.ends_with(' ') => n.text.push(' '),
            Some(false) => n.text = "~".into(),
            _ => {}
        }
        if n != before {
            // coalesce typing into one undo step per note
            if self.inspector_undo_for != Some(i) {
                self.push_undo();
                self.inspector_undo_for = Some(i);
            }
            self.dirty = true;
            let moved = n.start != before.start || n.player != before.player;
            self.song.notes[i] = n;
            if moved {
                self.resort_keep_selection();
            }
        }
        if self.silent_set().contains(&i) {
            if let Some(why) = self.silent_reason(i) {
                let red = Color32::from_rgb(235, 80, 80);
                kit::notice(ui, red, |ui| {
                    ui.label(RichText::new(t("🔴 Nota sin voz")).strong().color(red));
                    ui.add(egui::Label::new(RichText::new(why).small()).wrap());
                });
            }
        }
        self.fit_button(ui);
    }

    fn fit_button(&mut self, ui: &mut egui::Ui) {
        if kit::main_button(ui, &self.th, true, t("🎯 Ajustar a la voz (A)")).on_hover_text(t("Alarga, acorta o mueve la nota para que cubra justo lo que canta la voz")).clicked() {
            self.fit_selected_to_voice();
        }
    }

    /// Everything that can be done with the chosen notes (each one with its key).
    fn note_actions(&mut self, ui: &mut egui::Ui, sel: &[usize]) {
        // (the chosen notes may have changed in the boxes above)
        let sel: Vec<usize> = sel.iter().copied().filter(|&i| i < self.song.notes.len()).collect();
        let all_are = |k: NoteKind| !sel.is_empty() && sel.iter().all(|&i| self.song.notes[i].kind == k);
        let kind = |k: NoteKind, text: &'static str| Tile::new(Do::Kind(k), text, "").on(all_are(k));
        let playhead = self.song.sec_to_beat(self.player.position()).round() as i32;
        let can_cut = matches!(sel[..], [i] if playhead > self.song.notes[i].start && playhead < self.song.notes[i].end());
        let merge_tip = if sel.len() == 1 { t("Une esta nota con la siguiente; las sílabas se juntan") } else { t("Une las notas seleccionadas en una; las sílabas se juntan") };
        let mut list = vec![];
        if !self.simple {
            list.push(kind(NoteKind::Normal, t("Normal (N)")));
        }
        list.push(kind(NoteKind::Golden, t("Dorada (G)")));
        if !self.simple {
            list.push(kind(NoteKind::Freestyle, t("Libre (F)")));
            list.push(kind(NoteKind::Rap, t("Rap (R)")));
        }
        list.push(Tile::new(Do::Split, t("Dividir (S)"), t("Parte la nota en dos mitades")));
        list.push(Tile::new(Do::Merge, t("Unir (M)"), merge_tip));
        list.push(Tile::new(Do::Cut, t("✂ Cortar aquí (K)"), t("Parte la nota justo en la posición de reproducción (la línea rosa)")).ready(can_cut));
        list.push(Tile::new(Do::Break, t("Fin de frase (L)"), ""));
        if !self.simple {
            list.push(Tile::new(Do::Octave(1), t("Frase +8va"), t("Sube una octava toda la frase de esta nota")));
            list.push(Tile::new(Do::Octave(-1), t("Frase −8va"), t("Baja una octava toda la frase de esta nota")));
        }
        list.push(Tile::new(Do::Pitch, t("Tono del audio (P)"), ""));
        if !self.simple && sel.len() > 1 {
            list.push(Tile::new(Do::Vibrato, t("Juntar vibrato"), t("Une en una sola nota las notas seguidas del mismo tono sin sílaba propia")));
        }
        match kit::tiles(ui, &self.th, &list) {
            Some(Do::Kind(k)) => self.set_kind(k),
            Some(Do::Break) => self.toggle_break(),
            Some(Do::Split) => self.split_selected(),
            Some(Do::Cut) => self.cut_at_playhead(),
            Some(Do::Merge) => self.merge_selected(),
            Some(Do::Pitch) => self.repitch(true),
            Some(Do::Octave(d)) => self.phrase_octave(d),
            Some(Do::Vibrato) => self.join_vibrato(),
            None => {}
        }
        let red = Color32::from_rgb(235, 80, 80);
        let size = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
        if ui.add_sized(size, egui::Button::new(RichText::new(t("Borrar")).color(red)).stroke(egui::Stroke::new(1.0_f32, red.gamma_multiply(0.5)))).clicked() {
            self.delete_selected();
        }
    }

    /// The figures of the song.
    fn song_figures(&self, ui: &mut egui::Ui) {
        let notes = &self.song.notes;
        let lines = self.song.lines(0).len() + if self.song.duet { self.song.lines(1).len() } else { 0 };
        let golden: i32 = notes.iter().filter(|n| matches!(n.kind, NoteKind::Golden | NoteKind::RapGolden)).map(|n| n.len).sum();
        let total = notes.iter().map(|n| n.len).sum::<i32>().max(1);
        let mut rows = vec![
            (t("Notas"), notes.len().to_string()),
            (t("Frases"), lines.to_string()),
            (t("Doradas"), tf("{}% de los pulsos", &[format!("{:.0}", 100.0 * golden as f32 / total as f32)])),
        ];
        if let (Some(lo), Some(hi)) = (notes.iter().map(|n| n.pitch).min(), notes.iter().map(|n| n.pitch).max()) {
            rows.push((t("Rango"), format!("{} – {}", song::midi_name(lo + 60), song::midi_name(hi + 60))));
        }
        rows.push((t("BPM / GAP"), format!("{:.2} / {} ms", self.song.bpm, self.song.gap)));
        ui.spacing_mut().interact_size.y = 0.0;
        egui::Grid::new("stats").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            for (name, value) in rows {
                ui.label(RichText::new(name).color(self.th.dim));
                ui.label(value);
                ui.end_row();
            }
        });
    }

    /// What each colour of the map is.
    fn colour_legend(&self, ui: &mut egui::Ui) {
        ui.spacing_mut().interact_size.y = 0.0;
        for (c, name) in [
            (NOTE_BLUE, t("Normal")),
            (GOLD, t("Dorada (más puntos)")),
            (FREE, t("Libre (sin puntuar)")),
            (RAP, t("Rap")),
            (RAPG, t("Rap dorado")),
            (PITCH_CURVE, t("Tono detectado en el audio")),
        ] {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, c);
                ui.label(name);
            });
        }
        self.inst_ghosts_legend(ui);
    }
}
