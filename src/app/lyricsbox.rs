//! Step 3's lyrics box with the place you are at marked: the phrase of the note being sung (or
//! the selected one) gets a soft background and its syllable a stronger one, and the box scrolls
//! to keep it in sight. A piece of the text can be marked and put only on some notes.

use super::*;
use egui::text::{CCursor, LayoutJob, TextFormat};
use std::ops::Range;

/// The lines with syllables of a lyrics text, with the spaces tidied (to compare two texts).
pub(crate) fn lyric_lines(text: &str) -> Vec<String> {
    song::with_stanza_breaks(text, &[]).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
}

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
            let word = &text[s..e];
            for r in crate::song::syllable_ranges(word) {
                if word[r.clone()].chars().any(|c| c != '_') {
                    syl.push(s + r.start..s + r.end);
                }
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
    /// The phrases of the notes that have a line in the lyrics box: a phrase made only of «~»
    /// (notes holding the syllable before, or left over at the end without lyrics) writes no
    /// line, so it is left out when lines and phrases are matched.
    pub(super) fn lyric_phrases(&self) -> Vec<Vec<usize>> {
        self.song.lines(self.active_player).into_iter().filter(|l| l.iter().any(|&i| !self.song.notes[i].is_hold())).collect()
    }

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
    pub(super) fn lyric_here(&self) -> Option<(usize, Option<usize>)> {
        let i = self.note_here()?;
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let note_lines = self.lyric_phrases();
        let found = note_lines.iter().enumerate().find_map(|(pi, l)| l.iter().position(|&x| x == i).map(|j| (pi, j)));
        if let (Some((pi, j)), true) = (found, note_lines.len() == lines.len()) {
            // phrase by phrase, as the lyrics were placed; «~» notes have no syllable of their own
            // in the box (they hold the one before) unless the line writes them
            let l = &note_lines[pi];
            let tilde = |x: &usize| self.song.notes[*x].is_hold();
            let has_tildes = lines[pi].iter().any(|s| s.trim() == "~");
            let k = if has_tildes {
                Some(j)
            } else {
                let before = l[..j].iter().filter(|x| !tilde(x)).count();
                if tilde(&l[j]) { before.checked_sub(1) } else { Some(before) }
            };
            return Some((pi, k.filter(|&k| k < lines[pi].len())));
        }
        // else in order: the k-th note with its own syllable has the k-th syllable (a «~» note
        // is still on the syllable before)
        let idx = self.player_note_indices();
        let at = idx.iter().position(|&x| x == i)?;
        let own = idx[..=at].iter().filter(|&&x| !self.song.notes[x].is_hold()).count();
        let k = own.checked_sub(1)?;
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
        let lines_before = song::syllables_from_hyphenated(&self.lyrics).len();
        let out = egui::TextEdit::multiline(&mut self.lyrics)
            .desired_rows(8)
            .desired_width(f32::INFINITY)
            .frame(false)
            .hint_text(t("Es-ta es u-na can-ción\npa-ra can-tar con-mi-go"))
            .layouter(&mut layouter)
            .show(ui);
        // typing in a line: that phrase of the notes gets it at once
        // (not while a line is being split or joined: the lines don't match the phrases then)
        let same_lines = song::syllables_from_hyphenated(&self.lyrics).len() == lines_before;
        if out.response.changed() && out.response.has_focus() && self.lyrics_live && same_lines {
            if let Some(r) = out.cursor_range {
                let ch = r.primary.ccursor.index;
                let byte = self.lyrics.char_indices().nth(ch).map(|(b, _)| b).unwrap_or(self.lyrics.len());
                if let Some(li) = lyric_spans(&self.lyrics).iter().position(|(l, _)| l.start <= byte && byte <= l.end) {
                    self.apply_lyric_line(li, true);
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
            any |= !n.text.trim().is_empty() && !n.is_hold();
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
        // the blank lines between verses stay where they were
        let new = song::with_stanza_breaks(&song::lyrics_from_notes(&self.song, self.active_player), &song::stanza_breaks(&self.lyrics));
        let (now, from_notes) = (lyric_lines(&self.lyrics), lyric_lines(&new));
        if now == from_notes {
            self.lyrics_synced = Some(from_notes);
            return;
        }
        // the box has changes of its own (lines split, joined or rewritten that aren't on the
        // notes yet): rewriting it would lose them
        if self.lyrics_synced.as_ref().is_some_and(|s| *s != now) {
            return;
        }
        self.lyrics = new;
        self.lyrics_synced = Some(from_notes);
    }

    /// Before saving: if the box says something the notes don't (lines changed while «aplicar al
    /// momento» was off, lines added or joined…), the box wins: line by line when it has one line
    /// per phrase, else all the syllables in order with each line as a phrase.
    pub(super) fn put_box_into_notes(&mut self) {
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        if boxed.is_empty() || self.player_note_indices().is_empty() {
            return;
        }
        // the box as the notes would write it (blank lines and spaces at the ends apart): untouched
        if lyric_lines(&self.lyrics) == lyric_lines(&song::lyrics_from_notes(&self.song, self.active_player)) {
            return;
        }
        self.push_undo();
        // in order over the whole song (the phrases follow the lines of the box): one place
        // per note, or one per note with its own syllable keeping the «~»; line by line only
        // when every line fits its phrase as it is
        if self.lines_fit_phrases() {
            for li in 0..boxed.len() {
                self.lyrics_live_line = Some(li);
                self.apply_lyric_line(li, false);
            }
            self.lyrics_live_line = None;
        } else if self.assign_box_exact() || self.assign_keeping_holds() {
        } else {
            // it can't be done without guessing: the notes stay as they were
            let (lines, phrases) = self.lyric_lines_match();
            self.status = tf("Ojo: la caja tiene {} líneas y las notas {} frases, y no cuadran sus sílabas: la letra de las notas no se ha cambiado. Revisa la caja y pulsa «Poner letra en las notas».", &[lines.to_string(), phrases.to_string()]);
            return;
        }
        self.dirty = true;
    }

    /// The box has one place (syllable or «~») for every note: each goes on its note, in order,
    /// and each line of the box is a phrase. Returns whether it did it.
    pub(super) fn assign_box_exact(&mut self) -> bool {
        let flat = self.tap_syllables();
        let idx = self.player_note_indices();
        if idx.is_empty() || flat.len() != idx.len() || !flat.iter().any(|x| x.0.trim() == "~") {
            return false;
        }
        for (k, &i) in idx.iter().enumerate() {
            let n = &mut self.song.notes[i];
            n.text = if flat[k].0.trim() == "~" { "~".into() } else { flat[k].0.clone() };
            n.line_break_after = flat[k].1 && k + 1 < idx.len();
        }
        self.status = tf("Letra puesta: {} sílabas y «~» en sus notas, una por nota", &[flat.len().to_string()]);
        true
    }

    /// Every line of the box fits its phrase as it is: as many places as notes, or (without «~»
    /// written) as many syllables as notes with their own syllable.
    pub(super) fn lines_fit_phrases(&self) -> bool {
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let note_lines = self.lyric_phrases();
        lines.len() == note_lines.len()
            && lines.iter().zip(&note_lines).all(|(sl, nl)| {
                let slots = nl.iter().filter(|&&i| !self.song.notes[i].is_hold()).count();
                sl.len() == nl.len() || (!sl.iter().any(|x| x.trim() == "~") && sl.len() == slots)
            })
    }

    /// The box's syllables on the notes in order, but the notes that hold the syllable before
    /// («~», one syllable over several notes) stay holding it; each line of the box is a phrase.
    /// Only when there are exactly as many syllables as notes with their own syllable (a «~»
    /// written in the box is taken as one of those held notes). Returns whether it did it.
    pub(super) fn assign_keeping_holds(&mut self) -> bool {
        // the «~» written in the box are the held notes already there: leave them out, the end
        // of a line that ends with them goes to the syllable before
        let mut flat: Vec<(String, bool)> = vec![];
        for (syl, end) in self.tap_syllables() {
            if syl.trim() == "~" {
                if end {
                    if let Some(last) = flat.last_mut() {
                        last.1 = true;
                    }
                }
            } else {
                flat.push((syl, end));
            }
        }
        let idx = self.player_note_indices();
        let slots: Vec<usize> = idx.iter().copied().filter(|&i| !self.song.notes[i].is_hold()).collect();
        if slots.is_empty() || flat.len() != slots.len() {
            return false;
        }
        // phrases with only «~» notes (no line in the box): where they start and end
        let mut hold_only = vec![];
        let mut start = 0;
        for (p, &i) in idx.iter().enumerate() {
            let end = self.song.notes[i].line_break_after || p + 1 == idx.len();
            if end {
                if idx[start..=p].iter().all(|&x| self.song.notes[x].is_hold()) {
                    hold_only.push((start, p));
                }
                start = p + 1;
            }
        }
        for &i in &idx {
            self.song.notes[i].line_break_after = false;
        }
        for (k, &i) in slots.iter().enumerate() {
            self.song.notes[i].text = flat[k].0.clone();
            // a line ends: the phrase ends after its last note, held ones included
            if flat[k].1 && k + 1 < slots.len() {
                let next = slots[k + 1];
                if let Some(p) = idx.iter().position(|&x| x == next).and_then(|p| p.checked_sub(1)) {
                    self.song.notes[idx[p]].line_break_after = true;
                }
            }
        }
        for (a, b) in hold_only {
            if a > 0 {
                self.song.notes[idx[a - 1]].line_break_after = true;
            }
            self.song.notes[idx[b]].line_break_after = b + 1 < idx.len();
        }
        self.status = tf("Letra puesta: {} sílabas en sus notas; las notas «~» siguen alargando la sílaba de antes", &[flat.len().to_string()]);
        true
    }

    /// Whether the lines of the box are the phrases of the notes (then a line edited goes to its phrase).
    pub(super) fn lyric_lines_match(&self) -> (usize, usize) {
        (song::syllables_from_hyphenated(&self.lyrics).len(), self.lyric_phrases().len())
    }

    /// Put line `li` of the box on its phrase: one syllable per note, «~» on the notes left over,
    /// the syllables left over on the last note. Only when the box has as many lines as phrases.
    pub(super) fn apply_lyric_line(&mut self, li: usize, live: bool) {
        let lines = song::syllables_from_hyphenated(&self.lyrics);
        let note_lines = self.lyric_phrases();
        if lines.len() != note_lines.len() {
            return;
        }
        let (Some(sl), Some(nl)) = (lines.get(li), note_lines.get(li)) else { return };
        // while typing, more syllables than notes would glue the extra ones onto the last note
        // («bienPuedes»): wait until they fit (or «Poner letra en las notas» places them all)
        if live && sl.len() > nl.len() {
            self.status = tf("La línea {} tiene {} sílabas y su frase {} notas: no se pone hasta que quepan (o pulsa «Poner letra en las notas»)", &[(li + 1).to_string(), sl.len().to_string(), nl.len().to_string()]);
            return;
        }
        // one undo step for all the typing in the same line
        if self.lyrics_live_line != Some(li) {
            self.push_undo();
            self.lyrics_live_line = Some(li);
        }
        self.dirty = true;
        // the same number of syllables as notes with one: the «~» notes stay where they are
        let slots: Vec<usize> = nl.iter().copied().filter(|&i| !self.song.notes[i].is_hold()).collect();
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
                let extra: String = sl[nl.len()..].iter().filter(|x| x.trim() != "~").map(|x| x.as_str()).collect();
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
