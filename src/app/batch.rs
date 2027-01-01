//! Song manager ▸ batch tasks: small fixes done to many .txt at once (spaces, capitals, tags
//! that point at nothing, the encoding, the language, the medley…). Each task works on the
//! file's lines and leaves everything it doesn't need to touch as it was.

use super::manager::{Change, Row};
use super::*;
use egui::RichText;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Task {
    Utf8,
    TidyTags,
    UnknownTags,
    NameCaps,
    TitleCase,
    Apostrophes,
    TitleBrackets,
    LangEnglish,
    Language,
    RoundGap,
    Absolute,
    DoubleBpm,
    FirstBeatZero,
    Overlaps,
    LineBreaks,
    NormalizePitch,
    EmptySyllables,
    LineCaps,
    Spaces,
    DeadTags,
    Medley,
    Backups,
    LowerExt,
    SuggestedCover,
    FromAudioTags,
    TitleVideo,
    TitleKaraoke,
    PlaceholderNames,
    Version,
    DashHolds,
    Crlf,
}

/// In the order they are done: the times are made absolute before anything moves them, and the
/// medley is looked for at the end, on the notes already fixed.
pub(crate) const TASKS: [Task; 31] = [
    Task::Utf8,
    Task::TidyTags,
    Task::FromAudioTags,
    Task::UnknownTags,
    Task::NameCaps,
    Task::TitleCase,
    Task::Apostrophes,
    Task::TitleBrackets,
    Task::TitleVideo,
    Task::TitleKaraoke,
    Task::LangEnglish,
    Task::Language,
    Task::RoundGap,
    Task::Absolute,
    Task::Version,
    Task::DoubleBpm,
    Task::FirstBeatZero,
    Task::Overlaps,
    Task::LineBreaks,
    Task::NormalizePitch,
    Task::DashHolds,
    Task::EmptySyllables,
    Task::LineCaps,
    Task::Spaces,
    Task::DeadTags,
    Task::PlaceholderNames,
    Task::Medley,
    Task::Backups,
    Task::Crlf,
    Task::LowerExt,
    Task::SuggestedCover,
];

/// The tags UltraStar (and its newer format) knows; the rest can go.
const KNOWN_TAGS: &[&str] = &[
    "TITLE", "ARTIST", "MP3", "AUDIO", "BPM", "GAP", "COVER", "BACKGROUND", "VIDEO", "VIDEOGAP", "GENRE", "EDITION", "CREATOR", "AUTHOR", "LANGUAGE", "YEAR", "START", "END", "RESOLUTION", "NOTESGAP",
    "RELATIVE", "ENCODING", "PREVIEWSTART", "MEDLEYSTARTBEAT", "MEDLEYENDBEAT", "CALCMEDLEY", "P1", "P2", "P3", "DUETSINGERP1", "DUETSINGERP2", "VERSION", "VOCALS", "INSTRUMENTAL", "TAGS", "PROVIDEDBY",
    "COMMENT", "AUDIOURL", "COVERURL", "BACKGROUNDURL", "VIDEOURL", "ALBUM", "ID",
];

impl Task {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Task::Utf8 => t("Pasar el texto a UTF-8"),
            Task::TidyTags => t("Quitar espacios sobrantes y líneas vacías"),
            Task::NameCaps => t("Artista y título: sin espacios dobles y con mayúscula al principio"),
            Task::LineCaps => t("Mayúscula al principio de cada frase"),
            Task::Spaces => t("Espacio de cada palabra delante de ella («hola » → « hola»)"),
            Task::DeadTags => t("Quitar etiquetas vacías o de archivos que no existen"),
            Task::Language => t("Adivinar el idioma de las que no lo tienen"),
            Task::Medley => t("Marcar el estribillo para el medley y la escucha"),
            Task::Backups => t("Borrar las copias de seguridad (.txt.bak)"),
            Task::LowerExt => t("Extensiones en minúsculas (.MP3, .JPG, .AVI… → .mp3, .jpg, .avi…)"),
            Task::SuggestedCover => t("Poner la portada sugerida"),
            Task::UnknownTags => t("Quitar etiquetas que UltraStar no conoce"),
            Task::TitleCase => t("Artista y título: cada palabra con mayúscula"),
            Task::Apostrophes => t("Arreglar los apóstrofos (’ ´ ` → ')"),
            Task::TitleBrackets => t("Quitar del título lo que va entre corchetes ([VIDEO], [KARAOKE]…)"),
            Task::LangEnglish => t("Idioma con su nombre en inglés (Español → Spanish)"),
            Task::RoundGap => t("Redondear #GAP a milisegundos enteros"),
            Task::Absolute => t("Pasar tiempos relativos a absolutos"),
            Task::DoubleBpm => t("Doblar el BPM cuando es bajo (menos de 200)"),
            Task::FirstBeatZero => t("Que la primera nota empiece en el pulso 0"),
            Task::Overlaps => t("Arreglar notas que se pisan"),
            Task::LineBreaks => t("Poner los saltos de frase entre las notas"),
            Task::NormalizePitch => t("Normalizar los tonos (octavas enteras)"),
            Task::EmptySyllables => t("Notas sin sílaba: poner «~»"),
            Task::FromAudioTags => t("Rellenar artista, título, año y género con las etiquetas del audio (ID3)"),
            Task::TitleVideo => t("Añadir [VIDEO] al título si tiene vídeo"),
            Task::TitleKaraoke => t("Añadir [KARAOKE] al título si tiene pista instrumental"),
            Task::PlaceholderNames => t("Poner #COVER y #BACKGROUND aunque falten las imágenes"),
            Task::Version => t("Poner #VERSION:1.0.0 (formato nuevo)"),
            Task::DashHolds => t("Notas con «-» como texto: pasar a «~»"),
            Task::Crlf => t("Guardar con saltos de línea de Windows (CRLF)"),
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Task::Utf8 => t("Los archivos con letras raras (ñ, tildes) en una codificación antigua se guardan en UTF-8, que lee cualquier programa"),
            Task::TidyTags => t("«#TITLE:  Hola » pasa a «#TITLE:Hola» y se quitan las líneas en blanco"),
            Task::NameCaps => t("«los faros» pasa a «Los faros»; el resto de letras se deja como está"),
            Task::LineCaps => t("La primera letra de cada frase de la letra, en mayúscula"),
            Task::Spaces => t("UltraStar separa las palabras con un espacio al principio de la sílaba; algunos archivos lo ponen al final"),
            Task::DeadTags => t("#VIDEO, #COVER, #BACKGROUND… sin nada o con un archivo que no está en la carpeta"),
            Task::Language => t("Mira las palabras de la letra (español, inglés, portugués, francés, alemán o italiano)"),
            Task::Medley => t("Busca las frases que se repiten (el estribillo) y pone #MEDLEYSTARTBEAT, #MEDLEYENDBEAT y #PREVIEWSTART. No toca las que ya lo tienen ni los dúos"),
            Task::Backups => t("Se envían a la papelera las copias .txt.bak que se hicieron al cambiar canciones"),
            Task::LowerExt => t("Pone en minúsculas la extensión de todos los archivos de la carpeta de la canción (audio, vídeo, imágenes, el .txt…) y hace que el .txt los nombre exactamente así. En Windows da igual, pero en Linux, macOS o Android un «.JPG» que el .txt llama «.jpg» no se encuentra. Si la carpeta la comparten varias canciones, solo se arregla lo que pone el .txt, sin renombrar archivos"),
            Task::SuggestedCover => t("Si la canción no tiene portada (o falta su archivo) y en la carpeta hay una imagen que puede serlo, la pone como #COVER"),
            Task::UnknownTags => t("Etiquetas inventadas por otros programas que UltraStar no usa"),
            Task::TitleCase => t("«mamma mia» pasa a «Mamma Mia»"),
            Task::Apostrophes => t("En el artista, el título y la letra: UltraStar y los teclados usan el apóstrofo recto"),
            Task::TitleBrackets => t("«Mango [VIDEO]» pasa a «Mango»"),
            Task::LangEnglish => t("UltraStar agrupa por idioma: así salen todas juntas aunque se escribieran distinto"),
            Task::RoundGap => t("«#GAP:1234,56» pasa a «#GAP:1235»"),
            Task::Absolute => t("Los archivos con #RELATIVE:YES cuentan cada frase desde 0; se pasan al formato normal, que leen todos los programas"),
            Task::DoubleBpm => t("Con un BPM bajo las notas no se pueden colocar con precisión; se dobla el BPM y los pulsos y suena igual"),
            Task::FirstBeatZero => t("Se mueven todas las notas y se ajusta #GAP para que suene igual"),
            Task::Overlaps => t("Si una nota acaba después de que empiece la siguiente, se acorta"),
            Task::LineBreaks => t("Cada salto de frase («- 120») va entre el final de una nota y el principio de la siguiente"),
            Task::NormalizePitch => t("Algunos archivos ponen las notas muy arriba (60, 70…): se bajan octavas enteras a la zona normal; la melodía no cambia"),
            Task::EmptySyllables => t("Una nota sin texto pasa a ser «~» (continúa la sílaba anterior)"),
            Task::FromAudioTags => t("Solo rellena lo que está vacío en el .txt, con lo que traiga el archivo de audio"),
            Task::TitleVideo => t("Como hacen algunas colecciones para distinguir las canciones con vídeo"),
            Task::TitleKaraoke => t("Si el .txt nombra una pista #INSTRUMENTAL que está en la carpeta"),
            Task::PlaceholderNames => t("«Artista - Título [CO].jpg» y «Artista - Título [BG].jpg»: así basta con dejar la imagen en la carpeta con ese nombre"),
            Task::Version => t("Las versiones nuevas de UltraStar leen mejor los archivos que dicen su versión. Añade también #AUDIO si solo tiene #MP3. No toca los que usan tiempos relativos"),
            Task::DashHolds => t("Algunos programas antiguos marcaban con «-» la nota que alarga la sílaba anterior"),
            Task::Crlf => t("Algunos programas de Windows muy antiguos solo leen bien los archivos así"),
        }
    }
}

/// Where a note line's text starts («: 12 4 5 hola» → at «hola»); None for other lines.
pub(crate) fn note_text_at(l: &str) -> Option<usize> {
    let b = l.as_bytes();
    if !matches!(b.first(), Some(b':' | b'*' | b'F' | b'R' | b'G')) {
        return None;
    }
    let mut i = 1;
    for _ in 0..3 {
        while i < b.len() && b[i] == b' ' {
            i += 1;
        }
        let st = i;
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'-') {
            i += 1;
        }
        if i == st {
            return None;
        }
    }
    if i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    Some(i)
}

fn header_len(lines: &[String]) -> usize {
    lines.iter().position(|l| !l.starts_with('#') && !l.trim().is_empty()).unwrap_or(lines.len())
}

fn tag_of(l: &str) -> Option<(String, String)> {
    l.strip_prefix('#')?.split_once(':').map(|(k, v)| (k.trim().to_uppercase(), v.to_string()))
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) if f.is_lowercase() => f.to_uppercase().chain(c).collect(),
        _ => s.to_string(),
    }
}

/// Words of the lyrics → the most likely language (its English name, as UltraStar writes it).
pub(crate) fn guess_language(words: &[String]) -> Option<&'static str> {
    const LISTS: [(&str, &[&str]); 6] = [
        ("Spanish", &["el", "la", "los", "las", "que", "y", "en", "por", "con", "para", "no", "es", "mi", "tu", "yo", "se", "una", "del", "como", "pero", "más", "qué", "eres", "quiero", "corazón"]),
        ("English", &["the", "and", "you", "i", "to", "of", "in", "is", "it", "my", "me", "that", "on", "your", "we", "be", "love", "don't", "i'm", "all", "what", "so", "with", "baby", "just"]),
        ("Portuguese", &["o", "os", "as", "que", "e", "não", "um", "uma", "você", "eu", "meu", "com", "para", "é", "na", "no", "do", "da", "minha", "mais", "coração", "te", "sem", "seu", "vou"]),
        ("French", &["le", "la", "les", "et", "je", "tu", "un", "une", "est", "pas", "qui", "dans", "mon", "ma", "pour", "avec", "moi", "toi", "ne", "c'est", "j'ai", "des", "au", "sur", "plus"]),
        ("German", &["der", "die", "das", "und", "ich", "du", "nicht", "ein", "eine", "ist", "mit", "mich", "dich", "zu", "auf", "wir", "es", "sie", "mein", "dein", "nur", "auch", "noch", "wie", "bin"]),
        ("Italian", &["il", "di", "che", "e", "non", "un", "una", "sono", "per", "mi", "ti", "è", "con", "io", "tu", "ma", "più", "del", "della", "questo", "cuore", "sei", "anche", "come", "amore"]),
    ];
    if words.len() < 15 {
        return None;
    }
    let mut score: Vec<(usize, &str)> = LISTS.iter().map(|(name, list)| (words.iter().filter(|w| list.contains(&w.as_str())).count(), *name)).collect();
    score.sort_by_key(|s| std::cmp::Reverse(s.0));
    let (best, name) = score[0];
    // clearly ahead of the next one, and enough of the song is made of those words
    (best * 10 >= words.len() && best * 4 >= score[1].0 * 5).then_some(name)
}

/// The chorus: the longest run of phrases that come back later in the song, about 10–40 s.
pub(crate) fn find_chorus(song: &crate::song::Song) -> Option<(i32, i32)> {
    let lines = song.lines(0);
    let norm = |l: &Vec<usize>| -> String {
        let s: String = l.iter().map(|&i| song.notes[i].text.replace('~', "")).collect::<String>().to_lowercase();
        s.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let texts: Vec<String> = lines.iter().map(norm).collect();
    let mut count: HashMap<&str, usize> = HashMap::new();
    for t in &texts {
        *count.entry(t.as_str()).or_default() += 1;
    }
    let rep = |i: usize| texts[i].chars().count() >= 6 && count[texts[i].as_str()] >= 2;
    let secs = |a: usize, b: usize| song.beat_to_sec(song.line_end(&lines[b]) as f64) - song.beat_to_sec(song.notes[lines[a][0]].start as f64);
    let mut best: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < lines.len() {
        if !rep(i) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < lines.len() && rep(j + 1) && secs(i, j + 1) <= 40.0 {
            j += 1;
        }
        if best.map(|(a, b)| j - i > b - a).unwrap_or(true) {
            best = Some((i, j));
        }
        i = j + 1;
    }
    let (a, mut b) = best?;
    // too short: take the phrases after it too
    while secs(a, b) < 10.0 && b + 1 < lines.len() {
        b += 1;
    }
    if secs(a, b) < 10.0 {
        return None;
    }
    Some((song.notes[lines[a][0]].start, lines[b].iter().map(|&i| song.notes[i].end()).max()?))
}

/// The artist, title, year and genre an audio file says about itself (ID3 and the like).
pub(crate) fn audio_tags(path: &Path) -> Vec<(&'static str, String)> {
    use symphonia::core::meta::StandardTagKey;
    let Ok(file) = std::fs::File::open(path) else { return vec![] };
    let mss = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = symphonia::core::probe::Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let Ok(mut probed) = symphonia::default::get_probe().format(&hint, mss, &Default::default(), &Default::default()) else { return vec![] };
    let mut tags = vec![];
    let mut take = |rev: &symphonia::core::meta::MetadataRevision| {
        for t in rev.tags() {
            let key = match t.std_key {
                Some(StandardTagKey::Artist) => "ARTIST",
                Some(StandardTagKey::TrackTitle) => "TITLE",
                Some(StandardTagKey::Date) | Some(StandardTagKey::OriginalDate) => "YEAR",
                Some(StandardTagKey::Genre) => "GENRE",
                _ => continue,
            };
            // (on one line: a line break would cut the .txt's header)
            let mut v = t.value.to_string().split_whitespace().collect::<Vec<_>>().join(" ");
            if key == "GENRE" {
                // old ID3 writes «(17)Rock»: keep just the name
                while let Some(rest) = v.strip_prefix('(').and_then(|r| r.split_once(')')).filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit())).map(|(_, rest)| rest.to_string()) {
                    v = rest;
                }
                if v.trim().is_empty() {
                    continue;
                }
            }
            if key == "YEAR" {
                v = v.chars().filter(char::is_ascii_digit).take(4).collect();
                if v.len() != 4 {
                    continue;
                }
            }
            if !tags.iter().any(|(k, _): &(&str, String)| *k == key) {
                tags.push((key, v));
            }
        }
    };
    if let Some(rev) = probed.metadata.get().as_ref().and_then(|m| m.current().cloned()) {
        take(&rev);
    }
    if let Some(rev) = probed.format.metadata().current().cloned() {
        take(&rev);
    }
    tags
}

/// One note line taken apart.
struct NoteLine {
    kind: char,
    start: i64,
    len: i64,
    pitch: i64,
    text: String,
}

fn parse_note(l: &str) -> Option<NoteLine> {
    let at = note_text_at(l)?;
    let nums: Vec<i64> = l[1..at].split_whitespace().map(|x| x.parse().ok()).collect::<Option<Vec<_>>>()?;
    // (numbers no song has are left as they are written)
    if nums.len() != 3 || nums.iter().any(|n| n.abs() > i32::MAX as i64) {
        return None;
    }
    Some(NoteLine { kind: l.chars().next()?, start: nums[0], len: nums[1], pitch: nums[2], text: l[at..].to_string() })
}

fn fmt_note(n: &NoteLine) -> String {
    format!("{} {} {} {} {}", n.kind, n.start, n.len, n.pitch, n.text)
}

/// «- 120» or «- 120 130» (relative files)
fn parse_break(l: &str) -> Option<Vec<i64>> {
    let r = l.strip_prefix('-')?;
    let v: Vec<i64> = r.split_whitespace().map(|x| x.parse().ok()).collect::<Option<Vec<_>>>()?;
    (!v.is_empty() && v.iter().all(|n| n.abs() <= i32::MAX as i64)).then_some(v)
}

fn get_tag(lines: &[String], key: &str) -> Option<String> {
    let h = header_len(lines);
    lines[..h].iter().filter_map(|l| tag_of(l)).find(|(k, _)| k == key).map(|(_, v)| v.trim().to_string())
}

fn parse_f(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse().ok()
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn is_relative(lines: &[String]) -> bool {
    get_tag(lines, "RELATIVE").map(|v| v.eq_ignore_ascii_case("yes")).unwrap_or(false)
}

/// a duet: its notes come in «P1» / «P2» parts
fn has_tracks(lines: &[String]) -> bool {
    lines.iter().any(|l| matches!(l.trim(), "P1" | "P2" | "P 1" | "P 2" | "P3"))
}

/// Change the value of some header tags.
fn edit_tags(lines: &mut [String], keys: &[&str], f: impl Fn(&str) -> String) {
    let h = header_len(lines);
    for l in lines[..h].iter_mut() {
        if let Some((k, v)) = tag_of(l) {
            if keys.contains(&k.as_str()) {
                let new = f(v.trim());
                if new != v.trim() {
                    let raw_key = l[1..].split_once(':').map(|x| x.0.to_string()).unwrap_or_default();
                    *l = format!("#{raw_key}:{new}");
                }
            }
        }
    }
}

/// Move every beat with `beat` and every length with `len` (notes, phrase breaks, medley).
fn scale_beats(lines: &mut [String], beat: impl Fn(i64) -> i64, len: impl Fn(i64) -> i64) {
    for l in lines.iter_mut() {
        if let Some(mut n) = parse_note(l) {
            n.start = beat(n.start);
            n.len = len(n.len);
            *l = fmt_note(&n);
        } else if let Some(p) = parse_break(l) {
            let mut s = format!("- {}", beat(p[0]));
            if let Some(b) = p.get(1) {
                s.push_str(&format!(" {}", len(*b)));
            }
            *l = s;
        }
    }
    edit_tags(lines, &["MEDLEYSTARTBEAT", "MEDLEYENDBEAT"], |v| v.parse::<i64>().map(|b| beat(b).to_string()).unwrap_or_else(|_| v.to_string()));
}

/// The lines of a .txt after the chosen tasks, and the names of the tasks that changed it.
pub(crate) fn run_tasks(text: &str, old_encoding: bool, dir: &Path, tasks: &[Task]) -> (Vec<String>, Vec<Task>) {
    let mut lines: Vec<String> = text.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
    let mut done = vec![];
    for &task in tasks {
        let before = lines.clone();
        let mut changed = false;
        match task {
            Task::Utf8 => {
                if old_encoding {
                    // the file says which old encoding it had: not any more
                    lines.retain(|l| tag_of(l).map(|(k, _)| k != "ENCODING").unwrap_or(true));
                    changed = true;
                }
            }
            Task::TidyTags => {
                let h = header_len(&lines);
                for l in lines[..h].iter_mut() {
                    if let Some((k, v)) = tag_of(l) {
                        let raw_key = l[1..].split_once(':').map(|x| x.0).unwrap_or("");
                        if raw_key.trim() == raw_key && raw_key.to_uppercase() == k && v.trim() == v {
                            continue;
                        }
                        *l = format!("#{k}:{}", v.trim());
                    }
                }
                lines.retain(|l| !l.trim().is_empty());
                for l in lines.iter_mut() {
                    if l.starts_with('-') || l.starts_with('P') || l.trim() == "E" {
                        let t = l.trim_end().to_string();
                        *l = t;
                    }
                }
            }
            Task::NameCaps => {
                let h = header_len(&lines);
                for l in lines[..h].iter_mut() {
                    if let Some((k, v)) = tag_of(l) {
                        if k == "TITLE" || k == "ARTIST" {
                            let clean = upper_first(&v.split_whitespace().collect::<Vec<_>>().join(" "));
                            let raw_key = l[1..].split_once(':').map(|x| x.0.to_string()).unwrap_or_default();
                            *l = format!("#{raw_key}:{clean}");
                        }
                    }
                }
            }
            Task::LineCaps => {
                let mut first = true;
                for l in lines.iter_mut() {
                    if l.starts_with('-') || l.trim().starts_with('P') {
                        first = true;
                        continue;
                    }
                    let Some(at) = note_text_at(l) else { continue };
                    let txt = &l[at..];
                    if !first || txt.trim().is_empty() || txt.trim() == "~" {
                        continue;
                    }
                    first = false;
                    let lead = txt.len() - txt.trim_start().len();
                    let fixed = format!("{}{}", &txt[..lead], upper_first(&txt[lead..]));
                    *l = format!("{}{}", &l[..at], fixed);
                }
            }
            Task::Spaces => {
                for k in 0..lines.len() {
                    let Some(at) = note_text_at(&lines[k]) else { continue };
                    let txt = lines[k][at..].to_string();
                    if !txt.ends_with(' ') || txt.trim().is_empty() {
                        continue;
                    }
                    let trimmed = txt.trim_end();
                    let next = lines.get(k + 1).and_then(|n| note_text_at(n).map(|a| (a, n[a..].to_string())));
                    lines[k] = format!("{}{}", &lines[k][..at], trimmed);
                    if let Some((a, nt)) = next {
                        if !nt.starts_with(' ') {
                            lines[k + 1] = format!("{} {}", &lines[k + 1][..a], nt);
                        }
                    }
                }
            }
            Task::DeadTags => {
                let h = header_len(&lines);
                let files = ["VIDEO", "COVER", "BACKGROUND", "VOCALS", "INSTRUMENTAL"];
                let keep_empty = ["MP3", "AUDIO", "TITLE", "ARTIST", "BPM", "GAP"];
                let dead: Vec<usize> = (0..h)
                    .filter(|&i| match tag_of(&lines[i]) {
                        Some((k, v)) => (v.trim().is_empty() && !keep_empty.contains(&k.as_str())) || (files.contains(&k.as_str()) && !dir.join(v.trim()).is_file()),
                        None => false,
                    })
                    .collect();
                for i in dead.into_iter().rev() {
                    lines.remove(i);
                }
            }
            Task::Language => {
                let h = header_len(&lines);
                let has = lines[..h].iter().any(|l| tag_of(l).map(|(k, v)| k == "LANGUAGE" && !v.trim().is_empty()).unwrap_or(false));
                if !has {
                    let text: String = lines[h..].iter().filter_map(|l| note_text_at(l).map(|a| l[a..].replace('~', ""))).collect();
                    let words: Vec<String> = text.to_lowercase().split(|c: char| !(c.is_alphabetic() || c == '\'')).filter(|w| !w.is_empty()).map(str::to_string).collect();
                    if let Some(lang) = guess_language(&words) {
                        lines.retain(|l| tag_of(l).map(|(k, _)| k != "LANGUAGE").unwrap_or(true));
                        let h = header_len(&lines);
                        let at = lines[..h].iter().rposition(|l| l.starts_with('#')).map(|i| i + 1).unwrap_or(0);
                        lines.insert(at, format!("#LANGUAGE:{lang}"));
                    }
                }
            }
            Task::Medley => {
                let h = header_len(&lines);
                let tags: Vec<String> = lines[..h].iter().filter_map(|l| tag_of(l).map(|x| x.0)).collect();
                let skip = tags.iter().any(|k| k == "MEDLEYSTARTBEAT" || k == "RELATIVE" || k == "P1" || k == "DUETSINGERP1") || lines.iter().any(|l| l.trim() == "P1" || l.trim() == "P2");
                if !skip {
                    let song = crate::song::Song::from_txt(&lines.join("\n")).ok();
                    if let Some((song, (a, b))) = song.as_ref().and_then(|s| find_chorus(s).map(|c| (s, c))) {
                        let at = lines[..h].iter().rposition(|l| l.starts_with('#')).map(|i| i + 1).unwrap_or(0);
                        let mut add = vec![format!("#MEDLEYSTARTBEAT:{a}"), format!("#MEDLEYENDBEAT:{b}")];
                        if !tags.iter().any(|k| k == "PREVIEWSTART") {
                            add.push(format!("#PREVIEWSTART:{:.2}", song.beat_to_sec(a as f64).max(0.0)));
                        }
                        for (k, l) in add.into_iter().enumerate() {
                            lines.insert(at + k, l);
                        }
                    }
                }
            }
            Task::UnknownTags => {
                let h = header_len(&lines);
                let unknown: Vec<usize> = (0..h).filter(|&i| tag_of(&lines[i]).map(|(k, _)| !KNOWN_TAGS.contains(&k.as_str())).unwrap_or(false)).collect();
                for i in unknown.into_iter().rev() {
                    lines.remove(i);
                }
            }
            Task::TitleCase => edit_tags(&mut lines, &["TITLE", "ARTIST"], |v| {
                v.split(' ')
                    .map(|w| {
                        let mut c = w.chars();
                        match c.next() {
                            Some(f) => f.to_uppercase().chain(c).collect(),
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            Task::Apostrophes => {
                let fix = |s: &str| s.replace(['’', '‘', '´', '`'], "'");
                edit_tags(&mut lines, &["TITLE", "ARTIST"], fix);
                for l in lines.iter_mut() {
                    if let Some(at) = note_text_at(l) {
                        let new = format!("{}{}", &l[..at], fix(&l[at..]));
                        *l = new;
                    }
                }
            }
            Task::TitleBrackets => edit_tags(&mut lines, &["TITLE"], |v| {
                let mut out = String::new();
                let mut depth = 0;
                for c in v.chars() {
                    match c {
                        '[' => depth += 1,
                        ']' if depth > 0 => depth -= 1,
                        _ if depth == 0 => out.push(c),
                        _ => {}
                    }
                }
                let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
                if out.is_empty() {
                    v.to_string()
                } else {
                    out
                }
            }),
            Task::LangEnglish => edit_tags(&mut lines, &["LANGUAGE"], |v| {
                if v.contains([',', ';', '/', '(']) {
                    return v.to_string();
                }
                let name = match super::spelling::song_lang_code(v) {
                    Some("es") => "Spanish",
                    Some("en") => "English",
                    Some("pt") => "Portuguese",
                    Some("fr") => "French",
                    Some("de") => "German",
                    Some("it") => "Italian",
                    _ => return v.to_string(),
                };
                name.to_string()
            }),
            Task::RoundGap => edit_tags(&mut lines, &["GAP"], |v| match parse_f(v) {
                Some(g) if g.fract() != 0.0 || v.contains([',', '.']) => format!("{}", g.round() as i64),
                _ => v.to_string(),
            }),
            Task::Absolute => {
                if is_relative(&lines) && !has_tracks(&lines) {
                    let mut rel = 0i64;
                    for l in lines.iter_mut() {
                        if let Some(mut n) = parse_note(l) {
                            n.start += rel;
                            *l = fmt_note(&n);
                        } else if let Some(p) = parse_break(l) {
                            let (a, b) = (p.first().copied().unwrap_or(0), p.get(1).copied());
                            *l = format!("- {}", a + rel);
                            rel += b.unwrap_or(a);
                        }
                    }
                    lines.retain(|l| tag_of(l).map(|(k, _)| k != "RELATIVE").unwrap_or(true));
                }
            }
            Task::DoubleBpm => {
                if let Some(bpm) = get_tag(&lines, "BPM").and_then(|v| parse_f(&v)) {
                    let mut k = 1i64;
                    while bpm * (k as f64) < 200.0 && bpm > 0.0 && k < 16 {
                        k *= 2;
                    }
                    if k > 1 {
                        scale_beats(&mut lines, |b| b * k, |l| l * k);
                        let new = bpm * k as f64;
                        set_tag(&mut lines, "BPM", &fmt_num(new));
                    }
                }
            }
            Task::FirstBeatZero => {
                let first = lines.iter().filter_map(|l| parse_note(l)).map(|n| n.start).min();
                let bpm = get_tag(&lines, "BPM").and_then(|v| parse_f(&v)).filter(|b| *b > 0.0);
                let gap = get_tag(&lines, "GAP").and_then(|v| parse_f(&v)).unwrap_or(0.0);
                if let (Some(f), Some(bpm), false) = (first, bpm, is_relative(&lines)) {
                    if f != 0 {
                        scale_beats(&mut lines, |b| b - f, |l| l);
                        set_tag(&mut lines, "GAP", &fmt_num(gap + f as f64 * 60000.0 / (bpm * 4.0)));
                    }
                }
            }
            Task::Overlaps => {
                if !is_relative(&lines) {
                    let mut prev: Option<usize> = None;
                    for i in 0..lines.len() {
                        if lines[i].trim_start().starts_with('P') {
                            prev = None;
                            continue;
                        }
                        let Some(n) = parse_note(&lines[i]) else { continue };
                        if let Some(p) = prev {
                            if let Some(mut pn) = parse_note(&lines[p]) {
                                if pn.start + pn.len > n.start && n.start > pn.start {
                                    pn.len = n.start - pn.start;
                                    lines[p] = fmt_note(&pn);
                                }
                            }
                        }
                        prev = Some(i);
                    }
                }
            }
            Task::LineBreaks => {
                if !is_relative(&lines) {
                    for i in 0..lines.len() {
                        let Some(p) = parse_break(&lines[i]) else { continue };
                        let Some(&x) = p.first() else { continue };
                        let before = lines[..i].iter().rev().take_while(|l| !l.trim_start().starts_with('P')).find_map(|l| parse_note(l));
                        let after = lines[i + 1..].iter().take_while(|l| !l.trim_start().starts_with('P')).find_map(|l| parse_note(l));
                        if let (Some(a), Some(b)) = (before, after) {
                            let (e, s) = (a.start + a.len, b.start);
                            let want = if e <= s { x.clamp(e, s) } else { s };
                            if want != x {
                                lines[i] = format!("- {want}");
                            }
                        }
                    }
                }
            }
            Task::NormalizePitch => {
                let mut pitches: Vec<i64> = lines.iter().filter_map(|l| parse_note(l)).filter(|n| n.kind != 'F').map(|n| n.pitch).collect();
                if !pitches.is_empty() {
                    pitches.sort();
                    let median = pitches[pitches.len() / 2];
                    // only when the notes are clearly out of a voice's range (some files write
                    // them as MIDI numbers, 60 and up): whole octaves back to around 0
                    let shift = if !(-24..24).contains(&median) { -12 * ((median as f64) / 12.0).round() as i64 } else { 0 };
                    if shift != 0 {
                        for l in lines.iter_mut() {
                            if let Some(mut n) = parse_note(l) {
                                n.pitch += shift;
                                *l = fmt_note(&n);
                            }
                        }
                    }
                }
            }
            Task::EmptySyllables => {
                for l in lines.iter_mut() {
                    if let Some(mut n) = parse_note(l) {
                        if n.text.trim().is_empty() {
                            n.text = "~".into();
                            *l = fmt_note(&n);
                        }
                    }
                }
            }
            Task::FromAudioTags => {
                let audio = get_tag(&lines, "AUDIO").filter(|v| !v.is_empty()).or_else(|| get_tag(&lines, "MP3")).unwrap_or_default();
                if !audio.is_empty() {
                    let found = audio_tags(&dir.join(&audio));
                    for (key, value) in found {
                        if get_tag(&lines, key).map(|v| v.is_empty()).unwrap_or(true) && !value.trim().is_empty() {
                            set_tag(&mut lines, key, value.trim());
                        }
                    }
                }
            }
            Task::TitleVideo | Task::TitleKaraoke => {
                let (tag, mark) = if task == Task::TitleVideo { ("VIDEO", "[VIDEO]") } else { ("INSTRUMENTAL", "[KARAOKE]") };
                let there = get_tag(&lines, tag).map(|v| !v.is_empty() && dir.join(&v).is_file()).unwrap_or(false);
                if there {
                    edit_tags(&mut lines, &["TITLE"], |v| if v.to_uppercase().contains(mark) { v.to_string() } else { format!("{v} {mark}") });
                }
            }
            Task::PlaceholderNames => {
                let base = crate::project::base_name(&get_tag(&lines, "ARTIST").unwrap_or_default(), &get_tag(&lines, "TITLE").unwrap_or_default());
                for (tag, name) in [("COVER", format!("{base} [CO].jpg")), ("BACKGROUND", format!("{base} [BG].jpg"))] {
                    if get_tag(&lines, tag).map(|v| v.is_empty()).unwrap_or(true) {
                        set_tag(&mut lines, tag, &name);
                    }
                }
            }
            Task::Version => {
                if get_tag(&lines, "VERSION").is_none() && !is_relative(&lines) {
                    if let Some(mp3) = get_tag(&lines, "MP3").filter(|v| !v.is_empty()) {
                        if get_tag(&lines, "AUDIO").map(|v| v.is_empty()).unwrap_or(true) {
                            set_tag(&mut lines, "AUDIO", &mp3);
                        }
                    }
                    lines.insert(0, "#VERSION:1.0.0".to_string());
                }
            }
            Task::DashHolds => {
                for l in lines.iter_mut() {
                    if let Some(mut n) = parse_note(l) {
                        if n.text.trim() == "-" {
                            n.text = n.text.replace('-', "~");
                            *l = fmt_note(&n);
                        }
                    }
                }
            }
            Task::Crlf => {
                let lf_only = text.split('\n').count() > 1 && text.split('\n').take(text.split('\n').count() - 1).any(|l| !l.ends_with('\r'));
                if lf_only {
                    changed = true;
                }
            }
            Task::Backups | Task::LowerExt | Task::SuggestedCover => {}
        }
        if changed || lines != before {
            done.push(task);
        }
    }
    (lines, done)
}

/// Set (or add) a header tag in the lines of a .txt.
pub(crate) fn set_tag(lines: &mut Vec<String>, key: &str, value: &str) {
    let h = header_len(lines);
    let line = format!("#{key}:{value}");
    if let Some(i) = (0..h).find(|&i| tag_of(&lines[i]).map(|(k, _)| k == key).unwrap_or(false)) {
        lines[i] = line;
    } else {
        let at = lines[..h].iter().rposition(|l| l.starts_with('#')).map(|i| i + 1).unwrap_or(0);
        lines.insert(at, line);
    }
}

/// Everything ticked in the tasks panel.
#[derive(Clone, Default)]
pub(crate) struct Jobs {
    pub tasks: Vec<Task>,
    pub link: bool,
    pub rename: bool,
    /// tags to set (language, genre…)
    pub data: Vec<(String, String)>,
    pub data_only_empty: bool,
    /// see manager::SCHEMES
    pub scheme: usize,
    pub video: bool,
}

impl Jobs {
    pub(crate) fn is_empty(&self) -> bool {
        self.tasks.is_empty() && !self.link && !self.rename && self.data.is_empty()
    }
}

/// Files to rename (from, to) and the .txt's new path.
type CaseMoves = (Vec<(std::path::PathBuf, std::path::PathBuf)>, Option<std::path::PathBuf>);

/// File names in the tags as they really are in the folder (capitals included), and with
/// `lower` every extension in small letters: the files the tags name, the .txt and, when the
/// song has the folder to itself (`alone`), every other file in it too. In a shared folder
/// the files stay as they are (another song may name them). None when there is nothing to do.
pub(crate) fn case_fix(lines: &mut Vec<String>, txt: &Path, lower: bool, alone: bool) -> Option<CaseMoves> {
    let dir = txt.parent()?;
    let files: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().filter(|f| f.path().is_file()).map(|f| f.file_name().to_string_lossy().to_string()).collect();
    let mut changed = false;
    let mut moves: Vec<(std::path::PathBuf, std::path::PathBuf)> = vec![];
    let lower_name = |name: &str| match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}.{}", ext.to_lowercase()),
        _ => name.to_string(),
    };
    for key in ["MP3", "AUDIO", "VIDEO", "COVER", "BACKGROUND", "VOCALS", "INSTRUMENTAL"] {
        let Some(v) = get_tag(lines, key) else { continue };
        if v.is_empty() || v.contains(['/', '\\']) {
            continue;
        }
        let Some(real) = super::manager::real_name(&files, &v) else { continue };
        let mut target = real.clone();
        if lower && alone {
            let want = lower_name(real);
            let from = dir.join(real);
            if want != *real {
                if moves.iter().any(|m| m.0 == from) {
                    target = want;
                } else if !files.contains(&want) {
                    moves.push((from, dir.join(&want)));
                    target = want;
                }
            }
        }
        if target != v {
            set_tag(lines, key, &target);
            changed = true;
        }
    }
    let mut new_txt = None;
    if lower {
        let name = txt.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let want = lower_name(&name);
        if want != name && !files.contains(&want) {
            let to = dir.join(&want);
            moves.push((txt.to_path_buf(), to.clone()));
            new_txt = Some(to);
        }
    }
    if lower && alone {
        // the rest of the folder: pictures, videos, extra audio… that no tag names
        let txt_name = txt.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        for f in &files {
            let from = dir.join(f);
            let want = lower_name(f);
            if *f == txt_name || want == *f || moves.iter().any(|m| m.0 == from) || files.contains(&want) {
                continue;
            }
            moves.push((from, dir.join(want)));
        }
    }
    (changed || !moves.is_empty()).then_some((moves, new_txt))
}

/// What the ticked tasks would do to a song, all in one change (None: nothing): first the
/// text, then the files linked and the data, and last the names, so the renaming already
/// sees the files just linked and the artist or title just fixed.
pub(crate) fn plan_all(row: &Row, root: &Path, jobs: &Jobs) -> Option<Change> {
    let e = &row.e;
    let dir = e.txt.parent()?;
    let (text, _) = crate::textenc::read(&e.txt).ok()?;
    let orig: Vec<String> = text.lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
    let (mut lines, done) = run_tasks(&text, e.old_encoding, dir, &jobs.tasks);
    let mut names: Vec<String> = done.iter().map(|t| t.name().to_string()).collect();
    if jobs.link {
        if let Some(c) = super::manager::plan_links(e) {
            for (k, v) in &c.tags {
                set_tag(&mut lines, k, v);
            }
            names.push(t("Enlazar archivos sueltos").to_string());
        }
    }
    if !jobs.data.is_empty() {
        let before = lines.clone();
        for (k, v) in &jobs.data {
            if !jobs.data_only_empty || get_tag(&lines, k).map(|x| x.is_empty()).unwrap_or(true) {
                set_tag(&mut lines, k, v);
            }
        }
        if lines != before {
            names.push(t("Cambiar datos").to_string());
        }
    }
    if jobs.tasks.contains(&Task::SuggestedCover) {
        let files = super::manager::folder_files(e);
        let has = get_tag(&lines, "COVER").filter(|c| !c.is_empty()).is_some_and(|c| super::manager::real_name(&files, &c).is_some());
        if !has {
            let mut now = e.clone();
            now.cover = String::new();
            if let Some(h) = super::manager::cover_candidate(&now, &files) {
                set_tag(&mut lines, "COVER", &h);
                names.push(Task::SuggestedCover.name().to_string());
            }
        }
    }
    // capitals: first the tags as the files are; the extensions after the new names (if any)
    let mut case_moves = None;
    if jobs.tasks.contains(&Task::LowerExt) {
        let first = case_fix(&mut lines, &e.txt, !jobs.rename, row.alone);
        if first.is_some() {
            names.push(Task::LowerExt.name().to_string());
        }
        case_moves = first;
    }
    let mut change = Change { txt: e.txt.clone(), ..Default::default() };
    if jobs.rename {
        let h = header_len(&lines);
        let header: Vec<(String, String)> = lines[..h].iter().filter_map(|l| tag_of(l).map(|(k, v)| (k, v.trim().to_string()))).collect();
        let get = |key: &str| header.iter().find(|x| x.0 == key).map(|x| x.1.clone()).unwrap_or_default();
        let (artist, title) = (get("ARTIST"), get("TITLE"));
        let sub = match jobs.scheme {
            1 => Some(artist.clone()),
            2 => Some(get("GENRE")),
            3 => Some(get("EDITION")),
            4 => Some(get("LANGUAGE")),
            5 => Some(get("YEAR")),
            _ => None,
        }
        .map(|s| if s.trim().is_empty() { t("Otros").to_string() } else { s });
        let scheme = super::manager::Scheme { sub, video: jobs.video };
        if let Some(c) = super::manager::plan_rename_from(&e.txt, row.alone, root, &artist, &title, header, &scheme) {
            for (k, v) in &c.tags {
                set_tag(&mut lines, k, v);
            }
            names.push(format!("{} «{}»", t("nombres"), crate::project::base_name(&artist, &title)));
            change.moves = c.moves;
            change.new_txt = c.new_txt;
            change.folder = c.folder;
        }
    }
    if jobs.tasks.contains(&Task::LowerExt) && change.moves.is_empty() && change.folder.is_none() {
        if jobs.rename {
            // no new names: the extensions in small letters now
            if let Some(m) = case_fix(&mut lines, &e.txt, true, row.alone) {
                if case_moves.is_none() {
                    names.push(Task::LowerExt.name().to_string());
                }
                case_moves = Some(m);
            }
        }
        if let Some((moves, new_txt)) = case_moves {
            change.moves = moves;
            change.new_txt = new_txt;
        }
    }
    let bak = e.txt.with_extension("txt.bak");
    if jobs.tasks.contains(&Task::Backups) && bak.is_file() {
        change.delete.push(bak);
        names.push(Task::Backups.name().to_string());
    }
    if names.is_empty() {
        return None;
    }
    if lines != orig || done.contains(&Task::Utf8) || done.contains(&Task::Crlf) {
        let crlf = jobs.tasks.contains(&Task::Crlf) || text.contains("\r\n");
        let nl = if crlf { "\r\n" } else { "\n" };
        let mut s = lines.join(nl);
        s.push_str(nl);
        change.content = Some(s);
    }
    change.what = format!("{} — {}: {}", e.artist, e.title, names.join(" · "));
    Some(change)
}

impl App {
    fn task_box(&mut self, ui: &mut egui::Ui, task: Task) {
        let k = TASKS.iter().position(|x| *x == task).unwrap_or(0);
        ui.checkbox(&mut self.manager.batch[k], task.name()).on_hover_text(task.hint());
    }

    /// The tasks panel: what can be done to the picked songs, in groups, and one button.
    pub(super) fn manager_tasks_ui(&mut self, ui: &mut egui::Ui) {
        let dim = self.th.dim;
        let n = self.manager.picked.len();
        let accent = self.th.accent;
        let group = |ui: &mut egui::Ui, title: &str| {
            ui.add_space(6.0);
            egui::Frame::default().fill(ui.visuals().faint_bg_color).inner_margin(egui::Margin::symmetric(6, 3)).corner_radius(3.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).strong().color(accent));
            });
        };
        ui.label(RichText::new(t("Marca canciones en la tabla, elige tareas y pulsa «Ejecutar»: antes de cambiar nada verás la lista de cambios. Cada .txt cambiado guarda una copia (.txt.bak) la primera vez.")).small().color(dim));
        self.presets_ui(ui);
        let bottom = 70.0;
        egui::ScrollArea::vertical().max_height((ui.available_height() - bottom).max(120.0)).auto_shrink([false, false]).show(ui, |ui| {
            group(ui, t("📁 Archivos"));
            ui.checkbox(&mut self.manager.link, t("Enlazar archivos sueltos")).on_hover_text(t("Pone en el .txt el audio, el vídeo, la portada o el fondo que están en la carpeta pero el .txt no nombra (o nombra mal)"));
            self.task_box(ui, Task::DeadTags);
            self.task_box(ui, Task::PlaceholderNames);
            self.task_box(ui, Task::LowerExt);
            self.task_box(ui, Task::SuggestedCover);
            self.task_box(ui, Task::Backups);
            group(ui, t("🏷 Etiquetas"));
            for task in [Task::Utf8, Task::Crlf, Task::Version, Task::TidyTags, Task::UnknownTags, Task::FromAudioTags, Task::NameCaps, Task::TitleCase, Task::Apostrophes, Task::TitleBrackets, Task::TitleVideo, Task::TitleKaraoke, Task::LangEnglish, Task::Language, Task::RoundGap, Task::Medley] {
                self.task_box(ui, task);
            }
            ui.checkbox(&mut self.manager.use_data, t("Cambiar datos")).on_hover_text(t("Solo cambia lo que hayas escrito; lo que se deja vacío queda igual. Se guarda una copia (.txt.bak) la primera vez."));
            if self.manager.use_data {
                let labels = [t("Idioma"), t("Género"), t("Edición"), t("Año"), t("Autor")];
                // the same order as manager::FIELDS
                let fields = [2, 4, 3, 5, 6];
                let options: Vec<Vec<String>> = fields.iter().map(|&f| super::manager::values_of(self.manager.rows.iter().map(|r| &r.e), f)).collect();
                egui::Grid::new("manager_data").num_columns(2).spacing([8.0, 3.0]).show(ui, |ui| {
                    for (k, l) in labels.iter().enumerate() {
                        ui.label(RichText::new(*l).small());
                        super::manager::text_with_choices(ui, &format!("data_choices_{k}"), &mut self.manager.edit[k], &options[k], 150.0, t("igual"));
                        ui.end_row();
                    }
                });
                ui.checkbox(&mut self.manager.data_only_empty, t("Solo donde esté vacío"));
            }
            group(ui, t("🎤 Letra y notas"));
            for task in [Task::LineCaps, Task::Spaces, Task::DashHolds, Task::EmptySyllables, Task::Overlaps, Task::LineBreaks, Task::NormalizePitch, Task::Absolute, Task::DoubleBpm, Task::FirstBeatZero] {
                self.task_box(ui, task);
            }
            group(ui, t("✏ Nombres"));
            ui.checkbox(&mut self.manager.rename, t("Carpeta y archivos como «Artista - Título»")).on_hover_text(t("Renombra la carpeta y los archivos de cada canción como hace UltraStar (la portada con [CO], el fondo con [BG]) y corrige el .txt. Las carpetas con varias canciones se dejan como están."));
            if self.manager.rename {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    let cur = super::manager::scheme_name(self.manager.rename_scheme);
                    egui::ComboBox::from_id_salt("manager_scheme").selected_text(cur).width(240.0).show_ui(ui, |ui| {
                        for i in 0..super::manager::SCHEMES {
                            ui.selectable_value(&mut self.manager.rename_scheme, i, super::manager::scheme_name(i));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.checkbox(&mut self.manager.rename_video, t("Añadir « [VIDEO]» a la carpeta si tiene vídeo"));
                });
            }
        });
        let jobs = self.manager_jobs();
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let go = egui::Button::new(RichText::new(tf("▶ Ejecutar tareas ({} canciones)", &[n.to_string()])).strong().size(15.0)).fill(if !jobs.is_empty() && n > 0 { accent } else { ui.visuals().widgets.inactive.bg_fill });
            if ui.add_enabled(!jobs.is_empty() && n > 0, go).clicked() {
                let root = self.manager.root.clone().unwrap_or_default();
                let changes: Vec<Change> = self.manager_picked_rows().iter().filter_map(|r| plan_all(r, &root, &jobs)).collect();
                let skipped = n - changes.len();
                self.manager.pending = Some((t("🔧 Tareas en lote").to_string(), changes, skipped));
            }
            if !jobs.is_empty() && ui.small_button(t("Quitar todas")).clicked() {
                self.manager.batch = Default::default();
                self.manager.link = false;
                self.manager.rename = false;
                self.manager.use_data = false;
            }
        });
        if n == 0 {
            ui.label(RichText::new(t("Primero marca canciones en la tabla.")).small().color(dim));
        }
    }

    fn manager_jobs(&self) -> Jobs {
        let m = &self.manager;
        let keys = ["LANGUAGE", "GENRE", "EDITION", "YEAR", "CREATOR"];
        let data = if m.use_data { keys.iter().zip(&m.edit).filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.to_string(), v.trim().to_string())).collect() } else { vec![] };
        Jobs { tasks: TASKS.iter().zip(m.batch).filter(|x| x.1).map(|x| *x.0).collect(), link: m.link, rename: m.rename, data, data_only_empty: m.data_only_empty, scheme: m.rename_scheme, video: m.rename_video }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_tasks_fix_only_what_they_should() {
        let dir = std::env::temp_dir();
        let text = "#TITLE:  luna de gijón \n#ARTIST:los   faros\n#VIDEO:\n#COVER:no-existe.jpg\n#BPM:300\n#GAP:0\n\n: 0 4 0 ho\n: 4 4 0 la \n: 8 4 0 mar\n- 14\n: 16 4 0 ven \n* 20 4 0 ~ \n: 24 4 0 ya\nE\n";
        let all: Vec<Task> = vec![Task::TidyTags, Task::NameCaps, Task::LineCaps, Task::Spaces, Task::DeadTags];
        let (lines, done) = run_tasks(text, false, &dir, &all);
        assert_eq!(done, all);
        assert_eq!(
            lines,
            ["#TITLE:Luna de gijón", "#ARTIST:Los faros", "#BPM:300", "#GAP:0", ": 0 4 0 Ho", ": 4 4 0 la", ": 8 4 0  mar", "- 14", ": 16 4 0 Ven", "* 20 4 0  ~", ": 24 4 0  ya", "E"]
        );
        // a second time there is nothing left to do
        assert!(run_tasks(&(lines.join("\n") + "\n"), false, &dir, &all).1.is_empty());
    }

    #[test]
    fn several_tasks_at_once_link_then_rename() {
        let root = std::env::temp_dir().join(format!("ust-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("x");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "#TITLE:mango\n#ARTIST:selva  azul\n#MP3:a.mp3\n#BPM:300\n#GAP:0\n: 0 4 0 hola\nE\n").unwrap();
        std::fs::write(dir.join("a.mp3"), "a").unwrap();
        std::fs::write(dir.join("clip.mp4"), "v").unwrap();
        let rows = super::super::manager::load_rows(&root);
        let jobs = Jobs { tasks: vec![Task::NameCaps], link: true, rename: true, data: vec![("YEAR".into(), "2020".into())], ..Default::default() };
        let c = plan_all(&rows[0], &root, &jobs).unwrap();
        super::super::manager::apply_change(&c).unwrap();
        let nd = root.join("Selva azul - Mango");
        for f in ["Selva azul - Mango.txt", "Selva azul - Mango.mp3", "Selva azul - Mango.mp4"] {
            assert!(nd.join(f).is_file(), "{f}");
        }
        let text = std::fs::read_to_string(nd.join("Selva azul - Mango.txt")).unwrap();
        for l in ["#TITLE:Mango", "#ARTIST:Selva azul", "#MP3:Selva azul - Mango.mp3", "#VIDEO:Selva azul - Mango.mp4", "#YEAR:2020"] {
            assert!(text.lines().any(|x| x == l), "{l} in {text}");
        }
        let rows = super::super::manager::load_rows(&root);
        assert!(plan_all(&rows[0], &root, &jobs).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn capitals_in_file_names_and_the_suggested_cover() {
        let root = std::env::temp_dir().join(format!("ust-case-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("x");
        std::fs::create_dir_all(&dir).unwrap();
        // the .txt says «a.mp3» but the file is «A.MP3»; the cover isn't named anywhere
        std::fs::write(dir.join("a.txt"), "#TITLE:Mango\n#ARTIST:Selva Azul\n#MP3:a.mp3\n#BPM:300\n#GAP:0\n: 0 4 0 hola\nE\n").unwrap();
        std::fs::write(dir.join("A.MP3"), "a").unwrap();
        std::fs::write(dir.join("Folder.JPG"), "c").unwrap();
        // files no tag names get small letters too (the song has the folder to itself)
        std::fs::write(dir.join("Clip.AVI"), "v").unwrap();
        let rows = super::super::manager::load_rows(&root);
        assert_eq!(rows[0].cover_hint.as_deref(), Some("Folder.JPG"));
        assert!(rows[0].probs.iter().any(|p| p.contains("Folder.JPG")), "{:?}", rows[0].probs);
        assert!(rows[0].probs.iter().any(|p| p.contains("A.MP3")), "{:?}", rows[0].probs);
        let jobs = Jobs { tasks: vec![Task::LowerExt, Task::SuggestedCover], ..Default::default() };
        let c = plan_all(&rows[0], &root, &jobs).unwrap();
        super::super::manager::apply_change(&c).unwrap();
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name().to_string_lossy().to_string()).collect();
        for f in ["A.mp3", "Folder.jpg", "a.txt", "Clip.avi"] {
            assert!(names.contains(&f.to_string()), "{f} in {names:?}");
        }
        let text = std::fs::read_to_string(dir.join("a.txt")).unwrap();
        for l in ["#MP3:A.mp3", "#COVER:Folder.jpg"] {
            assert!(text.lines().any(|x| x == l), "{l} in {text}");
        }
        let rows = super::super::manager::load_rows(&root);
        assert!(rows[0].cover_hint.is_none());
        assert!(plan_all(&rows[0], &root, &jobs).is_none());
        // with new names too: «Selva Azul - Mango.mp3»
        std::fs::write(dir.join("a.txt"), "#TITLE:Mango\n#ARTIST:Selva Azul\n#MP3:a.mp3\n#BPM:300\n#GAP:0\n: 0 4 0 hola\nE\n").unwrap();
        std::fs::rename(dir.join("A.mp3"), dir.join("A.MP3")).unwrap();
        let rows = super::super::manager::load_rows(&root);
        let jobs = Jobs { tasks: vec![Task::LowerExt], rename: true, ..Default::default() };
        let c = plan_all(&rows[0], &root, &jobs).unwrap();
        super::super::manager::apply_change(&c).unwrap();
        let nd = root.join("Selva Azul - Mango");
        assert!(nd.join("Selva Azul - Mango.mp3").is_file());
        let text = std::fs::read_to_string(nd.join("Selva Azul - Mango.txt")).unwrap();
        assert!(text.lines().any(|x| x == "#MP3:Selva Azul - Mango.mp3"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn renames_into_a_genre_folder_with_video_mark() {
        let root = std::env::temp_dir().join(format!("ust-scheme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("x");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "#TITLE:Mango\n#ARTIST:Selva Azul\n#GENRE:Latino\n#MP3:a.mp3\n#VIDEO:v.mp4\n#BPM:300\n#GAP:0\n: 0 4 0 hola\nE\n").unwrap();
        std::fs::write(dir.join("a.mp3"), "a").unwrap();
        std::fs::write(dir.join("v.mp4"), "v").unwrap();
        let rows = super::super::manager::load_rows(&root);
        assert_eq!(rows[0].named, Some(false));
        let jobs = Jobs { rename: true, scheme: 2, video: true, ..Default::default() };
        let c = plan_all(&rows[0], &root, &jobs).unwrap();
        super::super::manager::apply_change(&c).unwrap();
        let nd = root.join("Latino").join("Selva Azul - Mango [VIDEO]");
        assert!(nd.join("Selva Azul - Mango.txt").is_file());
        assert!(nd.join("Selva Azul - Mango.mp4").is_file());
        let rows = super::super::manager::load_rows(&root);
        assert_eq!(rows[0].named, Some(true));
        assert!(plan_all(&rows[0], &root, &jobs).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// when each note sounds, in seconds (to check a task keeps the song the same)
    fn times(lines: &[String]) -> Vec<(i64, i64, i32)> {
        let song = crate::song::Song::from_txt(&lines.join("\n")).unwrap();
        song.notes.iter().map(|n| ((song.beat_to_sec(n.start as f64) * 1000.0).round() as i64, (song.beat_to_sec(n.end() as f64) * 1000.0).round() as i64, n.pitch % 12)).collect()
    }

    #[test]
    fn more_batch_tasks_keep_the_song_sounding_the_same() {
        let dir = std::env::temp_dir();
        let run = |text: &str, task: Task| {
            let (l, done) = run_tasks(text, false, &dir, &[task]);
            assert_eq!(done, [task], "{task:?}");
            l
        };
        let lines_of = |s: &str| s.lines().map(str::to_string).collect::<Vec<String>>();
        let text = "#TITLE:mamma mia [VIDEO]\n#ARTIST:ab´ba\n#LANGUAGE:Español\n#RAROTAG:x\n#BPM:150\n#GAP:1000,4\n: 10 4 14 Ho\n: 12 6 14 la\n: 20 4 16 \n- 23\n: 30 4 17 ma´ma\nE\n";
        let l = run(text, Task::UnknownTags);
        assert!(!l.iter().any(|x| x.starts_with("#RAROTAG")));
        assert!(run(text, Task::TitleCase).contains(&"#TITLE:Mamma Mia [VIDEO]".to_string()));
        let l = run(text, Task::Apostrophes);
        assert!(l.contains(&"#ARTIST:ab'ba".to_string()) && l.contains(&": 30 4 17 ma'ma".to_string()));
        assert!(run(text, Task::TitleBrackets).contains(&"#TITLE:mamma mia".to_string()));
        assert!(run(text, Task::LangEnglish).contains(&"#LANGUAGE:Spanish".to_string()));
        assert!(run(text, Task::RoundGap).contains(&"#GAP:1000".to_string()));
        assert!(run(text, Task::Overlaps).contains(&": 10 2 14 Ho".to_string()));
        assert!(run(text, Task::EmptySyllables).contains(&": 20 4 16 ~".to_string()));
        assert!(run_tasks(text, false, &dir, &[Task::NormalizePitch]).1.is_empty());
        let l = run(&text.replace(" 14 ", " 74 ").replace(" 16 ", " 76 ").replace(" 17 ", " 77 "), Task::NormalizePitch);
        assert!(l.contains(&": 10 4 2 Ho".to_string()), "{l:?}");
        // the phrase break goes between the notes
        let l = run("#TITLE:a\n#ARTIST:b\n#BPM:300\n#GAP:0\n: 0 8 0 a\n- 4\n: 20 4 0 b\nE\n", Task::LineBreaks);
        assert!(l.contains(&"- 8".to_string()));
        // (the last one of a singer isn't compared with the first note of the other)
        let duet = "#TITLE:a\n#ARTIST:b\n#BPM:300\n#GAP:0\nP1\n: 100 8 0 a\n- 120\nP2\n: 0 4 0 b\nE\n";
        assert!(run_tasks(duet, false, &dir, &[Task::LineBreaks]).1.is_empty());
        // these move the notes but they must sound exactly the same
        let before = times(&lines_of(text));
        let l = run(text, Task::DoubleBpm);
        assert!(l.contains(&"#BPM:300".to_string()) && l.contains(&": 20 8 14 Ho".to_string()), "{l:?}");
        assert_eq!(times(&l), before);
        let l = run(text, Task::FirstBeatZero);
        assert!(l.contains(&": 0 4 14 Ho".to_string()) && l.contains(&"- 13".to_string()), "{l:?}");
        assert_eq!(times(&l), before);
        let rel = "#TITLE:a\n#ARTIST:b\n#BPM:300\n#GAP:0\n#RELATIVE:yes\n: 0 4 0 a\n: 6 4 0 b\n- 12 16\n: 0 4 0 c\n: 8 4 0 d\n- 14 20\n: 2 4 0 e\nE\n";
        let before = times(&lines_of(rel));
        let l = run(rel, Task::Absolute);
        assert!(!l.iter().any(|x| x.starts_with("#RELATIVE")));
        assert!(l.contains(&": 24 4 0 d".to_string()) && l.contains(&": 38 4 0 e".to_string()), "{l:?}");
        assert_eq!(times(&l), before);
    }

    #[test]
    fn guesses_the_language_and_the_chorus() {
        let es: Vec<String> = "yo no sé qué me pasa contigo pero el corazón se me va por la ventana y la luna es para ti".split(' ').map(str::to_string).collect();
        assert_eq!(guess_language(&es), Some("Spanish"));
        let en: Vec<String> = "i don't know what you do to me but my heart is on the floor and the night is all we have baby".split(' ').map(str::to_string).collect();
        assert_eq!(guess_language(&en), Some("English"));
        // verse, chorus (two phrases), verse, chorus again
        let mut txt = String::from("#TITLE:x\n#ARTIST:y\n#BPM:120\n#GAP:0\n");
        let phrases = ["por la mañana voy", "camino del mar", "ven conmigo esta noche", "baila sin parar", "otra vez la calle", "llena de color", "ven conmigo esta noche", "baila sin parar"];
        for (k, p) in phrases.iter().enumerate() {
            let b = k as i32 * 40;
            for (j, w) in p.split(' ').enumerate() {
                txt.push_str(&format!(": {} 6 0 {}{w}\n", b + j as i32 * 8, if j > 0 { " " } else { "" }));
            }
            txt.push_str(&format!("- {}\n", b + 38));
        }
        txt.push_str("E\n");
        let song = crate::song::Song::from_txt(&txt).unwrap();
        let (a, _) = find_chorus(&song).unwrap();
        assert_eq!(a, 80);
        let (lines, done) = run_tasks(&txt, false, &std::env::temp_dir(), &[Task::Medley]);
        assert_eq!(done, [Task::Medley]);
        assert!(lines.iter().any(|l| l == "#MEDLEYSTARTBEAT:80"));
    }
}
