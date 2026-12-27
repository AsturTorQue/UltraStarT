//! Japanese and Korean lyrics in Latin letters, so they can be sung by anyone (and read by
//! UltraStar's fonts): kana → Hepburn romaji, Hangul → Revised Romanization. Kana and Hangul are
//! done here; kanji need a dictionary (pykakasi, installed on request), which gives their kana.
//!
//! In «lines» mode the result is hyphenated by syllable (sa-ku-ra, sa-rang-hae), ready to be put
//! on the notes; in «note» mode each note's text is converted as it is.

/// Hiragana and katakana, Hangul syllables or kanji somewhere in the text.
pub fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| is_kana(c) || is_hangul(c) || is_kanji(c))
}

pub fn has_kanji(text: &str) -> bool {
    text.chars().any(is_kanji)
}

fn is_kana(c: char) -> bool {
    ('\u{3041}'..='\u{3096}').contains(&c) || ('\u{30A1}'..='\u{30FA}').contains(&c) || c == 'ー' || c == 'ゝ' || c == 'ヽ'
}

fn is_hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7A3}').contains(&c)
}

pub fn is_kanji(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c) || c == '々'
}

/// Katakana → hiragana (same sounds).
fn hira(c: char) -> char {
    if ('\u{30A1}'..='\u{30F6}').contains(&c) {
        char::from_u32(c as u32 - 0x60).unwrap_or(c)
    } else {
        c
    }
}

fn kana_base(c: char) -> Option<&'static str> {
    Some(match c {
        'あ' => "a", 'い' => "i", 'う' => "u", 'え' => "e", 'お' => "o",
        'か' => "ka", 'き' => "ki", 'く' => "ku", 'け' => "ke", 'こ' => "ko",
        'が' => "ga", 'ぎ' => "gi", 'ぐ' => "gu", 'げ' => "ge", 'ご' => "go",
        'さ' => "sa", 'し' => "shi", 'す' => "su", 'せ' => "se", 'そ' => "so",
        'ざ' => "za", 'じ' => "ji", 'ず' => "zu", 'ぜ' => "ze", 'ぞ' => "zo",
        'た' => "ta", 'ち' => "chi", 'つ' => "tsu", 'て' => "te", 'と' => "to",
        'だ' => "da", 'ぢ' => "ji", 'づ' => "zu", 'で' => "de", 'ど' => "do",
        'な' => "na", 'に' => "ni", 'ぬ' => "nu", 'ね' => "ne", 'の' => "no",
        'は' => "ha", 'ひ' => "hi", 'ふ' => "fu", 'へ' => "he", 'ほ' => "ho",
        'ば' => "ba", 'び' => "bi", 'ぶ' => "bu", 'べ' => "be", 'ぼ' => "bo",
        'ぱ' => "pa", 'ぴ' => "pi", 'ぷ' => "pu", 'ぺ' => "pe", 'ぽ' => "po",
        'ま' => "ma", 'み' => "mi", 'む' => "mu", 'め' => "me", 'も' => "mo",
        'や' => "ya", 'ゆ' => "yu", 'よ' => "yo",
        'ら' => "ra", 'り' => "ri", 'る' => "ru", 'れ' => "re", 'ろ' => "ro",
        'わ' => "wa", 'ゐ' => "i", 'ゑ' => "e", 'を' => "o", 'ゔ' => "vu",
        'ぁ' => "a", 'ぃ' => "i", 'ぅ' => "u", 'ぇ' => "e", 'ぉ' => "o", 'ゎ' => "wa",
        'ゕ' => "ka", 'ゖ' => "ke",
        _ => return None,
    })
}

fn small_y(c: char) -> Option<&'static str> {
    match c {
        'ゃ' => Some("a"),
        'ゅ' => Some("u"),
        'ょ' => Some("o"),
        _ => None,
    }
}

fn small_vowel(c: char) -> Option<&'static str> {
    match c {
        'ぁ' => Some("a"),
        'ぃ' => Some("i"),
        'ぅ' => Some("u"),
        'ぇ' => Some("e"),
        'ぉ' => Some("o"),
        _ => None,
    }
}

/// A piece of converted text: a syllable to sing, or something else kept as it is.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Syl(String),
    /// a word break (space or punctuation), with what to write there
    Break(String),
}

/// Kana → syllables (morae). «ん», the long «ー» and the doubling «っ» go with a syllable
/// next to them, so each piece is one note: «きって» → kit, te.
fn kana_pieces(chars: &[char]) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    let mut i = 0;
    let mut double_next = false;
    let last_syl = |out: &mut Vec<Piece>| -> Option<usize> { out.iter().rposition(|p| matches!(p, Piece::Syl(_))).filter(|&k| k + 1 == out.len()) };
    while i < chars.len() {
        let c = hira(chars[i]);
        if c == 'っ' {
            double_next = true;
            i += 1;
            continue;
        }
        if c == 'ん' {
            match last_syl(&mut out) {
                Some(k) => {
                    if let Piece::Syl(s) = &mut out[k] {
                        s.push('n');
                    }
                }
                None => out.push(Piece::Syl("n".into())),
            }
            i += 1;
            continue;
        }
        if c == 'ー' {
            match last_syl(&mut out) {
                Some(k) => {
                    if let Piece::Syl(s) = &mut out[k] {
                        if let Some(v) = s.chars().rev().find(|c| "aeiou".contains(*c)) {
                            s.push(v);
                        }
                    }
                }
                // on its own (its own note in the lyrics «ク-ー»): the syllable before goes on
                None => out.push(Piece::Break("~".into())),
            }
            i += 1;
            continue;
        }
        if c == 'ゝ' {
            // repeat the syllable before
            if let Some(Piece::Syl(s)) = out.last().cloned() {
                out.push(Piece::Syl(s));
            }
            i += 1;
            continue;
        }
        let Some(base) = kana_base(c) else {
            out.push(Piece::Break(c.to_string()));
            double_next = false;
            i += 1;
            continue;
        };
        let mut syl = base.to_string();
        let next = chars.get(i + 1).map(|&c| hira(c));
        if let Some(v) = next.and_then(small_y) {
            // き + ゃ = kya, し + ゃ = sha, ち + ゃ = cha, じ + ゃ = ja
            if let Some(stem) = base.strip_suffix('i') {
                syl = if stem.ends_with("sh") || stem.ends_with("ch") || stem == "j" { format!("{stem}{v}") } else { format!("{stem}y{v}") };
            } else {
                syl = format!("{}y{v}", &base[..base.len() - 1]);
            }
            i += 1;
        } else if let Some(v) = next.and_then(small_vowel) {
            // フ + ァ = fa, テ + ィ = ti, ウ + ィ = wi, シ + ェ = she
            syl = if base == "u" { format!("w{v}") } else if let Some(stem) = base.strip_suffix("shi").map(|_| "sh").or(base.strip_suffix("chi").map(|_| "ch")).or(base.strip_suffix("ji").map(|_| "j")) { format!("{stem}{v}") } else { format!("{}{v}", &base[..base.len() - 1]) };
            i += 1;
        }
        if double_next {
            double_next = false;
            let first = if syl.starts_with("ch") { 't' } else { syl.chars().next().unwrap_or('t') };
            if "aeiou".contains(first) {
                // a «っ» before a vowel: a short stop, nothing to double
            } else if let Some(k) = last_syl(&mut out) {
                if let Piece::Syl(s) = &mut out[k] {
                    s.push(first);
                }
            } else {
                syl.insert(0, first);
            }
        }
        out.push(Piece::Syl(syl));
        i += 1;
    }
    if double_next {
        if let Some(k) = out.iter().rposition(|p| matches!(p, Piece::Syl(_))) {
            if let Piece::Syl(s) = &mut out[k] {
                s.push('t');
            }
        }
    }
    out
}

const INITIALS: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
const VOWELS: [&str; 21] = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];
const FINALS: [&str; 28] = ["", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t"];
/// a final before a syllable starting with a silent «ㅇ»: what stays and what moves on
const LIAISON: [(&str, &str); 28] = [
    ("", ""), ("", "g"), ("", "kk"), ("k", "s"), ("", "n"), ("n", "j"), ("", "n"), ("", "d"), ("", "r"), ("l", "g"), ("l", "m"), ("l", "b"), ("l", "s"), ("l", "t"),
    ("l", "p"), ("", "r"), ("", "m"), ("", "b"), ("p", "s"), ("", "s"), ("", "ss"), ("ng", ""), ("", "j"), ("", "ch"), ("", "k"), ("", "t"), ("", "p"), ("", ""),
];

/// Hangul syllables → Revised Romanization, one piece per syllable, with the final consonant
/// carried over to a following vowel (사람이 → sa, ra, mi).
fn hangul_pieces(chars: &[char]) -> Vec<Piece> {
    let parts: Vec<Option<(usize, usize, usize)>> = chars
        .iter()
        .map(|&c| {
            is_hangul(c).then(|| {
                let s = c as usize - 0xAC00;
                (s / (21 * 28), (s % (21 * 28)) / 28, s % 28)
            })
        })
        .collect();
    let mut out = vec![];
    let mut carried = String::new();
    for (k, p) in parts.iter().enumerate() {
        let Some((ini, vow, fin)) = *p else {
            out.push(Piece::Break(chars[k].to_string()));
            carried.clear();
            continue;
        };
        let next = parts.get(k + 1).copied().flatten();
        let mut initial = if ini == 11 && !carried.is_empty() { std::mem::take(&mut carried) } else { INITIALS[ini].to_string() };
        carried.clear();
        if k > 0 && ini == 5 && parts[k - 1].is_some_and(|(_, _, f)| f == 8) {
            initial = "l".into(); // ㄹ + ㄹ = ll
        }
        let fin_text = match next {
            Some((11, _, _)) if fin != 0 => {
                let (stay, go) = LIAISON[fin];
                carried = go.to_string();
                stay.to_string()
            }
            _ => FINALS[fin].to_string(),
        };
        out.push(Piece::Syl(format!("{initial}{}{fin_text}", VOWELS[vow])));
    }
    out
}

/// Text (already without kanji) → pieces, every script in its own way; anything else kept.
fn pieces(text: &str) -> Vec<Piece> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let run = |pred: &dyn Fn(char) -> bool| -> usize {
            let mut j = i;
            while j < chars.len() && pred(chars[j]) {
                j += 1;
            }
            j
        };
        if is_kana(c) {
            let j = run(&|c| is_kana(c));
            out.extend(kana_pieces(&chars[i..j]));
            i = j;
        } else if is_hangul(c) {
            let j = run(&is_hangul);
            out.extend(hangul_pieces(&chars[i..j]));
            i = j;
        } else {
            out.push(Piece::Break(punct(c)));
            i += 1;
        }
    }
    out
}

/// Japanese and full-width punctuation in plain letters.
fn punct(c: char) -> String {
    match c {
        '、' | '，' => ",".into(),
        '。' | '．' => ".".into(),
        '！' => "!".into(),
        '？' => "?".into(),
        '　' => " ".into(),
        '「' | '」' | '『' | '』' | '【' | '】' | '・' => " ".into(),
        '～' | '〜' => "~".into(),
        c if ('\u{FF01}'..='\u{FF5E}').contains(&c) => char::from_u32(c as u32 - 0xFEE0).map(|c| c.to_string()).unwrap_or_default(),
        c => c.to_string(),
    }
}

/// One line of lyrics → Latin letters with «-» between the syllables of each word.
pub fn line_to_latin(text: &str) -> String {
    let mut out = String::new();
    let mut prev_syl = false;
    for p in pieces(text) {
        match p {
            Piece::Syl(s) => {
                if prev_syl {
                    out.push('-');
                }
                out.push_str(&s);
                prev_syl = true;
            }
            Piece::Break(b) if b == "~" || b == "-" => {
                // a held syllable is a «~» on its own; no hyphen next to it
                if b == "~" {
                    while out.ends_with('-') {
                        out.pop();
                    }
                    out.push_str(" ~ ");
                } else if !out.ends_with(' ') && !out.is_empty() {
                    out.push('-');
                }
                prev_syl = false;
            }
            Piece::Break(b) => {
                // punctuation sticks to the word before; a space separates words
                if b.trim().is_empty() {
                    if !out.ends_with(' ') && !out.is_empty() {
                        out.push(' ');
                    }
                } else if b.chars().all(|c| ",.!?".contains(c)) {
                    out.push_str(&b);
                    out.push(' ');
                } else {
                    if prev_syl && b.chars().all(|c| c.is_alphanumeric()) {
                        out.push('-');
                    }
                    out.push_str(&b);
                }
                prev_syl = !b.trim().is_empty() && b.chars().all(|c| c.is_alphanumeric());
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whole lyrics, line by line (empty lines kept).
pub fn lyrics_to_latin(text: &str) -> String {
    text.split('\n').map(|l| if has_cjk(l) { line_to_latin(l) } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

/// The syllable of one note («愛» needs its kana first): the converted letters, keeping the
/// spaces around it and a held «ー» as «~».
pub fn note_to_latin(text: &str) -> String {
    let core = text.trim();
    if !has_cjk(core) {
        return text.to_string();
    }
    let lead = &text[..text.len() - text.trim_start().len()];
    let tail = &text[text.trim_end().len()..];
    if core == "ー" || core == "～" || core == "〜" {
        return format!("{lead}~{tail}");
    }
    let body: String = pieces(core)
        .into_iter()
        .map(|p| match p {
            Piece::Syl(s) => s,
            Piece::Break(b) => b,
        })
        .collect();
    format!("{lead}{}{tail}", body.trim())
}

/// Python that turns kanji into kana with pykakasi: reads lines, writes the same lines with
/// words split by spaces (and the particles «は», «へ» read «わ», «え»).
pub const KAKASI_SCRIPT: &str = r#"
import sys, re, pykakasi
sys.stdin.reconfigure(encoding='utf-8'); sys.stdout.reconfigure(encoding='utf-8')
k = pykakasi.kakasi()
words = sys.argv[1] == '1'
for line in sys.stdin.read().split('\n'):
    # lyrics already split in syllables (yo-zo-ra) keep their own spaces
    spaced = words and '-' not in line
    if not spaced:
        # only the kanji (with the kana right after them, for a better reading) change
        print(re.sub('[\u4e00-\u9fff\u3400-\u4dbf\u3005]+[\u3041-\u3096]*', lambda m: ''.join(i['hira'] for i in k.convert(m.group(0))), line))
        continue
    out = []
    for i in k.convert(line):
        o = i['orig']
        if any('\u4e00' <= c <= '\u9fff' or '\u3400' <= c <= '\u4dbf' or c == '\u3005' for c in o):
            o = i['hira']
        elif spaced and o == '\u306f':
            o = '\u308f'
        elif spaced and o == '\u3078':
            o = '\u3048'
        out.append(o)
    print((' ' if spaced else '').join(out))
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn japanese_kana_becomes_romaji_by_syllable() {
        assert_eq!(line_to_latin("さくら"), "sa-ku-ra");
        assert_eq!(line_to_latin("きって"), "kit-te");
        assert_eq!(line_to_latin("しゃしん ちょっと"), "sha-shin chot-to");
        assert_eq!(line_to_latin("コーヒー"), "koo-hii");
        assert_eq!(line_to_latin("ファイト、ティー"), "fa-i-to, tii");
        assert_eq!(note_to_latin("ー"), "~");
        assert_eq!(line_to_latin("よ-ぞ-ら こ-え ー-サ-ク-ー-ラ"), "yo-zo-ra ko-e ~ sa-ku ~ ra");
        assert_eq!(line_to_latin("く-ん の な-ま-え わ"), "ku-n no na-ma-e wa");
        assert_eq!(note_to_latin("きゃ "), "kya ");
    }

    #[test]
    fn korean_hangul_becomes_revised_romanization() {
        assert_eq!(line_to_latin("사랑해"), "sa-rang-hae");
        assert_eq!(line_to_latin("사람이 좋아"), "sa-ra-mi jo-a");
        assert_eq!(line_to_latin("한국"), "han-guk");
        assert_eq!(line_to_latin("빨리"), "ppal-li");
        assert_eq!(lyrics_to_latin("Hello\n안녕"), "Hello\nan-nyeong");
    }
}
