//! «Pasar a letras latinas»: Japanese lyrics to romaji and Korean to the Revised Romanization,
//! in the lyrics box (with the syllables already split) or straight on the notes.

use super::*;
use crate::i18n::{t, tf};
use crate::romanize;
use egui::RichText;

/// what was converted: the new lyrics and/or (note index, new text)
pub(super) type Romanized = Result<(Option<String>, Vec<(usize, String)>), String>;

/// The kanji of these texts read in kana by the dictionary; only the texts with kanji go to it,
/// and the spaces around each text are kept as they were.
fn kana_of(mut items: Vec<String>, words: bool) -> Result<Vec<String>, String> {
    let which: Vec<usize> = (0..items.len()).filter(|&i| romanize::has_kanji(&items[i])).collect();
    if which.is_empty() {
        return Ok(items);
    }
    let cores: Vec<String> = which.iter().map(|&i| items[i].trim().to_string()).collect();
    let kana = tools::kanji_to_kana(&cores, words)?;
    for (&i, k) in which.iter().zip(kana) {
        let s = &items[i];
        let lead = &s[..s.len() - s.trim_start().len()];
        let tail = &s[s.trim_end().len()..];
        items[i] = format!("{lead}{}{tail}", k.trim());
    }
    Ok(items)
}

impl App {
    fn notes_have_cjk(&self) -> bool {
        self.song.notes.iter().any(|n| romanize::has_cjk(&n.text))
    }

    /// Only shown when the lyrics or the notes have Japanese or Korean letters.
    pub(super) fn romanize_ui(&mut self, ui: &mut egui::Ui) {
        let in_lyrics = romanize::has_cjk(&self.lyrics);
        let in_notes = self.notes_have_cjk();
        if !in_lyrics && !in_notes {
            return;
        }
        let kanji = romanize::has_kanji(&self.lyrics) || self.song.notes.iter().any(|n| romanize::has_kanji(&n.text));
        let dim = self.th.dim;
        ui.add_space(4.0);
        ui.label(RichText::new(t("🔤 Letra en japonés o coreano")).strong());
        ui.add(egui::Label::new(RichText::new(t("Se puede pasar a letras latinas (romaji o romanización) para cantarla sin saber leerla. El japonés queda separado por sílabas (sa-ku-ra), listo para las notas.")).small().color(dim)).wrap());
        let need_dict = kanji && !tools::has_kakasi();
        if need_dict {
            ui.colored_label(crate::theme::warn(), t("Tiene kanji: para leerlos hace falta un diccionario pequeño (unos 20 MB, necesita Python). Sin él, los kanji se quedan como están."));
            if ui.add_enabled(!self.installing("kakasi"), egui::Button::new(t("⬇ Instalar el diccionario de kanji"))).clicked() {
                self.start_install_extra("kakasi");
            }
        }
        ui.horizontal_wrapped(|ui| {
            let tip = t("Puedes deshacerlo con Ctrl+Z");
            if in_lyrics && ui.add_enabled(!self.busy(), egui::Button::new(t("Pasar la letra a letras latinas"))).on_hover_text(tip).clicked() {
                self.start_romanize(true, false);
            }
            if in_notes && ui.add_enabled(!self.busy(), egui::Button::new(t("Pasar las notas a letras latinas"))).on_hover_text(tip).clicked() {
                self.start_romanize(false, true);
            }
        });
    }

    pub(super) fn start_romanize(&mut self, lyrics: bool, notes: bool) {
        if self.busy() {
            return;
        }
        let text = lyrics.then(|| self.lyrics.clone());
        let note_texts: Vec<(usize, String)> = if notes {
            self.song.notes.iter().enumerate().filter(|(_, n)| romanize::has_cjk(&n.text)).map(|(i, n)| (i, n.text.clone())).collect()
        } else {
            vec![]
        };
        let dict = tools::has_kakasi();
        self.spawn_job(t("Pasando la letra a letras latinas"), move |p| {
            let r = (|| -> Romanized {
                p.set(0.1);
                let new_lyrics = match text {
                    Some(text) => {
                        let lines: Vec<String> = text.split('\n').map(std::string::ToString::to_string).collect();
                        let lines = if dict { kana_of(lines, true)? } else { lines };
                        Some(romanize::lyrics_to_latin(&lines.join("\n")))
                    }
                    None => None,
                };
                p.set(0.5);
                let mut texts: Vec<String> = note_texts.iter().map(|(_, s)| s.clone()).collect();
                if dict {
                    texts = kana_of(texts, false)?;
                }
                let out = note_texts.iter().zip(texts).map(|((i, _), s)| (*i, romanize::note_to_latin(&s))).collect();
                p.set(1.0);
                Ok((new_lyrics, out))
            })();
            JobMsg::Romanized(r)
        });
    }

    pub(super) fn romanize_done(&mut self, r: Romanized) {
        match r {
            Ok((lyrics, notes)) => {
                self.push_undo();
                let mut changed = 0;
                if let Some(l) = lyrics {
                    if l != self.lyrics {
                        self.lyrics = l;
                        changed += 1;
                    }
                }
                for (i, s) in &notes {
                    if let Some(n) = self.song.notes.get_mut(*i) {
                        n.text = s.clone();
                    }
                }
                changed += notes.len();
                self.dirty = true;
                let left = romanize::has_kanji(&self.lyrics) || self.song.notes.iter().any(|n| romanize::has_kanji(&n.text));
                self.status = if left {
                    t("Pasado a letras latinas, menos los kanji (instala el diccionario de kanji para leerlos)").into()
                } else if changed > 0 {
                    tf("Pasado a letras latinas ({} cambios). Revisa que suene bien: un ordenador no siempre lee bien el japonés.", &[changed.to_string()])
                } else {
                    t("No había nada que pasar a letras latinas").into()
                };
            }
            Err(e) => {
                self.status = tf("Error: {}", &[e]);
            }
        }
    }
}
