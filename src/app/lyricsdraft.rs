//! The lyrics box is kept with each song (in the program's data folder, not in the song's
//! .txt), so lines written in it that don't match their notes yet are not lost when the song
//! is closed or the program ends: they come back the next time the song is opened, and the
//! lines you hadn't touched follow whatever the notes say by then.

use super::lyricsbox::box_texts;
use super::*;
use std::path::Path;
use std::time::Duration;

fn drafts_file() -> PathBuf {
    crate::config::data_dir().join("letras_en_curso.json")
}

fn key(txt: &Path, player: u8) -> String {
    format!("{}#{player}", txt.to_string_lossy())
}

fn all(file: &Path) -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Keep (or, with None, forget) the box of a song: its text and the notes' lines it was
/// written against.
fn store(file: &Path, txt: &Path, player: u8, draft: Option<(&str, &[String])>) {
    let mut map = all(file);
    let k = key(txt, player);
    match draft {
        Some((text, base)) => {
            map.insert(k, serde_json::json!({ "letra": text, "base": base }));
        }
        None => {
            if map.remove(&k).is_none() {
                return;
            }
        }
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // written whole to a new file and then renamed: never half a file
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::Value::Object(map).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

fn load(file: &Path, txt: &Path, player: u8) -> Option<(String, Vec<String>)> {
    let v = all(file).get(&key(txt, player))?.clone();
    let text = v["letra"].as_str()?.to_string();
    let base = v["base"].as_array()?.iter().filter_map(|x| x.as_str().map(std::string::ToString::to_string)).collect();
    Some((text, base))
}

impl App {
    /// Every frame: when the box has changed, keep it (at most once a second).
    pub(super) fn keep_draft(&mut self) {
        if self.txt_path.is_none() || self.screenshot.is_some() || self.draft_written.as_deref() == Some(self.lyrics.as_str()) {
            return;
        }
        if self.draft_at.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.write_draft();
    }

    /// Keep the box now (before the song changes, after saving…).
    pub(super) fn flush_draft(&mut self) {
        if self.txt_path.is_some() && self.screenshot.is_none() && self.draft_written.as_deref() != Some(self.lyrics.as_str()) {
            self.write_draft();
        }
    }

    fn write_draft(&mut self) {
        let Some(txt) = self.txt_path.clone() else { return };
        self.draft_at = Some(Instant::now());
        self.draft_written = Some(self.lyrics.clone());
        let notes = self.phrase_texts();
        if self.lyrics.trim().is_empty() || box_texts(&self.lyrics) == notes {
            // the box says what the notes say: nothing to keep apart
            store(&drafts_file(), &txt, self.lyrics_player, None);
        } else {
            let base = self.lyrics_synced.clone().unwrap_or(notes);
            store(&drafts_file(), &txt, self.lyrics_player, Some((&self.lyrics, &base)));
        }
    }

    /// After a song is opened: bring back its box if it had lines of its own. Returns whether.
    pub(super) fn load_draft_into_box(&mut self) -> bool {
        let Some(txt) = self.txt_path.clone() else { return false };
        let Some((text, base)) = load(&drafts_file(), &txt, self.lyrics_player) else { return false };
        self.draft_written = Some(text.clone());
        if box_texts(&text) == box_texts(&self.lyrics) {
            return false;
        }
        self.lyrics = text;
        self.lyrics_synced = Some(base);
        self.lyrics_sig = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_kept_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("ust-draft-{}", std::process::id()));
        let file = dir.join("letras.json");
        let txt = dir.join("song.txt");
        store(&file, &txt, 1, Some(("La no-che\nnue-va", &["La no-che".to_string()])));
        let (text, base) = load(&file, &txt, 1).unwrap();
        assert_eq!(text, "La no-che\nnue-va");
        assert_eq!(base, vec!["La no-che".to_string()]);
        assert!(load(&file, &txt, 0).is_none());
        store(&file, &txt, 1, None);
        assert!(load(&file, &txt, 1).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
