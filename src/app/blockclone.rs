//! «Clonar un bloque»: a chorus (or any stretch of phrases) already adjusted, copied over another
//! place where it repeats, in one go: notes, tones, lengths, syllables and phrase ends. The copy
//! starts where the block it replaces started. The block can be taken from the notes marked in
//! the map or from the lines marked in the lyrics box, and the places where it repeats are found
//! by its lyrics (or chosen by hand).

use super::*;
use egui::RichText;
use std::ops::Range;

#[derive(Default)]
pub(super) struct CloneState {
    pub show: bool,
    /// the block to copy: phrases (of the singer shown), first..last+1
    pub src: Option<Range<usize>>,
    /// where it repeats: first phrase of each place, whether it is chosen, and how many of
    /// its lines say the same as the block
    pub found: Vec<(usize, bool, usize)>,
    /// a place chosen by hand: first phrase and how many phrases it replaces
    pub dst_at: usize,
    pub dst_len: usize,
    /// keep the spacing of the whole block instead of starting each phrase where its phrase was
    pub whole: bool,
    /// what the copy runs over is replaced too
    pub overwrite: bool,
    /// the last clone left something out: why, and the places to try again
    pub problem: Option<(String, Vec<(usize, usize)>)>,
}

/// A line of lyrics to compare: lowercase letters and digits, words separated by one space.
fn norm(s: &str) -> String {
    let cleaned: String = s.chars().map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else if c == '-' || c == '~' || c == '·' { '\u{0}' } else { ' ' }).filter(|&c| c != '\u{0}').collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Two lines say (nearly) the same: equal, or most of their words in common.
fn similar(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let wa: std::collections::HashSet<&str> = a.split(' ').collect();
    let wb: std::collections::HashSet<&str> = b.split(' ').collect();
    let common = wa.intersection(&wb).count() as f32;
    common / (wa.len().max(wb.len()) as f32) >= 0.6
}

/// The places where the block `src` of `texts` (one per phrase) repeats: the first phrase of each
/// and how many of its lines say the same, in order, not overlapping it nor each other. Most of
/// its lines must say the same.
pub(crate) fn repeats_of(texts: &[String], src: Range<usize>) -> Vec<(usize, usize)> {
    let n = src.len();
    if n == 0 || src.end > texts.len() {
        return vec![];
    }
    let a: Vec<String> = texts[src.clone()].iter().map(|x| norm(x)).collect();
    let with_words = a.iter().filter(|x| !x.is_empty()).count();
    if with_words == 0 {
        return vec![];
    }
    let need = ((with_words as f32 * 0.6).ceil() as usize).max(1);
    let mut out = vec![];
    let mut j = 0;
    while j + n <= texts.len() {
        if j < src.end && j + n > src.start {
            j += 1;
            continue;
        }
        let score = (0..n).filter(|&k| similar(&a[k], &norm(&texts[j + k]))).count();
        // the first line must match too, so the copy starts in the right place
        if score >= need && similar(&a[0], &norm(&texts[j])) {
            out.push((j, score));
            j += n;
        } else {
            j += 1;
        }
    }
    out
}

/// What a clone did: the (start, length) of the notes put, and how many of them were shortened
/// so as not to run over the next note.
pub(crate) struct Cloned {
    pub placed: Vec<(i32, i32)>,
    pub shortened: usize,
}

/// The phrases `src` copied over the phrases `dst` (of `player`), replacing their notes.
/// `by_phrase` (when both have as many phrases): each phrase starts where its phrase started,
/// for repeats sung with other pauses between phrases; else the whole block keeps its spacing
/// and starts where `dst` started. A note that would run over the next one is shortened; it is
/// refused if a note would start on or after one that stays.
pub(crate) fn clone_block(song: &mut Song, player: u8, src: Range<usize>, dst: Range<usize>, by_phrase: bool) -> Result<Cloned, String> {
    clone_block_over(song, player, src, dst, by_phrase, false)
}

/// Like [`clone_block`]; with `overwrite`, what the copy would run over (the start of the next
/// phrase…) is replaced too instead of refusing, so the copy ends up exactly like the original.
/// The notes of the block being copied are never touched.
pub(crate) fn clone_block_over(song: &mut Song, player: u8, src: Range<usize>, dst: Range<usize>, by_phrase: bool, overwrite: bool) -> Result<Cloned, String> {
    let lines = song.lines(player);
    if src.is_empty() || dst.is_empty() || src.end > lines.len() || dst.end > lines.len() {
        return Err(t("Ese bloque no existe en la canción").into());
    }
    if src.start < dst.end && dst.start < src.end {
        return Err(t("El sitio de destino se pisa con el bloque que se copia").into());
    }
    let by_phrase = by_phrase && src.len() == dst.len();
    // groups of notes to copy, each with where it goes and the phrase end it takes
    let mut groups: Vec<(Vec<usize>, i32, bool)> = vec![];
    if by_phrase {
        for k in 0..src.len() {
            let (s, d) = (&lines[src.start + k], &lines[dst.start + k]);
            let at = song.notes[d[0]].start - song.notes[s[0]].start;
            groups.push((s.clone(), at, song.notes[*d.last().unwrap_or(&d[0])].line_break_after));
        }
    } else {
        let s: Vec<usize> = lines[src.clone()].iter().flatten().copied().collect();
        let d0 = lines[dst.start][0];
        let dl = *lines[dst.end - 1].last().unwrap_or(&d0);
        groups.push((s.clone(), song.notes[d0].start - song.notes[s[0]].start, song.notes[dl].line_break_after));
    }
    let mut clones: Vec<Note> = vec![];
    for (notes, at, brk) in &groups {
        let n0 = clones.len();
        for &i in notes {
            let mut m = song.notes[i].clone();
            m.start += at;
            m.player = player;
            clones.push(m);
        }
        if clones.len() > n0 {
            clones.last_mut().unwrap().line_break_after = *brk;
        }
    }
    let mut gone: std::collections::HashSet<usize> = lines[dst].iter().flatten().copied().collect();
    let (c_lo, c_hi) = (clones.iter().map(|n| n.start).min().unwrap_or(0), clones.iter().map(super::super::song::Note::end).max().unwrap_or(0));
    let mut cut_before: Vec<(usize, i32)> = vec![];
    if overwrite {
        let src_set: std::collections::HashSet<usize> = lines[src].iter().flatten().copied().collect();
        for (i, n) in song.notes.iter().enumerate() {
            if n.player != player || gone.contains(&i) {
                continue;
            }
            let under = clones.iter().any(|c| n.start >= c.start && n.start < c.end()) || (n.start >= c_lo && n.start < c_hi);
            let into = n.start < c_lo && n.end() > c_lo;
            if (under || into) && src_set.contains(&i) {
                return Err(t("El sitio de destino se pisa con el bloque que se copia").into());
            }
            if under {
                gone.insert(i);
            } else if into {
                cut_before.push((i, c_lo - n.start));
            }
        }
    }
    let stay: Vec<(i32, i32)> = song.notes.iter().enumerate().filter(|(i, n)| n.player == player && !gone.contains(i)).map(|(i, n)| (n.start, cut_before.iter().find(|x| x.0 == i).map(|x| n.start + x.1.max(1)).unwrap_or(n.end()))).collect();
    // a copied note must not start under a note that stays, nor before the one before it ends
    let hit = clones.iter().filter(|c| stay.iter().any(|&(s, e)| c.start >= s && c.start < e)).count();
    if hit > 0 {
        return Err(tf("La copia no cabe: {} notas caerían encima de las que vienen después", &[hit.to_string()]));
    }
    for (i, len) in &cut_before {
        song.notes[*i].len = (*len).max(1);
        song.notes[*i].line_break_after = true;
    }
    clones.sort_by_key(|n| n.start);
    for w in clones.windows(2) {
        if w[1].start < w[0].start + 1 {
            return Err(t("La copia no cabe: dos frases se juntarían en el mismo sitio").into());
        }
    }
    // the end of a note that would run over the next one is cut
    let mut shortened = 0;
    let starts: Vec<i32> = stay.iter().map(|x| x.0).chain(clones.iter().map(|n| n.start)).collect();
    for c in &mut clones {
        if let Some(next) = starts.iter().filter(|&&s| s > c.start).min() {
            if c.end() > *next {
                c.len = (*next - c.start).max(1);
                shortened += 1;
            }
        }
    }
    let mut k = 0;
    song.notes.retain(|_| {
        let keep = !gone.contains(&k);
        k += 1;
        keep
    });
    let placed: Vec<(i32, i32)> = clones.iter().map(|n| (n.start, n.len)).collect();
    song.notes.extend(clones);
    song.sort_notes();
    Ok(Cloned { placed, shortened })
}

/// The phrases `src` (of `player`) copied whole from beat `at` on, where there may be notes or
/// nothing: the notes of this singer that start in the stretch it takes are replaced, one that
/// starts before and runs into it is shortened, and the copy is a phrase of its own (the note
/// before it ends its phrase). Returns what was put and how many notes it replaced.
pub(crate) fn place_block_at(song: &mut Song, player: u8, src: Range<usize>, at: i32) -> Result<(Cloned, usize), String> {
    let lines = song.lines(player);
    if src.is_empty() || src.end > lines.len() {
        return Err(t("Ese bloque no existe en la canción").into());
    }
    let src_notes: Vec<usize> = lines[src].iter().flatten().copied().collect();
    let offset = at - song.notes[src_notes[0]].start;
    let mut clones: Vec<Note> = src_notes
        .iter()
        .map(|&i| {
            let mut m = song.notes[i].clone();
            m.start += offset;
            m.player = player;
            m
        })
        .collect();
    let end = clones.iter().map(super::super::song::Note::end).max().unwrap_or(at);
    let b0 = song.notes[src_notes[0]].start;
    let b1 = src_notes.iter().map(|&i| song.notes[i].end()).max().unwrap_or(b0);
    if b0 < end && at < b1 {
        return Err(t("El sitio de destino se pisa con el bloque que se copia").into());
    }
    let mut shortened = 0;
    let mut replaced = 0;
    let mut kept: Vec<Note> = vec![];
    let mut others: Vec<Note> = vec![];
    for n in song.notes.drain(..) {
        if n.player != player {
            others.push(n);
        } else if n.start >= at && n.start < end {
            replaced += 1;
        } else {
            let mut n = n;
            if n.start < at && n.end() > at {
                n.len = (at - n.start).max(1);
                shortened += 1;
            }
            kept.push(n);
        }
    }
    // the copy is a phrase of its own
    if let Some(prev) = kept.iter_mut().filter(|n| n.start < at).max_by_key(|n| n.start) {
        prev.line_break_after = true;
    }
    let next = kept.iter().filter(|n| n.start >= end).map(|n| n.start).min();
    if let Some(last) = clones.last_mut() {
        last.line_break_after = next.is_some();
    }
    if let Some(next) = next {
        for c in &mut clones {
            if c.end() > next {
                c.len = (next - c.start).max(1);
                shortened += 1;
            }
        }
    }
    let placed: Vec<(i32, i32)> = clones.iter().map(|n| (n.start, n.len)).collect();
    song.notes = others;
    song.notes.extend(kept);
    song.notes.extend(clones);
    song.sort_notes();
    Ok((Cloned { placed, shortened }, replaced))
}

impl App {
    /// The block from the play line on (over notes or over nothing).
    pub(super) fn clone_at_play_line(&mut self) {
        let Some(src) = self.clone_st.src.clone() else { return };
        let at = self.play_beat().max(0);
        let lines = self.song.lines(self.active_player);
        let Some(first) = lines.get(src.start).and_then(|l| l.first()).copied() else { return };
        let Some(last) = lines.get(src.end - 1).and_then(|l| l.last()).copied() else { return };
        let (s_first, s_last) = (self.song.notes[first].start, self.song.notes[last].start);
        let mut song = self.song.clone();
        match place_block_at(&mut song, self.active_player, src.clone(), at) {
            Ok((c, replaced)) => {
                self.push_undo();
                self.song = song;
                self.dirty = true;
                let p = self.active_player;
                self.selected = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == p && c.placed.contains(&(self.song.notes[i].start, self.song.notes[i].len))).collect();
                let mut msg = if replaced > 0 {
                    tf("Bloque puesto desde la línea de reproducción: {} notas, en lugar de las {} que había ahí. Ctrl+Z lo deshace.", &[c.placed.len().to_string(), replaced.to_string()])
                } else {
                    tf("Bloque puesto desde la línea de reproducción: {} notas en un sitio vacío. Ctrl+Z lo deshace.", &[c.placed.len().to_string()])
                };
                if c.shortened > 0 {
                    msg = format!("{msg} · {}", tf("{} notas acortadas para no pisar la siguiente", &[c.shortened.to_string()]));
                }
                self.status = msg;
                // the block keeps its place in the song (the phrases before it may have changed)
                let lines = self.song.lines(p);
                let find = |b: i32| lines.iter().position(|l| l.iter().any(|&i| self.song.notes[i].start == b && !self.selected.contains(&i)));
                let moved = match (find(s_first), find(s_last)) {
                    (Some(x), Some(y)) if y >= x => x..y + 1,
                    _ => src,
                };
                self.set_clone_src(Some(moved));
                // the original on top, the copy below, to check it
                self.show_two_places(s_first, at);
                self.clone_st.show = false;
            }
            Err(e) => self.status = tf("No se ha clonado: {}", &[e]),
        }
    }

    /// The phrases (of the singer shown) that have the marked notes.
    fn phrases_of_selection(&self) -> Option<Range<usize>> {
        let lines = self.song.lines(self.active_player);
        let inside: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.iter().any(|i| self.selected.contains(i))).map(|(k, _)| k).collect();
        Some(*inside.first()?..*inside.last()? + 1)
    }

    /// The phrases of the lines marked in the lyrics box.
    fn phrases_of_box_marks(&self) -> Option<Range<usize>> {
        let (a, b) = self.lyrics_sel_lines?;
        let map = self.box_line_phrases();
        let lp = self.lyric_phrases();
        let lines = self.song.lines(self.active_player);
        let to_line = |pi: usize| lp.get(pi).and_then(|p| p.first()).and_then(|f| lines.iter().position(|l| l.contains(f)));
        let found: Vec<usize> = (a..=b).filter_map(|li| map.get(li).copied().flatten()).filter_map(to_line).collect();
        Some(*found.iter().min()?..*found.iter().max()? + 1)
    }

    /// Open the window with the block taken from the map (marked notes) or, if none, the box.
    pub(super) fn open_clone(&mut self) {
        let src = self.phrases_of_selection().or_else(|| self.phrases_of_box_marks());
        self.clone_st.show = true;
        // (its window only exists over the map)
        self.screen = Screen::Editor;
        win::raise("clone_window");
        if src.is_some() {
            self.set_clone_src(src);
        }
    }

    fn set_clone_src(&mut self, src: Option<Range<usize>>) {
        self.clone_st.src = src.clone();
        let texts: Vec<String> = song::lyrics_from_notes(&self.song, self.active_player).lines().map(std::string::ToString::to_string).collect();
        // ticked when every line says the same; the others are offered, to look at first
        self.clone_st.found = src.clone().map(|s| repeats_of(&texts, s.clone()).into_iter().map(|(j, score)| (j, score == s.len(), score)).collect()).unwrap_or_default();
        if let Some(s) = src {
            self.clone_st.dst_len = s.len();
            if self.clone_st.dst_at == 0 {
                self.clone_st.dst_at = self.clone_st.found.first().map(|x| x.0).unwrap_or(s.end);
            }
        }
    }

    /// Copy the block over the places given (first phrase, phrases replaced).
    pub(super) fn do_clone(&mut self, places: Vec<(usize, usize)>) {
        let Some(src) = self.clone_st.src.clone() else { return };
        if places.is_empty() {
            return;
        }
        self.push_undo();
        let p = self.active_player;
        let whole = self.clone_st.whole;
        let overwrite = self.clone_st.overwrite;
        // the block, by its first and last notes' beats, to find it again afterwards
        let src_beats = {
            let lines = self.song.lines(p);
            let f = lines.get(src.start).and_then(|l| l.first()).map(|&i| self.song.notes[i].start);
            let l = lines.get(src.end.saturating_sub(1)).and_then(|l| l.last()).map(|&i| self.song.notes[i].start);
            f.zip(l)
        };
        let mut placed = vec![];
        let mut shortened = 0;
        let mut errors = vec![];
        let mut src_now = src.clone();
        // from the end, so the places before keep their numbers
        let retry = places.clone();
        let mut places = places;
        places.sort_by_key(|x| std::cmp::Reverse(x.0));
        for (at, len) in places {
            if overwrite {
                // what it runs over is replaced too: the copy ends up like the original
                match clone_block_over(&mut self.song, p, src_now.clone(), at..at + len, !whole, true) {
                    Ok(c) => {
                        placed.extend(c.placed);
                        shortened += c.shortened;
                    }
                    Err(e) => errors.push(tf("frase {}: {}", &[(at + 1).to_string(), e])),
                }
                if let Some((a, b)) = src_beats {
                    let lines = self.song.lines(p);
                    let find = |x: i32| lines.iter().position(|l| l.iter().any(|&i| self.song.notes[i].start == x && !placed.contains(&(self.song.notes[i].start, self.song.notes[i].len))));
                    if let (Some(x), Some(y)) = (find(a), find(b)) {
                        src_now = x..y + 1;
                    }
                }
                continue;
            }
            if !whole && len == src_now.len() {
                // phrase by phrase: the ones that fit go, the others stay as they were
                for k in 0..len {
                    match clone_block(&mut self.song, p, src_now.start + k..src_now.start + k + 1, at + k..at + k + 1, false) {
                        Ok(c) => {
                            placed.extend(c.placed);
                            shortened += c.shortened;
                        }
                        Err(e) => errors.push(tf("frase {}: {}", &[(at + k + 1).to_string(), e])),
                    }
                }
                continue;
            }
            match clone_block(&mut self.song, p, src_now.clone(), at..at + len, !whole) {
                Ok(c) => {
                    // a place before the block with another number of phrases moves it
                    if at < src_now.start {
                        let d = src.len() as i64 - len as i64;
                        src_now = (src_now.start as i64 + d) as usize..(src_now.end as i64 + d) as usize;
                    }
                    placed.extend(c.placed);
                    shortened += c.shortened;
                }
                Err(e) => errors.push(tf("frase {}: {}", &[(at + 1).to_string(), e])),
            }
        }
        if let (Some(lines), Some(first)) = (Some(self.song.lines(p)), placed.iter().map(|x| x.0).min()) {
            // the original on top, the (first) copy below, to check it
            if let Some(&f) = lines.get(src_now.start).and_then(|l| l.first()) {
                let a = self.song.notes[f].start;
                self.show_two_places(a, first);
            }
        }
        // done: the window goes; if something didn't fit, it stays and says why
        self.clone_st.problem = if errors.is_empty() { None } else { Some((errors.join(" · "), retry)) };
        if errors.is_empty() && !placed.is_empty() {
            self.clone_st.show = false;
        }
        if !placed.is_empty() {
            self.dirty = true;
            self.selected = (0..self.song.notes.len()).filter(|&i| self.song.notes[i].player == p && placed.contains(&(self.song.notes[i].start, self.song.notes[i].len))).collect();
        }
        let mut done = tf("Bloque clonado: {} notas puestas con su letra y sus finales de frase. Ctrl+Z lo deshace.", &[placed.len().to_string()]);
        if shortened > 0 {
            done = format!("{done} · {}", tf("{} notas acortadas para no pisar la siguiente", &[shortened.to_string()]));
        }
        self.status = if errors.is_empty() {
            done
        } else if placed.is_empty() {
            tf("No se ha clonado: {}", &[errors.join(" · ")])
        } else {
            format!("{done} · {}", tf("No se ha clonado: {}", &[errors.join(" · ")]))
        };
        self.set_clone_src(Some(src_now));
    }

    pub(super) fn clone_window(&mut self, ctx: &egui::Context) {
        if !self.clone_st.show {
            return;
        }
        let dim = self.th.dim;
        let warn = crate::theme::warn();
        let mut open = true;
        let lines = self.song.lines(self.active_player);
        let texts: Vec<String> = song::lyrics_from_notes(&self.song, self.active_player).lines().map(std::string::ToString::to_string).collect();
        let total = lines.len();
        let text_of = |k: usize| -> String {
            let s = texts.get(k).cloned().unwrap_or_default();
            let s = if s.trim().is_empty() { "~".to_string() } else { s };
            if s.chars().count() > 46 { format!("{}…", s.chars().take(46).collect::<String>()) } else { s }
        };
        let times: Vec<String> = lines.iter().map(|l| l.first().map(|&i| fmt_time(self.song.beat_to_sec(self.song.notes[i].start as f64))).unwrap_or_default()).collect();
        let time_of = |k: usize| times.get(k).cloned().unwrap_or_default();
        let mut new_src: Option<Option<Range<usize>>> = None;
        let mut go: Option<Vec<(usize, usize)>> = None;
        let mut at_play = false;
        let mut retry_over: Option<Vec<(usize, usize)>> = None;
        let play_time = fmt_time(self.player.position());
        let has_sel = !self.selected.is_empty();
        let has_box = self.lyrics_sel_lines.is_some();
        Win::new(t("🔁 Clonar un bloque (estribillo…)"))
            .id(egui::Id::new("clone_window"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_width(460.0)
            .default_pos(ctx.screen_rect().center() - Vec2::new(230.0, 220.0))
            .show(ctx, |ui| {
                ui.add(egui::Label::new(RichText::new(t("Copia un trozo ya ajustado (notas, tonos, duraciones, letra y finales de frase) encima de otro sitio donde se repite. La copia empieza donde empezaba lo que sustituye. Ctrl+Z lo deshace.")).small().color(dim)).wrap());
                if let Some((why, places)) = self.clone_st.problem.clone() {
                    egui::Frame::new().fill(warn.gamma_multiply(0.12)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                        ui.label(RichText::new(t("⚠ No se ha podido clonar todo")).color(warn).strong());
                        ui.add(egui::Label::new(RichText::new(why).small()).wrap());
                        ui.add(egui::Label::new(RichText::new(t("La copia dura más que el sitio y pisaría el principio de lo que viene después. Si lo de después también está mal (es parte del mismo estribillo), sustitúyelo también y quedará igual que el original. Lo mejor: elige el estribillo entero como bloque y marca «Mantener las distancias entre frases».")).small().color(dim)).wrap());
                        if ui.button(RichText::new(t("🔁 Sustituir también lo que pisa")).strong()).clicked() {
                            retry_over = Some(places);
                        }
                    });
                }
                ui.checkbox(&mut self.clone_st.overwrite, t("Si no cabe, sustituir también lo que pise"))
                    .on_hover_text(t("La copia se pone entera aunque tape el principio de la frase siguiente: esas notas se quitan. Las notas del bloque que copias nunca se tocan."));
                ui.separator();
                ui.label(RichText::new(t("1. El bloque que copias")).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(has_sel, egui::Button::new(t("🎯 Las notas marcadas en el mapa"))).clicked() {
                        new_src = Some(self.phrases_of_selection());
                    }
                    if ui.add_enabled(has_box, egui::Button::new(t("📝 Las líneas marcadas en la caja de letra"))).clicked() {
                        new_src = Some(self.phrases_of_box_marks());
                    }
                });
                if total == 0 {
                    ui.label(RichText::new(t("La canción aún no tiene notas")).color(warn));
                    return;
                }
                let mut src = self.clone_st.src.clone().unwrap_or(0..1);
                let (mut a, mut b) = (src.start + 1, src.end);
                ui.horizontal(|ui| {
                    ui.label(t("Frases"));
                    let ra = ui.add(egui::DragValue::new(&mut a).range(1..=total));
                    ui.label("–");
                    let rb = ui.add(egui::DragValue::new(&mut b).range(1..=total));
                    if ra.changed() || rb.changed() || self.clone_st.src.is_none() {
                        let (x, y) = (a.min(b), a.max(b));
                        src = x - 1..y;
                        new_src = Some(Some(src.clone()));
                    }
                });
                ui.label(RichText::new(format!("{} · «{}» … «{}»", time_of(src.start), text_of(src.start), text_of(src.end - 1))).small().monospace());
                ui.checkbox(&mut self.clone_st.whole, t("Mantener las distancias entre frases (bloque entero)"))
                    .on_hover_text(t("Sin marcar, cada frase copiada empieza donde empezaba su frase en el otro sitio: va mejor cuando la repetición tiene otras pausas entre frases. Marcado, el bloque se copia entero tal cual, desde donde empieza el otro."));
                ui.separator();
                ui.label(RichText::new(t("2. Dónde se repite (por la letra)")).strong());
                if self.clone_st.found.is_empty() {
                    ui.label(RichText::new(t("No he encontrado otro sitio con la misma letra: elige el sitio a mano abajo.")).small().color(dim));
                } else {
                    let n = src.len();
                    for (at, on, score) in &mut self.clone_st.found {
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(on, format!("{} {}–{} · {} · «{}»", t("Frases"), *at + 1, *at + n, time_of(*at), text_of(*at)));
                            if *score < n {
                                ui.label(RichText::new(tf("{} de {} líneas iguales: mira que acabe igual", &[score.to_string(), n.to_string()])).small().color(warn))
                                    .on_hover_text(format!("«{}»", text_of(*at + n - 1)));
                            }
                        });
                    }
                    let chosen: Vec<(usize, usize)> = self.clone_st.found.iter().filter(|x| x.1).map(|x| (x.0, n)).collect();
                    if ui.add_enabled(!chosen.is_empty(), egui::Button::new(RichText::new(tf("🔁 Clonar en los {} sitios marcados", &[chosen.len().to_string()])).strong())).clicked() {
                        go = Some(chosen);
                    }
                }
                ui.separator();
                ui.label(RichText::new(t("3. O un sitio a mano")).strong());
                let mut at = self.clone_st.dst_at + 1;
                let mut len = self.clone_st.dst_len.max(1);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Sustituir desde la frase"));
                    ui.add(egui::DragValue::new(&mut at).range(1..=total));
                    ui.label(t("tantas frases:"));
                    ui.add(egui::DragValue::new(&mut len).range(1..=total));
                });
                self.clone_st.dst_at = at - 1;
                self.clone_st.dst_len = len;
                let end = (at - 1 + len).min(total);
                ui.label(RichText::new(format!("{} · «{}» … «{}»", time_of(at - 1), text_of(at - 1), text_of(end.max(at) - 1))).small().monospace());
                let overlaps = at - 1 < src.end && src.start < end;
                if overlaps {
                    ui.label(RichText::new(t("Ese sitio se pisa con el bloque que copias")).small().color(warn));
                }
                if ui.add_enabled(!overlaps && end > at - 1, egui::Button::new(t("🔁 Clonar aquí"))).clicked() {
                    go = Some(vec![(at - 1, end - (at - 1))]);
                }
                ui.separator();
                ui.label(RichText::new(t("4. O desde la línea de reproducción (también en un sitio vacío)")).strong());
                ui.label(RichText::new(tf("Pon la línea de reproducción en el mapa donde debe empezar (ahora en {}). El bloque se copia entero desde ahí; lo que haya en ese tramo se sustituye.", std::slice::from_ref(&play_time))).small().color(dim));
                if ui.button(t("📍 Clonar desde la línea de reproducción")).clicked() {
                    at_play = true;
                }
            });
        if let Some(s) = new_src {
            self.clone_st.problem = None;
            self.clone_st.dst_at = 0;
            self.set_clone_src(s);
        }
        if let Some(places) = go {
            self.do_clone(places);
        }
        if let Some(places) = retry_over {
            // undo what went in part, and do it all again over what it runs over
            self.do_undo();
            let keep = self.clone_st.overwrite;
            self.clone_st.overwrite = true;
            self.do_clone(places);
            self.clone_st.overwrite = keep;
        }
        if at_play {
            self.clone_at_play_line();
        }
        if !open {
            self.clone_st.show = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song_of(lines: &[&[(&str, i32)]]) -> Song {
        let mut s = Song::default();
        let mut beat = 0;
        for l in lines {
            for (k, (t, p)) in l.iter().enumerate() {
                let mut n = Note::new(beat, 3, *p, t);
                n.line_break_after = k + 1 == l.len();
                s.notes.push(n);
                beat += 4;
            }
            beat += 8;
        }
        if let Some(n) = s.notes.last_mut() {
            n.line_break_after = false;
        }
        s
    }

    #[test]
    fn repeats_are_found_by_their_lyrics() {
        let texts: Vec<String> = ["Ven a mí", "la no-che", "es-tro-fa", "otra", "ven a mi", "la no-che", "fin"].iter().map(|s| s.to_string()).collect();
        assert_eq!(repeats_of(&texts, 0..2), vec![(4, 2)]);
        assert_eq!(repeats_of(&texts, 2..3), vec![]);
        // a sinalefa «_» is a space between words; the last line may differ
        let texts: Vec<String> = ["Co-mo_un án-gel", "sin luz", "Llé-va-me", "x", "co-mo un án-gel", "sin luz", "nos i-re-mos"].iter().map(|s| s.to_string()).collect();
        assert_eq!(repeats_of(&texts, 0..3), vec![(4, 2)]);
    }

    #[test]
    fn a_block_is_copied_over_another_with_its_lyrics_and_ends() {
        // chorus adjusted (2 phrases) · verse · chorus not adjusted yet (2 phrases, other notes) · end
        let mut s = song_of(&[&[("Ven ", 5), ("a ", 7), ("mí ", 9)], &[("la ", 4), ("no", 2), ("che ", 0)], &[("ver", 1), ("so ", 1)], &[("ben ", 0), ("ami ", 0)], &[("la ", 0), ("noche ", 0)], &[("fin ", 3)]]);
        let dst_start = s.lines(0)[3].first().map(|&i| s.notes[i].start).unwrap();
        let placed = clone_block(&mut s, 0, 0..2, 3..5, false).unwrap().placed;
        assert_eq!(placed.len(), 6);
        let lines = s.lines(0);
        assert_eq!(lines.len(), 6);
        let text = |k: usize| lines[k].iter().map(|&i| s.notes[i].text.clone()).collect::<String>();
        assert_eq!(text(3), "Ven a mí ");
        assert_eq!(text(4), "la noche ");
        assert_eq!(text(5), "fin ");
        assert_eq!(s.notes[lines[3][0]].start, dst_start);
        assert_eq!(lines[3].iter().map(|&i| s.notes[i].pitch).collect::<Vec<_>>(), vec![5, 7, 9]);
        // the copied block is still there, unchanged
        assert_eq!(text(0), "Ven a mí ");
        // too long for the place: refused, nothing changes
        let before = s.clone();
        assert!(clone_block(&mut s, 0, 0..2, 2..3, true).is_err());
        assert_eq!(s.notes.len(), before.notes.len());
        // overlapping the block itself: refused
        assert!(clone_block(&mut s, 0, 0..2, 1..2, true).is_err());
    }

    #[test]
    fn a_block_goes_from_a_beat_on_over_notes_or_nothing() {
        let mut s = song_of(&[&[("a", 1), ("b ", 2)], &[("c", 3), ("d ", 4)], &[("x ", 0)]]);
        let n0 = s.notes.len();
        // in an empty place after the song
        let (c, replaced) = place_block_at(&mut s, 0, 0..2, 200).unwrap();
        assert_eq!((c.placed.len(), replaced), (4, 0));
        assert_eq!(s.notes.len(), n0 + 4);
        let lines = s.lines(0);
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[3].iter().map(|&i| s.notes[i].text.clone()).collect::<String>(), "ab ");
        assert_eq!(s.notes[lines[3][0]].start, 200);
        assert!(!s.notes.last().unwrap().line_break_after);
        // over notes: the ones in the stretch are replaced, the song goes on after it
        let mut s = song_of(&[&[("a", 1), ("b ", 2)], &[("x", 0), ("y ", 0)], &[("z ", 0)], &[("fin ", 0)]]);
        let at = s.lines(0)[1].first().map(|&i| s.notes[i].start).unwrap();
        let (_, replaced) = place_block_at(&mut s, 0, 0..1, at).unwrap();
        assert_eq!(replaced, 2);
        let texts: Vec<String> = s.lines(0).iter().map(|l| l.iter().map(|&i| s.notes[i].text.clone()).collect()).collect();
        assert_eq!(texts, vec!["ab ", "ab ", "z ", "fin "]);
        // on top of the block itself: refused
        assert!(place_block_at(&mut s, 0, 0..1, 1).is_err());
    }

    #[test]
    fn a_longer_copy_can_replace_what_it_runs_over() {
        // the original phrase is longer than the place of its repeat: the next phrase is in the way
        let mut s = song_of(&[&[("a", 1), ("b", 2), ("c", 3), ("d ", 4)], &[("x", 0), ("y ", 0)], &[("w", 0), ("z ", 0)], &[("fin ", 0)]]);
        // squeeze the repeat: pull its next phrase back over where the copy will go
        let next = s.lines(0)[2].clone();
        for &i in &next {
            s.notes[i].start -= 14;
        }
        let before = s.clone();
        assert!(clone_block(&mut s, 0, 0..1, 1..2, true).is_err());
        assert_eq!(s, before);
        let c = clone_block_over(&mut s, 0, 0..1, 1..2, true, true).unwrap();
        assert_eq!(c.placed.len(), 4);
        let texts: Vec<String> = s.lines(0).iter().map(|l| l.iter().map(|&i| s.notes[i].text.clone()).collect()).collect();
        assert_eq!(texts[1], "abcd ");
        // nothing overlaps and the original is untouched
        assert_eq!(texts[0], "abcd ");
        let ns: Vec<&Note> = s.notes.iter().collect();
        assert!(ns.windows(2).all(|w| w[1].start >= w[0].end()));
    }

    #[test]
    fn phrase_by_phrase_each_phrase_starts_where_its_own_did() {
        // the repeat has a shorter pause between its two phrases
        let mut s = song_of(&[&[("a", 1), ("b ", 2)], &[("c", 3), ("d ", 4)], &[("x", 0), ("y ", 0)], &[("z", 0), ("w ", 0)], &[("fin ", 0)]]);
        let target: Vec<i32> = s.lines(0)[2..4].iter().map(|l| s.notes[l[0]].start).collect();
        // pull the second phrase of the repeat closer, so the whole block would not fit
        let l3 = s.lines(0)[3].clone();
        for &i in &l3 {
            s.notes[i].start -= 4;
        }
        let target2 = vec![target[0], target[1] - 4];
        let c = clone_block(&mut s, 0, 0..2, 2..4, true).unwrap();
        let lines = s.lines(0);
        assert_eq!(lines.iter().map(|l| s.notes[l[0]].start).skip(2).take(2).collect::<Vec<_>>(), target2);
        assert_eq!(lines[2].iter().chain(&lines[3]).map(|&i| s.notes[i].text.clone()).collect::<String>(), "ab cd ");
        // nothing overlaps
        let ns: Vec<&Note> = s.notes.iter().collect();
        assert!(ns.windows(2).all(|w| w[1].start >= w[0].end()), "{:?}", c.shortened);
    }
}
