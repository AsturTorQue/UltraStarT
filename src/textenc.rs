//! Reading .txt files whatever their text encoding: UTF-8 (with or without BOM), UTF-16,
//! Windows-1252 / Latin-1 (old songs), and songs whose accents were already broken
//! ("canciÃ³n" instead of "canción") are repaired.

/// Windows-1252 characters for bytes 0x80..=0x9F (the rest matches Latin-1).
const CP1252_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

pub fn cp1252_decode(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// The byte a character has in Windows-1252, if it has one.
pub fn cp1252_byte(c: char) -> Option<u8> {
    let u = c as u32;
    if u < 0x80 || (0xA0..=0xFF).contains(&u) {
        return Some(u as u8);
    }
    CP1252_HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf16,
    Cp1252,
    /// UTF-8 whose accents had been broken once and were repaired
    Repaired,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16 => "UTF-16",
            Encoding::Cp1252 => "Windows-1252",
            Encoding::Repaired => "UTF-8*",
        }
    }
}

fn utf16(bytes: &[u8], le: bool) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
    String::from_utf16_lossy(&units)
}

/// "canciÃ³n" → "canción": text that was UTF-8, read as Windows-1252 and saved again.
pub fn repair_mojibake(s: &str) -> Option<String> {
    // only worth trying when the typical pairs are there
    if !s.chars().any(|c| matches!(c, 'Ã' | 'Â' | 'â' | 'Å')) {
        return None;
    }
    let mut out = String::with_capacity(s.len());
    let mut changed = false;
    for line in s.split_inclusive('\n') {
        let bytes: Option<Vec<u8>> = line.chars().map(cp1252_byte).collect();
        match bytes.and_then(|b| String::from_utf8(b).ok()) {
            Some(fixed) if fixed != line => {
                out.push_str(&fixed);
                changed = true;
            }
            _ => out.push_str(line),
        }
    }
    changed.then_some(out)
}

/// Bytes of a song file → text and the encoding that was found.
pub fn decode(bytes: &[u8]) -> (String, Encoding) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let s = String::from_utf8_lossy(rest).to_string();
        return match repair_mojibake(&s) {
            Some(f) => (f, Encoding::Repaired),
            None => (s, Encoding::Utf8),
        };
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return (utf16(rest, true), Encoding::Utf16);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return (utf16(rest, false), Encoding::Utf16);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => match repair_mojibake(s) {
            Some(f) => (f, Encoding::Repaired),
            None => (s.to_string(), Encoding::Utf8),
        },
        // line by line: a file edited with two programs may have lines of each kind, and one bad
        // byte must not spoil the accents of the rest
        Err(_) => {
            let lines = bytes.split_inclusive(|b| *b == b'\n');
            (lines.map(|l| std::str::from_utf8(l).map_or_else(|_| cp1252_decode(l), str::to_string)).collect(), Encoding::Cp1252)
        }
    }
}

/// Read a text file in whatever encoding it has.
pub fn read(path: &std::path::Path) -> std::io::Result<(String, Encoding)> {
    std::fs::read(path).map(|b| decode(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_encoding() {
        let s = "#TITLE:Canción “bonita” – €\n: 0 2 0 Ñu\n";
        assert_eq!(decode(s.as_bytes()), (s.to_string(), Encoding::Utf8));
        let cp: Vec<u8> = s.chars().map(|c| cp1252_byte(c).unwrap()).collect();
        assert_eq!(decode(&cp), (s.to_string(), Encoding::Cp1252));
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(s.as_bytes());
        assert_eq!(decode(&bom).0, s);
        let mut u16 = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            u16.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode(&u16).0, s);
        // broken once: UTF-8 bytes read as Windows-1252 and saved as UTF-8 again
        let broken = cp1252_decode(s.as_bytes());
        assert!(broken.contains("CanciÃ³n"));
        assert_eq!(decode(broken.as_bytes()), (s.to_string(), Encoding::Repaired));
        // one line in the old encoding among good ones: each is read as it is
        let mut mixed = b"#TITLE:Canci\xf3n\n".to_vec();
        mixed.extend_from_slice("#ARTIST:Año\n".as_bytes());
        assert_eq!(decode(&mixed), ("#TITLE:Canción\n#ARTIST:Año\n".to_string(), Encoding::Cp1252));
        // normal accented text is left alone
        assert_eq!(repair_mojibake("Âgé, à côté"), None);
    }
}
