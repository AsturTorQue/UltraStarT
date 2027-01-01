//! Small settings file (language, theme, volumes…) in the user's config folder.

use std::collections::HashMap;
use std::path::PathBuf;

#[cfg(not(test))]
fn env_path(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The tests have folders of their own: they never touch the person's settings or data.
#[cfg(test)]
fn test_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ust-home-{}", std::process::id())).join(name)
}

#[cfg(not(test))]
fn home() -> PathBuf {
    env_path("HOME").or_else(|| env_path("USERPROFILE")).unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
pub fn config_dir() -> PathBuf {
    test_dir("config")
}

#[cfg(not(test))]
pub fn config_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_path("APPDATA").unwrap_or_else(home)
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        env_path("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
    };
    base.join("ultrastar-creador")
}

#[cfg(test)]
pub fn data_dir() -> PathBuf {
    test_dir("data")
}

#[cfg(not(test))]
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_path("LOCALAPPDATA").unwrap_or_else(home)
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        env_path("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local").join("share"))
    };
    base.join("ultrastar-creador")
}

static WRITES_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// While a profile is being imported (and until the program starts again) the settings
/// are not written, so the imported ones are not overwritten.
pub fn lock_writes(on: bool) {
    WRITES_LOCKED.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[derive(Default)]
pub struct Config {
    pub values: HashMap<String, String>,
}

impl Config {
    pub fn load() -> Config {
        let mut values = HashMap::new();
        if let Ok(s) = std::fs::read_to_string(config_dir().join("ajustes.txt")) {
            for l in s.lines() {
                if let Some((k, v)) = l.split_once('=') {
                    values.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        Config { values }
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(std::string::String::as_str)
    }
    pub fn get_f32(&self, k: &str, d: f32) -> f32 {
        self.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.values.insert(k.to_string(), v.to_string());
    }
    pub fn save(&self) {
        if WRITES_LOCKED.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        self.save_anyway();
    }

    /// Write the settings even while writes are locked (going back to the defaults).
    pub fn save_anyway(&self) {
        let mut keys: Vec<&String> = self.values.keys().collect();
        keys.sort();
        let s: String = keys.iter().map(|k| format!("{}={}\n", k, self.values[*k].replace(['\n', '\r'], " "))).collect();
        let _ = crate::files::write_whole(&config_dir().join("ajustes.txt"), s);
    }
}
