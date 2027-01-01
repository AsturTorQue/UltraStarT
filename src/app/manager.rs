//! Tools ▸ Song manager: every song of a folder in one table (sorted by any column, searched,
//! only the ones with something wrong), what each one is missing, changing the data of several
//! at once, linking files that are in the folder but not in the .txt, putting folder and file
//! names in order («Artista - Título») and UltraStar playlists (.upl).

use super::*;
use crate::project::SongEntry;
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

pub(super) fn columns() -> Vec<ColSpec> {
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
pub(super) enum Mark {
    Yes,
    No,
    Bad,
    Warn,
    Duet,
    Blank,
}

/// What a check column shows for a song (None: not a check column).
pub(super) fn mark(r: &Row, c: Col) -> Option<Mark> {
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
    pub tab: super::managerui::ManagerTab,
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
    /// how many songs of the list can be sung
    pub pl_ready: usize,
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

pub(super) fn list_upl(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| ext_of(&p.to_string_lossy()) == "upl").collect()).unwrap_or_default();
    v.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    v
}

pub(super) fn same_song(e: &SongEntry, a: &str, b: &str) -> bool {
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
            self.manager_load(self.songs_root());
        }
    }

    /// The folder with the person's songs: the one chosen in the game, UltraStar's or the library.
    pub(super) fn songs_root(&self) -> PathBuf {
        self.game.source.clone().or_else(|| self.ultrastar_dir.clone()).unwrap_or_else(|| self.library.clone())
    }

    pub(super) fn manager_load(&mut self, root: PathBuf) {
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

    pub(super) fn manager_reload(&mut self) {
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
    pub(super) fn manager_playlist_save(&mut self) {
        let m = &mut self.manager;
        let Some(p) = &m.pl_path else { return };
        m.pl_error = std::fs::write(p, write_upl(&m.pl)).err().map(|e| e.to_string());
    }

    pub(super) fn manager_playlist_new(&mut self) {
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

    pub(super) fn manager_picked_rows(&self) -> Vec<Row> {
        let open = self.txt_path.clone();
        self.manager.rows.iter().filter(|r| self.manager.picked.contains(&r.e.txt) && Some(&r.e.txt) != open.as_ref()).cloned().collect()
    }

    pub(super) fn manager_run(&mut self, title: &str, changes: &[Change]) -> (usize, Vec<String>) {
        super::undo::run_with_backup(&super::undo::store_dir(), title, changes)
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
