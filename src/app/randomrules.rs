//! What the songs picked at random have to be like: only in Spanish, only from the eighties,
//! only pop… It applies to «3 al azar», «Sorpréndeme» and the random rounds of the party.
//! The kiosk's grid is filtered with the same criteria (others, kept apart).

use super::*;
use crate::i18n::{t, tf};
use crate::project::SongEntry;
use egui::RichText;

/// Genres shown as buttons; the rest are in a list (some libraries have more than a hundred).
const GENRES_SHOWN: usize = 12;
/// «Added lately»: in this many days.
const RECENT_DAYS: u64 = 30;

/// The criteria. An empty one leaves every song in.
#[derive(Default, Clone, PartialEq, Debug)]
pub(super) struct RandomRules {
    /// any of these languages (see `lang_key`)
    pub langs: Vec<String>,
    /// any of these genres, in lower case
    pub genres: Vec<String>,
    /// years, both included
    pub from: Option<i32>,
    pub to: Option<i32>,
    pub duets: bool,
    pub video: bool,
    pub favs: bool,
    pub unsung: bool,
    pub recent: bool,
}

/// The values of a field that can have several: «Pop, Rock», «English/Spanish».
fn parts(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ';', '/', '|']).map(str::trim).filter(|s| !s.is_empty())
}

/// The same for a language however it is written («Spanish», «Español», «castellano»…).
fn lang_key(s: &str) -> String {
    if let Some(c) = spelling::song_lang_code(s) {
        return c.to_string();
    }
    let l = s.trim().to_lowercase();
    match l.as_str() {
        "catalan" | "català" | "catalán" | "ca" => "ca".into(),
        "japanese" | "japonés" | "japones" | "日本語" | "ja" => "ja".into(),
        "korean" | "coreano" | "한국어" | "ko" => "ko".into(),
        _ => l,
    }
}

/// The name of a language in the program's own, or as the songs write it.
fn lang_name(key: &str, written: &str) -> String {
    match key {
        "es" => t("Español"),
        "en" => t("Inglés"),
        "pt" => t("Portugués"),
        "fr" => t("Francés"),
        "de" => t("Alemán"),
        "it" => t("Italiano"),
        "ca" => t("Catalán"),
        "ja" => t("Japonés"),
        "ko" => t("Coreano"),
        _ => written,
    }
    .to_string()
}

/// The year in a #YEAR («1984», «(1984)», «1984-05-02»).
fn year_of(s: &str) -> Option<i32> {
    s.split(|c: char| !c.is_ascii_digit()).find(|n| n.len() == 4).and_then(|n| n.parse().ok()).filter(|y| *y >= 1000)
}

/// Each value there is in the songs: (key, name, songs with it), the most common first.
fn values(list: &[SongEntry], field: impl Fn(&SongEntry) -> &str, key: impl Fn(&str) -> String, name: impl Fn(&str, &str) -> String) -> Vec<(String, String, usize)> {
    let mut all: std::collections::HashMap<String, (String, usize)> = Default::default();
    for e in list {
        let mut seen: Vec<String> = vec![];
        for p in parts(field(e)) {
            let k = key(p);
            if !seen.contains(&k) {
                all.entry(k.clone()).or_insert_with(|| (name(&k, p), 0)).1 += 1;
                seen.push(k);
            }
        }
    }
    let mut v: Vec<(String, String, usize)> = all.into_iter().map(|(k, (n, c))| (k, n, c)).collect();
    v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    v
}

/// Put `k` in the list, or take it out if it was there.
fn toggle(v: &mut Vec<String>, k: &str) {
    match v.iter().position(|x| x == k) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(k.to_string()),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl RandomRules {
    /// `set`: «azar» for the random songs, «kiosko» for the grid.
    pub fn from_config(c: &crate::config::Config, set: &str) -> RandomRules {
        let get = |k: &str| c.get(&format!("{set}_{k}"));
        let list = |k: &str| -> Vec<String> { get(k).unwrap_or_default().split('|').filter(|s| !s.is_empty()).map(str::to_string).collect() };
        let year = |k: &str| get(k).and_then(year_of);
        let on = |k: &str| get(k) == Some("1");
        RandomRules {
            langs: list("idiomas"),
            genres: list("generos"),
            from: year("desde"),
            to: year("hasta"),
            duets: on("duetos"),
            video: on("con_video"),
            favs: on("favoritas"),
            unsung: on("sin_cantar"),
            recent: on("recientes"),
        }
    }

    pub fn to_config(&self, c: &mut crate::config::Config, set: &str) {
        let mut put = |k: &str, v: String| c.set(&format!("{set}_{k}"), v);
        let year = |y: Option<i32>| y.map(|y| y.to_string()).unwrap_or_default();
        put("idiomas", self.langs.join("|"));
        put("generos", self.genres.join("|"));
        put("desde", year(self.from));
        put("hasta", year(self.to));
        for (k, on) in [("duetos", self.duets), ("con_video", self.video), ("favoritas", self.favs), ("sin_cantar", self.unsung), ("recientes", self.recent)] {
            put(k, if on { "1" } else { "0" }.to_string());
        }
    }

    /// Some criterion is on.
    pub fn on(&self) -> bool {
        *self != RandomRules::default()
    }

    /// `now`: seconds since 1970. A song without the data asked for stays out.
    fn matches(&self, e: &SongEntry, stats: &stats::Stats, now: u64) -> bool {
        let years = || year_of(&e.year).is_some_and(|y| self.from.is_none_or(|f| y >= f) && self.to.is_none_or(|t| y <= t));
        (!self.duets || e.duet)
            && (!self.video || e.has_video)
            && (!self.recent || e.added + RECENT_DAYS * 86400 >= now)
            && (self.from.is_none() && self.to.is_none() || years())
            && (self.langs.is_empty() || parts(&e.language).any(|p| self.langs.contains(&lang_key(p))))
            && (self.genres.is_empty() || parts(&e.genre).any(|p| self.genres.contains(&p.to_lowercase())))
            && (!self.favs || stats.is_fav(e))
            && (!self.unsung || stats.get(e).is_none_or(|s| s.plays == 0))
    }

    /// In a few words: «Español · 1980–1989 · ★ Favoritas».
    pub fn summary(&self) -> String {
        let mut v: Vec<String> = vec![];
        if !self.langs.is_empty() {
            v.push(self.langs.iter().map(|k| lang_name(k, &capital(k))).collect::<Vec<_>>().join(", "));
        }
        match (self.from, self.to) {
            (Some(a), Some(b)) if a == b => v.push(a.to_string()),
            (Some(a), Some(b)) => v.push(format!("{a}–{b}")),
            (Some(a), None) => v.push(tf("desde {}", &[a.to_string()])),
            (None, Some(b)) => v.push(tf("hasta {}", &[b.to_string()])),
            (None, None) => {}
        }
        if !self.genres.is_empty() {
            v.push(self.genres.iter().map(|g| capital(g)).collect::<Vec<_>>().join(", "));
        }
        for (on, name) in [(self.duets, t("👥 Duetos")), (self.video, t("🎬 Con vídeo")), (self.favs, t("★ Favoritas")), (self.unsung, t("Sin cantar todavía")), (self.recent, t("Añadidas hace menos de un mes"))] {
            if on {
                v.push(name.to_string());
            }
        }
        v.join(" · ")
    }

    /// The years asked for cover this whole decade.
    fn has_decade(&self, d: i32) -> bool {
        self.from.is_some_and(|f| f <= d) && self.to.is_some_and(|t| t >= d + 9)
    }

    /// Only that decade, or any year if it was already so.
    fn press_decade(&mut self, d: i32) {
        let this = (Some(d), Some(d + 9));
        (self.from, self.to) = if (self.from, self.to) == this { (None, None) } else { this };
    }

    /// What can be asked for: only the languages, years and genres there are in `list`.
    fn fields_ui(&mut self, ui: &mut egui::Ui, list: &[SongEntry]) {
        let title = |ui: &mut egui::Ui, s: &str| {
            ui.add_space(2.0);
            ui.label(RichText::new(s).strong());
        };
        let langs = values(list, |e| &e.language, lang_key, lang_name);
        if !langs.is_empty() || !self.langs.is_empty() {
            title(ui, t("Idioma"));
            chips(ui, &langs, &mut self.langs, |k| lang_name(k, &capital(k)), GENRES_SHOWN, t("Más idiomas…"));
        }
        let mut years: Vec<i32> = list.iter().filter_map(|e| year_of(&e.year)).collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        if !years.is_empty() || self.from.is_some() || self.to.is_some() {
            title(ui, t("Año"));
            ui.horizontal_wrapped(|ui| {
                let mut decades: Vec<i32> = years.iter().map(|y| y / 10 * 10).collect();
                decades.dedup();
                for d in decades.into_iter().rev() {
                    if ui.add(egui::Button::new(format!("{d}s")).selected(self.has_decade(d))).clicked() {
                        self.press_decade(d);
                    }
                }
            });
            kit::row(ui, |ui| {
                let any = t("Cualquiera");
                let text = |y: Option<i32>| y.map(|y| y.to_string()).unwrap_or_else(|| any.to_string());
                for (id, name, last) in [("random_from", t("Desde"), false), ("random_to", t("Hasta"), true)] {
                    ui.label(name);
                    let y = if last { &mut self.to } else { &mut self.from };
                    let was = *y;
                    kit::choice(ui, id, 110.0, text(*y), [any, "0000"], |ui| {
                        ui.selectable_value(y, None, any);
                        for v in &years {
                            ui.selectable_value(y, Some(*v), v.to_string());
                        }
                    });
                    // never the wrong way round: the other end follows
                    if *y != was {
                        if let (Some(a), Some(b)) = (self.from, self.to) {
                            if a > b {
                                (self.from, self.to) = if last { (Some(b), Some(b)) } else { (Some(a), Some(a)) };
                            }
                        }
                    }
                }
            });
        }
        let genres = values(list, |e| &e.genre, |g| g.to_lowercase(), |_, g| capital(g));
        if !genres.is_empty() || !self.genres.is_empty() {
            title(ui, t("Género"));
            chips(ui, &genres, &mut self.genres, capital, GENRES_SHOWN, t("Más géneros…"));
        }
        title(ui, t("Y además"));
        ui.horizontal_wrapped(|ui| {
            for (on, name) in [
                (&mut self.duets, t("👥 Duetos")),
                (&mut self.video, t("🎬 Con vídeo")),
                (&mut self.favs, t("★ Favoritas")),
                (&mut self.unsung, t("Sin cantar todavía")),
                (&mut self.recent, t("Añadidas hace menos de un mes")),
            ] {
                ui.checkbox(on, name);
            }
        });
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Buttons that stay pressed, one for each value; the chosen ones are always there, even with no
/// song (they come from another folder), so that they can be taken out.
fn chips(ui: &mut egui::Ui, all: &[(String, String, usize)], chosen: &mut Vec<String>, name: impl Fn(&str) -> String, most: usize, more: &str) -> bool {
    let mut press: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        let gone = chosen.iter().filter(|k| !all.iter().any(|a| a.0 == **k)).map(|k| (k.clone(), name(k), 0));
        let seen = all.iter().enumerate().filter(|(i, a)| *i < most || chosen.contains(&a.0)).map(|(_, a)| a.clone());
        for (k, label, n) in seen.chain(gone) {
            let b = egui::Button::new(format!("{label} ({n})")).selected(chosen.contains(&k));
            if ui.add(b).clicked() {
                press = Some(k);
            }
        }
        if all.len() > most {
            let rest: Vec<&(String, String, usize)> = all.iter().skip(most).filter(|a| !chosen.contains(&a.0)).collect();
            kit::choice(ui, ("random_more", more), 130.0, more, [more], |ui| {
                for a in rest {
                    if ui.selectable_label(false, format!("{} ({})", a.1, a.2)).clicked() {
                        press = Some(a.0.clone());
                    }
                }
            });
        }
    });
    if let Some(k) = &press {
        toggle(chosen, k);
    }
    press.is_some()
}

impl App {
    /// The songs of `list` that can come out at random: their places in it.
    pub(super) fn random_pool(&self, list: &[SongEntry]) -> Vec<usize> {
        self.songs_like(&self.game.random, list)
    }

    /// The songs of `list` that meet `r`: their places in it.
    pub(super) fn songs_like<E: std::borrow::Borrow<SongEntry>>(&self, r: &RandomRules, list: &[E]) -> Vec<usize> {
        if !r.on() {
            return (0..list.len()).collect();
        }
        let now = now_secs();
        (0..list.len()).filter(|i| r.matches(list[*i].borrow(), &self.game.stats, now)).collect()
    }

    /// Add three songs of `list` at random that aren't in the list to sing yet.
    pub(super) fn game_random3(&mut self, list: &[SongEntry]) {
        let mut pool = self.random_pool(list);
        pool.retain(|i| !self.game.playlist.iter().any(|x| x.txt == list[*i].txt));
        game::Rng::from_clock().shuffle(&mut pool);
        self.game.playlist.extend(pool.into_iter().take(3).map(|i| list[i].clone()));
    }

    /// The button «3 al azar».
    pub(super) fn random3_button(&mut self, ui: &mut egui::Ui, list: &[SongEntry]) {
        let none = self.random_pool(list).is_empty();
        let mut tip = t("Añade tres canciones de la biblioteca al azar").to_string();
        if self.game.random.on() {
            tip = format!("{tip}\n{}", self.game.random.summary());
        }
        let why = if list.is_empty() { t("No hay canciones para elegir") } else { t("Ninguna canción cumple estos criterios: quita alguno.") };
        if ui.add_enabled(!none, egui::Button::new(t("🎲 3 al azar"))).on_hover_text(tip).on_disabled_hover_text(why).clicked() {
            self.game_random3(list);
        }
    }

    /// The criteria for the songs picked at random out of `list`.
    pub(super) fn random_rules_ui(&mut self, ui: &mut egui::Ui, list: &[SongEntry]) {
        let mut r = std::mem::take(&mut self.game.random);
        let hint = t("Las canciones al azar salen solo entre las que cumplen todo lo que marques. Las que no tienen ese dato puesto no entran.");
        let changed = self.criteria_ui(ui, list, &mut r, hint, |n, all| match n {
            None => t("Sin criterios: puede salir cualquiera").to_string(),
            Some(n) => tf("Cumplen los criterios: {} de {}", &[n.to_string(), all.to_string()]),
        });
        self.game.random = r;
        if changed {
            self.save_config();
        }
    }

    /// The criteria of the songs the kiosk's grid shows, out of `list`. True when they change.
    pub(super) fn grid_rules_ui(&mut self, ui: &mut egui::Ui, list: &[SongEntry]) -> bool {
        let mut r = std::mem::take(&mut self.game.kv.only);
        let hint = t("La cuadrícula enseña solo las canciones que cumplen todo lo que marques. Las que no tienen ese dato puesto no salen.");
        let changed = self.criteria_ui(ui, list, &mut r, hint, |n, all| match n {
            None => t("Sin filtros: se ven todas").to_string(),
            Some(n) => tf("Se ven {} de {}", &[n.to_string(), all.to_string()]),
        });
        self.game.kv.only = r;
        changed
    }

    /// The fields of `r`, how many songs meet them (`count`: the text for that; None with
    /// nothing asked for) and the button to clear them.
    fn criteria_ui(&self, ui: &mut egui::Ui, list: &[SongEntry], r: &mut RandomRules, hint: &str, count: impl Fn(Option<usize>, usize) -> String) -> bool {
        let dim = if self.kiosk_on() { Color32::from_gray(160) } else { self.th.dim };
        let before = r.clone();
        ui.label(RichText::new(hint).color(dim));
        r.fields_ui(ui, list);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(r.on(), egui::Button::new(t("✖ Quitar los criterios"))).clicked() {
                *r = RandomRules::default();
            }
            let n = self.songs_like(r, list).len();
            let (text, col) = match n {
                _ if !r.on() => (count(None, list.len()), dim),
                0 => (t("Ninguna canción cumple estos criterios: quita alguno.").to_string(), crate::theme::warn()),
                _ => (count(Some(n), list.len()), crate::theme::good()),
            };
            ui.label(RichText::new(text).strong().color(col));
        });
        *r != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(language: &str, year: &str, genre: &str) -> SongEntry {
        SongEntry { artist: "A".into(), title: format!("{language}{year}{genre}"), language: language.into(), year: year.into(), genre: genre.into(), ..Default::default() }
    }

    fn count(r: &RandomRules, list: &[SongEntry]) -> usize {
        list.iter().filter(|e| r.matches(e, &Default::default(), 0)).count()
    }

    #[test]
    fn a_language_is_the_same_however_it_is_written() {
        let list = [song("Spanish", "", ""), song("Español", "", ""), song("castellano", "", ""), song("English (UK)", "", ""), song("English, Spanish", "", ""), song("Latin", "", ""), song("", "", "")];
        let es = RandomRules { langs: vec!["es".into()], ..Default::default() };
        assert_eq!(count(&es, &list), 4);
        let both = RandomRules { langs: vec!["es".into(), "latin".into()], ..Default::default() };
        assert_eq!(count(&both, &list), 5);
        assert_eq!(count(&RandomRules::default(), &list), 7);
        let v = values(&list, |e| &e.language, lang_key, |k, _| k.to_string());
        assert_eq!(v.iter().map(|x| (x.0.as_str(), x.2)).collect::<Vec<_>>(), [("es", 4), ("en", 2), ("latin", 1)]);
    }

    #[test]
    fn years_go_from_one_to_another_both_included() {
        let list = [song("", "1979", ""), song("", "1980", ""), song("", "(1989)", ""), song("", "1990-02-01", ""), song("", "", ""), song("", "84", "")];
        let mut r = RandomRules::default();
        r.press_decade(1980);
        assert!(r.has_decade(1980) && !r.has_decade(1970));
        assert_eq!(count(&r, &list), 2);
        r.press_decade(1980);
        assert!(!r.on());
        r.from = Some(1980);
        assert_eq!(count(&r, &list), 3);
        (r.from, r.to) = (None, Some(1980));
        assert_eq!(count(&r, &list), 2);
    }

    #[test]
    fn every_criterion_has_to_be_met() {
        let list = [song("Spanish", "1985", "Pop/Rock"), song("Spanish", "1985", "Folk"), song("English", "1985", "pop")];
        let r = RandomRules { langs: vec!["es".into()], genres: vec!["pop".into()], ..Default::default() };
        assert_eq!(count(&r, &list), 1);
        let recent = RandomRules { recent: true, ..Default::default() };
        let e = SongEntry { added: 1_000_000_000, ..Default::default() };
        assert!(recent.matches(&e, &Default::default(), 1_000_000_000 + 20 * 86400));
        assert!(!recent.matches(&e, &Default::default(), 1_000_000_000 + 40 * 86400));
    }
}
