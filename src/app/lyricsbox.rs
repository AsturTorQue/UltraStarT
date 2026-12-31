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

/// A line of lyrics with its spaces tidied, to compare lines.
fn norm_line(l: &str) -> String {
    l.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pairs (i, j) of equal lines in both lists, in order, as many as possible (the lines that
/// didn't change between the box and the notes).
pub(super) fn lcs_pairs(a: &[String], b: &[String]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The lines of the box that have syllables, with their spaces tidied (one per line that
/// `song::syllables_from_hyphenated` reads).
pub(crate) fn box_texts(text: &str) -> Vec<String> {
    lyric_spans(text).into_iter().map(|(l, _)| norm_line(&text[l])).collect()
}

/// A line fits a phrase: as many places as notes, or (without «~» written) as many syllables as
/// notes with a syllable of their own.
pub(super) fn line_fits(sl: &[String], nl: &[usize], song: &Song) -> bool {
    let slots = nl.iter().filter(|&&i| !song.notes[i].is_hold()).count();
    !sl.is_empty() && (sl.len() == nl.len() || (slots > 0 && sl.len() == slots && !sl.iter().any(|s| s.trim() == "~")))
}

/// For each line of `a`, its partner in `b`: equal lines first (in order, as many as possible),
/// then, between two of those, one to one when both sides have as many lines.
fn align(a: &[String], b: &[String]) -> Vec<Option<usize>> {
    let mut out = vec![None; a.len()];
    let (mut ai, mut bj) = (0usize, 0usize);
    for (x, y) in lcs_pairs(a, b).into_iter().chain(std::iter::once((a.len(), b.len()))) {
        if x - ai == y - bj {
            for k in 0..x - ai {
                out[ai + k] = Some(bj + k);
            }
        }
        if x < a.len() {
            out[x] = Some(y);
        }
        ai = x + 1;
        bj = y + 1;
    }
    out
}

/// The box after the notes changed from `base` to `new`: the box lines still as they were
/// (equal to their `base` line) become their `new` line, a phrase split or joined in the map
/// replaces its lines, a phrase added in the map gets its line; the lines being written in the
/// box (different from `base`) and the blank lines stay as they are.
fn merge_box(text: &str, base: &[String], new: &[String]) -> String {
    let mut raw: Vec<Option<String>> = text.split('\n').map(|l| Some(l.to_string())).collect();
    // where each line with syllables is
    let pos: Vec<usize> = (0..raw.len()).filter(|&r| !lyric_spans(raw[r].as_deref().unwrap_or("")).is_empty()).collect();
    let texts: Vec<String> = pos.iter().map(|&r| norm_line(raw[r].as_deref().unwrap_or(""))).collect();
    // the box line (if any) that is still each base line
    let mut box_of_base: Vec<Option<usize>> = vec![None; base.len()];
    for (k, o) in lcs_pairs(&texts, base) {
        box_of_base[o] = Some(k);
    }
    let mut after: std::collections::BTreeMap<usize, Vec<String>> = Default::default();
    let mut before_all: Vec<String> = vec![];
    // the raw line where each new line ends up, to put added phrases after it
    let mut at_new: Vec<Option<usize>> = vec![None; new.len()];
    let (mut oi, mut nj) = (0usize, 0usize);
    for (x, y) in lcs_pairs(base, new).into_iter().chain(std::iter::once((base.len(), new.len()))) {
        let (os, ns) = (oi..x, nj..y);
        let ks: Vec<Option<usize>> = os.clone().map(|o| box_of_base[o]).collect();
        let all_there = !ks.is_empty() && ks.iter().all(std::option::Option::is_some) && ks.windows(2).all(|w| w[1] == w[0].map(|k| k + 1));
        if os.len() == ns.len() {
            // the same phrases with other syllables: each untouched line follows its phrase
            for (o, n) in os.zip(ns) {
                if let Some(k) = box_of_base[o] {
                    raw[pos[k]] = Some(new[n].clone());
                    at_new[n] = Some(pos[k]);
                }
            }
        } else if all_there {
            // phrases split or joined in the map, their lines untouched in the box
            let first = pos[ks[0].unwrap()];
            for k in ks.iter().skip(1).flatten() {
                raw[pos[*k]] = None;
            }
            // (phrases taken out of the map: their lines go too)
            raw[first] = (!ns.is_empty()).then(|| new[ns.clone()].join("\n"));
            for n in ns {
                at_new[n] = Some(first);
            }
        } else if os.is_empty() {
            // phrases added in the map: their lines go after the line before them
            let lines: Vec<String> = new[ns.clone()].to_vec();
            match ns.start.checked_sub(1).and_then(|p| at_new[p]) {
                Some(r) => after.entry(r).or_default().extend(lines),
                None => before_all.extend(lines),
            }
            let anchor = ns.start.checked_sub(1).and_then(|p| at_new[p]);
            for n in ns {
                at_new[n] = anchor;
            }
        }
        // else: phrases split or joined while their lines are being changed in the box: the box
        // keeps what you wrote
        if x < base.len() {
            if let Some(k) = box_of_base[x] {
                at_new[y] = Some(pos[k]);
            }
        }
        oi = x + 1;
        nj = y + 1;
    }
    let mut out: Vec<String> = vec![];
    let first_phrase = pos.first().copied().unwrap_or(raw.len());
    for (r, line) in raw.into_iter().enumerate() {
        if r == first_phrase {
            out.append(&mut before_all);
        }
        if let Some(l) = line {
            out.push(l);
        }
        if let Some(mut extra) = after.remove(&r) {
            out.append(&mut extra);
        }
    }
    out.append(&mut before_all);
    out.join("\n")
}

/// What happened with the box's lines.
fn lyric_report(applied: usize, pending: usize) -> String {
    match (applied, pending) {
        (0, 0) => t("La letra de la caja ya estaba en las notas").into(),
        (a, 0) => tf("Letra puesta en las notas: {} líneas cambiadas; el resto de la canción no se ha tocado", &[a.to_string()]),
        (a, p) => tf("{} líneas puestas en sus notas · {} líneas aún no casan con su frase: se quedan escritas en la caja (y se guardan) hasta que las ajustes", &[a.to_string(), p.to_string()]),
    }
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
        let map = self.box_line_phrases();
        if let Some((pi, j)) = found {
            if let Some(li) = map.iter().position(|&p| p == Some(pi)).filter(|&li| li < lines.len()) {
                // «~» notes have no syllable of their own in the box (they hold the one before)
                // unless the line writes them
                let l = &note_lines[pi];
                let tilde = |x: &usize| self.song.notes[*x].is_hold();
                let has_tildes = lines[li].iter().any(|s| s.trim() == "~");
                let k = if has_tildes {
                    Some(j)
                } else {
                    let before = l[..j].iter().filter(|x| !tilde(x)).count();
                    if tilde(&l[j]) { before.checked_sub(1) } else { Some(before) }
                };
                return Some((li, k.filter(|&k| k < lines[li].len())));
            }
            if map.iter().any(std::option::Option::is_some) {
                // its phrase has no line in the box (yet)
                return None;
            }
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
        let waiting: Vec<usize> = self.pending_lyrics().iter().flat_map(|p| p.lines.clone()).collect();
        let warn = crate::theme::warn();
        let accent = self.th.accent;
        let text_color = ui.visuals().text_color();
        let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let plain = TextFormat { font_id: font, color: text_color, ..Default::default() };
            let line_fmt = TextFormat { background: accent.linear_multiply(0.14), ..plain.clone() };
            let syl_fmt = TextFormat { background: accent.linear_multiply(0.55), color: Color32::WHITE, ..plain.clone() };
            let mut job = LayoutJob::default();
            let spans = lyric_spans(text);
            let wait_fmt = TextFormat { background: warn.linear_multiply(0.18), underline: egui::Stroke::new(1.0_f32, warn), ..plain.clone() };
            let mut at = 0;
            for (li, (line, syls)) in spans.iter().enumerate() {
                job.append(&text[at..line.start], 0.0, plain.clone());
                let is_here = here.is_some_and(|(h, _)| h == li);
                let fmt = if is_here { line_fmt.clone() } else if waiting.contains(&li) { wait_fmt.clone() } else { plain.clone() };
                match here.filter(|_| is_here).and_then(|(_, sj)| sj).and_then(|j| syls.get(j)) {
                    Some(sr) => {
                        job.append(&text[line.start..sr.start], 0.0, fmt.clone());
                        job.append(&text[sr.clone()], 0.0, syl_fmt.clone());
                        job.append(&text[sr.end..line.end], 0.0, fmt);
                    }
                    None => job.append(&text[line.clone()], 0.0, fmt),
                }
                at = line.end;
            }
            job.append(&text[at..], 0.0, plain);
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
        // typing: the lines that fit their phrase go on it at once; the others wait in the box
        if out.response.changed() && out.response.has_focus() && self.lyrics_live {
            self.apply_box_live();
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
        // a click on a line: the map and the play line go to its phrase
        if self.lyrics_jump && out.response.clicked() {
            if let Some(c) = out.state.cursor.char_range() {
                let byte = self.lyrics.char_indices().nth(c.primary.index).map(|x| x.0).unwrap_or(self.lyrics.len());
                let spans = lyric_spans(&self.lyrics);
                if let Some(li) = spans.iter().position(|(l, _)| byte >= l.start && byte <= l.end) {
                    let map = self.box_line_phrases();
                    let phrases = self.lyric_phrases();
                    if let Some(&first) = map.get(li).copied().flatten().and_then(|pi| phrases.get(pi)).and_then(|p| p.first()) {
                        let b = self.song.notes[first].start;
                        self.map_go_to(b);
                        let tt = self.song.beat_to_sec(b as f64);
                        if !self.player.playing {
                            self.player.seek_paused(tt.max(0.0));
                        }
                        self.follow_hold = true;
                    }
                }
            }
        }
        let sel_lines = out.state.cursor.char_range().filter(|r| r.primary.index != r.secondary.index).map(|r| {
            let byte = |c: usize| self.lyrics.char_indices().nth(c).map(|x| x.0).unwrap_or(self.lyrics.len());
            let (a, b) = (byte(r.primary.index.min(r.secondary.index)), byte(r.primary.index.max(r.secondary.index)));
            let spans = lyric_spans(&self.lyrics);
            let inside: Vec<usize> = spans.iter().enumerate().filter(|(_, (l, _))| l.start < b && l.end > a).map(|(k, _)| k).collect();
            (inside.first().copied(), inside.last().copied())
        });
        if out.response.has_focus() || sel.is_none() {
            self.lyrics_sel = sel.filter(|s| !s.trim().is_empty());
            self.lyrics_sel_lines = match sel_lines {
                Some((Some(a), Some(b))) if self.lyrics_sel.is_some() => Some((a, b)),
                _ => None,
            };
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
    /// the lines of the box that you haven't touched are written again from the notes, so they
    /// say what the notes say; the lines you are writing (that don't match their phrase yet)
    /// stay as you left them. Not while typing in the box.
    pub(super) fn sync_lyrics_from_notes(&mut self) {
        use std::hash::{Hash, Hasher};
        // a duet: the box belongs to one singer; changing singer keeps its text aside
        if self.lyrics_player != self.active_player {
            self.flush_draft();
            self.lyrics_player = self.active_player;
            self.lyrics = song::lyrics_from_notes(&self.song, self.active_player);
            self.lyrics_synced = None;
            self.lyrics_sig = None;
            self.load_draft_into_box();
        }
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
        if self.lyrics_sig == Some(sig) || focus {
            // (while typing, the notes are looked at again once you leave the box)
            return;
        }
        self.lyrics_sig = Some(sig);
        if !any || !self.lyrics_follow {
            return;
        }
        let new_lines = self.phrase_texts();
        let box_lines = box_texts(&self.lyrics);
        if box_lines == new_lines {
            self.lyrics_synced = Some(new_lines);
            return;
        }
        match self.lyrics_synced.clone() {
            // nothing written in the box yet: it shows the notes
            None if box_lines.is_empty() => {
                self.lyrics = song::with_stanza_breaks(&song::lyrics_from_notes(&self.song, self.active_player), &song::stanza_breaks(&self.lyrics));
            }
            // the box has text of its own that the notes never had: it stays
            None => {}
            // the box was as the notes: all of it follows them (blank lines kept)
            Some(base) if base == box_lines => {
                self.lyrics = song::with_stanza_breaks(&song::lyrics_from_notes(&self.song, self.active_player), &song::stanza_breaks(&self.lyrics));
            }
            // some lines are being written: only the others follow the notes
            Some(base) => self.lyrics = merge_box(&self.lyrics, &base, &new_lines),
        }
        self.lyrics_synced = Some(new_lines);
    }

    /// Before saving: the lines of the box that fit their phrase go on its notes; the lines that
    /// don't fit yet are not forced (nothing is glued or moved): they stay in the box, which is
    /// kept with the song, to finish them later.
    pub(super) fn put_box_into_notes(&mut self) {
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        if boxed.is_empty() || self.player_note_indices().is_empty() {
            return;
        }
        if box_texts(&self.lyrics) == self.phrase_texts() {
            return;
        }
        self.push_undo();
        if self.assign_box_exact() {
            self.dirty = true;
            return;
        }
        let (applied, pending) = self.assign_box_aligned(true);
        if applied > 0 {
            self.dirty = true;
        }
        self.status = lyric_report(applied, pending);
    }

    /// Typing in the box: the lines that fit their phrase go on it at once (one undo step for
    /// the whole time in the box); the others wait, without touching their notes.
    pub(super) fn apply_box_live(&mut self) {
        if self.lyrics_live_line.is_none() {
            self.push_undo();
            self.lyrics_live_line = Some(0);
        }
        let (applied, pending) = self.assign_box_aligned(true);
        if applied > 0 {
            self.dirty = true;
        }
        if applied > 0 || pending > 0 {
            self.status = lyric_report(applied, pending);
        }
    }

    /// The lines of the notes' phrases as the box writes them (one per `lyric_phrases`).
    pub(super) fn phrase_texts(&self) -> Vec<String> {
        let all = song::lyrics_from_notes(&self.song, self.active_player);
        let has_own: Vec<bool> = self.song.lines(self.active_player).iter().map(|l| l.iter().any(|&i| !self.song.notes[i].is_hold())).collect();
        all.split('\n').zip(has_own).filter(|(_, own)| *own).map(|(l, _)| norm_line(l)).collect()
    }

    /// For each line of the box, the phrase it belongs to: the lines equal to a phrase are
    /// matched first, and between them, as many lines as phrases go one to one; lines left
    /// without a phrase (added, or a line split in two in the box) get none.
    pub(super) fn box_line_phrases(&self) -> Vec<Option<usize>> {
        align(&box_texts(&self.lyrics), &self.phrase_texts())
    }

    /// The box onto the notes, line by line: each line goes on its phrase only if it fits (as
    /// many syllables as notes, or as notes with a syllable of their own); a line that doesn't
    /// fit, or has no phrase, is left waiting. `keep_map_edits`: a line the box still has as it
    /// was (since it was last written from the notes) doesn't undo a change made in the map.
    /// Returns (lines put, lines waiting).
    pub(super) fn assign_box_aligned(&mut self, keep_map_edits: bool) -> (usize, usize) {
        let phrases = self.lyric_phrases();
        let now = self.phrase_texts();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let texts = box_texts(&self.lyrics);
        if phrases.is_empty() || boxed.len() != texts.len() || now.len() != phrases.len() {
            return (0, 0);
        }
        let base: Option<Vec<String>> = self.lyrics_synced.clone().filter(|b| keep_map_edits && b.len() == phrases.len());
        let (mut applied, mut pending) = (0, 0);
        for (li, pi) in align(&texts, &now).into_iter().enumerate() {
            let Some(pi) = pi else {
                pending += 1;
                continue;
            };
            if texts[li] == now[pi] {
                continue;
            }
            if base.as_ref().is_some_and(|b| b[pi] == texts[li]) {
                // the box still has this line as it was: the change is in the map
                continue;
            }
            if line_fits(&boxed[li], &phrases[pi], &self.song) {
                self.put_line_on_phrase(&boxed[li], &phrases[pi]);
                applied += 1;
            } else {
                pending += 1;
            }
        }
        (applied, pending)
    }

    /// One line of syllables on its phrase (it fits): one per note, or, when the line has as
    /// many syllables as notes with their own, the «~» notes keep holding the one before.
    fn put_line_on_phrase(&mut self, sl: &[String], nl: &[usize]) {
        let slots: Vec<usize> = nl.iter().copied().filter(|&i| !self.song.notes[i].is_hold()).collect();
        if sl.len() == nl.len() {
            for (k, &ni) in nl.iter().enumerate() {
                self.song.notes[ni].text = sl[k].clone();
            }
        } else {
            for (k, &ni) in slots.iter().enumerate() {
                self.song.notes[ni].text = sl[k].clone();
            }
        }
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
        lines.len() == note_lines.len() && lines.iter().zip(&note_lines).all(|(sl, nl)| line_fits(sl, nl, &self.song))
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

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lines_are_matched_with_their_phrases() {
        // a line changed, one added in the box: the others keep their phrase
        let a = v(&["la no-che", "nos cu-bri-rá", "NUE-VA", "no te-mas"]);
        let b = v(&["la no-che", "nos cu-bri", "no te-mas"]);
        assert_eq!(align(&a, &b), vec![Some(0), None, None, Some(2)]);
        let a = v(&["la no-che", "nos cu-bri-rá", "no te-mas"]);
        assert_eq!(align(&a, &b), vec![Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn the_box_follows_the_map_without_losing_what_is_being_written() {
        let base = v(&["La no-che", "nos cu-bri-rá", "No te-mas", "mi bien"]);
        // the second line is being written in the box (it doesn't match its notes yet)
        let text = "La no-che\nnos cu-bri-rá de-ma-sia-do\n\nNo te-mas\nmi bien";
        // in the map: a syllable of line 1 changes, line 3 is split in two
        let new = v(&["La no-chi", "nos cu-bri-rá", "No", "te-mas", "mi bien"]);
        let out = merge_box(text, &base, &new);
        assert_eq!(out, "La no-chi\nnos cu-bri-rá de-ma-sia-do\n\nNo\nte-mas\nmi bien");
        // a phrase added at the end and one taken out in the middle: nothing doubled
        let new = v(&["La no-che", "nos cu-bri-rá", "mi bien", "o-tra"]);
        let out = merge_box(text, &base, &new);
        assert_eq!(out, "La no-che\nnos cu-bri-rá de-ma-sia-do\n\nmi bien\no-tra");
        // phrases joined in the map
        let new = v(&["La no-che nos cu-bri-rá", "No te-mas", "mi bien"]);
        let out = merge_box("La no-che\nnos cu-bri-rá\nNo te-mas\nmi bien", &base, &new);
        assert_eq!(out, "La no-che nos cu-bri-rá\nNo te-mas\nmi bien");
        // the same once more changes nothing
        assert_eq!(merge_box(&out, &new, &new), out);
    }
}
