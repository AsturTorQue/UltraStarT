//! «👤 Perfil»: export and import everything that is yours in one file (.ustperfil):
//! the settings (with the list of recent projects), the Game Mode statistics, your own
//! words for the spell checker, the verses of the lyrics boxes and, if you want, the
//! folders of the recent projects (notes, audio, video, cover…).
//! The file is a plain tar archive, so any archive program can open it too.

use super::*;
use crate::i18n::{t, tf};
use egui::RichText;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub(crate) const EXT: &str = "ustperfil";
const MANIFEST: &str = "perfil.json";
const SETTINGS: &str = "ajustes/ajustes.txt";
/// the program's own data that belongs to the person (not tools, models or caches)
const DATA_FILES: [&str; 6] = ["estadisticas_juego.json", "medallas_juego.json", "gestor_tareas.json", "estrofas.json", "palabras_propias.txt", super::voicecoach::LOG_FILE];

// ------------------------------------------------------------------ tar

fn octal(field: &mut [u8], v: u64) {
    let s = format!("{:0w$o}\0", v, w = field.len() - 1);
    field.copy_from_slice(s.as_bytes());
}

fn header(name: &[u8], size: u64, kind: u8) -> [u8; 512] {
    let mut h = [0u8; 512];
    let n = name.len().min(100);
    h[..n].copy_from_slice(&name[..n]);
    octal(&mut h[100..108], 0o644);
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    octal(&mut h[136..148], now);
    h[156] = kind;
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    h
}

struct TarOut<W: Write> {
    w: W,
}

impl<W: Write> TarOut<W> {
    fn head(&mut self, name: &str, size: u64) -> std::io::Result<()> {
        let b = name.as_bytes();
        if b.len() > 100 {
            // GNU long name: an entry with the name, then the real one
            self.w.write_all(&header(b"././@LongLink", b.len() as u64 + 1, b'L'))?;
            self.w.write_all(b)?;
            self.w.write_all(&[0])?;
            self.pad(b.len() as u64 + 1)?;
        }
        self.w.write_all(&header(b, size, b'0'))
    }
    fn pad(&mut self, size: u64) -> std::io::Result<()> {
        let r = (512 - size % 512) % 512;
        self.w.write_all(&vec![0u8; r as usize])
    }
    fn add_bytes(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> {
        self.head(name, data.len() as u64)?;
        self.w.write_all(data)?;
        self.pad(data.len() as u64)
    }
    fn add_file(&mut self, name: &str, path: &Path, done: &mut dyn FnMut(u64)) -> std::io::Result<()> {
        let mut f = std::fs::File::open(path)?;
        let size = f.metadata()?.len();
        self.head(name, size)?;
        let mut buf = vec![0u8; 1 << 20];
        let mut left = size;
        while left > 0 {
            let want = left.min(buf.len() as u64) as usize;
            let n = f.read(&mut buf[..want])?;
            if n == 0 {
                // the file got shorter while copying: fill up to the size in the header
                self.w.write_all(&vec![0u8; left as usize])?;
                break;
            }
            self.w.write_all(&buf[..n])?;
            left -= n as u64;
            done(n as u64);
        }
        self.pad(size)
    }
    fn finish(mut self) -> std::io::Result<W> {
        self.w.write_all(&[0u8; 1024])?;
        self.w.flush()?;
        Ok(self.w)
    }
}

fn parse_octal(f: &[u8]) -> u64 {
    let s: String = f.iter().take_while(|&&b| b != 0 && b != b' ').map(|&b| b as char).collect();
    u64::from_str_radix(s.trim(), 8).unwrap_or(0)
}

/// Go through the entries of a tar file; `f` gets the name, a reader of its content and its size.
/// It can read the content or not: what's left is skipped.
fn read_tar(path: &Path, mut f: impl FnMut(&str, &mut dyn Read, u64) -> std::io::Result<bool>) -> std::io::Result<()> {
    let mut file = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut long: Option<String> = None;
    loop {
        let mut h = [0u8; 512];
        if file.read_exact(&mut h).is_err() || h.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let size = parse_octal(&h[124..136]);
        let padded = size.div_ceil(512) * 512;
        let kind = h[156];
        if kind == b'L' {
            let mut b = vec![0u8; size as usize];
            file.read_exact(&mut b)?;
            file.seek_relative((padded - size) as i64)?;
            long = Some(String::from_utf8_lossy(&b).trim_end_matches('\0').to_string());
            continue;
        }
        let name = long.take().unwrap_or_else(|| {
            let n: Vec<u8> = h[..100].iter().cloned().take_while(|&b| b != 0).collect();
            String::from_utf8_lossy(&n).to_string()
        });
        let mut used = 0u64;
        if kind == b'0' || kind == 0 {
            let mut part = (&mut file).take(size);
            let go_on = f(&name, &mut part, size)?;
            used = size - part.limit();
            if !go_on {
                return Ok(());
            }
        }
        file.seek_relative((padded - used) as i64)?;
    }
}

/// A name inside the archive turned into a safe path under `base` (nothing outside it).
fn safe_join(base: &Path, name: &str) -> Option<PathBuf> {
    let rel = Path::new(name);
    let mut out = base.to_path_buf();
    let mut any = false;
    for c in rel.components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s.contains(['\\', ':']) {
                    return None;
                }
                out.push(&*s);
                any = true;
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    any.then_some(out)
}

// ------------------------------------------------------------------ what's in a profile

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProjectEntry {
    /// folder name inside the archive (and in the library when imported)
    pub folder: String,
    /// file name of its .txt
    pub txt: String,
    /// where the .txt was on the computer it came from
    pub from: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Manifest {
    pub version: String,
    pub date: String,
    pub projects: Vec<ProjectEntry>,
    pub settings: bool,
    pub data: Vec<String>,
}

fn manifest_json(m: &Manifest) -> String {
    let projects: Vec<serde_json::Value> = m.projects.iter().map(|p| serde_json::json!({"carpeta": p.folder, "txt": p.txt, "origen": p.from})).collect();
    serde_json::json!({"formato": "perfil-ultrastart", "version": 1, "programa": m.version, "fecha": m.date, "proyectos": projects}).to_string()
}

fn manifest_from_json(s: &str) -> Option<Manifest> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    if v.get("formato")?.as_str()? != "perfil-ultrastart" {
        return None;
    }
    let st = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let projects = v
        .get("proyectos")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().map(|p| ProjectEntry { folder: st(p, "carpeta"), txt: st(p, "txt"), from: st(p, "origen") }).filter(|p| !p.folder.is_empty()).collect())
        .unwrap_or_default();
    Some(Manifest { version: st(&v, "programa"), date: st(&v, "fecha"), projects, ..Default::default() })
}

/// What a profile file has inside (without unpacking it).
pub(crate) fn read_manifest(path: &Path) -> Result<Manifest, String> {
    let mut m: Option<Manifest> = None;
    let (mut settings, mut data) = (false, vec![]);
    read_tar(path, |name, r, size| {
        if name == MANIFEST && size < 10_000_000 {
            let mut s = String::new();
            r.read_to_string(&mut s)?;
            m = manifest_from_json(&s);
        } else if name == SETTINGS {
            settings = true;
        } else if let Some(d) = name.strip_prefix("datos/") {
            data.push(d.to_string());
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    let mut m = m.ok_or_else(|| t("No es un archivo de perfil de UltraStarT").to_string())?;
    m.settings = settings;
    m.data = data;
    Ok(m)
}

/// The folders of the recent projects: (folder of the project, its .txt).
fn project_folders(recents: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    recents
        .iter()
        .filter(|p| p.is_file())
        .filter_map(|p| Some((p.parent()?.to_path_buf(), p.clone())))
        .collect()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    items.sort();
    for p in items {
        let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
        if md.is_dir() {
            walk(&p, out);
        } else if md.is_file() {
            out.push(p);
        }
    }
}

/// How many recent projects there are and how much their folders take.
pub(crate) fn projects_size(recents: &[PathBuf]) -> (usize, u64) {
    let folders = project_folders(recents);
    let mut size = 0;
    for (dir, _) in &folders {
        let mut files = vec![];
        walk(dir, &mut files);
        size += files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>();
    }
    (folders.len(), size)
}

pub(crate) fn human_size(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 1.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

/// Write the profile: settings, data and (if given) the folders of these projects.
pub(crate) fn export(out: &Path, settings_dir: &Path, data_dir: &Path, projects: &[PathBuf], p: Option<&Progress>) -> Result<Manifest, String> {
    let err = |e: std::io::Error| e.to_string();
    let folders = project_folders(projects);
    let mut man = Manifest {
        version: env!("CARGO_PKG_VERSION").to_string(),
        date: stats::day_of(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)),
        ..Default::default()
    };
    let mut lists: Vec<(String, Vec<PathBuf>, PathBuf)> = vec![];
    let mut used = std::collections::HashSet::new();
    for (dir, txt) in &folders {
        let base = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "proyecto".into());
        let mut name = base.clone();
        let mut k = 2;
        while !used.insert(name.clone()) {
            name = format!("{base} ({k})");
            k += 1;
        }
        let mut files = vec![];
        walk(dir, &mut files);
        man.projects.push(ProjectEntry { folder: name.clone(), txt: txt.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), from: txt.to_string_lossy().to_string() });
        lists.push((name, files, dir.clone()));
    }
    let total: u64 = lists.iter().flat_map(|l| l.1.iter()).filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>().max(1);
    let tmp = out.with_extension(format!("{EXT}.part"));
    let file = std::fs::File::create(&tmp).map_err(err)?;
    let mut tar = TarOut { w: std::io::BufWriter::new(file) };
    let res = (|| -> std::io::Result<()> {
        tar.add_bytes(MANIFEST, manifest_json(&man).as_bytes())?;
        if let Ok(s) = std::fs::read(settings_dir.join("ajustes.txt")) {
            tar.add_bytes(SETTINGS, &s)?;
            man.settings = true;
        }
        for d in DATA_FILES {
            if let Ok(s) = std::fs::read(data_dir.join(d)) {
                tar.add_bytes(&format!("datos/{d}"), &s)?;
                man.data.push(d.to_string());
            }
        }
        let mut done = 0u64;
        for (name, files, dir) in &lists {
            for f in files {
                let Ok(rel) = f.strip_prefix(dir) else { continue };
                let rel: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
                tar.add_file(&format!("proyectos/{name}/{}", rel.join("/")), f, &mut |n| {
                    done += n;
                    if let Some(p) = p {
                        p.set(done as f32 / total as f32);
                    }
                })?;
            }
        }
        Ok(())
    })();
    let fin = res.and_then(|_| tar.finish().map(|_| ()));
    if let Err(e) = fin {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    std::fs::rename(&tmp, out).map_err(err)?;
    Ok(man)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Imported {
    pub projects: usize,
    /// already in the library with that name: left as they were
    pub kept: Vec<String>,
    pub settings: bool,
}

fn settings_map(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

/// Unpack a profile here: settings and data replace the current ones (stanzas and own words
/// are joined), projects go into `library` (an existing folder with the same name is kept).
pub(crate) fn import(file: &Path, settings_dir: &Path, data_dir: &Path, library: &Path, p: Option<&Progress>) -> Result<Imported, String> {
    let man = read_manifest(file)?;
    let total = std::fs::metadata(file).map(|m| m.len()).unwrap_or(1).max(1);
    let mut out = Imported::default();
    let mut settings: Option<String> = None;
    let mut data: Vec<(String, Vec<u8>)> = vec![];
    // per folder of the archive: Some(where it goes) or None (kept the one already there)
    let mut dest: std::collections::HashMap<String, Option<PathBuf>> = Default::default();
    let mut done = 0u64;
    read_tar(file, |name, r, size| {
        done += size + 512;
        if let Some(p) = p {
            p.set(done as f32 / total as f32);
        }
        if name == SETTINGS {
            let mut s = String::new();
            r.read_to_string(&mut s)?;
            settings = Some(s);
        } else if let Some(d) = name.strip_prefix("datos/") {
            if DATA_FILES.contains(&d) {
                let mut b = vec![];
                r.read_to_end(&mut b)?;
                data.push((d.to_string(), b));
            }
        } else if let Some(rest) = name.strip_prefix("proyectos/") {
            let Some((folder, inner)) = rest.split_once('/') else { return Ok(true) };
            let target = dest
                .entry(folder.to_string())
                .or_insert_with(|| {
                    let d = safe_join(library, folder)?;
                    if d.exists() {
                        return None;
                    }
                    Some(d)
                })
                .clone();
            if let Some(dir) = target {
                if let Some(path) = safe_join(&dir, inner) {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let mut f = std::fs::File::create(&path)?;
                    std::io::copy(r, &mut f)?;
                }
            }
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    for (folder, d) in &dest {
        match d {
            Some(_) => out.projects += 1,
            None => out.kept.push(folder.clone()),
        }
    }
    out.kept.sort();
    // where each project's .txt is now, and its old folder (for the stanzas)
    let moved: Vec<(String, PathBuf)> = man
        .projects
        .iter()
        .filter_map(|pr| {
            let txt = safe_join(library, &pr.folder)?.join(&pr.txt);
            txt.is_file().then(|| (pr.from.clone(), txt))
        })
        .collect();
    let _ = std::fs::create_dir_all(data_dir);
    for (name, bytes) in data {
        let path = data_dir.join(&name);
        match name.as_str() {
            "estrofas.json" => {
                let parse = |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
                let mut all = std::fs::read(&path).map(|b| parse(&b)).unwrap_or_default();
                for (k, v) in parse(&bytes) {
                    let k = moved
                        .iter()
                        .find_map(|(from, to)| k.strip_prefix(from.as_str()).filter(|r| r.starts_with('#')).map(|r| format!("{}{r}", to.to_string_lossy())))
                        .unwrap_or(k);
                    all.insert(k, v);
                }
                let _ = files::write_json_map(&path, all);
            }
            "palabras_propias.txt" => {
                let mine = std::fs::read_to_string(&path).unwrap_or_default();
                let mut words: Vec<String> = mine.lines().map(std::string::ToString::to_string).filter(|l| !l.trim().is_empty()).collect();
                for w in String::from_utf8_lossy(&bytes).lines() {
                    if !w.trim().is_empty() && !words.iter().any(|x| x == w) {
                        words.push(w.to_string());
                    }
                }
                let _ = files::write_whole(&path, words.join("\n") + "\n");
            }
            _ => {
                let _ = files::write_whole(&path, bytes);
            }
        }
    }
    if let Some(s) = settings {
        let current = std::fs::read_to_string(settings_dir.join("ajustes.txt")).unwrap_or_default();
        let cur = settings_map(&current);
        let get = |m: &[(String, String)], k: &str| m.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default();
        let mut map: Vec<(String, String)> = settings_map(&s);
        // the library: the imported one if it exists on this computer
        let lib = get(&map, "biblioteca");
        let lib = if !lib.is_empty() && Path::new(&lib).is_dir() { lib } else { library.to_string_lossy().to_string() };
        // recent projects: the imported ones (where they are now), then the ones of this computer
        let mut rec: Vec<String> = moved.iter().map(|m| m.1.to_string_lossy().to_string()).collect();
        for r in get(&map, "recientes").split('|').chain(get(&cur, "recientes").split('|')) {
            if !r.is_empty() && Path::new(r).is_file() && !rec.iter().any(|x| x == r) {
                rec.push(r.to_string());
            }
        }
        rec.truncate(8);
        map.retain(|x| x.0 != "biblioteca" && x.0 != "recientes");
        map.push(("biblioteca".into(), lib));
        map.push(("recientes".into(), rec.join("|")));
        map.sort();
        let text: String = map.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        let _ = std::fs::create_dir_all(settings_dir);
        files::write_whole(&settings_dir.join("ajustes.txt"), text).map_err(|e| e.to_string())?;
        out.settings = true;
    }
    Ok(out)
}

/// Copy of the profile before importing another one.
pub(crate) fn backup_path() -> PathBuf {
    crate::config::data_dir().join(format!("perfil_antes_de_importar.{EXT}"))
}

// ------------------------------------------------------------------ App side

/// The sections of the window.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum ProfileTab {
    #[default]
    Export,
    Import,
    Reset,
}

impl ProfileTab {
    const ALL: [ProfileTab; 3] = [ProfileTab::Export, ProfileTab::Import, ProfileTab::Reset];

    fn title(self) -> &'static str {
        match self {
            ProfileTab::Export => t("📤 Exportar"),
            ProfileTab::Import => t("📥 Importar"),
            ProfileTab::Reset => t("🔄 Opciones predeterminadas"),
        }
    }
}

#[derive(Default)]
pub(super) struct ProfileState {
    pub show: bool,
    pub tab: ProfileTab,
    pub with_projects: bool,
    /// recent projects: how many and how much they take (worked out when the window opens)
    pub size: Option<(usize, u64)>,
    /// a profile picked to import, waiting for «Importar»
    pub pending: Option<(PathBuf, Manifest)>,
    /// imported: the settings change when the program starts again
    pub imported: Option<String>,
    /// «Restaurar las opciones predeterminadas»: asking to be sure, and done (not imported)
    pub confirm_reset: bool,
    pub reset: bool,
}

/// What «Restaurar las opciones predeterminadas» keeps: the language, the folders, the
/// players and their microphones, the recent projects and what was already seen or chosen once.
const KEEP_ON_RESET: [&str; 16] = [
    "idioma",
    "biblioteca",
    "recientes",
    "carpeta_juego",
    "carpeta_listas",
    "carpeta_ultrastar",
    "canciones_quitadas",
    "jugadores",
    "jugadores_guardados",
    "microfono",
    "preparar_visto",
    "recorrido_visto",
    "version_ignorada",
    "yt_cookies_archivo",
    "yt_cookies_navegador",
    "yt_po_token",
];

/// The settings that stay after going back to the defaults.
fn kept_settings(c: &crate::config::Config) -> crate::config::Config {
    let mut fresh = crate::config::Config::default();
    for k in KEEP_ON_RESET {
        if let Some(v) = c.get(k) {
            fresh.set(k, v);
        }
    }
    fresh
}

impl App {
    pub(super) fn open_profile(&mut self) {
        self.profile.show = true;
        win::raise("profile_window");
        self.profile.size = None;
    }

    fn export_profile(&mut self) {
        let day = stats::day_of(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
        let Some(mut out) = rfd::FileDialog::new().add_filter(t("Perfil de UltraStarT"), &[EXT]).set_file_name(format!("{} {day}.{EXT}", t("Perfil UltraStarT"))).save_file() else { return };
        if out.extension().is_none_or(|e| e != EXT) {
            out.set_extension(EXT);
        }
        self.save_config();
        let projects = if self.profile.with_projects { self.recents.clone() } else { vec![] };
        self.spawn_free_job(t("Exportando el perfil"), move |p| {
            let r = export(&out, &crate::config::config_dir(), &crate::config::data_dir(), &projects, Some(p))
                .map(|m| tf("Perfil exportado ({} proyectos): {}", &[m.projects.len().to_string(), out.display().to_string()]));
            JobMsg::Profile(r, false)
        });
    }

    fn pick_profile(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter(t("Perfil de UltraStarT"), &[EXT]).pick_file() else { return };
        self.load_pending_profile(path);
    }

    pub(super) fn load_pending_profile(&mut self, path: PathBuf) {
        match read_manifest(&path) {
            Ok(m) => {
                self.profile.pending = Some((path, m));
                self.profile.tab = ProfileTab::Import;
            }
            Err(e) => self.status = tf("Error: {}", &[e]),
        }
    }

    fn import_profile(&mut self) {
        let Some((path, _)) = self.profile.pending.take() else { return };
        self.save_config();
        // from now on nothing writes the settings: the imported ones are used on the next start
        crate::config::lock_writes(true);
        let library = self.library.clone();
        self.spawn_free_job(t("Importando el perfil"), move |p| {
            let (cfg, data) = (crate::config::config_dir(), crate::config::data_dir());
            let _ = std::fs::create_dir_all(&data);
            if let Err(e) = export(&backup_path(), &cfg, &data, &[], None) {
                return JobMsg::Profile(Err(tf("No se pudo guardar una copia del perfil actual: {}", &[e])), true);
            }
            let _ = std::fs::create_dir_all(&library);
            let r = import(&path, &cfg, &data, &library, Some(p)).map(|r| {
                let mut s = tf("Perfil importado: {} proyectos copiados a la biblioteca.", &[r.projects.to_string()]);
                if !r.kept.is_empty() {
                    s.push(' ');
                    s.push_str(&tf("Ya tenías {} con el mismo nombre y se han dejado como estaban: {}", &[r.kept.len().to_string(), r.kept.join(", ")]));
                }
                s
            });
            JobMsg::Profile(r, true)
        });
    }

    /// Back to the default options: a copy of the profile is kept first (undone with «↩ Volver
    /// al perfil de antes»), and the new settings are used when the program starts again.
    fn reset_settings(&mut self) {
        self.save_config();
        let fresh = kept_settings(&self.config);
        crate::config::lock_writes(true);
        self.profile.reset = true;
        self.spawn_free_job(t("Restaurando las opciones predeterminadas"), move |_| {
            let (cfg, data) = (crate::config::config_dir(), crate::config::data_dir());
            let _ = std::fs::create_dir_all(&data);
            if let Err(e) = export(&backup_path(), &cfg, &data, &[], None) {
                return JobMsg::Profile(Err(tf("No se pudo guardar una copia del perfil actual: {}", &[e])), true);
            }
            fresh.save_anyway();
            JobMsg::Profile(Ok(t("Opciones predeterminadas restauradas. Se mantienen el idioma, las carpetas, los jugadores con sus micrófonos y los proyectos recientes; las estadísticas, las medallas y tus palabras del corrector no se tocan.").into()), true)
        });
    }

    pub(super) fn profile_done(&mut self, r: Result<String, String>, imported: bool) {
        match r {
            Ok(s) => {
                if imported {
                    self.profile.imported = Some(s.clone());
                    self.profile.show = true;
                }
                self.status = s;
            }
            Err(e) => {
                if imported {
                    crate::config::lock_writes(false);
                }
                self.profile.reset = false;
                self.status = tf("Error: {}", &[e]);
            }
        }
    }

    fn restart_app(&mut self, ctx: &egui::Context) {
        let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()).or_else(|| std::env::current_exe().ok());
        match exe.map(|e| std::process::Command::new(e).spawn()) {
            Some(Ok(_)) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => self.status = t("No se pudo reiniciar: cierra el programa y ábrelo otra vez").into(),
        }
    }

    pub(super) fn profile_window(&mut self, ctx: &egui::Context) {
        if self.profile.size.is_none() {
            self.profile.size = Some(projects_size(&self.recents));
        }
        let mut open = true;
        Win::new(t("👤 Perfil")).id(egui::Id::new("profile_window")).open(&mut open).collapsible(false).default_size([860.0, 480.0]).show(ctx, |ui| {
            win::roomy_ui(ui);
            if self.profile.imported.is_some() {
                self.profile_imported_ui(ui);
                return;
            }
            let tab = self.profile.tab as u8;
            self.in_two_columns(ui, ("profile_page", tab), Self::profile_sections, Self::profile_page);
        });
        if !open {
            self.profile.show = false;
            self.profile.pending = None;
            self.profile.confirm_reset = false;
        }
    }

    /// Imported or reset: the new settings are used when the program starts again.
    fn profile_imported_ui(&mut self, ui: &mut egui::Ui) {
        let th = self.th;
        let Some(msg) = self.profile.imported.clone() else { return };
        let title = if self.profile.reset { t("✔ Opciones predeterminadas restauradas") } else { t("✔ Perfil importado") };
        kit::head(ui, &th, title, "");
        kit::block(ui, &th, t("Los ajustes nuevos se usan al volver a abrir el programa."), &msg, |ui| {
            ui.add_space(4.0);
            if kit::go(ui, &th, true, t("🔄 Reiniciar ahora")) {
                self.restart_app(&ui.ctx().clone());
            }
        });
    }

    fn profile_sections(&mut self, ui: &mut egui::Ui) {
        for s in ProfileTab::ALL {
            kit::tab(ui, &mut self.profile.tab, s, s.title());
        }
        self.job_ui(ui);
    }

    fn profile_page(&mut self, ui: &mut egui::Ui) {
        let (th, tab, busy) = (self.th, self.profile.tab, self.busy());
        match tab {
            ProfileTab::Export => {
                kit::head(ui, &th, tab.title(), t("Tu perfil: los ajustes (idioma, aspecto, carpetas, proyectos recientes…), las estadísticas del Modo Juego, tus palabras del corrector y las estrofas de la letra. Sirve para hacer una copia o para pasarlo a otro ordenador."));
                let (n, size) = self.profile.size.unwrap_or_default();
                kit::block(ui, &th, "", "", |ui| {
                    ui.checkbox(&mut self.profile.with_projects, tf("Incluir los proyectos recientes: {} ({})", &[n.to_string(), human_size(size)]));
                    ui.label(RichText::new(t("Copia la carpeta de cada uno: notas, audio, vídeo y portada. Puede ocupar mucho.")).color(th.dim));
                    ui.add_space(4.0);
                    if kit::go(ui, &th, !busy, t("📤 Exportar perfil…")) {
                        self.export_profile();
                    }
                });
            }
            ProfileTab::Import => {
                kit::head(ui, &th, tab.title(), t("Trae un perfil guardado antes o de otro ordenador. Antes de cambiar nada ves lo que contiene."));
                if self.profile.pending.is_some() {
                    self.profile_pending_ui(ui);
                    return;
                }
                kit::block(ui, &th, "", "", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if kit::go(ui, &th, !busy, t("📥 Importar perfil…")) {
                            self.pick_profile();
                        }
                        let backup = backup_path();
                        if backup.is_file() && ui.add_enabled(!busy, egui::Button::new(t("↩ Volver al perfil de antes de importar"))).clicked() {
                            self.load_pending_profile(backup);
                        }
                    });
                });
            }
            ProfileTab::Reset => {
                kit::head(ui, &th, tab.title(), t("Vuelve a dejar todas las opciones como vienen al instalar el programa (aspecto, tema, tamaño, volúmenes, Modo Juego, herramientas…). Se mantienen el idioma, las carpetas, los jugadores con sus micrófonos y los proyectos recientes; las estadísticas, las medallas y tus palabras del corrector no se tocan."));
                if !self.profile.confirm_reset {
                    if ui.add_enabled(!busy, egui::Button::new(t("🔄 Restaurar las opciones predeterminadas…"))).clicked() {
                        self.profile.confirm_reset = true;
                    }
                    return;
                }
                kit::notice(ui, crate::theme::warn(), |ui| {
                    ui.label(t("¿Seguro? Antes se guarda una copia de tu perfil, por si quieres volver a él con «↩ Volver al perfil de antes de importar»."));
                    ui.horizontal(|ui| {
                        if kit::go(ui, &th, !busy, t("🔄 Sí, restaurar")) {
                            self.profile.confirm_reset = false;
                            self.reset_settings();
                        }
                        if ui.button(t("Cancelar")).clicked() {
                            self.profile.confirm_reset = false;
                        }
                    });
                });
            }
        }
    }

    /// What the chosen profile brings, before importing it.
    fn profile_pending_ui(&mut self, ui: &mut egui::Ui) {
        let (th, busy) = (self.th, self.busy());
        let Some((path, m)) = self.profile.pending.clone() else { return };
        let made = if m.date.is_empty() { String::new() } else { tf("Hecho el {} con la versión {}", &[m.date.clone(), m.version.clone()]) };
        kit::block(ui, &th, &kit::file_name(&path), &made, |ui| {
            let mut has = vec![];
            if m.settings {
                has.push(t("ajustes").to_string());
            }
            for (file, name) in [("estadisticas_juego.json", t("estadísticas del Modo Juego")), ("palabras_propias.txt", t("palabras del corrector")), ("estrofas.json", t("estrofas")), (super::voicecoach::LOG_FILE, t("progreso de la voz"))] {
                if m.data.iter().any(|d| d == file) {
                    has.push(name.to_string());
                }
            }
            has.push(tf("{} proyectos", &[m.projects.len().to_string()]));
            ui.label(tf("Contiene: {}", &[has.join(", ")]));
            for p in m.projects.iter().take(8) {
                ui.label(RichText::new(format!("• {}", p.folder)).color(th.dim));
            }
        });
        kit::notice(ui, crate::theme::warn(), |ui| {
            ui.label(tf("Tus ajustes actuales se sustituyen (antes se guarda una copia). Los proyectos se copian a tu biblioteca ({}); si ya hay una carpeta con el mismo nombre, se deja la tuya.", &[self.library.display().to_string()]));
        });
        ui.horizontal(|ui| {
            if kit::go(ui, &th, !busy, t("📥 Importar")) {
                self.import_profile();
            }
            if ui.button(t("Cancelar")).clicked() {
                self.profile.pending = None;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_back_to_the_defaults_keeps_what_is_yours() {
        let mut c = crate::config::Config::default();
        c.set("idioma", "en");
        c.set("jugadores", "Ana;Luis");
        c.set("tema", "claro");
        c.set("aspecto_canto", "x");
        let fresh = kept_settings(&c);
        assert_eq!(fresh.get("idioma"), Some("en"));
        assert_eq!(fresh.get("jugadores"), Some("Ana;Luis"));
        assert_eq!(fresh.get("tema"), None);
        assert_eq!(fresh.get("aspecto_canto"), None);
    }

    #[test]
    fn a_profile_goes_out_and_comes_back_in() {
        let root = std::env::temp_dir().join(format!("ust-perfil-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (cfg, data, songs) = (root.join("cfg"), root.join("data"), root.join("canciones"));
        let proj = songs.join("Bruma - Niebla");
        std::fs::create_dir_all(proj.join("extra")).unwrap();
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let txt = proj.join("Bruma - Niebla.txt");
        std::fs::write(&txt, "#TITLE:Niebla\n: 0 4 0 la\nE\n").unwrap();
        // a long name (more than 100 bytes inside the archive)
        let long = format!("{}.ogg", "a".repeat(120));
        std::fs::write(proj.join("extra").join(&long), vec![7u8; 1500]).unwrap();
        std::fs::write(cfg.join("ajustes.txt"), format!("idioma=en\ntema=claro\nbiblioteca=/no/existe\nrecientes={}\n", txt.display())).unwrap();
        std::fs::write(data.join("palabras_propias.txt"), "asturies\n").unwrap();
        // written as real JSON: on Windows the path has «\\», which must be escaped
        std::fs::write(data.join("estrofas.json"), serde_json::json!({ format!("{}#0", txt.display()): [3] }).to_string()).unwrap();
        std::fs::write(data.join("ai-tool.bin"), "no").unwrap();
        let file = root.join(format!("p.{EXT}"));
        let m = export(&file, &cfg, &data, std::slice::from_ref(&txt), None).unwrap();
        assert_eq!(m.projects.len(), 1);
        let back = read_manifest(&file).unwrap();
        assert!(back.settings);
        assert_eq!(back.projects[0].folder, "Bruma - Niebla");
        assert!(!back.data.iter().any(|d| d == "ai-tool.bin"));
        // another computer
        let (cfg2, data2, lib2) = (root.join("cfg2"), root.join("data2"), root.join("lib2"));
        std::fs::create_dir_all(&cfg2).unwrap();
        std::fs::create_dir_all(&data2).unwrap();
        std::fs::write(data2.join("palabras_propias.txt"), "cuélebre\n").unwrap();
        let r = import(&file, &cfg2, &data2, &lib2, None).unwrap();
        assert_eq!(r.projects, 1);
        let new_txt = lib2.join("Bruma - Niebla").join("Bruma - Niebla.txt");
        assert_eq!(std::fs::read_to_string(&new_txt).unwrap(), "#TITLE:Niebla\n: 0 4 0 la\nE\n");
        assert_eq!(std::fs::read(lib2.join("Bruma - Niebla").join("extra").join(&long)).unwrap(), vec![7u8; 1500]);
        let s = std::fs::read_to_string(cfg2.join("ajustes.txt")).unwrap();
        assert!(s.contains("idioma=en") && s.contains("tema=claro"));
        assert!(s.contains(&format!("biblioteca={}", lib2.display())), "{s}");
        assert!(s.contains(&format!("recientes={}", new_txt.display())), "{s}");
        let words = std::fs::read_to_string(data2.join("palabras_propias.txt")).unwrap();
        assert!(words.contains("cuélebre") && words.contains("asturies"));
        let st = std::fs::read_to_string(data2.join("estrofas.json")).unwrap();
        assert!(st.contains(&format!("{}#0", new_txt.display()).replace('\\', "\\\\")), "{st}");
        // a second time the folder is already there: it is kept
        std::fs::write(&new_txt, "mío").unwrap();
        let r = import(&file, &cfg2, &data2, &lib2, None).unwrap();
        assert_eq!((r.projects, r.kept.len()), (0, 1));
        assert_eq!(std::fs::read_to_string(&new_txt).unwrap(), "mío");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn names_cannot_get_out_of_the_library() {
        let b = Path::new("/tmp/lib");
        assert!(safe_join(b, "../x").is_none());
        assert!(safe_join(b, "/etc/passwd").is_none());
        assert!(safe_join(b, "a/../../x").is_none());
        assert!(safe_join(b, "C:\\x").is_none());
        assert_eq!(safe_join(b, "a/b.txt"), Some(PathBuf::from("/tmp/lib/a/b.txt")));
    }
}
