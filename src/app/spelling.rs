//! Spell checking of the lyrics in the song's language: a window with the words that look
//! wrong (click to go to them, or add them to your own words) and a red wavy line under them
//! in the editor.

use super::*;
use crate::spell::{self, Dictionary};
use egui::{RichText, Stroke};
use std::collections::{BTreeSet, HashSet};

#[derive(Default)]
pub(crate) struct SpellState {
    pub show: bool,
    pub underline: bool,
    pub dict: Option<Arc<Dictionary>>,
    pub dict_code: String,
    pub personal: HashSet<String>,
    /// (word, notes it is sung on)
    pub wrong: Vec<(String, Vec<usize>)>,
    pub flagged: BTreeSet<usize>,
    stamp: u64,
}

/// Language code of a song from its #LANGUAGE (in English or in the language itself).
pub(crate) fn song_lang_code(language: &str) -> Option<&'static str> {
    let l = language.trim().to_lowercase();
    let l = l.split([',', ';', '/', '(']).next().unwrap_or("").trim().to_string();
    Some(match l.as_str() {
        "spanish" | "español" | "espanol" | "castellano" | "espagnol" | "spanisch" | "spagnolo" | "espanhol" | "es" => "es",
        "english" | "inglés" | "ingles" | "anglais" | "englisch" | "inglese" | "inglês" | "en" => "en",
        "portuguese" | "português" | "portugues" | "portugués" | "portugais" | "portugiesisch" | "portoghese" | "pt" => "pt",
        "french" | "français" | "francais" | "francés" | "frances" | "französisch" | "francese" | "francês" | "fr" => "fr",
        "german" | "deutsch" | "alemán" | "aleman" | "allemand" | "tedesco" | "alemão" | "de" => "de",
        "italian" | "italiano" | "italien" | "italienisch" | "it" => "it",
        _ => return None,
    })
}

impl App {
    fn spell_code(&self) -> &'static str {
        song_lang_code(&self.song.language).unwrap_or(crate::i18n::LANGS[crate::i18n::lang()].0)
    }

    pub(super) fn open_spelling(&mut self) {
        self.spell.show = true;
        win::raise(t("🔤 Revisar ortografía"));
        self.spell.underline = true;
        self.spell.personal = spell::personal_words();
        self.ensure_dictionary();
    }

    /// Load (or download once) the dictionary for the song's language.
    fn ensure_dictionary(&mut self) {
        let code = self.spell_code();
        if self.spell.dict.is_some() && self.spell.dict_code == code {
            return;
        }
        if self.busy() {
            return;
        }
        if !spell::supported(code) {
            self.status = t("No hay diccionario para el idioma de esta canción (paso 4: Idioma)").into();
            return;
        }
        self.spell.dict = None;
        self.spell.dict_code = code.to_string();
        let local = spell::find_local(code);
        let label = if local.is_some() { t("Preparando el diccionario") } else { t("Descargando el diccionario") };
        self.spawn_free_job(label, move |p| {
            p.set(0.1);
            let r = local.map(Ok).unwrap_or_else(|| spell::download(code)).and_then(|(a, d)| Dictionary::load(&a, &d));
            JobMsg::Dict(r.map(|d| (code.to_string(), Arc::new(d))))
        });
    }

    pub(super) fn dict_done(&mut self, r: Result<(String, Arc<Dictionary>), String>) {
        match r {
            Ok((code, d)) => {
                self.spell.dict_code = code;
                self.spell.dict = Some(d);
                self.spell.stamp = 0;
                self.spell_tick();
                self.status = tf("Ortografía revisada: {} palabras dudosas", &[self.spell.wrong.len().to_string()]);
            }
            Err(e) => {
                self.status = tf("No se pudo preparar el diccionario: {}", &[e]);
                self.spell.dict_code.clear();
            }
        }
    }

    /// Recheck when the lyrics change (cheap: only when something changed).
    pub(super) fn spell_tick(&mut self) {
        if !(self.spell.show || self.spell.underline) {
            return;
        }
        let Some(dict) = self.spell.dict.clone() else { return };
        if self.spell_code() != self.spell.dict_code {
            if !self.busy() {
                self.ensure_dictionary();
            }
            return;
        }
        let idx = self.player_note_indices();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        for &i in &idx {
            let n = &self.song.notes[i];
            (i, &n.text, n.line_break_after).hash(&mut h);
        }
        self.spell.personal.len().hash(&mut h);
        let stamp = h.finish() | 1;
        if stamp == self.spell.stamp {
            return;
        }
        self.spell.stamp = stamp;
        // join syllables into words
        let mut words: Vec<(String, Vec<usize>)> = vec![];
        let mut cur = (String::new(), vec![]);
        let flush = |cur: &mut (String, Vec<usize>), words: &mut Vec<(String, Vec<usize>)>| {
            if !cur.0.trim().is_empty() {
                words.push(std::mem::take(cur));
            } else {
                *cur = (String::new(), vec![]);
            }
        };
        for &i in &idx {
            let n = &self.song.notes[i];
            let t = n.text.as_str();
            if t.trim() == "~" || t.trim().is_empty() {
                if !cur.1.is_empty() {
                    cur.1.push(i);
                }
            } else {
                if t.starts_with(' ') {
                    flush(&mut cur, &mut words);
                }
                cur.0.push_str(t.trim());
                cur.1.push(i);
                if t.ends_with(' ') {
                    flush(&mut cur, &mut words);
                }
            }
            if n.line_break_after {
                flush(&mut cur, &mut words);
            }
        }
        flush(&mut cur, &mut words);
        let mut wrong: Vec<(String, Vec<usize>)> = vec![];
        let mut flagged = BTreeSet::new();
        for (text, notes) in words {
            for w in spell::words_of(&text) {
                if self.spell.personal.contains(&w.to_lowercase()) || dict.check(&w) {
                    continue;
                }
                flagged.extend(notes.iter().cloned());
                match wrong.iter_mut().find(|(x, _)| x.to_lowercase() == w.to_lowercase()) {
                    Some(e) => e.1.extend(notes.iter().cloned()),
                    None => wrong.push((w, notes.clone())),
                }
            }
        }
        self.spell.wrong = wrong;
        self.spell.flagged = flagged;
    }

    pub(super) fn spelling_window(&mut self, ctx: &egui::Context) {
        self.spell_tick();
        let mut open = true;
        let mut go = None;
        let mut add = None;
        let dim = self.th.dim;
        Win::new(t("🔤 Revisar ortografía")).open(&mut open).default_width(380.0).default_height(420.0).show(ctx, |ui| {
            let lang = crate::i18n::LANGS.iter().find(|l| l.0 == self.spell_code()).map(|l| l.1).unwrap_or("?");
            ui.label(RichText::new(tf("Idioma de la canción: {}", &[lang.to_string()])).color(dim));
            if self.spell.dict.is_none() {
                ui.label(if self.busy() { t("Preparando el diccionario…") } else { t("No hay diccionario cargado") });
                return;
            }
            ui.checkbox(&mut self.spell.underline, t("Subrayar en el editor las palabras dudosas"));
            ui.separator();
            if self.spell.wrong.is_empty() {
                ui.colored_label(RAP, t("✔ No he encontrado palabras mal escritas"));
                return;
            }
            ui.label(tf("{} palabras dudosas. Pulsa una para ir a ella.", &[self.spell.wrong.len().to_string()]));
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("spell_words").striped(true).num_columns(3).show(ui, |ui| {
                    for (w, notes) in &self.spell.wrong {
                        if ui.link(RichText::new(w).color(Color32::from_rgb(255, 110, 90))).on_hover_text(t("Ir a la nota")).clicked() {
                            go = notes.first().copied();
                        }
                        let times = notes.iter().filter(|&&i| self.song.notes.get(i).map(|n| !n.is_hold()).unwrap_or(false)).count().max(1);
                        ui.label(RichText::new(format!("×{times}")).color(dim));
                        if ui.small_button(t("➕ Es correcta")).on_hover_text(t("La añade a tus palabras para no volver a marcarla")).clicked() {
                            add = Some(w.clone());
                        }
                        ui.end_row();
                    }
                });
            });
            ui.label(RichText::new(t("Los nombres propios, palabras inventadas o en otro idioma pueden salir marcadas aunque estén bien.")).small().color(dim));
        });
        if let Some(i) = go {
            self.focus_note(i);
        }
        if let Some(w) = add {
            spell::add_personal_word(&w);
            self.spell.personal.insert(w.to_lowercase());
        }
        if !open {
            self.spell.show = false;
        }
    }

    /// Red wavy line under a word that looks misspelled.
    pub(super) fn spell_underline(&self, painter: &egui::Painter, x: f32, y: f32, width: f32) {
        let mut pts = vec![];
        let mut k = 0.0;
        while k <= width {
            pts.push(Pos2::new(x + k, y + if (k / 2.0) as i32 % 2 == 0 { 0.0 } else { 2.0 }));
            k += 2.0;
        }
        painter.add(egui::Shape::line(pts, Stroke::new(1.0_f32, Color32::from_rgb(255, 70, 70))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_names() {
        assert_eq!(song_lang_code("Spanish"), Some("es"));
        assert_eq!(song_lang_code("Español"), Some("es"));
        assert_eq!(song_lang_code("Deutsch"), Some("de"));
        assert_eq!(song_lang_code("English, Spanish"), Some("en"));
        assert_eq!(song_lang_code("Japanese"), None);
    }
}
