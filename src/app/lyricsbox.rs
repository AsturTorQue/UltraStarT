//! Step 3's lyrics box with the place you are at marked: the phrase of the note being sung (or
//! the selected one) gets a soft background and its syllable a stronger one, and the box scrolls
//! to keep it in sight. A piece of the text can be marked and put only on some notes.

use super::*;
use egui::text::{CCursor, LayoutJob, TextFormat};
use std::ops::Range;

/// Where each phrase (line with syllables) and each of its syllables are in the lyrics text,
/// in bytes; the same syllables `song::syllables_from_hyphenated` reads.
pub(crate) fn lyric_spans(text: &str) -> Vec<(Range<usize>, Vec<Range<usize>>)> {
    let mut out = vec![];
    let mut at = 0;
    for raw in text.split('\n') {
        let line_end = at + raw.len();
        let mut syl = vec![];
        let mut word_start: Option<usize> = None;
        let push_word = |s: usize, e: usize, syl: &mut Vec<Range<usize>>| {
            let mut p = s;
            for part in text[s..e].split('-') {
                if !part.is_empty() {
                    syl.push(p..p + part.len());
                }
                p += part.len() + 1;
            }
        };
        for (k, c) in raw.char_indices() {
            if c.is_whitespace() {
                if let Some(s) = word_start.take() {
                    push_word(s, at + k, &mut syl);
                }
            } else if word_start.is_none() {
                word_start = Some(at + k);
            }
        }
        if let Some(s) = word_start {
            push_word(s, line_end, &mut syl);
        }
        if !syl.is_empty() {
            out.push((at..line_end, syl));
        }
        at = line_end + 1;
    }
    out
}

impl App {
    /// The note you are at: while playing, the last one that has started; else the selected one
    /// or the one at the play line.
    fn note_here(&self) -> Option<usize> {
        let p = self.active_player;
        if !self.player.playing {
            if let Some(&i) = self.sel_vec().iter().find(|&&i| self.song.notes[i].player == p) {
                return Some(i);
            }
        }
        let beat = self.song.sec_to_beat(self.player.position());
        self.player_note_indices().into_iter().rfind(|&i| self.song.notes[i].start as f64 <= beat + 0.01)
    }

    /// The phrase and syllable of the lyrics text that belong to the note you are at.
    fn lyric_here(&self) -> Option<(usize, Option<usize>)> {
        let i = self.note_here()?;
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let note_lines = self.song.lines(self.active_player);
        let (pi, j) = note_lines.iter().enumerate().find_map(|(pi, l)| l.iter().position(|&x| x == i).map(|j| (pi, j)))?;
        if note_lines.len() == lines.len() {
            // phrase by phrase, as the lyrics were placed; «~» notes have no syllable of their own
            // in the box (they hold the one before) unless the line writes them
            let l = &note_lines[pi];
            let tilde = |x: &usize| self.song.notes[*x].text.trim() == "~";
            let has_tildes = lines[pi].iter().any(|s| s.trim() == "~");
            let k = if has_tildes {
                Some(j)
            } else {
                let before = l[..j].iter().filter(|x| !tilde(x)).count();
                if tilde(&l[j]) { before.checked_sub(1) } else { Some(before) }
            };
            return Some((pi, k.filter(|&k| k < lines[pi].len())));
        }
        // else in order: the k-th note has the k-th syllable
        let k = self.player_note_indices().iter().position(|&x| x == i)?;
        let mut left = k;
        for (li, l) in lines.iter().enumerate() {
            if left < l.len() {
                return Some((li, Some(left)));
            }
            left -= l.len();
        }
        None
    }

    /// The lyrics text box of step 3, with the place you are at marked.
    pub(super) fn lyrics_box(&mut self, ui: &mut egui::Ui) {
        let here = self.lyric_here();
        let accent = self.th.accent;
        let text_color = ui.visuals().text_color();
        let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let plain = TextFormat { font_id: font.clone(), color: text_color, ..Default::default() };
            let line_fmt = TextFormat { background: accent.linear_multiply(0.14), ..plain.clone() };
            let syl_fmt = TextFormat { background: accent.linear_multiply(0.55), color: Color32::WHITE, ..plain.clone() };
            let mut job = LayoutJob::default();
            let spans = lyric_spans(text);
            let hl = here.and_then(|(li, sj)| spans.get(li).map(|(l, s)| (l.clone(), sj.and_then(|j| s.get(j).cloned()))));
            match hl {
                Some((line, syl)) => {
                    job.append(&text[..line.start], 0.0, plain.clone());
                    match syl {
                        Some(s) => {
                            job.append(&text[line.start..s.start], 0.0, line_fmt.clone());
                            job.append(&text[s.clone()], 0.0, syl_fmt);
                            job.append(&text[s.end..line.end], 0.0, line_fmt);
                        }
                        None => job.append(&text[line.clone()], 0.0, line_fmt),
                    }
                    job.append(&text[line.end..], 0.0, plain);
                }
                None => job.append(text, 0.0, plain),
            }
            job.wrap.max_width = wrap;
            ui.fonts(|f| f.layout_job(job))
        };
        let out = egui::TextEdit::multiline(&mut self.lyrics)
            .desired_rows(8)
            .desired_width(f32::INFINITY)
            .frame(false)
            .hint_text(t("Es-ta es u-na can-ción\npa-ra can-tar con-mi-go"))
            .layouter(&mut layouter)
            .show(ui);
        // typing in a line: that phrase of the notes gets it at once
        if out.response.changed() && out.response.has_focus() && self.lyrics_live {
            if let Some(r) = out.cursor_range {
                let ch = r.primary.ccursor.index;
                let byte = self.lyrics.char_indices().nth(ch).map(|(b, _)| b).unwrap_or(self.lyrics.len());
                if let Some(li) = lyric_spans(&self.lyrics).iter().position(|(l, _)| l.start <= byte && byte <= l.end) {
                    self.apply_lyric_line(li);
                }
            }
        }
        if !out.response.has_focus() {
            self.lyrics_live_line = None;
        }
        self.lyrics_focus = out.response.has_focus();
        // the piece of text marked (it stays after leaving the box, to use it with a button)
        let sel = out.state.cursor.char_range().filter(|r| r.primary.index != r.secondary.index).map(|r| {
            let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
            self.lyrics.chars().skip(a).take(b - a).collect::<String>()
        });
        if out.response.has_focus() || sel.is_none() {
            self.lyrics_sel = sel.filter(|s| !s.trim().is_empty());
        }
        // keep the place in sight when it changes (not while typing in the box)
        if here != self.lyrics_here_last {
            self.lyrics_here_last = here;
            if let (Some((li, sj)), false) = (here, out.response.has_focus()) {
                let spans = lyric_spans(&self.lyrics);
                if let Some((l, s)) = spans.get(li) {
                    let byte = sj.and_then(|j| s.get(j)).map(|r| r.start).unwrap_or(l.start);
                    let ch = self.lyrics[..byte].chars().count();
                    let r = out.galley.pos_from_ccursor(CCursor::new(ch)).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(Vec2::new(0.0, 24.0)), None);
                }
            }
        }
    }
}

impl App {
    /// After the notes' syllables or phrases change in the map (by hand, with a tool, undo…),
    /// the lyrics box is written again from them, so it always says what the notes say. Not while
    /// typing in the box, and not when no note has a syllable yet (the pasted lyrics stay).
    pub(super) fn sync_lyrics_from_notes(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.active_player.hash(&mut h);
        let mut any = false;
        for n in self.song.notes.iter().filter(|n| n.player == self.active_player) {
            n.text.hash(&mut h);
            n.line_break_after.hash(&mut h);
            any |= !n.text.trim().is_empty() && n.text.trim() != "~";
        }
        let sig = h.finish();
        let focus = std::mem::take(&mut self.lyrics_focus);
        if self.lyrics_sig == Some(sig) {
            return;
        }
        self.lyrics_sig = Some(sig);
        if !any || focus || !self.lyrics_follow {
            return;
        }
        let new = song::lyrics_from_notes(&self.song, self.active_player);
        if new.trim_end() != self.lyrics.trim_end() {
            self.lyrics = new;
        }
    }

    /// Whether the lines of the box are the phrases of the notes (then a line edited goes to its phrase).
    pub(super) fn lyric_lines_match(&self) -> (usize, usize) {
        (song::syllables_from_hyphenated(&self.lyrics).len(), self.song.lines(self.active_player).len())
    }

    /// Put line `li` of the box on its phrase: one syllable per note, «~» on the notes left over,
    /// the syllables left over on the last note. Only when the box has as many lines as phrases.
    fn apply_lyric_line(&mut self, li: usize) {
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let note_lines = self.song.lines(self.active_player);
        if lines.len() != note_lines.len() {
            return;
        }
        let (Some(sl), Some(nl)) = (lines.get(li), note_lines.get(li)) else { return };
        // one undo step for all the typing in the same line
        if self.lyrics_live_line != Some(li) {
            self.push_undo();
            self.lyrics_live_line = Some(li);
        }
        self.dirty = true;
        // the same number of syllables as notes with one: the «~» notes stay where they are
        let slots: Vec<usize> = nl.iter().copied().filter(|&i| self.song.notes[i].text.trim() != "~").collect();
        if !sl.iter().any(|s| s.trim() == "~") && sl.len() == slots.len() && slots.len() < nl.len() {
            for (k, &ni) in slots.iter().enumerate() {
                self.song.notes[ni].text = sl[k].clone();
            }
        } else {
            for (k, &ni) in nl.iter().enumerate() {
                self.song.notes[ni].text = sl.get(k).cloned().unwrap_or_else(|| "~".into());
            }
        }
        if sl.len() > nl.len() {
            if let Some(&last) = nl.last() {
                let extra: String = sl[nl.len()..].concat();
                self.song.notes[last].text.push_str(&extra);
            }
        }
        self.status = tf("Frase {} puesta en sus notas ({} sílabas · {} notas)", &[(li + 1).to_string(), sl.len().to_string(), nl.len().to_string()]);
    }

    /// «Poner solo lo marcado»: the syllables of the piece of text marked in the box go on the
    /// selected notes (or, if there are none, from the note you are at on); nothing else changes.
    pub(super) fn assign_marked_lyrics(&mut self) {
        let Some(text) = self.lyrics_sel.clone() else {
            self.status = t("Marca primero un trozo de la letra en la caja").into();
            return;
        };
        let lines = song::syllables_from_hyphenated(&text);
        let flat: Vec<(String, bool)> = lines.iter().flat_map(|l| l.iter().enumerate().map(move |(k, s)| (s.clone(), k + 1 == l.len()))).collect();
        if flat.is_empty() {
            return;
        }
        let p = self.active_player;
        let mut targets: Vec<usize> = self.sel_vec().into_iter().filter(|&i| self.song.notes[i].player == p).collect();
        targets.sort_by_key(|&i| self.song.notes[i].start);
        if targets.is_empty() {
            let Some(here) = self.note_here() else {
                self.status = t("Selecciona las notas donde va ese trozo").into();
                return;
            };
            let start = self.song.notes[here].start;
            targets = self.player_note_indices().into_iter().filter(|&i| self.song.notes[i].start >= start).take(flat.len()).collect();
        }
        if targets.is_empty() {
            return;
        }
        self.push_undo();
        let n = targets.len().min(flat.len());
        for k in 0..n {
            let note = &mut self.song.notes[targets[k]];
            note.text = flat[k].0.clone();
            // a new line inside the marked piece starts a new phrase
            if flat[k].1 && k + 1 < flat.len() {
                note.line_break_after = true;
            }
        }
        let mut msg = tf("{} sílabas puestas en sus notas; el resto de la canción no cambia. Ctrl+Z lo deshace.", &[n.to_string()]);
        if flat.len() > n {
            let extra: String = flat[n..].iter().map(|x| x.0.as_str()).collect();
            self.song.notes[targets[n - 1]].text.push_str(&extra);
            msg.push_str(&tf(" · sobran {} sílabas (añadidas a la última nota)", &[(flat.len() - n).to_string()]));
        } else if targets.len() > n {
            msg.push_str(&tf(" · {} notas marcadas se quedan como estaban", &[(targets.len() - n).to_string()]));
        }
        self.selected = targets.iter().take(n).copied().collect();
        self.status = msg;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_are_the_syllables_read_from_the_text() {
        let text = "Es-ta es  u-na can-ción\n\n pa-ra --can-tar ~ con-mi-go\r\n";
        let spans = lyric_spans(text);
        let read = song::syllables_from_hyphenated(text);
        assert_eq!(spans.len(), read.len());
        for ((_, s), r) in spans.iter().zip(&read) {
            assert_eq!(s.len(), r.len());
            for (range, syl) in s.iter().zip(r) {
                assert_eq!(text[range.clone()].trim_end_matches('\r'), syl.trim_end());
            }
        }
        assert_eq!(&text[spans[1].1[1].clone()], "ra");
    }
}
