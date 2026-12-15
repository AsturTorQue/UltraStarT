//! Undo / redo for every change: notes, lyrics, BPM/GAP, timings and song details.
//! Instead of every action having to remember to save a copy, the song is compared with the last
//! saved step after each frame; a change becomes one step once the mouse is released (or, while
//! typing, after a short pause).

use super::*;
use egui::RichText;

pub(crate) struct Snap {
    song: Song,
    lyrics: String,
    label: &'static str,
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    base: Option<(Song, String)>,
    pending_since: Option<Instant>,
    pub show: bool,
}

const MAX_STEPS: usize = 400;

/// What kind of change happened between two versions (shown as "Deshacer: …").
fn describe(a: &Song, al: &str, b: &Song, bl: &str) -> &'static str {
    if a.notes != b.notes {
        let (na, nb) = (a.notes.len(), b.notes.len());
        if nb > na {
            return "añadir notas";
        }
        if nb < na {
            return "borrar notas";
        }
        let moved = a.notes.iter().zip(&b.notes).any(|(x, y)| x.start != y.start || x.len != y.len);
        let pitch = a.notes.iter().zip(&b.notes).any(|(x, y)| x.pitch != y.pitch);
        let text = a.notes.iter().zip(&b.notes).any(|(x, y)| x.text != y.text);
        let breaks = a.notes.iter().zip(&b.notes).any(|(x, y)| x.line_break_after != y.line_break_after);
        return if text && !moved && !pitch {
            "cambiar sílabas"
        } else if pitch && !moved {
            "cambiar el tono"
        } else if breaks && !moved && !pitch {
            "cambiar las frases"
        } else if moved {
            "mover notas"
        } else {
            "editar notas"
        };
    }
    if al != bl {
        return "editar la letra";
    }
    if a.bpm != b.bpm || a.gap != b.gap {
        return "cambiar BPM o GAP";
    }
    if a.start != b.start || a.end != b.end || a.preview_start != b.preview_start || a.medley_start != b.medley_start || a.medley_end != b.medley_end || a.video_gap != b.video_gap {
        return "cambiar los tiempos";
    }
    "cambiar los datos"
}

impl App {
    /// Forget the history (a different song was opened).
    pub(super) fn reset_history(&mut self) {
        let show = self.history.show;
        self.history = History { show, ..Default::default() };
        self.checks.quiet = false;
    }

    fn same_as_base(&self) -> bool {
        match &self.history.base {
            Some((s, l)) => *s == self.song && *l == self.lyrics,
            None => false,
        }
    }

    /// Turn the pending change (if any) into an undo step now.
    pub(super) fn history_commit(&mut self) {
        let Some((s, l)) = self.history.base.take() else {
            self.history.base = Some((self.song.clone(), self.lyrics.clone()));
            return;
        };
        if s == self.song && l == self.lyrics {
            self.history.base = Some((s, l));
            return;
        }
        let label = describe(&s, &l, &self.song, &self.lyrics);
        self.history.undo.push(Snap { song: s, lyrics: l, label });
        if self.history.undo.len() > MAX_STEPS {
            self.history.undo.remove(0);
        }
        self.history.redo.clear();
        self.history.base = Some((self.song.clone(), self.lyrics.clone()));
        self.history.pending_since = None;
        self.dirty = true;
    }

    /// Called once per frame after the interface: records finished changes.
    pub(super) fn history_tick(&mut self, ctx: &egui::Context) {
        if self.history.base.is_none() {
            self.history.base = Some((self.song.clone(), self.lyrics.clone()));
            return;
        }
        if self.same_as_base() {
            self.history.pending_since = None;
            return;
        }
        let since = *self.history.pending_since.get_or_insert_with(Instant::now);
        if ctx.input(|i| i.pointer.any_down()) {
            return; // still dragging
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        if typing && since.elapsed().as_secs_f32() < 1.5 {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            return;
        }
        self.history_commit();
    }

    fn restore(&mut self, snap: Snap) {
        self.song = snap.song;
        self.lyrics = snap.lyrics;
        self.bpm_edit = self.song.bpm;
        self.history.base = Some((self.song.clone(), self.lyrics.clone()));
        self.history.pending_since = None;
        self.selected.retain(|&i| i < self.song.notes.len());
        self.selected.clear();
        self.dirty = true;
    }

    pub(super) fn do_undo(&mut self) {
        self.history_commit();
        if let Some(snap) = self.history.undo.pop() {
            let label = snap.label;
            self.history.redo.push(Snap { song: self.song.clone(), lyrics: self.lyrics.clone(), label });
            self.restore(snap);
            self.status = tf("Deshecho: {}", &[t(label).to_string()]);
        } else {
            self.status = t("No hay nada que deshacer").into();
        }
    }

    pub(super) fn do_redo(&mut self) {
        self.history_commit();
        if let Some(snap) = self.history.redo.pop() {
            let label = snap.label;
            self.history.undo.push(Snap { song: self.song.clone(), lyrics: self.lyrics.clone(), label });
            self.restore(snap);
            self.status = tf("Rehecho: {}", &[t(label).to_string()]);
        } else {
            self.status = t("No hay nada que rehacer").into();
        }
    }

    pub(super) fn undo_label(&self) -> Option<&'static str> {
        self.history.undo.last().map(|s| s.label)
    }
    pub(super) fn redo_label(&self) -> Option<&'static str> {
        self.history.redo.last().map(|s| s.label)
    }

    /// Window listing the steps; clicking one goes back (or forward) to it.
    pub(super) fn history_window(&mut self, ctx: &egui::Context) {
        let mut open = self.history.show;
        let mut go: Option<(bool, usize)> = None; // (undo?, how many)
        egui::Window::new(t("📜 Historial de cambios")).open(&mut open).default_width(320.0).resizable(true).show(ctx, |ui| {
            ui.label(RichText::new(t("Haz clic en un paso para volver a cómo estaba la canción en ese momento. Puedes ir y volver sin perder nada.")).small().color(self.th.dim));
            ui.separator();
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                ui.vertical(|ui| {
                    // future steps (redo), most distant first
                    let nr = self.history.redo.len();
                    for (k, s) in self.history.redo.iter().enumerate() {
                        let steps = nr - k;
                        if ui.selectable_label(false, RichText::new(format!("    {}", t(s.label))).color(self.th.dim)).clicked() {
                            go = Some((false, steps));
                        }
                    }
                    ui.label(RichText::new(format!("▶ {}", t("Ahora"))).strong().color(self.th.accent));
                    let nu = self.history.undo.len();
                    for (k, s) in self.history.undo.iter().enumerate().rev() {
                        let steps = nu - k;
                        if ui.selectable_label(false, format!("    {}", t(s.label))).clicked() {
                            go = Some((true, steps));
                        }
                    }
                    if nu == 0 && nr == 0 {
                        ui.label(RichText::new(t("Todavía no hay cambios.")).color(self.th.dim));
                    }
                });
            });
        });
        self.history.show = open;
        if let Some((undo, n)) = go {
            for _ in 0..n {
                if undo {
                    self.do_undo();
                } else {
                    self.do_redo();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_say_what_changed() {
        let mut a = Song::default();
        a.notes = vec![crate::song::Note::new(0, 4, 0, "la")];
        let mut b = a.clone();
        b.notes[0].pitch = 2;
        assert_eq!(describe(&a, "", &b, ""), "cambiar el tono");
        let mut c = a.clone();
        c.notes[0].start = 2;
        assert_eq!(describe(&a, "", &c, ""), "mover notas");
        let mut d = a.clone();
        d.title = "x".into();
        assert_eq!(describe(&a, "", &d, ""), "cambiar los datos");
        assert_eq!(describe(&a, "", &a, "hola"), "editar la letra");
    }
}
