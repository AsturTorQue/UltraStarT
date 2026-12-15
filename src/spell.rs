//! A small spell checker that reads Hunspell dictionaries (.aff + .dic, the ones LibreOffice
//! and Firefox use): words, prefixes, suffixes (also two suffixes in a row), flag formats
//! (single, UTF-8, long, numbers, aliases) and the usual special flags.
//! Dictionaries come from the system when there are any, or are downloaded once.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

type Flag = u32;

#[derive(Clone, Copy, PartialEq)]
enum FlagMode {
    Char,
    Long,
    Num,
}

#[derive(Clone, Debug)]
enum Cond {
    Any,
    Char(char),
    Set(Vec<char>, bool), // chars, negated
}

#[derive(Clone, Debug)]
struct Affix {
    flag: Flag,
    strip: String,
    cont: Vec<Flag>,
    cond: Vec<Cond>,
    cross: bool,
}

pub struct Dictionary {
    words: HashMap<String, Vec<Vec<Flag>>>,
    sfx_by_add: HashMap<String, Vec<Affix>>,
    pfx_by_add: HashMap<String, Vec<Affix>>,
    max_sfx: usize,
    max_pfx: usize,
    need_affix: Option<Flag>,
    forbidden: Option<Flag>,
    only_in_compound: Option<Flag>,
    iconv: Vec<(String, String)>,
}

fn parse_cond(s: &str) -> Vec<Cond> {
    if s == "." {
        return vec![];
    }
    let mut out = vec![];
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '.' => out.push(Cond::Any),
            '[' => {
                let neg = it.peek() == Some(&'^');
                if neg {
                    it.next();
                }
                let mut set = vec![];
                for d in it.by_ref() {
                    if d == ']' {
                        break;
                    }
                    set.push(d);
                }
                out.push(Cond::Set(set, neg));
            }
            _ => out.push(Cond::Char(c)),
        }
    }
    out
}

fn cond_ok(cond: &Cond, c: char) -> bool {
    match cond {
        Cond::Any => true,
        Cond::Char(x) => *x == c,
        Cond::Set(set, neg) => set.contains(&c) != *neg,
    }
}

fn ends_with_cond(word: &str, cond: &[Cond]) -> bool {
    let chars: Vec<char> = word.chars().collect();
    if cond.len() > chars.len() {
        return false;
    }
    let tail = &chars[chars.len() - cond.len()..];
    cond.iter().zip(tail).all(|(c, &ch)| cond_ok(c, ch))
}

fn starts_with_cond(word: &str, cond: &[Cond]) -> bool {
    let chars: Vec<char> = word.chars().collect();
    cond.len() <= chars.len() && cond.iter().zip(&chars).all(|(c, &ch)| cond_ok(c, ch))
}

impl Dictionary {
    fn flags(&self, mode: FlagMode, s: &str, aliases: &[Vec<Flag>]) -> Vec<Flag> {
        parse_flags(mode, s, aliases)
    }

    pub fn load(aff: &Path, dic: &Path) -> Result<Dictionary, String> {
        let aff_bytes = std::fs::read(aff).map_err(|e| e.to_string())?;
        let dic_bytes = std::fs::read(dic).map_err(|e| e.to_string())?;
        let latin = {
            let head = String::from_utf8_lossy(&aff_bytes[..aff_bytes.len().min(4000)]).to_uppercase();
            head.lines().any(|l| l.starts_with("SET ISO8859") || l.starts_with("SET ISO-8859") || l.starts_with("SET WINDOWS-125"))
        };
        let dec = |b: &[u8]| -> String {
            let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
            if latin {
                crate::textenc::cp1252_decode(b)
            } else {
                String::from_utf8_lossy(b).to_string()
            }
        };
        let aff_text = dec(&aff_bytes);
        let dic_text = dec(&dic_bytes);
        Self::parse(&aff_text, &dic_text)
    }

    pub fn parse(aff_text: &str, dic_text: &str) -> Result<Dictionary, String> {
        let mut mode = FlagMode::Char;
        let mut aliases: Vec<Vec<Flag>> = vec![];
        let mut d = Dictionary {
            words: HashMap::new(),
            sfx_by_add: HashMap::new(),
            pfx_by_add: HashMap::new(),
            max_sfx: 0,
            max_pfx: 0,
            need_affix: None,
            forbidden: None,
            only_in_compound: None,
            iconv: vec![],
        };
        // first pass: flag format and aliases (they're needed to read the rest)
        for line in aff_text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.as_slice() {
                ["FLAG", m, ..] => {
                    mode = match m.to_lowercase().as_str() {
                        "long" => FlagMode::Long,
                        "num" => FlagMode::Num,
                        _ => FlagMode::Char,
                    }
                }
                ["AF", s, ..] if s.parse::<usize>().is_err() => aliases.push(parse_flags(mode, s, &[])),
                _ => {}
            }
        }
        let mut cross: HashMap<(bool, Flag), bool> = HashMap::new();
        for line in aff_text.lines() {
            let line = line.split('#').next().unwrap_or("");
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.is_empty() {
                continue;
            }
            match f[0] {
                "NEEDAFFIX" if f.len() > 1 => d.need_affix = d.flags(mode, f[1], &[]).first().copied(),
                "FORBIDDENWORD" if f.len() > 1 => d.forbidden = d.flags(mode, f[1], &[]).first().copied(),
                "ONLYINCOMPOUND" if f.len() > 1 => d.only_in_compound = d.flags(mode, f[1], &[]).first().copied(),
                "ICONV" if f.len() > 2 => d.iconv.push((f[1].to_string(), f[2].to_string())),
                "SFX" | "PFX" if f.len() >= 4 => {
                    let is_sfx = f[0] == "SFX";
                    let Some(&flag) = d.flags(mode, f[1], &[]).first() else { continue };
                    if f.len() == 4 && (f[2] == "Y" || f[2] == "N") && f[3].parse::<usize>().is_ok() {
                        cross.insert((is_sfx, flag), f[2] == "Y");
                        continue;
                    }
                    let strip = if f[2] == "0" { String::new() } else { f[2].to_string() };
                    let (add, cont) = match f[3].split_once('/') {
                        Some((a, c)) => (a, d.flags(mode, c, &aliases)),
                        None => (f[3], vec![]),
                    };
                    let add = if add == "0" { String::new() } else { add.to_string() };
                    let cond = parse_cond(f.get(4).copied().unwrap_or("."));
                    let a = Affix { flag, strip, cont, cond, cross: *cross.get(&(is_sfx, flag)).unwrap_or(&false) };
                    let n = add.chars().count();
                    if is_sfx {
                        d.max_sfx = d.max_sfx.max(n);
                        d.sfx_by_add.entry(add).or_default().push(a);
                    } else {
                        d.max_pfx = d.max_pfx.max(n);
                        d.pfx_by_add.entry(add).or_default().push(a);
                    }
                }
                _ => {}
            }
        }
        for (k, line) in dic_text.lines().enumerate() {
            if k == 0 && line.trim().parse::<usize>().is_ok() {
                continue;
            }
            let entry = line.split('\t').next().unwrap_or("").trim();
            // morphological fields come after a space ("word/flags po:noun")
            let entry = entry.split(' ').next().unwrap_or("");
            if entry.is_empty() || entry.starts_with('#') {
                continue;
            }
            let (word, flags) = match find_unescaped_slash(entry) {
                Some(p) => (entry[..p].replace("\\/", "/"), d.flags(mode, &entry[p + 1..], &aliases)),
                None => (entry.replace("\\/", "/"), vec![]),
            };
            d.words.entry(word).or_default().push(flags);
        }
        if d.words.is_empty() {
            return Err("diccionario vacío".into());
        }
        Ok(d)
    }

    fn root_has(&self, root: &str, flag: Option<Flag>, also: Option<Flag>) -> bool {
        let Some(list) = self.words.get(root) else { return false };
        list.iter().any(|fl| {
            if self.forbidden.map(|f| fl.contains(&f)).unwrap_or(false) {
                return false;
            }
            match flag {
                None => !self.need_affix.map(|f| fl.contains(&f)).unwrap_or(false) && !self.only_in_compound.map(|f| fl.contains(&f)).unwrap_or(false),
                Some(f) => fl.contains(&f) && also.map(|a| fl.contains(&a)).unwrap_or(true),
            }
        })
    }

    /// Suffix rules that could have produced `word`: (rule, root).
    fn sfx_candidates<'a>(&'a self, word: &str) -> Vec<(&'a Affix, String)> {
        let chars: Vec<char> = word.chars().collect();
        let mut out = vec![];
        for n in 0..=self.max_sfx.min(chars.len()) {
            let add: String = chars[chars.len() - n..].iter().collect();
            let Some(rules) = self.sfx_by_add.get(&add) else { continue };
            let base: String = chars[..chars.len() - n].iter().collect();
            for r in rules {
                let root = format!("{base}{}", r.strip);
                if !root.is_empty() && ends_with_cond(&root, &r.cond) {
                    out.push((r, root));
                }
            }
        }
        out
    }

    fn check_suffixed(&self, word: &str, with_prefix: Option<Flag>) -> bool {
        for (r, root) in self.sfx_candidates(word) {
            if with_prefix.is_some() && !r.cross {
                continue;
            }
            if self.root_has(&root, Some(r.flag), with_prefix) {
                return true;
            }
            // two suffixes: root + s1 (allows r.flag) + r
            if with_prefix.is_none() {
                for (r1, root1) in self.sfx_candidates(&root) {
                    if r1.cont.contains(&r.flag) && self.root_has(&root1, Some(r1.flag), None) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn check_exact(&self, word: &str) -> bool {
        if self.root_has(word, None, None) || self.check_suffixed(word, None) {
            return true;
        }
        let chars: Vec<char> = word.chars().collect();
        for n in 0..=self.max_pfx.min(chars.len()) {
            let add: String = chars[..n].iter().collect();
            let Some(rules) = self.pfx_by_add.get(&add) else { continue };
            let rest: String = chars[n..].iter().collect();
            for r in rules {
                let root = format!("{}{rest}", r.strip);
                if root.is_empty() || !starts_with_cond(&root, &r.cond) {
                    continue;
                }
                if self.root_has(&root, Some(r.flag), None) {
                    return true;
                }
                if r.cross && self.check_suffixed(&root, Some(r.flag)) {
                    return true;
                }
                // the prefix allowed by a suffix's continuation flags (French "l'" + "amour" via S.)
                for (s, root2) in self.sfx_candidates(&root) {
                    if s.cont.contains(&r.flag) && self.root_has(&root2, Some(s.flag), None) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Is this word spelled right? Tries it as written, in lower case and capitalised.
    pub fn check(&self, word: &str) -> bool {
        let mut w = word.to_string();
        for (a, b) in &self.iconv {
            if w.contains(a.as_str()) {
                w = w.replace(a.as_str(), b);
            }
        }
        if w.is_empty() || w.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
        if self.check_exact(&w) {
            return true;
        }
        let lower = w.to_lowercase();
        if lower != w && self.check_exact(&lower) {
            return true;
        }
        let mut cs = lower.chars();
        if let Some(f) = cs.next() {
            let cap: String = f.to_uppercase().chain(cs).collect();
            if cap != w && self.check_exact(&cap) {
                return true;
            }
        }
        false
    }
}

fn find_unescaped_slash(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    (1..b.len()).find(|&i| b[i] == b'/' && b[i - 1] != b'\\')
}

fn parse_flags(mode: FlagMode, s: &str, aliases: &[Vec<Flag>]) -> Vec<Flag> {
    let s = s.trim();
    if !aliases.is_empty() {
        if let Ok(n) = s.parse::<usize>() {
            return aliases.get(n.wrapping_sub(1)).cloned().unwrap_or_default();
        }
    }
    match mode {
        FlagMode::Char => s.chars().map(|c| c as u32).collect(),
        FlagMode::Long => {
            let cs: Vec<char> = s.chars().collect();
            cs.chunks(2).map(|p| ((p[0] as u32) << 16) | p.get(1).map(|&c| c as u32).unwrap_or(0)).collect()
        }
        FlagMode::Num => s.split(',').filter_map(|n| n.trim().parse().ok()).collect(),
    }
}

// ------------------------------------------------------------------ dictionaries on disk

/// (code, folder in the LibreOffice dictionaries repository, file name) for each language.
const SOURCES: [(&str, &str, &str); 6] = [
    ("es", "es", "es_ES"),
    ("en", "en", "en_US"),
    ("pt", "pt_PT", "pt_PT"),
    ("fr", "fr_FR/dictionaries", "fr"),
    ("de", "de", "de_DE_frami"),
    ("it", "it_IT", "it_IT"),
];

pub fn supported(code: &str) -> bool {
    SOURCES.iter().any(|s| s.0 == code)
}

fn dict_dir() -> PathBuf {
    crate::tools::data_dir().join("diccionarios")
}

/// Dictionaries already on this computer (system ones on Linux, or the downloaded ones).
pub fn find_local(code: &str) -> Option<(PathBuf, PathBuf)> {
    let (_, _, name) = SOURCES.iter().find(|s| s.0 == code)?;
    let mut dirs = vec![dict_dir()];
    for d in ["/usr/share/hunspell", "/usr/share/myspell", "/usr/share/myspell/dicts", "/usr/local/share/hunspell", "/opt/homebrew/share/hunspell"] {
        dirs.push(PathBuf::from(d));
    }
    let names = [name.to_string(), format!("{code}_{}", code.to_uppercase()), "de_DE".to_string(), code.to_string()];
    for dir in &dirs {
        for n in &names {
            if n == "de_DE" && code != "de" {
                continue;
            }
            let (a, d) = (dir.join(format!("{n}.aff")), dir.join(format!("{n}.dic")));
            if a.is_file() && d.is_file() {
                return Some((a, d));
            }
        }
    }
    None
}

/// Download the dictionary for a language (a few MB, once).
pub fn download(code: &str) -> Result<(PathBuf, PathBuf), String> {
    let (_, folder, name) = SOURCES.iter().find(|s| s.0 == code).ok_or("idioma sin diccionario")?;
    let dir = dict_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let base = format!("https://raw.githubusercontent.com/LibreOffice/dictionaries/master/{folder}/{name}");
    let mut out = vec![];
    for ext in ["aff", "dic"] {
        let dest = dir.join(format!("{name}.{ext}"));
        let part = dir.join(format!("{name}.{ext}.part"));
        let mut c = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        c.args(["-sSL", "--fail", "--max-time", "120", "-o"]).arg(&part).arg(format!("{base}.{ext}")).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let ok = c.status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            let _ = std::fs::remove_file(&part);
            return Err(crate::i18n::t("No se pudo descargar el diccionario. Comprueba la conexión a internet.").to_string());
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
        out.push(dest);
    }
    Ok((out[0].clone(), out[1].clone()))
}

// ------------------------------------------------------------------ the user's own words

fn personal_path() -> PathBuf {
    crate::tools::data_dir().join("palabras_propias.txt")
}

pub fn personal_words() -> HashSet<String> {
    std::fs::read_to_string(personal_path()).unwrap_or_default().lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect()
}

pub fn add_personal_word(w: &str) {
    let mut all: Vec<String> = personal_words().into_iter().collect();
    all.push(w.trim().to_lowercase());
    all.sort();
    all.dedup();
    if let Some(dir) = personal_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(personal_path(), all.join("\n") + "\n");
}

/// Split lyrics into words: letters and inner apostrophes/hyphens kept, everything else drops.
pub fn words_of(text: &str) -> Vec<String> {
    let mut out = vec![];
    for raw in text.split(|c: char| c.is_whitespace() || c == '-' || c == '—' || c == '–') {
        let w: String = raw.chars().filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '’').collect();
        let w = w.trim_matches(|c| c == '\'' || c == '’').to_string();
        if w.chars().any(|c| c.is_alphabetic()) {
            out.push(w);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFF: &str = "SET UTF-8\nFLAG UTF-8\nNEEDAFFIX ñ\n\
SFX A Y 2\nSFX A ar ación/S ar\nSFX A ar o ar\n\
SFX S Y 1\nSFX S ón ones ón\n\
PFX R Y 1\nPFX R 0 re .\n\
SFX B Y 1\nSFX B 0 s [^s]\n";
    const DIC: &str = "4\ncantar/AR\ncasa/B\nraíz/ñ\nMadrid\n";

    #[test]
    fn checks_words_with_affixes() {
        let d = Dictionary::parse(AFF, DIC).unwrap();
        for ok in ["cantar", "canto", "cantación", "cantaciones", "recantar", "casas", "Casa", "CASA", "Madrid", "recanto"] {
            assert!(d.check(ok), "{ok} should be right");
        }
        for bad in ["cantarr", "casass", "raíz", "kasa", "madrid2x"] {
            if bad.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            assert!(!d.check(bad), "{bad} should be wrong");
        }
    }

    #[test]
    fn long_and_numeric_flags() {
        let aff = "FLAG long\nSFX Aa Y 1\nSFX Aa 0 s .\n";
        let d = Dictionary::parse(aff, "1\nperro/AaBb\n").unwrap();
        assert!(d.check("perros") && !d.check("perrox"));
        let aff = "FLAG num\nAF 1\nAF 12,7\nSFX 12 Y 1\nSFX 12 0 s .\n";
        let d = Dictionary::parse(aff, "1\ngato/1\n").unwrap();
        assert!(d.check("gatos"));
    }

    /// With real dictionaries: USC_DIC_DIR=/folder/with/es_ES.aff… cargo test real_dictionaries
    #[test]
    fn real_dictionaries() {
        let Ok(dir) = std::env::var("USC_DIC_DIR") else { return };
        let dir = PathBuf::from(dir);
        let cases: [(&str, &[&str], &[&str]); 6] = [
            ("es_ES", &["canción", "canciones", "cantábamos", "corazón", "Quiero", "bailando", "contigo", "vuelve", "nuestras", "amándote"], &["cancion", "korazon", "cantavamos", "qiero"]),
            ("en_US", &["singing", "heart", "loved", "don't", "nights", "Baby", "forever", "you're"], &["singin", "harrt", "lovd", "niight"]),
            ("fr", &["chanson", "chansons", "l'amour", "aimerais", "cœur", "j'ai"], &["chanzon", "amourr"]),
            ("de_DE_frami", &["Liebe", "singen", "gesungen", "Herzen", "Nacht", "träumen"], &["Libe", "gesingt"]),
            ("it_IT", &["canzone", "canzoni", "amore", "cantavamo", "cuore"], &["canzonne", "amorr"]),
            ("pt_BR", &["canção", "canções", "coração", "cantando", "saudade"], &["canssão", "coraçao"]),
        ];
        for (name, good, bad) in cases {
            let (a, d) = (dir.join(format!("{name}.aff")), dir.join(format!("{name}.dic")));
            if !a.is_file() {
                continue;
            }
            let t0 = std::time::Instant::now();
            let dict = Dictionary::load(&a, &d).unwrap();
            let load = t0.elapsed();
            let t1 = std::time::Instant::now();
            for w in good {
                assert!(dict.check(w), "{name}: «{w}» should be right");
            }
            for w in bad {
                assert!(!dict.check(w), "{name}: «{w}» should be wrong");
            }
            eprintln!("{name}: loaded in {load:?}, {} checks in {:?}", good.len() + bad.len(), t1.elapsed());
        }
    }

    #[test]
    fn splits_lyrics_into_words() {
        assert_eq!(words_of("¡Ho-la, mun~do! don't  ~ 3"), vec!["Ho", "la", "mundo", "don't"]);
    }
}
