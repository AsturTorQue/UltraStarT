//! Moving the lyrics between notes without touching the notes themselves:
//! when the syllables start too early (or too late), push them to the next (or previous) note.

use super::*;
use egui::RichText;

/// Put two pieces of text on one note ("~" means "continues the previous syllable").
fn join(a: &str, b: &str) -> String {
    let empty = |s: &str| s.trim().is_empty() || s.trim() == "~";
    match (empty(a), empty(b)) {
        (true, true) => a.to_string(),
        (true, false) => b.to_string(),
        (false, true) => a.to_string(),
        (false, false) => format!("{a}{b}"),
    }
}

/// Shift the texts of `texts[k..]` one place later (dir > 0) or earlier (dir < 0).
/// Nothing is lost: what falls off the end is joined to the last note.
pub(crate) fn shift_texts(texts: &mut [String], k: usize, dir: i32) -> bool {
    let n = texts.len();
    if n < 2 || k >= n {
        return false;
    }
    let old = texts.to_vec();
    if dir > 0 {
        if k + 1 >= n {
            return false;
        }
        let last = n - 1;
        texts[last] = join(&old[last - 1], &old[last]);
        for j in (k + 1..last).rev() {
            texts[j] = old[j - 1].clone();
        }
        texts[k] = "~".into();
    } else {
        if k == 0 {
            return false;
        }
        texts[k - 1] = join(&old[k - 1], &old[k]);
        texts[k..n - 1].clone_from_slice(&old[k + 1..n]);
        texts[n - 1] = "~".into();
    }
    true
}

/// Where the phrase ends go when the texts from `k` move one place (see [`shift_texts`]): the end
/// of the last note stays; the others after the moved point move with their syllables. Going
/// earlier over a «~» (`over_hold`), the end just before `k` goes with it too.
pub(crate) fn shift_breaks(br: &[bool], k: usize, dir: i32, over_hold: bool) -> Vec<bool> {
    let n = br.len();
    let mut out = vec![false; n];
    for (j, &b) in br.iter().enumerate() {
        if !b {
            continue;
        }
        let to = if j + 1 == n {
            j
        } else if dir > 0 && j + 1 >= k {
            (j + 1).min(n - 1)
        } else if dir < 0 && (j >= k || (over_hold && j + 1 == k)) && j > 0 {
            j - 1
        } else {
            j
        };
        out[to] = true;
    }
    out
}

impl App {
    /// Notes the lyric shift works on: from the first selected note to the end of the song
    /// (or of its phrase).
    fn lyric_range(&self) -> Option<(Vec<usize>, usize)> {
        let order = self.player_note_indices();
        let first = order.iter().position(|i| self.selected.contains(i))?;
        if !self.lyric_shift_phrase {
            return Some((order, first));
        }
        // limit to the phrase that contains the selected note
        let mut a = first;
        while a > 0 && !self.song.notes[order[a - 1]].line_break_after {
            a -= 1;
        }
        let mut b = first;
        while b + 1 < order.len() && !self.song.notes[order[b]].line_break_after {
            b += 1;
        }
        Some((order[a..=b].to_vec(), first - a))
    }

    /// Alt+→ / Alt+←: move the syllables one note later or earlier, from the selected note on.
    pub(super) fn shift_lyrics(&mut self, dir: i32) {
        let Some((order, k)) = self.lyric_range() else {
            self.status = t("Selecciona la nota desde la que quieres mover la letra").into();
            return;
        };
        let mut texts: Vec<String> = order.iter().map(|&i| self.song.notes[i].text.clone()).collect();
        if !shift_texts(&mut texts, k, dir) {
            self.status = t("No hay más notas hacia ese lado").into();
            return;
        }
        self.push_undo();
        // the phrase ends go with the syllables, so the lines of the lyrics stay the same (a «~»
        // put in front of a phrase holds the syllable before: it belongs to the phrase before)
        let over_hold = k > 0 && order.get(k - 1).is_some_and(|&i| matches!(self.song.notes[i].text.trim(), "" | "~"));
        let breaks = shift_breaks(&order.iter().map(|&i| self.song.notes[i].line_break_after).collect::<Vec<_>>(), k, dir, over_hold);
        for ((&i, tx), br) in order.iter().zip(texts).zip(breaks) {
            self.song.notes[i].text = tx;
            self.song.notes[i].line_break_after = br;
        }
        // follow the syllable that moved
        let next = if dir > 0 { order.get(k + 1) } else { order.get(k.wrapping_sub(1)) };
        if let Some(&i) = next {
            self.selected = [i].into_iter().collect();
        }
        self.status = if dir > 0 { t("Letra movida una nota más tarde") } else { t("Letra movida una nota antes") }.into();
    }

    /// Buttons for the note inspector.
    pub(super) fn lyric_tools(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new(t("Letra en las notas")).strong());
        ui.horizontal_wrapped(|ui| {
            if ui.button(t("⏴ Antes")).on_hover_text(t("Mueve esta sílaba y las siguientes una nota antes (Alt+←)")).clicked() {
                self.shift_lyrics(-1);
            }
            if ui.button(t("Después ⏵")).on_hover_text(t("Mueve esta sílaba y las siguientes una nota más tarde (Alt+→). Útil si la letra empieza antes de tiempo")).clicked() {
                self.shift_lyrics(1);
            }
        });
        ui.checkbox(&mut self.lyric_shift_phrase, t("Solo dentro de esta frase"))
            .on_hover_text(t("Si está marcado, solo se mueven las sílabas hasta el final de la frase; si no, hasta el final de la canción"));
        if ui
            .button(t("🗑 Borrar y pasar su sílaba"))
            .on_hover_text(t("Borra la nota (si es un falso positivo) y su sílaba pasa a la nota siguiente; el resto de la frase se corre una nota (Mayús+Supr)"))
            .clicked()
        {
            self.delete_selected_keep_lyrics();
        }
        self.phrase_lyric_tools(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }
    #[test]
    fn moves_later_and_earlier() {
        let orig = v(&["Ho", "la ", "que ", "tal"]);
        let mut x = orig.clone();
        assert!(shift_texts(&mut x, 1, 1));
        assert_eq!(x, v(&["Ho", "~", "la ", "que tal"]));
        assert!(shift_texts(&mut x, 2, -1));
        assert_eq!(x, v(&["Ho", "la ", "que tal", "~"]));
    }
    #[test]
    fn the_phrase_ends_go_with_the_syllables() {
        // «vo-lar | Co-mo un»: pushing «Co» one note later, «lar» is held one note more
        let mut x = v(&["vo", "lar ", "Co", "mo ", "un ", "án"]);
        let br = [false, true, false, false, false, false];
        assert!(shift_texts(&mut x, 2, 1));
        assert_eq!(x, v(&["vo", "lar ", "~", "Co", "mo ", "un án"]));
        assert_eq!(shift_breaks(&br, 2, 1, false), vec![false, false, true, false, false, false]);
        // and back, over the «~»
        assert_eq!(shift_breaks(&shift_breaks(&br, 2, 1, false), 3, -1, true), br.to_vec());
    }

    #[test]
    fn nothing_is_lost_at_the_ends() {
        let mut x = v(&["a", "b"]);
        assert!(!shift_texts(&mut x, 1, 1));
        assert!(!shift_texts(&mut x, 0, -1));
        assert!(shift_texts(&mut x, 0, 1));
        assert_eq!(x, v(&["~", "ab"]));
    }
}
