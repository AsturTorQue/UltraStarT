//! Small helpers shared by everything that writes files or runs other programs.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

pub type JsonMap = serde_json::Map<String, serde_json::Value>;

/// The same path with `extra` after its whole name («a.json» → «a.json.tmp»).
fn with_suffix(path: &Path, extra: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(extra);
    path.with_file_name(name)
}

/// Write one of the program's own files (settings, statistics…) whole: first to a new file next
/// to it, then put in its place, so a power cut or a full disk never leaves half a file.
pub fn write_whole(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = with_suffix(path, ".tmp");
    let done = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Write a song's .txt. The file stays the same one (its creation date tells which songs are the
/// last added), but the text is first written apart: if the disk is full the song isn't touched,
/// and if the program is cut short halfway there is a whole copy next to it.
pub fn write_song(path: &Path, text: impl AsRef<[u8]>) -> io::Result<()> {
    let text = text.as_ref();
    if !path.exists() {
        return std::fs::write(path, text);
    }
    let copy = with_suffix(path, ".guardando");
    let kept = std::fs::write(&copy, text);
    if let Err(e) = &kept {
        let _ = std::fs::remove_file(&copy);
        // (a folder where no file can be created may still let this one be changed)
        if e.kind() != io::ErrorKind::PermissionDenied {
            return kept;
        }
    }
    std::fs::write(path, text)?;
    let _ = std::fs::remove_file(&copy);
    Ok(())
}

/// A JSON file with an object inside (empty if it isn't there or can't be read).
pub fn read_json_map(path: &Path) -> JsonMap {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| match v {
            serde_json::Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

pub fn write_json_map(path: &Path, map: JsonMap) -> io::Result<()> {
    write_whole(path, serde_json::Value::Object(map).to_string())
}

fn temp_prefix() -> String {
    format!("ultrastart_{}_", std::process::id())
}

/// A file in the temporary folder that only this run of the program uses, always the same for
/// the same name.
pub fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{}{name}", temp_prefix()))
}

/// Like `temp_file`, but a different one each time.
pub fn new_temp_file(name: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    temp_file(&format!("{}_{name}", N.fetch_add(1, Ordering::Relaxed)))
}

/// Remove the temporary files and folders of this run (when the program ends).
pub fn clean_temp() {
    let prefix = temp_prefix();
    let Ok(list) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in list.flatten() {
        if !e.file_name().to_string_lossy().starts_with(&prefix) {
            continue;
        }
        let _ = match e.file_type() {
            Ok(t) if t.is_dir() => std::fs::remove_dir_all(e.path()),
            _ => std::fs::remove_file(e.path()),
        };
    }
}

/// On Windows, run a program without a black console window flashing by. Those made in Python
/// write in UTF-8 everywhere (on Windows they wouldn't, and some even fail with other alphabets).
pub fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8")
}

/// Lock what several threads share. If one of them failed halfway the value is still good to
/// read: a task that breaks must not take the whole program with it.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_written_whole_and_leave_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("ust-files-{}", std::process::id()));
        let f = dir.join("sub").join("a.json");
        write_whole(&f, "{\"a\":1}").unwrap();
        write_whole(&f, "{\"a\":2}").unwrap();
        assert_eq!(read_json_map(&f)["a"], 2);
        let txt = dir.join("song.txt");
        write_song(&txt, "uno").unwrap();
        write_song(&txt, "dos").unwrap();
        assert_eq!(std::fs::read_to_string(&txt).unwrap(), "dos");
        let left = std::fs::read_dir(&dir).unwrap().count() + std::fs::read_dir(dir.join("sub")).unwrap().count();
        assert_eq!(left, 3, "sub, song.txt and a.json");
        // not a JSON object: empty, no failure
        std::fs::write(&f, "[1, 2").unwrap();
        assert!(read_json_map(&f).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temporary_names_dont_repeat() {
        assert_eq!(temp_file("a.wav"), temp_file("a.wav"));
        assert_ne!(new_temp_file("a.wav"), new_temp_file("a.wav"));
    }
}
