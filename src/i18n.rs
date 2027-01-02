//! Interface languages. Spanish text is the key; the table holds the other languages.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// (code, name shown in the menu)
pub const LANGS: [(&str, &str); 6] = [
    ("es", "Español"),
    ("en", "English"),
    ("pt", "Português"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
];

static LANG: AtomicUsize = AtomicUsize::new(0);

pub fn lang() -> usize {
    LANG.load(Ordering::Relaxed)
}

pub fn set_lang(i: usize) {
    LANG.store(i.min(LANGS.len() - 1), Ordering::Relaxed);
}

pub fn lang_from_code(code: &str) -> Option<usize> {
    LANGS.iter().position(|(c, _)| *c == code)
}

/// Best guess from the system locale.
pub fn system_lang() -> usize {
    for k in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(v) = std::env::var(k) {
            let code = v.chars().take(2).collect::<String>().to_lowercase();
            if let Some(i) = lang_from_code(&code) {
                return i;
            }
        }
    }
    0
}

fn table() -> &'static HashMap<&'static str, &'static [&'static str; 6]> {
    static T: OnceLock<HashMap<&'static str, &'static [&'static str; 6]>> = OnceLock::new();
    T.get_or_init(|| crate::i18n_table::TABLE.iter().map(|row| (row[0], row)).collect())
}

/// Translate a fixed text.
pub fn t(s: &'static str) -> &'static str {
    let l = lang();
    if l == 0 {
        return s;
    }
    match table().get(s) {
        Some(row) if !row[l].is_empty() => row[l],
        _ => s,
    }
}

/// A fixed text in every language of the app (to recognise it whatever language it was written in).
pub fn all_translations(s: &'static str) -> Vec<&'static str> {
    match table().get(s) {
        Some(row) => row.iter().copied().filter(|x| !x.is_empty()).collect(),
        None => vec![s],
    }
}

/// Translate a template with `{}` placeholders and fill them in order.
pub fn tf(template: &'static str, args: &[String]) -> String {
    let tpl = t(template);
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut it = args.iter();
    let mut rest = tpl;
    while let Some(p) = rest.find("{}") {
        out.push_str(&rest[..p]);
        if let Some(a) = it.next() {
            out.push_str(a);
        }
        rest = &rest[p + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_keys_translated() {
        let srcs = [
            include_str!("app.rs"),
            include_str!("app/ui.rs"),
            include_str!("app/finalcheck.rs"),
            include_str!("app/overview.rs"),
            include_str!("app/videosync.rs"),
            include_str!("app/insttracks.rs"),
            include_str!("app/blockclone.rs"),
            include_str!("app/gamemodes.rs"),
            include_str!("app/medals.rs"),
            include_str!("app/lyricfix.rs"),
            include_str!("app/lyricsdraft.rs"),
            include_str!("app/scenes.rs"),
            include_str!("app/ytlinks.rs"),
            include_str!("app/romaji.rs"),
            include_str!("app/profile.rs"),
            include_str!("app/stems.rs"),
            include_str!("app/voicecoach.rs"),
            include_str!("voice.rs"),
            include_str!("app/setup.rs"),
            include_str!("app/editor.rs"),
            include_str!("app/home.rs"),
            include_str!("app/listen.rs"),
            include_str!("app/assist.rs"),
            include_str!("app/extras.rs"),
            include_str!("app/guide.rs"),
            include_str!("app/manualwin.rs"),
            include_str!("app/foldpanels.rs"),
            include_str!("app/notepanel.rs"),
            include_str!("app/aiabout.rs"),
            include_str!("app/managerui.rs"),
            include_str!("app/randomrules.rs"),
            include_str!("app/stats.rs"),
            include_str!("app/win.rs"),
            include_str!("app/vinfo.rs"),
            include_str!("app/timing.rs"),
            include_str!("app/history.rs"),
            include_str!("app/quality.rs"),
            include_str!("app/syllables.rs"),
            include_str!("app/safety.rs"),
            include_str!("app/fixes.rs"),
            include_str!("app/online.rs"),
            include_str!("app/library.rs"),
            include_str!("app/spelling.rs"),
            include_str!("app/lyricscheck.rs"),
            include_str!("app/pitchcheck.rs"),
            include_str!("app/cleanup.rs"),
            include_str!("app/transcribe.rs"),
            include_str!("app/convert.rs"),
            include_str!("app/manager.rs"),
            include_str!("app/batch.rs"),
            include_str!("app/undo.rs"),
            include_str!("app/collection.rs"),
            include_str!("app/phraselyrics.rs"),
            include_str!("app/tour.rs"),
            include_str!("app/notetools.rs"),
            include_str!("app/csvimport.rs"),
            include_str!("app/lyricsbox.rs"),
            include_str!("app/prefs.rs"),
            include_str!("app/installs.rs"),
            include_str!("app/toolswin.rs"),
            include_str!("app/kit.rs"),
            include_str!("app/replace.rs"),
            include_str!("app/ghost.rs"),
            include_str!("app/singers.rs"),
            include_str!("app/game.rs"),
            include_str!("app/misses.rs"),
            include_str!("app/look.rs"),
            include_str!("app/kiosk.rs"),
            include_str!("app/party.rs"),
            include_str!("spell.rs"),
            include_str!("check.rs"),
            include_str!("mic.rs"),
            include_str!("midi.rs"),
            include_str!("song.rs"),
            include_str!("tools.rs"),
            include_str!("audio.rs"),
            include_str!("player.rs"),
            include_str!("theme.rs"),
        ];
        let skip = ["Craft Anything", "Pop", "Demucs", "Whisper", "Medley", "Zoom", "Rap", "BPM / GAP", "{}. {}", "—", "🎵 Audio"];
        let mut missing = vec![];
        for s in srcs {
            let hits = s.match_indices("t(\"").map(|(i, _)| (i, 3)).chain(s.match_indices("tf(\"").map(|(i, _)| (i, 4)));
            for (i, len) in hits {
                let prev = s[..i].chars().last().unwrap_or(' ');
                if prev.is_alphanumeric() || prev == '_' {
                    continue;
                }
                let rest = &s[i + len..];
                let mut end = 0;
                let b = rest.as_bytes();
                while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
                    end += 1;
                }
                let key = rest[..end].replace("\\n", "\n");
                if key.is_empty() || skip.contains(&key.as_str()) || key.starts_with("Es-ta") {
                    continue;
                }
                if !table().contains_key(key.as_str()) {
                    missing.push(key);
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "missing translations: {:?}", missing);
    }
}
