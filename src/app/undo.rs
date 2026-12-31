//! Song manager ▸ safety net: before changing songs in a batch, a copy of every .txt is kept
//! (the last 10 batches), so the whole batch can be undone — files and folders get their old
//! names back and each .txt its old text. Every change is also written to a log, a plain text
//! file that can be opened with any text editor.

use super::manager::{apply_change, Change};
use std::path::{Path, PathBuf};

/// How many batches can be undone.
const KEEP: usize = 10;

pub(crate) fn store_dir() -> PathBuf {
    crate::config::data_dir().join("gestor_copias")
}

pub(crate) fn log_path() -> PathBuf {
    crate::config::data_dir().join("gestor_registro.txt")
}

fn now() -> (u64, String) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let hm = secs % 86_400;
    (secs, format!("{} {:02}:{:02} UTC", super::stats::day_of(secs), hm / 3600, hm % 3600 / 60))
}

/// Add lines to the log.
pub(crate) fn log(lines: &[String]) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path()) {
        for l in lines {
            let _ = writeln!(f, "{l}");
        }
    }
}

/// The helper files that travel with a .txt when it is renamed.
fn sidecars(old: &Path, new: &Path) -> Vec<(PathBuf, PathBuf)> {
    vec![
        (old.with_extension("txt.bak"), new.with_extension("txt.bak")),
        (super::fixes::words_path(old), super::fixes::words_path(new)),
        (super::fixes::reviewed_path(old), super::fixes::reviewed_path(new)),
    ]
}

fn path_json(p: &Path) -> serde_json::Value {
    serde_json::Value::String(p.to_string_lossy().to_string())
}

fn pair_json(a: &Path, b: &Path) -> serde_json::Value {
    serde_json::json!([path_json(a), path_json(b)])
}

/// Make the changes keeping a copy of every .txt first (in `store`), and write them in the log.
pub(crate) fn run_with_backup(store: &Path, title: &str, changes: &[Change]) -> (usize, Vec<String>) {
    let (secs, when) = now();
    let mut dir = store.join(secs.to_string());
    let mut n = 1;
    while dir.exists() {
        dir = store.join(format!("{secs}-{n}"));
        n += 1;
    }
    let copies_ok = std::fs::create_dir_all(&dir).is_ok();
    let mut items = vec![];
    let mut ok = 0;
    let mut errors = vec![];
    let mut lines = vec![String::new(), format!("== {when} · {title} · {} ==", changes.len())];
    for (i, c) in changes.iter().enumerate() {
        let copy = format!("{i}.txt");
        let saved = copies_ok && std::fs::copy(&c.txt, dir.join(&copy)).is_ok();
        match apply_change(c) {
            Ok(()) => {
                ok += 1;
                lines.push(format!("✔ {}", c.what));
            }
            Err(e) => {
                lines.push(format!("✖ {} — {e}", c.what));
                errors.push(e);
            }
        }
        items.push(serde_json::json!({
            "txt": path_json(&c.txt),
            "copy": if saved { serde_json::Value::String(copy) } else { serde_json::Value::Null },
            "moves": c.moves.iter().map(|(a, b)| pair_json(a, b)).collect::<Vec<_>>(),
            "new_txt": c.new_txt.as_deref().map(path_json),
            "folder": c.folder.as_ref().map(|(a, b)| pair_json(a, b)),
            "what": c.what,
        }));
    }
    log(&lines);
    if copies_ok {
        let manifest = serde_json::json!({ "title": title, "when": when, "items": items });
        let _ = std::fs::write(dir.join("cambios.json"), manifest.to_string());
        prune(store);
    }
    (ok, errors)
}

/// Keep only the last batches.
fn prune(store: &Path) {
    let mut runs = list(store);
    while runs.len() > KEEP {
        let old = runs.remove(0);
        let _ = std::fs::remove_dir_all(old);
    }
}

/// The batches kept, oldest first.
fn list(store: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(store).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.join("cambios.json").is_file()).collect()).unwrap_or_default();
    v.sort_by_key(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (a, b) = name.split_once('-').unwrap_or((name.as_str(), "0"));
        (a.parse::<u64>().unwrap_or(0), b.parse::<u64>().unwrap_or(0))
    });
    v
}

/// The last batch that can be undone: its folder, what it was, when, and how many songs.
pub(crate) fn last(store: &Path) -> Option<(PathBuf, String, String, usize)> {
    let dir = list(store).pop()?;
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("cambios.json")).ok()?).ok()?;
    let n = v["items"].as_array().map(std::vec::Vec::len).unwrap_or(0);
    Some((dir, v["title"].as_str().unwrap_or("").to_string(), v["when"].as_str().unwrap_or("").to_string(), n))
}

fn rename_back(from_now: &Path, to_old: &Path) -> Result<(), String> {
    if from_now == to_old || !from_now.exists() {
        return Ok(());
    }
    if to_old.exists() && from_now.to_string_lossy().to_lowercase() != to_old.to_string_lossy().to_lowercase() {
        return Err(format!("{}: {}", to_old.display(), crate::i18n::t("ya existe")));
    }
    if let Some(p) = to_old.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let tmp = from_now.with_file_name(format!(".{}.deshaciendo", from_now.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
    std::fs::rename(from_now, &tmp).and_then(|_| std::fs::rename(&tmp, to_old)).map_err(|e| format!("{}: {e}", from_now.display()))
}

/// Undo a batch: folders and files back to their old names, and every .txt to its old text.
pub(crate) fn undo(dir: &Path) -> (usize, Vec<String>) {
    let Ok(text) = std::fs::read_to_string(dir.join("cambios.json")) else { return (0, vec!["cambios.json".into()]) };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return (0, vec!["cambios.json".into()]) };
    let pair = |x: &serde_json::Value| -> Option<(PathBuf, PathBuf)> { Some((PathBuf::from(x[0].as_str()?), PathBuf::from(x[1].as_str()?))) };
    let mut ok = 0;
    let mut errors = vec![];
    let items = v["items"].as_array().cloned().unwrap_or_default();
    for item in items.iter().rev() {
        let txt = PathBuf::from(item["txt"].as_str().unwrap_or(""));
        let step = || -> Result<(), String> {
            if let Some((a, b)) = pair(&item["folder"]) {
                rename_back(&b, &a)?;
            }
            if let Some(new) = item["new_txt"].as_str().map(PathBuf::from) {
                for (a, b) in sidecars(&txt, &new) {
                    if b.exists() && !a.exists() {
                        let _ = rename_back(&b, &a);
                    }
                }
            }
            for m in item["moves"].as_array().cloned().unwrap_or_default().iter().rev() {
                if let Some((a, b)) = pair(m) {
                    rename_back(&b, &a)?;
                }
            }
            if let Some(copy) = item["copy"].as_str() {
                std::fs::copy(dir.join(copy), &txt).map_err(|e| format!("{}: {e}", txt.display()))?;
            }
            Ok(())
        };
        match step() {
            Ok(()) => ok += 1,
            Err(e) => errors.push(e),
        }
    }
    let (_, when) = now();
    let mut lines = vec![String::new(), format!("== {when} · {} «{}» · {ok} ==", crate::i18n::t("Deshecho"), v["title"].as_str().unwrap_or(""))];
    lines.extend(errors.iter().map(|e| format!("✖ {e}")));
    log(&lines);
    if errors.is_empty() {
        let _ = std::fs::remove_dir_all(dir);
    }
    (ok, errors)
}

#[cfg(test)]
mod tests {
    use super::super::batch::{plan_all, Jobs, Task};
    use super::*;

    #[test]
    fn a_batch_can_be_undone_completely() {
        let root = std::env::temp_dir().join(format!("ust-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = root.join("copias");
        let dir = root.join("canciones").join("x");
        std::fs::create_dir_all(&dir).unwrap();
        let original = "#TITLE:mango\r\n#ARTIST:Selva Azul\r\n#MP3:a.mp3\r\n#BPM:300\r\n#GAP:0\r\n: 0 4 0 hola\r\nE\r\n";
        std::fs::write(dir.join("a.txt"), original).unwrap();
        std::fs::write(dir.join("a.mp3"), "a").unwrap();
        let songs = root.join("canciones");
        let rows = super::super::manager::load_rows(&songs);
        let jobs = Jobs { tasks: vec![Task::NameCaps, Task::LineCaps], rename: true, ..Default::default() };
        let c = plan_all(&rows[0], &songs, &jobs).unwrap();
        let (ok, errors) = run_with_backup(&store, "prueba", &[c]);
        assert_eq!((ok, errors.len()), (1, 0));
        let nd = songs.join("Selva Azul - Mango");
        assert!(nd.join("Selva Azul - Mango.txt").is_file() && !dir.exists());
        // the file kept its Windows line ends
        assert!(std::fs::read_to_string(nd.join("Selva Azul - Mango.txt")).unwrap().contains(": 0 4 0 Hola\r\n"));
        let (d, title, _, n) = last(&store).unwrap();
        assert_eq!((title.as_str(), n), ("prueba", 1));
        let (ok, errors) = undo(&d);
        assert_eq!((ok, errors.len()), (1, 0), "{errors:?}");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), original);
        assert!(dir.join("a.mp3").is_file() && !nd.exists());
        assert!(last(&store).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
