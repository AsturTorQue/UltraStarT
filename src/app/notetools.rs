//! Editor tools seen in other karaoke editors, written here from scratch:
//! - copy, cut and paste notes (Ctrl+C / Ctrl+X / Ctrl+V), and paste only their melody
//!   (Ctrl+Mayús+V) onto other notes: handy for a chorus that is sung the same way again;
//! - search and replace in the lyrics, even when a word is split into several notes;
//! - split a duet into two songs, or join another song as the second singer.

use super::*;
use egui::RichText;

#[derive(Default)]
pub(crate) struct FindState {
    pub show: bool,
    pub find: String,
    pub with: String,
    pub case: bool,
    pub both: bool,
}

// ------------------------------------------------------------------ notes as text

/// The notes as UltraStar lines, beats counted from the first one: they can be pasted in
/// another song, in this app or in any text editor.
pub(crate) fn notes_to_text(notes: &[Note]) -> String {
    let Some(first) = notes.iter().map(|n| n.start).min() else { return String::new() };
    let mut s = String::new();
    for n in notes {
        s.push_str(&format!("{} {} {} {} {}\n", n.kind.symbol(), n.start - first, n.len, n.pitch, n.text));
        if n.line_break_after {
            s.push_str(&format!("- {}\n", n.end() - first));
        }
    }
    s
}

/// Notes read from UltraStar lines (": 12 4 5 la"); anything else is ignored.
pub(crate) fn notes_from_text(text: &str) -> Vec<Note> {
    let mut out: Vec<Note> = vec![];
    for line in text.lines() {
        let line = line.trim_end_matches(['\r', '\n']);
        let mut chars = line.chars();
        let Some(c) = chars.next() else { continue };
        if c == '-' {
            if let Some(last) = out.last_mut() {
                last.line_break_after = true;
            }
            continue;
        }
        let Some(kind) = NoteKind::from_symbol(c) else { continue };
        // three numbers, then the syllable as it is (its spaces count)
        let mut rest = chars.as_str();
        let mut nums = [0i32; 3];
        let mut ok = true;
        for v in nums.iter_mut() {
            let r = rest.trim_start_matches(' ');
            let end = r.find(' ').unwrap_or(r.len());
            match r[..end].parse::<i32>() {
                Ok(x) => *v = x,
                Err(_) => {
                    ok = false;
                    break;
                }
            }
            rest = &r[end..];
        }
        // (text from anywhere can be pasted: numbers no song has are not notes)
        if !ok || nums.iter().any(|n| n.unsigned_abs() > 10_000_000) {
            continue;
        }
        let text = rest.strip_prefix(' ').unwrap_or(rest);
        let mut n = Note::new(nums[0], nums[1], nums[2], text);
        n.kind = kind;
        out.push(n);
    }
    out
}

// ------------------------------------------------------------------ search in the lyrics

/// One place found: the pieces of syllable it takes (syllable, byte range in it).
pub(crate) type Pieces = Vec<(usize, std::ops::Range<usize>)>;

/// Where `find` is in the lyrics of these syllables (in order): for each time it is found, the
/// pieces of syllable it takes (syllable, byte range in it). A word split into several notes is
/// found too; a phrase end counts as a space, and «~» syllables are skipped.
pub(crate) fn find_in_syllables(syls: &[(&str, bool)], find: &str, case: bool) -> Vec<Pieces> {
    let fold = |c: char| if case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let want: Vec<char> = find.chars().map(fold).collect();
    if want.is_empty() {
        return vec![];
    }
    // the whole lyrics, one char at a time, with the syllable and bytes it comes from
    type From = Option<(usize, usize, usize)>;
    let mut stream: Vec<(char, From)> = vec![];
    for (k, (text, phrase_end)) in syls.iter().enumerate() {
        if text.trim() != "~" {
            for (b, c) in text.char_indices() {
                stream.push((fold(c), Some((k, b, b + c.len_utf8()))));
            }
        }
        if *phrase_end {
            stream.push((' ', None));
        }
    }
    let mut out = vec![];
    let mut i = 0;
    while i + want.len() <= stream.len() {
        if stream[i..i + want.len()].iter().zip(&want).all(|(a, b)| a.0 == *b) {
            let mut pieces: Pieces = vec![];
            for (_, at) in &stream[i..i + want.len()] {
                let Some((k, b0, b1)) = *at else { continue };
                match pieces.last_mut() {
                    Some((pk, r)) if *pk == k && r.end == b0 => r.end = b1,
                    _ => pieces.push((k, b0..b1)),
                }
            }
            if !pieces.is_empty() {
                out.push(pieces);
            }
            i += want.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Replace one place found: the new text goes in the first piece, the others are emptied
/// (a syllable left empty becomes «~», held from the one before).
pub(crate) fn replace_pieces(texts: &mut [String], pieces: &[(usize, std::ops::Range<usize>)], with: &str) {
    for (j, (k, r)) in pieces.iter().enumerate().rev() {
        let had = !texts[*k].trim().is_empty();
        texts[*k].replace_range(r.clone(), if j == 0 { with } else { "" });
        if had && texts[*k].trim().is_empty() {
            let space = texts[*k].ends_with(' ');
            texts[*k] = if space { "~ ".into() } else { "~".into() };
        }
    }
}

impl App {
    // -------------------------------------------------------------- copy and paste

    /// Ctrl+C / Ctrl+X: the selected notes of the singer shown.
    pub(super) fn copy_notes(&mut self, ctx: &egui::Context, cut: bool) {
        let mut sel = self.sel_vec();
        sel.sort_by_key(|&i| (self.song.notes[i].player, self.song.notes[i].start));
        if sel.is_empty() {
            self.status = t("Selecciona primero las notas que quieres copiar").into();
            return;
        }
        let clip: Vec<Note> = sel.iter().map(|&i| self.song.notes[i].clone()).collect();
        ctx.copy_text(notes_to_text(&clip));
        self.note_clip = clip;
        if cut {
            self.delete_selected();
            self.status = tf("{} notas cortadas: haz clic en un hueco del mapa donde quieras ponerlas (puede ser lejos, o en la otra vista) y pulsa Ctrl+V", &[self.note_clip.len().to_string()]);
        } else {
            self.status = tf("{} notas copiadas: haz clic en un hueco del mapa donde quieras ponerlas (puede ser lejos, o en la otra vista) y pulsa Ctrl+V; o Ctrl+Mayús+V para poner solo su melodía en las notas marcadas", &[self.note_clip.len().to_string()]);
        }
    }

    /// The notes to paste: the ones in the clipboard text if it has UltraStar notes, else the last ones copied here.
    fn clip_from(&self, text: Option<&str>) -> Vec<Note> {
        let from_text = text.map(notes_from_text).unwrap_or_default();
        if from_text.is_empty() {
            self.note_clip.clone()
        } else {
            from_text
        }
    }

    /// The beat where the play line is.
    pub(super) fn play_beat(&self) -> i32 {
        self.song.sec_to_beat(self.player.position()).round() as i32
    }

    /// Ctrl+V: the copied notes from the play line on, for the singer shown. The notes that
    /// were there (in the same stretch) are replaced.
    pub(super) fn paste_notes(&mut self, text: Option<&str>) {
        let clip = self.clip_from(text);
        let Some(first) = clip.iter().map(|n| n.start).min() else {
            self.status = t("No hay notas copiadas: selecciona unas y pulsa Ctrl+C").into();
            return;
        };
        // where you said: the place clicked in the map, else where the pointer is over the map,
        // else the play line
        let at = self.paste_mark.take().or(self.map_hover_beat.map(|b| b.floor() as i32)).unwrap_or_else(|| self.play_beat()).max(0);
        let span_end = clip.iter().map(super::super::song::Note::end).max().unwrap_or(first) - first + at;
        self.push_undo();
        let p = self.active_player;
        let before = self.song.notes.len();
        self.song.notes.retain(|n| n.player != p || n.end() <= at || n.start >= span_end);
        let replaced = before - self.song.notes.len();
        let mut placed = vec![];
        let kept = self.song.notes.len();
        // the pasted notes are their own phrase(s): the note before them ends its phrase, and
        // their last one ends theirs if the song goes on after them
        let follows = self.song.notes.iter().any(|n| n.player == p && n.start >= span_end);
        if let Some(prev) = self.song.notes.iter_mut().filter(|n| n.player == p && n.start < at).max_by_key(|n| n.start) {
            prev.line_break_after = true;
        }
        for n in &clip {
            let mut m = n.clone();
            m.start = n.start - first + at;
            m.player = p;
            placed.push((m.start, m.len));
            self.song.notes.push(m);
        }
        if let Some(last) = self.song.notes[kept..].iter_mut().max_by_key(|n| n.start) {
            last.line_break_after = follows;
        }
        self.song.sort_notes();
        self.selected = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == p && placed.contains(&(self.song.notes[i].start, self.song.notes[i].len))).collect();
        self.status = if replaced > 0 {
            tf("{} notas pegadas (en lugar de las {} que había ahí). Ctrl+Z lo deshace.", &[clip.len().to_string(), replaced.to_string()])
        } else {
            tf("{} notas pegadas. Ctrl+Z lo deshace.", &[clip.len().to_string()])
        };
    }

    /// Ctrl+Mayús+V: only the tones of the copied notes, in order, on the selected notes (or on
    /// the ones from the play line on); their times and syllables stay.
    pub(super) fn paste_melody(&mut self, text: Option<&str>) {
        let mut clip = self.clip_from(text);
        if clip.is_empty() {
            self.status = t("No hay notas copiadas: selecciona unas y pulsa Ctrl+C").into();
            return;
        }
        clip.sort_by_key(|n| n.start);
        let p = self.active_player;
        let mut targets: Vec<usize> = self.sel_vec().into_iter().filter(|&i| self.song.notes[i].player == p).collect();
        if targets.is_empty() {
            let at = self.play_beat();
            targets = self.player_note_indices().into_iter().filter(|&i| self.song.notes[i].start >= at).take(clip.len()).collect();
        }
        targets.sort_by_key(|&i| self.song.notes[i].start);
        if targets.is_empty() {
            self.status = t("Marca las notas que deben llevar esa melodía").into();
            return;
        }
        self.push_undo();
        let n = targets.len().min(clip.len());
        for (k, &i) in targets.iter().take(n).enumerate() {
            self.song.notes[i].pitch = clip[k].pitch;
        }
        self.selected = targets.iter().take(n).copied().collect();
        self.status = tf("Melodía pegada en {} notas (sus tiempos y sílabas no cambian)", &[n.to_string()]);
    }

    // -------------------------------------------------------------- search and replace

    /// The notes searched, in order: the singer shown (or both).
    pub(super) fn find_notes(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.song.notes.len()).filter(|&i| self.find.both || self.song.notes[i].player == self.active_player).collect();
        v.sort_by_key(|&i| (self.song.notes[i].player, self.song.notes[i].start));
        v
    }

    pub(super) fn find_matches(&self, idx: &[usize]) -> Vec<Pieces> {
        let syls: Vec<(&str, bool)> = idx
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let n = &self.song.notes[i];
                let next_other = idx.get(k + 1).map(|&j| self.song.notes[j].player != n.player).unwrap_or(true);
                (n.text.as_str(), n.line_break_after || next_other)
            })
            .collect();
        find_in_syllables(&syls, &self.find.find, self.find.case)
    }

    /// Replace one place (Some) or all of them (None).
    pub(super) fn find_replace(&mut self, which: Option<usize>) {
        let idx = self.find_notes();
        let found = self.find_matches(&idx);
        if found.is_empty() {
            return;
        }
        self.push_undo();
        let mut texts: Vec<String> = idx.iter().map(|&i| self.song.notes[i].text.clone()).collect();
        let with = self.find.with.clone();
        let list: Vec<&Pieces> = match which {
            Some(w) => found.get(w).into_iter().collect(),
            None => found.iter().collect(),
        };
        // from the end, so the places still to do keep their positions
        for pieces in list.iter().rev() {
            replace_pieces(&mut texts, pieces, &with);
        }
        for (k, &i) in idx.iter().enumerate() {
            self.song.notes[i].text = std::mem::take(&mut texts[k]);
        }
        self.lyrics = song::lyrics_from_notes(&self.song, self.active_player);
        self.status = tf("Cambiado en {} sitios. Ctrl+Z lo deshace.", &[list.len().to_string()]);
    }

    pub(super) fn find_window(&mut self, ctx: &egui::Context) {
        if !self.find.show {
            return;
        }
        let dim = self.th.dim;
        let mut open = true;
        let (mut go_to, mut one, mut all) = (None, None, false);
        let idx = self.find_notes();
        let found = self.find_matches(&idx);
        Win::new(t("🔎 Buscar y reemplazar en la letra"))
            .id(egui::Id::new("find_window"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_width(420.0)
            .default_pos(ctx.screen_rect().center() - Vec2::new(210.0, 200.0))
            .show(ctx, |ui| {
                egui::Grid::new("find_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Buscar"));
                    ui.add(egui::TextEdit::singleline(&mut self.find.find).desired_width(260.0));
                    ui.end_row();
                    ui.label(t("Cambiar por"));
                    ui.add(egui::TextEdit::singleline(&mut self.find.with).desired_width(260.0));
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.find.case, t("Distinguir mayúsculas"));
                    if self.song.duet {
                        ui.checkbox(&mut self.find.both, t("En los dos cantantes"));
                    }
                });
                ui.label(RichText::new(t("Encuentra también las palabras partidas en varias notas: el texto nuevo va en la primera y las demás quedan como «~» (alargan la anterior).")).small().color(dim));
                ui.separator();
                if self.find.find.is_empty() {
                    ui.label(RichText::new(t("Escribe lo que buscas.")).color(dim));
                } else if found.is_empty() {
                    ui.label(RichText::new(t("No está en la letra.")).color(dim));
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tf("Está {} veces", &[found.len().to_string()])).strong());
                        if ui.button(t("Cambiar todas")).clicked() {
                            all = true;
                        }
                    });
                    egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (m, pieces) in found.iter().enumerate().take(300) {
                            let first = idx[pieces[0].0];
                            // the phrase it is in
                            let p = self.song.notes[first].player;
                            let phrase: String = self
                                .song
                                .lines(p)
                                .into_iter()
                                .find(|l| l.contains(&first))
                                .map(|l| l.iter().map(|&i| self.song.notes[i].text.trim_matches('~')).collect::<String>())
                                .unwrap_or_default();
                            ui.horizontal(|ui| {
                                if ui.small_button(t("Ver")).clicked() {
                                    go_to = Some(m);
                                }
                                if ui.small_button(t("Cambiar")).clicked() {
                                    one = Some(m);
                                }
                                ui.label(phrase.trim());
                            });
                        }
                    });
                }
            });
        if !open {
            self.find.show = false;
        }
        if let Some(m) = go_to {
            let notes: Vec<usize> = found[m].iter().map(|(k, _)| idx[*k]).collect();
            self.selected = notes.iter().copied().collect();
            let n = &self.song.notes[notes[0]];
            self.active_player = n.player;
            self.view.scroll_beat = n.start as f64 - 12.0;
            self.view.pitch_top = n.pitch as f32 + 60.0 + 8.0;
            if !self.player.playing {
                self.player.seek_paused(self.song.beat_to_sec(n.start as f64).max(0.0));
            }
        }
        if let Some(m) = one {
            self.find_replace(Some(m));
        } else if all {
            self.find_replace(None);
        }
    }

    // -------------------------------------------------------------- duets

    /// Save each singer of the duet as a song of its own, next to this one.
    pub(super) fn split_duet(&mut self) {
        let has = |p: u8| self.song.notes.iter().any(|n| n.player == p);
        if !(self.song.duet && has(0) && has(1)) {
            self.status = t("Esta canción no es un dueto con dos cantantes").into();
            return;
        }
        let start_dir = self.txt_path.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf)).or_else(|| self.project_dir.clone());
        let mut dlg = rfd::FileDialog::new().set_title(t("¿Dónde se guardan las dos canciones? (mejor en la carpeta de la canción, con su audio)"));
        if let Some(d) = &start_dir {
            dlg = dlg.set_directory(d);
        }
        let Some(dir) = dlg.pick_folder() else { return };
        let mut saved = vec![];
        for p in 0..2u8 {
            let mut s = self.song.clone();
            let name = if p == 0 { s.p1_name.clone() } else { s.p2_name.clone() };
            s.duet = false;
            s.notes = self.song.notes.iter().filter(|n| n.player == p).cloned().map(|mut n| {
                n.player = 0;
                n
            }).collect();
            if let Some(last) = s.notes.last_mut() {
                last.line_break_after = false;
            }
            s.title = format!("{} ({})", self.song.title.trim(), name.trim());
            let base = crate::project::safe_name(&format!("{} - {}", s.artist.trim(), s.title));
            let mut path = dir.join(format!("{base}.txt"));
            let mut k = 2;
            while path.exists() {
                path = dir.join(format!("{base} {k}.txt"));
                k += 1;
            }
            match std::fs::write(&path, s.to_txt(self.format)) {
                Ok(()) => saved.push(path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
                Err(e) => {
                    self.status = tf("No se pudo guardar: {}", &[e.to_string()]);
                    return;
                }
            }
        }
        self.status = tf("Guardadas: {}", &[saved.join(" · ")]);
    }

    /// Put the notes of another .txt as the second singer (their times are kept even if that
    /// song has another BPM or GAP).
    pub(super) fn join_as_second_singer(&mut self) {
        let start_dir = self.txt_path.as_ref().and_then(|p| p.parent().map(std::path::Path::to_path_buf));
        let mut dlg = rfd::FileDialog::new().set_title(t("Elige la canción del segundo cantante")).add_filter("UltraStar", &["txt"]);
        if let Some(d) = &start_dir {
            dlg = dlg.set_directory(d);
        }
        let Some(path) = dlg.pick_file() else { return };
        let other = match crate::textenc::read(&path).map_err(|e| e.to_string()).and_then(|(text, _)| Song::from_txt(&text)) {
            Ok(s) => s,
            Err(e) => {
                self.status = tf("No se pudo leer: {}", &[e]);
                return;
            }
        };
        let notes = join_notes(&self.song, &other);
        if notes.is_empty() {
            self.status = t("Esa canción no tiene notas").into();
            return;
        }
        self.push_undo();
        let replaced = self.song.notes.iter().filter(|n| n.player == 1).count();
        self.song.notes.retain(|n| n.player != 1);
        let count = notes.len();
        self.song.notes.extend(notes);
        self.song.duet = true;
        let who = if other.duet { other.p1_name.trim().to_string() } else { other.artist.trim().to_string() };
        if !who.is_empty() && who != self.song.artist.trim() {
            self.song.p2_name = who;
        }
        self.song.sort_notes();
        self.active_player = 1;
        self.selected.clear();
        self.status = if replaced > 0 {
            tf("{} notas puestas como segundo cantante (en lugar de sus {} notas de antes). Ctrl+Z lo deshace.", &[count.to_string(), replaced.to_string()])
        } else {
            tf("{} notas puestas como segundo cantante. Ctrl+Z lo deshace.", &[count.to_string()])
        };
    }

    /// The «Dueto» entries of the Edit menu.
    pub(super) fn duet_menu_items(&mut self, ui: &mut egui::Ui) {
        let both = self.song.duet && self.song.notes.iter().any(|n| n.player == 0) && self.song.notes.iter().any(|n| n.player == 1);
        if ui
            .add_enabled(both, egui::Button::new(t("👥 Separar el dueto en dos canciones…")))
            .on_hover_text(t("Guarda cada cantante como una canción aparte (la tuya no cambia)"))
            .on_disabled_hover_text(t("Solo para duetos con notas en los dos cantantes"))
            .clicked()
        {
            ui.close_menu();
            self.split_duet();
        }
        if ui.add_enabled(!self.song.notes.is_empty(), egui::Button::new(t("👥 Añadir otra canción como cantante 2…"))).on_hover_text(t("Las notas de otro .txt de la misma canción pasan a ser el segundo cantante: así se hace un dueto con dos archivos")).clicked() {
            ui.close_menu();
            self.join_as_second_singer();
        }
    }

    /// The «Copiar y pegar» entries of the Edit menu.
    pub(super) fn clip_menu_items(&mut self, ui: &mut egui::Ui) {
        let any = !self.selected.is_empty();
        if ui.add_enabled(any, egui::Button::new(t("📋 Copiar las notas  (Ctrl+C)"))).clicked() {
            ui.close_menu();
            let ctx = ui.ctx().clone();
            self.copy_notes(&ctx, false);
        }
        if ui.add_enabled(any, egui::Button::new(t("✂ Cortar las notas  (Ctrl+X)"))).clicked() {
            ui.close_menu();
            let ctx = ui.ctx().clone();
            self.copy_notes(&ctx, true);
        }
        let has = !self.note_clip.is_empty();
        if ui.add_enabled(has, egui::Button::new(t("📋 Pegar las notas aquí  (Ctrl+V)"))).on_hover_text(t("Pone las notas copiadas donde hayas hecho clic en un hueco del mapa (en cualquiera de las dos vistas), o donde esté el ratón, o en la línea de reproducción; las que hubiera en ese tramo se sustituyen")).clicked() {
            ui.close_menu();
            self.paste_notes(None);
        }
        if ui.add_enabled(has, egui::Button::new(t("🎵 Pegar solo la melodía  (Ctrl+Mayús+V)"))).on_hover_text(t("Pone los tonos de las notas copiadas, en orden, en las notas marcadas; sus tiempos y su letra no cambian. Útil para un estribillo que se repite")).clicked() {
            ui.close_menu();
            self.paste_melody(None);
        }
        if ui.add_enabled(!self.song.notes.is_empty(), egui::Button::new(t("🔁 Clonar un bloque (estribillo…)…"))).on_hover_text(t("Copia un trozo ya ajustado, con sus notas y su letra, encima de otro sitio donde se repite")).clicked() {
            ui.close_menu();
            self.open_clone();
        }
        if ui.add_enabled(!self.song.notes.is_empty(), egui::Button::new(t("🔎 Buscar y reemplazar en la letra…  (Ctrl+F)"))).clicked() {
            ui.close_menu();
            self.find.show = true;
            self.screen = Screen::Editor;
            win::raise("find_window");
        }
    }
}

/// The notes of `other` as the second singer of `song`, at the same seconds.
pub(crate) fn join_notes(song: &Song, other: &Song) -> Vec<Note> {
    let to_beat = |b: i32| song.sec_to_beat(other.beat_to_sec(b as f64)).round() as i32;
    other
        .notes
        .iter()
        .filter(|n| n.player == 0)
        .map(|n| {
            let mut m = n.clone();
            m.start = to_beat(n.start);
            m.len = (to_beat(n.end()) - m.start).max(1);
            m.player = 1;
            m
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_go_to_text_and_back() {
        let mut a = Note::new(100, 4, 5, "Ho");
        let b = Note::new(104, 2, 7, "la ");
        a.kind = NoteKind::Golden;
        let mut c = Note::new(110, 3, 2, " mar");
        c.line_break_after = true;
        let text = notes_to_text(&[a.clone(), b.clone(), c.clone()]);
        assert!(text.starts_with("* 0 4 5 Ho\n: 4 2 7 la \n: 10 3 2  mar\n- 13"), "{text}");
        let back = notes_from_text(&text);
        assert_eq!(back.len(), 3);
        assert_eq!(back[0].kind, NoteKind::Golden);
        assert_eq!(back[1].text, "la ");
        assert_eq!(back[2].text, " mar");
        assert_eq!((back[2].start, back[2].len, back[2].pitch), (10, 3, 2));
        assert!(back[2].line_break_after);
        assert!(notes_from_text("hola, esto no son notas").is_empty());
    }

    #[test]
    fn finds_and_replaces_words_split_in_notes() {
        let syl = ["Mi ", "co", "ra", "zón ", "~", "late"];
        let list: Vec<(&str, bool)> = syl.iter().map(|s| (*s, false)).collect();
        let found = find_in_syllables(&list, "CORAZÓN", false);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], vec![(1, 0..2), (2, 0..2), (3, 0..4)]);
        assert!(find_in_syllables(&list, "CORAZÓN", true).is_empty());
        let mut texts: Vec<String> = syl.iter().map(|s| s.to_string()).collect();
        replace_pieces(&mut texts, &found[0], "alma");
        assert_eq!(texts, vec!["Mi ", "alma", "~", "~ ", "~", "late"]);
        // a phrase end is a space: «mar» + «sol» in two phrases is not «marsol»
        let two = [("mar", true), ("sol", false)];
        assert!(find_in_syllables(&two, "marsol", false).is_empty());
        assert_eq!(find_in_syllables(&two, "r s", false).len(), 1);
    }

    #[test]
    fn a_second_singer_keeps_its_seconds() {
        let mut a = Song::default();
        a.bpm = 300.0;
        a.gap = 1000.0;
        let mut b = Song::default();
        b.bpm = 150.0;
        b.gap = 2000.0;
        b.notes = vec![Note::new(10, 4, 3, "la")];
        let n = join_notes(&a, &b);
        // 2 s + 10 × 0.1 s = 3 s → (3 − 1) / 0.05 = beat 40, and 4 beats of 0.1 s = 8 beats here
        assert_eq!((n[0].start, n[0].len, n[0].player), (40, 8, 1));
        assert!((a.beat_to_sec(n[0].start as f64) - b.beat_to_sec(10.0)).abs() < 1e-9);
    }
}
