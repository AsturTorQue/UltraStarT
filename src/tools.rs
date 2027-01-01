//! AI helpers: Whisper (lyrics transcription) and Demucs (vocal separation).
//! They can be installed by the app itself into a private folder (no admin rights).

use crate::analysis::Progress;
use crate::i18n::{t, tf};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub line_end: bool,
}

pub type Log = Arc<Mutex<Vec<String>>>;

pub fn push_log(log: &Log, s: &str) {
    if let Ok(mut l) = log.lock() {
        l.push(s.to_string());
        let n = l.len();
        if n > 400 {
            l.drain(0..n - 400);
        }
    }
}

pub fn data_dir() -> PathBuf {
    crate::config::data_dir()
}

pub fn venv_dir() -> PathBuf {
    data_dir().join("ai-tools")
}

fn venv_bin(name: &str) -> PathBuf {
    if cfg!(windows) {
        venv_dir().join("Scripts").join(format!("{name}.exe"))
    } else {
        venv_dir().join("bin").join(name)
    }
}

fn in_path(cmd: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        for cand in [dir.join(cmd), dir.join(format!("{cmd}.exe")), dir.join(format!("{cmd}.cmd"))] {
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// The app's own installation first, then anything on the PATH.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let v = venv_bin(name);
    if v.is_file() {
        return Some(v);
    }
    in_path(name)
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

fn find_uv() -> Option<PathBuf> {
    in_path("uv").or_else(|| {
        [home().join(".local/bin/uv"), home().join(".cargo/bin/uv"), home().join(".local/bin/uv.exe"), home().join(".cargo/bin/uv.exe"), own_uv()]
            .into_iter()
            .find(|p| p.is_file())
    })
}

/// The uv the app downloads by itself when there is none (and no Python either).
fn own_uv() -> PathBuf {
    data_dir().join("uv").join(exe_name("uv"))
}

/// Download uv, which installs Python by itself: nothing has to be installed by hand first.
fn install_uv(log: &Log, progress: &Progress) -> Result<PathBuf, String> {
    let arm = cfg!(target_arch = "aarch64");
    let file = if cfg!(windows) {
        if arm { "uv-aarch64-pc-windows-msvc.zip" } else { "uv-x86_64-pc-windows-msvc.zip" }
    } else if cfg!(target_os = "macos") {
        if arm { "uv-aarch64-apple-darwin.tar.gz" } else { "uv-x86_64-apple-darwin.tar.gz" }
    } else if arm {
        "uv-aarch64-unknown-linux-gnu.tar.gz"
    } else {
        "uv-x86_64-unknown-linux-gnu.tar.gz"
    };
    let url = format!("https://github.com/astral-sh/uv/releases/latest/download/{file}");
    let dl = data_dir().join("uv-download");
    let _ = std::fs::remove_dir_all(&dl);
    std::fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
    push_log(log, t("No hay Python ni uv: se descarga uv, que instala su propio Python (unos 20 MB)…"));
    let archive = dl.join(file);
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-L", "--fail", "-o"]).arg(&archive).arg(&url);
    run_streaming(c, log, Some((progress, 0.01, 0.05))).map_err(|_| t("No se pudo descargar uv. Comprueba la conexión a internet.").to_string())?;
    let mut c = Command::new(if cfg!(windows) { "tar.exe" } else { "tar" });
    c.arg("-xf").arg(&archive).arg("-C").arg(&dl);
    run_streaming(c, log, None).map_err(|e| tf("No se pudo descomprimir uv: {}", &[e]))?;
    let found = find_file(&dl, &exe_name("uv")).ok_or_else(|| t("No se pudo descomprimir uv").to_string())?;
    let target = own_uv();
    std::fs::create_dir_all(target.parent().unwrap_or(&dl)).map_err(|e| e.to_string())?;
    std::fs::copy(&found, &target).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::remove_dir_all(&dl);
    Ok(target)
}

/// `p` is a Python that really runs. (Windows has fake «python.exe» shortcuts in WindowsApps
/// that only open the Microsoft Store.)
fn python_works(p: &Path) -> bool {
    if p.to_string_lossy().to_lowercase().contains("windowsapps") {
        return false;
    }
    let mut c = Command::new(p);
    c.arg("--version").stdout(Stdio::null()).stderr(Stdio::null());
    crate::files::quiet(&mut c);
    c.status().map(|s| s.success()).unwrap_or(false)
}

fn find_python() -> Option<PathBuf> {
    // every folder of the PATH, not just the first match: the fake one often comes first
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    for c in ["python3.12", "python3.11", "python3", "python", "py"] {
        for dir in &dirs {
            for cand in [dir.join(c), dir.join(format!("{c}.exe"))] {
                if cand.is_file() && python_works(&cand) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

/// Run a command, streaming its output into the log and turning "NN%" into progress.
fn run_streaming(cmd: Command, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<(), String> {
    run_streaming_with(cmd, log, progress, &parse_percent, true)
}

/// Run a program, showing its output in the log and moving the progress bar with `parse`.
fn run_streaming_with(mut cmd: Command, log: &Log, progress: Option<(&Progress, f32, f32)>, parse: &dyn Fn(&str) -> Option<f32>, log_progress: bool) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.env("PYTHONUNBUFFERED", "1");
    if ai_device() == AiDevice::Cpu {
        // «Procesador»: the AIs don't see the graphics card at all
        cmd.env("CUDA_VISIBLE_DEVICES", "").env("HIP_VISIBLE_DEVICES", "");
    }
    crate::files::quiet(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel::<(String, bool)>();
    let mut readers = vec![];
    let streams: Vec<Box<dyn Read + Send>> = vec![Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    for mut src in streams {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            // bytes until the line ends: a letter with an accent may come in two pieces
            let mut line: Vec<u8> = vec![];
            let send = |line: &mut Vec<u8>, newline: bool| {
                let text = crate::textenc::from_program(line);
                line.clear();
                if !text.trim().is_empty() {
                    let _ = tx.send((text, newline));
                }
            };
            loop {
                let n = match src.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        send(&mut line, b == b'\n');
                    } else {
                        line.push(b);
                    }
                }
            }
            send(&mut line, true);
        }));
    }
    drop(tx);
    // (the log is shared with the downloads in the background: what this one said last is kept)
    let mut last = String::new();
    for (line, newline) in rx {
        let pct = parse(&line);
        if newline && !line.trim().is_empty() {
            last = line.trim().to_string();
        }
        if let (Some((p, a, b)), Some(v)) = (progress, pct) {
            p.set(a + (b - a) * v / 100.0);
        }
        let progress_kv = !log_progress && line.contains('=') && !line.contains(' ');
        if (newline && log_progress) || (pct.is_none() && !progress_kv) {
            push_log(log, line.trim_end());
        }
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(if last.is_empty() { tf("terminó con un error ({})", &[status.to_string()]) } else { last })
    }
}

fn parse_percent(s: &str) -> Option<f32> {
    let idx = s.find('%')?;
    let digits: String = s[..idx].chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<f32>().ok().filter(|v| *v <= 100.0)
}

/// Just what's needed to tell the lead voice from backing vocals. It shares PyTorch with Demucs,
/// and its torchvision has to be the one of that PyTorch (with a newer one, the fast choir model
/// fails: «operator torchvision::nms does not exist»).
pub const KARAOKE_PACKAGES: [&str; 6] = ["audio-separator[cpu]", "audioread", "soundfile", "torch<2.9", "torchaudio<2.9", "torchvision<0.24"];

/// Install (or update) only Demucs.
pub fn install_demucs(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install(&["demucs", "torch<2.9", "torchaudio<2.9", "soundfile"], log, progress)?;
    find_tool("demucs").map(|_| push_log(log, t("✔ Listo: Demucs instalado"))).ok_or_else(|| t("La instalación terminó pero no se encuentran los programas").to_string())
}

/// Install (or update) only Whisper.
pub fn install_whisper(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install(&["openai-whisper", "torch<2.9", "torchaudio<2.9"], log, progress)?;
    find_tool("whisper").map(|_| push_log(log, t("✔ Listo: Whisper instalado"))).ok_or_else(|| t("La instalación terminó pero no se encuentran los programas").to_string())
}

/// Install only the lead / backing vocals separator.
pub fn install_karaoke(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install(&KARAOKE_PACKAGES, log, progress)?;
    find_tool("audio-separator").map(|_| ()).ok_or_else(|| t("La instalación terminó pero no se encuentran los programas").to_string())
}

fn pip_install(pkgs: &[&str], log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install_in(&venv_dir(), pkgs, log, progress)?;
    // the PyTorch of PyPI isn't the right one for every card (AMD on Linux, NVIDIA on Windows):
    // then the one for this computer's card goes in
    if torch_index().is_some() && torch_kind().is_some_and(|k| Some(k.as_str()) != torch_kind_wanted()) {
        torch_from(torch_index(), log, progress)?;
    }
    remember_torch_kind();
    Ok(())
}

// ---------------------------------------------------------------- graphics card

/// Who made the graphics card the AIs could use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Unknown,
}

pub struct GpuInfo {
    pub vendor: GpuVendor,
    /// its name, as the system gives it
    pub name: String,
}

impl GpuInfo {
    /// Demucs, Whisper and CREPE can run on it (with the right PyTorch).
    pub fn usable(&self) -> bool {
        (self.vendor == GpuVendor::Nvidia && cfg!(any(target_os = "linux", windows))) || (self.vendor == GpuVendor::Amd && cfg!(target_os = "linux"))
    }
}

/// The graphics card of this computer (the best one if there are several), looked up once.
pub fn gpu() -> &'static GpuInfo {
    static G: std::sync::OnceLock<GpuInfo> = std::sync::OnceLock::new();
    G.get_or_init(detect_gpu)
}

fn vendor_of_name(name: &str) -> GpuVendor {
    let l = name.to_lowercase();
    if l.contains("nvidia") || l.contains("geforce") || l.contains("quadro") || l.contains("rtx") {
        GpuVendor::Nvidia
    } else if l.contains("amd") || l.contains("radeon") || l.contains("ati ") {
        GpuVendor::Amd
    } else if l.contains("intel") {
        GpuVendor::Intel
    } else if l.contains("apple") {
        GpuVendor::Apple
    } else {
        GpuVendor::Unknown
    }
}

fn detect_gpu() -> GpuInfo {
    let mut found: Vec<GpuInfo> = vec![];
    if cfg!(target_os = "linux") {
        // every card the kernel knows: /sys/class/drm/cardN/device/vendor
        if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !n.starts_with("card") || n.contains('-') {
                    continue;
                }
                let dev = e.path().join("device");
                let vendor = match std::fs::read_to_string(dev.join("vendor")).unwrap_or_default().trim() {
                    "0x10de" => GpuVendor::Nvidia,
                    "0x1002" => GpuVendor::Amd,
                    "0x8086" => GpuVendor::Intel,
                    _ => continue,
                };
                let name = std::fs::read_to_string(dev.join("product_name")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                found.push(GpuInfo { vendor, name: name.unwrap_or_default() });
            }
        }
        // NVIDIA's driver says the model
        if let Ok(rd) = std::fs::read_dir("/proc/driver/nvidia/gpus") {
            for e in rd.flatten() {
                let info = std::fs::read_to_string(e.path().join("information")).unwrap_or_default();
                if let Some(m) = info.lines().find_map(|l| l.strip_prefix("Model:")) {
                    if let Some(g) = found.iter_mut().find(|g| g.vendor == GpuVendor::Nvidia && g.name.is_empty()) {
                        g.name = m.trim().to_string();
                    }
                }
            }
        }
    } else if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-Command", "(Get-CimInstance Win32_VideoController).Name"]);
        crate::files::quiet(&mut c);
        if let Ok(o) = c.output() {
            for l in crate::textenc::from_program(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()) {
                found.push(GpuInfo { vendor: vendor_of_name(l), name: l.to_string() });
            }
        }
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        found.push(GpuInfo { vendor: GpuVendor::Apple, name: "Apple Silicon".into() });
    }
    // the most useful one first: NVIDIA, AMD, Intel
    let rank = |v: GpuVendor| match v {
        GpuVendor::Nvidia => 0,
        GpuVendor::Amd => 1,
        GpuVendor::Apple => 2,
        GpuVendor::Intel => 3,
        GpuVendor::Unknown => 4,
    };
    found.sort_by_key(|g| rank(g.vendor));
    let mut g = found.into_iter().next().unwrap_or(GpuInfo { vendor: GpuVendor::Unknown, name: String::new() });
    if g.name.is_empty() {
        g.name = match g.vendor {
            GpuVendor::Nvidia => "NVIDIA",
            GpuVendor::Amd => "AMD",
            GpuVendor::Intel => "Intel",
            GpuVendor::Apple => "Apple",
            GpuVendor::Unknown => "",
        }
        .to_string();
    }
    g
}

/// What the AIs run on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AiDevice {
    /// the graphics card if it can be used, if not the processor
    Auto,
    Gpu,
    Cpu,
}

impl AiDevice {
    pub fn key(self) -> &'static str {
        match self {
            AiDevice::Auto => "auto",
            AiDevice::Gpu => "gpu",
            AiDevice::Cpu => "cpu",
        }
    }
    pub fn from_key(s: &str) -> AiDevice {
        match s {
            "gpu" => AiDevice::Gpu,
            "cpu" => AiDevice::Cpu,
            _ => AiDevice::Auto,
        }
    }
}

static AI_DEVICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_ai_device(d: AiDevice) {
    AI_DEVICE.store(d as u8, std::sync::atomic::Ordering::Relaxed);
}

pub fn ai_device() -> AiDevice {
    match AI_DEVICE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => AiDevice::Gpu,
        2 => AiDevice::Cpu,
        _ => AiDevice::Auto,
    }
}

/// The device to name to Demucs / Whisper / WhisperX: None = let them choose.
fn forced_device() -> Option<&'static str> {
    match ai_device() {
        AiDevice::Cpu => Some("cpu"),
        // (PyTorch calls AMD cards «cuda» too)
        AiDevice::Gpu if gpu().usable() => Some("cuda"),
        _ => None,
    }
}

/// PyTorch for each card. Keep it at the version the other tools need.
const ROCM_INDEX: &str = "https://download.pytorch.org/whl/rocm6.4";
const CUDA_INDEX: &str = "https://download.pytorch.org/whl/cu128";
const TORCH_PINNED: [&str; 3] = ["torch==2.8.*", "torchaudio==2.8.*", "torchvision==0.23.*"];

/// Where this computer's card gets its PyTorch, when PyPI's isn't the right one.
fn torch_index() -> Option<&'static str> {
    match gpu().vendor {
        GpuVendor::Amd if cfg!(target_os = "linux") => Some(ROCM_INDEX),
        GpuVendor::Nvidia if cfg!(windows) => Some(CUDA_INDEX),
        _ => None,
    }
}

/// The kind of PyTorch this card needs: "hip" (AMD) or "cuda" (NVIDIA); None = any.
fn torch_kind_wanted() -> Option<&'static str> {
    match gpu().vendor {
        GpuVendor::Amd if cfg!(target_os = "linux") => Some("hip"),
        GpuVendor::Nvidia if cfg!(any(target_os = "linux", windows)) => Some("cuda"),
        _ => None,
    }
}

/// The kind of PyTorch installed: "hip", "cuda" or "cpu" (None: there is none).
fn torch_kind() -> Option<String> {
    let mut c = Command::new(venv_python());
    c.args(["-c", "import torch; print('hip' if torch.version.hip else ('cuda' if torch.version.cuda else 'cpu'))"]);
    crate::files::quiet(&mut c);
    let o = c.output().ok().filter(|o| o.status.success())?;
    Some(crate::textenc::from_program(&o.stdout).trim().to_string())
}

fn torch_kind_file() -> PathBuf {
    venv_dir().join("pytorch-tipo.txt")
}

fn remember_torch_kind() {
    if let Some(k) = torch_kind() {
        let _ = std::fs::write(torch_kind_file(), k);
    }
}

/// The installed PyTorch doesn't fit this computer's card (as last seen): it can be prepared.
pub fn torch_needs_card() -> bool {
    let Some(want) = torch_kind_wanted() else { return false };
    if !venv_python().is_file() {
        return false;
    }
    std::fs::read_to_string(torch_kind_file()).map(|k| k.trim() != want).unwrap_or(true)
}

/// Put in the PyTorch for this computer's graphics card (Demucs, Whisper and CREPE use it).
pub fn prepare_torch(log: &Log, progress: &Progress) -> Result<(), String> {
    if !venv_python().is_file() {
        return Err(t("Primero instala Demucs, Whisper o CREPE").to_string());
    }
    torch_from(torch_index(), log, progress)?;
    remember_torch_kind();
    // what PyTorch sees now
    let mut c = Command::new(venv_python());
    c.args(["-c", "import torch; ok = torch.cuda.is_available(); print('PyTorch', torch.__version__, '· GPU:', torch.cuda.get_device_name(0) if ok else '— (CPU)')"]);
    let _ = run_streaming(c, log, None);
    push_log(log, t("✔ Listo: PyTorch preparado para tu GPU"));
    Ok(())
}

/// Reinstall PyTorch from `index` (a card's own) or from PyPI.
fn torch_from(index: Option<&str>, log: &Log, progress: &Progress) -> Result<(), String> {
    push_log(log, t("Descargando el PyTorch para tu GPU (varios GB)…"));
    progress.set(0.05);
    let mut c = if let Some(uv) = find_uv() {
        let mut c = Command::new(uv);
        c.args(["pip", "install", "--python"]).arg(venv_dir()).args(["--reinstall-package", "torch", "--reinstall-package", "torchaudio", "--reinstall-package", "torchvision"]);
        c
    } else {
        let mut c = Command::new(venv_python());
        c.args(["-m", "pip", "install", "--force-reinstall"]);
        c
    };
    if let Some(i) = index {
        // uv looks at the extra index first; pip takes the highest version of both
        // («2.8.0+rocm» is above PyPI's «2.8.0»): PyTorch comes from the card's, the rest from PyPI
        c.args(["--extra-index-url", i]);
    }
    c.args(TORCH_PINNED);
    run_streaming(c, log, Some((progress, 0.05, 0.95))).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    progress.set(1.0);
    Ok(())
}

/// Create (or reuse) a Python 3.12 environment in `dir` and install `pkgs` there.
fn pip_install_in(dir: &Path, pkgs: &[&str], log: &Log, progress: &Progress) -> Result<(), String> {
    let dir = dir.to_path_buf();
    let _ = std::fs::create_dir_all(data_dir());
    push_log(log, &tf("Carpeta de instalación: {}", &[dir.display().to_string()]));
    progress.set(0.03);
    // no uv and no Python that works: uv is downloaded, and it brings its own Python
    let uv = match find_uv() {
        Some(uv) => Some(uv),
        None if find_python().is_none() => Some(install_uv(log, progress)?),
        None => None,
    };
    if let Some(uv) = uv {
        push_log(log, t("Usando uv para crear un entorno de Python 3.12…"));
        let mut c = Command::new(&uv);
        c.args(["venv", "--allow-existing", "--python", "3.12"]).arg(&dir);
        // a Python it has to download goes inside the app's folder too
        c.env("UV_PYTHON_INSTALL_DIR", data_dir().join("python"));
        run_streaming(c, log, None).map_err(|e| tf("No se pudo crear el entorno: {}", &[e]))?;
        progress.set(0.15);
        push_log(log, &tf("Descargando e instalando {} (puede tardar varios minutos)…", &[pkgs.join(", ")]));
        let mut c = Command::new(&uv);
        c.args(["pip", "install", "--upgrade", "--python"]).arg(&dir).args(pkgs);
        run_streaming(c, log, Some((progress, 0.15, 0.95))).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    } else {
        let py = find_python().ok_or_else(|| t("No se encontró Python. Instala Python 3.10–3.12 desde python.org y vuelve a intentarlo.").to_string())?;
        push_log(log, &tf("Usando {}", &[py.display().to_string()]));
        let mut c = Command::new(&py);
        if py.file_stem().map(|s| s == "py").unwrap_or(false) {
            c.arg("-3.12");
        }
        c.args(["-m", "venv"]).arg(&dir);
        run_streaming(c, log, None).map_err(|e| tf("No se pudo crear el entorno: {}", &[e]))?;
        progress.set(0.15);
        let vpy = if cfg!(windows) { dir.join("Scripts").join("python.exe") } else { dir.join("bin").join("python") };
        let mut c = Command::new(&vpy);
        c.args(["-m", "pip", "install", "--upgrade", "pip"]);
        let _ = run_streaming(c, log, None);
        push_log(log, &tf("Descargando e instalando {} (puede tardar varios minutos)…", &[pkgs.join(", ")]));
        let mut c = Command::new(&vpy);
        c.args(["-m", "pip", "install", "--upgrade"]).args(pkgs);
        run_streaming(c, log, Some((progress, 0.15, 0.95))).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    }
    progress.set(1.0);
    Ok(())
}

// ---------------------------------------------------------------- CREPE and WhisperX

/// Python of the app's AI environment.
fn venv_python() -> PathBuf {
    if cfg!(windows) {
        venv_dir().join("Scripts").join("python.exe")
    } else {
        venv_dir().join("bin").join("python")
    }
}

fn crepe_marker() -> PathBuf {
    venv_dir().join("crepe-instalado.txt")
}

/// CREPE (torchcrepe) is installed in the AI environment.
pub fn has_crepe() -> bool {
    crepe_marker().is_file() && venv_python().is_file()
}

/// Install CREPE in the same environment as Demucs (it uses the same PyTorch).
pub fn install_crepe(log: &Log, progress: &Progress) -> Result<(), String> {
    // keep PyTorch inside the versions Demucs works with
    pip_install(&["torchcrepe", "soundfile", "torch<2.9", "torchaudio<2.9"], log, progress)?;
    let mut c = Command::new(venv_python());
    c.args(["-c", "import torchcrepe; print('torchcrepe', torchcrepe.__name__)"]);
    run_streaming(c, log, None).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    std::fs::write(crepe_marker(), "ok").map_err(|e| e.to_string())?;
    push_log(log, t("✔ Listo: CREPE instalado"));
    Ok(())
}

/// Pitch of the voice found by CREPE.
pub struct CrepePitch {
    /// Hz per frame (0 = nothing)
    pub hz: Vec<f32>,
    /// how sure CREPE is that there is a clear pitch (0..1)
    pub periodicity: Vec<f32>,
    /// seconds between frames (frame k is centred at k * hop)
    pub hop: f64,
}

const CREPE_SCRIPT: &str = r#"
import sys, numpy as np, soundfile as sf, torch, torchcrepe
wav, out, model = sys.argv[1], sys.argv[2], sys.argv[3]
audio, sr = sf.read(wav, dtype='float32', always_2d=True)
audio = audio.mean(axis=1)
device = 'cuda' if torch.cuda.is_available() else 'cpu'
hop = sr // 100
chunk = sr * 20
pitches, pers = [], []
n = len(audio)
pos = 0
while pos < n:
    piece = audio[pos:pos + chunk]
    x = torch.tensor(piece)[None]
    p, per = torchcrepe.predict(x, sr, hop, 50.0, 1100.0, model, return_periodicity=True,
                                batch_size=512, device=device, pad=True,
                                decoder=torchcrepe.decode.viterbi)
    per = torchcrepe.filter.median(per, 3)
    k = (len(piece) + hop - 1) // hop
    pitches.append(p[0].cpu().numpy()[:k]); pers.append(per[0].cpu().numpy()[:k])
    pos += chunk
    print('%d%%' % min(100, pos * 100 // max(n, 1)), flush=True)
p = np.concatenate(pitches); per = np.concatenate(pers)
with open(out, 'w') as f:
    for a, b in zip(p, per):
        f.write('%.2f %.3f\n' % (a, b))
"#;

// ---------------------------------------------------------------- RMVPE

/// RMVPE lives in its own small environment (ONNX, no PyTorch), with its model next to it.
fn rmvpe_dir() -> PathBuf {
    data_dir().join("rmvpe")
}

fn rmvpe_python() -> PathBuf {
    if cfg!(windows) {
        rmvpe_dir().join("Scripts").join("python.exe")
    } else {
        rmvpe_dir().join("bin").join("python")
    }
}

fn rmvpe_model() -> PathBuf {
    rmvpe_dir().join("rmvpe.onnx")
}

/// RMVPE is installed and its model downloaded.
pub fn has_rmvpe() -> bool {
    rmvpe_python().is_file() && std::fs::metadata(rmvpe_model()).map(|m| m.len() > 100_000_000).unwrap_or(false)
}

/// Install RMVPE (rmvpe-onnx) and download its model (about 360 MB).
pub fn install_rmvpe(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install_in(&rmvpe_dir(), &["rmvpe-onnx", "soundfile"], log, progress)?;
    push_log(log, t("Descargando el modelo de RMVPE (unos 360 MB)…"));
    let mut c = Command::new(rmvpe_python());
    c.arg("-c").arg("import sys; from rmvpe_onnx import RMVPE; RMVPE(model_path=sys.argv[1], device='cpu'); print('ok')").arg(rmvpe_model());
    run_streaming(c, log, None).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    if !has_rmvpe() {
        return Err(t("La instalación terminó pero no se encuentran los programas").to_string());
    }
    push_log(log, t("✔ Listo: RMVPE instalado"));
    Ok(())
}

// ---------------------------------------------------------------- kanji → kana (pykakasi)

/// pykakasi (a small dictionary of kanji readings) lives in its own environment.
fn kakasi_dir() -> PathBuf {
    data_dir().join("romaji")
}

fn kakasi_python() -> PathBuf {
    if cfg!(windows) {
        kakasi_dir().join("Scripts").join("python.exe")
    } else {
        kakasi_dir().join("bin").join("python")
    }
}

pub fn has_kakasi() -> bool {
    kakasi_python().is_file() && kakasi_dir().join("instalado.txt").is_file()
}

/// Install pykakasi (about 20 MB), to read the kanji of Japanese lyrics.
pub fn install_kakasi(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install_in(&kakasi_dir(), &["pykakasi"], log, progress)?;
    let mut c = Command::new(kakasi_python());
    c.args(["-c", "import pykakasi; pykakasi.kakasi(); print('ok')"]);
    run_streaming(c, log, None).map_err(|e| tf("La instalación falló: {}", &[e]))?;
    std::fs::write(kakasi_dir().join("instalado.txt"), "ok").map_err(|e| e.to_string())?;
    push_log(log, t("✔ Listo: diccionario de kanji instalado"));
    Ok(())
}

/// Lines with kanji → the same lines in kana. `words`: split the words with spaces (for whole
/// lyrics lines; not for the text of single notes).
pub fn kanji_to_kana(lines: &[String], words: bool) -> Result<Vec<String>, String> {
    if !has_kakasi() {
        return Err(t("Falta el diccionario de kanji").to_string());
    }
    let dir = temp_work_dir("romaji");
    let script = dir.join("kana.py");
    let input = dir.join("entrada.txt");
    std::fs::write(&script, crate::romanize::KAKASI_SCRIPT).map_err(|e| e.to_string())?;
    std::fs::write(&input, lines.join("\n")).map_err(|e| e.to_string())?;
    let mut c = Command::new(kakasi_python());
    quiet(&mut c);
    c.arg(&script).arg(if words { "1" } else { "0" }).env("PYTHONIOENCODING", "utf-8");
    c.stdin(std::process::Stdio::from(std::fs::File::open(&input).map_err(|e| e.to_string())?));
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(crate::textenc::from_program(&out.stderr).lines().last().unwrap_or("").to_string());
    }
    let text = crate::textenc::from_program(&out.stdout).replace('\r', "");
    let mut res: Vec<String> = text.split('\n').map(std::string::ToString::to_string).collect();
    res.truncate(lines.len());
    if res.len() != lines.len() {
        return Err(t("La conversión de los kanji no ha devuelto todas las líneas").to_string());
    }
    Ok(res)
}

const RMVPE_SCRIPT: &str = r#"
import sys, numpy as np, soundfile as sf
from rmvpe_onnx import RMVPE
wav, out, model = sys.argv[1], sys.argv[2], sys.argv[3]
audio, sr = sf.read(wav, dtype='float32', always_2d=True)
audio = audio.mean(axis=1)
r = RMVPE(model_path=model)
hop = sr // 100
chunk = sr * 20
ctx = sr
n = len(audio)
total = (n + hop - 1) // hop
f0, conf = [], []
pos = 0
while pos < n:
    a = max(0, pos - ctx)
    piece = audio[a:min(n, pos + chunk + ctx)]
    _, f, c, _ = r.predict(piece, sr)
    skip = (pos - a) // hop
    k = min(chunk // hop, total - pos // hop)
    f0.append(np.asarray(f)[skip:skip + k]); conf.append(np.asarray(c)[skip:skip + k])
    pos += chunk
    print('%d%%' % min(100, pos * 100 // max(n, 1)), flush=True)
f = np.concatenate(f0); c = np.concatenate(conf)
# RMVPE is very sure on voice (0.9) and ~0 elsewhere: soft voices from 0.3 count as voiced
c = np.clip(c * 1.5, 0.0, 1.0)
with open(out, 'w') as fh:
    for a, b in zip(f, c):
        fh.write('%.2f %.3f\n' % (a, b))
"#;

/// Find the pitch with an AI: "tiny" / "full" (CREPE models) or "rmvpe".
/// Both give the same thing: Hz and how sure, every 10 ms.
pub fn pitch_ai(mono: &[f32], sr: u32, engine: &str, log: &Log, progress: &Progress) -> Result<CrepePitch, String> {
    let rmvpe = engine == "rmvpe";
    let name = if rmvpe { "RMVPE" } else { "CREPE" };
    if !(if rmvpe { has_rmvpe() } else { has_crepe() }) {
        return Err(tf("{} no está instalado. Instálalo en Herramientas → Herramientas de IA local y dependencias.", &[name.to_string()]));
    }
    let dir = temp_work_dir(if rmvpe { "rmvpe" } else { "crepe" });
    let wav = dir.join("voz.wav");
    let out = dir.join("tono.txt");
    let script = dir.join("tono.py");
    // both work at 16 kHz: send them that, it's much smaller
    let x = crate::analysis::resample_to(mono, sr, 16000);
    crate::audio::write_wav(&wav, &x, 16000).map_err(|e| e.to_string())?;
    std::fs::write(&script, if rmvpe { RMVPE_SCRIPT } else { CREPE_SCRIPT }).map_err(|e| e.to_string())?;
    let c = if rmvpe {
        let mut c = Command::new(rmvpe_python());
        c.arg(&script).arg(&wav).arg(&out).arg(rmvpe_model());
        c
    } else {
        let mut c = Command::new(venv_python());
        c.arg(&script).arg(&wav).arg(&out).arg(engine);
        c
    };
    let what = if rmvpe { name.to_string() } else { format!("{name} {engine}") };
    push_log(log, &tf("Detectando el tono con {}…", &[what]));
    run_streaming_with(c, log, Some((progress, 0.0, 1.0)), &parse_percent, false).map_err(|e| tf("{} falló: {}", &[name.to_string(), e]))?;
    let txt = std::fs::read_to_string(&out).map_err(|e| tf("No se encontró el resultado de {}: {}", &[name.to_string(), e.to_string()]))?;
    let _ = std::fs::remove_dir_all(&dir);
    let res = parse_crepe(&txt);
    if res.hz.is_empty() {
        return Err(tf("{} no devolvió ningún tono", &[name.to_string()]));
    }
    Ok(res)
}

fn parse_crepe(txt: &str) -> CrepePitch {
    let mut hz = vec![];
    let mut periodicity = vec![];
    for l in txt.lines() {
        let mut it = l.split_whitespace().map(|v| v.parse::<f32>().unwrap_or(0.0));
        if let (Some(a), Some(b)) = (it.next(), it.next()) {
            hz.push(if a.is_finite() { a } else { 0.0 });
            periodicity.push(if b.is_finite() { b } else { 0.0 });
        }
    }
    CrepePitch { hz, periodicity, hop: 0.01 }
}

pub fn whisperx_dir() -> PathBuf {
    data_dir().join("ai-whisperx")
}

/// WhisperX: the app's own installation (it has its own environment), then the PATH.
pub fn find_whisperx() -> Option<PathBuf> {
    let v = if cfg!(windows) { whisperx_dir().join("Scripts").join("whisperx.exe") } else { whisperx_dir().join("bin").join("whisperx") };
    if v.is_file() {
        return Some(v);
    }
    in_path("whisperx")
}

/// Install WhisperX in an environment of its own, so its PyTorch can't break Demucs.
pub fn install_whisperx(log: &Log, progress: &Progress) -> Result<(), String> {
    pip_install_in(&whisperx_dir(), &["whisperx"], log, progress)?;
    if find_whisperx().is_some() {
        push_log(log, t("✔ Listo: WhisperX instalado"));
        Ok(())
    } else {
        Err(t("La instalación terminó pero no se encuentran los programas").to_string())
    }
}

/// Let Whisper / WhisperX find the app's own ffmpeg (they read the audio with it).
fn add_ffmpeg_to_path(cmd: &mut Command) {
    let dir = ffmpeg_local_dir();
    if dir.join(exe_name("ffmpeg")).is_file() {
        let mut paths = vec![dir];
        if let Some(p) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&p));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
}

/// AI models to isolate the voice: Demucs, or RoFormer models run with audio-separator (the
/// newest ones: cleaner voice, fewer leftovers of the instruments, a bit slower).
pub const VOCAL_MODELS: [(&str, &str); 5] = [
    ("htdemucs", "Demucs — Equilibrado"),
    ("htdemucs_ft", "Demucs — Mejor calidad (4× más lento)"),
    ("mdx_extra", "Demucs — Alternativo"),
    ("vocals_mel_band_roformer.ckpt", "RoFormer — La voz más limpia (recomendado)"),
    ("mel_band_roformer_kim_ft_unwa.ckpt", "RoFormer — Alternativo (Kim FT)"),
];

/// The sizes of Whisper, from the fastest to the most accurate.
pub const WHISPER_MODELS: [&str; 6] = ["tiny", "base", "small", "medium", "large-v3", "turbo"];

fn whisperx_python() -> PathBuf {
    if cfg!(windows) { whisperx_dir().join("Scripts").join("python.exe") } else { whisperx_dir().join("bin").join("python") }
}

/// Installed by the app itself (not found elsewhere in the system): its models can be downloaded
/// ahead, with its own Python.
pub fn is_ours(tool: &str) -> bool {
    match tool {
        "whisperx" => whisperx_python().is_file(),
        _ => venv_bin(tool).is_file(),
    }
}

/// Download a model of an AI tool now, where the tool itself will look for it later.
pub fn download_model(tool: &str, model: &str, log: &Log, progress: &Progress) -> Result<(), String> {
    push_log(log, &tf("Descargando el modelo {}…", &[model.to_string()]));
    let python = |exe: PathBuf, code: &str| {
        let mut c = Command::new(exe);
        c.args(["-I", "-X", "utf8", "-c", code, model]);
        c
    };
    let cmd = match tool {
        "demucs" => python(venv_python(), "import sys; from demucs.pretrained import get_model; get_model(sys.argv[1])"),
        "whisper" => python(
            venv_python(),
            "import os, sys, whisper; base = os.getenv('XDG_CACHE_HOME', os.path.join(os.path.expanduser('~'), '.cache')); whisper._download(whisper._MODELS[sys.argv[1]], os.path.join(base, 'whisper'), False)",
        ),
        "whisperx" => python(whisperx_python(), "import sys; from faster_whisper.utils import download_model; download_model(sys.argv[1])"),
        _ => {
            let exe = find_tool("audio-separator").ok_or_else(|| t("El separador con IA (audio-separator) no está instalado").to_string())?;
            let mut c = Command::new(exe);
            c.args(["--download_model_only", "-m", model, "--model_file_dir"]).arg(data_dir().join("separator-models"));
            c
        }
    };
    run_streaming(cmd, log, Some((progress, 0.02, 0.99)))?;
    push_log(log, &tf("✔ Modelo {} descargado", &[model.to_string()]));
    Ok(())
}

/// RoFormer models run with audio-separator; the rest with Demucs.
pub fn is_roformer(model: &str) -> bool {
    model.ends_with(".ckpt")
}

/// Friendly name of a model to isolate the voice.
pub fn vocal_model_name(model: &str) -> &'static str {
    VOCAL_MODELS.iter().find(|m| m.0 == model).map(|m| t(m.1)).unwrap_or("Demucs")
}

/// Isolate the voice with a RoFormer model. Returns (voice, music).
pub fn roformer(audio: &Path, model: &str, log: &Log, progress: &Progress) -> Result<(PathBuf, Option<PathBuf>), String> {
    let exe = find_tool("audio-separator").ok_or_else(|| t("El separador con IA (audio-separator) no está instalado").to_string())?;
    let out = temp_work_dir("voz-ia");
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::create_dir_all(&out);
    push_log(log, &tf("Aislando la voz con {} (la primera vez se descarga el modelo)…", &[model.to_string()]));
    run_separator(&exe, audio, model, false, &out, log, Some((progress, 0.05, 0.97))).map_err(|e| tf("La separación con RoFormer falló: {}", &[e]))?;
    let find = |tags: &[&str]| {
        std::fs::read_dir(&out).ok()?.flatten().map(|e| e.path()).find(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            tags.iter().any(|t| n.contains(t))
        })
    };
    let voice = find(&["(vocals)"]).ok_or_else(|| t("El separador no produjo la voz").to_string())?;
    Ok((voice, find(&["(instrumental)", "(other)"])))
}

/// AI models that separate the lead voice from backing vocals / choirs.
pub const KARAOKE_MODELS: [(&str, &str); 2] = [
    ("UVR_MDXNET_KARA_2.onnx", "Rápido"),
    ("mel_band_roformer_karaoke_aufr33_viperx_sdr_10.1956.ckpt", "Mejor calidad (más lento)"),
];

/// Separate the lead voice from the rest with an AI karaoke model.
/// Returns (lead, rest): if `audio` is an isolated vocal, the rest is the backing vocals.
pub fn karaoke(audio: &Path, model: &str, log: &Log, progress: &Progress) -> Result<(PathBuf, Option<PathBuf>), String> {
    let exe = find_tool("audio-separator").ok_or_else(|| t("El separador de coros no está instalado").to_string())?;
    let out = temp_work_dir("coros");
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::create_dir_all(&out);
    push_log(log, &tf("Separando la voz principal de los coros con {} (la primera vez se descarga el modelo)…", &[model.to_string()]));
    run_separator(&exe, audio, model, false, &out, log, Some((progress, 0.05, 0.97))).map_err(|e| tf("El separador de coros falló: {}", &[e]))?;
    let find = |tag: &str| {
        std::fs::read_dir(&out).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().map(|n| n.to_string_lossy().contains(tag)).unwrap_or(false))
    };
    let lead = find("(Vocals)").ok_or_else(|| t("El separador no produjo la voz principal").to_string())?;
    Ok((lead, find("(Instrumental)")))
}

/// A folder in the temporary one that only this run of the program uses.
pub fn temp_work_dir(name: &str) -> PathBuf {
    let d = crate::files::temp_file(name);
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn language_code(lang: &str) -> Option<&'static str> {
    Some(match lang.to_lowercase().as_str() {
        "spanish" => "es",
        "english" => "en",
        "portuguese" => "pt",
        "french" => "fr",
        "german" => "de",
        "italian" => "it",
        "catalan" => "ca",
        "japanese" => "ja",
        "korean" => "ko",
        _ => return None,
    })
}

/// Lines Whisper is known to make up when there's no clear speech.
fn is_whisper_hallucination(text: &str) -> bool {
    let l = text.to_lowercase();
    [
        "amara.org", "subtítulos realizados", "subtitulado por", "subtítulos por", "gracias por ver", "suscríbete", "subscribe", "thanks for watching",
        "thank you for watching", "subtitles by", "sous-titres", "untertitel", "sottotitoli", "legendas pela", "www.", "http",
    ]
    .iter()
    .any(|k| l.contains(k))
}

pub fn whisper(audio: &Path, model: &str, lang: &str, x: bool, log: &Log, progress: &Progress) -> Result<(Vec<String>, Vec<Word>), String> {
    let out = temp_work_dir("whisper");
    let exe = if x {
        find_whisperx().ok_or_else(|| t("WhisperX no está instalado. Instálalo en Herramientas → Herramientas de IA.").to_string())?
    } else {
        find_tool("whisper").ok_or_else(|| t("Whisper no está instalado. Usa «Instalar herramientas de IA».").to_string())?
    };
    // the general choice of processor or graphics card (WhisperX only knows NVIDIA's)
    let device = forced_device().filter(|d| !x || *d == "cpu" || gpu().vendor == GpuVendor::Nvidia);
    let make = |device: Option<&str>| {
        let mut c = Command::new(&exe);
        c.arg(audio).args(["--model", model, "--output_format", "json"]);
        if x {
            // WhisperX: faster-whisper + forced alignment, so every word gets its exact time
            c.args(["--compute_type", "default", "--print_progress", "True"]);
        } else {
            c.args(["--word_timestamps", "True", "--verbose", "False"]);
        }
        c.arg("--output_dir").arg(&out);
        if let Some(code) = language_code(lang) {
            c.args(["--language", code]);
        }
        if let Some(d) = device {
            c.args(["--device", d]);
        }
        add_ffmpeg_to_path(&mut c);
        c
    };
    let name = if x { "WhisperX" } else { "Whisper" };
    push_log(log, &tf("Transcribiendo con {} y el modelo {} (la primera vez se descarga)…", &[name.to_string(), model.to_string()]));
    let done = match run_streaming(make(device), log, Some((progress, 0.05, 0.98))) {
        Err(_) if device != Some("cpu") && gpu_memory_in_log(log) => {
            push_log(log, t("La GPU no tiene memoria libre: se repite con el procesador (más lento)"));
            run_streaming(make(Some("cpu")), log, Some((progress, 0.05, 0.98)))
        }
        r => r,
    };
    done.map_err(|e| tf("{} falló: {}", &[name.to_string(), e]))?;
    let stem = audio.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let json_path = out.join(format!("{stem}.json"));
    let txt = std::fs::read_to_string(&json_path).map_err(|e| tf("No se encontró el resultado de Whisper: {}", &[e.to_string()]))?;
    let v: serde_json::Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    let mut lines = vec![];
    let mut words = vec![];
    if let Some(segs) = v["segments"].as_array() {
        for s in segs {
            let tx = s["text"].as_str().unwrap_or("").trim().to_string();
            // Whisper invents these on music or silence
            let no_speech = s["no_speech_prob"].as_f64().unwrap_or(0.0);
            if is_whisper_hallucination(&tx) || (no_speech > 0.8 && s["avg_logprob"].as_f64().unwrap_or(0.0) < -1.0) {
                push_log(log, &tf("Descartado (Whisper lo inventa a veces): {}", std::slice::from_ref(&tx)));
                continue;
            }
            if !tx.is_empty() {
                lines.push(tx);
            }
            if let Some(ws) = s["words"].as_array() {
                for w in ws {
                    words.push(Word {
                        text: w["word"].as_str().unwrap_or("").trim().to_string(),
                        start: w["start"].as_f64().unwrap_or(f64::NAN),
                        end: w["end"].as_f64().unwrap_or(f64::NAN),
                        line_end: false,
                    });
                }
                if let Some(l) = words.last_mut() {
                    l.line_end = true;
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    fill_missing_times(&mut words);
    Ok((lines, words))
}

/// Words with no time (WhisperX can't align numbers or symbols) go right after the word before.
fn fill_missing_times(words: &mut [Word]) {
    for i in 0..words.len() {
        if words[i].start.is_nan() || words[i].end.is_nan() {
            let prev = if i > 0 { words[i - 1].end } else { 0.0 };
            let next = words[i + 1..].iter().find(|w| !w.start.is_nan()).map(|w| w.start).unwrap_or(prev + 0.3);
            let a = if prev.is_nan() { 0.0 } else { prev };
            words[i].start = a;
            words[i].end = next.max(a + 0.05).min(a + 1.0);
        }
    }
}

/// Run Demucs to isolate the vocals; returns (vocals.wav, no_vocals.wav).
pub fn demucs(audio: &Path, model: &str, log: &Log, progress: &Progress) -> Result<(PathBuf, Option<PathBuf>), String> {
    let exe = find_tool("demucs").ok_or_else(|| t("Demucs no está instalado. Usa «Instalar herramientas de IA».").to_string())?;
    let out = temp_work_dir("demucs");
    let mut cmd = Command::new(exe);
    cmd.args(["-n", model, "--two-stems=vocals", "-o"]).arg(&out).arg(audio);
    push_log(log, &tf("Separando la voz con el modelo {} (la primera vez se descarga)…", &[model.to_string()]));
    run_streaming(cmd, log, Some((progress, 0.05, 0.97))).map_err(|e| tf("Demucs falló: {}", &[e]))?;
    let v = find_file(&out, "vocals.wav").ok_or_else(|| t("Demucs no produjo vocals.wav").to_string())?;
    let i = find_file(&out, "no_vocals.wav");
    Ok((v, i))
}

// ---------------------------------------------------------------- YouTube (yt-dlp)

fn ytdlp_local() -> PathBuf {
    data_dir().join("bin").join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" })
}

pub fn find_ytdlp() -> Option<PathBuf> {
    let l = ytdlp_local();
    if l.is_file() {
        return Some(l);
    }
    let v = venv_bin("yt-dlp");
    if v.is_file() {
        return Some(v);
    }
    in_path("yt-dlp")
}

/// Download the official stand-alone yt-dlp program into the app's folder.
/// A program just downloaded takes its place, ready to run.
fn put_program(from: &Path, to: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(from, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    std::fs::rename(from, to).map_err(|e| e.to_string())
}

pub fn install_ytdlp(log: &Log, progress: &Progress) -> Result<(), String> {
    let dest = ytdlp_local();
    let _ = std::fs::create_dir_all(dest.parent().unwrap());
    let asset = if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    };
    let url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}");
    push_log(log, &tf("Descargando yt-dlp desde {}", std::slice::from_ref(&url)));
    progress.set(0.1);
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    // apart first: a download cut halfway must not take the place of one that works
    let part = dest.with_extension("part");
    c.args(["-L", "--fail", "-o"]).arg(&part).arg(&url);
    let got = run_streaming(c, log, Some((progress, 0.1, 0.95))).and_then(|()| put_program(&part, &dest));
    if got.is_err() {
        let _ = std::fs::remove_file(&part);
        // fall back to Python packages
        if let Some(uv) = find_uv() {
            let mut c = Command::new(&uv);
            c.args(["venv", "--allow-existing", "--python", "3.12"]).arg(venv_dir());
            run_streaming(c, log, None)?;
            let mut c = Command::new(&uv);
            c.args(["pip", "install", "--python"]).arg(venv_dir()).arg("yt-dlp[default]");
            run_streaming(c, log, None).map_err(|e| tf("La instalación falló: {}", &[e]))?;
        } else {
            return Err(t("No se pudo descargar yt-dlp. Comprueba la conexión a internet.").to_string());
        }
    }
    progress.set(1.0);
    find_ytdlp().map(|_| ()).ok_or_else(|| t("yt-dlp no quedó instalado").to_string())
}

/// YouTube needs a JavaScript runtime; pass whichever is installed.
fn js_runtime_args() -> Vec<String> {
    let mut v = vec![];
    for rt in ["deno", "node", "bun"] {
        if let Some(p) = in_path(rt) {
            v.push("--js-runtimes".to_string());
            v.push(format!("{rt}:{}", p.display()));
        }
    }
    v
}

/// Extra login data for YouTube: cookies (private, age-restricted or members-only videos)
/// and a PO Token (when YouTube refuses the download with 403 errors).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YtAuth {
    /// "" = none, or a browser name understood by yt-dlp (firefox, chrome…)
    pub browser: String,
    /// a cookies.txt file (Netscape format); used instead of the browser when set
    pub cookies_file: String,
    pub po_token: String,
}

pub const YT_BROWSERS: [&str; 9] = ["firefox", "chrome", "chromium", "edge", "brave", "opera", "vivaldi", "whale", "safari"];

static YT_AUTH: Mutex<YtAuth> = Mutex::new(YtAuth { browser: String::new(), cookies_file: String::new(), po_token: String::new() });

pub fn set_yt_auth(a: YtAuth) {
    *crate::files::lock(&YT_AUTH) = a;
}

/// yt-dlp arguments for the cookies and the PO Token.
pub fn yt_auth_args(a: &YtAuth) -> Vec<String> {
    let mut v = vec![];
    let file = a.cookies_file.trim();
    if !file.is_empty() {
        v.push("--cookies".into());
        v.push(file.into());
    } else if !a.browser.trim().is_empty() {
        v.push("--cookies-from-browser".into());
        v.push(a.browser.trim().into());
    }
    let tok = a.po_token.trim();
    if !tok.is_empty() {
        v.push("--extractor-args".into());
        if tok.contains('+') {
            // already in yt-dlp's form, e.g. "web.gvs+XXXX"
            v.push(format!("youtube:po_token={tok}"));
        } else if !file.is_empty() || !a.browser.trim().is_empty() {
            v.push(format!("youtube:player_client=default,web;po_token=web.gvs+{tok}"));
        } else {
            v.push(format!("youtube:player_client=default,mweb;po_token=mweb.gvs+{tok}"));
        }
    }
    v
}

/// Add a hint to YouTube errors that cookies or a PO Token would solve.
fn yt_hint(e: String) -> String {
    // (whole expressions: «age» is also in «webpage», «bot» in «both»)
    let l = e.to_lowercase();
    if ["sign in", "--cookies", "private video", "members-only", "join this channel", "your age", "age-restricted", "login required", "log in"].iter().any(|k| l.contains(k)) {
        format!("{e}\n{}", t("Consejo: este vídeo pide iniciar sesión. Usa «Opciones avanzadas» → Cookies (del navegador donde tienes abierta la sesión de YouTube o un archivo cookies.txt)."))
    } else if ["http error 403", "forbidden", "po token", "po_token", "not a bot", "http error 429"].iter().any(|k| l.contains(k)) {
        format!("{e}\n{}", t("Consejo: YouTube está bloqueando la descarga. Actualiza yt-dlp (menú Herramientas) y, si sigue fallando, prueba con cookies o con un PO Token en «Opciones avanzadas»."))
    } else {
        e
    }
}

fn ytdlp_cmd() -> Result<Command, String> {
    let exe = find_ytdlp().ok_or_else(|| t("yt-dlp no está instalado. Pulsa «Instalar yt-dlp».").to_string())?;
    let mut c = Command::new(exe);
    // (on Windows it would write the titles in the system's encoding)
    c.args(["--no-playlist", "--newline", "--no-mtime", "--encoding", "utf-8"]).args(js_runtime_args());
    if let Some(f) = find_ffmpeg() {
        c.arg("--ffmpeg-location").arg(f);
    }
    c.args(yt_auth_args(&crate::files::lock(&YT_AUTH)));
    Ok(c)
}

#[derive(Clone, Debug, Default)]
pub struct YtInfo {
    pub title: String,
    pub artist: String,
    pub year: String,
}

pub fn yt_info(url: &str) -> Result<YtInfo, String> {
    let mut c = ytdlp_cmd()?;
    c.arg("-J").arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::files::quiet(&mut c);
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = crate::textenc::from_program(&out.stderr);
        return Err(yt_hint(err.lines().rfind(|l| l.contains("ERROR")).unwrap_or("yt-dlp").to_string()));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let mut title = s("track");
    let mut artist = s("artist");
    if artist.is_empty() {
        artist = s("creator");
    }
    let raw = s("title");
    if title.is_empty() {
        // "Artist - Title (Official Video)" is the usual pattern
        let clean = clean_title(&raw);
        if let Some((a, t2)) = clean.split_once(" - ") {
            if artist.is_empty() {
                artist = a.trim().to_string();
            }
            title = t2.trim().to_string();
        } else {
            title = clean;
        }
    }
    if artist.is_empty() {
        artist = s("uploader").trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string();
    }
    let year = v["release_year"].as_i64().map(|y| y.to_string()).unwrap_or_else(|| s("upload_date").chars().take(4).collect());
    Ok(YtInfo { title, artist, year })
}

fn clean_title(t0: &str) -> String {
    let mut s = t0.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let (Some(a), Some(b)) = (s.find(open), s.find(close)) {
            if b > a {
                let inner = s[a + 1..b].to_lowercase();
                if ["official", "video", "audio", "lyric", "letra", "oficial", "hd", "4k", "remaster", "visualizer"].iter().any(|k| inner.contains(k)) {
                    s.replace_range(a..=b, "");
                    continue;
                }
            }
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, Default)]
pub struct YtFiles {
    pub audio: Option<PathBuf>,
    pub video: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

fn find_with_prefix(dir: &Path, prefix: &str, exts: &[&str]) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.starts_with(prefix) && exts.contains(&ext.as_str())
        })
        .collect();
    found.sort();
    found.pop()
}

/// Download audio and (optionally) video and cover as separate files into `dir`, named `base`,
/// and convert them to the chosen formats.
pub fn yt_download(url: &str, dir: &Path, base: &str, (video, cover): (bool, bool), opts: MediaOpts, log: &Log, progress: &Progress) -> Result<YtFiles, String> {
    let files = yt_download_parts(Some(url), video.then_some(url), cover.then_some(url), dir, base, opts, log, progress)?;
    if files.audio.is_none() {
        return Err(t("yt-dlp terminó pero no se encontró el audio descargado").to_string());
    }
    Ok(files)
}

/// Download only some parts, each from its own link: the audio, the video (without sound) and
/// the cover (the video's thumbnail, or a picture when the link is to an image).
#[allow(clippy::too_many_arguments)]
pub fn yt_download_parts(audio_url: Option<&str>, video_url: Option<&str>, cover_url: Option<&str>, dir: &Path, base: &str, opts: MediaOpts, log: &Log, progress: &Progress) -> Result<YtFiles, String> {
    let (audio, video, cover) = (audio_url.is_some(), video_url.is_some(), cover_url.is_some());
    let _ = std::fs::create_dir_all(dir);
    let mut files = YtFiles::default();
    let tpl = |suffix: &str| dir.join(format!("{base}{suffix}.%(ext)s")).to_string_lossy().to_string();
    let weights = [if audio { 1.0f32 } else { 0.0 }, if video { 2.5 } else { 0.0 }, if cover { 0.2 } else { 0.0 }];
    let total: f32 = weights.iter().sum::<f32>().max(0.1);
    let span = |i: usize| -> (f32, f32) {
        let a: f32 = 0.02 + 0.96 * weights[..i].iter().sum::<f32>() / total;
        (a, a + 0.96 * weights[i] / total)
    };
    let ff = has_ffmpeg();
    if !ff {
        push_log(log, t("Sin ffmpeg no se puede convertir: se guardan los archivos tal como vienen de YouTube."));
    }

    if let Some(url) = audio_url {
        push_log(log, t("Descargando el audio…"));
        let (a0, a1) = span(0);
        let mut c = ytdlp_cmd()?;
        if ff {
            c.args(["-f", "bestaudio/best", "-x", "--audio-format", opts.acodec.ytdlp_format()]);
            if opts.abitrate > 0 {
                c.args(["--audio-quality", &format!("{}K", opts.abitrate)]);
            } else if opts.acodec == ACodec::Mp3 {
                c.args(["--audio-quality", "0"]);
            }
        } else {
            // without ffmpeg keep a format the app can read directly
            c.args(["-f", "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio"]);
        }
        c.args(["-o", &tpl("")]).arg(url);
        run_streaming(c, log, Some((progress, a0, a1))).map_err(|e| yt_hint(tf("No se pudo descargar el audio: {}", &[e])))?;
        files.audio = find_with_prefix(dir, base, &["mp3", "m4a", "ogg", "opus", "webm", "aac", "wav", "flac"]);
    }

    if let Some(url) = video_url {
        push_log(log, t("Descargando el vídeo (sin sonido)…"));
        let (v0, v1) = span(1);
        let mid = if ff && (opts.vcodec != VCodec::Original || opts.container != Container::Auto) { v0 + (v1 - v0) * 0.35 } else { v1 };
        let h = opts.max_height;
        let f = format!("bestvideo{pref}[height<={h}]/bestvideo[height<={h}]/bestvideo/best", pref = opts.vcodec.ytdlp_filter());
        let mut c = ytdlp_cmd()?;
        c.args(["-f", &f, "-o", &tpl(" [VIDEO-src]")]).arg(url);
        match run_streaming(c, log, Some((progress, v0, mid))) {
            Ok(()) => {
                if let Some(src) = find_with_prefix(dir, &format!("{base} [VIDEO-src]"), &["mp4", "webm", "mkv", "mov"]) {
                    match convert_video(&src, opts.vcodec, opts.container, opts.vbitrate, dir, base, log, Some((progress, mid, v1))) {
                        Ok(v) => files.video = Some(v),
                        Err(e) => {
                            push_log(log, &tf("No se pudo convertir el vídeo: {}", &[e]));
                            // keep the original so the song still has a video
                            files.video = convert_video(&src, VCodec::Original, Container::Auto, 0, dir, base, log, None).ok();
                        }
                    }
                }
            }
            Err(e) => push_log(log, &tf("No se pudo descargar el vídeo: {}", &[e])),
        }
    }
    if let Some(url) = cover_url.filter(|u| is_picture_url(u)) {
        push_log(log, t("Descargando la portada…"));
        let lower = url.to_lowercase();
        let ext = ["png", "webp", "jpeg"].into_iter().find(|e| lower.split('?').next().unwrap_or("").ends_with(e)).unwrap_or("jpg");
        let out = dir.join(format!("{base} [CO].{ext}"));
        match crate::net::download_file(url, &out) {
            Ok(()) => files.cover = Some(out),
            Err(e) => push_log(log, &tf("No se pudo descargar la portada: {}", &[e])),
        }
    } else if let Some(url) = cover_url {
        push_log(log, t("Descargando la portada…"));
        let (c0, c1) = span(2);
        let mut c = ytdlp_cmd()?;
        c.args(["--skip-download", "--write-thumbnail"]);
        if ff {
            c.args(["--convert-thumbnails", "jpg"]);
        }
        c.args(["-o", &tpl(" [CO]")]).arg(url);
        if run_streaming(c, log, Some((progress, c0, c1))).is_ok() {
            files.cover = find_with_prefix(dir, &format!("{base} [CO]"), &["jpg", "jpeg", "png", "webp"]);
        }
    }
    progress.set(1.0);
    Ok(files)
}

/// A link straight to a picture (not to a video page).
pub fn is_picture_url(u: &str) -> bool {
    let l = u.to_lowercase();
    let path = l.split(['?', '#']).next().unwrap_or("");
    (l.starts_with("http://") || l.starts_with("https://")) && [".jpg", ".jpeg", ".png", ".webp"].iter().any(|e| path.ends_with(e))
}

/// Open a folder in the system file manager.
pub fn open_folder(p: &Path) {
    let cmd = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = Command::new(cmd).arg(p).spawn();
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().map(|n| n == name).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}

// ---------------------------------------------------------------- formats and conversion (ffmpeg)

/// Video format to keep for the song (UltraStar plays all of them through ffmpeg).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VCodec {
    H264,
    Hevc,
    Vp9,
    Av1,
    Original,
}

impl VCodec {
    pub const ALL: [VCodec; 5] = [VCodec::H264, VCodec::Hevc, VCodec::Vp9, VCodec::Av1, VCodec::Original];
    pub fn key(self) -> &'static str {
        match self {
            VCodec::H264 => "h264",
            VCodec::Hevc => "hevc",
            VCodec::Vp9 => "vp9",
            VCodec::Av1 => "av1",
            VCodec::Original => "original",
        }
    }
    pub fn from_key(s: &str) -> VCodec {
        VCodec::ALL.into_iter().find(|v| v.key() == s).unwrap_or(VCodec::H264)
    }
    pub fn label(self) -> &'static str {
        match self {
            VCodec::H264 => "AVC (x264)",
            VCodec::Hevc => "HEVC (x265)",
            VCodec::Vp9 => "VP9",
            VCodec::Av1 => "AV1",
            VCodec::Original => t("Sin convertir"),
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            VCodec::H264 => t("El más compatible: funciona en cualquier equipo y en todas las versiones de UltraStar."),
            VCodec::Hevc => t("Archivos más pequeños con la misma calidad; necesita una versión reciente de UltraStar y algunos equipos antiguos no lo reproducen."),
            VCodec::Vp9 => t("Formato abierto que usa YouTube; buena calidad y tamaño. Necesita una versión reciente de UltraStar."),
            VCodec::Av1 => t("El más moderno y pequeño; necesita una versión reciente de UltraStar y un equipo reciente para verlo con fluidez."),
            VCodec::Original => t("Guarda el vídeo tal como lo da YouTube, sin tocarlo (suele ser VP9 o AV1: necesita una versión reciente de UltraStar)."),
        }
    }
    fn default_ext(self) -> &'static str {
        match self {
            VCodec::Vp9 => "webm",
            _ => "mp4",
        }
    }
    /// File extension for this codec in the chosen container (WebM only holds VP9/AV1).
    pub fn ext_in(self, c: Container) -> &'static str {
        match c {
            Container::Auto => self.default_ext(),
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
            Container::Webm if matches!(self, VCodec::Vp9 | VCodec::Av1) => "webm",
            Container::Webm => "mkv",
        }
    }
    /// yt-dlp filter that prefers streams already in this codec (no re-encoding needed).
    fn ytdlp_filter(self) -> &'static str {
        match self {
            VCodec::H264 => "[vcodec^=avc1]",
            VCodec::Hevc => "[vcodec~='^(hev1|hvc1|hevc)']",
            VCodec::Vp9 => "[vcodec~='^(vp9|vp09)']",
            VCodec::Av1 => "[vcodec^=av01]",
            VCodec::Original => "",
        }
    }
    fn ffmpeg_name(self) -> &'static str {
        match self {
            VCodec::H264 => "h264",
            VCodec::Hevc => "hevc",
            VCodec::Vp9 => "vp9",
            VCodec::Av1 => "av1",
            VCodec::Original => "",
        }
    }
    /// Encoder arguments with a fixed bitrate (`kbps` > 0) instead of constant quality.
    fn encoder_args_at(self, encoders: &str, kbps: u32) -> Option<Vec<String>> {
        let base = self.encoder_args(encoders)?;
        let mut out: Vec<String> = vec![];
        let mut i = 0;
        while i < base.len() {
            // drop the quality settings («-crf N» and VP9/AOM's «-b:v 0»)
            if kbps > 0 && (base[i] == "-crf" || (base[i] == "-b:v" && base.get(i + 1) == Some(&"0"))) {
                i += 2;
                continue;
            }
            out.push(base[i].to_string());
            i += 1;
        }
        if kbps > 0 {
            out.extend(["-b:v".to_string(), format!("{kbps}k")]);
        }
        Some(out)
    }
    /// Encoder arguments for the ffmpeg that is installed (None if it can't make this format).
    fn encoder_args(self, encoders: &str) -> Option<Vec<&'static str>> {
        let has = |e: &str| encoders.lines().any(|l| l.split_whitespace().nth(1) == Some(e));
        let v: &[&str] = match self {
            VCodec::H264 if has("libx264") => &["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p"],
            VCodec::Hevc if has("libx265") => &["-c:v", "libx265", "-preset", "medium", "-crf", "23", "-pix_fmt", "yuv420p", "-tag:v", "hvc1"],
            VCodec::Vp9 if has("libvpx-vp9") => &["-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-row-mt", "1", "-deadline", "good", "-cpu-used", "4", "-pix_fmt", "yuv420p"],
            VCodec::Av1 if has("libsvtav1") => &["-c:v", "libsvtav1", "-crf", "34", "-preset", "8", "-pix_fmt", "yuv420p"],
            VCodec::Av1 if has("libaom-av1") => &["-c:v", "libaom-av1", "-crf", "32", "-b:v", "0", "-cpu-used", "6", "-row-mt", "1", "-pix_fmt", "yuv420p"],
            _ => return None,
        };
        Some(v.to_vec())
    }
}

/// Audio format to keep for the song.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ACodec {
    Mp3,
    Aac,
    Opus,
}

impl ACodec {
    pub const ALL: [ACodec; 3] = [ACodec::Mp3, ACodec::Aac, ACodec::Opus];
    pub fn key(self) -> &'static str {
        match self {
            ACodec::Mp3 => "mp3",
            ACodec::Aac => "aac",
            ACodec::Opus => "opus",
        }
    }
    pub fn from_key(s: &str) -> ACodec {
        ACodec::ALL.into_iter().find(|v| v.key() == s).unwrap_or(ACodec::Mp3)
    }
    pub fn label(self) -> &'static str {
        match self {
            ACodec::Mp3 => "MP3 (.mp3)",
            ACodec::Aac => "AAC (.m4a)",
            ACodec::Opus => "Opus (.opus)",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            ACodec::Mp3 => t("El más compatible: funciona en todas las versiones de UltraStar y, en este programa, también sin ffmpeg."),
            ACodec::Aac => t("Mejor calidad que MP3 con el mismo tamaño; funciona en casi todas las versiones de UltraStar y, en este programa, también sin ffmpeg."),
            ACodec::Opus => t("La mejor calidad por tamaño; YouTube ya lo usa, así que no pierde calidad. Necesita una versión reciente de UltraStar y, en este programa, ffmpeg."),
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            ACodec::Mp3 => "mp3",
            ACodec::Aac => "m4a",
            ACodec::Opus => "opus",
        }
    }
    fn ytdlp_format(self) -> &'static str {
        match self {
            ACodec::Mp3 => "mp3",
            ACodec::Aac => "m4a",
            ACodec::Opus => "opus",
        }
    }
    /// `kbps`: 0 = the best quality for the format.
    fn encoder_args(self, encoders: &str, kbps: u32) -> Vec<String> {
        let has = |e: &str| encoders.lines().any(|l| l.split_whitespace().nth(1) == Some(e));
        let mut v: Vec<&str> = match self {
            ACodec::Mp3 => vec!["-c:a", "libmp3lame"],
            ACodec::Aac if has("libfdk_aac") => vec!["-c:a", "libfdk_aac"],
            ACodec::Aac => vec!["-c:a", "aac"],
            ACodec::Opus if has("libopus") => vec!["-c:a", "libopus"],
            ACodec::Opus => vec!["-c:a", "opus", "-strict", "-2"],
        };
        let rate = format!("{kbps}k");
        if kbps > 0 {
            v.extend(["-b:a", &rate]);
        } else {
            v.extend(match (self, has("libfdk_aac")) {
                (ACodec::Mp3, _) => ["-q:a", "0"],
                (ACodec::Aac, true) => ["-vbr", "5"],
                (ACodec::Aac, false) => ["-b:a", "256k"],
                (ACodec::Opus, _) => ["-b:a", "160k"],
            });
        }
        v.into_iter().map(str::to_string).collect()
    }
}

/// Video bitrates offered for downloads, in kbps (0 = automatic: constant quality).
pub const VIDEO_KBPS: [u32; 8] = [0, 1000, 2000, 3000, 5000, 8000, 12000, 20000];

/// Audio bitrates offered for downloads (0 = automatic, the best).
pub const AUDIO_KBPS: [u32; 7] = [0, 96, 128, 160, 192, 256, 320];

/// File type that holds the video.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Container {
    Auto,
    Mp4,
    Mkv,
    Webm,
}

impl Container {
    pub const ALL: [Container; 4] = [Container::Auto, Container::Mp4, Container::Mkv, Container::Webm];
    pub fn key(self) -> &'static str {
        match self {
            Container::Auto => "auto",
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
            Container::Webm => "webm",
        }
    }
    pub fn from_key(s: &str) -> Container {
        Container::ALL.into_iter().find(|v| v.key() == s).unwrap_or(Container::Auto)
    }
    pub fn label(self) -> &'static str {
        match self {
            Container::Auto => t("Automático"),
            Container::Mp4 => "MP4 (.mp4)",
            Container::Mkv => "MKV (.mkv)",
            Container::Webm => "WebM (.webm)",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Container::Auto => t("MP4 para H.264, HEVC y AV1; WebM para VP9."),
            Container::Mp4 => t("El más compatible: funciona en todas las versiones de UltraStar, reproductores y televisores."),
            Container::Mkv => t("Admite cualquier formato de vídeo; ideal para guardar sin perder nada. Necesita una versión reciente de UltraStar."),
            Container::Webm => t("Solo admite VP9 y AV1 (con otros formatos se usa MKV); necesita una versión reciente de UltraStar."),
        }
    }
}

/// What the person chose for downloaded songs.
#[derive(Clone, Copy, Debug)]
pub struct MediaOpts {
    pub vcodec: VCodec,
    pub container: Container,
    pub acodec: ACodec,
    pub max_height: u32,
    /// video bitrate in kbps when re-encoding (0 = automatic: constant quality)
    pub vbitrate: u32,
    /// audio bitrate in kbps (0 = automatic, the best for the format)
    pub abitrate: u32,
}

pub const HEIGHTS: [u32; 4] = [720, 1080, 1440, 2160];

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

pub fn ffmpeg_local_dir() -> PathBuf {
    data_dir().join("ffmpeg")
}

/// The app's own ffmpeg first (it has every encoder), then the system one.
pub fn find_ffmpeg() -> Option<PathBuf> {
    let l = ffmpeg_local_dir().join(exe_name("ffmpeg"));
    if l.is_file() {
        return Some(l);
    }
    in_path("ffmpeg")
}

pub fn has_ffmpeg() -> bool {
    find_ffmpeg().is_some()
}

/// What the Tools window says about yt-dlp or ffmpeg: which version, and from where.
#[derive(Clone, Debug, Default)]
pub struct DepInfo {
    /// Where it was found (in the app's folder or on the PATH).
    pub found: PathBuf,
    /// The real file, when `found` is a link to it (common on Linux).
    pub real: Option<PathBuf>,
    pub version: String,
    /// Installed by the app (its own folder) rather than by the system.
    pub own: bool,
}

/// Looks for "ffmpeg" or "yt-dlp" and asks it its version (runs it once: call it off the UI thread).
pub fn dep_info(name: &str) -> Option<DepInfo> {
    let ffmpeg = name == "ffmpeg";
    let found = if ffmpeg { find_ffmpeg() } else { find_ytdlp() }?;
    let own = found.starts_with(data_dir());
    let real = std::fs::canonicalize(&found).ok().map(|p| {
        // Windows writes canonical paths as \\?\C:\…
        let s = p.display().to_string();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s))
    });
    let real = real.filter(|r| *r != found);
    let mut c = Command::new(&found);
    c.arg(if ffmpeg { "-version" } else { "--version" });
    quiet(&mut c);
    let out = c.output().map(|o| crate::textenc::from_program(&o.stdout)).unwrap_or_default();
    Some(DepInfo { found, real, version: version_of(name, &out), own })
}

/// "ffmpeg version 7.1.1-static https://…" → "7.1.1-static"; yt-dlp prints just the version.
fn version_of(name: &str, out: &str) -> String {
    let first = out.lines().next().unwrap_or("").trim();
    let v = if name == "ffmpeg" { first.strip_prefix("ffmpeg version ").and_then(|r| r.split_whitespace().next()).unwrap_or(first) } else { first };
    v.chars().take(40).collect()
}

fn quiet(c: &mut Command) {
    c.stdin(Stdio::null());
    crate::files::quiet(c);
}

pub fn ffmpeg_encoders(ffmpeg: &Path) -> String {
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-encoders"]);
    quiet(&mut c);
    c.output().map(|o| crate::textenc::from_program(&o.stdout)).unwrap_or_default()
}

/// Which video formats the installed ffmpeg can produce.
pub fn missing_encoders() -> Vec<VCodec> {
    let Some(f) = find_ffmpeg() else { return vec![VCodec::H264, VCodec::Hevc, VCodec::Vp9, VCodec::Av1] };
    let enc = ffmpeg_encoders(&f);
    [VCodec::H264, VCodec::Hevc, VCodec::Vp9, VCodec::Av1].into_iter().filter(|v| v.encoder_args(&enc).is_none()).collect()
}

#[derive(Default, Debug)]
struct Probe {
    video: Option<String>,
    audio: Option<String>,
    duration: Option<f64>,
}

fn probe(ffmpeg: &Path, file: &Path) -> Probe {
    let mut c = Command::new(ffmpeg);
    c.args(["-hide_banner", "-i"]).arg(file);
    quiet(&mut c);
    let err = c.output().map(|o| crate::textenc::from_program(&o.stderr)).unwrap_or_default();
    let mut p = Probe::default();
    for line in err.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("Duration: ") {
            let hms = rest.split(',').next().unwrap_or("");
            let parts: Vec<f64> = hms.split(':').filter_map(|x| x.trim().parse().ok()).collect();
            if parts.len() == 3 {
                p.duration = Some(parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]);
            }
        }
        let codec_after = |tag: &str| l.find(tag).map(|i| l[i + tag.len()..].split([' ', ',', '(']).next().unwrap_or("").to_lowercase());
        if p.video.is_none() && l.starts_with("Stream #") {
            p.video = codec_after("Video: ");
        }
        if p.audio.is_none() && l.starts_with("Stream #") {
            p.audio = codec_after("Audio: ");
        }
    }
    p
}

/// Run ffmpeg with a progress bar (from its `-progress` output).
fn ffmpeg_run(ffmpeg: &Path, input: &Path, args: &[&str], output: &Path, duration: Option<f64>, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<(), String> {
    let mut c = Command::new(ffmpeg);
    c.args(["-y", "-hide_banner", "-nostdin", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-i"]).arg(input).args(args).arg(output);
    let dur = duration.unwrap_or(0.0);
    let parse = move |line: &str| -> Option<f32> {
        let v = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="))?;
        let us: f64 = v.trim().parse().ok()?;
        (dur > 0.0).then(|| ((us / 1e6 / dur) * 100.0).clamp(0.0, 100.0) as f32)
    };
    run_streaming_with(c, log, progress, &parse, false)
}

/// Bring a downloaded video to the chosen format; returns the final file.
/// `src` is removed when a new file is written.
/// `kbps`: video bitrate when it is re-encoded (0 = constant quality, the usual).
#[allow(clippy::too_many_arguments)]
pub fn convert_video(src: &Path, vc: VCodec, container: Container, kbps: u32, dir: &Path, base: &str, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<PathBuf, String> {
    let src_ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ffmpeg = match find_ffmpeg() {
        Some(f) => f,
        None => {
            // keep the file as it came, with the UltraStar-style name
            let out = dir.join(format!("{base} [VIDEO].{src_ext}"));
            if out != src {
                std::fs::rename(src, &out).map_err(|e| e.to_string())?;
            }
            return Ok(out);
        }
    };
    let info = probe(&ffmpeg, src);
    // "Original" keeps the codec; only the container may change
    let src_codec = info.video.clone().unwrap_or_default();
    let (want_codec, ext) = if vc == VCodec::Original {
        let ext = match container {
            Container::Auto => src_ext.as_str(),
            Container::Mp4 if matches!(src_codec.as_str(), "h264" | "hevc" | "av1" | "vp9") => "mp4",
            Container::Webm if matches!(src_codec.as_str(), "vp9" | "av1") => "webm",
            _ => "mkv",
        };
        (src_codec.clone(), ext.to_string())
    } else {
        (vc.ffmpeg_name().to_string(), vc.ext_in(container).to_string())
    };
    let label = if vc == VCodec::Original { src_codec } else { vc.label().to_string() };
    let out = dir.join(format!("{base} [VIDEO].{ext}"));
    let tmp = dir.join(format!("{base} [VIDEO].tmp.{ext}"));
    // a bitrate was asked for: make it even if the codec is already the right one
    let same_codec = info.video.as_deref() == Some(want_codec.as_str()) && (kbps == 0 || vc == VCodec::Original);
    if same_codec && src_ext == ext && info.audio.is_none() {
        push_log(log, &tf("El vídeo ya está en {}: no hace falta convertirlo.", std::slice::from_ref(&label)));
        if out != src {
            std::fs::rename(src, &out).map_err(|e| e.to_string())?;
        }
        return Ok(out);
    }
    if same_codec {
        push_log(log, &tf("Cambiando el contenedor del vídeo a .{} (sin perder calidad)…", std::slice::from_ref(&ext)));
        ffmpeg_run(&ffmpeg, src, &["-map", "0:v:0", "-c:v", "copy", "-an"], &tmp, info.duration, log, progress)?;
    } else {
        let enc = ffmpeg_encoders(&ffmpeg);
        let args = vc.encoder_args_at(&enc, kbps).ok_or_else(|| tf("Tu ffmpeg no puede crear vídeo {}. Pulsa «Instalar ffmpeg completo».", &[vc.label().to_string()]))?;
        push_log(
            log,
            &tf("Convirtiendo el vídeo de {} a {} (puede tardar unos minutos)…", &[info.video.clone().unwrap_or_else(|| "?".into()), vc.label().to_string()]),
        );
        let mut all = vec!["-map", "0:v:0", "-an"];
        all.extend(args.iter().map(String::as_str));
        if ext == "mp4" {
            all.extend(["-movflags", "+faststart"]);
        }
        if let Err(e) = ffmpeg_run(&ffmpeg, src, &all, &tmp, info.duration, log, progress) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    let _ = std::fs::remove_file(src);
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Make the song's audio file in the chosen format from any audio or video file.
/// `kbps`: audio bitrate (0 = automatic: the best, and the same format is kept without re-encoding).
pub fn extract_audio(input: &Path, ac: ACodec, kbps: u32, out_no_ext: &Path, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<PathBuf, String> {
    let ffmpeg = find_ffmpeg().ok_or("ffmpeg")?;
    let info = probe(&ffmpeg, input);
    let out = out_no_ext.with_extension(ac.ext());
    let mut args: Vec<String> = ["-map", "0:a:0", "-vn"].iter().map(std::string::ToString::to_string).collect();
    let copy = kbps == 0 && matches!((ac, info.audio.as_deref()), (ACodec::Opus, Some("opus")) | (ACodec::Aac, Some("aac")) | (ACodec::Mp3, Some("mp3")));
    if copy {
        args.extend(["-c:a".to_string(), "copy".to_string()]);
    } else {
        args.extend(ac.encoder_args(&ffmpeg_encoders(&ffmpeg), kbps));
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    push_log(log, &tf("Guardando el audio como {}…", &[ac.label().to_string()]));
    ffmpeg_run(&ffmpeg, input, &args, &out, info.duration, log, progress)?;
    Ok(out)
}

/// Decode anything ffmpeg understands to a WAV (used for formats the app can't read itself, like Opus).
pub fn decode_to_wav(input: &Path, out: &Path) -> Result<(), String> {
    let ffmpeg = find_ffmpeg().ok_or("ffmpeg")?;
    let mut c = Command::new(ffmpeg);
    c.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(input).args(["-vn", "-c:a", "pcm_s16le", "-ar", "44100"]).arg(out);
    quiet(&mut c);
    let o = c.output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(crate::textenc::from_program(&o.stderr).lines().last().unwrap_or("ffmpeg").to_string())
    }
}

/// Download a full ffmpeg (all encoders: x264, x265, VP9, AV1, MP3, AAC, Opus) into the app's folder.
pub fn install_ffmpeg(log: &Log, progress: &Progress) -> Result<(), String> {
    let dest = ffmpeg_local_dir();
    let dl = data_dir().join("ffmpeg-download");
    let _ = std::fs::remove_dir_all(&dl);
    std::fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let rel = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/";
    let arm = cfg!(target_arch = "aarch64");
    let urls: Vec<String> = if cfg!(windows) {
        vec![format!("{rel}ffmpeg-master-latest-{}-gpl.zip", if arm { "winarm64" } else { "win64" })]
    } else if cfg!(target_os = "macos") {
        let a = if arm { "arm64" } else { "amd64" };
        ["ffmpeg", "ffprobe"].iter().map(|n| format!("https://ffmpeg.martin-riedl.de/redirect/latest/macos/{a}/release/{n}.zip")).collect()
    } else {
        vec![format!("{rel}ffmpeg-master-latest-{}-gpl.tar.xz", if arm { "linuxarm64" } else { "linux64" })]
    };
    let n = urls.len() as f32;
    for (i, url) in urls.iter().enumerate() {
        let file = dl.join(url.rsplit('/').next().unwrap_or("ffmpeg.zip"));
        push_log(log, &tf("Descargando ffmpeg desde {}", std::slice::from_ref(url)));
        let a = 0.05 + 0.8 * i as f32 / n;
        let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        c.args(["-L", "--fail", "-o"]).arg(&file).arg(url);
        run_streaming(c, log, Some((progress, a, a + 0.8 / n))).map_err(|_| t("No se pudo descargar ffmpeg. Comprueba la conexión a internet.").to_string())?;
        push_log(log, t("Descomprimiendo…"));
        let mut c = Command::new(if cfg!(windows) { "tar.exe" } else { "tar" });
        c.arg("-xf").arg(&file).arg("-C").arg(&dl);
        run_streaming(c, log, None).map_err(|e| tf("No se pudo descomprimir ffmpeg: {}", &[e]))?;
    }
    progress.set(0.9);
    for name in ["ffmpeg", "ffprobe"] {
        if let Some(found) = find_file(&dl, &exe_name(name)) {
            let target = dest.join(exe_name(name));
            let part = target.with_extension("part");
            std::fs::copy(&found, &part).map_err(|e| e.to_string())?;
            put_program(&part, &target)?;
        }
    }
    let _ = std::fs::remove_dir_all(&dl);
    progress.set(1.0);
    if dest.join(exe_name("ffmpeg")).is_file() {
        Ok(())
    } else {
        Err(t("ffmpeg no quedó instalado").to_string())
    }
}

#[cfg(test)]
mod media_tests {
    use super::*;

    #[test]
    fn reads_the_versions_of_the_helpers() {
        assert_eq!(version_of("ffmpeg", "ffmpeg version 7.1.1-static https://johnvansickle.com Copyright (c)\nbuilt with gcc"), "7.1.1-static");
        assert_eq!(version_of("ffmpeg", "ffmpeg version N-118896-g9f0970ee35-20250317 Copyright"), "N-118896-g9f0970ee35-20250317");
        assert_eq!(version_of("yt-dlp", "2025.12.08\n"), "2025.12.08");
        assert_eq!(version_of("yt-dlp", ""), "");
    }

    #[test]
    fn youtube_cookies_and_po_token_arguments() {
        assert!(yt_auth_args(&YtAuth::default()).is_empty());
        let a = YtAuth { browser: "firefox".into(), cookies_file: String::new(), po_token: "ABC".into() };
        assert_eq!(yt_auth_args(&a), vec!["--cookies-from-browser", "firefox", "--extractor-args", "youtube:player_client=default,web;po_token=web.gvs+ABC"]);
        let b = YtAuth { browser: "chrome".into(), cookies_file: "/tmp/c.txt".into(), po_token: "mweb.gvs+XYZ".into() };
        assert_eq!(yt_auth_args(&b), vec!["--cookies", "/tmp/c.txt", "--extractor-args", "youtube:po_token=mweb.gvs+XYZ"]);
        let c = YtAuth { po_token: "T".into(), ..Default::default() };
        assert_eq!(yt_auth_args(&c)[1], "youtube:player_client=default,mweb;po_token=mweb.gvs+T");
    }

    #[test]
    fn converts_to_every_format() {
        let Some(ff) = find_ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("usc_media_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log: Log = Default::default();
        let prog = Progress::new();
        // a 2-second VP9 video with sound, like YouTube gives
        let src = dir.join("src.webm");
        let st = Command::new(&ff)
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=25:duration=2", "-f", "lavfi", "-i", "sine=frequency=440:duration=2"])
            .args(["-c:v", "libvpx-vp9", "-b:v", "200k", "-c:a", "libopus"])
            .arg(&src)
            .status()
            .unwrap();
        if !st.success() {
            // this ffmpeg can't make the VP9/Opus sample (a reduced build): nothing to test
            eprintln!("ffmpeg sin VP9/Opus: prueba omitida");
            return;
        }
        let enc = ffmpeg_encoders(&ff);
        for vc in [VCodec::Vp9, VCodec::H264, VCodec::Hevc, VCodec::Av1] {
            if vc.encoder_args(&enc).is_none() {
                continue;
            }
            let copy = dir.join(format!("in-{}.webm", vc.key()));
            std::fs::copy(&src, &copy).unwrap();
            let out = convert_video(&copy, vc, Container::Auto, 0, &dir, &format!("T {}", vc.key()), &log, Some((&prog, 0.0, 1.0))).unwrap();
            let pr = probe(&ff, &out);
            assert_eq!(pr.video.as_deref(), Some(vc.ffmpeg_name()), "{vc:?}");
            assert!(pr.audio.is_none(), "video must be silent");
            assert_eq!(out.extension().unwrap(), vc.default_ext());
            // and into MKV
            let copy = dir.join(format!("mk-{}.webm", vc.key()));
            std::fs::copy(&src, &copy).unwrap();
            let out = convert_video(&copy, vc, Container::Mkv, 0, &dir, &format!("K {}", vc.key()), &log, None).unwrap();
            assert_eq!(out.extension().unwrap(), "mkv");
            assert_eq!(probe(&ff, &out).video.as_deref(), Some(vc.ffmpeg_name()));
            assert!(!copy.exists() || copy == out);
            assert!(prog.get() > 0.5, "progress moved for {vc:?}");
            // with a fixed bitrate (even when the codec is already the right one)
            let copy = dir.join(format!("br-{}.webm", vc.key()));
            std::fs::copy(&src, &copy).unwrap();
            let args = vc.encoder_args_at(&ffmpeg_encoders(&ff), 300).unwrap().join(" ");
            assert!(args.contains("-b:v 300k") && !args.contains("-crf") && !args.contains("-b:v 0"), "{args}");
            let out = convert_video(&copy, vc, Container::Mkv, 300, &dir, &format!("R {}", vc.key()), &log, None).unwrap();
            assert_eq!(probe(&ff, &out).video.as_deref(), Some(vc.ffmpeg_name()));
        }
        // an MKV source kept as it is, then remuxed to MP4
        let mkv = dir.join("orig.mkv");
        let st = Command::new(&ff).args(["-y", "-loglevel", "error", "-i"]).arg(&src).args(["-c", "copy"]).arg(&mkv).status().unwrap();
        assert!(st.success());
        let out = convert_video(&mkv, VCodec::Original, Container::Mp4, 0, &dir, "O", &log, None).unwrap();
        assert_eq!(out.extension().unwrap(), "mp4");
        assert_eq!(probe(&ff, &out).video.as_deref(), Some("vp9"));
        for ac in ACodec::ALL {
            let out = extract_audio(&src, ac, 0, &dir.join(format!("A {}", ac.key())), &log, None).unwrap();
            let pr = probe(&ff, &out);
            let want = match ac {
                ACodec::Mp3 => "mp3",
                ACodec::Aac => "aac",
                ACodec::Opus => "opus",
            };
            assert_eq!(pr.audio.as_deref(), Some(want));
            let a = crate::audio::load_audio(&out).unwrap();
            assert!(a.mono.len() as f32 / a.sr as f32 > 1.5, "{ac:?} decodes");
        }
        // a chosen bitrate is used
        for ac in ACodec::ALL {
            let out = extract_audio(&src, ac, 96, &dir.join(format!("B {}", ac.key())), &log, None).unwrap();
            let o = Command::new(&ff).arg("-hide_banner").arg("-i").arg(&out).output().unwrap();
            let info = crate::textenc::from_program(&o.stderr);
            let kb: f32 = info.split("bitrate: ").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse().ok()).unwrap_or(0.0);
            assert!(kb > 60.0 && kb < 140.0, "{ac:?}: {kb} kb/s\n{info}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_crepe_and_fills_word_times() {
        let p = parse_crepe("220.50 0.900\n0.00 0.010\nnan 0.5\n330.00 0.950\n");
        assert_eq!(p.hz, vec![220.5, 0.0, 0.0, 330.0]);
        assert_eq!(p.periodicity[3], 0.95);
        let w = |s: f64, e: f64| Word { text: "x".into(), start: s, end: e, line_end: false };
        let mut v = vec![w(1.0, 1.5), w(f64::NAN, f64::NAN), w(2.0, 2.4)];
        fill_missing_times(&mut v);
        assert_eq!((v[1].start, v[1].end), (1.5, 2.0));
    }

    #[test]
    fn the_advice_fits_the_error() {
        let cookies = |e: &str| yt_hint(e.into()).contains("cookies.txt");
        assert!(cookies("ERROR: [youtube] x: Sign in to confirm you're not a bot"));
        assert!(cookies("ERROR: [youtube] x: Sign in to confirm your age"));
        assert!(!cookies("ERROR: unable to download webpage: HTTP Error 403: Forbidden"));
        assert!(yt_hint("ERROR: unable to download video data: HTTP Error 403: Forbidden".into()).contains('\n'));
        // the network is down: nothing to advise about the login
        let e = "ERROR: unable to download webpage: both servers timed out";
        assert_eq!(yt_hint(e.into()), e);
    }

    #[test]
    fn filters_whisper_inventions() {
        assert!(is_whisper_hallucination("Subtítulos realizados por la comunidad de Amara.org"));
        assert!(is_whisper_hallucination("Thanks for watching!"));
        assert!(!is_whisper_hallucination("Es-ta es u-na can-ción"));
    }
}

// ---------------------------------------------------------------- separating instruments

/// Demucs options for «Separar instrumentos».
#[derive(Clone, Debug)]
pub struct DemucsOpts {
    /// only this stem and the rest («vocals», «drums»…)
    pub two_stems: Option<String>,
    pub shifts: u8,
    pub overlap: f32,
    /// "" (automatic), "cpu" or "cuda"
    pub device: String,
    pub jobs: u8,
    /// "rescale" or "clamp"
    pub clip: String,
}

/// Every stem file in `dir`: (name in lowercase, path).
fn stems_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(stems_in(&p));
        } else if let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) {
            out.push((stem_name(&stem), p));
        }
    }
    out.sort();
    out
}

/// audio-separator: «song_(Vocals)_model» → «vocals» · Demucs (with --filename): «vocals».
fn stem_name(file_stem: &str) -> String {
    match (file_stem.rfind("_("), file_stem.rfind(')')) {
        (Some(a), Some(b)) if b > a => file_stem[a + 2..b].to_lowercase(),
        _ => file_stem.to_lowercase(),
    }
}

/// Separate `audio` with a Demucs model into float WAVs in `out`: (stem, file).
pub fn demucs_stems(audio: &Path, model: &str, o: &DemucsOpts, out: &Path, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<Vec<(String, PathBuf)>, String> {
    match demucs_stems_on(audio, model, o, out, log, progress) {
        Err(e) if o.device != "cpu" && (is_out_of_gpu_memory(&e) || gpu_memory_in_log(log)) => {
            push_log(log, t("La GPU no tiene memoria libre: se repite con el procesador (más lento)"));
            let _ = std::fs::remove_dir_all(out);
            let cpu = DemucsOpts { device: "cpu".into(), ..o.clone() };
            demucs_stems_on(audio, model, &cpu, out, log, progress)
        }
        r => r,
    }
}

fn gpu_memory_in_log(log: &Log) -> bool {
    log.lock().map(|l| l.iter().rev().take(40).any(|x| is_out_of_gpu_memory(x))).unwrap_or(false)
}

fn is_out_of_gpu_memory(e: &str) -> bool {
    let l = e.to_lowercase();
    l.contains("out of memory") && (l.contains("cuda") || l.contains("gpu") || l.contains("hip"))
}

fn demucs_stems_on(audio: &Path, model: &str, o: &DemucsOpts, out: &Path, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<Vec<(String, PathBuf)>, String> {
    let exe = find_tool("demucs").ok_or_else(|| t("Demucs no está instalado. Usa «Instalar herramientas de IA».").to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(["-n", model, "--float32", "--filename", "{stem}.{ext}", "--clip-mode", &o.clip]);
    cmd.args(["--shifts", &o.shifts.max(1).to_string(), "--overlap", &format!("{:.2}", o.overlap.clamp(0.05, 0.95)), "-j", &o.jobs.max(1).to_string()]);
    if let Some(s) = &o.two_stems {
        cmd.args(["--two-stems", s]);
    }
    // the general choice (Herramientas de IA) goes before this window's own
    if let Some(d) = forced_device().filter(|_| o.device != "cpu").or(Some(o.device.as_str()).filter(|d| !d.is_empty())) {
        cmd.args(["-d", d]);
    }
    cmd.arg("-o").arg(out).arg(audio);
    add_ffmpeg_to_path(&mut cmd);
    push_log(log, &tf("Separando con el modelo {} (la primera vez se descarga)…", &[model.to_string()]));
    run_streaming(cmd, log, progress).map_err(|e| tf("Demucs falló: {}", &[e]))?;
    let found = stems_in(out);
    if found.is_empty() {
        return Err(t("Demucs no produjo ninguna pista").to_string());
    }
    Ok(found)
}

/// Run audio-separator on the graphics card or the processor (`cpu`, or the general choice); if the
/// card runs out of memory, it is done again on the processor.
fn run_separator(exe: &Path, audio: &Path, model: &str, cpu: bool, out: &Path, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<(), String> {
    let models = data_dir().join("separator-models");
    let cpu = cpu || ai_device() == AiDevice::Cpu;
    let make = |cpu: bool| {
        let mut cmd = Command::new(exe);
        cmd.arg(audio).args(["-m", model, "--output_format", "WAV", "--model_file_dir"]).arg(&models).arg("--output_dir").arg(out);
        if cpu {
            // no graphics card for it: it runs on the processor
            cmd.env("CUDA_VISIBLE_DEVICES", "").env("HIP_VISIBLE_DEVICES", "");
        }
        add_ffmpeg_to_path(&mut cmd);
        cmd
    };
    match run_streaming(make(cpu), log, progress) {
        Err(_) if !cpu && gpu_memory_in_log(log) => {
            push_log(log, t("La GPU no tiene memoria libre: se repite con el procesador (más lento)"));
            let _ = std::fs::remove_dir_all(out);
            run_streaming(make(true), log, progress)
        }
        r => r,
    }
}

/// Separate `audio` with an audio-separator model (RoFormer, karaoke…) into WAVs in `out`.
pub fn separator_stems(audio: &Path, model: &str, cpu: bool, out: &Path, log: &Log, progress: Option<(&Progress, f32, f32)>) -> Result<Vec<(String, PathBuf)>, String> {
    let exe = find_tool("audio-separator").ok_or_else(|| t("El separador con IA (audio-separator) no está instalado").to_string())?;
    push_log(log, &tf("Separando con el modelo {} (la primera vez se descarga)…", &[model.to_string()]));
    run_separator(&exe, audio, model, cpu, out, log, progress).map_err(|e| tf("La separación falló: {}", &[e]))?;
    let found = stems_in(out);
    if found.is_empty() {
        return Err(t("El separador no produjo ninguna pista").to_string());
    }
    Ok(found)
}

/// Any audio or video to a WAV for the separators (keeps the sample rate and the channels).
pub fn to_wav_for_ai(input: &Path, out: &Path) -> Result<(), String> {
    if let Some(ffmpeg) = find_ffmpeg() {
        let mut c = Command::new(ffmpeg);
        c.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(input).args(["-vn", "-map", "0:a:0", "-c:a", "pcm_f32le"]).arg(out);
        quiet(&mut c);
        let o = c.output().map_err(|e| e.to_string())?;
        if o.status.success() {
            return Ok(());
        }
    }
    let a = crate::audio::load_audio(input)?;
    let ch = a.channels.len().max(1);
    let n = a.channels.iter().map(std::vec::Vec::len).min().unwrap_or(0);
    let mut inter = Vec::with_capacity(n * ch);
    for i in 0..n {
        for c in &a.channels {
            inter.push(c[i]);
        }
    }
    crate::audio::write_wav_ch(out, &inter, a.sr, ch as u16).map_err(|e| e.to_string())
}

/// Turn a WAV into the chosen format: "wav16", "wav24", "wav32", "flac" or "mp3" (with `kbps`).
/// Without ffmpeg the WAV is copied as it is. Returns the file written.
pub fn encode_audio(src: &Path, out_no_ext: &Path, fmt: &str, kbps: u32) -> Result<PathBuf, String> {
    let ext = match fmt {
        "flac" => "flac",
        "mp3" => "mp3",
        _ => "wav",
    };
    let Some(ffmpeg) = find_ffmpeg() else {
        let out = PathBuf::from(format!("{}.wav", out_no_ext.display()));
        std::fs::copy(src, &out).map_err(|e| e.to_string())?;
        return Ok(out);
    };
    let out = PathBuf::from(format!("{}.{ext}", out_no_ext.display()));
    let mut c = Command::new(ffmpeg);
    c.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(src);
    match fmt {
        "wav24" => c.args(["-c:a", "pcm_s24le"]),
        "wav32" => c.args(["-c:a", "pcm_f32le"]),
        "flac" => c.args(["-c:a", "flac", "-sample_fmt", "s32"]),
        "mp3" => c.args(["-c:a", "libmp3lame", "-b:a"]).arg(format!("{kbps}k")),
        _ => c.args(["-c:a", "pcm_s16le"]),
    };
    c.arg(&out);
    quiet(&mut c);
    let o = c.output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(out)
    } else {
        Err(crate::textenc::from_program(&o.stderr).lines().last().unwrap_or("ffmpeg").to_string())
    }
}

/// A fresh folder in the temp folder for a job.

#[cfg(test)]
mod stem_tests {
    #[test]
    fn stem_files_get_their_part_name() {
        assert_eq!(super::stem_name("vocals"), "vocals");
        assert_eq!(super::stem_name("Canción (live)_(Vocals)_vocals_mel_band_roformer"), "vocals");
        assert_eq!(super::stem_name("x_(Instrumental)_UVR_MDXNET_KARA_2"), "instrumental");
    }
}
