//! Song manager ▸ looking at the whole collection: the same song more than once, how well
//! each song is made (the app's own checks plus its audio), counts by language, genre and
//! decade, the list exported for a spreadsheet, and sets of batch tasks saved by name.

use super::manager::Row;
use super::*;
use crate::project::SongEntry;
use egui::RichText;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ the same song twice

/// What two copies of a song have in common: artist and title in lower case, without accents,
/// without what goes in brackets («(Live)», «[VIDEO]»…) and without punctuation.
pub(crate) fn song_key(artist: &str, title: &str) -> String {
    let clean = |s: &str| -> String {
        let mut out = String::new();
        let mut depth = 0;
        for c in s.to_lowercase().chars() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth > 0 => depth -= 1,
                _ if depth > 0 => {}
                'á' | 'à' | 'â' | 'ä' | 'ã' => out.push('a'),
                'é' | 'è' | 'ê' | 'ë' => out.push('e'),
                'í' | 'ì' | 'î' | 'ï' => out.push('i'),
                'ó' | 'ò' | 'ô' | 'ö' | 'õ' => out.push('o'),
                'ú' | 'ù' | 'û' | 'ü' => out.push('u'),
                'ñ' => out.push('n'),
                'ç' => out.push('c'),
                '&' => out.push_str(" and "),
                c if c.is_alphanumeric() => out.push(c),
                _ => out.push(' '),
            }
        }
        let words: Vec<&str> = out.split_whitespace().filter(|w| !matches!(*w, "the" | "and" | "y" | "feat" | "ft")).collect();
        words.join(" ")
    };
    format!("{}|{}", clean(artist), clean(title))
}

/// The key of a row: a duet and the same song for one singer (its usual «[MULTI]» next to the
/// plain one) are two different songs, not a copy.
fn row_key(r: &Row) -> String {
    let k = song_key(&r.e.artist, &r.e.title);
    if r.e.duet {
        k + "|duo"
    } else {
        k
    }
}

/// How many times each song is in the list (1: only once).
pub(crate) fn count_copies(rows: &mut [Row]) {
    let mut n: HashMap<String, usize> = HashMap::new();
    for r in rows.iter() {
        *n.entry(row_key(r)).or_default() += 1;
    }
    for r in rows.iter_mut() {
        r.copies = n[&row_key(r)];
        if r.copies > 1 {
            r.probs.push(tf("está {} veces", &[r.copies.to_string()]));
        }
    }
}

// ------------------------------------------------------------------ how well it is made

/// What the slow look at a song found: a mark from 0 to 100, why, and its audio.
#[derive(Clone, Debug, Default)]
pub(crate) struct Analysis {
    pub quality: u8,
    pub tip: String,
    pub secs: Option<f64>,
    pub kbps: Option<u32>,
    /// «MP3», «Vorbis (OGG)»…
    pub afmt: String,
    /// «H.264 · MP4 · 1280×720»
    pub vfmt: String,
    /// «H.264 · 720p»
    pub vshort: String,
    pub vkbps: Option<u32>,
    /// problems to add to the list (the audio)
    pub probs: Vec<String>,
}

const VIDEO_EXT: [&str; 10] = ["mp4", "m4v", "mkv", "webm", "avi", "mov", "flv", "mpg", "mpeg", "wmv"];
const LOSSY_EXT: [&str; 6] = ["mp3", "ogg", "opus", "m4a", "aac", "wma"];

/// The name of an audio format: the codec, and the file type when it says something more.
fn audio_format(ext: &str, codec: Option<&str>) -> String {
    let file = ext.to_uppercase();
    let codec = match codec.map(str::to_lowercase) {
        Some(c) if c.starts_with("pcm") => "PCM".to_string(),
        Some(c) if c == "vorbis" => "Vorbis".to_string(),
        Some(c) if c == "opus" => "Opus".to_string(),
        Some(c) if !c.is_empty() => c.to_uppercase(),
        _ => return if ext == "opus" { "Opus".into() } else { file },
    };
    if codec.eq_ignore_ascii_case(&file) || file.is_empty() {
        codec
    } else {
        format!("{codec} ({file})")
    }
}

/// How long an audio file lasts, its bitrate and its format, without decoding it.
pub(crate) fn probe_audio(path: &Path) -> Option<(f64, Option<u32>, String)> {
    let file = std::fs::File::open(path).ok()?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mss = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = symphonia::core::probe::Hint::new();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    hint.with_extension(&ext);
    let probed = symphonia::default::get_probe().format(&hint, mss, &Default::default(), &Default::default()).ok()?;
    let track = probed.format.default_track()?;
    let p = &track.codec_params;
    let codec = symphonia::default::get_codecs().get_codec(p.codec).map(|d| d.short_name);
    let codec = codec.or((p.codec == symphonia::core::codecs::CODEC_TYPE_OPUS).then_some("opus"));
    let fmt = audio_format(&ext, codec);
    let secs = match (p.n_frames, p.sample_rate) {
        (Some(n), Some(sr)) if sr > 0 => n as f64 / sr as f64,
        _ => return None,
    };
    if secs <= 0.0 {
        return None;
    }
    // the bitrate only means something for audio files (a video's size is mostly picture)
    let kbps = (!VIDEO_EXT.contains(&ext.as_str())).then(|| (size as f64 * 8.0 / secs / 1000.0).round() as u32);
    Some((secs, kbps, fmt))
}

/// Below this the audio sounds poor (opus holds up better).
fn low_kbps(ext: &str) -> u32 {
    match ext {
        "opus" => 48,
        "ogg" => 80,
        _ => 96,
    }
}

/// Look at a song closely: the app's checks and its audio.
pub(crate) fn analyse(e: &SongEntry) -> Analysis {
    let mut a = Analysis { quality: 100, ..Default::default() };
    let Ok((text, _)) = crate::textenc::read(&e.txt) else { return a };
    let Ok(song) = crate::song::Song::from_txt(&text) else {
        a.quality = 0;
        a.tip = t("No se puede leer el archivo").to_string();
        return a;
    };
    let issues = crate::check::check(&song);
    let mut kinds: Vec<crate::check::Kind> = issues.iter().map(|i| i.kind).collect();
    kinds.sort();
    kinds.dedup();
    let mut score: i32 = 100;
    for k in &kinds {
        score -= if k.serious() { 25 } else { 8 };
    }
    score -= issues.len().min(10) as i32;
    let mut tips = vec![];
    if !issues.is_empty() {
        tips.push(crate::check::summary(&issues));
    }
    let dir = e.txt.parent().unwrap_or(Path::new("."));
    if e.has_audio {
        let path = dir.join(&e.audio);
        if let Some((secs, kbps, fmt)) = probe_audio(&path) {
            a.secs = Some(secs);
            a.kbps = kbps;
            a.afmt = fmt;
            let last = song.notes.iter().map(super::super::song::Note::end).max().map(|b| song.beat_to_sec(b as f64)).unwrap_or(0.0);
            if last > secs + 1.0 {
                score -= 25;
                let s = tf("el audio acaba antes que las notas ({} s de {} s)", &[format!("{secs:.0}"), format!("{last:.0}")]);
                tips.push(s.clone());
                a.probs.push(s);
            }
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            if let Some(k) = kbps.filter(|k| LOSSY_EXT.contains(&ext.as_str()) && *k < low_kbps(&ext)) {
                score -= 10;
                let s = tf("audio de poca calidad ({} kbps)", &[k.to_string()]);
                tips.push(s.clone());
                a.probs.push(s);
            }
        } else {
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            a.afmt = audio_format(&ext, None);
        }
    }
    if e.has_video {
        if let Some(v) = super::vinfo::probe(&dir.join(&e.video)) {
            a.vfmt = v.describe();
            a.vshort = v.short();
            a.vkbps = v.kbps(a.secs);
        }
    }
    a.quality = score.clamp(0, 100) as u8;
    a.tip = if tips.is_empty() { t("Sin nada que revisar").to_string() } else { tips.join("\n") };
    a
}

/// The colour of a quality mark.
pub(crate) fn quality_color(q: u8) -> Color32 {
    if q >= 85 {
        Color32::from_rgb(70, 190, 110)
    } else if q >= 60 {
        crate::theme::warn()
    } else {
        Color32::from_rgb(230, 75, 75)
    }
}

type Found = std::sync::mpsc::Receiver<(PathBuf, Analysis)>;

/// Start looking at every song in the background; the results arrive one by one.
pub(crate) fn start_analysis(rows: &[Row]) -> (Found, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let list: Vec<SongEntry> = rows.iter().map(|r| r.e.clone()).collect();
    let s = stop.clone();
    std::thread::spawn(move || {
        for e in list {
            if s.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if tx.send((e.txt.clone(), analyse(&e))).is_err() {
                return;
            }
        }
    });
    (rx, stop)
}

// ------------------------------------------------------------------ the list for a spreadsheet

fn csv_cell(s: &str) -> String {
    if s.contains([';', '"', '\n', ',']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The songs as a CSV that Excel, LibreOffice or Google Sheets open as they are
/// (UTF-8 with its mark, «;» between columns).
pub(crate) fn to_csv(rows: &[&Row]) -> String {
    let yes = |b: bool| if b { t("sí") } else { t("no") };
    let head = [t("Artista"), t("Título"), t("Idioma"), t("Edición"), t("Género"), t("Año"), t("Autor"), t("Audio"), t("Portada"), t("Fondo"), t("Vídeo"), t("Medley"), t("Dúo"), t("Calidad"), t("Duración"), "kbps", t("Formato del audio"), t("Formato del vídeo"), t("kbps del vídeo"), t("Problemas"), t("Carpeta")];
    let mut s = String::from("\u{feff}");
    s.push_str(&head.iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(";"));
    s.push_str("\r\n");
    for r in rows {
        let e = &r.e;
        let there = |n: &str| !n.is_empty() && !e.missing.iter().any(|m| m == n);
        let dur = r.secs.map(|x| format!("{}:{:02}", x as u64 / 60, x as u64 % 60)).unwrap_or_default();
        let cells = [
            e.artist.clone(),
            e.title.clone(),
            e.language.clone(),
            e.edition.clone(),
            e.genre.clone(),
            e.year.clone(),
            e.creator.clone(),
            yes(e.has_audio).to_string(),
            yes(there(&e.cover)).to_string(),
            yes(there(&e.background)).to_string(),
            yes(e.has_video).to_string(),
            yes(e.medley).to_string(),
            yes(e.duet).to_string(),
            r.quality.map(|q| q.to_string()).unwrap_or_default(),
            dur,
            r.kbps.map(|k| k.to_string()).unwrap_or_default(),
            r.afmt.clone(),
            r.vfmt.clone(),
            r.vkbps.map(|k| k.to_string()).unwrap_or_default(),
            r.probs.join(", "),
            e.txt.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        ];
        s.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(";"));
        s.push_str("\r\n");
    }
    s
}

// ------------------------------------------------------------------ counts

/// How many songs have each value (most first), with «(sin indicar)» for the empty ones.
pub(crate) fn counts(rows: &[Row], f: impl Fn(&Row) -> String) -> Vec<(String, usize)> {
    let mut m: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for r in rows {
        let v = f(r).trim().to_string();
        let e = m.entry(v.to_lowercase()).or_insert((v, 0));
        e.1 += 1;
    }
    let mut v: Vec<(String, usize)> = m.into_values().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

pub(crate) fn decade(year: &str) -> String {
    let y: String = year.chars().filter(char::is_ascii_digit).take(4).collect();
    if y.len() == 4 {
        format!("{}0s", &y[..3])
    } else {
        String::new()
    }
}

// ------------------------------------------------------------------ saved task sets

pub(crate) fn presets_path() -> PathBuf {
    crate::config::data_dir().join("gestor_tareas.json")
}

pub(crate) fn load_presets() -> BTreeMap<String, serde_json::Value> {
    std::fs::read_to_string(presets_path()).ok().and_then(|s| serde_json::from_str::<BTreeMap<String, serde_json::Value>>(&s).ok()).unwrap_or_default()
}

fn save_presets(p: &BTreeMap<String, serde_json::Value>) {
    let _ = crate::files::write_whole(&presets_path(), serde_json::to_string_pretty(p).unwrap_or_default());
}

impl App {
    /// What is ticked in the tasks panel, to be saved under a name.
    fn tasks_now(&self) -> serde_json::Value {
        let m = &self.manager;
        let tasks: Vec<String> = super::batch::TASKS.iter().zip(m.batch).filter(|x| x.1).map(|x| format!("{:?}", x.0)).collect();
        serde_json::json!({
            "tasks": tasks, "link": m.link, "rename": m.rename, "scheme": m.rename_scheme, "video": m.rename_video,
            "use_data": m.use_data, "data_only_empty": m.data_only_empty, "data": m.edit.to_vec(),
        })
    }

    fn tasks_set(&mut self, v: &serde_json::Value) {
        let m = &mut self.manager;
        let names: Vec<&str> = v["tasks"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
        for (k, task) in super::batch::TASKS.iter().enumerate() {
            m.batch[k] = names.contains(&format!("{task:?}").as_str());
        }
        m.link = v["link"].as_bool().unwrap_or(false);
        m.rename = v["rename"].as_bool().unwrap_or(false);
        m.rename_scheme = v["scheme"].as_u64().unwrap_or(0) as usize % super::manager::SCHEMES;
        m.rename_video = v["video"].as_bool().unwrap_or(false);
        m.use_data = v["use_data"].as_bool().unwrap_or(false);
        m.data_only_empty = v["data_only_empty"].as_bool().unwrap_or(false);
        if let Some(d) = v["data"].as_array() {
            for (k, x) in d.iter().take(m.edit.len()).enumerate() {
                m.edit[k] = x.as_str().unwrap_or("").to_string();
            }
        }
    }

    /// «Tareas guardadas»: choose a saved set, save the ticked ones, delete one.
    pub(super) fn presets_ui(&mut self, ui: &mut egui::Ui) {
        let presets = load_presets();
        let here = !self.manager.preset.is_empty() && presets.contains_key(&self.manager.preset);
        let mut chosen = None;
        kit::row(ui, |ui| {
            let shown = if self.manager.preset.is_empty() { t("elige…").to_string() } else { self.manager.preset.clone() };
            let w = (ui.available_width() - kit::fit(ui, ["🗑"]).x - 12.0).max(110.0);
            kit::combo(ui, "manager_presets", w, shown, |ui| {
                if presets.is_empty() {
                    ui.label(RichText::new(t("Todavía no hay ninguna")).small());
                }
                for name in presets.keys() {
                    if ui.selectable_label(*name == self.manager.preset, name).clicked() {
                        chosen = Some(name.clone());
                    }
                }
            });
            if ui.add_enabled(here, egui::Button::new("🗑")).on_hover_text(t("Borrar este grupo de tareas")).clicked() {
                let mut p = presets.clone();
                p.remove(&self.manager.preset);
                save_presets(&p);
                self.manager.preset.clear();
            }
        });
        if let Some(name) = chosen {
            self.tasks_set(&presets[&name]);
            self.manager.preset = name;
        }
        kit::row(ui, |ui| {
            let h = ui.spacing().interact_size.y;
            let w = (ui.available_width() - kit::fit(ui, [t("💾 Guardar")]).x - 12.0).max(110.0);
            ui.add_sized([w, h], egui::TextEdit::singleline(&mut self.manager.preset_new).vertical_align(egui::Align::Center).hint_text(t("Nombre para guardar las marcadas")));
            let name = self.manager.preset_new.trim().to_string();
            if ui.add_enabled(!name.is_empty(), egui::Button::new(t("💾 Guardar"))).on_hover_text(t("Guarda las tareas marcadas con este nombre para marcarlas de una vez otro día")).clicked() {
                let mut p = presets.clone();
                p.insert(name.clone(), self.tasks_now());
                save_presets(&p);
                self.manager.preset = name;
                self.manager.preset_new.clear();
            }
        });
        if ui.add_enabled(self.manager_has_tasks(), egui::Button::new(t("Desmarcar todas las tareas"))).clicked() {
            self.manager_no_tasks();
        }
    }

    /// The statistics tab: totals and counts that filter the table when clicked.
    pub(super) fn stats_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let dim = th.dim;
        let rows = &self.manager.rows;
        let n = rows.len().max(1);
        let with = |f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
        let lines = [
            (t("Canciones"), rows.len()),
            (t("Con vídeo"), with(&|r| r.e.has_video)),
            (t("Dúos"), with(&|r| r.e.duet)),
            (t("Con medley"), with(&|r| r.e.medley)),
            (t("Repetidas"), with(&|r| r.copies > 1)),
            (t("Con algún problema"), with(&|r| !r.probs.is_empty())),
        ];
        let analysed: Vec<u8> = rows.iter().filter_map(|r| r.quality).collect();
        let mut pick: Option<String> = None;
        kit::block(ui, &th, "", "", |ui| {
            egui::Grid::new("stats_totals").num_columns(2).spacing([22.0, 6.0]).show(ui, |ui| {
                for (l, v) in lines {
                    ui.label(l);
                    ui.label(RichText::new(v.to_string()).strong());
                    ui.end_row();
                }
                if !analysed.is_empty() {
                    let avg = analysed.iter().map(|&q| q as u32).sum::<u32>() / analysed.len() as u32;
                    ui.label(t("Calidad media"));
                    ui.label(RichText::new(avg.to_string()).strong().color(quality_color(avg as u8)));
                    ui.end_row();
                }
            });
        });
        let groups: [(&str, Vec<(String, usize)>); 4] = [
            (t("Idioma"), counts(rows, |r| r.e.language.clone())),
            (t("Género"), counts(rows, |r| r.e.genre.clone())),
            (t("Década"), counts(rows, |r| decade(&r.e.year))),
            (t("Edición"), counts(rows, |r| r.e.edition.clone())),
        ];
        for (title, list) in groups {
            if list.is_empty() {
                continue;
            }
            kit::block(ui, &th, title, "", |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let max = list.first().map(|x| x.1).unwrap_or(1).max(1);
                let shown = list.len().min(15);
                for (value, count) in list.iter().take(shown) {
                    let label = if value.is_empty() { t("(sin indicar)").to_string() } else { value.clone() };
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), egui::Sense::click());
                    let bar = egui::Rect::from_min_size(rect.min, Vec2::new(w * 0.45 * *count as f32 / max as f32, rect.height() - 6.0));
                    ui.painter().rect_filled(bar.translate(Vec2::new(w * 0.55, 3.0)), 3.0, th.accent.gamma_multiply(if resp.hovered() { 0.9 } else { 0.5 }));
                    let pc = ui.painter().with_clip_rect(egui::Rect::from_min_size(rect.min, Vec2::new(w * 0.55 - 4.0, rect.height())));
                    pc.text(rect.left_center(), egui::Align2::LEFT_CENTER, format!("{label} ({count}, {}%)", count * 100 / n), egui::FontId::proportional(13.0), if value.is_empty() { dim } else { ui.visuals().text_color() });
                    if resp.on_hover_text(t("Ver estas en la tabla")).clicked() && !value.is_empty() {
                        // a decade: its first three digits find its years
                        pick = Some(if title == t("Década") { value[..3].to_string() } else { value.clone() });
                    }
                }
                if list.len() > shown {
                    ui.label(RichText::new(tf("y {} más", &[(list.len() - shown).to_string()])).small().color(dim));
                }
            });
        }
        if let Some(p) = pick {
            self.manager.filter = p;
        }
    }

    /// Save the songs shown, in their order, for a spreadsheet.
    pub(super) fn export_csv(&mut self) {
        let view = self.manager_view();
        let rows: Vec<&Row> = view.iter().map(|&i| &self.manager.rows[i]).collect();
        let Some(path) = rfd::FileDialog::new().set_title(t("Exportar la lista")).set_file_name("canciones.csv").add_filter("CSV (Excel)", &["csv"]).save_file() else { return };
        self.status = match std::fs::write(&path, to_csv(&rows)) {
            Ok(()) => tf("Lista guardada: {} canciones en {}", &[rows.len().to_string(), path.display().to_string()]),
            Err(e) => tf("No se pudo guardar: {}", &[e.to_string()]),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_same_song_written_differently() {
        assert_eq!(song_key("ABBA", "Chiquitita (Español)"), song_key("Abba", "Chiquitita"));
        assert_eq!(song_key("Simon & Garfunkel", "The Boxer [VIDEO]"), song_key("Simon and Garfunkel", "Boxer"));
        assert_eq!(song_key("Maná", "Rayando el sol"), song_key("Mana", "Rayando el Sol!"));
        assert_ne!(song_key("ABBA", "SOS"), song_key("ABBA", "Mamma Mia"));
        // the duet next to the plain version is not a copy; two plain ones are
        let row = |title: &str, duet: bool| Row { e: SongEntry { artist: "Pimpinela".into(), title: title.into(), duet, ..Default::default() }, probs: vec![], alone: false, named: None, copies: 1, quality: None, quality_tip: String::new(), secs: None, kbps: None, afmt: String::new(), vfmt: String::new(), vshort: String::new(), vkbps: None, cover_hint: None };
        let mut rows = vec![row("A esa", false), row("A esa", true)];
        count_copies(&mut rows);
        assert!(rows.iter().all(|r| r.copies == 1 && r.probs.is_empty()));
        let mut rows = vec![row("A esa", false), row("A Esa", false), row("A esa", true)];
        count_copies(&mut rows);
        assert_eq!(rows.iter().map(|r| r.copies).collect::<Vec<_>>(), vec![2, 2, 1]);
    }

    #[test]
    fn the_list_opens_in_a_spreadsheet() {
        let e = SongEntry { artist: "Dúo; Candil".into(), title: "Bailar \"contigo\"".into(), year: "2018".into(), has_audio: true, ..Default::default() };
        let r = Row { e, probs: vec![], alone: true, named: Some(true), copies: 1, quality: Some(90), quality_tip: String::new(), secs: Some(185.0), kbps: Some(192), afmt: "MP3".into(), vfmt: String::new(), vshort: String::new(), vkbps: None, cover_hint: None };
        let csv = to_csv(&[&r]);
        assert!(csv.starts_with('\u{feff}'));
        let line = csv.lines().nth(1).unwrap();
        assert!(line.starts_with("\"Dúo; Candil\";\"Bailar \"\"contigo\"\"\";"), "{line}");
        assert!(line.contains(";90;3:05;192;"), "{line}");
        assert_eq!(decade("1987"), "1980s");
        assert_eq!(decade(""), "");
    }

    #[test]
    fn audio_and_checks_give_a_mark() {
        // a real short audio made with ffmpeg, shorter than the notes
        let dir = std::env::temp_dir().join(format!("ust-quality-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let Some(ff) = crate::tools::find_ffmpeg() else { return };
        let ok = std::process::Command::new(ff)
            .args(["-v", "quiet", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-b:a", "32k", "-y"])
            .arg(dir.join("a.mp3"))
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return;
        }
        let (secs, kbps, fmt) = probe_audio(&dir.join("a.mp3")).unwrap();
        assert_eq!(fmt, "MP3");
        assert!((secs - 3.0).abs() < 0.2, "{secs}");
        assert!(kbps.unwrap() < 60, "{kbps:?}");
        std::fs::write(dir.join("a.txt"), "#TITLE:t\n#ARTIST:a\n#MP3:a.mp3\n#BPM:300\n#GAP:0\n: 0 4 0 ho\n: 400 4 0 la\nE\n").unwrap();
        let e = crate::project::read_entry(&dir.join("a.txt")).unwrap();
        let a = analyse(&e);
        assert_eq!(a.probs.len(), 2, "{:?}", a.probs);
        assert!(a.quality <= 65, "{}", a.quality);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
