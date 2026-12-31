//! «Fantasma»: another UltraStar .txt shown faintly over the map to compare with, which can be
//! moved in time and pitch on its own without touching the song being edited. Once it fits, its
//! notes can be passed to the song: phrase by phrase, all of them, or only their tones.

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

    /// The ghost's notes that are drawn (singer 1 of a duet).
    fn drawn(&self) -> impl Iterator<Item = &Note> + '_ {
        let p1 = self.song.duet;
        self.song.notes.iter().filter(move |n| !p1 || n.player == 0)
    }

    /// Where each ghost phrase starts and ends, in seconds (already moved).
    pub fn phrases_secs(&self) -> Vec<(f64, f64)> {
        self.song
            .lines(0)
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let a = &self.song.notes[l[0]];
                let b = &self.song.notes[*l.last().unwrap()];
                (self.song.beat_to_sec(a.start as f64) + self.shift_s, self.song.beat_to_sec(b.end() as f64) + self.shift_s)
            })
            .collect()
    }

    fn first_sec(&self) -> Option<f64> {
        self.song.notes.iter().map(|n| n.start).min().map(|b| self.song.beat_to_sec(b as f64))
    }
}

/// The ghost notes from `from` to `to` seconds (moved) as notes of `song` for `player`.
pub(super) fn ghost_as_notes(g: &Ghost, song: &Song, player: u8, from: f64, to: f64) -> Vec<Note> {
    let mut out: Vec<Note> = vec![];
    for n in g.drawn() {
        let s0 = g.song.beat_to_sec(n.start as f64) + g.shift_s;
        let s1 = g.song.beat_to_sec(n.end() as f64) + g.shift_s;
        if s0 < from - 1e-6 || s0 >= to - 1e-6 {
            continue;
        }
        let b0 = song.sec_to_beat(s0).round() as i32;
        let b1 = (song.sec_to_beat(s1).round() as i32).max(b0 + 1);
        let mut m = n.clone();
        m.start = b0;
        m.len = b1 - b0;
        m.pitch = n.pitch + g.shift_semi;
        m.player = player;
        // two short notes landing on the same beat: the second one starts after the first
        if let Some(prev) = out.last_mut() {
            if prev.end() > m.start {
                prev.len = (m.start - prev.start).max(1);
                if prev.end() > m.start {
                    m.start = prev.end();
                    m.len = m.len.max(1);
                }
            }
        }
        out.push(m);
    }
    out
}

impl App {
    /// Pass ghost notes to the song: the phrase at the cursor (or the next one), or all of them.
    /// The singer's notes in that stretch are replaced.
    pub(super) fn ghost_take(&mut self, phrase_only: bool) {
        let Some(g) = &self.ghost else { return };
        let phrases = g.phrases_secs();
        let (from, to, next) = if phrase_only {
            let pos = self.player.position();
            let Some(k) = phrases.iter().position(|&(_, b)| b > pos + 0.01) else {
                self.status = t("No quedan frases del fantasma después del cursor").into();
                return;
            };
            (phrases[k].0, phrases[k].1, phrases.get(k + 1).map(|p| p.0))
        } else {
            (f64::MIN, f64::MAX, None)
        };
        let p = self.active_player;
        let notes = ghost_as_notes(g, &self.song, p, from, to);
        if notes.is_empty() {
            return;
        }
        self.push_undo();
        let (b0, b1) = (notes[0].start, notes.last().map(super::super::song::Note::end).unwrap_or(0));
        let before = self.song.notes.len();
        if phrase_only {
            self.song.notes.retain(|n| n.player != p || n.end() <= b0 || n.start >= b1);
        } else {
            self.song.notes.retain(|n| n.player != p);
        }
        let replaced = before - self.song.notes.len();
        let count = notes.len();
        let mut notes = notes;
        if phrase_only {
            if let Some(last) = notes.last_mut() {
                last.line_break_after = true;
            }
        }
        self.song.notes.extend(notes);
        self.song.sort_notes();
        if phrase_only {
            // the phrase before ends before this one
            if let Some(i) = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == p && self.song.notes[i].end() <= b0).max_by_key(|&i| self.song.notes[i].start) {
                self.song.notes[i].line_break_after = true;
            }
            self.selected = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == p && self.song.notes[i].start >= b0 && self.song.notes[i].end() <= b1).collect();
            // ready for the next phrase
            if let (Some(t0), false) = (next, self.player.playing) {
                self.player.seek_paused(t0.max(0.0));
            }
        } else {
            self.selected.clear();
        }
        self.status = tf("{} notas del fantasma pasadas a tu canción (sustituyen a {}). Ctrl+Z lo deshace.", &[count.to_string(), replaced.to_string()]);
    }

    /// Give the selected notes (or all of the singer's) the tone of the ghost note that sounds at
    /// the same time; times and lyrics stay.
    pub(super) fn ghost_take_tones(&mut self) {
        let Some(g) = &self.ghost else { return };
        let ghost: Vec<(f64, f64, i32)> = g.notes_secs().map(|(a, b, m, _)| (a, b, m - 60)).collect();
        let p = self.active_player;
        let mut targets: Vec<usize> = self.sel_vec().into_iter().filter(|&i| self.song.notes[i].player == p).collect();
        if targets.is_empty() {
            targets = self.player_note_indices();
        }
        let mut changes = vec![];
        for &i in &targets {
            let n = &self.song.notes[i];
            let (a, b) = (self.song.beat_to_sec(n.start as f64), self.song.beat_to_sec(n.end() as f64));
            let best = ghost.iter().map(|&(ga, gb, gp)| (b.min(gb) - a.max(ga), gp)).filter(|x| x.0 > 0.0).max_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((_, gp)) = best {
                if gp != n.pitch {
                    changes.push((i, gp));
                }
            }
        }
        if changes.is_empty() {
            self.status = t("Ya tienen el tono del fantasma (o no suena ninguna nota suya a la vez)").into();
            return;
        }
        self.push_undo();
        for &(i, gp) in &changes {
            self.song.notes[i].pitch = gp;
        }
        self.status = tf("{} notas con el tono del fantasma (sus tiempos y letra no cambian). Ctrl+Z lo deshace.", &[changes.len().to_string()]);
    }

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
        Win::new(t("👻 Fantasma"))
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
                ui.label(RichText::new(t("Pasar a tu canción")).strong());
                ui.label(RichText::new(t("Encájalo antes en tiempo y tono. Las notas que tengas en ese tramo se sustituyen; Ctrl+Z lo deshace.")).small().color(dim));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t("⬇ Esta frase")).on_hover_text(t("Pasa la frase del fantasma que está en el cursor (o la siguiente) y deja el cursor en la otra: púlsalo varias veces para ir frase a frase")).clicked() {
                        action = 5;
                    }
                    if ui.button(t("⬇ Todas las notas")).on_hover_text(t("Cambia todas las notas del cantante que ves por las del fantasma")).clicked() {
                        action = 6;
                    }
                    if ui.button(t("🎵 Solo los tonos")).on_hover_text(t("Pone a tus notas marcadas (o a todas) el tono de la nota del fantasma que suena a la vez; sus tiempos y su letra no cambian")).clicked() {
                        action = 7;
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
            5 => self.ghost_take(true),
            6 => self.ghost_take(false),
            7 => self.ghost_take_tones(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_notes_land_at_the_same_seconds() {
        let mut other = Song::default();
        other.bpm = 150.0;
        other.gap = 2000.0;
        let mut a = Note::new(10, 4, 3, "la ");
        a.line_break_after = true;
        other.notes = vec![a, Note::new(20, 2, 5, "sol")];
        let g = Ghost { song: other, name: String::new(), shift_s: 0.5, shift_semi: -12, visible: true, show_text: true, opacity: 0.6, move_mode: false, show_window: true, drag: None };
        let mut song = Song::default();
        song.bpm = 300.0;
        song.gap = 1000.0;
        assert_eq!(g.phrases_secs().len(), 2);
        // first phrase only: 2 + 1 + 0.5 = 3.5 s → beat 50, 0.4 s long → 8 beats, an octave lower
        let (a, b) = g.phrases_secs()[0];
        let n = ghost_as_notes(&g, &song, 1, a, b);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].start, n[0].len, n[0].pitch, n[0].player), (50, 8, -9, 1));
        assert_eq!(ghost_as_notes(&g, &song, 0, f64::MIN, f64::MAX).len(), 2);
    }
}
