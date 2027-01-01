//! Tools ▸ Song manager: every song of a folder in one table (sorted by any column, searched,
//! only the ones with something wrong), what each one is missing, changing the data of several
//! at once, linking files that are in the folder but not in the .txt, putting folder and file
//! names in order («Artista - Título») and UltraStar playlists (.upl).

use super::*;
use crate::project::SongEntry;
use egui::{Align2, FontId, Rect, RichText, Sense, Stroke};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const AUDIO_EXTS: &[&str] = &["mp3", "ogg", "opus", "m4a", "aac", "flac", "wav", "wma"];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "webm", "mov", "mpg", "mpeg", "m4v", "divx", "flv", "wmv"];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];

#[derive(Clone, Copy, PartialEq, Default)]
pub(crate) enum Col {
    #[default]
    Artist,
    Title,
    Audio,
    Cover,
    Background,
    Video,
    Medley,
    Duet,
    Utf8,
    Name,
    Language,
    Edition,
    Genre,
    Year,
    Creator,
    Quality,
    AFmt,
    VFmt,
    Problems,
}

/// A column of the table: its width (> 0: pixels; < 0: a share of what is left), its title
/// and what it means.
pub(crate) struct ColSpec {
    pub c: Col,
    pub w: f32,
    pub head: &'static str,
    pub tip: &'static str,
}

fn columns() -> Vec<ColSpec> {
    let c = |c: Col, w: f32, head: &'static str, tip: &'static str| ColSpec { c, w, head, tip };
    vec![
        c(Col::Artist, -0.2, t("Artista"), ""),
        c(Col::Title, -0.24, t("Título"), ""),
        c(Col::Audio, 26.0, "🎵", t("Audio")),
        c(Col::Cover, 26.0, "🖼", t("Portada")),
        c(Col::Background, 26.0, "🌄", t("Fondo")),
        c(Col::Video, 26.0, "🎬", t("Vídeo")),
        c(Col::Medley, 26.0, "⭐", t("Medley: el estribillo está marcado")),
        c(Col::Duet, 26.0, "👥", t("Dúo")),
        c(Col::Utf8, 26.0, "Ñ", t("Texto en UTF-8 (las letras como ñ o las tildes se leen bien en cualquier programa)")),
        c(Col::Name, 26.0, "📁", t("La carpeta y el .txt se llaman «Artista - Título», como los nombra UltraStar. Solo es orden: la canción funciona igual")),
        c(Col::Language, 80.0, t("Idioma"), ""),
        c(Col::Edition, -0.16, t("Edición"), ""),
        c(Col::Genre, -0.1, t("Género"), ""),
        c(Col::Year, 46.0, t("Año"), ""),
        c(Col::Creator, -0.1, t("Autor"), ""),
        c(Col::Quality, 56.0, t("Calidad"), t("De 0 a 100: lo que encuentra la revisión de la app (notas que se pisan, BPM raro, frases imposibles…) y el audio (si acaba antes que las notas o tiene poca calidad). Pasa el ratón por la fila para ver el porqué")),
        c(Col::AFmt, 92.0, t("🎵 Formato"), t("Formato del audio y su calidad (kbps: cuanto más, mejor suena)")),
        c(Col::VFmt, 124.0, t("🎬 Formato"), t("Formato del vídeo, alto de la imagen y kbps (cuanto más, más nítido se ve y más ocupa). Lo completo, en el panel de la izquierda")),
        c(Col::Problems, -0.2, t("Problemas"), ""),
    ]
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    Yes,
    No,
    Bad,
    Warn,
    Duet,
    Blank,
}

/// What a check column shows for a song (None: not a check column).
fn mark(r: &Row, c: Col) -> Option<Mark> {
    let e = &r.e;
    let file = |name: &str, needed: bool| {
        if name.is_empty() {
            if needed {
                Mark::Bad
            } else {
                Mark::No
            }
        } else if e.missing.iter().any(|m| m == name) {
            Mark::Bad
        } else {
            Mark::Yes
        }
    };
    Some(match c {
        Col::Audio => {
            if e.has_audio {
                Mark::Yes
            } else {
                Mark::Bad
            }
        }
        Col::Cover => file(&e.cover, true),
        Col::Background => file(&e.background, false),
        Col::Video => file(&e.video, false),
        Col::Medley => {
            if e.medley {
                Mark::Yes
            } else {
                Mark::No
            }
        }
        Col::Duet => {
            if e.duet {
                Mark::Duet
            } else {
                Mark::Blank
            }
        }
        Col::Name => match r.named {
            Some(true) => Mark::Yes,
            Some(false) => Mark::No,
            None => Mark::Blank,
        },
        Col::Utf8 => {
            if e.old_encoding {
                Mark::Warn
            } else {
                Mark::Yes
            }
        }
        _ => return None,
    })
}

/// One song in the table, with what is wrong with it.
#[derive(Clone)]
pub(crate) struct Row {
    pub e: SongEntry,
    pub probs: Vec<String>,
    /// the only song in its folder (only then are its folder and files renamed)
    pub alone: bool,
    /// its folder and .txt are called «Artista - Título» (None: it shares its folder)
    pub named: Option<bool>,
    /// how many times this song is in the list
    pub copies: usize,
    /// 0..100 from the app's checks and its audio (None: not looked at yet)
    pub quality: Option<u8>,
    pub quality_tip: String,
    /// the audio: how long and its bitrate
    pub secs: Option<f64>,
    pub kbps: Option<u32>,
    /// the formats (filled in with the quality)
    pub afmt: String,
    pub vfmt: String,
    pub vshort: String,
    pub vkbps: Option<u32>,
    /// an image in the folder that may be its cover (when it has none)
    pub cover_hint: Option<String>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Playlist {
    pub name: String,
    /// (artist, title)
    pub items: Vec<(String, String)>,
}

/// A change waiting for the person's OK.
#[derive(Clone, Debug, Default)]
pub(crate) struct Change {
    pub txt: PathBuf,
    pub what: String,
    /// files to rename inside the song's folder
    pub moves: Vec<(PathBuf, PathBuf)>,
    /// tags to write in the .txt
    pub tags: Vec<(String, String)>,
    /// the .txt's new path (its helper files go with it)
    pub new_txt: Option<PathBuf>,
    pub folder: Option<(PathBuf, PathBuf)>,
    /// the whole new text of the .txt (batch tasks)
    pub content: Option<String>,
    /// files sent to the trash
    pub delete: Vec<PathBuf>,
}

type Loading = Arc<Mutex<Option<Vec<Row>>>>;

#[derive(Default)]
pub(crate) struct ManagerState {
    /// columns made wider or narrower by hand (column → pixels)
    pub col_w: std::collections::HashMap<u8, f32>,
    pub show: bool,
    pub root: Option<PathBuf>,
    pub rows: Vec<Row>,
    pub(crate) loading: Option<Loading>,
    pub filter: String,
    pub only_problems: bool,
    /// only the songs with this kind of problem (see `problem_kind`)
    pub prob_kind: Option<String>,
    pub only_copies: bool,
    /// the slow look at every song (quality and audio), arriving one by one
    pub(crate) analysis: Option<std::sync::mpsc::Receiver<(PathBuf, super::collection::Analysis)>>,
    pub(crate) analysis_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub preset: String,
    pub preset_new: String,
    pub sort: Col,
    pub desc: bool,
    pub picked: BTreeSet<PathBuf>,
    pub(crate) anchor: Option<usize>,
    /// language, genre, edition, year, creator to set on the picked songs (empty = unchanged)
    pub edit: [String; 5],
    /// the batch tasks ticked
    pub batch: [bool; super::batch::TASKS.len()],
    pub link: bool,
    pub rename: bool,
    pub use_data: bool,
    /// change the data only where it is empty
    pub data_only_empty: bool,
    pub rename_scheme: usize,
    pub rename_video: bool,
    /// the right panel: 0 tasks, 1 playlists
    pub tab: u8,
    /// the song shown on the left and its cover
    pub detail: Option<(PathBuf, Option<egui::TextureHandle>)>,
    /// the last batch that can be undone (folder, what, when, songs)
    pub undo_info: Option<(PathBuf, String, String, usize)>,
    pub undo_ask: Option<(PathBuf, String, String, usize)>,
    /// changing one piece of data of some songs from the right-click menu
    pub quick: Option<QuickEdit>,
    pub pending: Option<(String, Vec<Change>, usize)>,
    /// the folder of playlists chosen by hand (saved), else the one found next to the songs
    pub pl_chosen: Option<PathBuf>,
    pub pl_dir: Option<PathBuf>,
    pub pl_files: Vec<PathBuf>,
    pub pl_path: Option<PathBuf>,
    pub pl: Playlist,
    pub pl_new: String,
    pub pl_error: Option<String>,
}

/// One piece of data changed from the right-click menu, on one song or on all the picked ones.
#[derive(Clone)]
pub(crate) struct QuickEdit {
    pub targets: Vec<PathBuf>,
    pub field: usize,
    pub value: String,
}

/// The data that can be changed from the right-click menu: its tag and its name.
pub(crate) const FIELDS: [&str; 7] = ["ARTIST", "TITLE", "LANGUAGE", "EDITION", "GENRE", "YEAR", "CREATOR"];

pub(crate) fn field_label(i: usize) -> &'static str {
    match i {
        0 => t("Artista"),
        1 => t("Título"),
        2 => t("Idioma"),
        3 => t("Edición"),
        4 => t("Género"),
        5 => t("Año"),
        _ => t("Autor"),
    }
}

/// A song's value of one of the FIELDS.
pub(crate) fn field_of(e: &SongEntry, i: usize) -> &str {
    match i {
        0 => &e.artist,
        1 => &e.title,
        2 => &e.language,
        3 => &e.edition,
        4 => &e.genre,
        5 => &e.year,
        _ => &e.creator,
    }
}

/// The different values a field has in some songs, to offer them.
pub(crate) fn values_of<'a>(songs: impl Iterator<Item = &'a SongEntry>, i: usize) -> Vec<String> {
    let mut v: Vec<String> = songs.map(|e| field_of(e, i).trim().to_string()).filter(|s| !s.is_empty()).collect();
    v.sort_by_key(|s| s.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v
}

/// A text box with a «▾» button that offers the values already used.
pub(crate) fn text_with_choices(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[String], width: f32, hint: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        changed |= ui.add(egui::TextEdit::singleline(value).desired_width(width).hint_text(hint)).changed();
        ui.add_enabled_ui(!options.is_empty(), |ui| {
            ui.menu_button("▾", |ui| {
                ui.set_max_height(320.0);
                egui::ScrollArea::vertical().id_salt(id).show(ui, |ui| {
                    // what is typed narrows the list (unless it is already one of them)
                    let cur = value.trim().to_string();
                    let filter = if options.iter().any(|o| o.eq_ignore_ascii_case(&cur)) { String::new() } else { cur.to_lowercase() };
                    for o in options.iter().filter(|o| filter.is_empty() || o.to_lowercase().contains(&filter)) {
                        if ui.selectable_label(*o == cur, o).clicked() {
                            *value = o.clone();
                            changed = true;
                            ui.close_menu();
                        }
                    }
                });
            })
            .response
            .on_hover_text(t("Elegir uno de los que ya hay"));
        });
    });
    changed
}

fn ext_of(name: &str) -> String {
    Path::new(name).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// What is wrong with a song, in a few words each.
fn problems(e: &SongEntry) -> Vec<String> {
    let mut v = vec![];
    for m in &e.missing {
        if m == "#MP3" {
            v.push(t("sin audio").to_string());
        } else {
            v.push(tf("falta «{}»", std::slice::from_ref(m)));
        }
    }
    if e.cover.is_empty() {
        v.push(t("sin portada").to_string());
    }
    if e.notes == 0 {
        v.push(t("sin notas").to_string());
    }
    if e.old_encoding {
        v.push(t("codificación antigua").to_string());
    }
    v
}

/// The .txt (and its folder) are called «Artista - Título».
fn name_in_order(e: &SongEntry) -> bool {
    let base = crate::project::base_name(&e.artist, &e.title);
    let stem = e.txt.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let dir = e.txt.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    stem == base && (dir == base || dir == format!("{base} [VIDEO]"))
}

/// Read the songs below `root` and what is wrong with each one.
pub(crate) fn load_rows(root: &Path) -> Vec<Row> {
    let list = crate::project::scan_library(root);
    let mut per_dir: HashMap<PathBuf, usize> = HashMap::new();
    for e in &list {
        *per_dir.entry(e.txt.parent().map(Path::to_path_buf).unwrap_or_default()).or_default() += 1;
    }
    let mut rows: Vec<Row> = list
        .into_iter()
        .map(|e| {
            let dir = e.txt.parent().map(Path::to_path_buf).unwrap_or_default();
            let alone = per_dir.get(&dir) == Some(&1) && dir != root;
            let files = folder_files(&e);
            let cover_hint = cover_candidate(&e, &files);
            let mut probs = problems(&e);
            if let Some(h) = &cover_hint {
                let none = t("sin portada");
                for p in probs.iter_mut().filter(|p| p.as_str() == none) {
                    *p = tf("sin portada (sugerida: «{}»)", std::slice::from_ref(h));
                }
            }
            probs.extend(case_problems(&e, &files, alone));
            Row { probs, alone, named: alone.then(|| name_in_order(&e)), e, copies: 1, quality: None, quality_tip: String::new(), secs: None, kbps: None, afmt: String::new(), vfmt: String::new(), vshort: String::new(), vkbps: None, cover_hint }
        })
        .collect();
    super::collection::count_copies(&mut rows);
    rows
}

/// Header tags of a .txt as they are written (upper-case name, value).
#[cfg(test)]
fn header_tags(txt: &Path) -> Vec<(String, String)> {
    let Ok((text, _)) = crate::textenc::read(txt) else { return vec![] };
    text.lines()
        .take_while(|l| l.starts_with('#') || l.trim().is_empty())
        .filter_map(|l| l.strip_prefix('#')?.split_once(':').map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string())))
        .collect()
}

/// Rename the song's files to «Artista - Título» (the cover gets « [CO]», the background
/// « [BG]»…), and its folder too. Only for a song alone in its folder; None if all is in order
/// or something with the new name is already there.
#[cfg(test)]
pub(crate) fn plan_rename(row: &Row, root: &Path) -> Option<Change> {
    let e = &row.e;
    plan_rename_from(&e.txt, row.alone, root, &e.artist, &e.title, header_tags(&e.txt), &Scheme::default())
}

/// Where the renamed folder goes: next to where it is, or inside a folder of the songs folder
/// (the artist, the genre…); and whether it gets « [VIDEO]» when it has a video.
#[derive(Clone, Default)]
pub(crate) struct Scheme {
    pub sub: Option<String>,
    pub video: bool,
}

/// The ways of naming folders offered.
pub(crate) const SCHEMES: usize = 6;

pub(crate) fn scheme_name(i: usize) -> &'static str {
    match i {
        1 => t("Artista / Artista - Título"),
        2 => t("Género / Artista - Título"),
        3 => t("Edición / Artista - Título"),
        4 => t("Idioma / Artista - Título"),
        5 => t("Año / Artista - Título"),
        _ => t("Artista - Título"),
    }
}


/// The same, for a .txt whose artist, title and file tags are given (they may be about to
/// change).
pub(crate) fn plan_rename_from(txt: &Path, alone: bool, root: &Path, artist: &str, title: &str, header: Vec<(String, String)>, scheme: &Scheme) -> Option<Change> {
    if !alone {
        return None;
    }
    let dir = txt.parent()?;
    let base = crate::project::base_name(artist, title);
    let mut moves: Vec<(PathBuf, PathBuf)> = vec![];
    let mut tags = vec![];
    let has_video = header.iter().any(|(k, v)| k == "VIDEO" && !v.is_empty() && dir.join(v).is_file());
    for (tag, value) in header {
        let suffix = match tag.as_str() {
            "MP3" | "AUDIO" | "VIDEO" => "",
            "COVER" => " [CO]",
            "BACKGROUND" => " [BG]",
            "VOCALS" => " [VOC]",
            "INSTRUMENTAL" => " [INSTR]",
            _ => continue,
        };
        let from = dir.join(&value);
        if value.is_empty() || !from.is_file() || Path::new(&value).components().count() != 1 {
            continue;
        }
        let ext = Path::new(&value).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = format!("{base}{suffix}.{ext}");
        if name == value {
            continue;
        }
        let to = dir.join(&name);
        match moves.iter().find(|m| m.0 == from || m.1 == to) {
            // the same file under two tags (#MP3 and #AUDIO, or a video that is the audio too)
            Some(m) if m.0 == from && m.1 == to => {}
            // two different files would get the same name: leave this song alone
            Some(_) => return None,
            None => moves.push((from, to)),
        }
        tags.push((tag, name));
    }
    let new_txt = dir.join(format!("{base}.txt"));
    let new_txt = if new_txt != txt {
        moves.push((txt.to_path_buf(), new_txt.clone()));
        Some(new_txt)
    } else {
        None
    };
    // nothing may be overwritten (a change of capitals only is the same file)
    let same = |a: &Path, b: &Path| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase();
    for (from, to) in &moves {
        if to.exists() && !same(from, to) && !moves.iter().any(|m| &m.0 == to) {
            return None;
        }
    }
    let folder_name = if scheme.video && has_video { format!("{base} [VIDEO]") } else { base.clone() };
    let parent = match &scheme.sub {
        Some(s) => root.join(crate::project::safe_name(s)),
        None => dir.parent()?.to_path_buf(),
    };
    let to = parent.join(&folder_name);
    let folder = if dir != root && to != dir {
        if to.exists() && !same(dir, &to) {
            None
        } else {
            Some((dir.to_path_buf(), to))
        }
    } else {
        None
    };
    if moves.is_empty() && folder.is_none() {
        return None;
    }
    let mut parts = vec![];
    if !moves.is_empty() {
        parts.push(tf("{} archivos", &[moves.len().to_string()]));
    }
    if folder.is_some() {
        parts.push(t("la carpeta").to_string());
    }
    let what = format!("{} → «{}» ({})", txt.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), base, parts.join(", "));
    Some(Change { txt: txt.to_path_buf(), what, moves, tags, new_txt, folder, ..Default::default() })
}

/// Files that are in the song's folder but the .txt doesn't name (or names wrongly): the
/// audio, the video, the cover and the background, when it is clear which one it is.
/// The names of the files in a song's folder.
pub(crate) fn folder_files(e: &SongEntry) -> Vec<String> {
    let Some(dir) = e.txt.parent() else { return vec![] };
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default()
}

/// The file in `files` that `name` means: the same name, or the same with other capitals
/// (Windows finds it, Linux, macOS and Android don't).
pub(crate) fn real_name<'a>(files: &'a [String], name: &str) -> Option<&'a String> {
    files.iter().find(|f| f.as_str() == name).or_else(|| files.iter().find(|f| f.to_lowercase() == name.to_lowercase()))
}

fn upper_ext(name: &str) -> bool {
    Path::new(name).extension().map(|x| x.to_string_lossy().chars().any(char::is_uppercase)).unwrap_or(false)
}

/// Names written with capitals that only work on Windows.
fn case_problems(e: &SongEntry, files: &[String], alone: bool) -> Vec<String> {
    let mut v = vec![];
    let txt = e.txt.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    for name in [&txt, &e.audio, &e.video, &e.cover, &e.background] {
        if name.is_empty() || v.iter().any(|x: &String| x.contains(name.as_str())) {
            continue;
        }
        match real_name(files, name) {
            Some(real) if real != name => v.push(tf("mayúsculas distintas: «{}»", std::slice::from_ref(real))),
            Some(real) if upper_ext(real) => v.push(tf("extensión en mayúsculas: «{}»", std::slice::from_ref(real))),
            _ => {}
        }
    }
    // the other files of its own folder
    if alone {
        for f in files.iter().filter(|f| upper_ext(f)) {
            if !v.iter().any(|x| x.contains(f.as_str())) {
                v.push(tf("extensión en mayúsculas: «{}»", std::slice::from_ref(f)));
            }
        }
    }
    v
}

/// An image in the folder that may be the cover, when the song has none (or its file isn't
/// there): one called cover/[CO]/portada…, the one called like the .txt, the only one, or the
/// biggest that isn't a background.
pub(crate) fn cover_candidate(e: &SongEntry, files: &[String]) -> Option<String> {
    let dir = e.txt.parent()?;
    if !e.cover.is_empty() && files.contains(&e.cover) {
        return None;
    }
    let used: Vec<String> = [&e.audio, &e.video, &e.background].iter().filter(|n| !n.is_empty()).map(|n| n.to_lowercase()).collect();
    let bg_words = ["[bg]", "back", "fondo"];
    let imgs: Vec<&String> = files.iter().filter(|f| IMAGE_EXTS.contains(&ext_of(f).as_str()) && !used.contains(&f.to_lowercase()) && !bg_words.iter().any(|w| f.to_lowercase().contains(w))).collect();
    if imgs.is_empty() {
        return None;
    }
    let low = |f: &&String| f.to_lowercase();
    if let Some(f) = imgs.iter().find(|f| ["[co]", "cover", "portada", "front", "folder"].iter().any(|w| low(f).contains(w))) {
        return Some((*f).clone());
    }
    let stem = e.txt.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(f) = imgs.iter().find(|f| Path::new(f.as_str()).file_stem().map(|s| s.to_string_lossy().to_lowercase()) == Some(stem.clone())) {
        return Some((*f).clone());
    }
    imgs.iter().max_by_key(|f| std::fs::metadata(dir.join(f.as_str())).map(|m| m.len()).unwrap_or(0)).map(|f| (*f).clone())
}

pub(crate) fn plan_links(e: &SongEntry) -> Option<Change> {
    let dir = e.txt.parent()?;
    let files: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().to_string()).collect();
    let ok = |name: &str| !name.is_empty() && dir.join(name).is_file();
    let mut used: Vec<String> = [&e.audio, &e.video, &e.cover, &e.background].iter().filter(|n| ok(n)).map(|n| n.to_lowercase()).collect();
    let stem = e.txt.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut tags: Vec<(String, String)> = vec![];
    // the only free file of a kind, or the one called like the .txt
    let pick = |exts: &[&str], words: &[&str], need_word: bool, used: &mut Vec<String>| -> Option<String> {
        let free: Vec<&String> = files.iter().filter(|f| exts.contains(&ext_of(f).as_str()) && !used.contains(&f.to_lowercase())).collect();
        let worded: Vec<&&String> = free.iter().filter(|f| words.iter().any(|w| f.to_lowercase().contains(w))).collect();
        let got = if !worded.is_empty() {
            Some((*worded[0]).clone())
        } else if need_word {
            None
        } else if free.len() == 1 {
            Some(free[0].clone())
        } else {
            free.iter().find(|f| Path::new(f.as_str()).file_stem().map(|s| s.to_string_lossy().to_lowercase()) == Some(stem.clone())).map(|f| (*f).clone())
        };
        if let Some(g) = &got {
            used.push(g.to_lowercase());
        }
        got
    };
    if !ok(&e.audio) {
        if let Some(f) = pick(AUDIO_EXTS, &[], false, &mut used) {
            tags.push(("MP3".into(), f));
        }
    }
    if !ok(&e.video) {
        if let Some(f) = pick(VIDEO_EXTS, &[], false, &mut used) {
            tags.push(("VIDEO".into(), f));
        }
    }
    // pictures: the background only when its name says so
    let bg_words = ["[bg]", "back", "fondo"];
    if !ok(&e.background) {
        if let Some(f) = pick(IMAGE_EXTS, &bg_words, true, &mut used) {
            tags.push(("BACKGROUND".into(), f));
        }
    }
    if !ok(&e.cover) {
        let free_imgs: Vec<&String> = files.iter().filter(|f| IMAGE_EXTS.contains(&ext_of(f).as_str()) && !used.contains(&f.to_lowercase()) && !bg_words.iter().any(|w| f.to_lowercase().contains(w))).collect();
        let named = free_imgs.iter().find(|f| ["[co]", "cover", "portada"].iter().any(|w| f.to_lowercase().contains(w)));
        let got = named.map(|f| (*f).clone()).or_else(|| (free_imgs.len() == 1).then(|| free_imgs[0].clone()));
        if let Some(f) = got {
            tags.push(("COVER".into(), f));
        }
    }
    if tags.is_empty() {
        return None;
    }
    let what = format!("{} — {}: {}", e.artist, e.title, tags.iter().map(|(k, v)| format!("#{k} → {v}")).collect::<Vec<_>>().join(", "));
    Some(Change { txt: e.txt.clone(), what, tags, ..Default::default() })
}

/// Only the capitals change.
fn same_but_case(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Whether the renames of a change can be done without running over another file: renaming onto
/// one that exists would replace it silently.
pub(crate) fn can_apply(c: &Change) -> Result<(), String> {
    let taken = |p: &Path| format!("{}: {}", p.display(), t("ya existe"));
    let mut freed: Vec<&Path> = c.delete.iter().map(PathBuf::as_path).collect();
    let mut made: Vec<&Path> = vec![];
    for (from, to) in &c.moves {
        // (one moved twice: its name in between is free again)
        made.retain(|m| *m != from.as_path());
        if from != to {
            let there = to.symlink_metadata().is_ok() && !freed.contains(&to.as_path()) && !same_but_case(from, to);
            if there || made.iter().any(|m| same_but_case(m, to)) {
                return Err(taken(to));
            }
            freed.push(from);
        }
        made.push(to);
    }
    if let Some((from, to)) = &c.folder {
        if from != to && to.exists() && !same_but_case(from, to) {
            return Err(taken(to));
        }
    }
    Ok(())
}

fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    if from == to {
        return Ok(());
    }
    // a change of capitals only: through a temporary name (some systems see one file)
    if same_but_case(from, to) {
        let tmp = from.with_file_name(format!(".{}.renombrando", from.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
        std::fs::rename(from, &tmp)?;
        // (if the name turns out to be another file's, this one gets its own back)
        if to.exists() {
            std::fs::rename(&tmp, from)?;
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        return std::fs::rename(&tmp, to);
    }
    std::fs::rename(from, to)
}

/// Do one change: the tags first, then the files, then the folder.
pub(crate) fn apply_change(c: &Change) -> Result<(), String> {
    can_apply(c)?;
    if let Some(text) = &c.content {
        let bak = c.txt.with_extension("txt.bak");
        if !bak.exists() && !c.delete.contains(&bak) {
            std::fs::copy(&c.txt, &bak).map_err(|e| e.to_string())?;
        }
        files::write_song(&c.txt, text).map_err(|e| format!("{}: {e}", c.txt.display()))?;
    }
    for d in &c.delete {
        trash::delete(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    if !c.tags.is_empty() {
        let tags: Vec<(&str, &str)> = c.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        super::library::set_tags(&c.txt, &tags)?;
    }
    for (from, to) in &c.moves {
        rename(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    if let Some(new) = &c.new_txt {
        // what is kept about the .txt goes with it
        fixes::song_renamed(&c.txt, new);
    }
    if let Some((from, to)) = &c.folder {
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        rename(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
        fixes::folder_renamed(from, to);
    }
    Ok(())
}

/// Read an UltraStar playlist (.upl): «#Name: …» and one «Artista : Título» per line.
pub(crate) fn parse_upl(text: &str) -> Playlist {
    let mut p = Playlist::default();
    for l in text.lines() {
        let l = l.trim_start_matches('\u{feff}').trim();
        if let Some(r) = l.strip_prefix('#') {
            if let Some((k, v)) = r.split_once(':') {
                if k.trim().eq_ignore_ascii_case("name") {
                    p.name = v.trim().to_string();
                }
            }
        } else if let Some((a, b)) = l.split_once(" : ") {
            p.items.push((a.trim().to_string(), b.trim().to_string()));
        }
    }
    p
}

pub(crate) fn write_upl(p: &Playlist) -> String {
    let mut s = String::new();
    s.push_str("######################################\n");
    s.push_str("#Ultrastar Deluxe Playlist Format v1.0\n");
    s.push_str(&format!("#Playlist \"{}\" with {} Songs.\n", p.name, p.items.len()));
    s.push_str("######################################\n");
    s.push_str(&format!("#Name: {}\n", p.name));
    s.push_str("#Songs:\n");
    for (a, b) in &p.items {
        s.push_str(&format!("{a} : {b}\n"));
    }
    s
}

/// UltraStar's playlists folder for a songs folder: next to it, inside the game's folder, or in
/// the game's own settings folder.
pub(crate) fn find_playlist_dir(songs: &Path) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec![];
    for up in songs.ancestors().skip(1).take(2) {
        c.push(up.join("playlists"));
        let subs = |d: &Path| -> Vec<PathBuf> { std::fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default() };
        for s in subs(up) {
            c.push(s.join("playlists"));
            for s2 in subs(&s) {
                c.push(s2.join("playlists"));
            }
        }
    }
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        c.push(h.join(".ultrastardx/playlists"));
        c.push(h.join(".local/share/ultrastardx/playlists"));
    }
    if let Some(a) = std::env::var_os("APPDATA").map(PathBuf::from) {
        c.push(a.join("ultrastardx/playlists"));
    }
    c.into_iter().find(|p| p.is_dir())
}

fn list_upl(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| ext_of(&p.to_string_lossy()) == "upl").collect()).unwrap_or_default();
    v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    v
}

fn same_song(e: &SongEntry, a: &str, b: &str) -> bool {
    e.artist.trim().to_lowercase() == a.trim().to_lowercase() && e.title.trim().to_lowercase() == b.trim().to_lowercase()
}

/// What a problem is about, without its details: «falta «clip.mp4»» → «falta «…»»,
/// «audio de poca calidad (9 kbps)» → «audio de poca calidad», «está 3 veces» → «está N veces».
pub(crate) fn problem_kind(p: &str) -> String {
    let p = p.split(" (").next().unwrap_or(p);
    let p = match p.find('«') {
        Some(i) => format!("{}«…»", &p[..i]),
        None => p.to_string(),
    };
    let mut out = String::new();
    let mut in_num = false;
    for ch in p.chars() {
        if ch.is_ascii_digit() {
            if !in_num {
                out.push('N');
            }
            in_num = true;
        } else {
            in_num = false;
            out.push(ch);
        }
    }
    out
}

fn sort_key(r: &Row, c: Col) -> String {
    let e = &r.e;
    if let Some(m) = mark(r, c) {
        let rank = match m {
            Mark::Bad => 0,
            Mark::Warn => 1,
            Mark::No | Mark::Blank => 2,
            Mark::Yes | Mark::Duet => 3,
        };
        return format!("{rank}{}", e.artist.to_lowercase());
    }
    match c {
        Col::Artist => format!("{}\u{1}{}", e.artist.to_lowercase(), e.title.to_lowercase()),
        Col::Title => e.title.to_lowercase(),
        Col::Language => e.language.to_lowercase(),
        Col::Genre => e.genre.to_lowercase(),
        Col::Edition => e.edition.to_lowercase(),
        Col::Year => e.year.clone(),
        Col::Creator => e.creator.to_lowercase(),
        // not looked at yet: after all the others
        Col::Quality => format!("{:03}", r.quality.map(|q| q as u32).unwrap_or(999)),
        Col::AFmt => format!("{}\u{1}{:06}", r.afmt.to_lowercase(), r.kbps.unwrap_or(0)),
        Col::VFmt => if r.vshort.is_empty() { "\u{ffff}".into() } else { format!("{}\u{1}{:07}", r.vshort.to_lowercase(), r.vkbps.unwrap_or(0)) },
        _ => format!("{:03}", r.probs.len()),
    }
}

impl App {
    pub(super) fn open_manager(&mut self) {
        self.manager.show = true;
        win::raise("manager_window");
        if self.manager.root.is_none() {
            let root = self.game.source.clone().or_else(|| self.ultrastar_dir.clone()).unwrap_or_else(|| self.library.clone());
            self.manager_load(root);
        }
    }

    fn manager_load(&mut self, root: PathBuf) {
        let m = &mut self.manager;
        m.root = Some(root.clone());
        m.picked.clear();
        m.anchor = None;
        let slot: Loading = Default::default();
        m.loading = Some(slot.clone());
        let r = root.clone();
        std::thread::spawn(move || {
            let rows = load_rows(&r);
            *crate::files::lock(&slot) = Some(rows);
        });
        m.undo_info = super::undo::last(&super::undo::store_dir());
        m.pl_dir = m.pl_chosen.clone().filter(|d| d.is_dir()).or_else(|| find_playlist_dir(&root));
        m.pl_files = m.pl_dir.as_deref().map(list_upl).unwrap_or_default();
    }

    fn manager_reload(&mut self) {
        if let Some(r) = self.manager.root.clone() {
            let picked = std::mem::take(&mut self.manager.picked);
            self.manager_load(r);
            self.manager.picked = picked;
        }
    }

    /// The rows shown, in order.
    pub(super) fn manager_view(&self) -> Vec<usize> {
        let m = &self.manager;
        let f = m.filter.trim().to_lowercase();
        let mut v: Vec<usize> = (0..m.rows.len())
            .filter(|&i| {
                let r = &m.rows[i];
                let e = &r.e;
                (!m.only_problems || !r.probs.is_empty())
                    && m.prob_kind.as_ref().is_none_or(|k| r.probs.iter().any(|p| problem_kind(p) == *k))
                    && (!m.only_copies || r.copies > 1)
                    && (f.is_empty() || [&e.artist, &e.title, &e.creator, &e.genre, &e.edition, &e.language, &e.year].iter().any(|s| s.to_lowercase().contains(&f)))
            })
            .collect();
        let keys: HashMap<usize, String> = v.iter().map(|&i| (i, sort_key(&m.rows[i], m.sort))).collect();
        v.sort_by(|a, b| {
            let o = keys[a].cmp(&keys[b]);
            if m.desc {
                o.reverse()
            } else {
                o
            }
        });
        v
    }

    pub(super) fn manager_playlist_open(&mut self, path: Option<PathBuf>) {
        let m = &mut self.manager;
        m.pl_error = None;
        m.pl = match &path {
            Some(p) => crate::textenc::read(p).map(|(t, _)| parse_upl(&t)).unwrap_or_default(),
            None => Playlist::default(),
        };
        if m.pl.name.is_empty() {
            m.pl.name = path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        }
        m.pl_path = path;
    }

    /// Every change to a list is saved at once.
    fn manager_playlist_save(&mut self) {
        let m = &mut self.manager;
        let Some(p) = &m.pl_path else { return };
        m.pl_error = std::fs::write(p, write_upl(&m.pl)).err().map(|e| e.to_string());
    }

    fn manager_playlist_new(&mut self) {
        let name = self.manager.pl_new.trim().to_string();
        if name.is_empty() {
            return;
        }
        let dir = match self.manager.pl_dir.clone() {
            Some(d) => d,
            None => {
                // none yet: a «playlists» folder next to the songs, as UltraStar does
                let Some(d) = self.manager.root.as_ref().and_then(|r| r.parent()).map(|p| p.join("playlists")) else { return };
                if let Err(e) = std::fs::create_dir_all(&d) {
                    self.manager.pl_error = Some(e.to_string());
                    return;
                }
                self.manager.pl_dir = Some(d.clone());
                d
            }
        };
        let mut path = dir.join(format!("{}.upl", crate::project::safe_name(&name)));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{} ({n}).upl", crate::project::safe_name(&name)));
            n += 1;
        }
        self.manager.pl = Playlist { name, items: vec![] };
        self.manager.pl_path = Some(path);
        self.manager_playlist_save();
        self.manager.pl_files = list_upl(&dir);
        self.manager.pl_new.clear();
    }

    pub(super) fn manager_window(&mut self, ctx: &egui::Context) {
        if let Some(slot) = &self.manager.loading {
            let got = crate::files::lock(slot).take();
            match got {
                Some(rows) => {
                    let paths: BTreeSet<PathBuf> = rows.iter().map(|r| r.e.txt.clone()).collect();
                    self.manager.picked.retain(|p| paths.contains(p));
                    self.manager.rows = rows;
                    self.manager.loading = None;
                    if let Some(s) = self.manager.analysis_stop.take() {
                        s.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    let (rx, stop) = super::collection::start_analysis(&self.manager.rows);
                    self.manager.analysis = Some(rx);
                    self.manager.analysis_stop = Some(stop);
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
            }
        }
        if let Some(rx) = &self.manager.analysis {
            let mut got: Vec<(PathBuf, super::collection::Analysis)> = vec![];
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok(x) => got.push(x),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                }
            }
            if !got.is_empty() {
                let at: HashMap<PathBuf, usize> = self.manager.rows.iter().enumerate().map(|(i, r)| (r.e.txt.clone(), i)).collect();
                for (p, a) in got {
                    if let Some(&i) = at.get(&p) {
                        let r = &mut self.manager.rows[i];
                        r.quality = Some(a.quality);
                        r.quality_tip = a.tip;
                        r.secs = a.secs;
                        r.kbps = a.kbps;
                        r.afmt = a.afmt;
                        r.vfmt = a.vfmt;
                        r.vshort = a.vshort;
                        r.vkbps = a.vkbps;
                        r.probs.extend(a.probs);
                    }
                }
            }
            if done {
                self.manager.analysis = None;
                self.manager.analysis_stop = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        let mut open = self.manager.show;
        let screen = ctx.screen_rect();
        Win::new(t("📚 Gestor de canciones"))
            .id(egui::Id::new("manager_window"))
            .open(&mut open)
            .default_size([(screen.width() - 40.0).clamp(900.0, 1500.0), (screen.height() - 90.0).clamp(500.0, 820.0)])
            .max_width(screen.width() - 20.0)
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                egui::TopBottomPanel::top("manager_top").frame(egui::Frame::default()).show_inside(ui, |ui| self.manager_top(ui));
                egui::TopBottomPanel::bottom("manager_actions").frame(egui::Frame::default()).show_inside(ui, |ui| self.manager_actions(ui));
                egui::SidePanel::left("manager_detail").frame(egui::Frame::default().inner_margin(egui::Margin { right: 10, ..Default::default() })).resizable(true).default_width(230.0).width_range(170.0..=520.0).show_inside(ui, |ui| self.manager_detail(ui));
                egui::SidePanel::right("manager_side").frame(egui::Frame::default().inner_margin(egui::Margin { left: 10, ..Default::default() })).resizable(true).default_width(320.0).width_range(240.0..=700.0).show_inside(ui, |ui| {
                    let n_lists = self.manager.pl_files.len();
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.manager.tab, 0, RichText::new(t("🔧 Tareas")).strong());
                        ui.selectable_value(&mut self.manager.tab, 1, RichText::new(tf("📃 Listas ({})", &[n_lists.to_string()])).strong());
                        ui.selectable_value(&mut self.manager.tab, 2, RichText::new(t("📊 Cifras")).strong());
                    });
                    ui.separator();
                    match self.manager.tab {
                        0 => self.manager_tasks_ui(ui),
                        1 => self.manager_lists(ui),
                        _ => self.stats_ui(ui),
                    }
                });
                egui::CentralPanel::default().frame(egui::Frame::default()).show_inside(ui, |ui| self.manager_table(ui));
                // its questions open over the manager, not over the main window: when the manager
                // is a window of its own, this is its context
                let here = ui.ctx().clone();
                self.manager_pending_window(&here);
                self.manager_undo_window(&here);
                self.manager_quick_window(&here);
            });
        self.manager.show = open;
    }

    /// Which songs to show by their problems: all, those with any, or those with one kind
    /// (also when they have others).
    fn manager_problem_filter(&mut self, ui: &mut egui::Ui) {
        let m = &mut self.manager;
        let shown = match (&m.prob_kind, m.only_problems) {
            (Some(k), _) => k.clone(),
            (None, true) => t("Con algún problema").to_string(),
            (None, false) => t("Todas").to_string(),
        };
        ui.label(t("Problemas:"));
        egui::ComboBox::from_id_salt("manager_prob_kind")
            .selected_text(shown)
            .width(220.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(!m.only_problems && m.prob_kind.is_none(), t("Todas")).clicked() {
                    m.only_problems = false;
                    m.prob_kind = None;
                }
                let any = m.rows.iter().filter(|r| !r.probs.is_empty()).count();
                if ui.selectable_label(m.only_problems && m.prob_kind.is_none(), format!("{} ({any})", t("Con algún problema"))).clicked() {
                    m.only_problems = true;
                    m.prob_kind = None;
                }
                let mut kinds: HashMap<String, usize> = HashMap::new();
                for r in &m.rows {
                    let mut seen: Vec<String> = r.probs.iter().map(|p| problem_kind(p)).collect();
                    seen.sort();
                    seen.dedup();
                    for k in seen {
                        *kinds.entry(k).or_default() += 1;
                    }
                }
                let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
                kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
                if !kinds.is_empty() {
                    ui.separator();
                }
                for (k, n) in kinds {
                    if ui.selectable_label(m.prob_kind.as_deref() == Some(k.as_str()), format!("{k} ({n})")).clicked() {
                        m.only_problems = false;
                        m.prob_kind = Some(k);
                    }
                }
            })
            .response
            .on_hover_text(t("Elige un problema para ver solo las canciones que lo tienen (aunque tengan otros)"));
    }

    fn manager_top(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Canciones de:"));
            let cur = self.manager.root.clone();
            let shown = cur.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            let mut chosen = None;
            egui::ComboBox::from_id_salt("manager_root").selected_text(shown).width(380.0).show_ui(ui, |ui| {
                for d in self.game_sources() {
                    if ui.selectable_label(cur.as_ref() == Some(&d), d.display().to_string()).clicked() {
                        chosen = Some(d);
                    }
                }
            });
            if ui.button(t("📁 Otra carpeta…")).clicked() {
                chosen = rfd::FileDialog::new().set_title(t("Carpeta de canciones")).pick_folder();
            }
            if ui.add_enabled(self.manager.loading.is_none(), egui::Button::new(t("🔄 Volver a leer"))).clicked() {
                self.manager_reload();
            }
            if let Some(d) = chosen {
                self.manager_load(d);
            }
            ui.add_space(16.0);
            ui.label("🔍");
            ui.add(egui::TextEdit::singleline(&mut self.manager.filter).hint_text(t("Buscar artista, título, género…")).desired_width(240.0));
            self.manager_problem_filter(ui);
            if ui.checkbox(&mut self.manager.only_copies, t("Solo las repetidas")).on_hover_text(t("Canciones que están más de una vez (el mismo artista y título, aunque cambien mayúsculas, tildes o lo que va entre paréntesis)")).changed() && self.manager.only_copies {
                self.manager.sort = Col::Artist;
                self.manager.desc = false;
            }
            if self.manager.analysis.is_some() {
                let done = self.manager.rows.iter().filter(|r| r.quality.is_some()).count();
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(RichText::new(tf("Revisando la calidad: {} de {}", &[done.to_string(), self.manager.rows.len().to_string()])).small().color(dim));
            }
        });
        let with = self.manager.rows.iter().filter(|r| !r.probs.is_empty()).count();
        ui.label(RichText::new(tf("{} canciones · {} con problemas · {} marcadas", &[self.manager.rows.len().to_string(), with.to_string(), self.manager.picked.len().to_string()])).color(dim));
        ui.add_space(4.0);
    }

    fn manager_table(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        if self.manager.loading.is_some() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new());
                ui.label(t("Leyendo las canciones…"));
            });
            return;
        }
        if self.manager.rows.is_empty() {
            ui.label(RichText::new(t("No hay canciones de UltraStar en esta carpeta.")).color(dim));
            return;
        }
        let view = self.manager_view();
        let font = FontId::proportional(13.5);
        let row_h = 22.0;
        let total = ui.available_width() - 14.0;
        let cols = columns();
        // widths: the ones set by hand (dragging the edge of a title), else the fixed ones, and
        // the flexible ones share what is left
        let set = self.manager.col_w.clone();
        let fixed_w = |c: &ColSpec| set.get(&(c.c as u8)).copied().or((c.w > 0.0).then_some(c.w));
        let fixed: f32 = cols.iter().filter_map(fixed_w).sum();
        let shares: f32 = cols.iter().filter(|c| fixed_w(c).is_none()).map(|c| -c.w).sum::<f32>().max(0.01);
        let rest = (total - fixed).max(300.0);
        let width = |c: &ColSpec| fixed_w(c).unwrap_or(-c.w / shares * rest);
        let total = cols.iter().map(width).sum::<f32>().max(total);
        let (cmd, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
        let mut clicked: Option<(usize, bool)> = None;
        let mut menu: Option<(SongEntry, u8)> = None;
        let mut edit: Option<(PathBuf, usize)> = None;
        let mut resized: Option<(u8, Option<f32>)> = None;
        let mut resize_done = false;
        // wider than the window: it scrolls sideways
        egui::ScrollArea::horizontal().id_salt("manager_h").auto_shrink([false, false]).show(ui, |ui| {
        // the header: a click sorts by that column (again: the other way round)
        let (hr, _) = ui.allocate_exact_size(Vec2::new(total, row_h + 2.0), Sense::hover());
        ui.painter().rect_filled(hr, 2.0, ui.visuals().faint_bg_color);
        let mut x = hr.left();
        for c in &cols {
            let w = width(c);
            let cell = Rect::from_min_size(Pos2::new(x, hr.top()), Vec2::new(w, hr.height()));
            let mut r = ui.interact(cell, ui.id().with(("mh", c.c as u8)), Sense::click());
            if !c.tip.is_empty() {
                r = r.on_hover_text(c.tip);
            }
            let arrow = if self.manager.sort == c.c { if self.manager.desc { "▼" } else { "▲" } } else { "" };
            let col = if r.hovered() { self.th.accent } else { ui.visuals().strong_text_color() };
            let p = ui.painter().with_clip_rect(cell);
            if c.w > 0.0 && c.w < 30.0 {
                p.text(cell.center(), Align2::CENTER_CENTER, if arrow.is_empty() { c.head.to_string() } else { arrow.to_string() }, font.clone(), col);
            } else {
                let sep = if arrow.is_empty() { "" } else { " " };
                p.text(Pos2::new(x + 4.0, cell.center().y), Align2::LEFT_CENTER, format!("{}{sep}{arrow}", c.head), font.clone(), col);
            }
            ui.painter().vline(cell.right() - 1.0, cell.y_range(), Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color));
            if r.clicked() {
                if self.manager.sort == c.c {
                    self.manager.desc = !self.manager.desc;
                } else {
                    self.manager.sort = c.c;
                    self.manager.desc = false;
                }
            }
            // the right edge of the title: drag it to make the column wider or narrower
            let handle = Rect::from_min_max(Pos2::new(cell.right() - 4.0, cell.top()), Pos2::new(cell.right() + 3.0, cell.bottom()));
            let h = ui.interact(handle, ui.id().with(("mhw", c.c as u8)), Sense::click_and_drag()).on_hover_text(t("Arrastra para cambiar el ancho de la columna; doble clic: su ancho de siempre"));
            if h.hovered() || h.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
                ui.painter().vline(cell.right() - 1.0, cell.y_range(), Stroke::new(2.0_f32, self.th.accent));
            }
            if h.dragged() {
                resized = Some((c.c as u8, Some((w + h.drag_delta().x).clamp(22.0, 900.0))));
            }
            if h.double_clicked() {
                resized = Some((c.c as u8, None));
                resize_done = true;
            }
            if h.drag_stopped() {
                resize_done = true;
            }
            x += w;
        }
        let green = Color32::from_rgb(70, 190, 110);
        let red = Color32::from_rgb(230, 75, 75);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, view.len(), |ui, range| {
            for vi in range {
                let row = &self.manager.rows[view[vi]];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::click());
                let picked = self.manager.picked.contains(&row.e.txt);
                let p = ui.painter();
                if picked {
                    p.rect_filled(rect, 3.0, self.th.accent.gamma_multiply(0.45));
                } else if resp.hovered() {
                    p.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
                } else if vi % 2 == 1 {
                    p.rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                }
                let text_col = ui.visuals().text_color();
                let mut x = rect.left();
                for c in &cols {
                    let w = width(c);
                    let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w - 4.0, row_h));
                    let pc = p.with_clip_rect(cell);
                    let y = cell.center().y;
                    if let Some(m) = mark(row, c.c) {
                        let (s, col) = match m {
                            Mark::Yes => ("✔", green),
                            Mark::No => ("✖", dim.gamma_multiply(0.5)),
                            Mark::Bad => ("✖", red),
                            Mark::Warn => ("⚠", crate::theme::warn()),
                            Mark::Duet => ("👥", text_col),
                            Mark::Blank => ("", text_col),
                        };
                        pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, s, font.clone(), col);
                    } else if c.c == Col::Quality {
                        if let Some(q) = row.quality {
                            pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, q.to_string(), font.clone(), super::collection::quality_color(q));
                        } else {
                            pc.text(Pos2::new(x + w / 2.0 - 2.0, y), Align2::CENTER_CENTER, "…", font.clone(), dim);
                        }
                    } else if matches!(c.c, Col::AFmt | Col::VFmt) {
                        let k = |k: Option<u32>| k.map(|k| format!(" · {k}")).unwrap_or_default();
                        let s = match c.c {
                            // the codec is enough here: «Vorbis», not «Vorbis (OGG)»
                            Col::AFmt if !row.afmt.is_empty() => row.afmt.split(" (").next().unwrap_or("").to_string() + &k(row.kbps),
                            Col::VFmt if !row.vshort.is_empty() => row.vshort.clone() + &k(row.vkbps),
                            _ => String::new(),
                        };
                        let (s, col) = if s.is_empty() { ((if row.quality.is_some() { "-" } else { "…" }).to_string(), dim) } else { (s, text_col) };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), col);
                    } else if c.c == Col::Problems {
                        let (s, col) = if row.probs.is_empty() { ("✔".to_string(), green) } else { (row.probs.join(", "), crate::theme::warn()) };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), col);
                    } else {
                        let e = &row.e;
                        let s = match c.c {
                            Col::Artist => &e.artist,
                            Col::Title => &e.title,
                            Col::Language => &e.language,
                            Col::Genre => &e.genre,
                            Col::Edition => &e.edition,
                            Col::Year => &e.year,
                            _ => &e.creator,
                        };
                        let s = if s.trim().is_empty() && !matches!(c.c, Col::Artist | Col::Title) { "-" } else { s.as_str() };
                        pc.text(Pos2::new(x + 4.0, y), Align2::LEFT_CENTER, s, font.clone(), if s == "-" { dim } else { text_col });
                    }
                    x += w;
                }
                let mut tip = row.probs.join("\n");
                if let Some(q) = row.quality.filter(|q| *q < 100) {
                    if !tip.is_empty() {
                        tip.push_str("\n\n");
                    }
                    tip.push_str(&tf("Calidad {}: {}", &[q.to_string(), row.quality_tip.clone()]));
                }
                let resp = if tip.is_empty() { resp } else { resp.on_hover_text(tip) };
                resp.context_menu(|ui| {
                    ui.label(RichText::new(format!("{} — {}", row.e.artist, row.e.title)).strong());
                    ui.separator();
                    if ui.button(t("📝 Abrir en el editor")).clicked() {
                        menu = Some((row.e.clone(), 0));
                        ui.close_menu();
                    }
                    if ui.add_enabled(row.e.has_audio && row.e.notes > 0, egui::Button::new(t("🎤 Cantarla"))).clicked() {
                        menu = Some((row.e.clone(), 1));
                        ui.close_menu();
                    }
                    if ui.button(t("📂 Abrir la carpeta")).clicked() {
                        menu = Some((row.e.clone(), 2));
                        ui.close_menu();
                    }
                    ui.separator();
                    let picked = self.manager.picked.contains(&row.e.txt);
                    let n = if picked { self.manager.picked.len() } else { 1 };
                    let head = if n > 1 { tf("✏ Cambiar en las {} marcadas", &[n.to_string()]) } else { t("✏ Cambiar").to_string() };
                    ui.menu_button(head, |ui| {
                        for i in 0..FIELDS.len() {
                            if ui.button(format!("{}…", field_label(i))).clicked() {
                                edit = Some((row.e.txt.clone(), i));
                                ui.close_menu();
                            }
                        }
                    });
                });
                if resp.double_clicked() {
                    clicked = Some((vi, true));
                } else if resp.clicked() {
                    clicked = Some((vi, false));
                }
            }
        });
        });
        if let Some((id, w)) = resized {
            match w {
                Some(w) => self.manager.col_w.insert(id, w),
                None => self.manager.col_w.remove(&id),
            };
        }
        if resize_done {
            self.save_config();
        }
        if let Some((path, i)) = edit {
            let targets: Vec<PathBuf> = if self.manager.picked.contains(&path) { self.manager.picked.iter().cloned().collect() } else { vec![path] };
            let vals: Vec<String> = values_of(self.manager.rows.iter().filter(|r| targets.contains(&r.e.txt)).map(|r| &r.e), i);
            let value = if vals.len() == 1 { vals[0].clone() } else { String::new() };
            self.manager.quick = Some(QuickEdit { targets, field: i, value });
        }
        match menu {
            Some((e, 0)) => {
                self.manager.show = false;
                self.leave_song(safety::Leave::Open(e.txt));
                return;
            }
            Some((e, 1)) => {
                self.game.playlist = vec![e];
                self.manager.show = false;
                self.open_game();
                return;
            }
            Some((e, _)) => {
                if let Some(d) = e.txt.parent() {
                    tools::open_folder(d);
                }
            }
            None => {}
        }
        if let Some((vi, double)) = clicked {
            let path = self.manager.rows[view[vi]].e.txt.clone();
            if double {
                self.manager.show = false;
                self.leave_song(safety::Leave::Open(path));
                return;
            }
            let m = &mut self.manager;
            if shift {
                let a = m.anchor.unwrap_or(vi).min(view.len().saturating_sub(1));
                let (lo, hi) = (a.min(vi), a.max(vi));
                for &i in &view[lo..=hi] {
                    m.picked.insert(m.rows[i].e.txt.clone());
                }
            } else if cmd {
                if !m.picked.remove(&path) {
                    m.picked.insert(path);
                }
                m.anchor = Some(vi);
            } else {
                let only = m.picked.len() == 1 && m.picked.contains(&path);
                m.picked.clear();
                if !only {
                    m.picked.insert(path);
                }
                m.anchor = Some(vi);
            }
        }
    }

    fn manager_actions(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.add_space(6.0);
        let n = self.manager.picked.len();
        let view_len = self.manager_view().len();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tf("Marcar las {} que se ven", &[view_len.to_string()])).clicked() {
                let view = self.manager_view();
                for i in view {
                    let p = self.manager.rows[i].e.txt.clone();
                    self.manager.picked.insert(p);
                }
            }
            if ui.add_enabled(n > 0, egui::Button::new(t("Quitar las marcas"))).clicked() {
                self.manager.picked.clear();
            }
            let one = (n == 1).then(|| self.manager.picked.iter().next().cloned()).flatten();
            if ui.add_enabled(one.is_some(), egui::Button::new(RichText::new(t("📝 Abrir en el editor")).strong())).on_disabled_hover_text(t("Marca una sola canción")).clicked() {
                if let Some(p) = one {
                    self.manager.show = false;
                    self.leave_song(safety::Leave::Open(p));
                }
            }
            let undo = self.manager.undo_info.clone();
            let tip = undo.as_ref().map(|u| tf("«{}» ({}, {} canciones)", &[u.1.clone(), u.2.clone(), u.3.to_string()])).unwrap_or_else(|| t("Todavía no hay cambios en lote que deshacer").to_string());
            if ui.add_enabled(undo.is_some(), egui::Button::new(t("↩ Deshacer el último lote"))).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
                self.manager.undo_ask = undo;
            }
            if ui.button(t("📤 Exportar a Excel (CSV)…")).on_hover_text(t("Guarda las canciones que se ven ahora, en su orden, para abrirlas con Excel, LibreOffice o Google Sheets")).clicked() {
                self.export_csv();
            }
            if ui.button(t("📥 Importar datos desde un CSV…")).on_hover_text(t("Lee una lista exportada (y corregida en Excel, LibreOffice…) y pone en cada canción el idioma, edición, género, año, autor, artista y título de su fila. Antes verás la lista de cambios")).clicked() {
                self.import_csv();
            }
            if ui.button(t("📄 Registro de cambios")).on_hover_text(t("Abre en tu editor de texto la lista de todo lo que ha cambiado el gestor")).clicked() {
                let log = super::undo::log_path();
                if !log.exists() {
                    super::undo::log(&[t("Registro del gestor de canciones de UltraStarT").to_string()]);
                }
                tools::open_folder(&log);
            }
            ui.label(RichText::new(t("Clic: marcar · Ctrl+clic: añadir · Mayús+clic: un tramo · doble clic: abrir en el editor · clic derecho: más opciones")).small().color(dim));
        });
        ui.add_space(2.0);
    }

    /// The left panel: the picked song, with its cover, its data and its files.
    fn manager_detail(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.label(RichText::new(t("Canción")).strong().size(15.0));
        ui.separator();
        let n = self.manager.picked.len();
        if n != 1 {
            let msg = if n == 0 { t("Marca una canción en la tabla para ver aquí sus datos y sus archivos.").to_string() } else { tf("{} canciones marcadas", &[n.to_string()]) };
            ui.label(RichText::new(msg).color(dim));
            return;
        }
        let path = self.manager.picked.iter().next().cloned().unwrap_or_default();
        let Some(row) = self.manager.rows.iter().find(|r| r.e.txt == path).cloned() else { return };
        // the cover, loaded when the song changes
        if self.manager.detail.as_ref().map(|d| d.0 != path).unwrap_or(true) {
            let tex = super::kiosk::cover_image(&path).map(|img| ui.ctx().load_texture("manager_cover", img, egui::TextureOptions::LINEAR));
            self.manager.detail = Some((path.clone(), tex));
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let e = &row.e;
            if let Some((_, Some(tex))) = &self.manager.detail {
                let w = ui.available_width();
                let sz = tex.size_vec2();
                let h = (w * sz.y / sz.x.max(1.0)).min(w);
                ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::new(h * sz.x / sz.y.max(1.0), h)).corner_radius(4.0));
            } else {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::hover());
                ui.painter().rect_filled(r, 4.0, ui.visuals().faint_bg_color);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t("sin portada"), FontId::proportional(13.0), dim);
            }
            ui.add_space(4.0);
            ui.label(RichText::new(&e.title).strong().size(16.0));
            ui.label(&e.artist);
            ui.add_space(4.0);
            egui::Grid::new("manager_detail_grid").num_columns(2).spacing([8.0, 2.0]).show(ui, |ui| {
                let dash = |s: &str| if s.trim().is_empty() { "-".to_string() } else { s.to_string() };
                for (k, v) in [(t("Idioma"), dash(&e.language)), (t("Edición"), dash(&e.edition)), (t("Género"), dash(&e.genre)), (t("Año"), dash(&e.year)), (t("Autor"), dash(&e.creator)), (t("Notas"), e.notes.to_string())] {
                    ui.label(RichText::new(k).color(dim));
                    ui.add(egui::Label::new(v).truncate());
                    ui.end_row();
                }
                if let Some(s) = row.secs {
                    ui.label(RichText::new(t("Audio")).color(dim));
                    let k = row.kbps.map(|k| format!(" · {k} kbps")).unwrap_or_default();
                    let f = if row.afmt.is_empty() { String::new() } else { format!("{} · ", row.afmt) };
                    ui.add(egui::Label::new(format!("{f}{}:{:02}{k}", s as u64 / 60, s as u64 % 60)).truncate());
                    ui.end_row();
                }
                if !row.vfmt.is_empty() {
                    ui.label(RichText::new(t("Vídeo")).color(dim));
                    ui.add(egui::Label::new(&row.vfmt).truncate());
                    ui.end_row();
                    if let Some(k) = row.vkbps {
                        ui.label(RichText::new(t("kbps del vídeo")).color(dim));
                        ui.label(k.to_string());
                        ui.end_row();
                    }
                }
                if let Some(q) = row.quality {
                    ui.label(RichText::new(t("Calidad")).color(dim));
                    ui.label(RichText::new(q.to_string()).strong().color(super::collection::quality_color(q))).on_hover_text(&row.quality_tip);
                    ui.end_row();
                }
                if row.copies > 1 {
                    ui.label(RichText::new(t("Repetida")).color(dim));
                    ui.label(RichText::new(tf("{} veces", &[row.copies.to_string()])).color(crate::theme::warn()));
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(t("Archivos")).strong());
            let green = Color32::from_rgb(70, 190, 110);
            for (icon, name) in [("🎵", &e.audio), ("🖼", &e.cover), ("🌄", &e.background), ("🎬", &e.video)] {
                ui.horizontal(|ui| {
                    ui.label(icon);
                    if name.is_empty() {
                        ui.label(RichText::new(t("(ninguno)")).color(dim));
                    } else if e.missing.iter().any(|m| m == name) {
                        ui.add(egui::Label::new(RichText::new(format!("✖ {name}")).color(Color32::from_rgb(230, 75, 75))).truncate()).on_hover_text(t("No está en la carpeta"));
                    } else {
                        ui.add(egui::Label::new(RichText::new(name).color(green)).truncate());
                    }
                });
            }
            if let Some(h) = &row.cover_hint {
                ui.add_space(4.0);
                ui.label(RichText::new(tf("💡 Portada sugerida: «{}» (es la imagen de arriba)", std::slice::from_ref(h))).color(crate::theme::warn()));
                if ui.button(t("🖼 Usar como portada")).on_hover_text(t("La pone como #COVER en el .txt (se puede deshacer)")).clicked() {
                    let ch = Change { txt: path.clone(), what: format!("{} — {}: #COVER → {h}", e.artist, e.title), tags: vec![("COVER".into(), h.clone())], ..Default::default() };
                    let (ok, errors) = self.manager_run(t("Usar la portada sugerida"), &[ch]);
                    self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
                    self.manager.detail = None;
                    self.manager_reload();
                }
            }
            if !row.probs.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(t("Problemas")).strong());
                for p in &row.probs {
                    ui.label(RichText::new(format!("• {p}")).color(crate::theme::warn()));
                }
            }
            ui.add_space(6.0);
            if let Some(d) = path.parent() {
                ui.label(RichText::new(d.display().to_string()).small().color(dim));
            }
            ui.add_space(4.0);
            if ui.button(t("📝 Abrir en el editor")).clicked() {
                self.manager.show = false;
                self.leave_song(safety::Leave::Open(path.clone()));
            }
            if ui.button(t("📂 Abrir la carpeta")).clicked() {
                if let Some(d) = path.parent() {
                    tools::open_folder(d);
                }
            }
        });
    }

    pub(super) fn manager_picked_rows(&self) -> Vec<Row> {
        let open = self.txt_path.clone();
        self.manager.rows.iter().filter(|r| self.manager.picked.contains(&r.e.txt) && Some(&r.e.txt) != open.as_ref()).cloned().collect()
    }

    fn manager_run(&mut self, title: &str, changes: &[Change]) -> (usize, Vec<String>) {
        super::undo::run_with_backup(&super::undo::store_dir(), title, changes)
    }

    fn manager_undo_window(&mut self, ctx: &egui::Context) {
        let Some((dir, title, when, n)) = self.manager.undo_ask.clone() else { return };
        let mut open = true;
        let (mut go, mut cancel) = (false, false);
        Win::new(t("↩ Deshacer el último lote")).id(egui::Id::new("manager_undo")).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(tf("Se va a deshacer «{}» ({}): {} canciones vuelven a como estaban, con sus nombres de carpeta y de archivo de antes.", &[title.clone(), when.clone(), n.to_string()]));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.button(RichText::new(t("Deshacer")).strong()).clicked();
                cancel = ui.button(t("Cancelar")).clicked();
            });
        });
        if go {
            let (ok, errors) = super::undo::undo(&dir);
            self.status = if errors.is_empty() { tf("Deshecho: {} canciones como estaban", &[ok.to_string()]) } else { tf("Deshecho en {} canciones; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.undo_ask = None;
            self.manager.picked.clear();
            self.manager_reload();
        } else if cancel || !open {
            self.manager.undo_ask = None;
        }
    }

    fn manager_quick_window(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.manager.quick.clone() else { return };
        let mut open = true;
        let (mut go, mut cancel) = (false, false);
        let options = values_of(self.manager.rows.iter().map(|r| &r.e), q.field);
        let label = field_label(q.field);
        Win::new(tf("✏ Cambiar «{}»", &[label.to_string()])).id(egui::Id::new("manager_quick")).open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if q.targets.len() == 1 {
                if let Some(r) = self.manager.rows.iter().find(|r| r.e.txt == q.targets[0]) {
                    ui.label(RichText::new(format!("{} — {}", r.e.artist, r.e.title)).strong());
                }
            } else {
                ui.label(tf("En las {} canciones marcadas", &[q.targets.len().to_string()]));
            }
            ui.add_space(4.0);
            let r = text_with_choices(ui, "quick_choices", &mut q.value, &options, 280.0, label);
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let _ = r;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.add_enabled(!q.value.trim().is_empty() || q.field >= 2, egui::Button::new(RichText::new(t("Guardar")).strong())).clicked() || (enter && !q.value.trim().is_empty());
                cancel = ui.button(t("Cancelar")).clicked();
            });
            ui.label(RichText::new(t("Se guarda una copia y se puede deshacer con «↩ Deshacer el último lote».")).small().color(self.th.dim));
        });
        if go {
            let open_txt = self.txt_path.clone();
            let key = FIELDS[q.field];
            let changes: Vec<Change> = self
                .manager
                .rows
                .iter()
                .filter(|r| q.targets.contains(&r.e.txt) && Some(&r.e.txt) != open_txt.as_ref() && field_of(&r.e, q.field).trim() != q.value.trim())
                .map(|r| Change { txt: r.e.txt.clone(), what: format!("{} — {}: #{key}:{}", r.e.artist, r.e.title, q.value.trim()), tags: vec![(key.to_string(), q.value.trim().to_string())], ..Default::default() })
                .collect();
            let title = format!("{}: {}", label, q.value.trim());
            let (ok, errors) = self.manager_run(&title, &changes);
            self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.quick = None;
            self.manager_reload();
        } else if cancel || !open {
            self.manager.quick = None;
        } else {
            self.manager.quick = Some(q);
        }
    }

    fn manager_pending_window(&mut self, ctx: &egui::Context) {
        let Some((title, changes, skipped)) = self.manager.pending.clone() else { return };
        let dim = self.th.dim;
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        Win::new(title.clone()).id(egui::Id::new("manager_pending")).open(&mut open).collapsible(false).default_width(640.0).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if changes.is_empty() {
                ui.label(t("No hay nada que cambiar en las canciones marcadas."));
            } else {
                // one block of text (not a label per song): it can be selected whole, with
                // Ctrl+A, dragging or Shift+click, and copied with Ctrl+C
                let list = changes.iter().map(|c| c.what.as_str()).collect::<Vec<_>>().join("\n");
                ui.horizontal(|ui| {
                    ui.label(tf("Se van a cambiar {} canciones:", &[changes.len().to_string()]));
                    if ui.small_button(t("📋 Copiar la lista")).on_hover_text(t("Copia la lista entera para pegarla en otro sitio")).clicked() {
                        ui.ctx().copy_text(list.clone());
                    }
                });
                egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    let mut view = list.as_str();
                    ui.add(egui::TextEdit::multiline(&mut view).font(FontId::proportional(13.0)).desired_width(f32::INFINITY).desired_rows(1));
                });
            }
            if skipped > 0 {
                ui.label(RichText::new(tf("{} se quedan como están (ya estaban bien, no está claro qué archivo es, están abiertas en el editor, o comparten carpeta o nombre con otra).", &[skipped.to_string()])).small().color(dim));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !changes.is_empty() && ui.button(RichText::new(t("Hacer los cambios")).strong()).clicked() {
                    go = true;
                }
                if ui.button(t("Cancelar")).clicked() {
                    cancel = true;
                }
            });
        });
        if go {
            let (ok, errors) = self.manager_run(&title, &changes);
            self.status = if errors.is_empty() { tf("{} canciones cambiadas", &[ok.to_string()]) } else { tf("{} canciones cambiadas; error: {}", &[ok.to_string(), errors[0].clone()]) };
            self.manager.picked.clear();
            self.manager.pending = None;
            self.manager_reload();
        } else if cancel || !open {
            self.manager.pending = None;
        }
    }

    fn manager_lists(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        ui.label(RichText::new(t("📃 Listas de canciones")).strong().size(15.0));
        ui.label(RichText::new(t("Las listas de UltraStar (.upl): se eligen en el juego al buscar canciones. Aquí también se pueden cantar.")).small().color(dim));
        ui.horizontal_wrapped(|ui| {
            let shown = self.manager.pl_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| t("(no se ha encontrado la carpeta de listas)").to_string());
            ui.label(RichText::new(shown).small().color(dim));
            if ui.small_button(t("Cambiar…")).clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title(t("Carpeta de las listas de UltraStar")).pick_folder() {
                    self.manager.pl_files = list_upl(&d);
                    self.manager.pl_chosen = Some(d.clone());
                    self.manager.pl_dir = Some(d);
                    self.manager_playlist_open(None);
                    self.save_config();
                }
            }
        });
        ui.add_space(4.0);
        let cur = self.manager.pl_path.clone();
        let mut pick: Option<PathBuf> = None;
        let sel = cur.as_ref().map(|_| self.manager.pl.name.clone()).unwrap_or_else(|| t("Elige una lista").to_string());
        egui::ComboBox::from_id_salt("manager_pl").selected_text(sel).width(290.0).show_ui(ui, |ui| {
            for f in &self.manager.pl_files {
                let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                if ui.selectable_label(cur.as_ref() == Some(f), name).clicked() {
                    pick = Some(f.clone());
                }
            }
        });
        if let Some(p) = pick {
            self.manager_playlist_open(Some(p));
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.manager.pl_new).hint_text(t("Nombre de una lista nueva")).desired_width(190.0));
            if ui.add_enabled(!self.manager.pl_new.trim().is_empty(), egui::Button::new(t("➕ Crear"))).clicked() {
                self.manager_playlist_new();
            }
        });
        if let Some(e) = &self.manager.pl_error {
            ui.colored_label(Color32::from_rgb(230, 80, 80), e);
        }
        if self.manager.pl_path.is_none() {
            return;
        }
        ui.separator();
        let n = self.manager.picked.len();
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(n > 0, egui::Button::new(tf("➕ Añadir las {} marcadas", &[n.to_string()]))).clicked() {
                let view = self.manager_view();
                for i in view {
                    let e = &self.manager.rows[i].e;
                    if self.manager.picked.contains(&e.txt) && !self.manager.pl.items.iter().any(|(a, b)| same_song(e, a, b)) {
                        let item = (e.artist.trim().to_string(), e.title.trim().to_string());
                        self.manager.pl.items.push(item);
                        changed = true;
                    }
                }
            }
            if ui.button(t("🗑 Borrar la lista")).clicked() {
                if let Some(p) = self.manager.pl_path.clone() {
                    match trash::delete(&p) {
                        Ok(()) => {
                            self.manager_playlist_open(None);
                            self.manager.pl_files = self.manager.pl_dir.as_deref().map(list_upl).unwrap_or_default();
                            self.status = t("Lista enviada a la papelera").to_string();
                        }
                        Err(e) => self.manager.pl_error = Some(e.to_string()),
                    }
                }
            }
        });
        let found: Vec<Option<usize>> = self.manager.pl.items.iter().map(|(a, b)| self.manager.rows.iter().position(|r| same_song(&r.e, a, b))).collect();
        let playable: Vec<SongEntry> = found.iter().flatten().map(|&i| self.manager.rows[i].e.clone()).filter(|e| e.has_audio && e.notes > 0).collect();
        if ui.add_enabled(!playable.is_empty(), egui::Button::new(tf("🎤 Cantar esta lista ({} canciones)", &[playable.len().to_string()]))).clicked() {
            self.game.playlist = playable;
            self.manager.show = false;
            self.open_game();
            return;
        }
        ui.add_space(4.0);
        let mut action: Option<(usize, i32)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.manager.pl.items.is_empty() {
                ui.label(RichText::new(t("La lista está vacía: marca canciones en la tabla y pulsa «Añadir».")).small().color(dim));
            }
            for (k, (a, b)) in self.manager.pl.items.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("⬆").clicked() {
                        action = Some((k, -1));
                    }
                    if ui.small_button("⬇").clicked() {
                        action = Some((k, 1));
                    }
                    if ui.small_button("✖").on_hover_text(t("Quitar de la lista")).clicked() {
                        action = Some((k, 0));
                    }
                    let txt = format!("{}. {a} — {b}", k + 1);
                    if found[k].is_some() {
                        ui.add(egui::Label::new(txt).truncate());
                    } else {
                        ui.add(egui::Label::new(RichText::new(txt).italics().color(dim)).truncate()).on_hover_text(t("No está en esta carpeta de canciones"));
                    }
                });
            }
        });
        if let Some((k, d)) = action {
            let items = &mut self.manager.pl.items;
            match d {
                0 => {
                    items.remove(k);
                }
                -1 if k > 0 => items.swap(k, k - 1),
                1 if k + 1 < items.len() => items.swap(k, k + 1),
                _ => {}
            }
            changed = true;
        }
        if changed {
            self.manager_playlist_save();
        }
    }
}

/// The widths of the columns as kept in the settings («3:120,7:40»).
pub(crate) fn col_widths_to_text(w: &std::collections::HashMap<u8, f32>) -> String {
    let mut v: Vec<_> = w.iter().collect();
    v.sort_by_key(|x| *x.0);
    v.iter().map(|(k, w)| format!("{k}:{}", w.round())).collect::<Vec<_>>().join(",")
}

pub(crate) fn col_widths_from_text(s: &str) -> std::collections::HashMap<u8, f32> {
    s.split(',').filter_map(|p| {
        let (k, w) = p.split_once(':')?;
        Some((k.trim().parse().ok()?, w.trim().parse::<f32>().ok()?.clamp(22.0, 900.0)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rename_never_runs_over_another_file() {
        let root = std::env::temp_dir().join(format!("ust-over-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let p = |n: &str| root.join(n);
        for n in ["a.mp3", "b.mp3", "a.txt"] {
            std::fs::write(p(n), n).unwrap();
        }
        let change = |moves: Vec<(&str, &str)>, text: &str| Change {
            txt: p("a.txt"),
            content: Some(text.into()),
            moves: moves.into_iter().map(|(a, b)| (p(a), p(b))).collect(),
            ..Default::default()
        };
        // there is already a b.mp3: nothing at all is changed
        assert!(apply_change(&change(vec![("a.mp3", "b.mp3")], "nuevo")).is_err());
        assert_eq!(std::fs::read_to_string(p("b.mp3")).unwrap(), "b.mp3");
        assert_eq!(std::fs::read_to_string(p("a.txt")).unwrap(), "a.txt");
        // two files can't get the same name either
        assert!(can_apply(&change(vec![("a.mp3", "c.mp3"), ("b.mp3", "C.mp3")], "")).is_err());
        // the name has been left free by the move before, and only capitals change
        apply_change(&change(vec![("b.mp3", "c.mp3"), ("a.mp3", "b.mp3"), ("c.mp3", "C.mp3")], "nuevo")).unwrap();
        assert_eq!(std::fs::read_to_string(p("b.mp3")).unwrap(), "a.mp3");
        assert_eq!(std::fs::read_to_string(p("C.mp3")).unwrap(), "b.mp3");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn problems_group_by_kind() {
        assert_eq!(problem_kind("falta «clip.mp4»"), "falta «…»");
        assert_eq!(problem_kind("audio de poca calidad (9 kbps)"), "audio de poca calidad");
        assert_eq!(problem_kind("está 12 veces"), "está N veces");
        assert_eq!(problem_kind("sin portada"), "sin portada");
    }

    #[test]
    fn playlists_read_and_write_like_ultrastar() {
        let text = "######################################\r\n#Ultrastar Deluxe Playlist Format v1.0\r\n#Playlist \"Fiesta\" with 2 Songs.\r\n######################################\r\n#Name: Fiesta\r\n#Songs:\r\nLos Faros : Luna de Gijón\r\nBruma : Niebla : en el puerto\r\n";
        let p = parse_upl(text);
        assert_eq!(p.name, "Fiesta");
        assert_eq!(p.items, vec![("Los Faros".to_string(), "Luna de Gijón".to_string()), ("Bruma".to_string(), "Niebla : en el puerto".to_string())]);
        assert_eq!(parse_upl(&write_upl(&p)), p);
    }

    #[test]
    fn renames_and_links_a_song_folder() {
        let root = std::env::temp_dir().join(format!("ust-manager-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("viejo");
        write(&dir.join("cancion.txt"), "#TITLE:Mango\n#ARTIST:Selva Azul\n#MP3:audio.mp3\n#COVER:tapa.jpg\n#BPM:300\n#GAP:0\n: 0 4 0 Hola\nE\n");
        write(&dir.join("audio.mp3"), "a");
        write(&dir.join("tapa.jpg"), "c");
        write(&dir.join("cancion.txt.bak"), "b");
        let rows = load_rows(&root);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].alone);
        assert_eq!(rows[0].named, Some(false));
        let c = plan_rename(&rows[0], &root).unwrap();
        assert_eq!(c.moves.len(), 3);
        apply_change(&c).unwrap();
        let nd = root.join("Selva Azul - Mango");
        for f in ["Selva Azul - Mango.txt", "Selva Azul - Mango.mp3", "Selva Azul - Mango [CO].jpg", "Selva Azul - Mango.txt.bak"] {
            assert!(nd.join(f).is_file(), "{f}");
        }
        let rows = load_rows(&root);
        assert!(rows[0].probs.is_empty(), "{:?}", rows[0].probs);
        assert!(plan_rename(&rows[0], &root).is_none());
        // a video and a background left in the folder get linked; the cover stays
        write(&nd.join("clip.mp4"), "v");
        write(&nd.join("Selva Azul - Mango [BG].jpg"), "g");
        let c = plan_links(&rows[0].e).unwrap();
        assert_eq!(c.tags, vec![("VIDEO".to_string(), "clip.mp4".to_string()), ("BACKGROUND".to_string(), "Selva Azul - Mango [BG].jpg".to_string())]);
        apply_change(&c).unwrap();
        let rows = load_rows(&root);
        assert!(rows[0].e.has_video);
        assert!(plan_links(&rows[0].e).is_none());
        // two songs in one folder: their names are left alone
        write(&nd.join("Selva Azul - Mango [DUO].txt"), "#TITLE:Mango\n#ARTIST:Selva Azul\n#MP3:Selva Azul - Mango.mp3\n#BPM:300\n: 0 4 0 Hola\nE\n");
        let rows = load_rows(&root);
        assert!(rows.iter().all(|r| !r.alone && plan_rename(r, &root).is_none()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_the_playlists_folder_inside_the_game() {
        let root = std::env::temp_dir().join(format!("ust-pl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Ultrastar/songs")).unwrap();
        std::fs::create_dir_all(root.join("Ultrastar/app/windows/playlists")).unwrap();
        assert_eq!(find_playlist_dir(&root.join("Ultrastar/songs")), Some(root.join("Ultrastar/app/windows/playlists")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
