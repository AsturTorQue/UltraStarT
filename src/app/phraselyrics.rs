//! Fixing lyrics the automatic detection put out of place:
//! - notes where the (separated) voice is silent — usually false notes that "ate" a syllable
//!   and pushed the rest of the phrase out of place — marked in red and deleted without losing
//!   their syllable (it goes on to the next notes of the phrase);
//! - one phrase's lyrics placed again on its notes, using the voice (new syllables start where
//!   the voice starts a new sound, never on silent notes) and the AI's word times when there are;
//! - the phrase written as text («Bus-can-do un des-te-llo») and spread over its notes;
//! - a syllable dragged from one note to another (see editor.rs).

use super::*;
use crate::song::{Note, NoteKind, Song};
use egui::RichText;
use std::collections::HashSet;

fn has_words(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && t != "~"
}

/// Below this share of voiced frames a note counts as «without voice».
const SILENT: f32 = 0.15;

/// The notes (pitched ones) where the voice doesn't sing at all. Careful on purpose, it only
/// marks what is very likely a false note:
/// - never a «~» (a held syllable: the voice often fades or loses its tone there) nor the last
///   syllable of a phrase (the end of a phrase is often soft, breathy or under the music);
/// - with the isolated voice (`voice_only`), not where the voice still sounds loud even if its
///   tone isn't clear; with the whole mix the loudness says nothing (the instruments), so the
///   tone has to be missing almost completely.
pub(super) fn silent_notes(song: &Song, track: &analysis::PitchTrack, voice_only: bool) -> Vec<usize> {
    let frame = |t: f64| analysis::frame_at(t, track.db.len());
    // how loud the voice usually is when it sings
    let mut sung: Vec<f32> = track.midi.iter().zip(&track.db).filter(|(m, _)| !m.is_nan()).map(|x| *x.1).collect();
    sung.sort_by(f32::total_cmp);
    let typical = sung.get(sung.len() / 2).copied();
    // the last note with a syllable of each phrase
    let last_words: HashSet<usize> = phrases(&song.notes).iter().filter_map(|ph| ph.iter().rev().find(|&&i| has_words(&song.notes[i].text)).copied()).collect();
    let limit = if voice_only { SILENT } else { 0.05 };
    (0..song.notes.len())
        .filter(|&i| {
            let n = &song.notes[i];
            if !matches!(n.kind, NoteKind::Normal | NoteKind::Golden) || n.is_hold() || last_words.contains(&i) {
                return false;
            }
            let (t0, t1) = (song.beat_to_sec(n.start as f64), song.beat_to_sec(n.end() as f64));
            if super::cleanup::voiced_part(track, t0, t1) >= limit {
                return false;
            }
            if voice_only {
                let (a, b) = (frame(t0), frame(t1));
                if b > a {
                    let loud = track.db[a..b].iter().sum::<f32>() / (b - a) as f32;
                    if typical.is_some_and(|ty| loud >= ty - 10.0) {
                        return false;
                    }
                }
            }
            true
        })
        .collect()
}

/// Why note `i` is red (the voice doesn't sing it) and what to do, looking at the voice around it.
pub(super) fn silent_reason_of(song: &Song, tr: &analysis::PitchTrack, i: usize) -> Option<String> {
    let n = song.notes.get(i)?;
    let (t0, t1) = (song.beat_to_sec(n.start as f64), song.beat_to_sec(n.end() as f64));
    let len = (t1 - t0).max(0.05);
    let voiced = super::cleanup::voiced_part(tr, t0, t1);
    // is the voice singing a moment before or after? (then the note is just out of place)
    let near = |a: f64, b: f64| super::cleanup::voiced_part(tr, a.max(0.0), b.max(0.0));
    // the smallest move (up to 0.6 s) that covers the most voice
    let mut best: Option<(f64, f32)> = None;
    for k in 1..=12 {
        let d = k as f64 * 0.05;
        for shift in [-d, d] {
            let v = near(t0 + shift, t1 + shift);
            if v >= 0.5 && v > voiced + 0.3 && best.is_none_or(|b| v > b.1 + 0.05) {
                best = Some((shift, v));
            }
        }
    }
    let around = near(t0 - 1.0, t0) .max(near(t1, t1 + 1.0));
    let mut out = if voiced > 0.05 {
        tf("La voz apenas se oye en esta nota ({}% del tiempo, y floja): puede ser un eco, un coro de fondo o una respiración.", &[format!("{:.0}", voiced * 100.0)])
    } else {
        t("En esta nota no se oye cantar a la voz.").to_string()
    };
    out.push('\n');
    out.push_str(&match best {
        Some((d, _)) if d < 0.0 => tf("La voz canta {} ms antes: probablemente la nota está retrasada. Muévela a la izquierda o pulsa A (Ajustar a la voz).", &[format!("{:.0}", -d * 1000.0)]),
        Some((d, _)) => tf("La voz canta {} ms después: probablemente la nota está adelantada. Muévela a la derecha o pulsa A (Ajustar a la voz).", &[format!("{:.0}", d * 1000.0)]),
        None if around < 0.1 => t("Tampoco canta justo antes ni después: si es una nota de más, Mayús+Supr la borra y pasa su sílaba a la siguiente.").to_string(),
        None if len < 0.25 => t("Es muy corta y la voz canta cerca: puede ser una consonante o un adorno. Únela a la de al lado (M) o bórrala con Mayús+Supr.").to_string(),
        None => t("Puede ser un susurro, un grito o una parte hablada que la detección no capta: escúchala con E y, si está bien, déjala.").to_string(),
    });
    Some(out)
}

/// The phrases of each singer, as note indices in order.
fn phrases(notes: &[Note]) -> Vec<Vec<usize>> {
    let mut out = vec![];
    let players: std::collections::BTreeSet<u8> = notes.iter().map(|n| n.player).collect();
    for p in players {
        let mut idx: Vec<usize> = (0..notes.len()).filter(|&i| notes[i].player == p).collect();
        idx.sort_by_key(|&i| notes[i].start);
        let mut cur = vec![];
        for i in idx {
            cur.push(i);
            if notes[i].line_break_after {
                out.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

/// Delete notes without losing lyrics: a deleted note's syllable goes to the next note of its
/// phrase and the rest of the phrase moves one note along (what a false note had pushed out
/// of place goes back); at the end of the phrase it joins the note before.
pub(crate) fn remove_keep_lyrics(notes: &[Note], del: &HashSet<usize>) -> Vec<Note> {
    let mut out = notes.to_vec();
    let mut gone: HashSet<usize> = HashSet::new();
    for ph in phrases(notes) {
        let mut ids = ph.clone();
        let mut texts: Vec<String> = ph.iter().map(|&i| notes[i].text.clone()).collect();
        // from the end, so each deletion only moves what comes after it
        for pos in (0..ids.len()).rev() {
            if !del.contains(&ids[pos]) {
                continue;
            }
            if has_words(&texts[pos]) && ids.len() > 1 {
                if pos + 1 < ids.len() {
                    super::syllables::shift_texts(&mut texts, pos, 1);
                } else {
                    super::syllables::shift_texts(&mut texts, pos, -1);
                }
            }
            if notes[ids[pos]].line_break_after && pos > 0 {
                out[ids[pos - 1]].line_break_after = true;
            }
            gone.insert(ids[pos]);
            ids.remove(pos);
            texts.remove(pos);
        }
        for (&i, t) in ids.iter().zip(texts) {
            out[i].text = t;
        }
    }
    out.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|x| x.1).collect()
}

/// What the spreading needs to know of each note of a phrase.
#[derive(Clone, Debug)]
pub(crate) struct Slot {
    pub start: f64,
    /// the voice doesn't sing here
    pub silent: bool,
    /// 0..1: how much it looks like a new syllable starts here (new tone, a pause or a dip of
    /// the voice before it)
    pub fresh: f32,
}

/// Spread `syl` over the notes of a phrase: one syllable per chosen note, «~» on the rest.
/// `expect`: when each syllable should start (from the AI's word times). Silent notes at the
/// start that get no syllable come back as None (to delete them: a phrase can't start with «~»).
pub(crate) fn spread(slots: &[Slot], syl: &[String], expect: Option<&[f64]>) -> Vec<Option<String>> {
    let (m, k) = (slots.len(), syl.len());
    if m == 0 {
        return vec![];
    }
    if k == 0 {
        return vec![Some("~".into()); m];
    }
    if k >= m {
        // more syllables than notes: in order, the extra ones on the last note
        let mut out: Vec<Option<String>> = syl[..m].iter().cloned().map(Some).collect();
        let extra: String = syl[m..].concat();
        if let Some(Some(last)) = out.last_mut() {
            last.push_str(&extra);
        }
        return out;
    }
    let pick = |i: usize, j: usize| -> f64 {
        let s = &slots[j];
        let mut c = if s.silent { 4.0 } else { 0.0 } + (1.0 - s.fresh as f64) * 0.8;
        if let Some(e) = expect.and_then(|e| e.get(i)) {
            c += (s.start - e).abs().min(2.0) * 2.0;
        }
        c
    };
    let skip = |j: usize| -> f64 {
        let s = &slots[j];
        if s.silent {
            0.0
        } else {
            s.fresh as f64 * 0.6
        }
    };
    let inf = f64::INFINITY;
    // f[i][j]: syllables 0..=i placed, the i-th on note j
    let mut f = vec![vec![inf; m]; k];
    let mut from = vec![vec![usize::MAX; m]; k];
    for (j, cell) in f[0].iter_mut().enumerate() {
        // notes before the first syllable: only silent ones (they go)
        if slots[..j].iter().all(|q| q.silent) {
            *cell = pick(0, j);
        }
    }
    for i in 1..k {
        for j in i..m {
            let mut best = inf;
            let mut arg = usize::MAX;
            let mut gap = 0.0;
            // j' from j-1 down: the notes between get «~»
            for jp in (i - 1..j).rev() {
                if f[i - 1][jp] + gap < best {
                    best = f[i - 1][jp] + gap;
                    arg = jp;
                }
                gap += skip(jp);
            }
            if best < inf {
                f[i][j] = best + pick(i, j);
                from[i][j] = arg;
            }
        }
    }
    let mut end = usize::MAX;
    let mut best = inf;
    let mut tail = 0.0;
    for j in (0..m).rev() {
        if f[k - 1][j] + tail < best {
            best = f[k - 1][j] + tail;
            end = j;
        }
        tail += skip(j);
    }
    if end == usize::MAX {
        return syl.iter().cloned().map(Some).chain(std::iter::repeat_n(Some("~".to_string()), m - k)).collect();
    }
    let mut chosen = vec![usize::MAX; k];
    let mut j = end;
    for i in (0..k).rev() {
        chosen[i] = j;
        if i > 0 {
            j = from[i][j];
        }
    }
    let mut out: Vec<Option<String>> = (0..m).map(|j| if j < chosen[0] { None } else { Some("~".to_string()) }).collect();
    for (i, &j) in chosen.iter().enumerate() {
        out[j] = Some(syl[i].clone());
    }
    out
}

/// When each syllable should start, from the AI's words around the phrase: word for word when
/// there are as many, if not spread in proportion. Inside a word, the syllables share its time.
pub(crate) fn expected_starts(syl: &[String], words: &[crate::tools::Word], t0: f64, t1: f64) -> Option<Vec<f64>> {
    let near: Vec<&crate::tools::Word> = words.iter().filter(|w| w.end > t0 - 0.3 && w.start < t1 + 0.3).collect();
    if near.is_empty() {
        return None;
    }
    // the phrase's words: the syllables up to one that ends in a space
    let mut groups: Vec<Vec<usize>> = vec![vec![]];
    for (i, s) in syl.iter().enumerate() {
        groups.last_mut().unwrap().push(i);
        if s.ends_with(' ') && i + 1 < syl.len() {
            groups.push(vec![]);
        }
    }
    let (p, w) = (groups.len(), near.len());
    let mut out = vec![0.0; syl.len()];
    for (gi, g) in groups.iter().enumerate() {
        let q = if p == w || p <= 1 { gi.min(w - 1) } else { ((gi as f64) * (w - 1) as f64 / (p - 1) as f64).round() as usize };
        let word = near[q.min(w - 1)];
        let n = g.len().max(1) as f64;
        for (k, &i) in g.iter().enumerate() {
            out[i] = word.start + (word.end - word.start).max(0.0) * k as f64 / n;
        }
    }
    Some(out)
}

/// The syllables of a phrase written as text: «Bus-can-do un» → «Bus», «can», «do », «un ».
/// A word without hyphens is split with the language's rules.
pub(crate) fn syllables_of(text: &str, lang: crate::song::SyllableLang) -> Vec<String> {
    let mut out = vec![];
    for w in text.split_whitespace() {
        let parts: Vec<String> = if crate::song::has_syllable_marks(w) && w.chars().count() > 1 {
            crate::song::split_marked(w).into_iter().map(std::string::ToString::to_string).collect()
        } else {
            crate::song::split_word(w, lang)
        };
        let n = parts.len();
        for (k, p) in parts.into_iter().enumerate() {
            out.push(if k + 1 == n { format!("{p} ") } else { p });
        }
    }
    out
}

/// A phrase's lyrics as text, with hyphens between the syllables of a word.
pub(crate) fn phrase_as_text(texts: &[String]) -> String {
    let mut s = String::new();
    for t in texts.iter().filter(|t| has_words(t)) {
        let word_end = t.ends_with(' ');
        s.push_str(t.trim());
        s.push(if word_end { ' ' } else { '-' });
    }
    s.trim_end_matches(['-', ' ']).to_string()
}

impl App {
    /// The phrase (of the singer being edited) that holds the first selected note.
    pub(super) fn selected_phrase(&self) -> Option<Vec<usize>> {
        let first = self.sel_vec().into_iter().filter(|&i| self.song.notes[i].player == self.active_player).min_by_key(|&i| self.song.notes[i].start)?;
        phrases(&self.song.notes).into_iter().find(|ph| ph.contains(&first))
    }

    fn slots(&self, ph: &[usize]) -> Vec<Slot> {
        let track = self.pitch_track();
        let sec = |b: i32| self.song.beat_to_sec(b as f64);
        ph.iter()
            .enumerate()
            .map(|(k, &i)| {
                let n = &self.song.notes[i];
                let start = sec(n.start);
                let silent = track.map(|tr| super::cleanup::voiced_part(tr, start, sec(n.end())) < SILENT).unwrap_or(false);
                let fresh = if k == 0 {
                    1.0
                } else {
                    let p = &self.song.notes[ph[k - 1]];
                    let mut f = 0.0f32;
                    if (p.pitch - n.pitch).abs() >= 1 {
                        f += 0.5;
                    }
                    if start - sec(p.end()) > 0.05 {
                        f += 0.5;
                    }
                    if track.map(|tr| super::cleanup::dip_at(tr, start) > 6.0).unwrap_or(false) {
                        f += 0.5;
                    }
                    f.min(1.0)
                };
                Slot { start, silent, fresh }
            })
            .collect()
    }

    /// Put `syl` on the notes of the phrase `ph`; silent notes left at its start are deleted.
    fn apply_spread(&mut self, ph: &[usize], syl: &[String]) -> usize {
        let slots = self.slots(ph);
        let (t0, t1) = match (ph.first(), ph.last()) {
            (Some(&a), Some(&b)) => (self.song.beat_to_sec(self.song.notes[a].start as f64), self.song.beat_to_sec(self.song.notes[b].end() as f64)),
            _ => return 0,
        };
        let expect = expected_starts(syl, &self.whisper_words, t0, t1);
        let out = spread(&slots, syl, expect.as_deref());
        self.push_undo();
        let mut del = HashSet::new();
        for (&i, t) in ph.iter().zip(out) {
            match t {
                Some(t) => self.song.notes[i].text = t,
                None => {
                    del.insert(i);
                }
            }
        }
        let gone = del.len();
        if gone > 0 {
            let mut k = 0;
            self.song.notes.retain(|_| {
                let keep = !del.contains(&k);
                k += 1;
                keep
            });
        }
        self.selected.clear();
        self.phrase_text = None;
        self.dirty = true;
        gone
    }

    /// «Recolocar la letra de esta frase»: the same syllables, placed again on its notes.
    pub(super) fn replace_phrase_lyrics(&mut self) {
        let Some(ph) = self.selected_phrase() else {
            self.status = t("Selecciona una nota de la frase").into();
            return;
        };
        let syl: Vec<String> = ph.iter().map(|&i| self.song.notes[i].text.clone()).filter(|t| has_words(t)).collect();
        if syl.is_empty() {
            self.status = t("Esta frase no tiene letra").into();
            return;
        }
        let gone = self.apply_spread(&ph, &syl);
        let how = if self.whisper_words.is_empty() { t("con la voz") } else { t("con la voz y los tiempos de la IA") };
        self.status = tf("Letra de la frase recolocada {} ({} sílabas en {} notas)", &[how.to_string(), syl.len().to_string(), (ph.len() - gone).to_string()]);
        if self.pitch_track().is_none() {
            self.status.push_str(&format!(" · {}", t("escucha la voz (🎤) para que acierte más")));
        }
    }

    /// «Repartir»: the phrase written as text, spread over its notes.
    pub(super) fn spread_phrase_text(&mut self, ph: &[usize], text: &str) {
        let syl = syllables_of(text, self.syl_lang);
        if syl.is_empty() {
            return;
        }
        let gone = self.apply_spread(ph, &syl);
        self.status = tf("Frase repartida: {} sílabas en {} notas", &[syl.len().to_string(), (ph.len() - gone).to_string()]);
    }

    /// Delete the selected notes, their syllables going on to the next notes of the phrase.
    pub(super) fn delete_selected_keep_lyrics(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        self.push_undo();
        let del: HashSet<usize> = self.selected.iter().cloned().collect();
        let n = del.len();
        self.song.notes = remove_keep_lyrics(&self.song.notes, &del);
        self.selected.clear();
        self.dirty = true;
        self.status = tf("{} notas borradas; su letra pasó a las notas siguientes", &[n.to_string()]);
    }

    /// «Borrar las notas sin voz».
    pub(super) fn delete_silent_notes(&mut self) {
        let Some(track) = self.pitch_track() else {
            self.status = t("Primero hay que escuchar la voz: empieza ahora; cuando acabe, vuelve a pulsar").into();
            self.listen_voice(pitchcheck::PitchThen::Nothing, true);
            return;
        };
        let del: HashSet<usize> = silent_notes(&self.song, track, self.vocal.is_some()).into_iter().collect();
        if del.is_empty() {
            self.status = t("No hay notas sin voz").into();
            return;
        }
        self.push_undo();
        let n = del.len();
        self.song.notes = remove_keep_lyrics(&self.song.notes, &del);
        self.song.sort_notes();
        self.selected.clear();
        self.dirty = true;
        self.status = tf("{} notas sin voz borradas; su letra pasó a las notas siguientes de su frase", &[n.to_string()]);
    }

    /// The silent notes to mark in red (none if the voice hasn't been listened to).
    pub(super) fn silent_set(&self) -> HashSet<usize> {
        if !self.mark_silent {
            return HashSet::new();
        }
        self.pitch_track().map(|tr| silent_notes(&self.song, tr, self.vocal.is_some()).into_iter().collect()).unwrap_or_default()
    }

    /// Why note `i` is red (the voice doesn't sing it) and what to do, looking at the voice around it.
    pub(super) fn silent_reason(&self, i: usize) -> Option<String> {
        silent_reason_of(&self.song, self.pitch_track()?, i)
    }

    /// Move (or swap) a syllable dragged from note `from` onto note `to`.
    pub(super) fn drop_syllable(&mut self, from: usize, to: usize) {
        if from == to || from >= self.song.notes.len() || to >= self.song.notes.len() || self.song.notes[from].player != self.song.notes[to].player {
            return;
        }
        self.push_undo();
        let a = self.song.notes[from].text.clone();
        let b = self.song.notes[to].text.clone();
        if has_words(&b) {
            self.song.notes[from].text = b;
            self.status = t("Sílabas intercambiadas").into();
        } else {
            self.song.notes[from].text = "~".into();
            self.status = t("Sílaba movida").into();
        }
        self.song.notes[to].text = a;
        self.selected = [to].into_iter().collect();
        self.phrase_text = None;
        self.dirty = true;
    }

    /// The phrase tools in the note panel.
    pub(super) fn phrase_lyric_tools(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        let Some(ph) = self.selected_phrase() else { return };
        ui.add_space(4.0);
        ui.label(RichText::new(t("Letra de la frase")).strong());
        let key = ph.first().map(|&i| (self.song.notes[i].player, self.song.notes[i].start, ph.len())).unwrap_or_default();
        let fresh = phrase_as_text(&ph.iter().map(|&i| self.song.notes[i].text.clone()).collect::<Vec<_>>());
        if self.phrase_text.as_ref().map(|x| x.0 != key).unwrap_or(true) {
            self.phrase_text = Some((key, fresh.clone()));
        }
        let mut spread_it = false;
        if let Some((_, txt)) = &mut self.phrase_text {
            let r = ui.add(egui::TextEdit::multiline(txt).desired_rows(2).desired_width(f32::INFINITY).hint_text(t("Bus-can-do un des-te-llo de sol")));
            if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command) {
                spread_it = true;
            }
        }
        ui.label(RichText::new(t("Escribe la frase con guiones entre sílabas (si no, se parten solas) y pulsa «Repartir»: cada sílaba va a una nota y la voz decide cuáles alargan con «~».")).small().color(dim));
        let mut replace = false;
        ui.horizontal_wrapped(|ui| {
            let changed = self.phrase_text.as_ref().is_some_and(|x| x.1 != fresh);
            if ui.add(egui::Button::new(t("✏ Repartir"))).on_hover_text(t("Reparte el texto escrito entre las notas de la frase (Ctrl+Intro)")).clicked() {
                spread_it = true;
            }
            if changed && ui.small_button(t("↺")).on_hover_text(t("Volver a la letra que tienen ahora las notas")).clicked() {
                self.phrase_text = Some((key, fresh.clone()));
            }
            if ui
                .button(t("🎤 Recolocar con la voz"))
                .on_hover_text(t("Vuelve a colocar las sílabas de esta frase en sus notas: una sílaba nueva donde la voz empieza un sonido nuevo, nunca en notas sin voz, y con los tiempos de las palabras de la IA si los hay. No toca el resto de la canción."))
                .clicked()
            {
                replace = true;
            }
        });
        ui.label(RichText::new(t("También puedes arrastrar una sílaba (el texto encima de la nota, o la nota con Alt) a otra nota.")).small().color(dim));
        if spread_it {
            let txt = self.phrase_text.as_ref().map(|x| x.1.clone()).unwrap_or_default();
            self.spread_phrase_text(&ph, &txt);
        } else if replace {
            self.replace_phrase_lyrics();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(texts: &[&str]) -> Vec<Note> {
        texts.iter().enumerate().map(|(k, t)| Note::new(k as i32 * 4, 3, 0, t)).collect()
    }
    fn texts(v: &[Note]) -> Vec<String> {
        v.iter().map(|n| n.text.clone()).collect()
    }

    #[test]
    fn a_red_note_says_where_the_voice_really_is() {
        // the voice sings from 1.0 s to 2.0 s; one beat = 0.1 s, so beat 10 = 1.0 s
        let frames = 400;
        let midi: Vec<f32> = (0..frames)
            .map(|f| {
                let t = analysis::frame_time(f);
                if (1.0..2.0).contains(&t) { 60.0 } else { f32::NAN }
            })
            .collect();
        let tr = analysis::PitchTrack { conf: vec![1.0; frames], db: vec![-20.0; frames], midi };
        let mut song = Song { bpm: 150.0, gap: 0.0, ..Default::default() };
        song.notes = vec![Note::new(8, 2, 0, "la "), Note::new(30, 5, 0, "sol ")];
        // just before the voice: it sings a bit later
        let early = silent_reason_of(&song, &tr, 0).unwrap();
        assert!(early.contains(&tf("La voz canta {} ms después: probablemente la nota está adelantada. Muévela a la derecha o pulsa A (Ajustar a la voz).", &["200".into()])), "{early}");
        // far from any voice
        let lost = silent_reason_of(&song, &tr, 1).unwrap();
        assert!(lost.contains(t("Tampoco canta justo antes ni después: si es una nota de más, Mayús+Supr la borra y pasa su sílaba a la siguiente.")), "{lost}");
    }

    #[test]
    fn a_false_note_goes_and_its_syllable_moves_on() {
        // «la» landed on a false note (index 1); everyone after it is one note late
        let mut v = notes(&["Ho", "la ", "que ", "tal"]);
        v.push(Note::new(20, 3, 0, "~"));
        v[4].line_break_after = true;
        let del: HashSet<usize> = [1].into_iter().collect();
        let out = remove_keep_lyrics(&v, &del);
        assert_eq!(texts(&out), vec!["Ho", "la ", "que ", "tal"]);
        assert!(out.last().unwrap().line_break_after);
        // a «~» note just goes
        let v = notes(&["Ho", "~", "la "]);
        let out = remove_keep_lyrics(&v, &[1].into_iter().collect());
        assert_eq!(texts(&out), vec!["Ho", "la "]);
        // the last note of a phrase: its syllable joins the one before
        let v = notes(&["Ho", "la "]);
        let out = remove_keep_lyrics(&v, &[1].into_iter().collect());
        assert_eq!(texts(&out), vec!["Hola "]);
    }

    #[test]
    fn spreading_skips_silent_notes_and_follows_new_sounds() {
        let s = |start: f64, silent: bool, fresh: f32| Slot { start, silent, fresh };
        // 5 notes, 3 syllables: note 1 is silent, note 3 continues note 2 (same sound)
        let slots = vec![s(0.0, false, 1.0), s(0.3, true, 1.0), s(0.6, false, 1.0), s(0.9, false, 0.0), s(1.2, false, 1.0)];
        let syl: Vec<String> = ["Ho", "la ", "sol "].iter().map(|x| x.to_string()).collect();
        let out = spread(&slots, &syl, None);
        assert_eq!(out, vec![Some("Ho".into()), Some("~".into()), Some("la ".into()), Some("~".into()), Some("sol ".into())]);
        // a silent note at the start is left out (to delete)
        let slots = vec![s(0.0, true, 1.0), s(0.3, false, 1.0), s(0.6, false, 1.0)];
        let syl: Vec<String> = ["Ho", "la "].iter().map(|x| x.to_string()).collect();
        assert_eq!(spread(&slots, &syl, None), vec![None, Some("Ho".into()), Some("la ".into())]);
        // the AI's times win over the sound when they disagree
        let slots = vec![s(0.0, false, 1.0), s(0.5, false, 1.0), s(1.0, false, 1.0), s(1.5, false, 1.0)];
        let syl: Vec<String> = ["a ", "b "].iter().map(|x| x.to_string()).collect();
        assert_eq!(spread(&slots, &syl, Some(&[0.0, 1.5])), vec![Some("a ".into()), Some("~".into()), Some("~".into()), Some("b ".into())]);
        // more syllables than notes: nothing is lost
        let slots = vec![s(0.0, false, 1.0)];
        assert_eq!(spread(&slots, &syl, None), vec![Some("a b ".into())]);
    }

    #[test]
    fn a_phrase_as_text_and_back() {
        let t = phrase_as_text(&["Bus".into(), "can".into(), "do ".into(), "~".into(), "un ".into(), "sol".into()]);
        assert_eq!(t, "Bus-can-do un sol");
        let syl = syllables_of(&t, crate::song::SyllableLang::Spanish);
        assert_eq!(syl, vec!["Bus", "can", "do ", "un ", "sol "]);
        // without hyphens the words are split by the language's rules
        let syl = syllables_of("buscando", crate::song::SyllableLang::Spanish);
        assert_eq!(syl.concat(), "buscando ");
        assert!(syl.len() >= 3, "{syl:?}");
        let w = |text: &str, start: f64, end: f64| crate::tools::Word { text: text.into(), start, end, line_end: false };
        let e = expected_starts(&syl_vec(&["Ho", "la ", "sol "]), &[w("Hola", 1.0, 1.6), w("sol", 2.0, 2.5)], 0.9, 2.6).unwrap();
        assert_eq!(e, vec![1.0, 1.3, 2.0]);
    }

    #[test]
    fn only_likely_false_notes_are_marked_without_voice() {
        // 1 beat = 0.1 s; 6 notes of 0.3 s every 0.5 s: «Ho» «la» «~» «que» «tal» (end of phrase)
        // and «sol» in a second phrase
        let mut song = Song::default();
        song.bpm = 150.0;
        song.gap = 0.0;
        song.notes = vec![Note::new(0, 3, 0, "Ho"), Note::new(5, 3, 0, "la "), Note::new(10, 3, 0, "~"), Note::new(15, 3, 0, "que "), Note::new(20, 3, 0, "tal "), Note::new(30, 3, 0, "sol ")];
        song.notes[4].line_break_after = true;
        // no tone anywhere but under «Ho» and «sol»
        let frames = 400;
        let mut tr = analysis::PitchTrack { midi: vec![f32::NAN; frames], conf: vec![0.0; frames], db: vec![-60.0; frames] };
        let fr = |t: f64| ((t - analysis::FRAME_OFFSET_S) / analysis::HOP_S).round().max(0.0) as usize;
        for (a, b) in [(0.0, 0.3), (3.0, 3.3)] {
            for k in fr(a)..fr(b) {
                tr.midi[k] = 60.0;
                tr.db[k] = -20.0;
            }
        }
        // «la» and «que» are marked; not the «~», nor «tal» (end of phrase)
        assert_eq!(silent_notes(&song, &tr, true), vec![1, 3]);
        // with the isolated voice, a loud voice without a clear tone isn't marked
        for k in fr(1.5)..fr(1.8) {
            tr.db[k] = -22.0;
        }
        assert_eq!(silent_notes(&song, &tr, true), vec![1]);
        // with the whole mix the loudness doesn't count, the tone alone does
        assert_eq!(silent_notes(&song, &tr, false), vec![1, 3]);
    }

    fn syl_vec(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
}
