//! The lines of the lyrics box that don't match their notes, listed under the box with a way to
//! settle each one by hand, never touching anything you didn't ask for:
//! - a line with more places than its phrase has notes (for example «vo-lar ~ ~ ~» where three
//!   notes of the next line should hold «lar») takes the next notes, and the lyrics after it move
//!   along the notes as a whole, keeping where each phrase ends;
//! - a line with fewer places gives its last notes to what follows, which moves back;
//! - lines split or joined in the box are spread over the notes of their phrases;
//! - or the line goes only on its own phrase, as it is.
//!
//! Nothing is guessed: every change is one button, it says what it will do, and Ctrl+Z undoes it.

use super::lyricsbox::{box_texts, lcs_pairs, line_fits};
use super::*;
use egui::RichText;
use std::ops::Range;

/// A stretch of the box that doesn't match its notes: some lines and the phrases they sit on.
#[derive(Clone, Debug)]
pub(super) struct Pending {
    pub lines: Range<usize>,
    pub phrases: Range<usize>,
}

/// The syllables of a line as places for notes: when the line doesn't write the «~» and its
/// phrase has notes holding a syllable, those stay «~» where they are.
pub(super) fn places(sl: &[String], nl: &[usize], song: &Song) -> Vec<String> {
    let holds = nl.iter().any(|&i| song.notes[i].is_hold());
    if !holds || sl.iter().any(|s| s.trim() == "~") {
        return sl.to_vec();
    }
    let mut out = vec![];
    let mut k = 0;
    for &i in nl {
        if song.notes[i].is_hold() {
            out.push("~".to_string());
        } else if k < sl.len() {
            out.push(sl[k].clone());
            k += 1;
        } else {
            break;
        }
    }
    out.extend(sl[k..].iter().cloned());
    out
}

impl App {
    /// The stretches of the box that don't match their notes.
    pub(super) fn pending_lyrics(&self) -> Vec<Pending> {
        let texts = box_texts(&self.lyrics);
        let now = self.phrase_texts();
        let phrases = self.lyric_phrases();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        if texts.is_empty() || now.is_empty() || boxed.len() != texts.len() || phrases.len() != now.len() {
            return vec![];
        }
        let mut out = vec![];
        let (mut ai, mut bj) = (0usize, 0usize);
        for (x, y) in lcs_pairs(&texts, &now).into_iter().chain(std::iter::once((texts.len(), now.len()))) {
            if x > ai {
                if x - ai == y - bj {
                    for k in 0..x - ai {
                        let (li, pi) = (ai + k, bj + k);
                        if !line_fits(&boxed[li], &phrases[pi], &self.song) {
                            out.push(Pending { lines: li..li + 1, phrases: pi..pi + 1 });
                        }
                    }
                } else {
                    out.push(Pending { lines: ai..x, phrases: bj..y });
                }
            }
            ai = x + 1;
            bj = y + 1;
        }
        out
    }

    /// The notes of some phrases, selected and in sight in the map.
    fn show_phrases(&mut self, r: Range<usize>) {
        let phrases = self.lyric_phrases();
        let notes: Vec<usize> = phrases.get(r).map(|p| p.iter().flatten().copied().collect()).unwrap_or_default();
        if let Some(&first) = notes.first() {
            self.focus_note(first);
            self.selected = notes.into_iter().collect();
        }
    }

    /// Line `li` of the box on phrase `pi`, taking more notes from what follows or giving its
    /// last ones to it; the lyrics after it move along the notes (each syllable with the end of
    /// phrase it had). Nothing is lost: it is refused if the end of the song has no «~» notes
    /// to take the lyrics that move forward.
    pub(super) fn ripple_line(&mut self, li: usize, pi: usize) {
        let phrases = self.lyric_phrases();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let (Some(sl), Some(nl)) = (boxed.get(li), phrases.get(pi)) else { return };
        let p = places(sl, nl, &self.song);
        let idx = self.player_note_indices();
        let (Some(s), Some(e)) = (idx.iter().position(|&x| x == nl[0]), idx.iter().position(|&x| Some(&x) == nl.last())) else { return };
        let new_e = s + p.len() - 1;
        if p.is_empty() || new_e >= idx.len() {
            self.status = t("No hay notas suficientes después de esta línea").into();
            return;
        }
        // what follows, as it is now: syllable and whether a phrase ends after it
        let after: Vec<(String, bool)> = idx[e + 1..].iter().map(|&i| (self.song.notes[i].text.clone(), self.song.notes[i].line_break_after)).collect();
        let room = idx.len() - (new_e + 1);
        if after.len() > room {
            // moving forward: what falls off the end must be «~»
            if after[room..].iter().any(|(t, _)| t.trim() != "~") {
                self.status = tf("No se puede correr la letra {} notas: al final de la canción no quedan notas «~» libres. Añade notas al final o usa «Poner solo en su frase».", &[(after.len() - room).to_string()]);
                return;
            }
        }
        self.push_undo();
        for (k, &i) in idx[s..=new_e].iter().enumerate() {
            let n = &mut self.song.notes[i];
            n.text = p[k].clone();
            n.line_break_after = false;
        }
        self.song.notes[idx[new_e]].line_break_after = new_e + 1 < idx.len();
        for (k, &i) in idx[new_e + 1..].iter().enumerate() {
            let n = &mut self.song.notes[i];
            match after.get(k) {
                Some((t, b)) => {
                    n.text = t.clone();
                    n.line_break_after = *b;
                }
                // moving back: the notes left at the end hold the last syllable
                None => {
                    n.text = "~".into();
                    n.line_break_after = false;
                }
            }
        }
        if let Some(&last) = idx.last() {
            self.song.notes[last].line_break_after = false;
        }
        self.dirty = true;
        let d = new_e as i64 - e as i64;
        self.status = if d > 0 {
            tf("Línea {} puesta: usa {} notas más y la letra que sigue se ha corrido {} notas. Ctrl+Z lo deshace.", &[(li + 1).to_string(), d.to_string(), d.to_string()])
        } else {
            tf("Línea {} puesta: deja {} notas a lo que sigue, que se ha adelantado {} notas. Ctrl+Z lo deshace.", &[(li + 1).to_string(), (-d).to_string(), (-d).to_string()])
        };
    }

    /// Line `li` only on phrase `pi`, as it is: notes left over hold the last syllable, syllables
    /// left over go on the last note. Nothing else changes.
    pub(super) fn force_line(&mut self, li: usize, pi: usize) {
        let phrases = self.lyric_phrases();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let (Some(sl), Some(nl)) = (boxed.get(li), phrases.get(pi)) else { return };
        let p = places(sl, nl, &self.song);
        self.push_undo();
        for (k, &ni) in nl.iter().enumerate() {
            self.song.notes[ni].text = p.get(k).cloned().unwrap_or_else(|| "~".into());
        }
        if p.len() > nl.len() {
            let extra: String = p[nl.len()..].iter().filter(|x| x.trim() != "~").map(std::string::String::as_str).collect();
            if let Some(&last) = nl.last() {
                self.song.notes[last].text.push_str(&extra);
            }
        }
        self.dirty = true;
        self.status = tf("Línea {} puesta solo en su frase", &[(li + 1).to_string()]);
    }

    /// Places and notes of a stretch (lines split or joined in the box): (places, notes).
    fn stretch_counts(&self, pd: &Pending) -> (usize, usize) {
        let phrases = self.lyric_phrases();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let notes: Vec<usize> = phrases[pd.phrases.clone()].iter().flatten().copied().collect();
        let lines: Vec<String> = boxed[pd.lines.clone()].iter().flatten().cloned().collect();
        let p = places(&lines, &notes, &self.song);
        (p.len(), notes.len())
    }

    /// The lines of a stretch over the notes of its phrases, in order, each line a phrase (only
    /// when they have as many places as notes).
    pub(super) fn reflow_stretch(&mut self, pd: &Pending) {
        let phrases = self.lyric_phrases();
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let notes: Vec<usize> = phrases[pd.phrases.clone()].iter().flatten().copied().collect();
        let mut flat: Vec<(String, bool)> = vec![];
        for li in pd.lines.clone() {
            let l = &boxed[li];
            for (k, s) in l.iter().enumerate() {
                flat.push((s.clone(), k + 1 == l.len()));
            }
        }
        let syl: Vec<String> = flat.iter().map(|x| x.0.clone()).collect();
        let p = places(&syl, &notes, &self.song);
        if p.len() != notes.len() {
            return;
        }
        // where each line ends, counted in places (the «~» kept from the notes go with the
        // syllable before them)
        let mut ends = vec![false; p.len()];
        let mut k = 0;
        for (j, s) in p.iter().enumerate() {
            if k < flat.len() && *s == flat[k].0 {
                if flat[k].1 {
                    ends[j] = true;
                }
                k += 1;
            } else if j > 0 && ends[j - 1] {
                // a kept «~» right after a line's last syllable: the line ends after it
                ends[j - 1] = false;
                ends[j] = true;
            }
        }
        self.push_undo();
        let last_of_song = self.player_note_indices().last().copied();
        for (j, &i) in notes.iter().enumerate() {
            let n = &mut self.song.notes[i];
            n.text = p[j].clone();
            n.line_break_after = ends[j] && Some(i) != last_of_song;
        }
        self.dirty = true;
        self.status = tf("{} líneas repartidas en sus {} notas", &[pd.lines.len().to_string(), notes.len().to_string()]);
    }

    /// Neighbouring 1:1 lines that fail one way and the other but add up together:
    /// the box is right and the map's phrase ends are just in the wrong notes.
    pub(super) fn shifted_runs(&self, list: &[Pending]) -> Vec<Pending> {
        let mut out = Vec::new();
        let mut s = 0;
        while s < list.len() {
            let mut found = None;
            let mut e = s + 1;
            while e < list.len() && e - s < 8 {
                let (a, b) = (&list[e - 1], &list[e]);
                let one = |p: &Pending| p.lines.len() == 1 && p.phrases.len() == 1;
                if !one(a) || !one(b) || b.lines.start != a.lines.end || b.phrases.start != a.phrases.end {
                    break;
                }
                let pd = Pending { lines: list[s].lines.start..b.lines.end, phrases: list[s].phrases.start..b.phrases.end };
                let (p, n) = self.stretch_counts(&pd);
                if p == n {
                    found = Some((e, pd));
                    break;
                }
                e += 1;
            }
            match found {
                Some((e, pd)) => {
                    out.push(pd);
                    s = e + 1;
                }
                None => s += 1,
            }
        }
        out
    }

    /// Under the box: what doesn't match yet, and how to settle it.
    pub(super) fn pending_lyrics_ui(&mut self, ui: &mut egui::Ui) {
        let list = self.pending_lyrics();
        if list.is_empty() {
            return;
        }
        let boxed = song::syllables_from_hyphenated(&self.lyrics);
        let texts = box_texts(&self.lyrics);
        let phrases = self.lyric_phrases();
        let warn = crate::theme::warn();
        let dim = self.th.dim;
        let mut act: Option<(u8, Pending)> = None;
        let runs = self.shifted_runs(&list);
        egui::CollapsingHeader::new(RichText::new(tf("⚠ {} líneas no casan con sus notas (marcadas en la caja)", &[list.len().to_string()])).color(warn).strong())
            .id_salt("pending_lyrics")
            .default_open(true)
            .show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(t("Se quedan en la caja sin tocar las notas hasta que las arregles. Cada botón cambia solo lo que dice; Ctrl+Z lo deshace.")).small().color(dim)).wrap());
                ui.add(egui::Label::new(RichText::new(t("💡 En el mapa, las líneas rojas discontinuas son los finales de frase. Si una frase corta donde no debe, pulsa en la nota y la tecla L para poner o quitar el final. «📍 Ver en el mapa» te lleva a la frase.")).small().color(dim)).wrap());
                egui::ScrollArea::vertical().id_salt("pending_scroll").max_height(320.0).show(ui, |ui| {
                    for pd in &runs {
                        let label: String = texts[pd.lines.clone()].join(" / ");
                        let short: String = if label.chars().count() > 80 { format!("{}…", label.chars().take(80).collect::<String>()) } else { label };
                        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.5_f32,self.th.accent)).show(ui, |ui| {
                            ui.label(RichText::new(tf("💡 Arreglo rápido · líneas {} a {}", &[(pd.lines.start + 1).to_string(), pd.lines.end.to_string()])).strong().color(self.th.accent));
                            ui.label(RichText::new(short).monospace().small());
                            ui.add(egui::Label::new(RichText::new(t("Juntas tienen justo las sílabas que notas hay: la letra está bien, lo que pasa es que los finales de frase del mapa están corridos (una frase se lleva notas de la de al lado).")).small()).wrap());
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(t("✂ Recolocar los finales de frase (como en la caja)")).on_hover_text(t("Pone cada línea de la caja en sus notas, en orden, y mueve los finales de frase para que corten donde corta la caja. Las notas no se mueven ni cambian de tono. Ctrl+Z lo deshace.")).clicked() {
                                    act = Some((2, pd.clone()));
                                }
                                if ui.button(t("📍 Ver en el mapa")).clicked() {
                                    act = Some((3, pd.clone()));
                                }
                            });
                        });
                    }
                    let in_run = |pd: &Pending| runs.iter().any(|r| r.lines.start <= pd.lines.start && pd.lines.end <= r.lines.end);
                    for pd in list.iter().filter(|pd| !in_run(pd)).take(40) {
                        ui.separator();
                        let first = pd.lines.start;
                        let label: String = texts[pd.lines.clone()].join(" / ");
                        let short: String = if label.chars().count() > 60 { format!("{}…", label.chars().take(60).collect::<String>()) } else { label };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(tf("Línea {}", &[(first + 1).to_string()])).strong());
                            ui.label(RichText::new(short).monospace().small());
                        });
                        ui.horizontal_wrapped(|ui| {
                            if pd.lines.len() == 1 && pd.phrases.len() == 1 {
                                let (li, pi) = (pd.lines.start, pd.phrases.start);
                                let p = places(&boxed[li], &phrases[pi], &self.song);
                                let n = phrases[pi].len();
                                ui.label(RichText::new(tf("{} sílabas/«~» · su frase tiene {} notas", &[p.len().to_string(), n.to_string()])).small().color(warn));
                                if p.len() > n {
                                    let d = (p.len() - n).to_string();
                                    if ui.button(tf("➡ Usar {} notas más", std::slice::from_ref(&d))).on_hover_text(tf("La línea coge las {} notas siguientes y toda la letra que viene detrás se corre {} notas hacia delante (cada frase con su final). Útil cuando unas notas «~» se convirtieron en sílabas de la línea siguiente.", &[d.clone(), d])).clicked() {
                                        act = Some((0, pd.clone()));
                                    }
                                } else if p.len() < n && !p.is_empty() {
                                    let d = (n - p.len()).to_string();
                                    if ui.button(tf("⬅ Soltar {} notas", std::slice::from_ref(&d))).on_hover_text(tf("Las {} últimas notas de la frase pasan a lo que sigue y toda la letra que viene detrás se adelanta {} notas; al final de la canción quedan notas «~».", &[d.clone(), d])).clicked() {
                                        act = Some((0, pd.clone()));
                                    }
                                }
                                if ui.button(t("Poner solo en su frase")).on_hover_text(t("La línea va en las notas de su frase tal cual: si sobran notas quedan en «~», si sobran sílabas van en la última nota. No se toca nada más.")).clicked() {
                                    act = Some((1, pd.clone()));
                                }
                            } else if pd.phrases.is_empty() {
                                ui.label(RichText::new(t("No tiene frase en el mapa: añade o corta una frase ahí, o júntala con la línea de al lado")).small().color(warn));
                            } else {
                                let (p, n) = self.stretch_counts(pd);
                                ui.label(RichText::new(tf("{} líneas en la caja y {} frases en el mapa · {} sílabas/«~» para {} notas", &[pd.lines.len().to_string(), pd.phrases.len().to_string(), p.to_string(), n.to_string()])).small().color(warn));
                                if p == n
                                        && ui.button(t("Repartir en sus notas")).on_hover_text(t("Estas líneas van, en orden, en las notas de sus frases, y cada línea pasa a ser una frase (cambia dónde corta cada frase solo aquí)")).clicked()
                                {
                                    act = Some((2, pd.clone()));
                                }
                            }
                            if !pd.phrases.is_empty() && ui.button(t("📍 Ver en el mapa")).clicked() {
                                act = Some((3, pd.clone()));
                            }
                        });
                        let hint = if pd.lines.len() == 1 && pd.phrases.len() == 1 {
                            let p = places(&boxed[pd.lines.start], &phrases[pd.phrases.start], &self.song).len();
                            let n = phrases[pd.phrases.start].len();
                            if p > n {
                                t("💡 Sobran sílabas. Mira en el mapa si a la frase le falta una nota o si su final está demasiado pronto (pulsa L en la última nota que se canta para moverlo). Si la letra tiene algo de más, bórralo en la caja.")
                            } else {
                                t("💡 Sobran notas. Si una sílaba se alarga en varias notas, escribe «~» por cada nota extra (p. ej. «a-mor ~»). Si no, el final de frase está demasiado tarde: pulsa L en la última nota de la línea.")
                            }
                        } else if pd.phrases.is_empty() {
                            ""
                        } else {
                            t("💡 No hay las mismas líneas que frases. Mira si en la caja hay una línea repetida o de más, o si en el mapa falta o sobra un final de frase (tecla L). Cuando cuadren las sílabas con las notas, «Repartir en sus notas» lo arregla.")
                        };
                        if !hint.is_empty() {
                            ui.add(egui::Label::new(RichText::new(hint).small().color(dim)).wrap());
                        }
                    }
                });
            });
        if let Some((what, pd)) = act {
            match what {
                0 => self.ripple_line(pd.lines.start, pd.phrases.start),
                1 => self.force_line(pd.lines.start, pd.phrases.start),
                2 => self.reflow_stretch(&pd),
                _ => self.show_phrases(pd.phrases.clone()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song_of(texts: &[&str], breaks: &[usize]) -> Song {
        let mut s = Song::default();
        for (k, t) in texts.iter().enumerate() {
            s.notes.push(crate::song::Note { start: k as i32 * 4, len: 3, pitch: 0, text: t.to_string(), kind: crate::song::NoteKind::Normal, line_break_after: breaks.contains(&k), player: 0 });
        }
        s
    }

    #[test]
    fn holds_not_written_stay_in_their_place() {
        let s = song_of(&["vo", "lar ", "~", "~"], &[]);
        let nl = vec![0, 1, 2, 3];
        let sl: Vec<String> = vec!["vo".into(), "lar ".into()];
        assert_eq!(places(&sl, &nl, &s), vec!["vo", "lar ", "~", "~"]);
        let sl: Vec<String> = vec!["vo".into(), "lar ".into(), "mar ".into()];
        assert_eq!(places(&sl, &nl, &s), vec!["vo", "lar ", "~", "~", "mar "]);
    }
}
